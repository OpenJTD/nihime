//! Local I/O is independent of document conversion. Only a known, unchanged
//! editable file is eligible for a direct save.
use crate::{Loaded, Output, Preferences};
use nihime::{
    document::MAX_FILE,
    locale::{Language, Problem, Result},
};
use rfd::AsyncFileDialog;
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

pub async fn open(lang: Language, picture: bool) -> Result<Option<Loaded>> {
    let dialog = AsyncFileDialog::new();
    let dialog = if picture {
        dialog
            .set_title(lang.t("그림 삽입", "Insert image", "画像を挿入"))
            .add_filter("PNG, JPEG", &["png", "jpg", "jpeg"])
    } else {
        dialog
            .set_title(lang.t("문서 열기", "Open document", "文書を開く"))
            .add_filter("一太郎 (.jtd)", &["jtd"])
            .add_filter(
                "JTD, JTT, JTTC, ODT, TXT",
                &["jtd", "jtt", "jttc", "odt", "txt"],
            )
    };
    dialog.pick_file().await.map(|f| read(f.path())).transpose()
}

pub fn read(path: &Path) -> Result<Loaded> {
    let meta = path.metadata().map_err(|_| Problem::Read)?;
    if !meta.is_file() {
        return Err(Problem::Read);
    }
    if meta.len() > MAX_FILE as u64 {
        return Err(Problem::FileSize);
    }
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|f| f.take(MAX_FILE as u64 + 1).read_to_end(&mut bytes))
        .map_err(|_| Problem::Read)?;
    if bytes.len() > MAX_FILE {
        return Err(Problem::FileSize);
    }
    Ok(Loaded {
        name: filename(path)?,
        bytes: bytes.into(),
        path: Some(std::path::absolute(path).map_err(|_| Problem::Read)?),
    })
}
fn filename(path: &Path) -> Result<String> {
    path.file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.chars().any(char::is_control))
        .map(str::to_owned)
        .ok_or(Problem::Name)
}

pub async fn save(
    lang: Language,
    name: String,
    fmt: Output,
    bytes: Arc<[u8]>,
    overwrite: Option<Loaded>,
    source: Option<PathBuf>,
) -> Result<Option<Loaded>> {
    let mut path = if let Some(old) = &overwrite {
        old.path.clone().ok_or(Problem::Name)?
    } else {
        let title = match fmt {
            Output::Document => lang.t("다른 이름으로 저장", "Save as", "名前を付けて保存"),
            Output::Text | Output::SourceText => {
                lang.t("텍스트 내보내기", "Export text", "テキストに書き出す")
            }
            Output::Pdf => lang.t("PDF 내보내기", "Export PDF", "PDF に書き出す"),
            Output::SaveJtd => lang.t(
                "JTD 다른 이름으로 저장",
                "Save JTD as",
                "JTD に名前を付けて保存",
            ),
            Output::Jtd => lang.t(
                "JTD 사본 내보내기",
                "Export JTD copy",
                "JTD コピーの書き出し",
            ),
            Output::Print => return Err(Problem::Print),
            _ => lang.t("내보내기", "Export", "書き出す"),
        };
        let Some(handle) = AsyncFileDialog::new()
            .set_title(title)
            .add_filter(fmt.ext().to_ascii_uppercase(), &[fmt.ext()])
            .set_file_name(name)
            .save_file()
            .await
        else {
            return Ok(None);
        };
        handle.path().to_owned()
    };
    if path.extension().is_none() {
        path.set_extension(fmt.ext());
        if path.try_exists().map_err(|_| Problem::Write)? {
            return Err(Problem::Conflict);
        }
    }
    if !path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case(fmt.ext()))
    {
        return Err(Problem::Name);
    }
    let name = filename(&path)?;
    if overwrite.is_none() && source.as_ref().is_some_and(|p| same_file(p, &path)) {
        return Err(Problem::Conflict);
    }
    let expected = overwrite.as_ref().map(|o| o.bytes.as_ref());
    if matches!(fmt, Output::Jtd | Output::SaveJtd) {
        save_jtd(&path, &bytes, expected)?;
    } else {
        replace_file(&path, &bytes, expected)?;
    }
    Ok(Some(Loaded {
        name,
        path: Some(path),
        bytes,
    }))
}
// New JTD targets must be created exclusively, even if another window
// creates the selected name after the file picker returns.
fn save_jtd(path: &Path, bytes: &[u8], expected: Option<&[u8]>) -> Result<()> {
    if let Some(old) = expected {
        if !path
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && !m.permissions().readonly())
            || !read(path).is_ok_and(|f| f.bytes.as_ref() == old)
        {
            return Err(Problem::Conflict);
        }
        if old == bytes {
            return Ok(());
        }
        let mut backed_up = false;
        for n in 0..100 {
            let mut name = path.as_os_str().to_os_string();
            name.push(if n == 0 {
                ".bak".to_owned()
            } else {
                format!(".{n}.bak")
            });
            match write_exclusive(Path::new(&name), old) {
                Err(Problem::Conflict) => continue,
                Err(_) => return Err(Problem::Backup),
                Ok(()) => {
                    backed_up = true;
                    break;
                }
            }
        }
        if !backed_up {
            return Err(Problem::Backup);
        }
        // Check again after the backup and temporary output have been flushed.
        replace_file(path, bytes, Some(old))
    } else {
        write_exclusive(path, bytes)
    }
}

fn write_exclusive(path: &Path, bytes: &[u8]) -> Result<()> {
    let (tmp, mut f) = scratch(path.parent().ok_or(Problem::Write)?, "tmp")?;
    let result = (|| {
        f.write_all(bytes)
            .and_then(|_| f.sync_all())
            .map_err(|_| Problem::Write)?;
        drop(f);
        fs::hard_link(&tmp, path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                Problem::Conflict
            } else {
                Problem::Write
            }
        })
    })();
    let _ = fs::remove_file(tmp);
    result
}

fn same_file(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(),b.canonicalize()),(Ok(x),Ok(y)) if x==y)
}

static SERIAL: AtomicU64 = AtomicU64::new(1);
fn scratch(dir: &Path, ext: &str) -> Result<(PathBuf, File)> {
    let mut options = File::options();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    for _ in 0..12 {
        let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
        let path = dir.join(format!(".openjtd-{}-{serial}.{ext}", std::process::id()));
        match options.open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return Err(Problem::Write),
        }
    }
    Err(Problem::Write)
}

fn replace_file(path: &Path, bytes: &[u8], expected: Option<&[u8]>) -> Result<()> {
    let old = match path.symlink_metadata() {
        Ok(m) if m.is_file() && !m.permissions().readonly() => Some(m),
        Ok(_) => return Err(Problem::Write),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return Err(Problem::Write),
    };
    if expected.is_some() && old.is_none() {
        return Err(Problem::Conflict);
    }
    let (temp, mut file) = scratch(path.parent().ok_or(Problem::Write)?, "tmp")?;
    let result = (|| {
        file.write_all(bytes)
            .and_then(|_| file.sync_all())
            .map_err(|_| Problem::Write)?;
        if let Some(m) = &old {
            file.set_permissions(m.permissions())
                .map_err(|_| Problem::Write)?;
        }
        drop(file);
        if let Some(expected) = expected
            && !read(path).is_ok_and(|f| f.bytes.as_ref() == expected)
        {
            return Err(Problem::Conflict);
        }
        if old.is_none() {
            // Do not replace a file created while the save was in flight.
            fs::hard_link(&temp, path).map_err(|_| Problem::Write)?;
        } else {
            fs::rename(&temp, path).map_err(|_| Problem::Write)?;
        }
        Ok(())
    })();
    if result.is_err() || old.is_none() {
        let _ = fs::remove_file(&temp);
    }
    result
}

pub(crate) fn settings_path() -> Option<PathBuf> {
    let var = |key: &str| {
        std::env::var_os(key)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    #[cfg(target_os = "macos")]
    let root = var("HOME")?.join("Library/Application Support");
    #[cfg(target_os = "windows")]
    let root = var("APPDATA")?;
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let root = var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|p| p.join(".config")))?;
    Some(root.join("OpenJTD/preferences.json"))
}
pub(crate) fn document_dictionary(
    dir: &Path,
    path: &Path,
    draft: &mut nihime::draft::Draft,
    save: bool,
) -> Result<()> {
    let identity = path.to_str().ok_or(Problem::Name)?;
    let file = dir.join(format!(
        "{:016x}.json",
        nihime_ime::fingerprint(identity.as_bytes())
    ));
    if save {
        if draft.dictionary().is_empty() && !file.try_exists().map_err(|_| Problem::Write)? {
            return Ok(());
        }
        let data = draft
            .dictionary()
            .encode(identity, draft.text())
            .map_err(|_| Problem::Settings)?;
        fs::create_dir_all(dir).map_err(|_| Problem::Write)?;
        return replace_file(&file, &data, None);
    }
    let mut input = match File::open(file) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err(Problem::Read),
    };
    let mut bytes = Vec::new();
    Read::by_ref(&mut input)
        .take(2_097_153)
        .read_to_end(&mut bytes)
        .map_err(|_| Problem::Read)?;
    draft
        .restore_dictionary(&bytes, identity)
        .map_err(|_| Problem::Settings)
}

pub fn settings() -> Option<String> {
    if cfg!(test) {
        return None;
    }
    let path = settings_path()?;
    if path.metadata().ok()?.len() > 65536 {
        return None;
    }
    fs::read_to_string(path).ok()
}
pub fn save_settings(json: &str) -> Result<()> {
    if cfg!(test) {
        return Ok(());
    }
    let path = settings_path().ok_or(Problem::Settings)?;
    fs::create_dir_all(path.parent().unwrap()).map_err(|_| Problem::Settings)?;
    replace_file(&path, json.as_bytes(), None).map_err(|_| Problem::Settings)
}
pub fn remember(prefs: &mut Preferences, source: &Loaded) {
    if let Some(path) = &source.path {
        prefs.recent.retain(|p| p != path);
        prefs.recent.insert(0, path.clone());
        prefs.recent.truncate(10);
    }
}
pub fn new_window(path: Option<&Path>) -> Result<()> {
    let exe = std::env::current_exe().map_err(|_| Problem::Window)?;
    Command::new(exe)
        .arg(path.unwrap_or_else(|| Path::new("--blank")))
        .spawn()
        .map_err(|_| Problem::Window)?;
    Ok(())
}

#[cfg(target_os = "macos")]
pub async fn print(bytes: Arc<[u8]>, name: String) -> Result<()> {
    if openjtd_host::print(&bytes, &name) {
        Ok(())
    } else {
        Err(Problem::Print)
    }
}

#[cfg(not(target_os = "macos"))]
pub async fn print(bytes: Arc<[u8]>, _name: String) -> Result<()> {
    // The system browser owns the print dialog. No print job is submitted here.
    let (path, mut file) = scratch(&std::env::temp_dir(), "html").map_err(|_| Problem::Print)?;
    let result = (|| {
        file.write_all(&bytes)
            .and_then(|_| {
                file.write_all(
                    b"<script>addEventListener('load',()=>window.print(),{once:true})</script>",
                )
            })
            .map_err(|_| Problem::Print)?;
        drop(file);
        #[cfg(target_os = "windows")]
        let mut command = Command::new("rundll32.exe");
        #[cfg(target_os = "windows")]
        command.arg("url.dll,FileProtocolHandler");
        #[cfg(not(target_os = "windows"))]
        let mut command = Command::new("xdg-open");
        if !command
            .arg(&path)
            .status()
            .map_err(|_| Problem::Print)?
            .success()
        {
            return Err(Problem::Print);
        }
        std::thread::sleep(std::time::Duration::from_secs(12));
        Ok(())
    })();
    let _ = fs::remove_file(path);
    result
}

pub fn startup() -> crate::Message {
    use crate::{Cmd, Message};
    let mut args = std::env::args_os().skip(1).take(16);
    let Some(first) = args.next() else {
        return Message::Ready;
    };
    if first == "--blank" {
        return Message::Do(Cmd::New);
    }
    for path in args.map(PathBuf::from).filter(|p| p.is_file()) {
        if let Err(e) = new_window(Some(&path)) {
            return Message::Loaded(Err(e), false);
        }
    }
    Message::Drop(first.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn jtd_creation_backup_and_conflicts_never_destroy_prior_data() {
        let dir = std::env::temp_dir().join(format!("nihime-jtd-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("東京.jtd");
        save_jtd(&path, b"old", None).unwrap();
        assert_eq!(save_jtd(&path, b"copy", None), Err(Problem::Conflict));
        assert_eq!(
            save_jtd(&path, b"changed", Some(b"stale")),
            Err(Problem::Conflict)
        );
        assert_eq!(fs::read(&path).unwrap(), b"old");
        assert!(!dir.join("東京.jtd.bak").exists());
        save_jtd(&path, b"first", Some(b"old")).unwrap();
        save_jtd(&path, b"second", Some(b"first")).unwrap();
        assert_eq!(fs::read(dir.join("東京.jtd.bak")).unwrap(), b"old");
        assert_eq!(fs::read(dir.join("東京.jtd.1.bak")).unwrap(), b"first");
        assert_eq!(fs::read(&path).unwrap(), b"second");
        #[cfg(unix)]
        {
            let link = dir.join("link.jtd");
            std::os::unix::fs::symlink(&path, &link).unwrap();
            assert_eq!(
                save_jtd(&link, b"bad", Some(b"second")),
                Err(Problem::Conflict)
            );
            assert_eq!(fs::read(&path).unwrap(), b"second");
            fs::remove_file(link).unwrap();
        }
        for name in ["東京.jtd", "東京.jtd.bak", "東京.jtd.1.bak"] {
            fs::remove_file(dir.join(name)).unwrap();
        }
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn atomic_save_detects_other_window_and_rejects_links() {
        let dir = std::env::temp_dir().join(format!("openjtd-io-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("문서.odt");
        replace_file(&path, b"first", None).unwrap();
        let source = read(&path).unwrap();
        replace_file(&path, b"new", Some(&source.bytes)).unwrap();
        assert_eq!(
            replace_file(&path, b"stale", Some(&source.bytes)),
            Err(Problem::Conflict)
        );
        assert_eq!(fs::read(&path).unwrap(), b"new");
        #[cfg(unix)]
        {
            let link = dir.join("link.odt");
            std::os::unix::fs::symlink(&path, &link).unwrap();
            assert_eq!(replace_file(&link, b"bad", None), Err(Problem::Write));
            assert_eq!(fs::read(&path).unwrap(), b"new");
            fs::remove_file(link).unwrap();
        }
        fs::remove_file(&path).unwrap();
        assert_eq!(
            replace_file(&path, b"stale", Some(b"new")),
            Err(Problem::Conflict)
        );
        fs::remove_dir(&dir).unwrap();
    }
}
