//! Desktop conversion state. Only confirmed strings belong in editor history.
mod dictionary;
mod document;
pub use document::{DocumentDictionary, fingerprint};
mod learning;
mod worker;
pub use learning::Profile;
use std::{collections::HashMap, io, path::Path};
pub use worker::Worker;

#[derive(Clone, Debug)]
pub enum Reply {
    Candidates(Vec<String>),
    Ranked(String),
    Generated(String),
    Failed(&'static str),
}

pub struct Request {
    pub id: u64,
    reading: String,
    prompt: String,
}

#[derive(Default)]
pub struct Composition {
    table: HashMap<String, String>,
    raw: String,
    pub candidates: Vec<String>,
    pub index: usize,
    id: u64,
    pub pending: bool,
    chosen: bool,
    bucket: dictionary::Bucket,
    preference: Option<String>,
    isolated: bool,
    pub error: Option<&'static str>,
}

impl Composition {
    pub fn load(root: &Path) -> io::Result<Self> {
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("romaji.json"))?)?;
        let table: HashMap<String, String> = serde_json::from_value(json["mapping"].clone())?;
        if table.is_empty() {
            return Err(io::Error::other("empty romaji table"));
        }
        Ok(Self {
            table,
            ..Self::default()
        })
    }
    pub fn raw_full(&self) -> bool {
        self.raw.len() >= 96
    }
    pub fn active(&self) -> bool {
        !self.raw.is_empty()
    }
    fn invalidate(&mut self) {
        self.id += 1;
        self.candidates.clear();
        self.index = 0;
        self.pending = false;
        self.chosen = false;
        self.bucket = dictionary::Bucket::default();
        self.preference = None;
        self.error = None;
    }
    pub fn clear(&mut self) {
        self.invalidate();
        self.raw.clear();
    }
    pub fn push(&mut self, c: char) {
        if !c.is_ascii() || self.raw.len() >= 96 {
            return;
        }
        self.invalidate();
        self.raw.push(c.to_ascii_lowercase());
    }
    pub fn backspace(&mut self) {
        if self.candidates.is_empty() && !self.pending {
            self.raw.pop();
        }
        self.invalidate();
    }
    pub fn reading(&self) -> String {
        let raw = self.raw.replace("nn", "n'");
        let mut input = raw.as_str();
        let mut s = String::new();
        while !input.is_empty() {
            if let Some((n, kana)) = (1..=input.len().min(6))
                .rev()
                .find_map(|n| self.table.get(&input[..n]).map(|v| (n, v)))
            {
                s.push_str(kana);
                input = &input[n..];
            } else {
                s.push_str(&input[..1]);
                input = &input[1..];
            }
        }
        s
    }
    pub fn selected(&self) -> String {
        self.candidates
            .get(self.index)
            .cloned()
            .unwrap_or_else(|| self.reading())
    }
    pub fn pick(&mut self, index: usize) {
        if index < self.candidates.len() {
            self.chosen = true;
            self.index = index;
        }
    }
    /// Enter accepts the current conversion. Passive commits only count after
    /// the user picked a candidate, never for raw kana or a default on blur.
    pub fn confirmed_pair(&self, enter: bool) -> Option<(String, String)> {
        if !enter && !self.chosen {
            return None;
        }
        let word = self.candidates.get(self.index)?;
        let reading = self.reading();
        if reading == *word || !reading.chars().all(|c| matches!(c, 'ぁ'..='ゖ' | 'ー')) {
            return None;
        }
        Some((reading, word.clone()))
    }
    pub fn explicit_choice(&self) -> Option<(String, String)> {
        self.chosen.then(|| (self.reading(), self.selected()))
    }
    pub fn cycle(&mut self, back: bool) {
        let n = self.candidates.len();
        if n != 0 {
            self.chosen = true;
            self.index = (self.index + if back { n - 1 } else { 1 }) % n;
        }
    }
    pub fn request(&mut self, left: &str, right: &str) -> Request {
        self.invalidate();
        self.pending = true;
        let reading = self.reading();
        let clean = |c: &char| {
            !c.is_control()
                && !matches!(
                    *c,
                    '\u{ee00}'..='\u{eeff}' | '\u{fffc}' | '\u{2028}' | '\u{2029}'
                )
        };
        let l: Vec<_> = left.chars().rev().take_while(clean).take(40).collect();
        let r: String = right.chars().take_while(clean).take(40).collect();
        let adjacent = |c: &char| c.is_alphanumeric() || *c == 'ー';
        self.isolated =
            !l.first().is_some_and(adjacent) && !r.chars().next().as_ref().is_some_and(adjacent);
        let mut prompt = String::new();
        if !l.is_empty() {
            prompt.push('\u{ee02}');
            prompt.extend(l.into_iter().rev());
        }
        if !r.is_empty() {
            prompt.push('\u{ee07}');
            prompt.push_str(&r);
        }
        prompt.push('\u{ee00}');
        prompt.extend(reading.chars().map(|c| {
            if ('ぁ'..='ゖ').contains(&c) {
                char::from_u32(c as u32 + 96).unwrap()
            } else {
                c
            }
        }));
        prompt.push('\u{ee01}');
        Request {
            id: self.id,
            reading,
            prompt,
        }
    }
    pub fn apply_with_learning(
        &mut self,
        id: u64,
        reply: Reply,
        profile: &Profile,
        left: &str,
        right: &str,
    ) {
        self.apply_with_dictionary(id, reply, profile, left, right, std::iter::empty());
    }

    pub fn apply_with_dictionary<'a>(
        &mut self,
        id: u64,
        reply: Reply,
        profile: &Profile,
        left: &str,
        right: &str,
        entries: impl Iterator<Item = (&'a str, &'a str)>,
    ) {
        if id != self.id || !self.active() || self.chosen {
            return;
        }
        let initial = matches!(reply, Reply::Candidates(_));
        let rerank = initial || matches!(reply, Reply::Ranked(_));
        self.apply(id, reply);
        if initial {
            let reading = self.reading();
            self.bucket = dictionary::Bucket::lookup(&reading, entries);
            if self.bucket.words.is_empty() {
                self.preference = profile.preference(&reading, &self.candidates, left, right);
            }
        }
        self.bucket.merge(&mut self.candidates, self.isolated);
        if rerank
            && let Some(w) = &self.preference
            && let Some(i) = self.candidates.iter().position(|x| x == w)
        {
            // Preserve the contextual first choice inside a phrase.
            let slot = usize::from(!self.isolated);
            if i > slot {
                self.candidates[slot..=i].rotate_right(1);
            }
        }
    }
    pub fn apply(&mut self, id: u64, reply: Reply) {
        if id != self.id || !self.active() {
            return;
        }
        self.pending = false;
        match reply {
            Reply::Failed(s) => self.error = Some(s),
            Reply::Candidates(mut words) => {
                if self.chosen {
                    return;
                }
                let kana = self.reading();
                if !words.contains(&kana) {
                    words.push(kana);
                }
                self.candidates = words;
            }
            Reply::Ranked(s) if !self.chosen => {
                if let Some(i) = self.candidates.iter().position(|x| x == &s) {
                    self.candidates[..=i].rotate_right(1);
                }
            }
            Reply::Generated(s) if !self.chosen && !self.candidates.contains(&s) => {
                // Generated text is a suggestion. Never replace the active choice with it.
                self.candidates.insert(self.candidates.len().min(1), s);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manual_selection_and_cancel_win_over_async_results() {
        let mut s = Composition::default();
        s.table.insert("ka".into(), "か".into());
        s.push('k');
        s.push('a');
        let req = s.request("old\n前", "後\u{ee00}junk");
        assert_eq!(req.prompt, "\u{ee02}前\u{ee07}後\u{ee00}カ\u{ee01}");
        s.apply(req.id, Reply::Candidates(vec!["科".into(), "課".into()]));
        s.cycle(false);
        s.apply(req.id, Reply::Ranked("課".into()));
        assert_eq!(s.selected(), "課");
        assert_eq!(s.index, 1);
        s.clear();
        s.push('a');
        s.apply(req.id, Reply::Generated("遅".into()));
        assert!(s.candidates.is_empty());
    }
}

#[cfg(test)]
mod integration {
    use super::*;
    #[test]
    #[ignore = "requires scripts/prepare-ime.sh and NIHIME_IME_DIR"]
    fn actual_models() {
        let root = std::path::PathBuf::from(std::env::var_os("NIHIME_IME_DIR").unwrap());
        let worker = Worker::start(root.clone()).unwrap();
        let mut s = Composition::load(&root).unwrap();
        for (raw, left, right, expected) in [
            ("hashi", "川に架かる", "を渡る。", "橋"),
            ("hashi", "ご飯を食べるために", "を持つ。", "箸"),
            ("denshaninoru", "", "", "電車に乗る"),
        ] {
            s.clear();
            for c in raw.chars() {
                s.push(c);
            }
            let req = s.request(left, right);
            let id = req.id;
            let (tx, rx) = std::sync::mpsc::channel();
            worker.submit(req, move |r| tx.send(r).unwrap());
            for i in 0..2 {
                let reply = rx.recv_timeout(std::time::Duration::from_secs(18)).unwrap();
                if i == 0 {
                    assert!(matches!(reply, Reply::Candidates(_)));
                } else {
                    assert!(
                        matches!(&reply,Reply::Ranked(t)|Reply::Generated(t) if t==expected),
                        "{reply:?}"
                    );
                }
                s.apply(id, reply);
            }
            assert!(s.candidates.iter().any(|w| w == expected));
        }
    }
}
