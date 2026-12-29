//! Editable text offsets are UTF-8 byte boundaries. Paragraph attributes follow
//! logical lines, and a table row uses tab boundaries between its cells.
use crate::{
    document,
    locale::{Problem, Result},
};
use std::{ops::Range, sync::Arc};

#[derive(Debug, Copy, Clone, PartialEq, Eq, Default, Hash)]
pub enum Family {
    #[default]
    Sans,
    Serif,
    Korean,
    Batang,
    Installed(crate::fonts::Installed),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Script {
    #[default]
    Normal,
    Super,
    Sub,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Combine {
    #[default]
    None,
    // One horizontal group within a vertical column (縦中横).
    Letters,
    // Two short half-size lines of commentary (割注).
    Lines,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct Style {
    pub family: Family,
    pub size: u8,
    pub half_point: bool,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub emphasis: bool,
    /// Additional advance in hundredths of a point.
    pub tracking: i16,
    pub script: Script,
    pub combine: Combine,
    pub color: u32,
    pub fill: Option<u32>,
}

impl Style {
    pub fn points(self) -> f32 {
        f32::from(self.size) + if self.half_point { 0.5 } else { 0. }
    }
    pub fn set_points(&mut self, pt: f32) {
        if !pt.is_finite() {
            return;
        }
        let halves = (pt.clamp(6., 96.) * 2.).round() as u8;
        self.size = halves / 2;
        self.half_point = halves % 2 == 1;
    }
}
impl Default for Style {
    fn default() -> Self {
        Self {
            family: Family::Sans,
            size: 13,
            half_point: false,
            bold: false,
            italic: false,
            underline: false,
            strike: false,
            emphasis: false,
            tracking: 0,
            script: Script::Normal,
            combine: Combine::None,
            color: 0x233738,
            fill: None,
        }
    }
}

#[derive(Debug, Default, Copy, Clone, PartialEq, Eq)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
    Justify,
    Distribute,
}
#[derive(Debug, Default, Copy, Clone, PartialEq, Eq)]
pub enum List {
    #[default]
    None,
    Bullet,
    Number,
}
#[derive(Debug, Default, Copy, Clone, PartialEq, Eq)]
pub enum Break {
    #[default]
    None,
    Page,
    Column,
}
#[derive(Debug, Default, Copy, Clone, PartialEq, Eq)]
pub enum Paper {
    #[default]
    A4,
    A3,
    B5,
    Letter,
    Custom(u16, u16),
}

impl Paper {
    // JTD accepts sides down to 50 mm. Keep the existing upper bound for
    // imported paper, including ODT. The JTD writer checks its own ceiling.
    pub(crate) fn supports_size(w: u32, h: u32) -> bool {
        (5000..=60000).contains(&w) && (5000..=60000).contains(&h)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::A4 => "A4",
            Self::A3 => "A3",
            Self::B5 => "B5",
            Self::Letter => "Letter",
            Self::Custom(..) => "mm",
        }
    }
    fn millimeters(self) -> (f32, f32) {
        match self {
            Self::A4 => (210., 297.),
            Self::A3 => (297., 420.),
            Self::B5 => (182., 257.),
            Self::Letter => (215.9, 279.4),
            Self::Custom(w, h) => (f32::from(w) / 100., f32::from(h) / 100.),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Setup {
    pub paper: Paper,
    pub landscape: bool,
    pub vertical: bool,
    pub margin: u8,
    /// Optional left, right, top, bottom values in 0.01 mm.
    pub margins: Option<[u16; 4]>,
    pub columns: u8,
    pub numbers: bool,
    pub facing: bool,
    pub hide_first: bool,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            paper: Paper::A4,
            landscape: false,
            vertical: false,
            margin: 20,
            margins: None,
            columns: 1,
            numbers: false,
            facing: false,
            hide_first: false,
        }
    }
}
impl Setup {
    pub fn set_size(&mut self, w: u32, h: u32) {
        let (a, b) = (w.min(h), w.max(h));
        self.paper = match (a, b) {
            (21000, 29700) => Paper::A4,
            (29700, 42000) => Paper::A3,
            (18200, 25700) => Paper::B5,
            (21590, 27940) => Paper::Letter,
            _ if Paper::supports_size(a, b) => Paper::Custom(a as u16, b as u16),
            _ => return,
        };
        self.landscape = w > h;
    }
    pub fn mm100(self) -> [u16; 4] {
        self.margins.unwrap_or([u16::from(self.margin) * 100; 4])
    }
    pub fn edges(self) -> [f32; 4] {
        self.mm100().map(|n| f32::from(n) * 96. / 2540.)
    }
    pub fn set_margins(&mut self, m: [u16; 4]) {
        self.margin = (m[0].saturating_add(50) / 100).clamp(5, 60) as u8;
        self.margins = (m != [u16::from(self.margin) * 100; 4]).then_some(m);
    }
    pub fn paper_mm100(self) -> [u16; 2] {
        let (w, h) = self.dimensions_mm();
        [(w * 100.).round() as u16, (h * 100.).round() as u16]
    }
    pub fn dimensions_mm(self) -> (f32, f32) {
        let (w, h) = self.paper.millimeters();
        if self.landscape { (h, w) } else { (w, h) }
    }
    pub fn dimensions(self) -> (f32, f32) {
        let (w, h) = self.dimensions_mm();
        (w * 96. / 25.4, h * 96. / 25.4)
    }
}

#[derive(Debug, Default, Clone, Copy, Eq, PartialEq)]
pub enum Placement {
    #[default]
    Block,
    Inline,
    Wrap,
    Front,
}
impl Placement {
    pub fn floating(self) -> bool {
        matches!(self, Self::Wrap | Self::Front)
    }
}
#[derive(Debug, Default, Clone, Copy, Eq, PartialEq)]
pub struct Frame {
    pub placement: Placement,
    /// Local offsets and text clearance in hundredths of a millimeter.
    pub offset: [u16; 2],
    pub gap: u16,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub frame: Frame,
    pub bytes: Arc<[u8]>,
    pub mime: &'static str,
    pub width: u32,
    pub height: u32,
    pub display_width: u32,
}
// Account for each placement, including repeated references to compressed
// assets. Bound the working raster before decoding any pixel data.
#[derive(Default)]
pub(crate) struct ImageBudget {
    encoded: usize,
    rgba: u64,
}
impl ImageBudget {
    pub(crate) fn remaining(&self) -> usize {
        document::MAX_FILE - self.encoded
    }
    fn charge(&mut self, bytes: usize, width: u32, height: u32) -> Result<()> {
        let raster = (u64::from(width) * u64::from(height)).saturating_mul(4);
        if raster == 0 || raster > 256 * 1024 * 1024 {
            return Err(Problem::Image);
        }
        if bytes > self.remaining() || self.rgba + raster > 512 * 1024 * 1024 {
            return Err(Problem::TooComplex);
        }
        self.encoded += bytes;
        self.rgba += raster;
        Ok(())
    }
}
impl Picture {
    pub fn parse(data: Arc<[u8]>) -> Result<Arc<Self>> {
        Self::parse_with_budget(data, &mut ImageBudget::default())
    }
    pub(crate) fn parse_with_budget(
        data: Arc<[u8]>,
        budget: &mut ImageBudget,
    ) -> Result<Arc<Self>> {
        use image::{ImageFormat, ImageReader};
        if data.len() > budget.remaining() {
            return Err(Problem::Image);
        }
        let ty = image::guess_format(&data).map_err(|_| Problem::Image)?;
        if !matches!(ty, ImageFormat::Jpeg | ImageFormat::Png) {
            return Err(Problem::Image);
        }
        let (width, height) = ImageReader::with_format(std::io::Cursor::new(&*data), ty)
            .into_dimensions()
            .map_err(|_| Problem::Image)?;
        budget.charge(data.len(), width, height)?;
        // Dimensions alone also accept truncated streams.
        image::load_from_memory_with_format(&data, ty).map_err(|_| Problem::Image)?;
        Ok(Arc::new(Self {
            bytes: data,
            frame: Frame::default(),
            mime: ty.to_mime_type(),
            width,
            height,
            display_width: width,
        }))
    }
    pub fn size(&self, available: f32, height: f32) -> (f32, f32) {
        // ODT frames are read back in whole CSS pixels. Use the same width
        // when fitting to columns so a second save does not shrink the image.
        let ratio = self.height as f32 / self.width as f32;
        let limit = available.min(height / ratio);
        let width = limit
            .floor()
            .max(1.)
            .min(limit)
            .min(self.display_width as f32);
        (width, width * ratio)
    }
    pub fn paper_size(&self, setup: Setup, indent: u8) -> (f32, f32) {
        let (w, h) = setup.dimensions();
        let [l, r, t, b] = setup.edges();
        let (margins, block) = if setup.vertical {
            (t + b, l + r)
        } else {
            (l + r, t + b)
        };
        let n = f32::from(setup.columns);
        let (w, h) = if setup.vertical { (h, w) } else { (w, h) };
        let col = (w - margins - 6. * 96. / 25.4 * (n - 1.)) / n;
        let inset = (f32::from(indent) * 5. * 96. / 25.4).min(col * 0.7);
        if setup.vertical {
            self.size(h - block - 38., col - inset)
        } else {
            self.size(col - inset, h - block - 38.)
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct Shape {
    pub kind: Primitive,
    /// Paragraph-relative physical bounds, in hundredths of a millimeter.
    pub rect: [u16; 4],
    pub fill: Option<u32>,
    pub line: u32,
    pub weight: u16,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Primitive {
    Rectangle,
    Ellipse,
    Rising,
    Falling,
}
#[cfg(test)]
pub(crate) const TEST_SHAPE: Shape = Shape {
    kind: Primitive::Ellipse,
    rect: [0, 0, 3500, 2000],
    fill: Some(0xc8dffa),
    line: 0x204878,
    weight: 25,
};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellRule {
    /// Clockwise edges, starting at the top. Missing edges are visual only.
    pub edges: u8,
    pub color: u32,
    pub weight: u16,
    pub dashed: bool,
}
impl Default for CellRule {
    fn default() -> Self {
        Self {
            edges: 15,
            color: 0x253449,
            weight: 21,
            dashed: false,
        }
    }
}
/// Upper-left owner of a rectangular merged region. Covered slots remain
/// empty tab-separated cells. Their text is held by the owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellMerge {
    pub col: usize,
    pub cols: usize,
    pub rows: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Para {
    pub merges: Vec<CellMerge>,
    pub rules: Vec<CellRule>,
    /// Minimum table row height in hundredths of a millimeter. Zero is automatic.
    pub row_height: u16,
    /// Present only when cells in the same row use different alignments.
    pub cell_alignments: Vec<Align>,
    pub shapes: Vec<Shape>,
    pub align: Align,
    pub list: List,
    pub leading: u16,
    /// Absolute line pitch in hundredths of a millimeter, when selected.
    pub pitch: Option<u16>,
    pub indent: u8,
    /// Additional first-line inset in hundredths of a millimeter.
    pub first: i16,
    pub after: u16,
    pub before: Break,
    /// Oriented width and height for the section beginning at this page break.
    pub paper: Option<[u16; 2]>,
    pub table: u32,
    pub picture: Option<Arc<Picture>>,
}
impl Para {
    pub fn alignment(&self, col: usize) -> Align {
        self.cell_alignments.get(col).copied().unwrap_or(self.align)
    }
    pub fn set_alignments(&mut self, mut values: Vec<Align>) {
        if let Some(first) = values.first() {
            self.align = *first;
        }
        if values.iter().all(|&a| a == self.align) {
            values.clear()
        }
        self.cell_alignments = values;
    }
    pub fn line_height(&self) -> String {
        self.pitch.map_or_else(
            || format!("{}%", self.leading),
            |v| format!("{}mm", f32::from(v) / 100.),
        )
    }
    pub fn height(&self, em: f32) -> f32 {
        self.pitch.map_or_else(
            || em * f32::from(self.leading) / 100.,
            |v| (f32::from(v) * 96. / 2540.).max(em),
        )
    }
}
impl Default for Para {
    fn default() -> Self {
        Self {
            merges: Vec::new(),
            rules: Vec::new(),
            row_height: 0,
            cell_alignments: Vec::new(),
            shapes: Vec::new(),
            align: Align::Left,
            list: List::None,
            leading: 170,
            pitch: None,
            indent: 0,
            first: 0,
            after: 0,
            before: Break::None,
            paper: None,
            table: 0,
            picture: None,
        }
    }
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub struct Run {
    pub at: usize,
    pub style: Style,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct Ruby {
    pub base: Range<usize>,
    pub reading: String,
    pub below: bool,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct Footnote {
    pub base: Range<usize>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoredField {
    Link(String),
    Page,
    PrintDate,
}
impl StoredField {
    pub fn web_address(address: &str) -> bool {
        if address.len() > 2048
            || address
                .chars()
                .any(|c| c.is_control() || c.is_whitespace() || "<>\"\\`".contains(c))
        {
            return false;
        }
        let Some((scheme, rest)) = address.split_once("://") else {
            return false;
        };
        if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
            return false;
        }
        let Some(host) = rest.split(['/', '?', '#']).next() else {
            return false;
        };
        !host.is_empty() && !host.contains('@') && host.chars().any(char::is_alphanumeric)
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    pub base: Range<usize>,
    pub kind: StoredField,
}
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct Book {
    pub references: Vec<Reference>,
    pub text: String,
    pub runs: Vec<Run>,
    pub ruby: Vec<Ruby>,
    pub notes: Vec<Footnote>,
    pub paragraphs: Vec<Para>,
    pub setup: Setup,
    pub header: String,
    pub footer: String,
    pub even_header: String,
    pub even_footer: String,
}

#[derive(Debug, Copy, Clone, PartialEq)]
pub enum Format {
    Bold,
    Italic,
    Underline,
    Script(Script),
    DigitPair,
    First(i16),
    After(i16),
    Size(u8),
    SizeBy(i8),
    Face(Family),
    Ink(u32),
    AlignLeft,
    AlignCenter,
    AlignRight,
    Leading(u16),
    Pitch(u16),
    LeadingBy(i16),
    Indent(i8),
    Style(u8),
    Clear,
}

impl Format {
    /// Only these three alignments can be applied by the editor. The
    /// import model also retains other alignment values for display.
    pub fn alignment(self) -> Option<Align> {
        match self {
            Self::AlignLeft => Some(Align::Left),
            Self::AlignCenter => Some(Align::Center),
            Self::AlignRight => Some(Align::Right),
            _ => None,
        }
    }

    pub fn allowed_in_table(self) -> bool {
        !matches!(
            self,
            Self::Indent(_)
                | Self::First(_)
                | Self::After(_)
                | Self::Leading(_)
                | Self::LeadingBy(_)
        )
    }

    pub fn character(self) -> bool {
        !matches!(
            self,
            Self::AlignLeft
                | Self::AlignCenter
                | Self::AlignRight
                | Self::Leading(_)
                | Self::Pitch(_)
                | Self::LeadingBy(_)
                | Self::Indent(_)
                | Self::First(_)
                | Self::After(_)
                | Self::Style(_)
        )
    }
    pub fn apply(self, base: Style, s: &mut Style) {
        match self {
            Self::Bold => s.bold = !base.bold,
            Self::Italic => s.italic = !base.italic,
            Self::Underline => s.underline = !base.underline,
            Self::Script(v) => s.script = if base.script == v { Script::Normal } else { v },
            Self::DigitPair => {
                s.combine = if base.combine == Combine::Letters {
                    Combine::None
                } else {
                    Combine::Letters
                };
            }
            Self::Size(n) => s.set_points(f32::from(n)),
            Self::SizeBy(d) => s.set_points(s.points() + f32::from(d)),
            Self::Face(f) => s.family = f,
            Self::Ink(c) => s.color = c & 0xffffff,
            Self::Clear | Self::Style(0) => *s = Style::default(),
            Self::Style(n) => {
                *s = Style {
                    bold: true,
                    size: match n {
                        1 => 26,
                        2 => 20,
                        _ => 16,
                    },
                    ..Style::default()
                }
            }
            _ => {}
        }
    }
}

impl Book {
    pub fn section_start(&self, row: usize) -> usize {
        self.paragraphs[..=row]
            .iter()
            .rposition(|p| p.before == Break::Page)
            .unwrap_or(0)
    }
    pub fn setup_at(&self, row: usize) -> Setup {
        let mut setup = self.setup;
        if let Some([w, h]) = self.paragraphs[self.section_start(row)].paper {
            setup.set_size(w.into(), h.into())
        }
        setup
    }
    pub fn new(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            paragraphs: vec![Para::default(); text.matches('\n').count() + 1],
            runs: vec![Run {
                at: 0,
                style: Style::default(),
            }],
            references: Vec::new(),
            ruby: Vec::new(),
            notes: Vec::new(),
            setup: Setup::default(),
            header: String::new(),
            footer: String::new(),
            even_header: String::new(),
            even_footer: String::new(),
        }
    }
    pub fn cost(&self) -> usize {
        self.text.len()
            + self
                .references
                .iter()
                .map(|r| {
                    std::mem::size_of::<Reference>()
                        + if let StoredField::Link(v) = &r.kind {
                            v.len()
                        } else {
                            0
                        }
                })
                .sum::<usize>()
            + self
                .notes
                .iter()
                .map(|n| n.text.len() + std::mem::size_of::<Footnote>())
                .sum::<usize>()
            + self
                .paragraphs
                .iter()
                .map(|p| {
                    p.rules.len() * std::mem::size_of::<CellRule>()
                        + p.cell_alignments.len() * std::mem::size_of::<Align>()
                })
                .sum::<usize>()
            + self
                .paragraphs
                .iter()
                .map(|p| p.shapes.len() * std::mem::size_of::<Shape>())
                .sum::<usize>()
            + self.runs.len() * std::mem::size_of::<Run>()
            + self.paragraphs.len() * std::mem::size_of::<Para>()
            + self
                .ruby
                .iter()
                .map(|r| std::mem::size_of::<Ruby>() + r.reading.len())
                .sum::<usize>()
            + self
                .paragraphs
                .iter()
                .filter_map(|p| p.picture.as_ref())
                .map(|p| p.bytes.len())
                .sum::<usize>()
    }
    pub fn validate(&self) -> Result<()> {
        document::validate(&self.text)?;
        if self.ruby.len() > 16_384 {
            return Err(Problem::TooComplex);
        }
        let mut end = 0;
        for annotation in &self.ruby {
            let base = self
                .text
                .get(annotation.base.clone())
                .ok_or(Problem::Ruby)?;
            if annotation.base.start < end
                || base.is_empty()
                || base.contains(['\t', '\n', '\u{fffc}'])
                || annotation.reading.is_empty()
                || annotation.reading.len() > 2048
                || annotation.reading.contains(['\t', '\n'])
            {
                return Err(Problem::Ruby);
            }
            document::validate(&annotation.reading)?;
            end = annotation.base.end;
        }
        if self.references.len() > 4096 {
            return Err(Problem::TooComplex);
        }
        end = 0;
        for r in &self.references {
            let label = self.text.get(r.base.clone()).ok_or(Problem::Link)?;
            if label.is_empty()
                || r.base.start < end
                || label.contains(['\n', '\t', '\u{fffc}', '\u{2028}'])
                || !self.readings(r.base.clone()).is_empty()
                || self
                    .notes
                    .get(self.notes.partition_point(|n| n.base.end <= r.base.start))
                    .is_some_and(|n| n.base.start < r.base.end)
                || matches!(&r.kind,StoredField::Link(url) if !StoredField::web_address(url))
            {
                return Err(Problem::Link);
            }
            end = r.base.end;
        }
        if self.notes.len() > 1024 {
            return Err(Problem::TooComplex);
        }
        end = 0;
        for note in &self.notes {
            let marker = self.text.get(note.base.clone()).ok_or(Problem::Note)?;
            if note.base.start < end
                || marker.is_empty()
                || marker.len() > 80
                || marker.contains(['\n', '\t', '\u{fffc}'])
                || note.text.trim().is_empty()
                || note.text.chars().count() > 512
                || note.text.contains(['\n', '\t', '\u{fffc}'])
                || !self.readings(note.base.clone()).is_empty()
            {
                return Err(Problem::Note);
            }
            document::validate(&note.text)?;
            end = note.base.end;
        }
        for line in [
            &self.header,
            &self.footer,
            &self.even_header,
            &self.even_footer,
        ] {
            document::validate(line)?;
            if line.chars().count() > 80 || line.contains(['\n', '\t']) {
                return Err(Problem::Running);
            }
        }
        if self.paragraphs.iter().any(|p| {
            p.paper.is_some_and(|[w, h]| {
                p.before != Break::Page || !Paper::supports_size(w.into(), h.into())
            })
        }) {
            return Err(Problem::Page);
        }
        if self.text.matches('\n').count() + 1 != self.paragraphs.len()
            || self.runs.first().map(|r| r.at) != Some(0)
            || self.runs.iter().any(|r| !self.text.is_char_boundary(r.at))
            || self.runs.windows(2).any(|r| r[0].at >= r[1].at)
            || !(1..=3).contains(&self.setup.columns)
            || !(5..=60).contains(&self.setup.margin)
            || !self.setup.mm100().iter().all(|v| (500..=6000).contains(v))
            || matches!(self.setup.paper, Paper::Custom(w,h) if w > h || !Paper::supports_size(w.into(), h.into()))
        {
            return Err(Problem::Input);
        }
        if self.paragraphs.iter().any(|p| {
            !p.shapes.is_empty()
                && (p.table != 0
                    || p.shapes
                        .iter()
                        .any(|s| s.rect[2] == 0 || s.rect[3] == 0 || s.weight > 1000))
        }) {
            return Err(Problem::TooComplex);
        }
        if self.runs.len() > 65_536 {
            return Err(Problem::TooComplex);
        }
        let mut images = ImageBudget::default();
        for pic in self.paragraphs.iter().filter_map(|p| p.picture.as_ref()) {
            images.charge(pic.bytes.len(), pic.width, pic.height)?;
        }
        if self.cost() > document::MAX_FILE {
            return Err(Problem::TooComplex);
        }
        let mut rows = 0;
        let mut last_table = 0;
        for (line, para) in self.text.split('\n').zip(&self.paragraphs) {
            if let Some(pic) = &para.picture
                && (para.table != 0
                    || line.matches('\u{fffc}').count() != 1
                    || pic.display_width == 0)
            {
                return Err(Problem::Image);
            }
            if para.table != 0 {
                if para.rules.len() > 20
                    || para.row_height > 20000
                    || para.cell_alignments.len() > 20
                {
                    return Err(Problem::Table);
                }
                rows = if last_table == para.table {
                    rows + 1
                } else {
                    1
                };
                if rows > 100 || line.matches('\t').count() >= 20 {
                    return Err(Problem::Table);
                }
            }
            last_table = para.table;
        }
        self.validate_merges()
    }
    pub fn line_start(&self, line: usize) -> usize {
        if line == 0 {
            0
        } else {
            self.text
                .match_indices('\n')
                .nth(line - 1)
                .map_or(self.text.len(), |(i, _)| i + 1)
        }
    }
    pub fn row_at(&self, at: usize) -> usize {
        self.text[..at].matches('\n').count()
    }
    pub fn style(&self, at: usize) -> Style {
        self.runs[self.runs.partition_point(|r| r.at <= at).saturating_sub(1)].style
    }
    pub fn display_style(&self, at: usize) -> Style {
        let mut style = self.style(at);
        if let Some(r) = self.reference_at(at)
            && at < r.base.end
            && matches!(r.kind, StoredField::Link(_))
        {
            style.underline = true;
            if [0, 0x111111, 0x202124, Style::default().color].contains(&style.color) {
                style.color = 0x1553bb
            }
        }
        style
    }
    pub fn reference_at(&self, at: usize) -> Option<&Reference> {
        let n = self.references.partition_point(|r| r.base.start <= at);
        self.references
            .get(n.checked_sub(1)?)
            .filter(|r| r.base.end >= at)
    }
    pub fn note_at(&self, at: usize) -> Option<&Footnote> {
        let end = self.notes.partition_point(|n| n.base.start <= at);
        self.notes
            .get(end.checked_sub(1)?)
            .filter(|n| n.base.end >= at)
    }
    /// Group ruby follows the first base character, even when the group wraps.
    pub fn ruby_color(&self, ruby: &Ruby) -> u32 {
        self.display_style(ruby.base.start).color
    }

    pub fn readings(&self, range: Range<usize>) -> &[Ruby] {
        let a = self.ruby.partition_point(|r| r.base.end <= range.start);
        let z = self.ruby.partition_point(|r| r.base.start < range.end);
        &self.ruby[a..z.max(a)]
    }
    pub fn insert_style(&self, at: usize) -> Style {
        let mut style = if at == 0 || self.text.as_bytes().get(at - 1) == Some(&b'\n') {
            self.style(at)
        } else {
            self.style(at - 1)
        };
        if let Some(n) = self.note_at(at)
            && n.base.end == at
            && style.script == Script::Super
        {
            style.script = Script::Normal;
        }
        // Typing after a combined number must not extend its group.
        if at == 0 || at == self.text.len() || self.style(at).combine != style.combine {
            style.combine = Combine::None;
        }
        style
    }
    fn simplify(&mut self) {
        self.runs.dedup_by(|a, b| a.style == b.style);
    }
    fn split_at(&mut self, at: usize) {
        if let Err(i) = self.runs.binary_search_by_key(&at, |r| r.at) {
            self.runs.insert(
                i,
                Run {
                    at,
                    style: self.runs[i - 1].style,
                },
            );
        }
    }
    pub(crate) fn can_group_digits(&self, range: Range<usize>) -> bool {
        self.setup.vertical
            && self
                .text
                .get(range)
                .is_some_and(|v| v.len() == 2 && v.bytes().all(|c| c.is_ascii_digit()))
    }

    pub fn format(&mut self, mut range: Range<usize>, command: Format) -> Result<()> {
        if self.text.get(range.clone()).is_none() {
            return Err(Problem::Input);
        }
        if command == Format::DigitPair && !self.can_group_digits(range.clone()) {
            return Err(Problem::JtdDigits);
        }
        let start_line = self.row_at(range.start);
        let end_line = self.row_at(if range.is_empty() {
            range.end
        } else {
            self.text.floor_char_boundary(range.end - 1)
        });
        if !command.allowed_in_table()
            && self.paragraphs[start_line..=end_line]
                .iter()
                .any(|p| p.table != 0)
        {
            return Err(Problem::JtdTable);
        }
        if let Some(v) = command.alignment()
            && start_line == end_line
            && self.paragraphs[start_line].table != 0
        {
            let line = self.row_text(start_line);
            let first = self.text[line.start..range.start].matches('\t').count();
            let last = self.text[line.start..range.end.min(line.end)]
                .matches('\t')
                .count();
            let cols = self.text[line].matches('\t').count() + 1;
            let p = &mut self.paragraphs[start_line];
            let mut values = (0..cols).map(|c| p.alignment(c)).collect::<Vec<_>>();
            values[first..=last].fill(v);
            p.set_alignments(values);
            return Ok(());
        }
        let base = self.style(range.start);
        if !command.character() {
            for p in &mut self.paragraphs[start_line..=end_line] {
                if let Some(align) = command.alignment() {
                    p.align = align;
                    p.cell_alignments.clear();
                    continue;
                }
                match command {
                    Format::Leading(n) => {
                        p.leading = n.clamp(100, 300);
                        p.pitch = None;
                    }
                    Format::Pitch(n) => {
                        p.leading = 170;
                        p.pitch = Some(n.clamp(100, 5000));
                    }
                    Format::LeadingBy(d) => {
                        if let Some(v) = p.pitch {
                            p.pitch = Some(
                                v.saturating_add_signed(d.saturating_mul(5))
                                    .clamp(100, 5000),
                            )
                        } else {
                            p.leading = p.leading.saturating_add_signed(d).clamp(100, 300)
                        }
                    }
                    Format::Indent(d) => {
                        p.indent = p.indent.saturating_add_signed(d).min(10);
                        p.first = p.first.max(-i16::from(p.indent) * 500);
                    }
                    Format::First(d) => {
                        p.first = p
                            .first
                            .saturating_add(d)
                            .clamp(-i16::from(p.indent) * 500, 5000)
                    }
                    Format::After(d) => p.after = p.after.saturating_add_signed(d).min(5000),
                    Format::Style(_) => {
                        p.leading = 170;
                        p.pitch = None;
                        p.indent = 0;
                        p.first = 0;
                        p.after = 0;
                        p.align = Align::Left;
                        p.cell_alignments.clear();
                    }
                    _ => {}
                }
            }
            if !matches!(command, Format::Style(_)) {
                return Ok(());
            }
            range = self.line_start(start_line)..self.line_start(end_line + 1);
        }
        self.split_at(range.start);
        if range.end < self.text.len() {
            self.split_at(range.end);
        }
        for r in &mut self.runs {
            if range.contains(&r.at) || (range.is_empty() && r.at == range.start) {
                command.apply(base, &mut r.style);
            }
        }
        self.simplify();
        Ok(())
    }

    pub fn replace(&mut self, range: Range<usize>, value: &str, style: Style) -> Result<()> {
        if !self.text.is_char_boundary(range.start)
            || !self.text.is_char_boundary(range.end)
            || range.start > range.end
        {
            return Err(Problem::Input);
        }
        if self.text.len() - range.len() + value.len() > document::MAX_TEXT {
            return Err(Problem::TextSize);
        }
        let first = self.row_at(range.start);
        let last = self.row_at(range.end);
        let extra = value.matches('\n').count();
        document::check_paragraphs(self.paragraphs.len() - (last - first) + extra)?;
        let mut continuation = self.paragraphs[first].clone();
        continuation.before = Break::None;
        continuation.paper = None;
        continuation.picture = None;
        continuation.shapes.clear();
        continuation.merges.clear();
        let original_tail = self.paragraphs[last].clone();
        // Keep the asset with its object character when paragraphs split or merge.
        let mut assets = Vec::new();
        for row in [first, last] {
            if let Some(pic) = self.paragraphs[row].picture.take() {
                let start = self.line_start(row);
                if let Some(at) = self.text[start..]
                    .split('\n')
                    .next()
                    .and_then(|s| s.find('\u{fffc}'))
                {
                    let old = start + at;
                    if !range.contains(&old) {
                        let new = if old < range.start {
                            old
                        } else {
                            old - range.len() + value.len()
                        };
                        assets.push((new, pic));
                    }
                }
            }
        }
        let beginning = range.start == self.line_start(first);
        let new_last = first + extra;
        self.paragraphs.splice(
            first + 1..last + 1,
            std::iter::repeat_n(continuation, extra),
        );
        if beginning && (value.ends_with('\n') || value.is_empty() && first != last) {
            self.paragraphs[new_last] = original_tail;
            if extra > 0 {
                // The original page break belongs to the first new line, not both.
                if first == last {
                    self.paragraphs[new_last].before = Break::None;
                    self.paragraphs[new_last].paper = None;
                }
                self.paragraphs[first].picture = None;
                self.paragraphs[first].shapes.clear();
            }
        } else if first != last
            && !original_tail.shapes.is_empty()
            && range.end == self.line_start(last)
        {
            self.paragraphs[new_last]
                .shapes
                .extend(original_tail.shapes);
        }
        // Edits to a base invalidate its reading. Edits on either side keep
        // the annotation attached to the original characters.
        let shift = |base: &mut Range<usize>| {
            if base.end <= range.start {
                return true;
            }
            if base.start < range.end {
                return false;
            }
            base.start = base.start - range.len() + value.len();
            base.end = base.end - range.len() + value.len();
            true
        };
        self.ruby.retain_mut(|r| shift(&mut r.base));
        self.notes.retain_mut(|r| shift(&mut r.base));
        self.references.retain_mut(|r| shift(&mut r.base));
        let old_end = self.text.len();
        let tail = self.style(range.end);
        let i = self.runs.partition_point(|r| r.at < range.start);
        let j = self.runs.partition_point(|r| r.at <= range.end);
        self.runs.drain(i..j);
        for r in &mut self.runs[i..] {
            r.at = r.at - range.len() + value.len();
        }
        let mut at = i;
        if !value.is_empty() {
            self.runs.insert(
                i,
                Run {
                    at: range.start,
                    style,
                },
            );
            at += 1;
        }
        if range.end < old_end || self.runs.is_empty() {
            self.runs.insert(
                at,
                Run {
                    at: range.start + value.len(),
                    style: tail,
                },
            );
        }
        self.text.replace_range(range, value);
        self.paragraphs[new_last].picture = None;
        for (at, pic) in assets {
            let row = self.row_at(at);
            if self.paragraphs[row].table != 0 || self.paragraphs[row].picture.is_some() {
                return Err(Problem::Image);
            }
            self.paragraphs[row].picture = Some(pic);
        }
        self.simplify();
        Ok(())
    }
    pub(crate) fn edit_span(&self, next: &str, selected: Range<usize>) -> (usize, usize, usize) {
        // Anchor the edit on the caret so repeated characters keep the correct formatting.
        let a = selected.start;
        let tail_len = self.text.len() - selected.end;
        if next.len() >= a + tail_len
            && next.starts_with(&self.text[..a])
            && next.ends_with(&self.text[selected.end..])
        {
            (a, selected.end, next.len() - tail_len)
        } else {
            let common = self
                .text
                .bytes()
                .zip(next.bytes())
                .take_while(|(x, y)| x == y)
                .count();
            let first = self.text.floor_char_boundary(common);
            let mut suffix = self.text[first..]
                .bytes()
                .rev()
                .zip(next[first..].bytes().rev())
                .take_while(|(x, y)| x == y)
                .count();
            while suffix > 0
                && (!next.is_char_boundary(next.len() - suffix)
                    || !self.text.is_char_boundary(self.text.len() - suffix))
            {
                suffix -= 1;
            }
            (first, self.text.len() - suffix, next.len() - suffix)
        }
    }
    pub fn update_text(
        &mut self,
        next: &str,
        selected: Range<usize>,
        typing: Option<Style>,
    ) -> Result<()> {
        document::validate(next)?;
        let (start, end, after) = self.edit_span(next, selected);
        let face = typing.unwrap_or_else(|| {
            if end > start {
                self.style(start)
            } else {
                self.insert_style(start)
            }
        });
        self.replace(start..end, &next[start..after], face)
    }
}

#[cfg(test)]
mod image_tests {
    use super::*;
    #[test]
    fn large_document_image_budget_checks_dimensions_before_decode() {
        let mut budget = ImageBudget::default();
        for _ in 0..2 {
            budget.charge(9 * 1024 * 1024, 8000, 6000).unwrap();
        }
        assert_eq!(budget.charge(1, 8000, 6000), Err(Problem::TooComplex));
        assert_eq!(budget.charge(1, u32::MAX, u32::MAX), Err(Problem::Image));
        assert_eq!(
            budget.charge(document::MAX_FILE, 1, 1),
            Err(Problem::TooComplex)
        );
    }
}
