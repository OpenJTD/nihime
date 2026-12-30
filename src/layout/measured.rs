//! Reuse the model's measured columns and report rows without turning
//! automatic wraps or blank sheets into paragraph properties in the file.
use super::*;
use rjtd_model::{Block, DocumentCore};
mod diagram;

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Rect {
    page_index: usize,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

// Read only the provenance of text runs. Matching strings in a debug
// diagnostic or a document's own text do not qualify it for placement.
fn source_plan(tree: &str, vertical: bool) -> bool {
    #[derive(serde::Deserialize)]
    struct Page {
        root: Root,
    }
    #[derive(serde::Deserialize)]
    struct Root {
        ops: Vec<Op>,
    }
    #[derive(serde::Deserialize)]
    struct Op {
        #[serde(rename = "type")]
        kind: String,
        #[serde(rename = "sourceLineBasis")]
        basis: Option<String>,
    }
    let Ok(page) = serde_json::from_str::<Page>(tree) else {
        return false;
    };
    let mut known = false;
    for op in page.root.ops {
        if op.kind != "textRun" {
            continue;
        }
        match op.basis.as_deref() {
            Some(
                "indexed-vertical-column-candidate"
                | "vertical-pitch-reflow-candidate"
                | "vertical-manuscript-candidate",
            ) if vertical => known = true,
            Some(
                "legacy-ruled-sheet-candidate"
                | "legacy-source-line-candidate"
                | "mixed-size-heading-reflow-candidate"
                | "named-paragraph-spacing-candidate"
                | "indexed-report-row-candidate"
                | "report-row-reflow-candidate",
            ) if !vertical => known = true,
            Some(_) => return false,
            None => (),
        }
    }
    known
}

#[derive(Clone)]
struct Slot {
    page: usize,
    bytes: Range<usize>,
    inline: f32,
    top: f32,
    em: f32,
    step: f32,
    units: usize,
}

pub(crate) struct Rows {
    source: Book,
    pages: usize,
    paired: Option<usize>,
    diagram: bool,
    slots: Vec<Slot>,
}

// Same half-column convention as the model's selection coordinates.
// Character addressing is independent of UTF-16 source offsets and
// extended grapheme clusters are never broken into separate caret stops.
pub(super) fn units(text: &str) -> usize {
    text.chars()
        .map(|c| match c {
            '\t' => 4,
            _ if c.is_ascii() => 1,
            _ => 2,
        })
        .sum()
}

impl<'a> Builder<'a> {
    pub(super) fn measured(book: &'a Book, pages: usize) -> Self {
        let mut b = Self::new(book);
        b.layout.pages = (0..pages)
            .map(|_| Sheet {
                width: b.layout.width,
                height: b.layout.height,
                vertical: b.layout.vertical,
                ..Sheet::default()
            })
            .collect();
        b.layout.measured = true;
        b
    }

    pub(super) fn measured_line(
        &mut self,
        bytes: Range<usize>,
        top: f32,
        em: f32,
    ) -> Result<Option<Line>> {
        let mut lines = self.wrap(bytes, f32::MAX / 2., &Para::default(), Align::Left)?;
        if lines.len() != 1 {
            return Ok(None);
        }
        let mut line = lines.remove(0);
        line.height = em;
        line.source_em = Some(em);
        line.reading_space = 0.;
        line.below_space = 0.;
        line.emphasis_space = 0.;
        line.top = top;
        Ok(Some(line))
    }
}

impl Rows {
    pub(super) fn read(core: &DocumentCore, book: &Book, paired: Option<usize>) -> Option<Self> {
        let doc = core.document();
        let pages = core.page_count() as usize;
        let logical = doc.metadata().saved_logical_page_count_candidate()? as usize;
        let paired = paired.filter(|_| book.setup.landscape);
        // A landscape sheet can carry two sets of recorded positions even
        // when the engine cannot identify the panel boundaries. A complete
        // row map still preserves the positions, not a second page number.
        if !(logical == pages || (book.setup.landscape && logical.div_ceil(2) == pages))
            || !pages_fit(pages)
            || book.text.is_empty()
            || book.cost() > 16 * 1024 * 1024
            || !book.notes.is_empty()
            || book.setup.columns != 1
            || book.paragraphs.iter().any(|p| {
                p.table != 0
                    || p.picture.is_some()
                    || !p.shapes.is_empty()
                    || p.paper.is_some()
                    || p.list != List::None
            })
        {
            return None;
        }
        let layout = core.page_layout();
        let (w, h) = book.setup.dimensions();
        if (w - layout.width_px()).abs() > 1. || (h - layout.height_px()).abs() > 1. {
            return None;
        }
        if pages == 1
            && !book.setup.vertical
            && doc
                .object_stream_candidates()
                .iter()
                .any(|c| !c.fdm_index_entry_candidates().is_empty())
            && let Some(diagram) = diagram::read(core, book)
        {
            return Some(diagram);
        }
        let mut count = 0;
        for page in 0..core.page_count() {
            count += core.page_text_lines(page).ok()?.len();
            if count > 65536 {
                return None;
            }
        }
        let Block::Paragraph(last) = doc.blocks().last()? else {
            return None;
        };
        let len = last
            .visible_text_fragments()
            .map(|s| s.chars().count())
            .sum::<usize>();
        let selection = core
            .get_selection_rects(
                0,
                0,
                0,
                u32::try_from(doc.blocks().len().checked_sub(1)?).ok()?,
                u32::try_from(len).ok()?,
            )
            .ok()?;
        let rects: Vec<Rect> = serde_json::from_str(&selection).ok()?;
        if rects.is_empty()
            || rects.iter().any(|r| {
                ![r.x, r.y, r.width, r.height].iter().all(|n| n.is_finite())
                    || r.x < 0.
                    || r.y < 0.
                    || r.width <= 0.
                    || r.height <= 0.
                    || r.x + r.width > w + 0.15
                    || r.y + r.height > h + 0.15
            })
        {
            return None;
        }
        // A plain fallback selection can have plausible bounds too. Require a
        // source line plan and check every rectangle against its actual page.
        let tree = core
            .get_page_layer_tree(rects[0].page_index.try_into().ok()?)
            .ok()?;
        let vertical = book.setup.vertical;
        if !source_plan(&tree, vertical) {
            return None;
        }
        let mut rects = rects.into_iter();
        let mut slots = Vec::with_capacity(count);
        let mut byte = 0;
        let mut prev = None;
        let mut offset = 0;
        let mut toc = doc.toc_entries().iter();
        for page in 0..core.page_count() {
            for line in core.page_text_lines(page).ok()? {
                let Some(p) = line.paragraph_index() else {
                    if !line.text().trim().is_empty() {
                        return None;
                    }
                    continue;
                };
                let rect = rects.next()?;
                if rect.page_index != page as usize || prev.is_some_and(|old| p < old) {
                    return None;
                }
                let (inline, top, em, extent) = if vertical {
                    (rect.y, w - rect.x - rect.width, rect.width, rect.height)
                } else {
                    (rect.x, rect.y, rect.height, rect.width)
                };
                if !(1.0..=128.).contains(&em) {
                    return None;
                }
                if prev != Some(p) {
                    offset = 0;
                    prev = Some(p);
                }
                if line.char_start() != offset {
                    return None;
                }
                offset = line.char_end();
                // Empty paragraphs can be omitted from the measured rows.
                // Keep an addressable caret for each one, without adding ink.
                while book.text.as_bytes().get(byte) == Some(&b'\n') && !line.text().is_empty() {
                    if byte == 0 || book.text.as_bytes()[byte - 1] == b'\n' {
                        slots.push(Slot {
                            page: page as usize,
                            bytes: byte..byte,
                            inline,
                            top,
                            em,
                            step: em / 2.,
                            units: 0,
                        });
                    }
                    byte += 1;
                }
                let start = byte;
                let n = line.char_end().checked_sub(line.char_start())?;
                let original = line.text();
                let mut text = original;
                let mut addressable = original;
                // A projected TOC includes generated leaders and a page field.
                // Only its title and an exact stored label are editable.
                if n != original.chars().count() {
                    let entry = toc.next()?;
                    let title = entry.title();
                    let input = book.text[byte..].split('\n').next()?;
                    let suffix = input.strip_prefix(title)?;
                    if line.char_start() != 0
                        || !original.starts_with(title)
                        || n != title.chars().count()
                        || (!suffix.is_empty() && suffix != entry.page_label())
                    {
                        return None;
                    }
                    text = input;
                    addressable = title;
                }
                if !book.text[byte..].starts_with(text) || text.contains(['\n', '\u{2028}']) {
                    return None;
                }
                byte += text.len();
                let step = if addressable.is_empty() {
                    em / 2.
                } else {
                    extent / units(addressable) as f32
                };
                if !(0.1..=256.).contains(&step) {
                    return None;
                }
                let units = units(text);
                let edge = if vertical { h } else { w };
                if inline + units as f32 * step > edge + 0.15 {
                    return None;
                }
                slots.push(Slot {
                    page: page as usize,
                    bytes: start..byte,
                    inline,
                    top,
                    em,
                    step,
                    units,
                });
            }
        }
        if rects.next().is_some() || !book.text[byte..].bytes().all(|c| c == b'\n') {
            return None;
        }
        while byte < book.text.len() {
            let last = slots.last()?;
            byte += 1;
            slots.push(Slot {
                page: last.page,
                bytes: byte..byte,
                inline: last.inline,
                top: last.top,
                em: last.em,
                step: last.step,
                units: 0,
            });
        }
        Some(Self {
            source: book.clone(),
            pages,
            paired,
            diagram: false,
            slots,
        })
    }

    pub(super) fn layout(&self, book: &Book) -> Result<Option<Layout>> {
        let src = &self.source;
        if book.setup != src.setup
            || book.paragraphs != src.paragraphs
            || !book.notes.is_empty()
            || !same_metrics(src, book)
        {
            return Ok(None);
        }
        let mut b = Builder::measured(book, self.pages);
        b.layout.paired_pages = self.paired;
        let mut byte = 0;
        let mut old_byte = 0;
        let mut changed = book.text != src.text;
        let relabeled;
        let (reference, slots) = if self.diagram && changed {
            let Some(labels) = diagram::relabel(self, &book.text, b.layout.width) else {
                return Ok(None);
            };
            relabeled = labels;
            changed = false;
            (&book.text, &relabeled)
        } else {
            (&src.text, &self.slots)
        };
        for s in slots {
            if old_byte != s.bytes.start {
                if reference.get(old_byte..s.bytes.start) != Some("\n")
                    || book.text.as_bytes().get(byte) != Some(&b'\n')
                {
                    return Ok(None);
                }
                byte += 1;
            }
            old_byte = s.bytes.end;
            let start = byte;
            if !changed {
                byte = s.bytes.end;
            } else {
                // Reflow inside each paragraph, preserving its existing slots.
                // Never shrink the text to force a fit or truncate the tail.
                let last = matches!(src.text.as_bytes().get(old_byte), None | Some(b'\n'));
                let mut used = 0;
                for g in book.text[start..].graphemes(true) {
                    if g == "\n" {
                        break;
                    }
                    let n = units(g);
                    if !last && used + n > s.units {
                        break;
                    }
                    used += n;
                    byte += g.len();
                }
                if (byte == start && s.units > 0 && !last)
                    || (used > s.units && !self.fits(s, used, &b.layout))
                {
                    return Ok(None);
                }
            }
            let Some(mut line) = b.measured_line(start..byte, s.top, s.em)? else {
                return Ok(None);
            };
            let mut at = start;
            let mut columns = 0;
            for stop in &mut line.stops {
                columns += units(&book.text[at..stop.byte]);
                stop.x = s.inline + columns as f32 * s.step;
                at = stop.byte;
            }
            b.layout.pages[s.page].lines.push(line);
        }
        Ok((byte == book.text.len()).then_some(b.layout))
    }

    fn fits(&self, s: &Slot, n: usize, layout: &Layout) -> bool {
        // A default margin from the draft is not evidence of a margin on
        // a recorded sheet. Small forms often occupy this space already.
        let (limit, margin) = if layout.vertical {
            (layout.height, layout.edges[3])
        } else {
            (layout.width, layout.edges[1])
        };
        let edge = if self.source.setup.margins.is_some() {
            limit - margin
        } else {
            limit
        };
        let end = s.inline + n as f32 * s.step;
        if end > edge || s.units == 0 {
            return false;
        }
        let first = self.slots.partition_point(|r| r.page < s.page);
        !self.slots[first..]
            .iter()
            .take_while(|r| r.page == s.page)
            .any(|r| {
                r.inline > s.inline
                    && r.inline < end
                    && r.top < s.top + s.em - 0.15
                    && r.top + r.em > s.top + 0.15
            })
    }
}

pub(super) fn same_metrics(a: &Book, b: &Book) -> bool {
    let metrics = |s: Style| (s.size, s.half_point, s.combine, s.tracking);
    // Colour, face or emphasis can split a run without changing its
    // measured advance. Point size, grouping and tracking affect wrapping.
    if a.runs == b.runs {
        return true;
    }
    if a.text == b.text {
        return a
            .runs
            .iter()
            .chain(&b.runs)
            .all(|r| metrics(a.style(r.at)) == metrics(b.style(r.at)));
    }
    let run = |r: &Run| metrics(r.style);
    a.runs.iter().map(run).eq(b.runs.iter().map(run))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan() -> Rows {
        let mut book = Book::new("星空\n月");
        book.setup.vertical = true;
        let slot = |page, bytes, units| Slot {
            page,
            bytes,
            units,
            top: 32.,
            inline: 48.,
            step: 7.,
            em: 14.,
        };
        Rows {
            source: book,
            pages: 3,
            paired: None,
            diagram: false,
            slots: vec![slot(0, 0..6, 4), slot(2, 7..10, 2)],
        }
    }

    #[test]
    fn measured_positions_keep_blank_sheets_and_use_utf8_carets() {
        let r = plan();
        let layout = r.layout(&r.source).unwrap().unwrap();
        assert_eq!(layout.pages.len(), 3);
        assert!(layout.pages[1].lines.is_empty());
        assert_eq!(layout.locate(7), (2, 0));
        assert_eq!(layout.vertical(0, true), 7);
        assert_eq!(layout.vertical(7, false), 0);
        assert_eq!(layout.hit(1, 0., 0.), 7);
        let line = &layout.pages[0].lines[0];
        let (x, y, _, _) = layout.physical(line.x(3), line.center(), 0., 0.);
        assert_eq!(layout.hit(0, x, y), 3);
        assert_eq!(r.source.paragraphs[1].before, Break::None);
    }

    #[test]
    fn a_local_edit_moves_the_following_offsets_but_not_the_paper() {
        let r = plan();
        let mut b = r.source.clone();
        b.update_text("🌸空風\n月", 0..6, None).unwrap();
        let layout = r.layout(&b).unwrap().unwrap();
        assert_eq!(layout.pages[0].lines[0].end(), 10);
        assert_eq!(layout.pages[2].lines[0].start(), 11);
        assert_eq!(layout.pages[0].lines[0].x(4), 62.);
        b.format(0..4, Format::Size(36)).unwrap();
        assert!(r.layout(&b).unwrap().is_none());
        let mut b = r.source.clone();
        b.format(0..3, Format::Bold).unwrap();
        assert!(r.layout(&b).unwrap().is_some());
        b.setup.vertical = false;
        assert!(r.layout(&b).unwrap().is_none());
    }

    #[test]
    fn overset_text_reflows_without_forcing_the_old_count() {
        let r = plan();
        let mut b = r.source.clone();
        let full = "夜".repeat(5200);
        b.replace(0..6, &full, b.style(0)).unwrap();
        assert!(r.layout(&b).unwrap().is_none());
        let layout = Layout::for_edit(&b, Some(&Imported::Rows(Box::new(r)))).unwrap();
        assert!(!layout.measured);
        assert!(layout.pages.len() > 3);
        assert_eq!(
            layout.pages.last().unwrap().lines.last().unwrap().end(),
            b.text.len()
        );
    }

    #[test]
    fn horizontal_headings_and_named_paragraphs_can_share_a_source_page() {
        let page = r#"{"root":{"ops":[
            {"type":"textRun","sourceLineBasis":"legacy-source-line-candidate"},
            {"type":"textRun","sourceLineBasis":"mixed-size-heading-reflow-candidate"},
            {"type":"textRun","sourceLineBasis":"named-paragraph-spacing-candidate"}
        ]}}"#;
        assert!(source_plan(page, false));
        assert!(!source_plan(page, true));
        assert!(!source_plan(
            &page.replace("named-paragraph-spacing-candidate", "unknown"),
            false
        ));
    }

    #[test]
    fn diagnostic_text_is_not_a_measured_row() {
        let plan = r#"{"root":{"ops":[{"type":"textRun","sourceLineBasis":"legacy-ruled-sheet-candidate"}]}}"#;
        assert!(source_plan(plan, false));
        assert!(!source_plan(plan, true));
        assert!(!source_plan(&plan.replace("textRun", "diagnostic"), false));
        assert!(!source_plan(
            &plan.replace("legacy-ruled-sheet-candidate", "unknown"),
            false
        ));
    }
}
