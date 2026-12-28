//! Checked mapping between editor rows/bytes and physical JTD source units.
use crate::{
    book::*,
    locale::{Problem, Result},
};
use rjtd_model::{
    Document, DocumentTextFlowKind as Kind, JtdAfterSpace, JtdAlignment, JtdControlEdit,
    JtdLineSpacing, JtdParagraphFormat, JtdReading,
};
use std::ops::Range;

pub struct Span {
    pub bytes: Range<usize>,
    pub unit: usize,
}

struct GridRow {
    id: u32,
    source: rjtd_model::JtdTableRowSource,
    footer: Option<usize>,
}
pub struct Positions {
    grid: std::collections::BTreeMap<usize, GridRow>,
    breaks: Vec<usize>,
    pub rows: Vec<usize>,
    pub images: Vec<(usize, usize)>,
    pub numbers: std::collections::BTreeMap<usize, usize>,
    note: Option<(Footnote, usize)>,
    fields: Vec<(Reference, usize)>,
    pub spans: Vec<Span>,
}

impl Positions {
    pub fn source(doc: &Document, text: &str) -> Option<Self> {
        let (mut mapped, found) = Self::scan(doc, false)?;
        if found == text {
            return Some(mapped);
        }
        if found.strip_suffix('\n') != Some(text) {
            return None;
        }
        let tail = mapped.spans.last_mut()?;
        if tail.bytes.end != found.len() {
            return None;
        }
        tail.bytes.end -= 1;
        if tail.bytes.is_empty() {
            mapped.spans.pop();
        }
        mapped.rows.pop();
        Some(mapped)
    }

    fn scan(doc: &Document, strict: bool) -> Option<(Self, String)> {
        let flow = doc.document_text_flow()?;
        let mut rows = vec![flow.source_span().unit_start()];
        let mut spans = Vec::new();
        let mut breaks = Vec::new();
        let mut images = Vec::new();
        let mut numbers = std::collections::BTreeMap::new();
        let mut notes = doc.footnote_text_candidates().into_iter().peekable();
        let mut note = None;
        let mut caches = doc
            .text_field_candidates()
            .into_iter()
            .map(|f| (f.record_span().unit_start(), f))
            .collect::<std::collections::BTreeMap<_, _>>();
        let mut fields = Vec::new();
        let mut pairs = doc
            .tatechuyoko_candidates()
            .into_iter()
            .map(|g| (g.record_span().unit_start(), g))
            .collect::<std::collections::BTreeMap<_, _>>();
        let mut grid = std::collections::BTreeMap::new();
        let mut text = String::new();
        let mut frames = doc.image_frame_candidates().into_iter().peekable();
        let mut tables = doc
            .editable_table_sources()?
            .into_iter()
            .enumerate()
            .peekable();
        let events = flow.events();
        // Physical table rows can interleave several logical cells. Match
        // checked caches by source address, not by visible order.
        let mut cache = |e: &rjtd_model::DocumentTextFlowEvent,
                         text: &mut String,
                         spans: &mut Vec<Span>|
         -> Option<usize> {
            if let Some(n) =
                notes.next_if(|n| n.body_record_offset() as usize + 16 == e.unit_start())
            {
                let start = n.body_marker_span().unit_start();
                let end = n.body_marker_span().unit_end();
                if start != e.unit_end() + 6 || n.marker().encode_utf16().count() + 2 != end - start
                {
                    return None;
                }
                let k = events.partition_point(|v| v.unit_end() <= start);
                if events.get(k.checked_sub(1)?)?.raw_words() != [1, 7, 0, 0, 1]
                    || events.get(k + 1)?.raw_words() != [5, 0, 1, 31]
                {
                    return None;
                }
                let at = text.len();
                text.push_str(n.marker());
                let base = at..text.len();
                spans.push(Span {
                    bytes: base.clone(),
                    unit: start + 1,
                });
                note = Some((
                    Footnote {
                        base,
                        text: n.text().to_owned(),
                    },
                    e.unit_start(),
                ));
                return Some(end + 4);
            }
            if let Some(field) = caches.remove(&e.unit_start()) {
                use rjtd_model::DocumentTextFieldKind as Kind;
                let kind = match field.kind() {
                    Kind::Hyperlink if StoredField::web_address(field.argument()) => {
                        StoredField::Link(field.argument().to_owned())
                    }
                    Kind::Hyperlink => return None,
                    Kind::PageNumber => StoredField::Page,
                    Kind::PrintingDate => StoredField::PrintDate,
                };
                let start = text.len();
                text.push_str(field.cached_value());
                let base = start..text.len();
                spans.push(Span {
                    bytes: base.clone(),
                    unit: field.value_span().unit_start(),
                });
                fields.push((Reference { base, kind }, e.unit_start()));
                return Some(field.cache_end_unit());
            }
            if let Some(group) = pairs.remove(&e.unit_start()) {
                let at = text.len();
                numbers.insert(at, e.unit_start());
                text.push_str(group.text());
                spans.push(Span {
                    bytes: at..text.len(),
                    unit: group.value_span().unit_start(),
                });
                return Some(group.cache_end_unit());
            }

            Some(0)
        };
        let mut skip = 0;
        for e in events {
            if e.unit_start() < skip {
                continue;
            }
            if let Some((id, t)) = tables.next_if(|(_, t)| t.units.start == e.unit_start()) {
                if *rows.last()? != t.units.start {
                    return None;
                }
                skip = t.units.end;
                let count = t.rows.len();
                for (i, source) in t.rows.into_iter().enumerate() {
                    if i > 0 {
                        rows.push(source.boundary);
                        text.push('\n');
                    }
                    for (col, cell) in source.cells.iter().enumerate() {
                        if col > 0 {
                            text.push('\t');
                        }
                        for (line, unit_range) in std::iter::once(&cell.units)
                            .chain(&cell.continuations)
                            .enumerate()
                        {
                            if line > 0 {
                                text.push('\u{2028}');
                            }
                            let mut skip_cache = 0;
                            if unit_range.is_empty() {
                                continue;
                            }
                            let start =
                                events.partition_point(|x| x.unit_end() <= unit_range.start);
                            for part in events[start..]
                                .iter()
                                .take_while(|x| x.unit_start() < unit_range.end)
                            {
                                if part.unit_start() < skip_cache {
                                    continue;
                                }
                                skip_cache = cache(part, &mut text, &mut spans)?;
                                if skip_cache > unit_range.end {
                                    return None;
                                }
                                if skip_cache > 0 {
                                    continue;
                                }
                                if !matches!(part.kind(), Kind::Text | Kind::Inline) {
                                    if part.is_reading_frame() {
                                        continue;
                                    }
                                    return None;
                                }
                                let pad = usize::from(part.kind() == Kind::Inline);
                                let unit = part.unit_start() + pad;
                                let value = if part.unit_end() > unit_range.end {
                                    part.text().strip_suffix('\n')?
                                } else {
                                    part.text()
                                };
                                if value.contains(['\n', '\t', '\r'])
                                    || unit < unit_range.start
                                    || unit + value.encode_utf16().count() > unit_range.end
                                {
                                    return None;
                                }
                                if !value.is_empty() {
                                    let at = text.len();
                                    text.push_str(value);
                                    spans.push(Span {
                                        bytes: at..text.len(),
                                        unit,
                                    });
                                }
                            }
                        }
                    }
                    grid.insert(
                        rows.len() - 1,
                        GridRow {
                            id: id as u32 + 1,
                            source,
                            footer: (i + 1 == count).then_some(t.footer),
                        },
                    );
                }
                if t.trailing_break {
                    text.push('\n');
                    rows.push(t.units.end);
                }
                continue;
            }
            let stop = cache(e, &mut text, &mut spans)?;
            if stop > 0 {
                skip = stop;
                continue;
            }
            if let Some(f) = frames.next_if(|f| f.record_span().unit_start() == e.unit_start()) {
                images.push((text.len(), e.unit_start()));
                skip = f.cache_end_unit();
                text.push('\u{fffc}');
                continue;
            }
            match e.kind() {
                Kind::Control if e.code() == Some(12) => {
                    text.push('\n');
                    breaks.push(rows.len());
                    rows.push(e.unit_end());
                }
                Kind::Text | Kind::Inline => {
                    let pad = usize::from(e.kind() == Kind::Inline);
                    let unit = e.unit_start() + pad;
                    let literal = e.text();
                    let mut pos = unit;
                    for c in literal.chars() {
                        pos += c.len_utf16();
                        if c == '\n' {
                            rows.push(pos);
                        }
                    }
                    if pos + pad != e.unit_end() {
                        return None;
                    }
                    if !literal.is_empty() {
                        let at = text.len();
                        text.push_str(literal);
                        spans.push(Span {
                            bytes: at..text.len(),
                            unit,
                        });
                    }
                }
                Kind::Control if strict && e.code() != Some(28) => return None,
                Kind::Record if strict && !matches!(e.record_class(), Some(0 | 1 | 16)) => {
                    return None;
                }
                Kind::Opaque if strict && !e.is_reading_frame() => return None,
                _ => {}
            }
        }
        if frames.next().is_some()
            || !caches.is_empty()
            || tables.next().is_some()
            || !pairs.is_empty()
            || notes.next().is_some()
        {
            return None;
        }
        Some((
            Self {
                rows,
                spans,
                images,
                numbers,
                fields,
                note,
                grid,
                breaks,
            },
            text,
        ))
    }
    /// A cell or a paragraph can change independently on either side of a
    /// control. Keep each edit in a single mapped literal, in source order.
    pub fn replacements<'a>(
        &self,
        old: &'a Book,
        next: &'a Book,
    ) -> Option<Vec<rjtd_model::DocumentTextEdit<'a>>> {
        if old.paragraphs.len() != next.paragraphs.len() {
            return None;
        }
        let mut edits = Vec::new();
        let mut byte = 0;
        for (row, (a, b)) in old.text.split('\n').zip(next.text.split('\n')).enumerate() {
            if a != b {
                let table = old.paragraphs[row].table;
                if table != next.paragraphs[row].table
                    || table != 0 && old.paragraphs[row].merges != next.paragraphs[row].merges
                {
                    return None;
                }
                let mut dest = b.split('\t');
                let mut at = byte;
                for (col, s) in a.split('\t').enumerate() {
                    let value = dest.next()?;
                    if s != value {
                        let prefix = s
                            .chars()
                            .zip(value.chars())
                            .take_while(|(x, y)| x == y)
                            .map(|(x, _)| x.len_utf8())
                            .sum::<usize>();
                        let suffix = s[prefix..]
                            .chars()
                            .rev()
                            .zip(value[prefix..].chars().rev())
                            .take_while(|(x, y)| x == y)
                            .map(|(x, _)| x.len_utf8())
                            .sum::<usize>();
                        let range = at + prefix..at + s.len() - suffix;
                        let unit_start = self.unit(&old.text, &range).or_else(|| {
                            if !range.is_empty() {
                                return None;
                            }
                            if s.is_empty() && table != 0 {
                                return Some(
                                    self.grid.get(&row)?.source.cells.get(col)?.units.start,
                                );
                            }
                            let i = self.spans.partition_point(|sp| sp.bytes.end < range.start);
                            let sp = self.spans.get(i)?;
                            (sp.bytes.end == range.start).then(|| {
                                sp.unit + old.text[sp.bytes.clone()].encode_utf16().count()
                            })
                        })?;
                        edits.push(rjtd_model::DocumentTextEdit {
                            unit_start,
                            expected: &old.text[range],
                            replacement: &value[prefix..value.len() - suffix],
                        });
                    }
                    at += s.len() + 1;
                }
                if dest.next().is_some() {
                    return None;
                }
            }
            byte += a.len() + 1;
        }
        (!edits.is_empty()).then_some(edits)
    }

    pub fn unit(&self, text: &str, r: &Range<usize>) -> Option<usize> {
        let i = self.spans.partition_point(|s| s.bytes.end <= r.start);
        let span = self.spans.get(i)?;
        if r.end > span.bytes.end {
            return None;
        }
        Some(span.unit + text.get(span.bytes.start..r.start)?.encode_utf16().count())
    }
}

pub fn read_paragraphs(doc: &Document, b: &mut Book, base: Style) {
    let Some(positions) = Positions::source(doc, &b.text) else {
        return;
    };
    for e in doc
        .document_text_flow()
        .into_iter()
        .flat_map(|f| f.events())
    {
        if e.record_class() != Some(16) {
            continue;
        }
        let Some(f) = JtdParagraphFormat::from_record(e.raw_words()) else {
            continue;
        };
        let Ok(i) = positions.rows.binary_search(&e.unit_start()) else {
            continue;
        };
        let Some(para) = b.paragraphs.get_mut(i) else {
            continue;
        };
        apply_attributes(para, f, base);
    }
}
fn apply_attributes(para: &mut Para, f: JtdParagraphFormat, base: Style) {
    para.align = match f.alignment {
        JtdAlignment::Left => Align::Left,
        JtdAlignment::Center => Align::Center,
        JtdAlignment::Right => Align::Right,
    };
    let indent = ((f.continuing_mm100 + 250) / 500).min(10) as u8;
    para.indent = indent;
    para.first = (f.first_mm100 - 500 * i16::from(indent)).clamp(-5000, 5000);
    para.after = match f.after {
        JtdAfterSpace::Inherit => 0,
        JtdAfterSpace::Mm100(n) => n,
        JtdAfterSpace::Permille(n) => (f32::from(n) * base.points() * 25.4 / 720.)
            .round()
            .min(5000.) as u16,
    };
    match f.line {
        JtdLineSpacing::Inherit => {}
        JtdLineSpacing::FixedMm100(n) => para.pitch = Some(n),
        JtdLineSpacing::Permille(n) if (1000..=3000).contains(&n) => para.leading = (n + 5) / 10,
        _ => {}
    }
}

fn attributes(p: &Para) -> Result<JtdParagraphFormat> {
    let alignment = match p.align {
        Align::Left => JtdAlignment::Left,
        Align::Center => JtdAlignment::Center,
        Align::Right => JtdAlignment::Right,
        _ => return Err(Problem::JtdFormat),
    };
    let line = match p.pitch {
        Some(n) => JtdLineSpacing::FixedMm100(n),
        None if p.leading != Para::default().leading => JtdLineSpacing::Permille(p.leading * 10),
        None => JtdLineSpacing::Inherit,
    };
    Ok(JtdParagraphFormat {
        alignment,
        line,
        first_mm100: p.first + i16::from(p.indent) * 500,
        continuing_mm100: u16::from(p.indent) * 500,
        after: if p.after == 0 {
            JtdAfterSpace::Inherit
        } else {
            JtdAfterSpace::Mm100(p.after)
        },
    })
}

fn reading(r: &Ruby) -> JtdReading<'_> {
    JtdReading {
        text: &r.reading,
        below: r.below,
    }
}

pub fn controls<'a>(
    doc: &Document,
    before: &'a Book,
    book: &'a Book,
) -> Result<Vec<JtdControlEdit<'a>>> {
    let mut edits = Vec::new();
    if before.paragraphs == book.paragraphs && before.ruby == book.ruby {
        return Ok(edits);
    }
    if before.text != book.text {
        return Err(Problem::JtdFormat);
    }
    let positions = std::cell::LazyCell::new(|| Positions::source(doc, &book.text));
    let mapped = || positions.as_ref().ok_or(Problem::JtdFormat);
    for (i, (a, b)) in before.paragraphs.iter().zip(&book.paragraphs).enumerate() {
        if a.before != b.before {
            if i == 0 || matches!(a.before, Break::Column) || matches!(b.before, Break::Column) {
                return Err(Problem::JtdFormat);
            }
            edits.push(JtdControlEdit::PageBreak {
                unit_start: mapped()?.rows.get(i).ok_or(Problem::JtdFormat)? - 1,
                enabled: b.before == Break::Page,
            });
        }
        if a.table != 0 || b.table != 0 {
            if (a.first, a.indent, a.after, a.leading, a.pitch)
                != (b.first, b.indent, b.after, b.leading, b.pitch)
            {
                let mut format = attributes(b)?;
                format.alignment = JtdAlignment::Left;
                edits.push(JtdControlEdit::TableRow {
                    unit_start: mapped()?.grid.get(&i).ok_or(Problem::JtdTable)?.source.data,
                    format,
                });
            }
            continue;
        }
        if (a.align, a.first, a.indent, a.after, a.leading, a.pitch)
            != (b.align, b.first, b.indent, b.after, b.leading, b.pitch)
        {
            edits.push(JtdControlEdit::Paragraph {
                unit_start: *mapped()?.rows.get(i).ok_or(Problem::JtdFormat)?,
                format: attributes(b)?,
            });
        }
    }
    if before.ruby != book.ruby {
        let mut pairs = std::collections::BTreeMap::new();
        for r in &before.ruby {
            pairs
                .entry((r.base.start, r.base.end))
                .or_insert((None, None))
                .0 = Some(reading(r));
        }
        for r in &book.ruby {
            pairs
                .entry((r.base.start, r.base.end))
                .or_insert((None, None))
                .1 = Some(reading(r));
        }
        for ((a, b), (previous, reading)) in pairs {
            if previous != reading {
                edits.push(JtdControlEdit::Ruby {
                    unit_start: mapped()?
                        .unit(&book.text, &(a..b))
                        .ok_or(Problem::JtdFormat)?,
                    expected: &book.text[a..b],
                    previous,
                    reading,
                });
            }
        }
    }
    edits.sort_by_key(|e| match e {
        JtdControlEdit::TableRow { unit_start, .. }
        | JtdControlEdit::Paragraph { unit_start, .. }
        | JtdControlEdit::PageBreak { unit_start, .. }
        | JtdControlEdit::Ruby { unit_start, .. }
        | JtdControlEdit::Tatechuyoko { unit_start, .. } => *unit_start,
    });
    Ok(edits)
}

/// The observed vertical writing control carries exactly two ASCII digits.
pub fn number_groups<'a>(doc: &Document, book: &'a Book) -> Result<Vec<JtdControlEdit<'a>>> {
    let mut changes = Vec::new();
    let positions = std::cell::LazyCell::new(|| Positions::source(doc, &book.text));
    for (i, run) in book.runs.iter().enumerate() {
        if run.style.combine != Combine::Letters {
            continue;
        }
        let stop = book.runs.get(i + 1).map_or(book.text.len(), |r| r.at);
        let source = positions.as_ref().ok_or(Problem::JtdFormat)?;
        let mut at = run.at;
        while at < stop {
            if source.numbers.contains_key(&at) {
                let span = source
                    .spans
                    .binary_search_by_key(&at, |s| s.bytes.start)
                    .map_err(|_| Problem::JtdDigits)?;
                at = source.spans[span].bytes.end;
                continue;
            }
            let end = (at + 2).min(stop);
            let value = book.text.get(at..end).ok_or(Problem::JtdDigits)?;
            if !book.setup.vertical
                || value.len() != 2
                || !value.bytes().all(|v| v.is_ascii_digit())
            {
                return Err(Problem::JtdDigits);
            }
            let unit_start = source
                .unit(&book.text, &(at..end))
                .ok_or(Problem::JtdFormat)?;
            changes.push(JtdControlEdit::Tatechuyoko {
                unit_start,
                expected: value,
                enabled: true,
            });
            at = end;
        }
    }
    Ok(changes)
}

pub fn measured_grid(doc: &Document) -> bool {
    doc.document_text_flow()
        .is_some_and(|flow| flow.events().iter().any(|e| e.record_class() == Some(48)))
        && doc.checked_line_layout().is_some()
}

/// Compact bodies have no implicit final LF. Recover actual leading, trailing
/// and empty paragraphs from their literal spans, including rows around ruby.
pub fn compact_body(doc: &Document) -> Result<Option<Book>> {
    let frames = doc.image_frame_candidates();
    if doc.compact_page_setup().is_none() && frames.is_empty() && !measured_grid(doc) {
        return Ok(None);
    }
    if doc.compact_page_setup().is_none() && !doc.text_field_candidates().is_empty() {
        return Ok(None);
    }
    let Some((pos, text)) = Positions::scan(doc, true) else {
        return Ok(None);
    };
    if text.contains('\r') {
        return Ok(None);
    }
    crate::document::validate(&text)?;
    let mut b = Book::new(&text);
    crate::import::setup(doc, &mut b);
    if let Some(page) = doc.compact_page_setup() {
        b.setup.set_size(page.size[0].into(), page.size[1].into());
        b.setup.set_margins(page.margins);
        b.setup.vertical = page.vertical;
    }
    b.references = pos.fields.iter().map(|(f, _)| f.clone()).collect();
    if let Some((note, _)) = &pos.note {
        b.notes.push(note.clone());
    }
    let mut images = ImageBudget::default();
    for ((at, _), frame) in pos.images.iter().zip(&frames) {
        let row = b.row_at(*at);
        if b.paragraphs[row].picture.is_some() {
            return Err(Problem::Image);
        }
        b.paragraphs[row].picture = Some(decode_picture(doc, frame, &mut images)?);
    }
    for &i in &pos.breaks {
        b.paragraphs[i].before = Break::Page;
    }
    let paints = if pos.grid.is_empty() {
        Vec::new()
    } else {
        doc.editable_table_paints().ok_or(Problem::Table)?
    };
    let mut first = 0;
    let mut prior = 0;
    for (&i, row) in &pos.grid {
        if prior != row.id {
            first = i;
            prior = row.id;
        }
        let p = &mut b.paragraphs[i];
        p.table = row.id;
        apply_attributes(p, row.source.format, Style::default());
        if let Some(paint) = paints.get(row.id as usize - 1).ok_or(Problem::Table)? {
            let [r, g, b] = paint.color;
            let edges = paint.edges.get(i - first).ok_or(Problem::Table)?;
            p.rules = edges
                .iter()
                .map(|&edges| CellRule {
                    edges,
                    weight: if paint.preset == rjtd_model::JtdRulePreset::Thick {
                        65
                    } else {
                        21
                    },
                    dashed: paint.preset == rjtd_model::JtdRulePreset::Dashed,
                    color: u32::from_be_bytes([0, r, g, b]),
                })
                .collect();
        }
        let mut align = Vec::new();
        for (col, c) in row.source.cells.iter().enumerate() {
            align.push(match c.spec.alignment {
                JtdAlignment::Left => Align::Left,
                JtdAlignment::Center => Align::Center,
                JtdAlignment::Right => Align::Right,
            });
            if c.spec.rows + c.spec.columns > 2 {
                p.merges.push(CellMerge {
                    col,
                    cols: c.spec.columns,
                    rows: c.spec.rows,
                });
            }
        }
        p.set_alignments(align);
    }
    let mut base = Style::default();
    if let Some(n) = doc.default_font_size_mm100_candidate() {
        base.set_points(f32::from(n) * 72. / 2540.);
    }
    read_paragraphs(doc, &mut b, base);
    b.runs = crate::import::styles_for_positions(&pos, &text, base, &doc.text_style_runs());
    for block in doc.blocks() {
        let rjtd_model::Block::Paragraph(p) = block else {
            return Ok(None);
        };
        for item in p.inlines() {
            if let rjtd_model::Inline::Ruby(r) = item {
                let Some(unit) = r.base_source_span().map(|s| s.unit_start()) else {
                    return Ok(None);
                };
                let Some(i) = pos.spans.iter().position(|s| s.unit == unit) else {
                    return Ok(None);
                };
                let range = pos.spans[i].bytes.clone();
                if text[range.clone()] != *r.base_text() {
                    return Ok(None);
                }
                b.ruby.push(Ruby {
                    base: range,
                    reading: r.annotation_text().to_owned(),
                    below: r.below_base_candidate(),
                });
            }
        }
    }
    b.ruby.sort_by_key(|r| r.base.start);
    b.validate()?;
    b.normalize_structural_styles();
    Ok(Some(b))
}

pub fn measured_lines(
    book: &Book,
    source: Option<&Positions>,
) -> Result<Vec<rjtd_model::JtdLineStart>> {
    let layout = crate::layout::Layout::new(book)?;
    let mut lines = Vec::new();
    let mut byte = 0;
    let mut unit = 16;
    let mut row = 0;
    let mut seen_span = None;
    let mut grid_breaks = std::collections::BTreeSet::new();
    for page in &layout.pages {
        if page.lines.is_empty() {
            return Err(Problem::JtdFormat);
        }
        for (index, line) in page.lines.iter().enumerate() {
            let at = line.start();
            let before = book.text.get(byte..at).ok_or(Problem::JtdFormat)?;
            row += before.matches('\n').count();
            let mut start;
            if let Some(pos) = source {
                if pos.grid.contains_key(&row) {
                    if index == 0 {
                        grid_breaks.insert(row);
                    }
                    byte = at;
                    seen_span = None;
                    continue;
                }
                let i = pos.spans.partition_point(|s| s.bytes.end <= at);
                let line_start = at == 0 || book.text.as_bytes().get(at - 1) == Some(&b'\n');
                if let Some(span) = pos.spans.get(i)
                    && span.bytes.contains(&at)
                {
                    if seen_span != Some(i) {
                        unit = span.unit + book.text[span.bytes.start..at].encode_utf16().count();
                        seen_span = Some(i);
                    } else {
                        unit += before.encode_utf16().count();
                    }
                } else if let Ok(i) = pos.images.binary_search_by_key(&at, |p| p.0) {
                    unit = pos.images[i].1;
                    seen_span = None;
                } else if !line_start {
                    return Err(Problem::JtdFormat);
                }
                start = if line_start {
                    *pos.rows.get(row).ok_or(Problem::JtdFormat)?
                } else {
                    pos.numbers
                        .get(&at)
                        .copied()
                        .or_else(|| {
                            pos.fields
                                .binary_search_by_key(&at, |f| f.0.base.start)
                                .ok()
                                .map(|i| pos.fields[i].1)
                        })
                        .or_else(|| {
                            pos.note
                                .as_ref()
                                .filter(|(n, _)| n.base.start == at)
                                .map(|x| x.1)
                        })
                        .unwrap_or(unit)
                };
                if !line_start
                    && book
                        .ruby
                        .binary_search_by_key(&at, |r| r.base.start)
                        .is_ok()
                {
                    start = start.checked_sub(19).ok_or(Problem::JtdFormat)?;
                }
            } else {
                unit += before.encode_utf16().count();
                start = unit;
            }
            lines.push(rjtd_model::JtdLineStart {
                unit_start: start,
                page_start: index == 0,
            });
            byte = at;
        }
    }
    if let Some(pos) = source
        && !pos.grid.is_empty()
    {
        for (&row, item) in &pos.grid {
            let page_start = grid_breaks.contains(&row);
            lines.push(rjtd_model::JtdLineStart {
                unit_start: item.source.boundary,
                page_start,
            });
            lines.push(rjtd_model::JtdLineStart {
                unit_start: item.source.data,
                page_start: false,
            });
            for &unit_start in &item.source.extra_lines {
                lines.push(rjtd_model::JtdLineStart {
                    unit_start,
                    page_start: false,
                });
            }
            if let Some(unit_start) = item.footer {
                lines.push(rjtd_model::JtdLineStart {
                    unit_start,
                    page_start: false,
                });
            }
        }
        lines.sort_by_key(|l| l.unit_start);
    }
    Ok(lines)
}

fn decode_picture(
    doc: &Document,
    f: &rjtd_model::DocumentImageFrameCandidate,
    images: &mut ImageBudget,
) -> Result<std::sync::Arc<Picture>> {
    use rjtd_model::NativeImageMode as Mode;
    use std::sync::Arc;
    let data =
        &doc.object_stream_candidates()[f.image_index()].image_payload_spans()[f.payload_index()];
    if data.len() > images.remaining() {
        return Err(Problem::TooComplex);
    }
    let mut picture = Picture::parse_with_budget(Arc::from(data.payload()), images)?;
    let p = Arc::make_mut(&mut picture);
    let [x, y, w, _] = f.geometry_mm100();
    p.display_width = (f32::from(w) * 96. / 2540.).round().max(1.) as u32;
    p.frame = match f.mode() {
        Mode::Inline => Frame {
            placement: if f.wrap_margin_mm100() == 0 {
                Placement::Block
            } else {
                Placement::Inline
            },
            ..Default::default()
        },
        mode => Frame {
            placement: if mode == Mode::Front {
                Placement::Front
            } else {
                Placement::Wrap
            },
            offset: [x, y],
            gap: f.wrap_margin_mm100(),
        },
    };
    Ok(picture)
}

/// Match existing picture anchors before mapping insertions. Only the
/// source bytes of an explicitly retained picture can be reused.
pub fn pictures<'a>(
    doc: &Document,
    before: &Book,
    book: &'a Book,
) -> Result<Vec<rjtd_model::JtdPicture<'a>>> {
    use rjtd_model::{JtdPicture, NativeImageMode as Mode};
    if before
        .paragraphs
        .iter()
        .filter_map(|p| p.picture.as_ref())
        .eq(book.paragraphs.iter().filter_map(|p| p.picture.as_ref()))
    {
        return Ok(vec![]);
    }
    let pos = Positions::source(doc, &before.text).ok_or(Problem::JtdFormat)?;
    let frames = doc.image_frame_candidates();
    let mut previous = frames.iter().peekable();
    let mut pictures = book.paragraphs.iter().filter_map(|p| p.picture.as_ref());
    let mut result = Vec::new();
    let mut removed = 0;
    for (i, _) in book.text.match_indices('\u{fffc}') {
        let p = pictures.next().ok_or(Problem::Image)?;
        let byte = i - removed;
        let old = pos
            .images
            .binary_search_by_key(&byte, |x| x.0)
            .ok()
            .map(|k| pos.images[k].1);
        let existing = previous.next_if(|f| Some(f.record_span().unit_start()) == old);
        let at = if let Some(f) = existing {
            f.record_span().unit_start()
        } else {
            removed += '\u{fffc}'.len_utf8();
            if byte == before.text.len() {
                doc.document_text_flow()
                    .ok_or(Problem::JtdFormat)?
                    .source_span()
                    .unit_end()
            } else {
                let start = pos
                    .unit(&before.text, &(byte..byte))
                    .ok_or(Problem::JtdFormat)?;
                if before.ruby.iter().any(|r| r.base.start == byte) {
                    start.checked_sub(19).ok_or(Problem::JtdFormat)?
                } else {
                    start
                }
            }
        };
        let mut offset = p.frame.offset;
        let (mode, gap) = match p.frame.placement {
            Placement::Block => (Mode::Inline, 0),
            Placement::Inline => {
                if let Some(f) = existing
                    && f.mode() == Mode::Inline
                {
                    let [x, y, ..] = f.geometry_mm100();
                    offset = [x, y];
                }
                (Mode::Inline, 200)
            }
            Placement::Front => (Mode::Front, p.frame.gap),
            Placement::Wrap => (Mode::Wrap, p.frame.gap),
        };
        let width = if let Some(f) = existing
            && before.paragraphs[before.row_at(byte)]
                .picture
                .as_ref()
                .is_some_and(|prev| prev.display_width == p.display_width)
        {
            f.geometry_mm100()[2]
        } else {
            u16::try_from((u64::from(p.display_width) * 2540 + 48) / 96)
                .map_err(|_| Problem::Image)?
        };
        result.push(JtdPicture {
            unit_start: at,
            data: &p.bytes,
            mode,
            offset,
            width,
            gap,
        });
    }
    if previous.next().is_some() || pictures.next().is_some() {
        return Err(Problem::JtdFormat);
    }
    Ok(result)
}

pub fn fields<'a>(
    doc: &Document,
    before: &'a Book,
    book: &'a Book,
) -> Result<Vec<rjtd_model::JtdFieldEdit<'a>>> {
    use rjtd_model::{JtdField, JtdFieldEdit};
    fn kind(s: &StoredField) -> Result<JtdField<'_>> {
        match s {
            StoredField::Link(url) => Ok(JtdField::Hyperlink(url)),
            StoredField::Page => Ok(JtdField::PageNumber),
            StoredField::PrintDate => Err(Problem::JtdObject),
        }
    }
    let pos = Positions::source(doc, &book.text).ok_or(Problem::JtdObject)?;
    let mut old = before.references.iter().peekable();
    let mut new = book.references.iter().peekable();
    let mut out = Vec::new();
    while let Some(base) = old
        .peek()
        .into_iter()
        .chain(new.peek())
        .map(|r| &r.base)
        .min_by_key(|r| r.start)
        .cloned()
    {
        let previous = old
            .next_if(|r| r.base == base)
            .map(|r| kind(&r.kind))
            .transpose()?;
        let field = new
            .next_if(|r| r.base == base)
            .map(|r| kind(&r.kind))
            .transpose()?;
        if previous == field {
            continue;
        }
        let unit_start = pos.unit(&book.text, &base).ok_or(Problem::JtdObject)?;
        out.push(JtdFieldEdit {
            unit_start,
            expected: &book.text[base],
            previous,
            field,
        });
    }
    out.sort_by_key(|s| s.unit_start);
    Ok(out)
}
