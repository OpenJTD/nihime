use super::{Reply, Request};
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, SyncSender},
    thread,
    time::{Duration, Instant},
};

type Notify = Box<dyn Fn(Reply) + Send>;
pub struct Worker(SyncSender<(Request, Notify)>);
struct ChildGuard(Child);
impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn launch(dir: &Path, name: &str) -> io::Result<ChildGuard> {
    Ok(ChildGuard(
        Command::new(dir.join(name))
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?,
    ))
}
fn valid(s: &str) -> bool {
    !s.trim().is_empty()
        && s.len() <= 384
        && !s.chars().any(|c| {
            c.is_control()
                || matches!(
                    c,
                    '\u{ee00}'..='\u{eeff}' | '\u{fffc}' | '\u{2028}' | '\u{2029}'
                )
        })
}
impl Worker {
    pub fn start(dir: PathBuf) -> io::Result<Self> {
        let mut child = launch(&dir, "akaza-worker")?;
        let output = child.0.stdout.take().unwrap();
        let (lines, rx) = mpsc::sync_channel(1);
        thread::spawn(move || {
            for line in BufReader::new(output).lines() {
                if lines.send(line).is_err() {
                    break;
                }
            }
        });
        let (send, jobs) = mpsc::sync_channel::<(Request, Notify)>(1);
        let (neural, requests) = mpsc::sync_channel::<(Request, Vec<String>, Notify)>(1);
        let use_zenz = dir.join("zenz-worker").is_file();
        thread::spawn(move || {
            for (req, words, notify) in requests {
                notify(zenz(&dir, req, &words).unwrap_or(Reply::Failed("Zenz")));
            }
        });
        thread::spawn(move || {
            let mut stdin = child.0.stdin.take().unwrap();
            for (req, notify) in jobs {
                if writeln!(stdin, "{}", req.reading).is_err() {
                    notify(Reply::Failed("Akaza"));
                    break;
                }
                let Ok(Ok(line)) = rx.recv_timeout(Duration::from_secs(15)) else {
                    notify(Reply::Failed("Akaza"));
                    break;
                };
                let Ok(mut pool) = serde_json::from_str::<Vec<String>>(&line) else {
                    notify(Reply::Failed("Akaza"));
                    continue;
                };
                pool.retain(|x| valid(x));
                if pool.is_empty() {
                    notify(Reply::Failed("Akaza"));
                    continue;
                }
                notify(Reply::Candidates(pool.clone()));
                if use_zenz
                    && let Err(mpsc::TrySendError::Disconnected((_, _, notify))) =
                        neural.try_send((req, pool, notify))
                {
                    notify(Reply::Failed("Zenz"));
                }
            }
            drop(child);
        });
        Ok(Self(send))
    }
    pub fn submit(&self, request: Request, notify: impl Fn(Reply) + Send + 'static) {
        if let Err(error) = self.0.try_send((request, Box::new(notify))) {
            let (mpsc::TrySendError::Full((_, notify))
            | mpsc::TrySendError::Disconnected((_, notify))) = error;
            notify(Reply::Failed("Akaza"));
        }
    }
}

fn zenz(dir: &Path, req: Request, words: &[String]) -> io::Result<Reply> {
    let rank = req.reading.chars().count() <= 6;
    let answer = invoke(dir, &req.prompt, if rank { words } else { &[] })?;
    if !valid(&answer) || rank && !words.contains(&answer) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(if rank {
        Reply::Ranked(answer)
    } else {
        Reply::Generated(answer)
    })
}

fn invoke(dir: &Path, prompt: &str, words: &[String]) -> io::Result<String> {
    let mut child = launch(dir, "zenz-worker")?;
    let mut input = child.0.stdin.take().unwrap();
    writeln!(input, "{prompt}")?;
    for word in words {
        writeln!(input, "{word}")?;
    }
    drop(input);
    let start = Instant::now();
    loop {
        if let Some(status) = child.0.try_wait()? {
            if !status.success() {
                return Err(io::Error::other("zenz failed"));
            }
            break;
        }
        if start.elapsed() > Duration::from_secs(3) {
            return Err(io::ErrorKind::TimedOut.into());
        }
        thread::sleep(Duration::from_millis(5));
    }
    let mut answer = String::new();
    child
        .0
        .stdout
        .take()
        .unwrap()
        .take(385)
        .read_to_string(&mut answer)?;
    Ok(answer)
}
