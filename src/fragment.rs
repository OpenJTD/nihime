//! Transfer only the selected portion of an editable document. A self-contained
//! ODT fragment carries formatting across windows. Plain text stays available
//! to other applications, and the source document, page setup and history do
//! not travel with the selection.
use crate::{
    book::{Book, Break, Run},
    draft::Draft,
    locale::{Problem, Result},
    odt,
};
use std::ops::Range;

impl Book {
    pub fn excerpt(&self, range: Range<usize>) -> Result<Book> {
        let text = self
            .text
            .get(range.clone())
            .filter(|s| !s.is_empty())
            .ok_or(Problem::Select)?;
        let mut fragment = Book::new(text);
        for r in self.readings(range.clone()) {
            if r.base.start >= range.start && r.base.end <= range.end {
                let base = r.base.start - range.start..r.base.end - range.start;
                fragment.ruby.push(crate::book::Ruby {
                    base,
                    reading: r.reading.clone(),
                    below: r.below,
                });
            }
        }
        for field in &self.references {
            if field.base.start >= range.start && field.base.end <= range.end {
                let mut r = field.clone();
                r.base = r.base.start - range.start..r.base.end - range.start;
                fragment.references.push(r);
            }
        }
        for note in &self.notes {
            if note.base.start >= range.start && note.base.end <= range.end {
                let mut n = note.clone();
                n.base = n.base.start - range.start..n.base.end - range.start;
                fragment.notes.push(n);
            }
        }
        fragment.runs[0].style = self.style(range.start);
        fragment.runs.extend(
            self.runs
                .iter()
                .filter(|r| r.at > range.start && r.at < range.end)
                .map(|r| Run {
                    at: r.at - range.start,
                    style: r.style,
                }),
        );
        let first = self.row_at(range.start);
        let last = self.row_at(range.end);
        let head_partial = range.start != self.line_start(first);
        let tail_partial = range.end != self.row_text(last).end;
        for (i, (line, para)) in text.split('\n').zip(&mut fragment.paragraphs).enumerate() {
            // A terminating LF does not select the following paragraph.
            if first + i == last && line.is_empty() {
                break;
            }
            *para = self.paragraphs[first + i].clone();
            if !line.contains('\u{fffc}') {
                para.picture = None;
            }
            if i == 0 {
                para.before = Break::None;
                para.paper = None;
            }
            if i == 0 && head_partial || first + i == last && tail_partial {
                para.table = 0;
                para.rules.clear();
                para.cell_alignments.clear();
                para.row_height = 0;
                para.shapes.clear();
            }
        }
        fragment.validate()?;
        Ok(fragment)
    }
}
impl Draft {
    pub fn copy_package(&self) -> Result<Vec<u8>> {
        odt::encode(&self.book().excerpt(self.selection())?)
    }

    pub fn paste_package(&mut self, plain: &str, bytes: &[u8]) -> Result<()> {
        let mut fragment = odt::decode(bytes)?;
        if plain.is_empty() || fragment.text != plain {
            return Err(Problem::Clipboard);
        }
        // A fragment does not carry page setup. Check it independently in
        // the destination writing direction, even if that document already
        // contains protected source properties.
        fragment.setup.vertical = self.book().setup.vertical;
        if let Some(reason) = crate::source_copy::unsupported_creation(&fragment) {
            return Err(reason);
        }
        let mut book = self.book().clone();
        let range = self.selection();
        let start = range.start;
        let end = start + plain.len();
        let first = book.row_at(start);
        let last = book.row_at(range.end);
        let has_head = start != book.line_start(first);
        let has_tail = range.end != book.row_text(last).end;
        let in_table = book.paragraphs[first].table != 0;
        if in_table
            && fragment
                .paragraphs
                .iter()
                .any(|p| p.table != 0 || p.picture.is_some() || !p.shapes.is_empty())
        {
            return Err(Problem::Table);
        }
        let suffix = book.style(range.end);
        book.replace(range, plain, fragment.style(0))?;
        let k = book.references.partition_point(|r| r.base.end <= start);
        book.references.splice(
            k..k,
            fragment.references.into_iter().map(|mut r| {
                r.base = r.base.start + start..r.base.end + start;
                r
            }),
        );
        if !book.notes.is_empty() && !fragment.notes.is_empty() {
            return Err(Problem::JtdNote);
        }
        let k = book.notes.partition_point(|n| n.base.end <= start);
        book.notes.splice(
            k..k,
            fragment.notes.into_iter().map(|mut n| {
                n.base = n.base.start + start..n.base.end + start;
                n
            }),
        );
        let insert = book.ruby.partition_point(|r| r.base.end <= start);
        book.ruby.splice(
            insert..insert,
            fragment.ruby.into_iter().map(|mut r| {
                r.base = r.base.start + start..r.base.end + start;
                r
            }),
        );
        // Preserve the destination's style immediately after the inserted runs,
        // even when replace() coalesced it with the first style of the fragment.
        let a = book.runs.partition_point(|r| r.at < start);
        let b = book.runs.partition_point(|r| r.at <= end);
        let tail = (end < book.text.len()).then_some(Run {
            at: end,
            style: suffix,
        });
        book.runs.splice(
            a..b,
            fragment
                .runs
                .iter()
                .filter(|r| r.at < plain.len())
                .map(|r| Run {
                    at: start + r.at,
                    style: r.style,
                })
                .chain(tail),
        );
        book.runs.dedup_by(|next, prev| next.style == prev.style);
        let offset = book
            .paragraphs
            .iter()
            .map(|p| p.table)
            .max()
            .unwrap_or_default();
        let final_index = fragment.paragraphs.len() - 1;
        for (i, mut p) in fragment.paragraphs.into_iter().enumerate() {
            if i == final_index && plain.ends_with('\n') {
                break;
            }
            let dest = &mut book.paragraphs[first + i];
            if in_table || i == 0 && has_head || i == final_index && has_tail {
                if let Some(pic) = p.picture {
                    if dest.picture.is_some() {
                        return Err(Problem::Image);
                    }
                    dest.picture = Some(pic);
                }
                continue;
            }
            if i == 0 {
                p.before = dest.before;
                p.paper = dest.paper;
            }
            if p.table != 0 {
                p.table = p.table.checked_add(offset).ok_or(Problem::Table)?;
            }
            *dest = p;
        }
        self.apply(book, end, end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::book::{Align, Format, Picture};
    #[test]
    fn round_trip_preserves_only_selected_content() {
        let mut b = Book::new("outside\n東京都\n한글 123\nprivate");
        b.header = "unselected".into();
        b.footer = "private".into();
        let start = b.text.find('東').unwrap();
        let end = b.text.find("\nprivate").unwrap();
        b.format(start..end, Format::AlignCenter).unwrap();
        b.format(start..start + 3, Format::Bold).unwrap();
        b.format(end - 3..end, Format::Ink(0xabbaaa)).unwrap();
        let mut source = Draft::from_book(b);
        source.select(end, start);
        let bytes = source.copy_package().unwrap();
        let selection = odt::decode(&bytes).unwrap();
        assert_eq!(selection.text, "東京都\n한글 123");
        assert!(selection.header.is_empty() && selection.footer.is_empty());
        let mut target = Draft::new("keep\n\nafter");
        target.select(5, 5);
        target.paste_package(source.selected(), &bytes).unwrap();
        assert_eq!(target.text(), "keep\n東京都\n한글 123\nafter");
        assert!(target.book().style(5).bold);
        assert!(!target.book().style(8).bold);
        assert_eq!(target.book().style(target.focus() - 2).color, 0xabbaaa);
        assert_eq!(
            target.book().style(target.focus()).color,
            crate::book::Style::default().color
        );
        assert_eq!(target.book().paragraphs[2].align, Align::Center);
        assert!(target.undo());
        assert_eq!(target.text(), "keep\n\nafter");
        assert!(target.paste_package("altered", &bytes).is_err());
        assert!(target.paste_package("x", b"corrupt").is_err());
        assert_eq!(target.text(), "keep\n\nafter");
    }
    #[test]
    fn imported_properties_do_not_unlock_unsupported_paste() {
        let mut source = Book::new("paint");
        source.runs[0].style.fill = Some(0xabbaaa);
        let mut old = Book::new("keep");
        old.setup.columns = 2;
        let mut draft = Draft::from_book(old.clone());
        let result = draft.paste_package("paint", &odt::encode(&source).unwrap());
        assert_eq!(result, Err(Problem::JtdDecoration));
        assert_eq!(*draft.book(), old);
        assert!(!draft.can_undo());
        draft
            .paste_package("ok", &odt::encode(&Book::new("ok")).unwrap())
            .unwrap();
        assert_eq!(draft.book().setup.columns, 2);
    }

    #[test]
    fn anchored_shapes_travel_only_with_the_whole_paragraph() {
        let mut b = Book::new("left right");
        b.paragraphs[0].shapes.push(crate::book::TEST_SHAPE);
        assert!(b.excerpt(0..4).unwrap().paragraphs[0].shapes.is_empty());
        assert!(b.excerpt(5..10).unwrap().paragraphs[0].shapes.is_empty());
        assert_eq!(
            b.excerpt(0..10).unwrap().paragraphs[0].shapes,
            b.paragraphs[0].shapes
        );
    }
    #[test]
    fn table_and_image_are_independent_of_other_rows() {
        let mut d = Draft::new("private");
        d.insert_table(2, 3).unwrap();
        d.replace("名称").unwrap();
        let at = d.text().find("private").unwrap();
        d.select(at, at);
        let png = resvg::tiny_skia::Pixmap::new(33, 15)
            .unwrap()
            .encode_png()
            .unwrap();
        d.insert_picture(Picture::parse(png.into()).unwrap())
            .unwrap();
        d.select(0, d.text().find("private").unwrap());
        let mut target = Draft::new("");
        target
            .paste_package(d.selected(), &d.copy_package().unwrap())
            .unwrap();
        assert_eq!(target.book().table_at(0, 0).unwrap().columns, 3);
        assert!(target.book().paragraphs[2].picture.is_some());
        assert!(!target.text().contains("private"));
    }
}
