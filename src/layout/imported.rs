//! Source measurements for editing. Keep them out of the content model:
//! they do not create explicit line spacing, borders or manual page breaks.
use super::*;
use rjtd_model::{Document, DocumentCore};

pub(crate) enum Imported {
    Grid(Grid),
    Rows(Box<measured::Rows>),
    Recorded(Box<recorded::Plan>),
    Image(Box<recorded::ImageLine>),
    Poster(Setup),
}

impl Imported {
    pub(crate) fn read(core: &DocumentCore, book: &Book, paired: Option<usize>) -> Option<Self> {
        let doc = core.document();
        if doc.compact_page_setup().is_some() {
            return None;
        }
        // A graphic-only sheet has no editable characters to map.
        // A recovery document with an empty body is not evidence of artwork.
        if book.text.is_empty()
            && doc.blocks().is_empty()
            && core.page_count() == 1
            && doc.metadata().saved_logical_page_count_candidate() == Some(1)
            && !doc.object_stream_candidates().is_empty()
            && let Ok(svg) = core.render_page_svg(0)
            && svg.contains(r#"<g class="rjtd-poster" "#)
        {
            return Some(Self::Poster(book.setup));
        }
        if let Some(image) = recorded::ImageLine::read(core, book) {
            return Some(Self::Image(Box::new(image)));
        }
        Grid::read(doc, book)
            .map(Self::Grid)
            .or_else(|| measured::Rows::read(core, book, paired).map(|r| Self::Rows(Box::new(r))))
            .or_else(|| recorded::Plan::read(core, book).map(|p| Self::Recorded(Box::new(p))))
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Grid {
    setup: Setup,
    first: usize,
    rows: usize,
    pub(super) pitch: f32,
    pub(super) column: f32,
    pub(super) inset: f32,
}

impl Grid {
    // A single two-column grid after a page turn. The fixed84 entry
    // includes an end row. Require the last offset to agree with every
    // projected line, including all body paragraphs above the table.
    fn read(doc: &Document, b: &Book) -> Option<Self> {
        if b.setup.vertical || b.setup.columns != 1 || b.paragraphs.get(1)?.before != Break::Page {
            return None;
        }
        let first = b.paragraphs.iter().position(|p| p.table != 0)?;
        let rows = b.paragraphs.len().checked_sub(first)?;
        if first < 2 || rows < 2 || doc.metadata().saved_logical_page_count_candidate()? != 2 {
            return None;
        }
        let [marks] = doc.page_marks() else {
            return None;
        };
        let (prev, page) = (marks.entries().first()?, marks.entries().get(1)?);
        let words = page.u16_fields();
        let pitch = *words.get(10)?;
        let count = b.paragraphs.len() - 1;
        if marks.family() != "fixed84"
            || words.len() != 42
            || page.line_start()? != prev.line_end()?.checked_add(1)?
            || page.line_end()?.checked_sub(page.line_start()?)? as usize != count
            || words[13] != doc.default_font_size_mm100_candidate()?
            || !(words[13].max(100)..=5000).contains(&pitch)
            || words[17..19] != [pitch, pitch]
            || prev.u16_fields().get(26) != Some(&pitch)
            || [words[25], words[26]] != [0, pitch.checked_mul(u16::try_from(count).ok()?)?]
        {
            return None;
        }
        // The third descriptor is the unoccupied remainder of the line.
        // Accept matching bounds on every row, with no painted grid in
        // the editable projection. Do not generalize this to other grids.
        let mut cells = doc
            .document_text_flow()?
            .events()
            .iter()
            .filter(|e| e.record_class() == Some(48))
            .map(|e| e.raw_words());
        let [28, 48, 12, 0, 0, span, 255, 0, 12, 0, 48, 31] = *cells.next()? else {
            return None;
        };
        let mut geometry = None;
        for _ in 0..rows {
            let [28, 48, 12, 0, pad, stop, 0, 0, 12, 0, 48, 31] = *cells.next()? else {
                return None;
            };
            let [28, 48, 12, 0, next, end, 0, 0, 12, 0, 48, 31] = *cells.next()? else {
                return None;
            };
            let [28, 48, 12, 0, tail, total, 255, 0, 12, 0, 48, 31] = *cells.next()? else {
                return None;
            };
            if total != span
                || pad == 0
                || pad.checked_mul(2)? >= stop
                || stop.checked_add(pad)? != next
                || stop.checked_mul(2)? != end
                || end.checked_add(pad)? != tail
                || tail >= total
                || *geometry.get_or_insert((pad, stop, total)) != (pad, stop, total)
            {
                return None;
            }
        }
        if cells.next().is_some() {
            return None;
        }
        let (pad, stop, total) = geometry?;
        let grid = Self {
            setup: b.setup,
            first,
            rows,
            pitch: f32::from(pitch) * 96. / 2540.,
            column: f32::from(stop) / f32::from(total),
            inset: f32::from(pad) / f32::from(total),
        };
        let [l, r, _, _] = b.setup.edges();
        let usable = b.setup.dimensions().0 - l - r;
        (usable * (grid.column - 2. * grid.inset) >= 19.
            && grid.matches(b)
            && b.paragraphs[first..].iter().all(|p| p.rules.is_empty()))
        .then_some(grid)
    }

    pub(super) fn matches(&self, b: &Book) -> bool {
        self.setup == b.setup
            && b.paragraphs.len() == self.first + self.rows
            && b.paragraphs
                .iter()
                .zip(b.text.split('\n'))
                .enumerate()
                .all(|(i, (p, s))| {
                    p.paper.is_none()
                        && p.picture.is_none()
                        && p.shapes.is_empty()
                        && p.before == if i == 1 { Break::Page } else { Break::None }
                        && if i < self.first {
                            p.table == 0
                        } else {
                            p.table == b.paragraphs[self.first].table
                                && p.table != 0
                                && p.merges.is_empty()
                                && s.matches('\t').count() == 1
                        }
                })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poster_stays_behind_new_text_on_the_same_paper() {
        let mut b = Book::new("題\n次");
        b.paragraphs[1].before = Break::Page;
        let art = Imported::Poster(b.setup);
        let layout = Layout::for_edit(&b, Some(&art)).unwrap();
        assert!(layout.measured);
        assert_eq!(layout.pages.len(), 2);
        b.setup.landscape = true;
        assert!(!Layout::for_edit(&b, Some(&art)).unwrap().measured);
    }

    #[test]
    fn recorded_grid_uses_its_inset_until_the_structure_changes() {
        let mut b = Book::new("表紙\n本文\n甲\t乙\n丙\t丁");
        b.paragraphs[1].before = Break::Page;
        for p in &mut b.paragraphs[2..] {
            p.table = 1;
        }
        let grid = Imported::Grid(Grid {
            setup: b.setup,
            first: 2,
            rows: 2,
            pitch: 24.,
            column: 0.25,
            inset: 0.01,
        });
        let layout = Layout::for_edit(&b, Some(&grid)).unwrap();
        assert!(layout.measured);
        let row = &layout.pages[1];
        assert_eq!(row.grid.len(), 4);
        assert!(row.lines.iter().all(|l| l.source_em.is_some()));
        assert!(
            row.grid
                .iter()
                .all(|c| c.rule.is_some_and(|r| r.edges == 0))
        );
        let area = layout.width - layout.edges[0] - layout.edges[1];
        assert!((row.grid[0].w - area * 0.25).abs() < 0.01);
        assert!((row.lines[1].stops[0].x - row.grid[0].x - area * 0.01).abs() < 0.01);
        b.paragraphs[1].before = Break::None;
        assert!(!Layout::for_edit(&b, Some(&grid)).unwrap().measured);
    }
}
