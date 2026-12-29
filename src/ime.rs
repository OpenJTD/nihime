use super::*;
use nihime_ime::{Composition, Profile, Worker};

#[derive(Default)]
pub struct Input {
    pub enabled: bool,
    pub state: Composition,
    worker: Option<Worker>,
    pub profile: Profile,
    pub learning_error: bool,
    pub document_error: bool,
    pub dictionary_dir: Option<PathBuf>,
}

impl Input {
    pub fn configured() -> Option<Self> {
        let root = PathBuf::from(std::env::var_os("NIHIME_IME_DIR")?);
        let loaded = Composition::load(&root).and_then(|state| {
            Worker::start(root).map(|worker| Self {
                enabled: true,
                state,
                worker: Some(worker),
                dictionary_dir: crate::native::settings_path()
                    .map(|p| p.with_file_name("ime-documents")),
                ..Self::default()
            })
        });
        Some(loaded.unwrap_or_else(|e| {
            eprintln!("Nihime IME: {e}");
            Self::default()
        }))
    }
    pub fn toggle_learning(&mut self) {
        self.learning_error = false;
        if self.profile.enabled() {
            self.profile = Profile::default();
        } else {
            match crate::native::settings_path()
                .ok_or_else(|| std::io::Error::other("missing settings directory"))
                .and_then(|p| Profile::open(p.with_file_name("ime-learning.json")))
            {
                Ok(profile) => self.profile = profile,
                Err(e) => {
                    self.learning_error = true;
                    eprintln!("IME profile: {e}");
                }
            }
        }
    }
    pub fn sync_document(&mut self, draft: &mut Draft, data: Option<&Loaded>, save: bool) {
        self.document_error = false;
        let Some(path) = data.and_then(|d| d.path.as_deref()) else {
            return;
        };
        if self.dictionary_dir.is_none() && !self.available() {
            return;
        }
        self.document_error = self
            .dictionary_dir
            .as_ref()
            .is_none_or(|dir| crate::native::document_dictionary(dir, path, draft, save).is_err());
        if self.document_error {
            eprintln!("Nihime IME: document dictionary I/O failed");
        }
    }
    pub fn available(&self) -> bool {
        self.worker.is_some()
    }
}

impl Editor {
    pub fn internal_ime(&self) -> bool {
        self.ime.as_ref().is_some_and(|ime| ime.enabled)
    }
    pub fn cancel_ime(&mut self) {
        if let Some(ime) = &mut self.ime {
            ime.state.clear();
        }
    }
    pub fn commit_ime(&mut self) -> Result<()> {
        self.finish_ime(false)
    }
    fn finish_ime(&mut self, enter: bool) -> Result<()> {
        if let Some(ime) = &self.ime
            && ime.state.active()
        {
            let text = ime.state.selected();
            let choice = ime.state.explicit_choice();
            let pair = ime.state.confirmed_pair(enter);
            let start = self.draft.selection().start;
            self.insert(&text)?;
            if let Some((reading, word)) = pair {
                self.draft.remember_conversion(start, &reading, &word);
            }
            if let Some((reading, word)) = choice
                && let Some(ime) = &mut self.ime
            {
                ime.learning_error = match ime.profile.record(&reading, &word) {
                    Ok(()) => false,
                    Err(e) => {
                        eprintln!("IME profile: {e}");
                        true
                    }
                };
            }
            self.cancel_ime();
        }
        Ok(())
    }
    pub fn ime_key(
        &mut self,
        key: &str,
        shift: bool,
        text: Option<&str>,
    ) -> Result<Option<Task<Message>>> {
        let Some(ime) = self.ime.as_mut().filter(|i| i.enabled) else {
            return Ok(None);
        };
        let s = &mut ime.state;
        let active = s.active();
        match key {
            "Escape" if active => s.clear(),
            "Backspace" if active => s.backspace(),
            "Enter" if active => self.finish_ime(true)?,
            "Space" if active && s.candidates.is_empty() => {
                if !s.pending {
                    let sel = self.draft.selection();
                    let body = self.draft.text();
                    let req = s.request(&body[..sel.start], &body[sel.end..]);
                    let id = req.id;
                    let (tx, rx) = iced::futures::channel::mpsc::unbounded();
                    ime.worker.as_ref().unwrap().submit(req, move |reply| {
                        let _ = tx.unbounded_send(reply);
                    });
                    return Ok(Some(Task::run(rx, move |reply| {
                        Message::ImeResult(id, reply)
                    })));
                }
            }
            "Space" | "ArrowDown" | "ArrowUp" if !s.candidates.is_empty() => {
                s.cycle(shift || key == "ArrowUp")
            }
            _ => {
                let c = text.filter(|t| t.len() == 1).and_then(|t| t.chars().next());
                if let Some(c) = c.filter(|c| c.is_ascii_alphabetic() || "'-.,[]/".contains(*c)) {
                    if !s.candidates.is_empty() || s.raw_full() {
                        self.commit_ime()?;
                    }
                    self.ime.as_mut().unwrap().state.push(c);
                } else {
                    if active {
                        self.commit_ime()?;
                    }
                    return Ok(None);
                }
            }
        }
        Ok(Some(Task::none()))
    }
}
