// Replay identical worker replies through independent learning policies.
use nihime_ime::{Composition, Profile, Reply, Worker};
use std::{
    io::{self, BufRead},
    path::PathBuf,
    sync::mpsc,
    time::{Duration, Instant},
};

type ReplayInput = (String, String, String, String, Vec<(usize, usize, String)>);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = PathBuf::from("target/nihime-ime").canonicalize()?;
    let scratch = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("missing scratch directory")?,
    );
    std::fs::create_dir(&scratch)?;
    let mut modes = Vec::new();
    let mut annotations = Vec::new();
    let mode = std::env::args().nth(2);
    let paired = mode.as_deref() == Some("--paired");
    let writing = paired || mode.as_deref() == Some("--writing");
    // The paired runner supplies one temporary profile directory for the run
    // and a separate, new scratch directory for each book.
    let profiles = if paired {
        PathBuf::from(
            std::env::args_os()
                .nth(3)
                .ok_or("missing profiles directory")?,
        )
    } else {
        scratch.clone()
    };
    let mut reopened = false;
    let names: &[&str] = if paired {
        &[
            "base",
            "document",
            "confirmed",
            "both",
            "personal_confirmed",
            "ruby",
            "merged",
            "full",
        ]
    } else if writing {
        &["base", "document", "confirmed", "ruby", "merged"]
    } else {
        &[
            "base",
            "document",
            "user",
            "both",
            "ruby",
            "combined",
            "confirmed",
            "personal_confirmed",
            "full",
        ]
    };
    for &name in names {
        let profile = if matches!(
            name,
            "user" | "both" | "combined" | "personal_confirmed" | "full"
        ) {
            Profile::open(profiles.join(format!("{name}.json")))?
        } else {
            Profile::default()
        };
        modes.push((
            name,
            Composition::load(&dir)?,
            profile,
            nihime_ime::DocumentDictionary::default(),
        ));
    }
    let worker = Worker::start(dir)?;
    for line in io::stdin().lock().lines() {
        let (keys, reading, prefix, gold, additions): ReplayInput = serde_json::from_str(&line?)?;
        annotations.extend(additions);
        if annotations
            .iter()
            .any(|(a, b, _)| a >= b || prefix.get(*a..*b).is_none())
        {
            return Err("annotation outside available text".into());
        }
        if writing && !reopened && prefix.chars().count() >= 2000 {
            for (name, _, _, history) in &mut modes {
                if matches!(
                    *name,
                    "confirmed" | "personal_confirmed" | "merged" | "full"
                ) {
                    let path = scratch.join(format!("{name}.json"));
                    let bytes = history.encode(name, &prefix)?;
                    std::fs::write(&path, &bytes)?;
                    *history = nihime_ime::DocumentDictionary::decode(
                        &std::fs::read(&path)?,
                        name,
                        &prefix,
                    )?;
                    if history.is_empty() || history.encode(name, &prefix)? != bytes {
                        return Err("dictionary replay mismatch".into());
                    }
                }
            }
            reopened = true;
        }
        let (tx, rx) = mpsc::channel();
        let mut replies = Vec::new();
        let mut result = serde_json::Map::new();
        for (name, s, p, history) in &mut modes {
            s.clear();
            for key in keys.chars() {
                s.push(key)
            }
            if s.reading() != reading {
                return Err(format!("reading mismatch {reading} {}", s.reading()).into());
            }
            let req = s.request(&prefix, "");
            let id = req.id;
            if *name == "base" {
                let sender = tx.clone();
                worker.submit(req, move |reply| {
                    let _ = sender.send(reply);
                });
                for _ in 0..2 {
                    let reply = rx.recv_timeout(Duration::from_secs(18))?;
                    if let Reply::Failed(reason) = reply {
                        return Err(reason.into());
                    }
                    replies.push(reply);
                }
            }
            let doc = if matches!(
                *name,
                "document"
                    | "both"
                    | "ruby"
                    | "combined"
                    | "confirmed"
                    | "personal_confirmed"
                    | "merged"
                    | "full"
            ) {
                prefix.as_str()
            } else {
                ""
            };
            let start = Instant::now();
            for reply in &replies {
                let entries = if matches!(*name, "ruby" | "combined" | "merged" | "full") {
                    annotations.as_slice()
                } else {
                    &[]
                };
                s.apply_with_dictionary(
                    id,
                    reply.clone(),
                    p,
                    doc,
                    "",
                    history.entries(&prefix, prefix.len()..prefix.len(), entries, |(a, b, y)| {
                        (*a..*b, y.as_str())
                    }),
                );
            }
            let micros = start.elapsed().as_micros();
            let rank = s.candidates.iter().position(|w| w == &gold).map(|i| i + 1);
            // Apply the same search budget to both scoring and subsequent feedback.
            let rank = rank.filter(|i| !paired || *i <= 10);
            result.insert((*name).into(), serde_json::json!([rank, micros]));
            // Score before feedback. Never invent a conversion if the target was absent.
            if let Some(i) = rank {
                if i > 1 {
                    s.pick(i - 1);
                    if p.enabled() {
                        let (y, w) = s.explicit_choice().unwrap();
                        p.record(&y, &w)?;
                    }
                }
                if matches!(
                    *name,
                    "confirmed" | "personal_confirmed" | "merged" | "full"
                ) {
                    if let Some((y, w)) = s.confirmed_pair(i == 1) {
                        history.record(prefix.len(), &y, &w);
                    } else if paired {
                        return Err("missing confirmed reading".into());
                    }
                }
            }
        }
        println!("{}", serde_json::Value::Object(result));
    }
    if writing && !reopened {
        return Err("missing midpoint".into());
    }
    Ok(())
}
