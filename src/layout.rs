//! Layout is shared by hit testing, the editable sheet, preview and PDF.
//! Coordinates are 96 dpi logical pixels, independent of screen zoom.
use crate::{
    book::*,
    locale::{Problem, Result},
    structure::cells,
};
use std::{collections::HashMap, ops::Range, sync::Arc};
use unicode_segmentation::UnicodeSegmentation;

mod imported;
mod measured;
mod recorded;
pub(crate) use imported::Imported;

const GAP: f32 = 6. * 96. / 25.4;
// The editor holds all sheets and caret positions at once. Limit their
// memory cost rather than rejecting a long document by page count.
pub fn pages_fit(count: usize) -> bool {
    count > 0 && count.saturating_mul(size_of::<Sheet>()) <= 64 * 1024 * 1024
}
const PAD: f32 = 6.;
/// Horizontal ASCII, Latin words, brackets and prolonged marks turn clockwise.
/// CJK punctuation and small kana stay upright and use a shifted origin.
pub fn sideways(c: char) -> bool {
    c.is_ascii_graphic()
        || matches!(c as u32,0x00c0..=0x02af|0x0370..=0x052f)
        || "（）［］｛｝「」『』〈〉《》〔〕【】〖〗ー―—…‥〜～".contains(c)
}

pub fn pixels(s: Style) -> f32 {
    s.points() * 96. / 72.
}

#[derive(Clone, Copy, Debug)]
pub struct Stop {
    pub byte: usize,
    pub x: f32,
    // Number of graphemes in one indivisible typographic group. Every
    // interior position is still a caret stop.
    pub members: u8,
}

#[derive(Debug)]
pub struct Line {
    pub stops: Vec<Stop>,
    pub top: f32,
    pub height: f32,
    pub reading_space: f32,
    pub below_space: f32,
    pub emphasis_space: f32,
    pub bullet: Option<String>,
    /// Paint size for a measured source row. It is independent of the
    /// authored font setting, which can be unknown or a different size.
    pub source_em: Option<f32>,
    /// Display-only choices for an unmodified source run. Script placement
    /// can already be included in the source baseline and em.
    pub(crate) source_face: Option<Family>,
    pub(crate) positioned_script: bool,
}
impl Line {
    pub fn em(&self, style: Style) -> f32 {
        self.source_em.unwrap_or_else(|| pixels(style))
    }
    pub fn center(&self) -> f32 {
        self.top + (self.height + self.reading_space + self.emphasis_space - self.below_space) * 0.5
    }
    pub fn start(&self) -> usize {
        self.stops[0].byte
    }
    pub fn end(&self) -> usize {
        self.stops.last().unwrap().byte
    }
    pub fn x(&self, byte: usize) -> f32 {
        let i = self
            .stops
            .partition_point(|s| s.byte <= byte)
            .saturating_sub(1);
        self.stops[i].x
    }
    pub fn at(&self, x: f32) -> usize {
        let i = self.stops.partition_point(|s| s.x < x);
        if i == 0 {
            return self.start();
        }
        if i == self.stops.len() {
            return self.end();
        }
        let (a, b) = (self.stops[i - 1], self.stops[i]);
        if x - a.x < b.x - x { a.byte } else { b.byte }
    }
    fn distance(&self, x: f32, y: f32) -> f32 {
        let dx = (self.stops[0].x - x)
            .max(x - self.stops.last().unwrap().x)
            .max(0.);
        let dy = (y - self.top - self.height / 2.).abs();
        dy * dy * 4. + dx * dx
    }
}

#[derive(Debug)]
pub struct Border {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub head: bool,
    pub rule: Option<CellRule>,
}
#[derive(Debug)]
pub struct Figure {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub at: usize,
    pub picture: Arc<Picture>,
}
#[derive(Debug)]
pub struct NoteRow {
    pub inline: f32,
    pub block: f32,
    pub text: String,
    pub first: bool,
}
#[derive(Clone, Debug)]
pub struct Drawing {
    pub row: usize,
    pub index: usize,
    pub rect: [f32; 4],
}
#[derive(Default, Debug)]
pub struct Sheet {
    pub width: f32,
    pub height: f32,
    pub vertical: bool,
    pub drawings: Vec<Drawing>,
    pub notes: Vec<NoteRow>,
    pub lines: Vec<Line>,
    pub grid: Vec<Border>,
    pub images: Vec<Figure>,
}
impl Sheet {
    pub fn physical(&self, x: f32, y: f32, w: f32, h: f32) -> (f32, f32, f32, f32) {
        if self.vertical {
            (self.width - y - h, x, h, w)
        } else {
            (x, y, w, h)
        }
    }
    pub fn hit(&self, x: f32, y: f32) -> usize {
        // Respect the column or cell even when the user clicks on a blank area.
        if let Some(cell) = self
            .grid
            .iter()
            .find(|g| x >= g.x && x < g.x + g.w && y >= g.y && y < g.y + g.h)
            && let Some(line) = self
                .lines
                .iter()
                .filter(|l| {
                    let left = l.stops[0].x;
                    left >= cell.x
                        && left < cell.x + cell.w
                        && l.top >= cell.y
                        && l.top < cell.y + cell.h
                })
                .min_by(|a, b| a.distance(x, y).total_cmp(&b.distance(x, y)))
        {
            return line.at(x);
        }
        self.lines
            .iter()
            .min_by(|a, b| {
                let dy = |l: &Line| {
                    ((l.top - y).max(y - l.top - l.height).max(0.) * 2000.)
                        + l.distance(x, y).sqrt()
                };
                dy(a).total_cmp(&dy(b))
            })
            .map_or(0, |l| l.at(x))
    }
}
#[derive(Debug)]
pub struct Layout {
    pub(crate) measured: bool,
    /// Present only while the editor is using the recorded two-up sheet.
    pub paired_pages: Option<usize>,
    pub vertical: bool,
    pub width: f32,
    pub height: f32,
    pub margin: f32,
    pub edges: [f32; 4],
    pub pages: Vec<Sheet>,
}
impl Layout {
    /// Use inline/block coordinates for wrapping. Convert exactly once for
    /// hit testing, selections, the IME caret and final page graphics.
    pub fn physical(&self, x: f32, y: f32, w: f32, h: f32) -> (f32, f32, f32, f32) {
        self.pages[0].physical(x, y, w, h)
    }
    pub fn hit(&self, page: usize, x: f32, y: f32) -> usize {
        if self.pages[page].lines.is_empty() {
            return self.pages[page + 1..]
                .iter()
                .find_map(|s| s.lines.first())
                .map(Line::start)
                .or_else(|| {
                    self.pages[..page]
                        .iter()
                        .rev()
                        .find_map(|s| s.lines.last())
                        .map(Line::end)
                })
                .unwrap_or(0);
        }
        let (inline, block) = if self.vertical {
            (y, self.pages[page].width - x)
        } else {
            (x, y)
        };
        self.pages[page].hit(inline, block)
    }
    pub fn new(book: &Book) -> Result<Self> {
        Builder::new(book).build()
    }
    pub(crate) fn for_edit(book: &Book, source: Option<&Imported>) -> Result<Self> {
        if let Some(Imported::Rows(rows)) = source
            && let Some(layout) = rows.layout(book)?
        {
            return Ok(layout);
        }
        if let Some(Imported::Recorded(plan)) = source
            && let Some(layout) = plan.layout(book)?
        {
            return Ok(layout);
        }
        let mut builder = Builder::new(book);
        if let Some(Imported::Poster(setup)) = source
            && book.setup.dimensions() == setup.dimensions()
        {
            // The poster is independent of the draft's text. Keep its
            // artwork on the first sheet while the user types over it.
            builder.layout.measured = true;
        }
        if let Some(Imported::Grid(g)) = source
            && g.matches(book)
        {
            builder.layout.measured = true;
            builder.grid = Some(*g);
        }
        let mut layout = builder.build()?;
        if let Some(Imported::Image(line)) = source {
            line.apply(book, &mut layout);
        }
        Ok(layout)
    }
    /// Narrow editing only. Do not modify the paper or pagination used by export.
    pub fn fit_text(book: &Book, width: f32) -> Result<Self> {
        let mut b = Builder::new(book);
        let margin = if !book.header.is_empty()
            || !book.footer.is_empty()
            || book.setup.numbers
            || book.setup.facing
        {
            31.
        } else {
            20.
        };
        b.reflow = true;
        b.layout.width = width.max(260.);
        b.layout.height = b.layout.height.max(1080.);
        b.layout.margin = margin;
        b.layout.edges = [margin; 4];
        b.inset = margin;
        let (inline, block) = if book.setup.vertical {
            // In a narrow viewport let a column fit without shrinking the text.
            b.layout.height = 760.;
            (b.layout.height, b.layout.width)
        } else {
            (b.layout.width, b.layout.height)
        };
        b.width = inline - 2. * margin;
        b.margin = margin;
        b.y = margin;
        b.bottom = block - margin;
        b.build()
    }
    pub fn locate(&self, byte: usize) -> (usize, usize) {
        for (p, sheet) in self.pages.iter().enumerate() {
            for (i, line) in sheet.lines.iter().enumerate() {
                if byte >= line.start() && byte <= line.end() {
                    if byte == line.end()
                        && self
                            .pages
                            .get(p)
                            .and_then(|s| s.lines.get(i + 1))
                            .or_else(|| self.pages[p + 1..].iter().find_map(|s| s.lines.first()))
                            .is_some_and(|next| next.start() == byte)
                    {
                        continue;
                    }
                    return (p, i);
                }
            }
        }
        let p = self.pages.len() - 1;
        (p, self.pages[p].lines.len().saturating_sub(1))
    }
    pub fn vertical(&self, byte: usize, down: bool) -> usize {
        let (p, i) = self.locate(byte);
        let lines = &self.pages[p].lines;
        let Some(here) = lines.get(i) else {
            return byte;
        };
        let x = here.x(byte);
        let target = if down {
            lines
                .get(i + 1)
                .or_else(|| self.pages[p + 1..].iter().find_map(|s| s.lines.first()))
        } else if i > 0 {
            lines.get(i - 1)
        } else {
            self.pages[..p].iter().rev().find_map(|s| s.lines.last())
        };
        target.map_or(byte, |l| l.at(x))
    }
}

#[derive(Clone, Copy)]
struct FrameRect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    gap: f32,
    flow: Placement,
}
impl FrameRect {
    /// Use the larger free region on each affected line. Full-width frames
    /// move that paragraph below the frame rather than collapsing the line.
    fn region(self, width: f32) -> Option<(f32, f32)> {
        let right = self.x + self.w + self.gap;
        let left = (self.x - self.gap).max(0.);
        let minimum = 48f32.min(width * 0.45);
        if width - right >= left && width - right >= minimum {
            Some((right, width - right))
        } else if left >= minimum {
            Some((0., left))
        } else {
            None
        }
    }
}
struct Builder<'a> {
    doc: &'a Book,
    grid: Option<imported::Grid>,
    reflow: bool,
    layout: Layout,
    margin: f32,
    inset: f32,
    bottom: f32,
    note_depth: f32,
    column: u8,
    width: f32,
    y: f32,
    line_budget: usize,
    widths: HashMap<(Family, char), f32>,
}

impl<'a> Builder<'a> {
    fn new(doc: &'a Book) -> Self {
        let (w, h) = doc.setup.dimensions();
        let [l, r, t, b] = doc.setup.edges();
        let (inset, opposite, margin, end) = if doc.setup.vertical {
            (t, b, r, l)
        } else {
            (l, r, t, b)
        };
        let n = f32::from(doc.setup.columns);
        let (inline, block) = if doc.setup.vertical { (h, w) } else { (w, h) };
        Self {
            doc,
            grid: None,
            reflow: false,
            layout: Layout {
                measured: false,
                paired_pages: None,
                vertical: doc.setup.vertical,
                width: w,
                height: h,
                margin: l,
                edges: [l, r, t, b],
                pages: vec![Sheet::default()],
            },
            margin,
            inset,
            bottom: block - end,
            note_depth: 0.,
            column: 0,
            width: (inline - inset - opposite - GAP * (n - 1.)) / n,
            y: margin,
            line_budget: 768 * 1024 * 1024,
            widths: HashMap::new(),
        }
    }
    fn current(&mut self) -> &mut Sheet {
        self.layout.pages.last_mut().unwrap()
    }
    fn left(&self) -> f32 {
        self.inset + (self.width + GAP) * f32::from(self.column)
    }
    fn size_for_break(&mut self, paper: Option<[u16; 2]>) -> Result<()> {
        if self.reflow {
            return Ok(());
        }
        let mut setup = self.doc.setup;
        if let Some([w, h]) = paper {
            setup.set_size(w.into(), h.into())
        }
        let (w, h) = setup.dimensions();
        let [l, r, t, b] = self.layout.edges;
        let (inline, block) = if setup.vertical {
            (h - t - b, w - l)
        } else {
            (w - l - r, h - b)
        };
        let n = f32::from(setup.columns);
        self.width = (inline - GAP * (n - 1.)) / n;
        self.bottom = block;
        if self.width < 19. || self.bottom - self.margin < 38. {
            return Err(Problem::Page);
        }
        let page = self.current();
        page.width = w;
        page.height = h;
        Ok(())
    }
    fn new_column(&mut self, force_page: bool) -> Result<()> {
        if !force_page && self.column + 1 < self.doc.setup.columns {
            self.column += 1;
        } else {
            if !pages_fit(self.layout.pages.len() + 1) {
                return Err(Problem::TooComplex);
            }
            let prev = self.layout.pages.last().unwrap();
            self.layout.pages.push(Sheet {
                width: prev.width,
                height: prev.height,
                vertical: prev.vertical,
                ..Default::default()
            });
            self.column = 0;
        }
        self.y = self.margin;
        self.note_depth = 0.;
        Ok(())
    }
    // Only charge space for notes whose marker starts in this line/cell row.
    // A late note can move its reference to the next column, never the note alone.
    fn fit(&mut self, height: f32, range: Range<usize>) -> Result<()> {
        let start = self
            .doc
            .notes
            .partition_point(|n| n.base.start < range.start);
        let mut rows = Vec::new();
        for n in self.doc.notes[start..]
            .iter()
            .take_while(|n| n.base.start < range.end)
        {
            let label = format!("{}  {}", &self.doc.text[n.base.clone()], n.text);
            let mut line = String::new();
            let mut used = 0.;
            for g in label.graphemes(true) {
                let c = g.chars().next().unwrap();
                let w = if self.layout.vertical {
                    12.
                } else {
                    Family::Sans.for_char(c).advance(c, 12.)
                };
                if used + w > self.width && !line.is_empty() {
                    rows.push(std::mem::take(&mut line));
                    used = 0.;
                }
                line.push_str(g);
                used += w;
            }
            rows.push(line);
        }
        let size = rows.len() as f32 * 17.;
        let reserve = if rows.is_empty() { 0. } else { size + 10. };
        if height + reserve > self.bottom - self.margin + 0.1 {
            return Err(Problem::Page);
        }
        if self.y
            + height
            + self.note_depth
            + size
            + if self.note_depth == 0. && size > 0. {
                10.
            } else {
                0.
            }
            > self.bottom + 0.1
        {
            self.new_column(false)?;
        }
        if !rows.is_empty() {
            let inline = self.left();
            let mut first = self.note_depth == 0.;
            for row in self
                .current()
                .notes
                .iter_mut()
                .rev()
                .take_while(|n| n.inline == inline)
            {
                row.block -= size;
            }
            let mut block = self.bottom - size;
            for text in rows {
                self.current().notes.push(NoteRow {
                    inline,
                    block,
                    text,
                    first,
                });
                first = false;
                block += 17.;
            }
            self.note_depth += if self.note_depth == 0. { reserve } else { size };
        }
        Ok(())
    }
    fn advance(&mut self, s: Style, cluster: &str, x: f32) -> f32 {
        let em = pixels(s);
        if cluster == "\t" {
            let width = em * 3.;
            return width - x % width;
        }
        if cluster == "\u{fffc}" {
            return 1.;
        }
        let c = cluster.chars().next().unwrap();
        if self.doc.setup.vertical && !sideways(c) {
            return em;
        }
        let factor = *self
            .widths
            .entry((s.family, c))
            .or_insert_with(|| s.family.for_char(c).advance(c, 1.));
        (em * factor * if s.script == Script::Normal { 1. } else { 0.65 }).max(0.5)
    }

    fn frame(&self, p: &Para, width: f32) -> Option<FrameRect> {
        let img = p.picture.as_ref()?;
        let depth = (self.bottom - self.margin - 38.).max(1.);
        let (w, h) = if self.layout.vertical {
            let (w, h) = img.size(depth, width);
            (h, w)
        } else {
            img.size(width, depth)
        };
        let gap = f32::from(img.frame.gap) * 96. / 2540.;
        let [mut x, mut y] = img.frame.offset.map(|v| f32::from(v) * 96. / 2540.);
        if self.layout.vertical {
            std::mem::swap(&mut x, &mut y)
        }
        let room = (width - w).max(0.);
        x = match p.align {
            Align::Center => room / 2.,
            Align::Right => room,
            _ => x.min(room),
        };
        Some(FrameRect {
            x,
            y: y.min((depth - h).max(0.)),
            w,
            h,
            gap,
            flow: img.frame.placement,
        })
    }
    fn wrap(
        &mut self,
        range: Range<usize>,
        available: f32,
        p: &Para,
        align: Align,
    ) -> Result<Vec<Line>> {
        let frame = self.frame(p, available);
        let mut depth = 0.;
        let text = &self.doc.text[range.clone()];
        let mut lines = Vec::new();
        let mut start = 0;
        loop {
            let region = frame
                .filter(|f| {
                    f.flow == Placement::Wrap
                        && depth < f.y + f.h + f.gap
                        && depth + p.height(pixels(self.doc.style(range.start + start)))
                            > f.y - f.gap
                })
                .and_then(|f| f.region(available));
            let (origin, available) = region.unwrap_or((0., available));
            let inset = if start == 0 && p.table == 0 && region.is_none() {
                (f32::from(p.first) * 96. / 2540.)
                    .clamp(-f32::from(p.indent) * 5. * 96. / 25.4, available * 0.75)
            } else {
                0.
            };
            let width = available - inset;
            let mut x = 0.;
            let mut h = 0.0f32;
            let mut stops: Vec<Stop> = Vec::new();
            let mut next = text.len();
            let mut last_space = None;
            let mut iter = text[start..].grapheme_indices(true).peekable();
            while let Some((offset, cluster)) = iter.next() {
                let at = offset + start;
                let style = self.doc.style(range.start + at);
                if cluster == "\u{2028}" {
                    stops.push(Stop {
                        byte: range.start + at,
                        x,
                        members: 1,
                    });
                    next = at + cluster.len();
                    break;
                }
                let mut advance = self.advance(style, cluster, x);
                if cluster == "\u{fffc}"
                    && let Some(f) = frame
                {
                    advance = if f.flow == Placement::Inline {
                        f.w.min(width)
                    } else {
                        0.
                    };
                }
                let mut positions = [0usize; 32];
                positions[0] = range.start + at;
                let mut members = 1;
                let limit = match style.combine {
                    Combine::Letters
                        if self.layout.vertical
                            && cluster
                                .as_bytes()
                                .first()
                                .is_some_and(u8::is_ascii_alphanumeric) =>
                    {
                        4
                    }
                    Combine::Lines => 32,
                    _ => 1,
                };
                if limit > 1 && !cluster.contains(['\t', '\u{fffc}']) {
                    while members < limit {
                        let Some(&(pos, part)) = iter.peek() else {
                            break;
                        };
                        let pos = range.start + start + pos;
                        if part.contains(['\t', '\u{fffc}'])
                            || self.doc.style(pos) != style
                            || (style.combine == Combine::Letters
                                && !part.bytes().all(|c| c.is_ascii_alphanumeric()))
                        {
                            break;
                        }
                        positions[members] = pos;
                        members += 1;
                        iter.next();
                    }
                    let em = pixels(style);
                    advance = if style.combine == Combine::Lines {
                        em * 0.52 * members.div_ceil(2) as f32
                    } else {
                        em
                    };
                }
                if style.tracking != 0 && !cluster.contains(['\t', '\u{fffc}']) {
                    advance = (advance + f32::from(style.tracking) * 96. / 7200.).max(0.5);
                }
                // Allow one Japanese stop or comma to hang into a free page
                // margin. It must never overlap a cell, a frame or a column.
                let hang = x <= width
                    && matches!(cluster, "、" | "。" | "，" | "．")
                    && !self.reflow
                    && p.table == 0
                    && frame.is_none()
                    && self.doc.setup.columns == 1
                    && x + advance - width
                        <= self.layout.edges[if self.layout.vertical { 3 } else { 1 }];
                if x + advance > width && !stops.is_empty() && !hang {
                    next = at;
                    if cluster.starts_with(|c: char| c.is_ascii_alphanumeric())
                        && let Some((idx, byte, saved_x)) = last_space
                        && saved_x > width * 0.42
                    {
                        next = byte;
                        stops.truncate(idx);
                        x = saved_x;
                    }
                    // Keep a short ruby base together. Avoid leaving opening
                    // brackets at the right edge or starting a line with a
                    // Japanese comma, full stop or closing bracket.
                    let mut cut = stops.len();
                    while cut > 1 {
                        let boundary = range.start + next;
                        let previous = stops[cut - 1].byte;
                        let in_base = self
                            .doc
                            .readings(boundary..boundary + 1)
                            .first()
                            .is_some_and(|r| {
                                r.base.start < boundary && r.base.start > range.start + start
                            });
                        let left = self.doc.text[previous..].chars().next().unwrap();
                        let right = text[next..].chars().next().unwrap();
                        let in_note = self.doc.note_at(boundary).is_some_and(|n| {
                            n.base.start < boundary
                                && n.base.end > boundary
                                && n.base.start > range.start + start
                        });
                        if !in_base
                            && !in_note
                            && !"（〔［｛〈《「『【〖‘“(".contains(left)
                            && !"、。，．・：；？！ー）〕］｝〉》」』】〗’”々,.!?):;"
                                .contains(right)
                        {
                            break;
                        }
                        let mut split = cut - 1;
                        while split > 0 && stops[split].members == 0 {
                            split -= 1;
                        }
                        if split == 0 {
                            break;
                        }
                        next = stops[split].byte - range.start;
                        x = stops[split].x;
                        cut = split;
                    }
                    stops.truncate(cut);
                    break;
                }
                h = h.max(pixels(style));
                for (i, byte) in positions[..members].iter().copied().enumerate() {
                    stops.push(Stop {
                        byte,
                        x: x + advance * (i as f32 / members as f32),
                        members: if i == 0 { members as u8 } else { 0 },
                    });
                }
                x += advance;
                if cluster == " " && members == 1 {
                    last_space = Some((stops.len(), at + 1, x));
                }
            }
            if h == 0. {
                h = pixels(self.doc.style(range.start + start));
            }
            stops.push(Stop {
                byte: range.start + next,
                x,
                members: 1,
            });
            let remaining = (width - x).max(0.);
            let shift = match align {
                Align::Center => remaining * 0.5,
                Align::Right => remaining,
                _ => 0.,
            };
            let spread =
                if (align == Align::Justify && next < text.len()) || align == Align::Distribute {
                    remaining
                        / stops
                            .iter()
                            .filter(|s| s.members > 0)
                            .count()
                            .saturating_sub(2)
                            .max(1) as f32
                } else {
                    0.
                };
            let last = stops.len() - 1;
            let mut group = 0;
            for (i, v) in stops.iter_mut().enumerate() {
                if i > 0 && i < last && v.members > 0 {
                    group += 1;
                }
                v.x += origin + inset + shift + spread * group as f32;
            }
            let guides = self.doc.readings(range.start + start..range.start + next);
            let reading_space = if guides.iter().any(|r| !r.below) {
                h * 0.56
            } else {
                0.
            };
            let below_space = if guides.iter().any(|r| r.below) {
                h * 0.56
            } else {
                0.
            };
            let emphasis_space = if stops[..last]
                .iter()
                .any(|s| self.doc.style(s.byte).emphasis)
            {
                h * 0.3
            } else {
                0.
            };
            let mut extent = p.height(h);
            let mut source_em = None;
            if let Some(g) = self.grid
                && p.pitch.is_none()
                && p.leading == Para::default().leading
            {
                extent = g.pitch.max(h);
                // Fixed rows place the baseline one em from the row top.
                // Mixed sizes and annotations still need the usual spacing.
                if h <= g.pitch
                    && reading_space + below_space + emphasis_space == 0.
                    && stops[..last]
                        .iter()
                        .all(|s| pixels(self.doc.style(s.byte)) == h)
                {
                    source_em = Some(h);
                }
            }
            if let Some(f) = frame
                && f.flow == Placement::Inline
                && text[start..next].contains('\u{fffc}')
            {
                extent = extent.max(f.h);
            }
            let height = extent + reading_space + below_space + emphasis_space;
            depth += height;
            let cost = size_of::<Line>() + stops.capacity() * size_of::<Stop>();
            self.line_budget = self
                .line_budget
                .checked_sub(cost)
                .ok_or(Problem::TooComplex)?;
            lines.push(Line {
                top: 0.,
                height,
                reading_space,
                below_space,
                emphasis_space,
                stops,
                bullet: None,
                source_em,
                source_face: None,
                positioned_script: false,
            });
            if next == text.len() {
                break;
            }
            start = next;
        }
        Ok(lines)
    }

    fn place(&mut self, mut line: Line, x: f32, y: f32) {
        line.top = y;
        for s in &mut line.stops {
            s.x += x;
        }
        self.current().lines.push(line);
    }
    fn text(&mut self, r: Range<usize>, p: &Para, bullet: Option<String>) -> Result<()> {
        let anchor = r.start;
        let indent = (f32::from(p.indent) * 5. * 96. / 25.4
            + if bullet.is_some() { 30. } else { 0. })
        .min(self.width * 0.7);
        let width = self.width - indent;
        let frame = self.frame(p, width);
        let mut inline = None;
        let mut wrap_bottom = None;
        if let (Some(pic), Some(f)) = (&p.picture, frame) {
            let at = r.start
                + self.doc.text[r.clone()]
                    .find('\u{fffc}')
                    .ok_or(Problem::Image)?;
            if f.flow == Placement::Inline {
                inline = Some((at, pic.clone(), f));
            } else {
                self.fit(
                    f.y + f.h + if f.flow == Placement::Block { 32. } else { 0. },
                    0..0,
                )?;
                let (x, y, w, h) =
                    self.layout
                        .physical(self.left() + indent + f.x, self.y + f.y, f.w, f.h);
                self.current().images.push(Figure {
                    x,
                    y,
                    w,
                    h,
                    at,
                    picture: pic.clone(),
                });
                if f.flow == Placement::Block {
                    self.y += f.h;
                }
                if f.flow == Placement::Wrap {
                    let bottom = self.y + f.y + f.h + f.gap;
                    if f.region(width).is_none() {
                        self.y = bottom
                    }
                    wrap_bottom = Some((self.layout.pages.len(), self.column, bottom));
                }
            }
        }
        let mut bullet = bullet;
        for mut line in self.wrap(r, width, p, p.align)? {
            self.fit(line.height, line.start()..line.end())?;
            let h = line.height;
            if line.start() == anchor && !p.shapes.is_empty() {
                let row = self.doc.row_at(anchor);
                let page = self.layout.pages.last().unwrap();
                let (left, top, _, _) = page.physical(self.left(), self.y, 0., 0.);
                let (paper_width, paper_height) = (page.width, page.height);
                for (index, shape) in p.shapes.iter().enumerate() {
                    let [dx, dy, w, h] = shape.rect.map(|n| f32::from(n) * 96. / 2540.);
                    let [l, r, t, b] = self.layout.edges;
                    let w = w.min(paper_width - l - r);
                    let h = h.min(paper_height - t - b);
                    let x = if self.layout.vertical {
                        left - w - dx
                    } else {
                        left + dx
                    };
                    let x = x.clamp(l, (paper_width - r - w).max(l));
                    let y = (top + dy).clamp(t, (paper_height - b - h).max(t));
                    self.current().drawings.push(Drawing {
                        row,
                        index,
                        rect: [x, y, w, h],
                    });
                }
            }
            if let Some((at, pic, f)) = &inline
                && (line.start()..line.end()).contains(at)
            {
                let x = self.left() + indent + line.x(*at);
                let y = self.y + line.center() - f.h * 0.5;
                let (x, y, w, h) = self.current().physical(x, y, f.w, f.h);
                self.current().images.push(Figure {
                    x,
                    y,
                    w,
                    h,
                    at: *at,
                    picture: pic.clone(),
                });
            }
            line.bullet = bullet.take();
            self.place(line, self.left() + indent, self.y);
            self.y += h;
        }
        if let Some((page, col, bottom)) = wrap_bottom
            && page == self.layout.pages.len()
            && col == self.column
        {
            self.y = self.y.max(bottom);
        }
        self.y += f32::from(p.after) * 96. / 2540.;
        Ok(())
    }
    // Row spans bind all intersecting rows into one pagination unit.
    fn table(
        &mut self,
        first: usize,
        start: usize,
        lines: &[&str],
        columns: usize,
        head: bool,
    ) -> Result<usize> {
        let (width, pad_x, pad_y) = self
            .grid
            .map_or((self.width / columns as f32, PAD, PAD), |g| {
                (self.width * g.column, self.width * g.inset, 0.)
            });
        if width < 19. {
            return Err(Problem::Page);
        }
        let mut end = first + 1;
        let mut byte = start;
        let mut heights = Vec::new();
        let mut content = Vec::new();
        while first + heights.len() < end {
            let row = first + heights.len();
            let p = self.doc.paragraphs.get(row).ok_or(Problem::Table)?;
            if p.table != self.doc.paragraphs[first].table || row > first && p.before != Break::None
            {
                return Err(Problem::Table);
            }
            let line = lines.get(row).ok_or(Problem::Table)?;
            let mut ranges = cells(line, byte);
            byte += line.len();
            ranges.resize(columns, byte..byte);
            byte += 1;
            let mut min = f32::from(p.row_height) * 96. / 2540.;
            for (col, r) in ranges.into_iter().enumerate() {
                let (cols, rows) = match self.doc.merge_at(row, col) {
                    Some((owner, m)) if owner == row && m.col == col => (m.cols, m.rows),
                    Some(_) => continue,
                    None => (1, 1),
                };
                end = end.max(row + rows);
                let w = cols as f32 * width;
                let wrapped = self.wrap(r, w - 2. * pad_x, p, p.alignment(col))?;
                let need = wrapped.iter().map(|l| l.height).sum::<f32>() + 2. * pad_y;
                if rows == 1 {
                    min = min.max(need);
                }
                content.push((row - first, col, w, rows, need, wrapped));
            }
            heights.push(min.max(2. * pad_y));
        }
        for &(offset, _, _, rows, need, _) in &content {
            let span = &mut heights[offset..offset + rows];
            let extra = (need - span.iter().sum::<f32>()).max(0.) / rows as f32;
            for h in span {
                *h += extra;
            }
        }
        let total = heights.iter().sum::<f32>();
        self.fit(total, start..byte - 1)?;
        for (offset, col, w, rows, _, wrapped) in content {
            let x = self.left() + col as f32 * width;
            let y = self.y + heights[..offset].iter().sum::<f32>();
            let rule = self.doc.paragraphs[first + offset]
                .rules
                .get(col)
                .copied()
                .or_else(|| {
                    self.grid.map(|_| CellRule {
                        edges: 0,
                        ..Default::default()
                    })
                });
            self.current().grid.push(Border {
                x,
                y,
                w,
                h: heights[offset..offset + rows].iter().sum(),
                head: head && offset == 0,
                rule,
            });
            let mut top = y + pad_y;
            for line in wrapped {
                let h = line.height;
                self.place(line, x + pad_x, top);
                top += h;
            }
        }
        self.y += total;
        Ok(end)
    }
    fn build(mut self) -> Result<Layout> {
        if !self.width.is_finite() || self.width < 19. || self.bottom - self.margin < 38. {
            return Err(Problem::Page);
        }
        self.layout.pages[0].width = self.layout.width;
        self.layout.pages[0].height = self.layout.height;
        self.layout.pages[0].vertical = self.layout.vertical;
        let mut start = 0;
        let mut number = 0;
        let mut last_table = 0;
        let mut placed_rows = 0;
        let mut columns = 0;
        let lines = self.doc.text.split('\n').collect::<Vec<_>>();
        for (i, (line, p)) in lines.iter().zip(&self.doc.paragraphs).enumerate() {
            let range = start..start + line.len();
            start += line.len() + 1;
            if i < placed_rows {
                continue;
            }
            if p.before != Break::None {
                self.new_column(p.before == Break::Page)?;
                if p.before == Break::Page {
                    self.size_for_break(p.paper)?;
                }
            }
            if p.table != 0 {
                if last_table != p.table {
                    columns = self.doc.paragraphs[i..]
                        .iter()
                        .take_while(|q| q.table == p.table)
                        .zip(&lines[i..])
                        .map(|(_, s)| s.matches('\t').count() + 1)
                        .max()
                        .unwrap_or(1);
                }
                placed_rows = self.table(i, range.start, &lines, columns, p.table != last_table)?;
            } else {
                if p.list != List::Number {
                    number = 0;
                }
                let marker = match p.list {
                    List::None => None,
                    List::Bullet => Some("•".into()),
                    List::Number => {
                        number += 1;
                        Some(format!("{number}."))
                    }
                };
                self.text(range, p, marker)?;
            }
            last_table = p.table;
        }
        Ok(self.layout)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::book::Ruby;
    #[test]
    fn large_document_pages_follow_memory_budget() {
        let mut book = Book::new(&"\n".repeat(1024));
        for p in &mut book.paragraphs[1..] {
            p.before = Break::Page;
        }
        assert_eq!(Layout::new(&book).unwrap().pages.len(), 1025);
        assert!(!pages_fit(usize::MAX));
        let mut limited = Builder::new(&book);
        limited.line_budget = 1;
        assert!(matches!(limited.build(), Err(Problem::TooComplex)));
    }
    #[test]
    fn japanese_wrapping_keeps_short_readings_and_closing_marks_together() {
        let mut b = Book::new("日本語の本「東京」の案内です。京都、と大阪。");
        let at = b.text.find("東京").unwrap();
        b.ruby.push(Ruby {
            base: at..at + 6,
            reading: "とうきょう".into(),
            below: false,
        });
        for cols in [5, 6, 7, 8, 9, 10] {
            let mut builder = Builder::new(&b);
            let advance = builder.advance(b.style(0), "東", 0.);
            let lines = builder
                .wrap(
                    0..b.text.len(),
                    advance * cols as f32 + 0.1,
                    &b.paragraphs[0],
                    b.paragraphs[0].align,
                )
                .unwrap();
            assert!(
                lines
                    .iter()
                    .any(|l| l.start() <= at && l.end() >= at + 6 && l.reading_space > 0.)
            );
            for line in &lines {
                let text = &b.text[line.start()..line.end()];
                assert!(
                    !text.starts_with(['、', '。', '」']) && !text.ends_with('「'),
                    "{cols}: {text}"
                );
            }
            assert_eq!(
                lines
                    .iter()
                    .map(|l| &b.text[l.start()..l.end()])
                    .collect::<String>(),
                b.text
            );
        }
    }
}
