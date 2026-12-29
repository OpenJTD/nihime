//! The desktop and browser keep a single edit history, including page settings.
use crate::{
    book::{Book, Format, Style},
    locale::{Problem, Result},
};
use iced::widget::text_editor::{Cursor, Position};
use std::{collections::VecDeque, ops::Range, sync::Arc};

const START: Cursor = Cursor {
    position: Position { line: 0, column: 0 },
    selection: None,
};
const MAX_CHANGES: usize = 128;
const MAX_BYTES: usize = 24 * 1024 * 1024;

#[derive(Clone)]
struct Snapshot {
    // Separate from the serialized Book and visible ruby.
    #[cfg(not(target_arch = "wasm32"))]
    confirmed: nihime_ime::DocumentDictionary,
    book: Arc<Book>,
    cursor: Cursor,
}

#[derive(Clone)]
pub struct Draft {
    current: Snapshot,
    saved: Arc<Book>,
    undo: VecDeque<Snapshot>,
    redo: Vec<Snapshot>,
    history_bytes: usize,
    typing: Option<Style>,
    pub characters: usize,
}

pub fn pos(text: &str, offset: usize) -> Position {
    let prefix = &text[..text.floor_char_boundary(offset.min(text.len()))];
    Position {
        line: prefix.matches('\n').count(),
        column: prefix.rsplit('\n').next().unwrap_or("").len(),
    }
}

pub fn offset(text: &str, p: Position) -> usize {
    let start = if p.line == 0 {
        0
    } else {
        text.match_indices('\n')
            .nth(p.line - 1)
            .map_or(text.len(), |(i, _)| i + 1)
    };
    let row = text[start..].split('\n').next().unwrap_or("");
    start + row.floor_char_boundary(p.column.min(row.len()))
}
pub fn cursor(text: &str, a: usize, b: usize) -> Cursor {
    Cursor {
        position: pos(text, b),
        selection: (a != b).then(|| pos(text, a)),
    }
}

impl Draft {
    pub fn new(text: &str) -> Self {
        Self::from_book(Book::new(text))
    }
    pub fn from_book(book: Book) -> Self {
        let saved = Arc::new(book);
        Self {
            characters: count(&saved.text),
            current: Snapshot {
                #[cfg(not(target_arch = "wasm32"))]
                confirmed: Default::default(),
                book: saved.clone(),
                cursor: START,
            },
            saved,
            undo: VecDeque::new(),
            redo: Vec::new(),
            history_bytes: 0,
            typing: None,
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn remember_conversion(&mut self, start: usize, reading: &str, word: &str) {
        if self.text().get(start..start.saturating_add(word.len())) == Some(word) {
            self.current.confirmed.record(start, reading, word);
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn conversion_entries(&self, sel: Range<usize>) -> impl Iterator<Item = (&str, &str)> {
        self.current
            .confirmed
            .entries(self.text(), sel, &self.book().ruby, |r| {
                (r.base.clone(), &r.reading)
            })
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn dictionary(&self) -> &nihime_ime::DocumentDictionary {
        &self.current.confirmed
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn restore_dictionary(&mut self, data: &[u8], identity: &str) -> std::io::Result<()> {
        self.current.confirmed =
            nihime_ime::DocumentDictionary::decode(data, identity, self.text())?;
        Ok(())
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn edited_conversions(&self, next: &str) -> nihime_ime::DocumentDictionary {
        if self.dictionary().is_empty() || next == self.text() {
            return self.dictionary().clone();
        }
        let (start, end, after) = self.book().edit_span(next, self.selection());
        self.dictionary().edited(start, end, after)
    }
    pub fn book(&self) -> &Book {
        &self.current.book
    }
    #[cfg(target_arch = "wasm32")]
    pub fn shared_book(&self) -> Arc<Book> {
        self.current.book.clone()
    }
    pub fn text(&self) -> &str {
        &self.book().text
    }
    pub fn cursor(&self) -> Cursor {
        self.current.cursor
    }
    pub fn move_to(&mut self, c: Cursor) {
        if self.cursor() != c {
            self.typing = None;
        }
        self.current.cursor = c;
    }
    pub fn select(&mut self, a: usize, b: usize) {
        self.move_to(cursor(self.text(), a, b));
    }
    pub fn focus(&self) -> usize {
        offset(self.text(), self.cursor().position)
    }
    pub fn anchor(&self) -> usize {
        offset(
            self.text(),
            self.cursor().selection.unwrap_or(self.cursor().position),
        )
    }
    pub fn selection(&self) -> Range<usize> {
        let (a, b) = (self.anchor(), self.focus());
        a.min(b)..a.max(b)
    }
    pub fn selected(&self) -> &str {
        &self.text()[self.selection()]
    }
    pub fn set_link(&mut self, address: &str) -> Result<()> {
        use crate::book::{Reference, StoredField};
        let url = address.trim();
        let mut b = self.book().clone();
        let mut base = self.selection();
        if let Some(link) = b.reference_at(base.start).filter(|f| {
            matches!(f.kind, StoredField::Link(_)) && (base.is_empty() || f.base == base)
        }) {
            base = link.base.clone();
            b.references.retain(|r| r.base != base);
            if url.is_empty() {
                return self.apply(b, base.start, base.end);
            }
        }
        if !StoredField::web_address(url) {
            return Err(Problem::Link);
        }
        if base.is_empty() {
            b.replace(base.clone(), url, self.style())?;
            base.end += url.len();
        }
        let i = b.references.partition_point(|f| f.base.start < base.start);
        b.references.insert(
            i,
            Reference {
                base: base.clone(),
                kind: StoredField::Link(url.to_string()),
            },
        );
        self.apply(b, base.start, base.end)
    }
    pub fn set_note(&mut self, value: &str) -> Result<()> {
        use crate::book::{Footnote, Script};
        let value = value.trim();
        let at = self.focus();
        let mut book = self.book().clone();
        if let Some(target) = book.note_at(at) {
            let base = target.base.clone();
            if value.is_empty() {
                book.replace(base.clone(), "", Style::default())?;
                return self.apply(book, base.start, base.start);
            }
            let i = book.notes.partition_point(|n| n.base.start < base.start);
            book.notes[i].text = value.to_owned();
            return self.push(book, self.cursor());
        }
        if value.is_empty()
            || book
                .ruby
                .iter()
                .any(|r| r.base.start < at && at < r.base.end)
        {
            return Err(Problem::Note);
        }
        if !book.notes.is_empty() {
            return Err(Problem::JtdNote);
        }
        let marker = "*1";
        let mut style = self.style();
        style.script = Script::Super;
        style.combine = crate::book::Combine::None;
        book.replace(at..at, marker, style)?;
        let end = at + marker.len();
        book.notes.push(Footnote {
            base: at..end,
            text: value.to_owned(),
        });
        self.apply(book, end, end)
    }
    pub fn set_reading(&mut self, reading: &str) -> Result<()> {
        self.set_reading_at(reading, false)
    }
    pub fn set_reading_at(&mut self, reading: &str, below: bool) -> Result<()> {
        let base = self.selection();
        if base.is_empty() || self.selected().contains(['\t', '\n', '\u{fffc}']) {
            return Err(Problem::Ruby);
        }
        let mut b = self.book().clone();
        b.ruby
            .retain(|r| r.base.end <= base.start || r.base.start >= base.end);
        let reading = reading.trim();
        if !reading.is_empty() {
            let i = b.ruby.partition_point(|r| r.base.end <= base.start);
            b.ruby.insert(
                i,
                crate::book::Ruby {
                    base,
                    reading: reading.to_owned(),
                    below,
                },
            );
        }
        self.push(b, self.cursor())
    }
    pub fn style(&self) -> Style {
        let r = self.selection();
        if r.is_empty() {
            self.typing
                .unwrap_or_else(|| self.book().insert_style(r.start))
        } else {
            self.book().style(r.start)
        }
    }
    pub fn dirty(&self) -> bool {
        self.current.book != self.saved
    }
    pub fn mark_saved(&mut self) {
        self.saved = self.current.book.clone();
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn line_column(&self) -> (usize, usize) {
        let p = self.cursor().position;
        let end = self.focus();
        (
            p.line + 1,
            self.text()[..end]
                .rsplit('\n')
                .next()
                .unwrap_or("")
                .chars()
                .count()
                + 1,
        )
    }
    pub fn commit(&mut self, text: String, position: Cursor) -> Result<()> {
        if text == self.text() {
            self.move_to(position);
            return Ok(());
        }
        let mut book = self.book().clone();
        book.update_text(&text, self.selection(), self.typing)?;
        self.push(book, position)
    }
    pub fn replace(&mut self, text: &str) -> Result<()> {
        let r = self.selection();
        let at = r.start + text.len();
        let mut b = self.book().clone();
        b.replace(r, text, self.style())?;
        self.apply(b, at, at)
    }
    pub fn apply(&mut self, b: Book, a: usize, z: usize) -> Result<()> {
        let c = cursor(&b.text, a, z);
        self.push(b, c)
    }
    pub fn can_group_digits(&self) -> bool {
        self.book().can_group_digits(self.selection())
    }

    pub fn format(&mut self, cmd: Format) -> Result<()> {
        let range = self.selection();
        if cmd == Format::DigitPair && range.is_empty() {
            return Err(Problem::JtdDigits);
        }
        if cmd.character() && range.is_empty() {
            let mut s = self.style();
            cmd.apply(s, &mut s);
            self.typing = Some(s);
            return Ok(());
        }
        let mut b = self.book().clone();
        b.format(range, cmd)?;
        self.push(b, self.cursor())
    }
    fn push(&mut self, mut book: Book, cursor: Cursor) -> Result<()> {
        book.validate()?;
        if book
            .paragraphs
            .iter()
            .any(|p| p.table != 0 || p.picture.is_some())
        {
            book.normalize_structural_styles();
            book.validate()?;
        }
        if self.book() == &book {
            self.move_to(cursor);
            return Ok(());
        }
        self.characters = count(&book.text);
        self.redo.clear();
        self.history_bytes += self.book().cost();
        #[cfg(not(target_arch = "wasm32"))]
        let confirmed = self.edited_conversions(&book.text);
        self.undo.push_back(std::mem::replace(
            &mut self.current,
            Snapshot {
                #[cfg(not(target_arch = "wasm32"))]
                confirmed,
                book: Arc::new(book),
                cursor,
            },
        ));
        // Keep the most recent undo even when one snapshot exceeds the soft budget.
        while (self.history_bytes > MAX_BYTES && self.undo.len() > 1)
            || self.undo.len() > MAX_CHANGES
        {
            self.history_bytes -= self
                .undo
                .pop_front()
                .expect("history is nonempty")
                .book
                .cost();
        }
        self.typing = None;
        Ok(())
    }
    pub fn undo(&mut self) -> bool {
        let Some(previous) = self.undo.pop_back() else {
            return false;
        };
        self.history_bytes -= previous.book.cost();
        self.redo
            .push(std::mem::replace(&mut self.current, previous));
        self.characters = count(self.text());
        self.typing = None;
        true
    }
    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        self.history_bytes += self.book().cost();
        self.undo
            .push_back(std::mem::replace(&mut self.current, next));
        self.characters = count(self.text());
        self.typing = None;
        true
    }

    pub fn find(&mut self, term: &str, previous: bool) -> Result<()> {
        if term.is_empty() {
            return Err(Problem::Input);
        }
        let r = self.selection();
        let s = self.text();
        let index = if previous {
            s[..r.start].rfind(term).or_else(|| s.rfind(term))
        } else {
            s[r.end..]
                .find(term)
                .map(|n| n + r.end)
                .or_else(|| s.find(term))
        }
        .ok_or(Problem::NoMatch)?;
        self.select(index, index + term.len());
        Ok(())
    }

    pub fn replace_all(&mut self, term: &str, replacement: &str) -> Result<usize> {
        if term.is_empty() {
            return Err(Problem::Input);
        }
        let matches = self
            .text()
            .match_indices(term)
            .map(|(at, _)| at)
            .collect::<Vec<_>>();
        if matches.is_empty() {
            return Err(Problem::NoMatch);
        }
        if matches.len() > 10_000
            || self.text().len() - term.len() * matches.len()
                + replacement.len().saturating_mul(matches.len())
                > crate::document::MAX_TEXT
        {
            return Err(Problem::TooComplex);
        }
        let mut book = self.book().clone();
        for &start in matches.iter().rev() {
            book.replace(start..start + term.len(), replacement, book.style(start))?;
        }
        self.apply(book, matches[0], matches[0] + replacement.len())?;
        Ok(matches.len())
    }
}
fn count(text: &str) -> usize {
    text.chars().filter(|&c| c != '\n').count()
}

#[cfg(any(target_arch = "wasm32", test))]
pub fn from_dom(text: &str, anchor: usize, focus: usize) -> Cursor {
    fn position(s: &str, mut units: usize) -> Position {
        let mut p = START.position;
        for c in s.chars() {
            if units < c.len_utf16() {
                break;
            }
            units -= c.len_utf16();
            if c == '\n' {
                p.line += 1;
                p.column = 0;
            } else {
                p.column += c.len_utf8();
            }
        }
        p
    }
    Cursor {
        position: position(text, focus),
        selection: (anchor != focus).then(|| position(text, anchor)),
    }
}

#[cfg(any(target_arch = "wasm32", test))]
pub fn to_dom(text: &str, cursor: Cursor) -> (usize, usize) {
    fn offset(s: &str, p: Position) -> usize {
        let mut units = 0;
        for (i, line) in s.split('\n').enumerate() {
            if i == p.line {
                return units
                    + line[..line.floor_char_boundary(p.column)]
                        .encode_utf16()
                        .count();
            }
            units += line.encode_utf16().count() + 1;
        }
        s.encode_utf16().count()
    }
    let focus = offset(text, cursor.position);
    (cursor.selection.map_or(focus, |p| offset(text, p)), focus)
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::widget::text_editor::{Action, Content, Edit};

    #[test]
    fn ime_commit_is_one_change_and_redo_tracks_saved_text() {
        let mut draft = Draft::new("駅");
        let mut editor = Content::<iced::Renderer>::with_text(draft.text());
        editor.perform(Action::Edit(Edit::Paste("京都".to_string().into())));
        draft.commit(editor.text(), editor.cursor()).unwrap();
        assert_eq!(draft.text(), "京都駅");
        assert_eq!(draft.cursor().position.column, 6);
        assert_eq!(draft.line_column(), (1, 3));
        assert!(draft.dirty());
        draft.mark_saved();
        assert!(draft.undo());
        assert_eq!(draft.text(), "駅");
        assert!(draft.dirty());
        assert!(draft.redo());
        assert!(!draft.dirty());
        draft.undo();
        draft.commit("大阪駅".into(), START).unwrap();
        assert!(!draft.can_redo());
    }

    #[test]
    fn dom_selection_round_trips_supplementary_characters_and_direction() {
        let text = "𠮷野\nさくら";
        for pair in [(0, 0), (2, 3), (6, 2), (7, 7)] {
            let cursor = from_dom(text, pair.0, pair.1);
            assert_eq!(to_dom(text, cursor), pair);
        }
        assert_eq!(from_dom(text, 2, 2).position.column, 4);
        let mut editor = Content::<iced::Renderer>::with_text(text);
        editor.move_to(from_dom(text, 6, 2));
        assert_eq!(editor.selection().as_deref(), Some("野\nさく"));
    }

    #[test]
    fn digit_pairs_require_vertical_text_and_exactly_two_ascii_digits() {
        let mut b = Book::new("12A３");
        assert_eq!(b.format(0..2, Format::DigitPair), Err(Problem::JtdDigits));
        b.setup.vertical = true;
        let mut d = Draft::from_book(b.clone());
        for (a, z) in [(0, 0), (0, 1), (0, 3), (1, 3), (3, 6)] {
            d.select(a, z);
            assert!(!d.can_group_digits());
            assert_eq!(d.format(Format::DigitPair), Err(Problem::JtdDigits));
            assert_eq!(d.book(), &b);
            assert!(!d.can_undo());
        }
        d.select(0, 2);
        assert!(d.can_group_digits());
        d.format(Format::DigitPair).unwrap();
        assert_eq!(d.book().style(0).combine, crate::book::Combine::Letters);
        d.format(Format::DigitPair).unwrap();
        assert_eq!(d.book(), &b);
    }

    #[test]
    fn paragraph_formatting_cannot_change_a_table_inside_a_selection() {
        let mut b = Book::new("before\nA\tB\nafter");
        b.paragraphs[1].table = 1;
        let mut d = Draft::from_book(b.clone());
        d.select(0, d.text().len());
        for cmd in [
            Format::Leading(200),
            Format::LeadingBy(5),
            Format::Indent(1),
            Format::First(100),
            Format::After(100),
        ] {
            assert_eq!(d.format(cmd), Err(Problem::JtdTable));
            assert_eq!(d.book(), &b);
            assert!(!d.can_undo());
        }
        d.select(7, 7);
        d.format(Format::Pitch(820)).unwrap();
        assert_eq!(d.book().paragraphs[1].pitch, Some(820));
    }

    #[test]
    fn rejected_edit_leaves_history_and_text_alone() {
        let mut draft = Draft::new("空\n庭");
        assert!(
            draft
                .commit("あ".repeat(crate::document::MAX_TEXT / 3 + 1), START)
                .is_err()
        );
        assert_eq!(draft.characters, 2);
        assert_eq!(draft.text(), "空\n庭");
        assert!(!draft.dirty() && !draft.can_undo());
    }
}

#[cfg(test)]
mod rich_tests {
    use super::*;
    #[test]
    fn repeated_korean_chars_and_ime_preserve_run_boundaries() {
        let mut d = Draft::new("가가京都");
        d.select(3, 6);
        d.format(Format::Bold).unwrap();
        d.select(3, 3);
        d.commit("가가가京都".into(), cursor("가가가京都", 6, 6))
            .unwrap();
        assert!(!d.book().style(3).bold);
        assert!(d.book().style(6).bold);
        assert!(!d.book().style(9).bold);
        d.undo();
        assert!(d.book().style(3).bold);
        d.undo();
        assert!(!d.dirty());
        d.select(0, 0);
        d.format(Format::Underline).unwrap();
        d.replace("神戸").unwrap();
        assert!(d.book().style(3).underline);
        assert!(!d.book().style(6).underline);
    }
    #[test]
    fn reverse_search_and_one_step_replace_all() {
        let mut d = Draft::new("서울에서 東京까지\n東京에서 大阪까지");
        d.find("東京", true).unwrap();
        assert_eq!(d.line_column().0, 2);
        d.find("東京", false).unwrap();
        assert_eq!(d.line_column().0, 1);
        d.format(Format::Italic).unwrap();
        assert_eq!(d.replace_all("東京", "교토").unwrap(), 2);
        assert_eq!(d.text(), "서울에서 교토까지\n교토에서 大阪까지");
        d.undo();
        assert_eq!(d.selected(), "東京");
        assert!(d.style().italic);
    }
}
