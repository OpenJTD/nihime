use std::{
    collections::HashMap,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

type Counts = HashMap<String, HashMap<String, u32>>;
const LIMIT: usize = 4096;

#[derive(Default)]
pub struct Profile {
    path: Option<PathBuf>,
    counts: Counts,
}

fn valid(s: &str) -> bool {
    !s.is_empty() && s.chars().count() <= 32 && !s.chars().any(char::is_control)
}

impl Profile {
    pub fn open(path: PathBuf) -> io::Result<Self> {
        let counts = match fs::metadata(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Counts::new(),
            Err(e) => return Err(e),
            Ok(m) if m.len() > 4_194_304 => return Err(io::Error::other("oversized IME profile")),
            Ok(_) => {
                let (version, counts): (u32, Counts) = serde_json::from_slice(&fs::read(&path)?)?;
                if version != 1
                    || counts.values().map(HashMap::len).sum::<usize>() > LIMIT
                    || counts.iter().any(|(r, words)| {
                        !valid(r)
                            || words.is_empty()
                            || words.iter().any(|(w, n)| !valid(w) || *n == 0)
                    })
                {
                    return Err(io::Error::other("invalid IME profile"));
                }
                counts
            }
        };
        Ok(Self {
            path: Some(path),
            counts,
        })
    }
    pub fn enabled(&self) -> bool {
        self.path.is_some()
    }

    pub fn record(&mut self, reading: &str, word: &str) -> io::Result<()> {
        let Some(path) = self.path.as_ref() else {
            return Ok(());
        };
        if !valid(reading) || !valid(word) {
            return Ok(());
        }
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        // Serialize writers across editor windows and merge from the latest file.
        let lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path.with_extension("ime-lock"))?;
        lock.try_lock()?;
        let mut counts = Self::open(path.clone())?.counts;
        if counts.values().map(HashMap::len).sum::<usize>() >= LIMIT
            && !counts.get(reading).is_some_and(|m| m.contains_key(word))
        {
            let (_, r, w) = counts
                .iter()
                .flat_map(|(r, m)| m.iter().map(move |(w, n)| (*n, r, w)))
                .min()
                .unwrap();
            let (r, w) = (r.clone(), w.clone());
            let m = counts.get_mut(&r).unwrap();
            m.remove(&w);
            if m.is_empty() {
                counts.remove(&r);
            }
        }
        let n = counts
            .entry(reading.into())
            .or_default()
            .entry(word.into())
            .or_default();
        *n = n.saturating_add(1);
        save(path, &counts)?;
        self.counts = counts;
        // A concurrently starting model process can briefly inherit an open
        // file description. Release the writer lock before the next commit.
        lock.unlock()
    }

    pub(crate) fn preference(
        &self,
        reading: &str,
        words: &[String],
        left: &str,
        right: &str,
    ) -> Option<String> {
        let user = self.counts.get(reading);
        let mut doc = Vec::new();
        let mut personal = Vec::new();
        for w in words {
            if !valid(w) {
                continue;
            }
            if w != reading && w.chars().any(|c| matches!(c,'一'..='鿿'|'ァ'..='ヴ')) {
                doc.push((left.matches(w).count() + right.matches(w).count(), w));
            }
            if let Some(n) = user.and_then(|m| m.get(w)) {
                personal.push((*n as usize, w));
            }
        }
        winner(doc, 3).or_else(|| winner(personal, 1))
    }
}

fn winner(mut scores: Vec<(usize, &String)>, margin: usize) -> Option<String> {
    scores.sort_unstable();
    let (best, word) = scores.pop()?;
    (best >= margin + scores.last().map_or(0, |p| p.0)).then(|| word.clone())
}

fn save(path: &Path, counts: &Counts) -> io::Result<()> {
    let tmp = path.with_extension(format!("{}.ime-temp", std::process::id()));
    let mut opts = fs::OpenOptions::new();
    opts.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(&tmp)?;
    let result = (|| {
        file.write_all(&serde_json::to_vec(&(1, counts))?)?;
        drop(file);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Composition, Reply};

    #[test]
    fn profile_reopens_and_document_override_is_ephemeral() {
        let root = std::env::temp_dir().join(format!("nihime-profile-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let path = root.join("profile.json");
        let mut p = Profile::open(path.clone()).unwrap();
        let mut second = Profile::open(path.clone()).unwrap();
        p.record("a", "亜").unwrap();
        second.record("a", "阿").unwrap();
        p.record("a", "亜").unwrap();
        let p = Profile::open(path.clone()).unwrap();
        assert_eq!(p.counts["a"]["阿"], 1);
        let mut s = Composition::default();
        s.push('a');
        for (left, right, expected) in [
            ("", "", "亜"),
            ("阿阿\n", "\n阿", "阿"),
            ("", "", "亜"),
            ("前", "後", "安"),
            ("阿阿阿亜\n", "", "亜"),
        ] {
            let id = s.request(left, right).id;
            s.apply_with_learning(
                id,
                Reply::Candidates(vec!["安".into(), "阿".into(), "亜".into()]),
                &p,
                left,
                right,
            );
            assert_eq!(s.explicit_choice(), None);
            s.apply_with_learning(id, Reply::Ranked("安".into()), &p, left, right);
            assert_eq!(s.selected(), expected);
            s.pick(2);
            let selected = s.selected();
            s.apply_with_learning(id, Reply::Ranked("安".into()), &p, left, right);
            assert_eq!(s.selected(), selected);
        }
        fs::write(&path, b"broken").unwrap();
        assert!(second.record("a", "阿").is_err());
        assert_eq!(fs::read(&path).unwrap(), b"broken");
        fs::remove_dir_all(root).unwrap();
    }
}
