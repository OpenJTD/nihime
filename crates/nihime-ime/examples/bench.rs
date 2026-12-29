// Run the same preedit, worker and reply handling as the desktop editor.
use nihime_ime::{Composition, Profile, Reply, Worker};
use std::{
    io::{self, BufRead, Write},
    path::PathBuf,
    sync::mpsc,
    time::{Duration, Instant},
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut profile = Profile::default();
    let mut document = true;
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--profile" {
            profile = Profile::open(args.next().ok_or("profile path")?.into())?;
        } else if arg == "--no-document" {
            document = false;
        } else {
            return Err("unknown option".into());
        }
    }
    let root = PathBuf::from("target/nihime-ime").canonicalize()?;
    let mut s = Composition::load(&root)?;
    let worker = Worker::start(root)?;
    for line in io::stdin().lock().lines() {
        let line = line?;
        let parts = line.split('\t').collect::<Vec<_>>();
        let [keys, left, right, ref extra @ ..] = parts[..] else {
            return Err("invalid request".into());
        };
        if extra.len() > 1 || keys.is_empty() || keys.len() > 96 || !keys.is_ascii() {
            return Err("invalid keys".into());
        }
        s.clear();
        for c in keys.chars() {
            s.push(c);
        }
        let start = Instant::now();
        let req = s.request(left, right);
        let id = req.id;
        let (tx, rx) = mpsc::channel();
        worker.submit(req, move |r| {
            let _ = tx.send(r);
        });
        let mut first = None;
        let mut ranked = false;
        let mut failed = None;
        loop {
            match rx.recv_timeout(Duration::from_secs(20)) {
                Ok(reply) => {
                    let (l, r) = if document { (left, right) } else { ("", "") };
                    s.apply_with_learning(id, reply.clone(), &profile, l, r);
                    match &reply {
                        Reply::Candidates(_) => first = Some(start.elapsed().as_micros()),
                        Reply::Generated(_) | Reply::Ranked(_) => ranked = true,
                        Reply::Failed(name) => failed = Some(*name),
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(e) => return Err(e.into()),
            }
        }
        println!(
            "{}",
            serde_json::json!({"candidates":s.candidates,"first_us":first,
          "us":start.elapsed().as_micros(),"neural":ranked,"failure":failed,"reading":s.reading()})
        );
        if let [word] = extra {
            if !profile.enabled() {
                return Err("training needs --profile".into());
            }
            s.pick(
                s.candidates
                    .iter()
                    .position(|x| x == word)
                    .ok_or("missing choice")?,
            );
            let (reading, selected) = s.explicit_choice().unwrap();
            profile.record(&reading, &selected)?;
        }
        io::stdout().flush()?;
    }
    Ok(())
}
