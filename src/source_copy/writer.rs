//! Bridge the editable UTF-8 projection and checked rjtd source positions.
use super::*;
use crate::book::{Script, Style};
use crate::document::source_text;
#[cfg(test)]
use rjtd_model::JtdFontEdit;
use rjtd_model::{JtdColor, JtdFace, JtdScript, JtdStyleEdit};

fn face(s: Style) -> JtdFace {
    JtdFace {
        bold: s.bold,
        italic: s.italic,
        underline: s.underline,
        script: match s.script {
            Script::Normal => JtdScript::Normal,
            Script::Super => JtdScript::Superscript,
            Script::Sub => JtdScript::Subscript,
        },
    }
}

fn style_change(a: Style, b: Style) -> Option<JtdStyleEdit<'static>> {
    if a == b {
        return None;
    }
    let mut edit = JtdStyleEdit::default();
    if a.family != b.family {
        edit.family = Some(b.family.name());
    }
    if face(a) != face(b) {
        edit.face = Some(face(b));
    }
    if a.points() != b.points() {
        edit.size_mm100 = Some((b.points() * 2540. / 72.).round() as u16);
    }
    if a.color != b.color {
        let [_, r, g, blue] = b.color.to_be_bytes();
        edit.color = Some(if b.color == Style::default().color {
            JtdColor::Automatic
        } else {
            JtdColor::Rgb([r, g, blue])
        });
    }
    (edit != JtdStyleEdit::default()).then_some(edit)
}

fn settings(b: &Book) -> rjtd_model::JtdPageSetup {
    rjtd_model::JtdPageSetup {
        size: b.setup.paper_mm100(),
        margins: b.setup.mm100(),
        vertical: b.setup.vertical,
    }
}

fn running(b: &Book) -> rjtd_model::JtdRunningText<'_> {
    rjtd_model::JtdRunningText {
        header: &b.header,
        footer: &b.footer,
        even_header: &b.even_header,
        even_footer: &b.even_footer,
        facing: b.setup.facing,
        numbers: b.setup.numbers,
        hide_first: b.setup.hide_first,
    }
}

fn tables(book: &Book) -> Result<Vec<rjtd_model::JtdTableSpec>> {
    use crate::book::Align;
    use rjtd_model::{JtdAlignment, JtdCellSpec, JtdTableSpec};
    let mut result = Vec::new();
    let mut prior = 0;
    for (i, (p, s)) in book
        .paragraphs
        .iter()
        .zip(book.text.split('\n'))
        .enumerate()
    {
        if p.table != 0 {
            if prior != p.table {
                result.push(JtdTableSpec {
                    first_row: i,
                    rows: Vec::new(),
                });
            }
            let mut cells = Vec::new();
            for (col, _) in s.split('\t').enumerate() {
                let mut cell = JtdCellSpec::default();
                if !book.covered(i, col) {
                    cell.alignment = match p.alignment(col) {
                        Align::Left => JtdAlignment::Left,
                        Align::Center => JtdAlignment::Center,
                        Align::Right => JtdAlignment::Right,
                        _ => return Err(Problem::JtdFormat),
                    };
                    if let Some((_, m)) = book.merge_at(i, col) {
                        cell.columns = m.cols;
                        cell.rows = m.rows;
                    }
                }
                cells.push(cell);
            }
            result.last_mut().ok_or(Problem::Table)?.rows.push(cells);
        }
        prior = p.table;
    }
    Ok(result)
}

fn paint_changes(before: &Book, book: &Book) -> Result<Vec<Option<rjtd_model::JtdTablePaint>>> {
    use rjtd_model::{JtdRulePreset as Pen, JtdTablePaint};
    let mut updates = Vec::new();
    let mut i = 0;
    while i < book.paragraphs.len() {
        let id = book.paragraphs[i].table;
        if id == 0 {
            i += 1;
            continue;
        }
        let start = i;
        i += book.paragraphs[start..]
            .iter()
            .take_while(|p| p.table == id)
            .count();
        let rows = &book.paragraphs[start..i];
        if before
            .paragraphs
            .get(start..i)
            .is_some_and(|old| old.iter().zip(rows).all(|(a, b)| a.rules == b.rules))
        {
            updates.push(None);
            continue;
        }
        let rule = rows[0].rules.first().ok_or(Problem::Table)?;
        let preset = match (rule.dashed, rule.weight) {
            (false, 21) => Pen::Thin,
            (true, 21) => Pen::Dashed,
            (false, 65) => Pen::Thick,
            _ => return Err(Problem::JtdFormat),
        };
        let [0, r, g, b] = rule.color.to_be_bytes() else {
            return Err(Problem::JtdFormat);
        };
        let mut edges = Vec::new();
        for row in rows {
            if row
                .rules
                .iter()
                .any(|c| (c.dashed, c.weight, c.color) != (rule.dashed, rule.weight, rule.color))
            {
                return Err(Problem::JtdFormat);
            }
            edges.push(row.rules.iter().map(|cell| cell.edges).collect());
        }
        updates.push(Some(JtdTablePaint {
            preset,
            color: [r, g, b],
            edges,
        }));
    }
    Ok(updates)
}

fn body(file: Option<&DocumentFile>, book: &Book) -> Result<Vec<u8>> {
    let Some((file, core)) = file.and_then(|f| f.original.as_ref().map(|c| (f, c))) else {
        let plain = Document::create_jtd_with_tables(
            &book.text.replace('\u{fffc}', ""),
            &tables(book)?,
            MAX_FILE,
        )
        .map_err(|_| Unsupported)?;
        return rjtd_model::parse_document(&plain)
            .and_then(|doc| doc.prepare_original_page_setup(settings(book), MAX_FILE))
            .map_err(|_| Problem::JtdFormat);
    };
    if !file.jtd_source {
        return Err(Unsupported);
    }
    let doc = core.document();
    let before = crate::document::project(core)?;
    let has_tables = |b: &Book| b.paragraphs.iter().any(|p| p.table != 0);
    if before.text != book.text
        && (has_tables(&before)
            || !before.ruby.is_empty()
            || before.paragraphs.iter().any(|p| p.picture.is_some())
            || doc
                .document_text_flow()
                .is_some_and(|flow| flow.events().len() > 1))
        && let Some(pos) = crate::jtd::Positions::source(doc, &before.text)
        && let Some(edits) = pos.replacements(&before, book)
        && let Ok(bytes) = doc.prepare_original_text_edits(&edits, MAX_FILE)
    {
        return Ok(bytes);
    }
    if (has_tables(book) || has_tables(&before))
        && (before.text != book.text || tables(&before)? != tables(book)?)
    {
        let specs = tables(book)?;
        // Measure the target offsets, then let the source writer replace
        // just the checked body and related page streams in the original.
        let plain = book.text.replace('\u{fffc}', "");
        let target = Document::create_jtd_with_tables(&plain, &specs, MAX_FILE)
            .and_then(|data| rjtd_model::parse_document(&data))
            .map_err(|_| Problem::Table)?;
        let pos = crate::jtd::Positions::source(&target, &plain).ok_or(Problem::JtdFormat)?;
        let rows = crate::jtd::measured_lines(book, Some(&pos))?;
        return doc
            .prepare_original_table_layout(&plain, &specs, &rows, MAX_FILE)
            .map_err(|_| Problem::JtdFormat);
    }
    if before.text == book.text {
        return Ok(doc
            .source_containers()
            .first()
            .ok_or(Unsupported)?
            .bytes()
            .to_vec());
    }
    // Keep the byte-local legacy path for substitutions, including projections
    // with a separate picture anchor or a synthetic paragraph boundary.
    // Compact documents need the model's container and view updates even
    // when replacing a single UTF-16 unit in an older Nihime file.
    if doc.compact_page_setup().is_none()
        && before.text.encode_utf16().count() == book.text.encode_utf16().count()
        && let Ok(copy) = patch(doc, &book.text)
    {
        return Ok(copy);
    }
    // A table separator, hidden value or generated break is not ordinary text.
    let original = source_text(doc)?;
    let plain = |b: &Book| b.text.replace('\u{fffc}', "");
    let previous = plain(&before);
    let text = if original == previous {
        plain(book)
    } else if original.strip_suffix('\n') == Some(previous.as_str()) {
        format!("{}\n", plain(book))
    } else {
        return Err(Unsupported);
    };
    match doc.save_jtd_with_text(&text, MAX_FILE) {
        Ok(copy) => Ok(copy),
        Err(_) if text == book.text && doc.default_font_size_mm100_candidate().is_some() => {
            let lines = crate::jtd::measured_lines(book, None)?;
            doc.prepare_original_line_layout(Some(&text), &lines, MAX_FILE)
                .map_err(|_| Unsupported)
        }
        Err(_) => Err(Unsupported),
    }
}

fn style_edits<'a>(doc: &Document, before: &Book, book: &'a Book) -> Result<Vec<JtdStyleEdit<'a>>> {
    if before.text != book.text {
        return Err(Unsupported);
    }
    let mut edits = Vec::new();
    let positions = crate::jtd::Positions::source(doc, &book.text).ok_or(Problem::JtdFormat)?;
    for span in positions.spans {
        let mut unit = span.unit;
        let mut active = None;
        let text = &book.text[span.bytes.clone()];
        for (i, c) in text.char_indices().chain([(text.len(), '\0')]) {
            let byte = span.bytes.start + i;
            let change = if i == text.len() {
                None
            } else {
                style_change(before.style(byte), book.style(byte))
            };
            if let Some((start, unit_start, style)) = active
                && Some(style) != change
            {
                edits.push(JtdStyleEdit {
                    unit_start,
                    expected: &book.text[start..byte],
                    ..style
                });
                active = None;
            }
            if active.is_none()
                && let Some(style) = change
            {
                active = Some((byte, unit, style));
            }
            unit += c.len_utf16();
        }
    }
    edits.sort_by_key(|e| e.unit_start);
    Ok(edits)
}

/// Detect edits for which there is no observed JTD record. Retain an
/// unchanged source verbatim, including its opaque and read-only properties.
pub fn save_issue(file: &DocumentFile, book: &Book) -> Option<Problem> {
    if file.jtd_source && file.original.is_some() {
        // A producer may already contain a feature we cannot create. The
        // byte-preserving route can still keep the original payload.
        return None;
    }
    unsupported_creation(book)
}

pub(crate) fn matches_compact_source(doc: &Document, current: &Book) -> bool {
    doc.compact_page_setup().is_some()
        && doc.source_containers().first().is_some_and(|source| {
            encode_document(None, current).is_ok_and(|copy| copy == source.bytes())
        })
}

/// Explicitly build a new JTD from the editable contents of a template.
/// No original-source operation may fall back to this conversion.
pub fn create_jtd(book: &Book) -> Result<Vec<u8>> {
    book.validate()?;
    encode_document(None, book)
}

pub fn encode(file: &DocumentFile, book: &Book) -> Result<Vec<u8>> {
    if file.original.is_some() && !file.jtd_source {
        return Err(Unsupported);
    }
    book.validate()?;
    if let Some(core) = file.original.as_ref().filter(|_| file.jtd_source) {
        let doc = core.document();
        let source = doc.source_containers().first().ok_or(Unsupported)?.bytes();
        let current = crate::document::project(core)?;
        if &current == book {
            return Ok(source.to_vec());
        }
        // A complete byte match proves this container has no extra streams,
        // unknown records or producer-specific bytes that rebuilding can discard.
        // Otherwise use the loss-preserving source writer below.
        if matches_compact_source(doc, &current) {
            return encode_document(None, book);
        }
    }
    encode_document(file.jtd_source.then_some(file), book)
}

fn encode_document(file: Option<&DocumentFile>, book: &Book) -> Result<Vec<u8>> {
    if file.is_none()
        && let Some(issue) = unsupported_creation(book)
    {
        return Err(issue);
    }
    // Edit literal numbers before applying fonts. Unwrap only mapped
    // tatechuyoko spans, never arbitrary cached field text.
    let unwrapped;
    let mut source = file;
    if let Some(core) = file.and_then(|f| f.original.as_ref()) {
        let doc = core.document();
        let digits = doc.tatechuyoko_candidates();
        if !digits.is_empty() {
            let old = crate::document::project(core)?;
            if old.text != book.text || old.runs != book.runs {
                let edits = digits
                    .iter()
                    .map(|v| rjtd_model::JtdControlEdit::Tatechuyoko {
                        unit_start: v.value_span().unit_start(),
                        expected: v.text(),
                        enabled: false,
                    })
                    .collect::<Vec<_>>();
                let data = doc
                    .prepare_original_control_edits(&edits, MAX_FILE)
                    .map_err(|_| Problem::JtdFormat)?;
                let (staged, plain) = DocumentFile::decode("unwrapped.jtd".into(), &data)?;
                if plain.text != old.text
                    || !staged
                        .original
                        .as_ref()
                        .ok_or(Unsupported)?
                        .document()
                        .tatechuyoko_candidates()
                        .is_empty()
                {
                    return Err(Problem::JtdFormat);
                }
                unwrapped = staged;
                source = Some(&unwrapped);
            }
        }
    }
    let mut bytes = body(source, book)?;
    let reopen =
        |bytes: &[u8]| DocumentFile::decode("verify.jtd".into(), bytes).map_err(|_| Unsupported);
    let (mut staged, mut before) = reopen(&bytes)?;
    if settings(&before) != settings(book) {
        bytes = staged
            .original
            .as_ref()
            .ok_or(Unsupported)?
            .document()
            .prepare_original_page_setup(settings(book), MAX_FILE)
            .map_err(|_| Problem::JtdFormat)?;
        (staged, before) = reopen(&bytes)?;
    }
    if running(&before) != running(book) {
        bytes = staged
            .original
            .as_ref()
            .ok_or(Unsupported)?
            .document()
            .prepare_original_running_text(running(book), MAX_FILE)
            .map_err(|_| Problem::JtdFormat)?;
        (staged, before) = reopen(&bytes)?;
    }
    let pictures = crate::jtd::pictures(
        staged.original.as_ref().ok_or(Unsupported)?.document(),
        &before,
        book,
    )?;
    if !pictures.is_empty() {
        bytes = staged
            .original
            .as_ref()
            .ok_or(Unsupported)?
            .document()
            .prepare_original_pictures(&pictures, MAX_FILE)
            .map_err(|_| Problem::JtdFormat)?;
        (staged, before) = reopen(&bytes)?;
    }
    let controls = crate::jtd::controls(
        staged.original.as_ref().ok_or(Unsupported)?.document(),
        &before,
        book,
    )?;
    if !controls.is_empty() {
        bytes = staged
            .original
            .as_ref()
            .ok_or(Unsupported)?
            .document()
            .prepare_original_control_edits(&controls, MAX_FILE)
            .map_err(|_| Problem::JtdFormat)?;
        (staged, before) = reopen(&bytes)?;
    }
    if before.runs != book.runs {
        let core = staged.original.as_ref().ok_or(Unsupported)?;
        let edits = style_edits(core.document(), &before, book)?;
        if !edits.is_empty() {
            bytes = core
                .document()
                .prepare_original_style_edits(&edits, MAX_FILE)
                .map_err(|_| Problem::JtdFormat)?;
            (staged, before) = reopen(&bytes)?;
        }
    }
    if before.runs != book.runs {
        let doc = staged.original.as_ref().ok_or(Unsupported)?.document();
        let pairs = crate::jtd::number_groups(doc, book)?;
        if !pairs.is_empty() {
            bytes = doc
                .prepare_original_control_edits(&pairs, MAX_FILE)
                .map_err(|_| Problem::JtdFormat)?;
            (staged, before) = reopen(&bytes)?;
        }
    }
    if before.references != book.references {
        let doc = staged.original.as_ref().ok_or(Unsupported)?.document();
        let changes = crate::jtd::fields(doc, &before, book)?;
        bytes = doc
            .prepare_original_fields(&changes, MAX_FILE)
            .map_err(|_| Problem::JtdObject)?;
        (staged, before) = reopen(&bytes)?;
    }
    if before.notes != book.notes {
        let [note] = book.notes.as_slice() else {
            return Err(Problem::JtdNote);
        };
        let doc = staged.original.as_ref().ok_or(Unsupported)?.document();
        let start = crate::jtd::Positions::source(doc, &book.text)
            .and_then(|p| p.unit(&book.text, &note.base))
            .ok_or(Problem::JtdNote)?;
        bytes = doc
            .prepare_original_footnote(start, &note.text, MAX_FILE)
            .map_err(|_| Problem::JtdNote)?;
        (staged, before) = reopen(&bytes)?;
    }
    let paint = paint_changes(&before, book)?;
    if paint.iter().any(Option::is_some) {
        bytes = staged
            .original
            .as_ref()
            .ok_or(Unsupported)?
            .document()
            .prepare_original_table_paints(&paint, MAX_FILE)
            .map_err(|_| Problem::JtdFormat)?;
        (staged, before) = reopen(&bytes)?;
    }
    if before != *book {
        return Err(Problem::JtdFormat);
    }
    let doc = staged.original.as_ref().ok_or(Unsupported)?.document();
    let modern = doc.compact_page_setup().is_some()
        || book.paragraphs.iter().any(|p| p.table != 0) && crate::jtd::measured_grid(doc)
        || doc.writing_mode_candidate().is_some()
            && doc.section_source_candidate().is_none()
            && doc
                .page_marks()
                .first()
                .is_some_and(|p| p.family() == "fixed84")
            && doc.document_text_flow().is_some_and(|f| {
                f.events().iter().all(|e| {
                    e.kind() == DocumentTextFlowKind::Text
                        || e.kind() == DocumentTextFlowKind::Record
                            && rjtd_model::JtdParagraphFormat::from_record(e.raw_words()).is_some()
                })
            });
    if !modern {
        return Ok(bytes);
    }
    let positions = crate::jtd::Positions::source(doc, &book.text).ok_or(Problem::JtdFormat)?;
    let lines = crate::jtd::measured_lines(book, Some(&positions))?;
    // A same-width source substitution that keeps every wrap and sheet
    // boundary should retain the producer's existing page data byte for byte.
    if let Some(core) = file.and_then(|f| f.original.as_ref())
        && core.document().compact_page_setup().is_none()
        && let Ok(old) = crate::document::project(core)
        && old.text.encode_utf16().count() == book.text.encode_utf16().count()
        && old.paragraphs == book.paragraphs
        && old.setup == book.setup
        && old.runs == book.runs
        && let Some(pos) = crate::jtd::Positions::source(core.document(), &old.text)
        && crate::jtd::measured_lines(&old, Some(&pos)).is_ok_and(|v| v == lines)
    {
        return Ok(bytes);
    }
    let result = doc
        .prepare_original_line_layout(None, &lines, MAX_FILE)
        .map_err(|_| Problem::JtdFormat)?;
    let (_, verified) = reopen(&result)?;
    if verified != *book {
        return Err(Problem::JtdFormat);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        book::{Family, Format},
        draft::Draft,
        locale::Language,
    };

    #[test]
    #[ignore = "requires controlled OPENJTD_FIXTURES"]
    fn edits_in_two_native_cells_preserve_rules() {
        let dir = std::path::PathBuf::from(std::env::var_os("OPENJTD_FIXTURES").unwrap());
        for name in [
            "table-3x3",
            "table-2x5",
            "table-border-red",
            "table-border-none",
            "table-border-dashed",
            "table-border-thick",
        ] {
            let bytes = std::fs::read(dir.join(format!("{name}.jtd"))).unwrap();
            let (file, mut b) = DocumentFile::decode("source.jtd".into(), &bytes).unwrap();
            let first = b.paragraphs.iter().position(|p| p.table != 0).unwrap();
            for i in [first + 1, first] {
                let r = b.row_text(i);
                let at = b.text[r.clone()].find('\t').unwrap() + r.start;
                b.replace(at..at, "春", b.style(at - 1)).unwrap();
            }
            let data = encode(&file, &b).unwrap_or_else(|e| panic!("{name} {e:?}"));
            let (_, copy) = DocumentFile::decode("again.jtd".into(), &data).unwrap();
            assert_eq!(b, copy, "{name}");
        }
    }

    #[test]
    #[ignore = "requires controlled OPENJTD_FIXTURES"]
    fn grid_in_an_existing_body() {
        use crate::structure::TableEdit;
        let dir = std::path::PathBuf::from(std::env::var_os("OPENJTD_FIXTURES").unwrap());
        let bytes = std::fs::read(dir.join("plain-body-font14.jtd")).unwrap();
        let (mut file, book) = DocumentFile::decode("source.jtd".into(), &bytes).unwrap();
        let mut d = Draft::from_book(book);
        d.select(0, 0);
        d.insert_table(2, 2).unwrap();
        d.replace("東京").unwrap();
        d.edit_table(TableEdit::Next).unwrap();
        d.replace("Seoul").unwrap();
        for step in 0..4 {
            match step {
                0 => {}
                1 => {
                    d.select(0, 0);
                    d.edit_table(TableEdit::MergeDown).unwrap();
                }
                2 => {
                    d.edit_table(TableEdit::Next).unwrap();
                    d.replace("大阪").unwrap();
                }
                _ => d.edit_table(TableEdit::DeleteTable).unwrap(),
            }
            let data = encode(&file, d.book()).unwrap_or_else(|e| panic!("grid {step} {e:?}"));
            let (f, b) = DocumentFile::decode("copy.jtd".into(), &data).unwrap();
            assert_eq!(&b, d.book());
            file = f;
        }
    }

    #[test]
    fn all_grid_pens_edges_and_text_styles_survive_resaving() {
        use crate::{book::CellRule, structure::TableEdit::*};
        let mut d = Draft::new("線の下");
        d.insert_table(2, 2).unwrap();
        d.replace("漢字").unwrap();
        d.select(0, 6);
        d.format(Format::Bold).unwrap();
        d.format(Format::Size(22)).unwrap();
        d.format(Format::Ink(0x275643)).unwrap();
        let mut file = DocumentFile::blank(Language::Ko);
        for rule in [
            CellRule {
                weight: 65,
                ..Default::default()
            },
            CellRule {
                color: 0xff0000,
                ..Default::default()
            },
            CellRule {
                dashed: true,
                ..Default::default()
            },
            CellRule {
                edges: 0,
                ..Default::default()
            },
            CellRule::default(),
        ] {
            d.edit_table(Rules(rule)).unwrap();
            d.edit_table(ToggleBoundary).unwrap();
            let data = encode(&file, d.book()).unwrap();
            let (next, got) = DocumentFile::decode("rules.jtd".into(), &data).unwrap();
            assert_eq!(&got, d.book());
            file = next;
        }
    }

    #[test]
    fn multiple_grids_cells_empty_rows_and_selection_boundaries() {
        use crate::structure::TableEdit::*;
        let mut d = Draft::new("A\nB");
        d.select(2, 2);
        d.insert_table(3, 1).unwrap();
        d.replace("日本語").unwrap();
        d.edit_table(MergeDown).unwrap();
        d.select(0, 0);
        d.insert_table(2, 3).unwrap();
        d.replace("1").unwrap();
        d.format(Format::AlignCenter).unwrap();
        d.edit_table(Next).unwrap();
        d.replace("2").unwrap();
        d.select(0, d.book().row_text(1).end);
        d.format(Format::Bold).unwrap();
        let mut file = DocumentFile::blank(Language::Ja);
        for step in 0..2 {
            if step == 1 {
                d.select(0, 0);
                d.edit_table(DeleteTable).unwrap();
            }
            let data =
                encode(&file, d.book()).unwrap_or_else(|e| panic!("multi-grid {step} {e:?}"));
            let (next, book) = DocumentFile::decode("multi.jtd".into(), &data).unwrap();
            assert_eq!(&book, d.book());
            file = next;
        }
    }

    #[test]
    fn mixed_script_pages_and_structures_stay_together() {
        use crate::book::{Align, Break, Picture};
        use crate::structure::TableEdit;
        let mut file = DocumentFile::blank(Language::Ja);
        let mut d = Draft::new(&format!(
            "東京の朝\n{}\n結び",
            ("練習 東京 漢字とひらがな 서울 가나다 abc😀 ".repeat(6) + "\n").repeat(27)
        ));
        d.select(0, 6);
        d.set_reading_at("とうきょう", true).unwrap();
        d.format(Format::Bold).unwrap();
        d.format(Format::Size(26)).unwrap();
        d.format(Format::Ink(0x3259b2)).unwrap();
        d.select(13, 13);
        d.insert_table(3, 3).unwrap();
        d.replace("表題").unwrap();
        d.edit_table(TableEdit::Next).unwrap();
        d.replace("数").unwrap();
        d.edit_table(TableEdit::Next).unwrap();
        d.replace("図").unwrap();
        d.edit_table(TableEdit::MergeDown).unwrap();
        let at = d.book().line_start(4);
        d.select(at, at);
        let png = resvg::tiny_skia::Pixmap::new(120, 60)
            .unwrap()
            .encode_png()
            .unwrap();
        d.insert_picture(Picture::parse(png.into()).unwrap())
            .unwrap();
        let mut b = d.book().clone();
        b.paragraphs[0].align = Align::Center;
        b.paragraphs[0].after = 350;
        b.paragraphs[6].indent = 1;
        b.paragraphs[6].leading = 145;
        b.paragraphs[7].before = Break::Page;
        for vertical in [false, true] {
            b.setup.vertical = vertical;
            let count = crate::layout::Layout::new(&b).unwrap().pages.len();
            assert!(count > 1);
            let bytes = encode(&file, &b).unwrap_or_else(|e| panic!("mixed {vertical} {e:?}"));
            let (next, after) = DocumentFile::decode("mixed.jtd".into(), &bytes).unwrap();
            assert_eq!(after, b);
            let core = next.original.as_ref().unwrap();
            assert_eq!(core.page_count() as usize, count, "vertical {vertical}");
            assert!(encode(&next, &after).unwrap() == bytes);
            file = next;
        }
    }

    #[test]
    fn grid_round_trip_edit_styles_and_merges() {
        let mut d = Draft::new("前\n後");
        d.select(4, 4);
        d.insert_table(2, 3).unwrap();
        for (i, s) in ["A", "東京", "C", "서울", "5", "6"].into_iter().enumerate() {
            if i > 0 {
                d.edit_table(crate::structure::TableEdit::Next).unwrap();
            }
            d.replace(s).unwrap();
        }
        let mut file = DocumentFile::blank(Language::En);
        use crate::structure::TableEdit::*;
        for step in 0..8 {
            match step {
                0 => {}
                1 => {
                    d.select(6, 12);
                    d.format(Format::Bold).unwrap();
                    d.set_reading("とうきょう").unwrap();
                }
                2 => {
                    d.select(4, 4);
                    d.format(Format::AlignCenter).unwrap();
                }
                3 => d.edit_table(MergeDown).unwrap(),
                4 => {
                    d.edit_table(Next).unwrap();
                    d.replace("増えた 😀").unwrap();
                }
                5 => {
                    d.select(4, 4);
                    d.edit_table(Split).unwrap();
                }
                6 => {
                    d.edit_table(AddRow).unwrap();
                    d.edit_table(AddColumn).unwrap();
                }
                _ => d.edit_table(DeleteTable).unwrap(),
            }
            let data =
                encode(&file, d.book()).unwrap_or_else(|e| panic!("grid save {step}: {e:?}"));
            let (f, got) = DocumentFile::decode("grid.jtd".into(), &data).unwrap();
            assert_eq!(&got, d.book());
            file = f;
        }
    }

    #[test]
    fn imported_properties_are_never_silently_written_to_jtd() {
        use crate::book::{
            Align, Break, CellMerge, Combine, List, Reference, StoredField, TEST_SHAPE,
        };
        let base = Book::new("AB\nCD");
        let raw = create_jtd(&base).unwrap();
        let (original, loaded) = DocumentFile::decode("source.jtd".into(), &raw).unwrap();
        assert_eq!(base, loaded);
        let reject = |b: &Book, expected| {
            b.validate().unwrap();
            assert_eq!(unsupported_creation(b), Some(expected));
            assert_eq!(create_jtd(b), Err(expected));
            assert_eq!(encode(&original, b), Err(expected));
        };
        for style in [
            Style {
                strike: true,
                ..Style::default()
            },
            Style {
                emphasis: true,
                ..Style::default()
            },
            Style {
                tracking: 50,
                ..Style::default()
            },
            Style {
                fill: Some(0xeeee00),
                ..Style::default()
            },
            Style {
                combine: Combine::Lines,
                ..Style::default()
            },
        ] {
            let mut b = base.clone();
            b.runs[0].style = style;
            reject(&b, Problem::JtdDecoration);
        }
        for (align, list) in [
            (Align::Justify, List::None),
            (Align::Distribute, List::None),
            (Align::Left, List::Bullet),
            (Align::Left, List::Number),
        ] {
            let mut b = base.clone();
            b.paragraphs[0].align = align;
            b.paragraphs[0].list = list;
            reject(&b, Problem::JtdParagraph);
        }
        let mut b = base.clone();
        b.setup.columns = 2;
        reject(&b, Problem::JtdSection);
        b.paragraphs[1].before = Break::Column;
        b.setup.columns = 1;
        reject(&b, Problem::JtdSection);
        b.paragraphs[1].before = Break::Page;
        b.paragraphs[1].paper = Some([29700, 42000]);
        reject(&b, Problem::JtdSection);
        let mut b = base.clone();
        b.paragraphs[0].shapes.push(TEST_SHAPE);
        reject(&b, Problem::JtdObject);
        let mut b = base.clone();
        b.references.push(Reference {
            base: 0..2,
            kind: StoredField::PrintDate,
        });
        reject(&b, Problem::JtdObject);
        let mut d = Draft::new("");
        d.insert_table(2, 2).unwrap();
        let mut b = d.book().clone();
        b.paragraphs[0].row_height = 500;
        reject(&b, Problem::JtdTable);
        b.paragraphs[0].row_height = 0;
        b.paragraphs[0].merges.push(CellMerge {
            col: 0,
            cols: 2,
            rows: 1,
        });
        reject(&b, Problem::JtdTable);
        assert_eq!(encode(&original, &loaded).unwrap(), raw);
    }

    #[test]
    fn unobserved_vertical_groups_are_never_serialized() {
        for value in ["A", "123", "A4", "日本"] {
            let mut b = Book::new(value);
            b.setup.vertical = true;
            b.runs[0].style.combine = crate::book::Combine::Letters;
            assert_eq!(
                encode(&DocumentFile::blank(Language::En), &b),
                Err(Problem::JtdDigits)
            );
        }
    }

    #[test]
    fn edit_vertical_numbers_next_to_identical_literal_digits() {
        let mut b = Book::new("12月 12日\n西暦 26年");
        b.setup.vertical = true;
        let n = b.text.find("26").unwrap();
        b.format(0..2, Format::DigitPair).unwrap();
        b.format(n..n + 2, Format::DigitPair).unwrap();
        b.format(n..n + 2, Format::Bold).unwrap();
        let mut file = DocumentFile::blank(Language::En);
        for i in 0..3 {
            let data = encode(&file, &b).unwrap_or_else(|e| panic!("vertical {i}: {e:?}"));
            let (next, loaded) = DocumentFile::decode("numbers.jtd".into(), &data).unwrap();
            assert_eq!(loaded, b);
            assert_eq!(
                next.original
                    .as_ref()
                    .unwrap()
                    .document()
                    .tatechuyoko_candidates()
                    .len(),
                if i == 2 { 1 } else { 2 }
            );
            file = next;
            if i == 0 {
                b.text.replace_range(0..2, "11");
            }
            if i == 1 {
                b.format(0..2, Format::DigitPair).unwrap();
            }
        }
    }
    #[test]
    #[ignore = "requires controlled OPENJTD_FIXTURES"]
    fn edit_existing_vertical_numbers() {
        let path = std::path::PathBuf::from(std::env::var_os("OPENJTD_FIXTURES").unwrap())
            .join("writing-tatechuyoko.jtd");
        let raw = std::fs::read(path).unwrap();
        let (file, mut b) = DocumentFile::decode("tc.jtd".into(), &raw).unwrap();
        let at = b
            .runs
            .iter()
            .find(|r| r.style.combine == crate::book::Combine::Letters)
            .unwrap()
            .at;
        b.text.replace_range(at..at + 2, "99");
        let copy = encode(&file, &b).unwrap();
        let (re, loaded) = DocumentFile::decode("tc.jtd".into(), &copy).unwrap();
        assert_eq!(loaded, b);
        assert_eq!(
            re.original
                .as_ref()
                .unwrap()
                .document()
                .tatechuyoko_candidates()[0]
                .text(),
            "99"
        );
    }

    #[test]
    fn insert_edit_and_remove_one_note() {
        let mut d = Draft::new("注釈の例\n本文");
        d.select(6, 6);
        d.set_note("여기에 설명").unwrap();
        let mut file = DocumentFile::blank(Language::Ko);
        for i in 0..3 {
            let bytes = encode(&file, d.book()).unwrap_or_else(|e| panic!("note {i}: {e:?}"));
            let (next, b) = DocumentFile::decode("note.jtd".into(), &bytes).unwrap();
            assert_eq!(&b, d.book());
            file = next;
            if i == 0 {
                d.set_note("Updated note").unwrap();
            }
            if i == 1 {
                d.set_note("").unwrap();
            }
        }
        assert!(d.book().notes.is_empty());
        d.select(0, 0);
        d.set_note("하나").unwrap();
        d.select(d.text().len(), d.text().len());
        let before = d.book().clone();
        assert_eq!(d.set_note("둘"), Err(Problem::JtdNote));
        assert_eq!(d.book(), &before);
        assert!(encode(&file, d.book()).is_ok());
        assert!(crate::odt::encode(d.book()).is_ok());
    }
    #[test]
    #[ignore = "requires controlled OPENJTD_FIXTURES"]
    fn update_native_linked_note() {
        let path = std::path::PathBuf::from(std::env::var_os("OPENJTD_FIXTURES").unwrap())
            .join("ruby-footnote.jtd");
        let raw = std::fs::read(path).unwrap();
        let (file, mut b) = DocumentFile::decode("foot.jtd".into(), &raw).unwrap();
        b.notes[0].text = "別の脚注".into();
        let bytes = encode(&file, &b).unwrap();
        assert_eq!(
            DocumentFile::decode("foot.jtd".into(), &bytes).unwrap().1,
            b
        );
    }
    #[test]
    fn running_text_on_blank_and_facing_sheets() {
        for body in ["", "第1章\n내 문서\nPage two"] {
            let mut file = DocumentFile::blank(Language::En);
            let mut b = Book::new(body);
            for i in 0..5 {
                b.header = if i == 1 || i == 2 {
                    "제목".into()
                } else {
                    String::new()
                };
                b.footer = if i == 2 {
                    "保存".into()
                } else {
                    String::new()
                };
                b.setup.numbers = i < 3;
                b.setup.hide_first = i == 2;
                b.setup.facing = i == 2;
                b.even_footer = if i == 2 { "B".into() } else { String::new() };
                b.setup.landscape = i == 3;
                let data =
                    encode(&file, &b).unwrap_or_else(|e| panic!("running {body:?} {i}: {e:?}"));
                let (next, after) = DocumentFile::decode("test.jtd".into(), &data).unwrap();
                assert_eq!(after, b);
                file = next;
            }
        }
    }
    #[test]
    fn pictures_require_independent_anchors_in_separate_paragraphs() {
        use crate::book::Picture;
        let mut d = Draft::new("前後");
        let png = resvg::tiny_skia::Pixmap::new(30, 16)
            .unwrap()
            .encode_png()
            .unwrap();
        let picture = Picture::parse(png.into()).unwrap();
        d.select(3, 3);
        d.insert_inline_picture(picture.clone()).unwrap();
        let file = DocumentFile::blank(Language::En);
        d.select(6, 6);
        assert_eq!(
            d.insert_inline_picture(picture.clone()),
            Err(Problem::Image)
        );
        d.select(6, 6);
        d.replace("\n").unwrap();
        d.insert_inline_picture(picture).unwrap();
        let bytes = encode(&file, d.book()).unwrap();
        let (_, b) = DocumentFile::decode("pics.jtd".into(), &bytes).unwrap();
        assert_eq!(&b, d.book());
    }

    #[test]
    fn multilines_do_not_merge_neighbors_or_lose_cell_spacing_on_a_second_save() {
        use crate::book::{Align, CellRule, Reference, Ruby, StoredField};
        let mut b =
            Book::new("표\n첫\u{2028}둘\u{2028}셋\t日本\u{2028}link\nA\t\u{2028}끝\u{2028}\n本文");
        for p in &mut b.paragraphs[1..=2] {
            p.table = 1;
            p.rules = vec![CellRule::default(); 2];
        }
        b.paragraphs[1].pitch = Some(1000);
        b.paragraphs[1].set_alignments(vec![Align::Left, Align::Center]);
        let ruby = b.text.find("日本").unwrap();
        b.ruby.push(Ruby {
            base: ruby..ruby + 6,
            reading: "にほん".into(),
            below: false,
        });
        let at = b.text.find("link").unwrap();
        b.references.push(Reference {
            base: at..at + 4,
            kind: StoredField::Link("https://example.org".into()),
        });
        let mut f = DocumentFile::blank(Language::En);
        for n in 0..3 {
            let bytes = encode(&f, &b).unwrap_or_else(|e| panic!("iteration {n} {e:?}"));
            let (file, again) = DocumentFile::decode("cells.jtd".into(), &bytes).unwrap();
            assert_eq!(b, again);
            let doc = file.original.as_ref().unwrap().document();
            let tables = doc.editable_table_sources().unwrap();
            assert_eq!(tables[0].rows.len(), 2);
            assert_eq!(tables[0].rows[0].extra_lines.len(), 2);
            assert_eq!(tables[0].rows[1].cells[1].continuations.len(), 2);
            assert!(doc.checked_line_layout().is_some());
            f = file;
            let d = b.text.find('둘').unwrap();
            b.replace(d..d, "長文🌊", b.style(d)).unwrap();
            b.format(d..d + 6, Format::Bold).unwrap();
        }
    }
    #[test]
    fn native_field_links_have_distinct_targets_and_formatted_labels() {
        use crate::book::{Reference, StoredField};
        let mut b = Book::new("링크ABC- 3 -\n2028/02/29🚂");
        for (label, kind) in [
            (
                "링크",
                StoredField::Link("https://example.org/한글?q=1&x=a".into()),
            ),
            ("ABC", StoredField::Link("https://example.com".into())),
            ("- 3 -", StoredField::Page),
            ("🚂", StoredField::Link("HTTPS://example.net/a".into())),
        ] {
            let i = b.text.find(label).unwrap();
            b.references.push(Reference {
                base: i..i + label.len(),
                kind,
            });
        }
        b.format(0..3, Format::Bold).unwrap();
        let mut f = DocumentFile::blank(Language::En);
        for n in 0..3 {
            let bytes = encode(&f, &b).unwrap_or_else(|e| panic!("iteration {n} {e:?}"));
            let (file, again) = DocumentFile::decode("fields.jtd".into(), &bytes).unwrap();
            assert_eq!(b, again);
            assert_eq!(
                file.original
                    .as_ref()
                    .unwrap()
                    .document()
                    .text_field_candidates()
                    .len(),
                4 - n
            );
            f = file;
            b.references.remove(1);
            b.references[0].kind = StoredField::Link(format!("https://example.org/{n}"));
            b.replace(0..0, "計", crate::book::Style::default())
                .unwrap();
        }
    }
    #[test]
    fn picture_insertion_and_frame_changes() {
        use crate::book::{Frame, Picture, Placement};
        let png = resvg::tiny_skia::Pixmap::new(61, 23)
            .unwrap()
            .encode_png()
            .unwrap();
        let mut d = Draft::new("文書\nphoto here\nend");
        d.select(3, 3);
        d.insert_inline_picture(Picture::parse(png.clone().into()).unwrap())
            .unwrap();
        let start = d.text().find("photo").unwrap();
        d.select(start, start);
        d.insert_picture(Picture::parse(png.into()).unwrap())
            .unwrap();
        let mut file = DocumentFile::blank(Language::En);
        for i in 0..4 {
            let data = encode(&file, d.book()).unwrap_or_else(|e| panic!("photo {i} {e:?}"));
            let (next, b) = DocumentFile::decode("img.jtd".into(), &data).unwrap();
            assert_eq!(&b, d.book());
            file = next;
            d.select(3, 6);
            d.resize_picture(1).unwrap();
            d.position_picture(Frame {
                placement: if i % 2 == 0 {
                    Placement::Wrap
                } else {
                    Placement::Front
                },
                offset: [570, 100],
                gap: 170,
            })
            .unwrap();
        }
    }
    #[test]
    fn saves_measured_pages_and_explicit_breaks_with_empty_rows() {
        use crate::book::Break;
        let mut b = Book::new(&format!(
            "\n{}\n\n文末\n",
            vec!["東京　東京都文書作成のテスト"; 38].join("\n")
        ));
        b.paragraphs[5].before = Break::Page;
        let bytes = encode(&DocumentFile::blank(Language::En), &b).unwrap();
        let (file, after) = DocumentFile::decode("rows.jtd".into(), &bytes).unwrap();
        assert_eq!(after, b);
        assert_eq!(encode(&file, &b).unwrap(), bytes);
        b.paragraphs[5].before = Break::None;
        let bytes = encode(&file, &b).unwrap();
        assert_eq!(
            DocumentFile::decode("removed.jtd".into(), &bytes)
                .unwrap()
                .1,
            b
        );
    }

    #[test]
    fn measured_sheet_count_matches_font_aware_layout_after_repeated_edits() {
        let mut file = DocumentFile::blank(Language::En);
        for n in [100usize, 8, 85] {
            let mut b = Book::new(&vec!["Tokyo 東京"; n].join("\n"));
            b.setup.margin = 35;
            let count = crate::layout::Layout::new(&b).unwrap().pages.len();
            let bytes = encode(&file, &b).unwrap();
            let (next, after) = DocumentFile::decode("pages.jtd".into(), &bytes).unwrap();
            assert_eq!(after, b);
            let core = next.original.as_ref().unwrap();
            assert_eq!(core.page_count() as usize, count);
            file = next;
        }
    }

    #[test]
    fn paper_settings_with_independent_vertical_type_and_custom_margins() {
        use crate::book::Paper;
        let mut b = Book::new("横組\n縦書き Test");
        let mut file = DocumentFile::blank(Language::En);
        for (paper, landscape, vertical) in [
            (Paper::A3, true, false),
            (Paper::B5, false, true),
            (Paper::Custom(10500, 14800), false, true),
            (Paper::Custom(10500, 17900), true, false),
            (Paper::Custom(18000, 25000), true, true),
            (Paper::Letter, false, false),
        ] {
            b.setup.paper = paper;
            b.setup.landscape = landscape;
            b.setup.vertical = vertical;
            b.setup.set_margins([1800, 1900, 2220, 1500]);
            let copy = encode(&file, &b).unwrap();
            let (next, after) = DocumentFile::decode("paper.jtd".into(), &copy).unwrap();
            assert_eq!(after, b);
            file = next;
        }
    }
    #[test]
    fn paragraphs_and_ruby_including_below_and_removal() {
        use crate::book::{Align, Ruby};
        let mut b = Book::new("東京の春\n세종\nFin");
        b.paragraphs[0].align = Align::Center;
        b.paragraphs[0].first = 710;
        b.paragraphs[0].after = 320;
        b.paragraphs[0].leading = 125;
        b.paragraphs[1].indent = 2;
        b.paragraphs[1].first = -500;
        b.paragraphs[1].align = Align::Right;
        b.paragraphs[2].pitch = Some(550);
        b.ruby.push(Ruby {
            base: 0..6,
            reading: "とうきょう".into(),
            below: false,
        });
        b.ruby.push(Ruby {
            base: 9..12,
            reading: "はる".into(),
            below: true,
        });
        b.format(0..6, Format::Bold).unwrap();
        b.format(3..12, Format::Ink(0x102030)).unwrap();
        let mut file = DocumentFile::blank(Language::Ja);
        for phase in 0..3 {
            let data = encode(&file, &b).unwrap_or_else(|e| panic!("phase {phase}: {e:?}"));
            let (next, copy) = DocumentFile::decode("para.jtd".into(), &data).unwrap();
            assert_eq!(b, copy);
            file = next;
            if phase == 0 {
                b.ruby[0].below = true;
                b.ruby[0].reading = "トウキョウ".into();
                b.paragraphs[0].align = Align::Left;
            } else {
                b.ruby.clear();
                b.paragraphs[1] = Default::default();
            }
        }
    }

    #[test]
    fn compound_styles_survive_long_utf16_text_and_resets() {
        let mut book = Book::new(&format!("{}文😀Z{}", "a".repeat(1600), "한글".repeat(400)));
        let at = book.text.find('文').unwrap();
        let range = at..at + "文😀".len();
        for fmt in [
            Format::Bold,
            Format::Italic,
            Format::Underline,
            Format::Script(Script::Super),
            Format::Size(21),
            Format::Ink(0x123456),
            Format::Face(Family::Batang),
        ] {
            book.format(range.clone(), fmt).unwrap();
        }
        let bytes = encode(&DocumentFile::blank(Language::En), &book).unwrap();
        let (file, check) = DocumentFile::decode("compound.jtd".into(), &bytes).unwrap();
        assert_eq!(check, book);
        book.format(at..at + 3, Format::Clear).unwrap();
        let bytes = encode(&file, &book).unwrap();
        let (_, check) = DocumentFile::decode("reset.jtd".into(), &bytes).unwrap();
        assert_eq!(check, book);
    }

    #[test]
    fn default_and_mixed_families_on_new_text() {
        for text in ["", "Hello", "ABC東京한글ABC", "Alpha\n東京\n한글"] {
            let mut book = Book::new(text);
            let file = DocumentFile::blank(Language::Ko);
            let plain = encode(&file, &book).unwrap();
            let (file, before) = DocumentFile::decode("new.jtd".into(), &plain).unwrap();
            assert_eq!(before, book);
            if text.is_empty() {
                continue;
            }
            book.format(0..text.len(), Format::Face(Family::Serif))
                .unwrap();
            if let Some(i) = text.find("한글") {
                book.format(i..i + "한글".len(), Format::Face(Family::Batang))
                    .unwrap();
            }
            let copy = encode(&file, &book).unwrap();
            let (file, check) = DocumentFile::decode("font.jtd".into(), &copy).unwrap();
            assert_eq!(check, book);
            assert_eq!(encode(&file, &check).unwrap(), copy);
            book.setup.vertical = !book.setup.vertical;
            let vertical = encode(&file, &book).unwrap();
            assert_eq!(
                DocumentFile::decode("vertical.jtd".into(), &vertical)
                    .unwrap()
                    .1,
                book
            );
        }
    }

    #[test]
    fn an_unavailable_family_stays_in_the_original_on_other_edits() {
        let missing = "Nihime Absent Face 7435";
        assert!(Family::named(missing).is_none());
        let basic = Document::create_plain_jtd("AB", MAX_FILE).unwrap();
        let copy = rjtd_model::parse_document(&basic)
            .unwrap()
            .prepare_original_font_edits(
                &[JtdFontEdit {
                    unit_start: 16,
                    expected: "A",
                    family: missing,
                }],
                MAX_FILE,
            )
            .unwrap();
        let (file, mut book) = DocumentFile::decode("missing.jtd".into(), &copy).unwrap();
        assert_eq!(book.style(0).family, Family::Sans);
        assert_eq!(encode(&file, &book).unwrap(), copy);
        book.format(1..2, Format::Face(Family::Serif)).unwrap();
        let edited = encode(&file, &book).unwrap();
        let doc = rjtd_model::parse_document(&edited).unwrap();
        assert_eq!(
            doc.text_font_runs(),
            [(16..17, missing), (17..18, Family::Serif.name())]
        );
    }

    #[test]
    fn preserves_font_boundaries_inside_long_paragraphs() {
        let mut book = Book::new(&format!("{}Tokyo{}", "あ".repeat(1800), "B".repeat(1500)));
        let byte = book.text.find("Tokyo").unwrap();
        book.format(byte..byte + 5, Format::Face(Family::Serif))
            .unwrap();
        let copy = encode(&DocumentFile::blank(Language::En), &book).unwrap();
        let (_, reopened) = DocumentFile::decode("mixed.jtd".into(), &copy).unwrap();
        assert_eq!(reopened, book);
    }

    #[test]
    fn edits_text_before_binding_new_font_positions() {
        let source = Document::create_plain_jtd("AB", MAX_FILE).unwrap();
        let (file, book) = DocumentFile::decode("a.jtd".into(), &source).unwrap();
        let mut draft = Draft::from_book(book);
        draft.select(1, 1);
        draft.format(Format::Face(Family::Korean)).unwrap();
        draft.replace("가나다").unwrap();
        let copy = encode(&file, draft.book()).unwrap();
        let (_, again) = DocumentFile::decode("edited.jtd".into(), &copy).unwrap();
        assert_eq!(&again, draft.book());
        assert_eq!(again.style(0).family, Family::Sans);
        assert_eq!(again.style(1).family, Family::Korean);
        assert_eq!(again.style(10).family, Family::Sans);
    }
}

#[test]
#[ignore = "requires installed desktop fonts and controlled OPENJTD_FIXTURES"]
fn real_system_fonts_on_a_native_document() {
    use crate::book::{Family, Format};
    let dir = std::path::PathBuf::from(std::env::var_os("OPENJTD_FIXTURES").unwrap());
    let bytes = std::fs::read(dir.join("plain-body-font14.jtd")).unwrap();
    let (file, mut book) = DocumentFile::decode("input.jtd".into(), &bytes).unwrap();
    let pos = book
        .text
        .char_indices()
        .find(|(_, c)| c.is_alphanumeric())
        .unwrap();
    let font = Family::named("Apple SD Gothic Neo")
        .or_else(|| Family::matching("").find(|f| matches!(f, Family::Installed(_))))
        .unwrap();
    book.format(pos.0..pos.0 + pos.1.len_utf8(), Format::Face(font))
        .unwrap();
    let copy = encode(&file, &book).unwrap();
    let (saved, again) = DocumentFile::decode("edited.jtd".into(), &copy).unwrap();
    assert_eq!(book, again);
    assert_eq!(again.style(pos.0).family, font);
    let orig = file.original.unwrap();
    assert_eq!(orig.document().source_containers()[0].bytes(), bytes);
    let new = saved.original.unwrap();
    assert!(
        new.document()
            .fonts()
            .iter()
            .any(|f| f.name() == font.name())
    );
}
