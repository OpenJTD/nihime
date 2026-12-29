//! The entry point for drops, the picker and files opened by the OS.
use crate::{
    book::Book,
    locale::{Language, Problem, Result},
};
use rjtd_model::{Block, Document, DocumentCore, Inline};
use std::path::Path;

// Word's published file and text ceilings, measured here in binary units
// and UTF-8 bytes. These are editor limits, not JTD field sizes.
pub const MAX_FILE: usize = 512 * 1024 * 1024;
pub const MAX_TEXT: usize = 32 * 1024 * 1024;
// Extracted binary streams and browser fonts are not documents.
pub const MAX_STREAM: usize = 16 * 1024 * 1024;
pub const MAX_FONT: usize = 16 * 1024 * 1024;

// A newline is one byte on disk but expands to a full paragraph in memory.
pub(crate) fn check_paragraphs(count: usize) -> Result<()> {
    if count.saturating_mul(size_of::<crate::book::Para>()) > 64 * 1024 * 1024 {
        return Err(Problem::TooComplex);
    }
    Ok(())
}
pub const EXAMPLE: &str = include_str!("../assets/senryu.txt");

pub struct DocumentFile {
    pub name: String,
    pub original: Option<DocumentCore>,
    /// Logical pages on paired sheets, checked once when the file opens.
    pub original_paired_pages: Option<usize>,
    geometry: Option<crate::layout::Imported>,
    saved_view: std::cell::OnceCell<Option<(Book, crate::layout::Layout)>>,
    pub jtd_source: bool,
    pub sample: bool,
    pub untitled: bool,
}

impl DocumentFile {
    pub fn blank(l: Language) -> Self {
        Self {
            name: format!("{}.jtd", l.untitled()),
            original_paired_pages: None,
            geometry: None,
            original: None,
            saved_view: Default::default(),
            jtd_source: false,
            sample: false,
            untitled: true,
        }
    }
    pub fn example() -> Self {
        Self {
            name: format!("{}.jtd", EXAMPLE.lines().next().expect("senryu title")),
            original_paired_pages: None,
            geometry: None,
            original: None,
            saved_view: Default::default(),
            jtd_source: false,
            sample: true,
            untitled: false,
        }
    }
    /// Reuse checked source positions for the editing sheet and preview.
    /// These measurements are never authored paragraph properties.
    pub fn edit_layout(&self, book: &Book) -> Result<crate::layout::Layout> {
        crate::layout::Layout::for_edit(book, self.geometry.as_ref())
    }

    pub fn draft_source<'a>(
        &'a self,
        book: &'a Book,
        layout: &'a crate::layout::Layout,
    ) -> crate::render::Source<'a> {
        use crate::render::Source;
        if layout.measured
            && let Some(core) = &self.original
        {
            return Source::Measured(book, layout, core);
        }
        Source::Draft(book, layout)
    }

    /// Render a verified Nihime file with its own immutable measured
    /// layout. A similar view header alone never selects this path.
    pub fn original_source(&self) -> Option<crate::render::Source<'_>> {
        use crate::render::Source;
        let core = self.original.as_ref()?;
        if let Some((book, layout)) = self.saved_view.get_or_init(|| {
            let doc = core.document();
            doc.compact_page_setup()?;
            let book = project(core).ok()?;
            if !crate::source_copy::matches_compact_source(doc, &book) {
                return None;
            }
            let layout = crate::layout::Layout::new(&book).ok()?;
            Some((book, layout))
        }) {
            return Some(Source::Draft(book, layout));
        }
        Some(Source::Original(core))
    }

    pub fn export_name(&self, extension: &str) -> String {
        let stem = Path::new(&self.name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Nihime");
        format!("{stem}.{extension}")
    }
    pub fn decode(name: String, data: &[u8]) -> Result<(Self, Book)> {
        if data.len() > MAX_FILE {
            return Err(Problem::FileSize);
        }
        let p = Path::new(&name);
        let ext = p
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let name = p
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.chars().any(char::is_control))
            .ok_or(Problem::Name)?
            .to_owned();
        let (original, body) = match ext.as_str() {
            "txt" => {
                let data = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data);
                // Even if every line ending is CRLF, normalization can at most halve it.
                if data.len() > MAX_TEXT * 2 {
                    return Err(Problem::TextSize);
                }
                let text = std::str::from_utf8(data).map_err(|_| Problem::BadText)?;
                let text = normalize(text);
                validate(&text)?;
                (None, Book::new(&text))
            }
            "odt" => (None, crate::odt::decode(data)?),
            "jtd" | "jtt" | "jttc" => {
                let mut doc = DocumentCore::from_bytes(data).map_err(|_| Problem::InvalidJtd)?;
                doc.set_file_name(&name);
                let book = project(&doc)?;
                (Some(doc), book)
            }
            _ => return Err(Problem::Unsupported),
        };
        body.validate()?;
        let original_paired_pages = original.as_ref().and_then(paired_pages);
        let geometry = original
            .as_ref()
            .and_then(|doc| crate::layout::Imported::read(doc, &body, original_paired_pages));
        Ok((
            Self {
                name,
                original,
                original_paired_pages,
                geometry,
                saved_view: Default::default(),
                jtd_source: ext == "jtd",
                sample: false,
                untitled: false,
            },
            body,
        ))
    }
}

pub(crate) fn project(doc: &DocumentCore) -> Result<Book> {
    let mut book = editable_body(doc.document())?;
    book.setup.vertical = doc.writing_mode() == rjtd_model::WritingMode::VerticalRl;
    // A text edit can invalidate the saved column ranges without changing
    // the manuscript paper. Do not infer its orientation from panel count.
    if book.setup.vertical
        && doc.document().page_size_mm100_candidate().is_none()
        && doc.document().compact_page_setup().is_none()
    {
        let sheet = doc.page_layout();
        orient_manuscript(&mut book, sheet.width_px(), sheet.height_px());
    }
    if book.paragraphs.iter().any(|p| p.table != 0)
        && (doc.document().compact_page_setup().is_some()
            || crate::jtd::measured_grid(doc.document()))
    {
        return Ok(book);
    }
    crate::projection::apply(doc, &mut book)?;
    book.normalize_structural_styles();
    Ok(book)
}

fn orient_manuscript(book: &mut Book, width: f32, height: f32) {
    let (w, h) = book.setup.dimensions();
    if width > height && (width - h).abs() < 1. && (height - w).abs() < 1. {
        book.setup.landscape = true;
    }
}

fn paired_pages(core: &DocumentCore) -> Option<usize> {
    let doc = core.document();
    let n = doc.metadata().saved_logical_page_count_candidate()? as usize;
    let sheets = core.page_count() as usize;
    if n < 2 || n.div_ceil(2) != sheets {
        return None;
    }
    // The current engine checks both panel ranges against the recorded
    // plan. A null or unfamiliar plan must not fall back to paper flags.
    let info: serde_json::Value = serde_json::from_str(&core.get_document_info()).ok()?;
    if let Some(plan) = info.get("sheetLayoutCandidate") {
        return paired_plan(plan, n, sheets).then_some(n);
    }
    // Older engines do not expose this field. Portrait invitations can
    // carry the same paper flags without two side-by-side panels.
    if !core.page_layout().landscape() {
        return None;
    }
    let [paper] = doc.paper_marks() else {
        return None;
    };
    let [pages] = doc.page_marks() else {
        return None;
    };
    let first = pages.entries().first()?;
    if first.index() != Some(0) || first.line_start() != Some(0) || paper.entries().len() <= sheets
    {
        return None;
    }
    // Variable-stride page marks cannot be indexed as fixed-size rows.
    // Check the sheet starts, including the next pair after the last face.
    paper.entries()[..=sheets]
        .iter()
        .enumerate()
        .all(|(i, e)| e.index() == (2 * i) as u32 && e.flags() >> 16 == 2)
        .then_some(n)
}

fn paired_plan(plan: &serde_json::Value, faces: usize, sheets: usize) -> bool {
    matches!(
        plan["basis"].as_str(),
        Some("vertical-manuscript" | "horizontal-ruled" | "horizontal-flow" | "paired-grid")
    ) && plan["panelsPerSheet"] == 2
        && plan["panelCount"] == faces
        && plan["renderedSheets"] == sheets
}

fn editable_body(doc: &Document) -> Result<Book> {
    if let Some(book) = crate::jtd::compact_body(doc)? {
        return Ok(book);
    }
    let raw = doc.plain_text();
    let mut text = normalize(&raw);
    // The model appends a terminator after every paragraph, even the last.
    if text.ends_with('\n') {
        text.pop();
    }
    validate(&text)?;
    let mut book = Book::new(&text);
    let mut offset = 0;
    let mut removed = 0;
    let mut breaks = raw.match_indices("\r\n").map(|(i, _)| i + 1).peekable();
    for block in doc.blocks() {
        let Block::Paragraph(p) = block else {
            continue;
        };
        for inline in p.inlines() {
            match inline {
                Inline::Text(t) => offset += t.text().len(),
                Inline::Ruby(annotation) => {
                    while breaks.next_if(|i| *i < offset).is_some() {
                        removed += 1;
                    }
                    let base = annotation.base_text();
                    let start = offset - removed;
                    let range = start..start + base.len();
                    if text.get(range.clone()) != Some(base) {
                        return Err(Problem::InvalidJtd);
                    }
                    book.ruby.push(crate::book::Ruby {
                        base: range,
                        reading: annotation.annotation_text().into(),
                        below: annotation.below_base_candidate(),
                    });
                    offset += base.len();
                }
                Inline::Unknown(_) => {}
            }
        }
        offset += 1;
    }
    crate::import::project(doc, &mut book, &raw)?;
    Ok(book)
}

/// The equivalent of rjtd cat for the already parsed document. Keep source
/// breaks and include a skipped vertical number only at its verified span.
/// Paragraph extraction and the editable projection have separate semantics.
pub fn source_text(doc: &Document) -> Result<String> {
    use rjtd_model::DocumentTextFlowKind::*;
    let flow = doc.document_text_flow().ok_or(Problem::InvalidJtd)?;
    let numbers = doc.tatechuyoko_candidates();
    let mut plain = String::new();
    for event in flow.events() {
        let value = match event.kind() {
            Text | Inline => event.text(),
            SkippedInline => {
                let Ok(idx) = numbers.binary_search_by_key(&(event.unit_start() + 1), |n| {
                    n.value_span().unit_start()
                }) else {
                    continue;
                };
                let n = &numbers[idx];
                if n.value_span().unit_end() + 1 != event.unit_end() || n.text() != event.text() {
                    continue;
                }
                n.text()
            }
            Control | Record | Opaque => continue,
        };
        if plain.len() + value.len() > MAX_TEXT {
            return Err(Problem::TextSize);
        }
        plain.push_str(value);
    }
    Ok(plain)
}

pub fn normalize(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

pub fn validate(text: &str) -> Result<()> {
    if text.len() > MAX_TEXT {
        return Err(Problem::TextSize);
    }
    check_paragraphs(text.matches('\n').count() + 1)?;
    if text
        .chars()
        .any(|c| (c < ' ' && c != '\n' && c != '\t') || matches!(c, '\u{fffe}' | '\u{ffff}'))
    {
        return Err(Problem::BadText);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manuscript_orientation_survives_loss_of_panel_ranges() {
        let mut book = Book::new("縦");
        book.setup.vertical = true;
        let (w, h) = book.setup.dimensions();
        orient_manuscript(&mut book, w, h);
        orient_manuscript(&mut book, h, w + 10.);
        assert!(!book.setup.landscape);
        orient_manuscript(&mut book, h, w);
        orient_manuscript(&mut book, h, w);
        assert_eq!(book.setup.paper_mm100(), [29700, 21000]);
    }

    #[test]
    fn paired_plan_requires_agreement_with_both_counts() {
        let mut plan = serde_json::json!({
            "basis": "vertical-manuscript", "panelsPerSheet": 2,
            "panelCount": 5, "renderedSheets": 3, "decoded": false
        });
        assert!(paired_plan(&plan, 5, 3));
        assert!(!paired_plan(&plan, 6, 3));
        assert!(!paired_plan(&plan, 5, 5));
        assert!(!paired_plan(&serde_json::Value::Null, 5, 3));
        plan["basis"] = "horizontal-flow".into();
        plan["panelCount"] = 2.into();
        plan["renderedSheets"] = 1.into();
        assert!(paired_plan(&plan, 2, 1));
        plan["basis"] = "other".into();
        assert!(!paired_plan(&plan, 2, 1));
    }

    #[test]
    fn annotations_follow_model_offsets_and_survive_unrelated_edits() {
        use rjtd_model::{Paragraph, RubyAnnotation, TextRun, UnknownObject, UnknownStyle};
        let unknown = UnknownStyle::from_stream("synthetic", vec![]);
        let ruby = RubyAnnotation::new(
            "東京",
            "とうきょう",
            0,
            UnknownObject::new(unknown.source().clone(), vec![]),
        );
        let doc = Document::new(
            Default::default(),
            vec![Block::Paragraph(Paragraph::new(
                vec![
                    Inline::Text(TextRun::new("표지\r\n本日", None)),
                    Inline::Ruby(ruby),
                ],
                None,
            ))],
        );
        let b = editable_body(&doc).unwrap();
        assert_eq!(b.text, "표지\n本日東京");
        let mut d = crate::draft::Draft::from_book(b);
        d.replace("𠮷").unwrap();
        let r = &d.book().ruby[0];
        assert_eq!(&d.text()[r.base.clone()], "東京");
        d.select(r.base.start, r.base.end);
        let mut other = crate::draft::Draft::new("");
        other
            .paste_package(d.selected(), &d.copy_package().unwrap())
            .unwrap();
        assert_eq!(other.book().ruby[0].reading, "とうきょう");
        d.replace("京都").unwrap();
        assert!(d.book().ruby.is_empty());
        assert!(d.undo());
        d.set_reading("トウキョウ").unwrap();
        assert_eq!(d.book().ruby[0].reading, "トウキョウ");
        d.set_reading("").unwrap();
        assert!(d.book().ruby.is_empty());
    }
    #[test]
    fn large_document_text_and_paragraphs() {
        assert_eq!(MAX_FILE, 512 * 1024 * 1024);
        let mut text = "a".repeat(32 * 1024 * 1024);
        let (_, body) = DocumentFile::decode("large.txt".into(), text.as_bytes()).unwrap();
        assert_eq!(body.text.len(), MAX_TEXT);
        drop(body);
        text.push('a');
        assert_eq!(validate(&text), Err(Problem::TextSize));
        drop(text);
        let (_, mut book) = DocumentFile::decode("lines.txt".into(), &vec![b'\n'; 20_000]).unwrap();
        book.replace(0..0, "\n", Default::default()).unwrap();
        assert_eq!(book.paragraphs.len(), 20_002);
        assert_eq!(check_paragraphs(usize::MAX), Err(Problem::TooComplex));
    }
    #[test]
    fn import_limits_and_utf8() {
        let (file, body) =
            DocumentFile::decode("便り.TXT".into(), "\u{feff}行\r\n次\r".as_bytes()).unwrap();
        assert_eq!(body.text, "行\n次\n");
        assert_eq!(file.export_name("odt"), "便り.odt");
        assert!(DocumentFile::decode("x.txt".into(), b"\x81\x40").is_err());
        assert!(DocumentFile::decode("x.txt".into(), b"x\0y").is_err());
        assert!(DocumentFile::decode("x.jtd".into(), b"damaged").is_err());
        assert!(DocumentFile::decode("x.pdf".into(), b"text").is_err());
        assert!(validate(&"あ".repeat(360_000)).is_ok());
    }
}
