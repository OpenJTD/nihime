use super::*;
use unicode_segmentation::UnicodeSegmentation;

fn adjacent(s: &str, at: usize, right: bool, word: bool) -> usize {
    if right {
        let tail = &s[at..];
        at + if word {
            tail.split_word_bound_indices()
                .find(|(_, v)| !v.trim().is_empty())
                .map_or(tail.len(), |(i, v)| i + v.len())
        } else {
            tail.graphemes(true).next().map_or(0, str::len)
        }
    } else {
        let head = &s[..at];
        if word {
            head.split_word_bound_indices()
                .rev()
                .find(|(_, v)| !v.trim().is_empty())
                .map_or(0, |(i, _)| i)
        } else {
            head.grapheme_indices(true)
                .next_back()
                .map_or(0, |(i, _)| i)
        }
    }
}

impl Editor {
    pub fn point(&mut self, point: Point, shift: bool, count: u8) -> Result<()> {
        if self.searching() {
            self.panel = None;
        }
        if self.mode != Mode::Edit {
            if count == 2 && self.mode == Mode::Preview {
                self.set_mode(Mode::Edit)?;
            } else {
                return Ok(());
            }
        }
        if self.composing {
            return Ok(());
        }
        let scene = self.scene();
        let (n, byte) = scene.hit(self.visible_layout(), point);
        let frame = scene.paper(n);
        let (x, y) = (
            (point.x - frame.x) / scene.scale,
            (point.y - frame.y) / scene.scale,
        );
        if !shift
            && let Some(image) = self.visible_layout().pages[n]
                .images
                .iter()
                .find(|p| x >= p.x && x <= p.x + p.w && y >= p.y && y <= p.y + p.h)
        {
            let start = image.at;
            self.draft.select(start, start + '\u{fffc}'.len_utf8());
            return Ok(());
        }
        let (a, b) = match count {
            3 => {
                let book = self.draft.book();
                let r = book.row_text(book.row_at(byte));
                (r.start, r.end)
            }
            2 => {
                let s = self.draft.text();
                s.split_word_bound_indices()
                    .find(|(i, v)| *i + v.len() > byte)
                    .map_or((byte, byte), |(i, v)| (i, i + v.len()))
            }
            _ => (if shift { self.draft.anchor() } else { byte }, byte),
        };
        self.draft.select(a, b);
        self.reveal();
        Ok(())
    }
    pub fn key(&mut self, event: keyboard::Event) -> Result<Task<Message>> {
        use keyboard::{Key, key::Physical};
        let keyboard::Event::KeyPressed {
            key,
            physical_key,
            modifiers,
            text,
            ..
        } = event
        else {
            return Ok(Task::none());
        };
        let name = match physical_key {
            Physical::Code(c) => format!("{c:?}"),
            _ => match key {
                Key::Named(k) => format!("{k:?}"),
                Key::Character(c) => c.to_string(),
                _ => String::new(),
            },
        };
        self.handle_key(
            &name,
            modifiers.command(),
            modifiers.shift(),
            modifiers.alt(),
            text.as_deref(),
        )
    }
    pub fn handle_key(
        &mut self,
        key: &str,
        primary: bool,
        shift: bool,
        alt: bool,
        text: Option<&str>,
    ) -> Result<Task<Message>> {
        if self.composing {
            return Ok(Task::none());
        }
        let key = if key == "NumpadEnter" { "Enter" } else { key };
        #[cfg(not(target_arch = "wasm32"))]
        if self.body_active() && self.internal_ime() {
            if matches!(
                key,
                "ShiftLeft"
                    | "ShiftRight"
                    | "ControlLeft"
                    | "ControlRight"
                    | "AltLeft"
                    | "AltRight"
                    | "SuperLeft"
                    | "SuperRight"
                    | "MetaLeft"
                    | "MetaRight"
                    | "CapsLock"
            ) {
                return Ok(Task::none());
            }
            if primary || alt {
                self.commit_ime()?;
            } else if let Some(task) = self.ime_key(key, shift, text)? {
                return Ok(task);
            }
        }
        if key == "Escape" {
            return self.command(Cmd::Close);
        }
        if let Some(panel) = self.panel {
            if panel.search() {
                if key == "Enter" {
                    return self.command(Cmd::Find(shift));
                }
                if !primary {
                    return Ok(Task::none());
                }
            } else if panel == Panel::Navigate {
                if self.nav.section == Section::Body
                    && primary
                    && !alt
                    && !shift
                    && matches!(key, "KeyC" | "c" | "C")
                {
                    return self.command(Cmd::CopySource);
                }
                return self.navigator_key(key);
            } else if panel == Panel::Settings {
                if (key == "Enter" && self.menu_index.is_none()) || (primary && key == "Comma") {
                    return self.command(Cmd::Close);
                }
                return self.menu_key(panel, key, shift);
            } else if panel.dialog() && panel != Panel::Symbols {
                if key == "Enter" {
                    return self.command(Cmd::Accept);
                }
                return Ok(Task::none());
            } else {
                return self.menu_key(panel, key, shift);
            }
        }
        if key == "Enter"
            && shift
            && !primary
            && !alt
            && self.mode == Mode::Edit
            && self.draft.cell().is_some()
        {
            self.insert("\u{2028}")?;
            return Ok(Task::none());
        }
        if let Some(cmd) = shortcut(key, primary, shift, alt) {
            return self.command(cmd);
        }
        // A disabled column break must not fall through to ordinary Enter.
        if primary && shift && key == "Enter" {
            return Ok(Task::none());
        }
        if matches!(key, "PageDown" | "PageUp") {
            return self.command(Cmd::Navigate(if key == "PageDown" { 1 } else { -1 }));
        }
        if self.mode != Mode::Edit {
            match key {
                "ArrowDown" | "ArrowUp" => {
                    let scene = self.scene();
                    self.viewport.offset = scene.clamp(
                        scene.offset + Vector::new(0., if key == "ArrowDown" { 50. } else { -50. }),
                    );
                }
                "ArrowRight" => return self.command(Cmd::Navigate(1)),
                "ArrowLeft" => return self.command(Cmd::Navigate(-1)),
                "Home" => self.go(0),
                "End" => self.go(self.source().count().saturating_sub(1)),
                _ => {}
            }
            return Ok(Task::none());
        }
        // The document is stored in reading order. Translate physical arrows
        // only inside the body, after system shortcuts and dialog navigation.
        let key = if self.visible_layout().vertical {
            match key {
                "ArrowDown" => "ArrowRight",
                "ArrowUp" => "ArrowLeft",
                "ArrowLeft" => "ArrowDown",
                "ArrowRight" => "ArrowUp",
                _ => key,
            }
        } else {
            key
        };
        let pos = self.draft.focus();
        let selection = self.draft.selection();
        let body = self.draft.text();
        let line_edge = |end: bool| {
            let (n, row) = self.visible_layout().locate(pos);
            self.visible_layout().pages[n]
                .lines
                .get(row)
                .map_or(pos, |l| if end { l.end() } else { l.start() })
        };
        let next = match key {
            "ArrowLeft" | "ArrowRight" => {
                let right = key == "ArrowRight";
                Some(if !selection.is_empty() && !shift && !primary && !alt {
                    if right {
                        selection.end
                    } else {
                        selection.start
                    }
                } else if cfg!(target_os = "macos") && primary {
                    line_edge(right)
                } else {
                    adjacent(body, pos, right, primary || alt)
                })
            }
            "ArrowDown" | "ArrowUp" => {
                let down = key == "ArrowDown";
                Some(if primary {
                    if down { body.len() } else { 0 }
                } else {
                    self.visible_layout().vertical(pos, down)
                })
            }
            "Home" => Some(if primary { 0 } else { line_edge(false) }),
            "End" => Some(if primary { body.len() } else { line_edge(true) }),
            _ => None,
        };
        if let Some(next) = next {
            self.draft
                .select(if shift { self.draft.anchor() } else { next }, next);
            self.reveal();
            return Ok(Task::none());
        }
        let cell = self.draft.cell();
        match key {
            "Tab" if cell.is_some() => {
                return self.command(Cmd::Table(if shift {
                    TableEdit::Previous
                } else {
                    TableEdit::Next
                }));
            }
            "Tab" if shift => return self.command(Cmd::Format(Format::Indent(-1))),
            "Tab" => self.insert("\t")?,
            "Enter" if cell.is_some() => return self.command(Cmd::Table(TableEdit::Next)),
            "Enter" => self.insert("\n")?,
            "Backspace" | "Delete" => {
                let right = key == "Delete";
                let other = if !selection.is_empty() {
                    pos
                } else if cfg!(target_os = "macos") && primary {
                    line_edge(right)
                } else {
                    adjacent(body, pos, right, primary || alt)
                };
                if selection.is_empty() {
                    if !right
                        && self.draft.cursor().position.column == 0
                        && self.para().before != Break::None
                    {
                        return self.command(Cmd::RemoveBreak);
                    }
                    if let Some(c) = cell
                        && (other < c.text.start || other > c.text.end)
                    {
                        return self.command(Cmd::Table(if right {
                            TableEdit::Next
                        } else {
                            TableEdit::Previous
                        }));
                    }
                    if other == pos {
                        return Ok(Task::none());
                    }
                }
                self.change(|d| {
                    if selection.is_empty() {
                        d.select(pos, other);
                    }
                    d.replace("")
                })?;
            }
            _ if !primary => {
                if let Some(s) = text.filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
                {
                    self.insert(s)?;
                }
            }
            _ => {}
        }
        Ok(Task::none())
    }
    fn menu_key(&mut self, panel: Panel, key: &str, shift: bool) -> Result<Task<Message>> {
        let items = self.menu_items(panel);
        let n = items.len();
        if n == 0 {
            return Ok(Task::none());
        }
        let step = match panel {
            Panel::Ink => 7,
            Panel::Symbols => 8,
            _ => 1,
        };
        let index = self.menu_index.unwrap_or(0).min(n - 1);
        let delta = match key {
            "ArrowDown" => step,
            "ArrowUp" => -step,
            "Tab" if shift => -1,
            "ArrowLeft" => -1,
            "ArrowRight" | "Tab" => 1,
            "Home" => {
                self.menu_index = None;
                1
            }
            "End" => {
                self.menu_index = None;
                -1
            }
            "Enter" | "Space" => return self.command(items[index].cmd),
            _ => return Ok(Task::none()),
        };
        let mut next = self
            .menu_index
            .map_or(if delta < 0 { n - 1 } else { 0 }, |i| {
                (i as i32 + delta).rem_euclid(n as i32) as usize
            });
        for _ in 0..n {
            if self.available(items[next].cmd) {
                break;
            }
            next = (next as i32 + delta.signum()).rem_euclid(n as i32) as usize;
        }
        self.menu_index = Some(next);
        // Move the scroller with keyboard focus even in a short window.
        let id = if panel.dialog() { "dialog" } else { "menu" };
        let fraction = next as f32 / n.saturating_sub(1).max(1) as f32;
        Ok(iced::widget::operation::snap_to(
            id,
            iced::widget::operation::RelativeOffset { x: 0., y: fraction },
        ))
    }
}
