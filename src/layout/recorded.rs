//! Map source-backed table cells and individually positioned runs to draft
//! byte ranges. These are display coordinates. They never create writable
//! JTD attributes or change the source order of a paragraph.
use super::*;
use measured::{same_metrics, units};
use rjtd_model::DocumentCore;
mod image;
pub(crate) use image::ImageLine;
mod source;
#[cfg(test)]
mod tests;
use source::Label;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Rect {
    fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x - 0.1 && x < self.x + self.w && y >= self.y - 0.1 && y < self.y + self.h
    }

    fn border(self) -> Border {
        Border {
            x: self.x,
            y: self.y,
            w: self.w,
            h: self.h,
            head: false,
            // The source supplies the actual strokes, including invisible
            // boundaries and partial rules. The editor only needs hit areas.
            rule: Some(CellRule {
                edges: 0,
                ..Default::default()
            }),
        }
    }
}

#[derive(Clone, Copy)]
struct Position {
    page: usize,
    x: f32,
    top: f32,
    em: f32,
    face: Option<Family>,
    script: Script,
    step: Option<f32>,
    indent_spaces: usize,
    scale: f32,
    align: Align,
    cell: Option<Rect>,
}

struct Slot {
    bytes: Range<usize>,
    pos: Position,
    padding: Option<(usize, f32)>,
    ruby_stops: Option<Vec<f32>>,
}

struct Page {
    dimensions: (f32, f32),
    cells: Vec<Rect>,
}

pub(crate) struct Plan {
    source: Book,
    pages: Vec<Page>,
    slots: Vec<Slot>,
}

impl Plan {
    pub(super) fn read(core: &DocumentCore, book: &Book) -> Option<Self> {
        let tables = book.paragraphs.iter().any(|p| p.table != 0);
        if book.setup.vertical
            || book.setup.columns != 1
            || book.text.is_empty()
            || !(1..=12).contains(&core.page_count())
            || book.cost() > 16 * 1024 * 1024
            || !book.notes.is_empty()
            || book.paragraphs.iter().any(|p| {
                p.picture.is_some()
                    || !p.shapes.is_empty()
                    || !p.merges.is_empty()
                    || p.list != List::None
            })
        {
            return None;
        }
        let (w, h) = book.setup.dimensions();
        let layout = core.page_layout();
        if (w - layout.width_px()).abs() > 1. || (h - layout.height_px()).abs() > 1. {
            return None;
        }
        let mut plan = Self {
            source: book.clone(),
            pages: Vec::new(),
            slots: Vec::new(),
        };
        let mixed = book.paragraphs.iter().any(|p| p.paper.is_some());
        let mut breaks = book.paragraphs.iter().filter(|p| p.before == Break::Page);
        let mut size = 0;
        for page in 0..core.page_count() {
            let tree = core.get_page_layer_tree(page).ok()?;
            size += tree.len();
            if size > 8 * 1024 * 1024 {
                return None;
            }
            let value: serde_json::Value = serde_json::from_str(&tree).ok()?;
            let (w, h) = if mixed {
                let mut setup = book.setup;
                if page != 0
                    && let Some([x, y]) = breaks.next()?.paper
                {
                    setup.set_size(x.into(), y.into());
                }
                let (w, h) = setup.dimensions();
                let paper = &value["root"]["ops"][0];
                let r = Rect::read(paper)?;
                if paper["type"] != "pageBackground" || (r.w - w).abs() > 1. || (r.h - h).abs() > 1.
                {
                    return None;
                }
                (w, h)
            } else {
                (w, h)
            };
            let (grid, labels) = source::read(&value, page, (w, h), tables, || {
                let svg = core.render_page_svg(page).ok()?;
                if svg.len() > 8 * 1024 * 1024 {
                    return None;
                }
                crate::projection::cell_bounds(&svg, page + 1 < core.page_count())
            })?;
            plan.map_page(labels)?;
            plan.pages.push(Page {
                dimensions: (w, h),
                cells: grid,
            });
        }
        if plan.slots.last()?.bytes.end != book.text.len() || (mixed && breaks.next().is_some()) {
            return None;
        }
        if tables {
            plan.check_fields()?;
        }
        Some(plan)
    }

    // Prove a one-to-one match with the tab-separated draft. A source
    // matrix with the same overall cell count can still have different rows.
    fn check_fields(&self) -> Option<()> {
        let mut grid = self
            .pages
            .iter()
            .enumerate()
            .flat_map(|(page, sheet)| sheet.cells.iter().map(move |r| (page, Some(*r))));
        let mut mapped = self
            .slots
            .iter()
            .filter(|s| s.pos.cell.is_some())
            .peekable();
        let mut start = 0;
        for (p, text) in self
            .source
            .paragraphs
            .iter()
            .zip(self.source.text.split('\n'))
        {
            if p.table != 0 {
                for field in cells(text, start) {
                    let cell = grid.next()?;
                    let first = mapped.next()?;
                    if cell != (first.pos.page, first.pos.cell) || field.start != first.bytes.start
                    {
                        return None;
                    }
                    let mut end = first.bytes.end;
                    while mapped
                        .peek()
                        .is_some_and(|s| (s.pos.page, s.pos.cell) == cell)
                    {
                        end = mapped.next()?.bytes.end;
                    }
                    if field.end != end {
                        return None;
                    }
                }
            }
            start += text.len() + 1;
        }
        (mapped.next().is_none() && grid.next().is_none()).then_some(())
    }

    fn map_page(&mut self, labels: Vec<Label<'_>>) -> Option<()> {
        for l in labels {
            let mut at = self.slots.last().map_or(0, |s| s.bytes.end);
            let text = &self.source.text;
            if !self.slots.is_empty()
                && let Some(sep) = text[at..]
                    .chars()
                    .next()
                    .filter(|c| matches!(c, '\n' | '\t' | '\u{2028}'))
            {
                at += sep.len_utf8();
            }
            while text.as_bytes().get(at) == Some(&b'\n') && !l.text.is_empty() {
                let mut pos = l.pos;
                pos.cell = None;
                if let Some(prev) = self.slots.last() {
                    pos.top = (prev.pos.top + pos.top) / 2.;
                }
                self.slots.push(Slot {
                    bytes: at..at,
                    pos,
                    padding: None,
                    ruby_stops: None,
                });
                at += 1;
            }
            let mut start = at;
            let mut padding = None;
            if !text[at..].starts_with(l.text) {
                let end = at.checked_add(l.spaces)?;
                if l.spaces == 0
                    || !text.get(at..end)?.bytes().all(|b| b == b' ')
                    || !text[end..].starts_with(l.text)
                {
                    return None;
                }
                start = end;
                padding = Some((
                    l.spaces,
                    l.padding.unwrap_or(l.spaces as f32 * l.pos.em / 2.),
                ));
            }
            let mut pos = l.pos;
            if let Some(r) = pos.cell
                && pos.step.is_none()
                && l.projected_width > 0.
            {
                // The original line can overrun the cell in a substitute
                // proportional font. Measure that discrepancy once, before
                // edits. Typing more text must never shrink it to fit.
                let width = l
                    .text
                    .char_indices()
                    .map(|(i, c)| {
                        pos.face
                            .unwrap_or_else(|| self.source.style(start + i).family)
                            .for_char(c)
                            .advance(c, pos.em)
                    })
                    .sum::<f32>();
                let available = match pos.align {
                    Align::Center => 2. * (pos.x - r.x).min(r.x + r.w - pos.x),
                    Align::Right => pos.x - r.x,
                    _ => r.x + r.w - pos.x,
                };
                if width > available && l.projected_width <= available {
                    pos.scale = l.projected_width / width;
                }
            }
            let bytes = at..start + l.text.len();
            match (self.source.readings(bytes.clone()), l.ruby) {
                ([], None) => {}
                ([ruby], Some(reading))
                    if ruby.base == bytes
                        && ruby.reading == reading
                        && !ruby.below
                        && padding.is_none() => {}
                _ => return None,
            }
            // A ruby can expand its base and justify the entire line before
            // it. Keep its complete vector, including the shorter last cell.
            let ruby_stops = if !self.source.ruby.is_empty() {
                let positions = l.stops?;
                let x = positions
                    .iter()
                    .map(|v| v.as_f64().map(|n| n as f32))
                    .collect::<Option<Vec<_>>>()?;
                if x.len() != l.text.graphemes(true).count() + 1
                    || x.first() != Some(&0.)
                    || x.windows(2).any(|p| p[0] >= p[1])
                    || !x.last()?.is_finite()
                    || (x.last()? - l.projected_width).abs() > 0.01
                {
                    return None;
                }
                Some(x)
            } else {
                None
            };
            self.slots.push(Slot {
                bytes,
                ruby_stops,
                pos,
                padding,
            });
        }
        Some(())
    }
}

impl Plan {
    // The separators of an imported table belong to the editable book.
    // A recorded line break within a source paragraph is different: for a
    // local replacement, keep both unchanged sides in their original slots.
    // Ambiguous edits spanning multiple implicit boundaries require reflow.
    fn ranges(&self, text: &str) -> Option<Vec<Range<usize>>> {
        let src = &self.source.text;
        if src == text {
            return Some(self.slots.iter().map(|s| s.bytes.clone()).collect());
        }
        let mut ranges = Vec::with_capacity(self.slots.len());
        let (mut old, mut byte) = (0, 0);
        for group in self.slots.chunk_by(|a, b| a.bytes.end == b.bytes.start) {
            let first = group[0].bytes.start;
            let gap = &src[old..first];
            if !text[byte..].starts_with(gap) {
                return None;
            }
            byte += gap.len();
            old = group.last()?.bytes.end;
            let tail = &text[byte..];
            let len = tail.find(['\n', '\t', '\u{2028}']).unwrap_or(tail.len());
            let field = &tail[..len];
            let mut end = byte;
            for (i, s) in group.iter().enumerate() {
                let left = end;
                if i + 1 == group.len() {
                    end = byte + len;
                } else if field[left - byte..].starts_with(&src[s.bytes.clone()]) {
                    end += s.bytes.len();
                } else {
                    let rest = &src[s.bytes.end..old];
                    end = byte + len.checked_sub(rest.len())?;
                    if end < left || !field.ends_with(rest) {
                        return None;
                    }
                }
                ranges.push(left..end);
            }
            byte += len;
        }
        (byte == text.len()).then_some(ranges)
    }

    pub(super) fn layout(&self, book: &Book) -> Result<Option<Layout>> {
        let src = &self.source;
        if book.setup != src.setup
            || book.paragraphs != src.paragraphs
            || !book.notes.is_empty()
            || book.ruby != src.ruby
            || !same_metrics(src, book)
        {
            return Ok(None);
        }
        let mut b = Builder::measured(book, self.pages.len());
        for (page, sheet) in b.layout.pages.iter_mut().zip(&self.pages) {
            (page.width, page.height) = sheet.dimensions;
            page.grid = sheet.cells.iter().map(|r| r.border()).collect();
        }
        let Some(ranges) = self.ranges(&book.text) else {
            return Ok(None);
        };
        for (i, (s, bytes)) in self.slots.iter().zip(ranges).enumerate() {
            let start = bytes.start;
            let byte = bytes.end;
            let p = s.pos;
            let Some(mut line) = b.measured_line(start..byte, p.top, p.em)? else {
                return Ok(None);
            };
            // Resolve the same installed substitute as Original, but never
            // overwrite an explicit change of face made in the draft.
            let initial = src.style(s.bytes.start).family;
            if line
                .stops
                .iter()
                .take_while(|k| k.byte < byte)
                .all(|k| book.style(k.byte).family == initial)
            {
                line.source_face = p.face;
            }
            if p.script != Script::Normal {
                if line
                    .stops
                    .iter()
                    .take_while(|k| k.byte < byte)
                    .any(|k| book.style(k.byte).script != p.script)
                {
                    return Ok(None);
                }
                line.positioned_script = true;
            }
            let (spaces, pad) = s
                .padding
                .filter(|(n, _)| {
                    book.text.as_bytes()[start..byte]
                        .get(..*n)
                        .is_some_and(|v| v.iter().all(|c| *c == b' '))
                })
                .unwrap_or_default();
            let leading = book.text[start..byte]
                .bytes()
                .take(p.indent_spaces)
                .take_while(|&c| c == b' ')
                .count();
            let mut x = -pad;
            let mut prev = start;
            let mut natural = 0.;
            for stop in &mut line.stops {
                let distance = stop.x - natural;
                natural = stop.x;
                if prev < stop.byte {
                    x += if prev - start < spaces {
                        pad / spaces as f32
                    } else if prev - start < leading {
                        p.em / 2.
                    } else if let Some(step) = p.step {
                        step * units(&book.text[prev..stop.byte]) as f32
                    } else if let Some(face) = line.source_face {
                        book.text[prev..stop.byte]
                            .chars()
                            .map(|c| face.for_char(c).advance(c, p.em))
                            .sum::<f32>()
                            * p.scale
                    } else {
                        distance * p.em * p.scale / pixels(book.style(prev))
                    };
                }
                stop.x = x;
                prev = stop.byte;
            }
            if let Some(stops) = &s.ruby_stops {
                if line.stops.len() != stops.len()
                    || book.text[start..byte] != src.text[s.bytes.clone()]
                {
                    return Ok(None);
                }
                for (k, &v) in line.stops.iter_mut().zip(stops) {
                    k.x = v;
                }
                x = *stops.last().unwrap();
            }
            let left = p.x
                - match p.align {
                    Align::Center => x / 2.,
                    Align::Right => x,
                    _ => 0.,
                };
            for stop in &mut line.stops {
                stop.x += left;
            }
            let (width, height) = self.pages[p.page].dimensions;
            let (min, max) = p.cell.map_or((0., width), |r| (r.x, r.x + r.w));
            if !left.is_finite()
                || !x.is_finite()
                || p.top < -0.15
                || p.top + p.em > height + 0.15
                || left - pad < min - 0.15
                || left + x > max + 0.15
            {
                return Ok(None);
            }
            if let Some(next) = self.slots.get(i + 1)
                && next.pos.page == p.page
                && next.pos.x > p.x
                && next.pos.top < p.top + p.em - 0.15
                && p.top < next.pos.top + next.pos.em - 0.15
                && book.text[start..byte] != src.text[s.bytes.clone()]
                && left + x > next.pos.x + 0.15
            {
                return Ok(None);
            }
            b.layout.pages[p.page].lines.push(line);
        }
        Ok(Some(b.layout))
    }
}
