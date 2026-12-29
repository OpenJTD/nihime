//! Project only model-backed, unambiguous material into the independent draft.
//! The retained DocumentCore is always the authority for Original and diagnostics.
use crate::{book::*, locale::Result};
use rjtd_model::{Block, Document, DocumentSourceFontSize, Inline, TextSourceSpan, WritingMode};
use std::sync::Arc;

pub(crate) fn setup(doc: &Document, b: &mut Book) {
    if let Some((width, height)) = doc.page_size_mm100_candidate() {
        b.setup.set_size(width, height);
    }
    if let Some(m) = doc.page_margins_mm100_candidate()
        && m.iter().all(|n| (500..=6000).contains(n))
    {
        b.setup.set_margins(m)
    }
    b.setup.vertical = doc.writing_mode_candidate() == Some(WritingMode::VerticalRl);
    if let Some(r) = doc.running_text_source_candidate() {
        b.setup.numbers = r.page_number_enabled();
        b.setup.hide_first = r.suppress_first_page();
        b.setup.facing = r.facing_pages();
        for slot in r.slots() {
            let text = slot.text();
            if text.chars().count() > 80 || text.chars().any(char::is_control) {
                continue;
            }
            let target = match slot.slot_id() {
                1 => &mut b.header,
                2 => &mut b.even_header,
                5 => &mut b.footer,
                6 => &mut b.even_footer,
                _ => continue,
            };
            *target = text.to_owned();
        }
    }
}

fn family_for_name(name: &str) -> Family {
    Family::named(name).unwrap_or_else(|| {
        let name = name.to_lowercase();
        if name.contains("明朝") || name.contains("mincho") {
            Family::Serif
        } else if name.contains("바탕") || name.contains("batang") {
            Family::Batang
        } else if name.contains("맑은") || name.contains("malgun") {
            Family::Korean
        } else {
            Family::Sans
        }
    })
}

fn style(doc: &Document, span: &TextSourceSpan, s: Style) -> Style {
    apply_style(
        s,
        doc.text_font_size_source_candidate(span),
        doc.text_character_style_source_candidate(span).as_ref(),
        doc.text_foreground_bgr24_candidate(span),
    )
}

fn apply_style(
    mut s: Style,
    size: Option<DocumentSourceFontSize>,
    source: Option<&rjtd_model::DocumentSourceCharacterStyleCandidate<'_>>,
    color: Option<u32>,
) -> Style {
    if let Some(DocumentSourceFontSize::Mm100(n)) = size {
        s.set_points(f32::from(n) * 72. / 2540.);
    }
    if let Some(v) = source {
        s.bold = v.flags().is_some_and(|f| f & 0x0400_0000 != 0);
        s.italic = v.flags().is_some_and(|f| f & 0x1000_0000 != 0);
        s.underline = v.underline_candidate();
        s.script = match v.script_candidate() {
            Some("super") => Script::Super,
            Some("sub") => Script::Sub,
            _ => Script::Normal,
        };
        if let Some((_, name)) = v.font() {
            s.family = family_for_name(name);
        }
    }
    if let Some(c) = color {
        s.color = ((c & 0xff) << 16) | (c & 0xff00) | ((c >> 16) & 0xff);
    }
    s
}

// Walk the ordered source style runs once per exact span. A partial
// paragraph map can still carry font changes within an individual span.
fn span_styles(
    text: &str,
    mut unit: usize,
    base: Style,
    source_runs: &[rjtd_model::DocumentStyleRun<'_>],
    combine: bool,
    mut emit: impl FnMut(usize, Style),
) {
    let mut idx = source_runs.partition_point(|r| r.units.end <= unit);
    let mut until = unit;
    for (offset, ch) in text.char_indices() {
        if unit >= until {
            while source_runs.get(idx).is_some_and(|r| r.units.end <= unit) {
                idx += 1;
            }
            let mut s = base;
            if let Some(run) = source_runs.get(idx) {
                if run.units.contains(&unit) {
                    s = apply_style(base, run.size, Some(&run.style), run.foreground_bgr);
                    until = run.units.end;
                } else {
                    until = run.units.start;
                }
            } else {
                until = usize::MAX;
            }
            if combine {
                s.combine = Combine::Letters;
            }
            emit(offset, s);
        }
        unit += ch.len_utf16();
    }
}

pub(crate) fn styles_for_positions(
    positions: &crate::jtd::Positions,
    text: &str,
    base: Style,
    source_runs: &[rjtd_model::DocumentStyleRun<'_>],
) -> Vec<Run> {
    let mut runs = Vec::new();
    let mut last = 0;
    // Structural table separators have no corresponding JTD character.
    // Use the same neutral style as Draft::insert_table.
    let separator = |s: &str| {
        if s.contains('\t') {
            Style::default()
        } else {
            base
        }
    };
    for span in &positions.spans {
        if span.bytes.start > last && text[last..span.bytes.start].contains(['\n', '\t']) {
            runs.push(Run {
                at: last,
                style: separator(&text[last..span.bytes.start]),
            });
        }
        last = span.bytes.end;
        span_styles(
            &text[span.bytes.clone()],
            span.unit,
            base,
            source_runs,
            positions.numbers.contains_key(&span.bytes.start),
            |offset, style| {
                runs.push(Run {
                    at: span.bytes.start + offset,
                    style,
                })
            },
        );
    }
    if last < text.len() && text[last..].contains(['\n', '\t']) {
        runs.push(Run {
            at: last,
            style: separator(&text[last..]),
        });
    }
    if runs.first().is_none_or(|r| r.at != 0) {
        runs.insert(0, Run { at: 0, style: base });
    }
    runs.dedup_by(|a, b| a.style == b.style);
    runs
}

// Only a rectangular source table with exact unit ranges and cell contents can
// be turned into editable rows. Unmatched material remains ordinary body text.
fn table(doc: &Document, b: &Book) -> Option<(usize, usize, Vec<usize>)> {
    let mut tables = doc
        .table_candidates()
        .iter()
        .filter(|t| t.kind() == "documentTextControlRunTableCandidate");
    let t = tables.next()?;
    let rows = t.intervals();
    let cols = rows.first()?.column_segments().len();
    if tables.next().is_some()
        || t.delimiter_code() != 14
        || t.basis() != rjtd_model::TextCountRangeOverlapBasis::Unit
        || !(2..=20).contains(&cols)
        || rows.len() > 100
        || rows
            .iter()
            .any(|r| r.column_segments().len() != cols || r.line_break_count() != 0)
    {
        return None;
    }
    let count = rows.len() * cols;
    let mut found = None;
    for (index, block) in doc.blocks().iter().enumerate() {
        let Block::Paragraph(p) = block else { continue };
        let Some((values, tail)) = p.inlines().split_at_checked(count) else {
            continue;
        };
        if !tail.is_empty()
            && !matches!(tail,[Inline::Text(v)] if v.source_span().is_some_and(|s|s.unit_start()>=t.source_end()))
        {
            continue;
        }
        let mut end = b.line_start(index);
        let mut cuts = Vec::new();
        for (v, cell) in values
            .iter()
            .zip(rows.iter().flat_map(|r| r.column_segments()))
        {
            let Inline::Text(v) = v else { break };
            let Some(sp) = v.source_span() else { break };
            if v.text().is_empty()
                || v.text().trim() != cell.text()
                || v.text().contains(['\n', '\r', '\t'])
                || Some(sp.unit_start()) != cell.source_start()
                || Some(sp.unit_end()) != cell.source_end()
                || b.text.get(end..end + v.text().len()) != Some(v.text())
            {
                break;
            }
            end += v.text().len();
            cuts.push(end);
        }
        if cuts.len() != count {
            continue;
        }
        if tail.is_empty() {
            cuts.pop();
        }
        if found.is_some() {
            return None;
        }
        found = Some((index, cols, cuts));
    }
    found
}

fn picture(doc: &Document, b: &mut Book, anchor: Option<usize>) -> Result<()> {
    let Some(offset) = anchor else { return Ok(()) };
    let [frame]: [_; 1] = match doc.image_frame_candidates().try_into() {
        Ok(single) => single,
        Err(_) => return Ok(()),
    };
    let Some(data) = doc
        .object_stream_candidates()
        .get(frame.image_index())
        .and_then(|o| o.image_payload_spans().get(frame.payload_index()))
    else {
        return Ok(());
    };
    if data.mime() != "image/png" || data.len() > crate::document::MAX_FILE {
        return Ok(());
    }
    let Ok(mut pic) = Picture::parse(Arc::from(data.payload())) else {
        return Ok(());
    };
    let width = (f32::from(frame.geometry_mm100()[2]) * 96. / 2540.).round() as u32;
    let image = Arc::make_mut(&mut pic);
    image.display_width = width.clamp(1, 12000);
    let [x, y, ..] = frame.geometry_mm100();
    image.frame = match frame.mode() {
        rjtd_model::NativeImageMode::Inline => Frame {
            placement: Placement::Inline,
            ..Default::default()
        },
        mode => Frame {
            placement: if mode == rjtd_model::NativeImageMode::Wrap {
                Placement::Wrap
            } else {
                Placement::Front
            },
            offset: [x, y],
            gap: frame.wrap_margin_mm100(),
        },
    };
    let line = b.row_at(offset);
    if b.paragraphs[line].table == 0 && !b.text.contains('\u{fffc}') {
        b.replace(offset..offset, "\u{fffc}", b.style(offset))?;
        b.paragraphs[line].picture = Some(pic);
    }
    Ok(())
}

// The end of a visible span may fall inside a longer physical text
// event. Inspect only the intervening UTF-16 units, never an adjacent
// label or an opaque field, when attaching a feed to an existing LF.
fn paragraph_feed(doc: &Document, left: usize, right: usize) -> bool {
    use rjtd_model::DocumentTextFlowKind as K;
    let Some(flow) = doc.document_text_flow() else {
        return false;
    };
    let events = flow.events();
    let first = events.partition_point(|e| e.unit_end() <= left);
    let mut feed = false;
    let mut cursor = left;
    for e in events[first..]
        .iter()
        .take_while(|e| e.unit_start() < right)
    {
        if e.unit_start().max(left) != cursor {
            return false;
        }
        match e.kind() {
            K::Control if e.code() == Some(12) => feed = true,
            K::Control if e.code() == Some(14) => (),
            K::Record if matches!(e.record_class(), Some(16 | 32 | 48)) => (),
            K::Text => {
                let start = cursor - e.unit_start();
                let len = e.unit_end().min(right) - cursor;
                let mut units = e.text().encode_utf16().skip(start).take(len);
                if !(0..len).all(|_| matches!(units.next(), Some(9 | 10 | 13 | 32 | 0x3000))) {
                    return false;
                }
            }
            _ => return false,
        }
        cursor = e.unit_end().min(right);
    }
    feed && cursor == right
}

pub(crate) fn project(doc: &Document, b: &mut Book, raw: &str) -> Result<()> {
    setup(doc, b);
    let mut base = Style::default();
    if let Some(size) = doc.default_font_size_mm100_candidate() {
        base.set_points(f32::from(size) * 72. / 2540.);
    }
    b.runs[0].style = base;
    // CRLF normalization changes byte addressing. Ruby is mapped separately.
    if raw.contains('\r') || b.text != raw.strip_suffix('\n').unwrap_or(raw) {
        return Ok(());
    }
    let notes = doc.footnote_text_candidates();
    let fields = doc.text_field_candidates();
    let mut references = Vec::new();
    let combos = doc.tatechuyoko_candidates();
    let image = doc
        .image_frame_candidates()
        .first()
        .map(|f| f.record_span().unit_start());
    let mut anchor = None;
    let equations = doc.equation_candidates();
    let mut formula_at = None;
    // Form feeds live in the physical UTF-16 flow, not the projected text.
    let feeds: Vec<_> = doc
        .document_text_flow()
        .into_iter()
        .flat_map(|f| f.events())
        .filter(|e| e.kind() == rjtd_model::DocumentTextFlowKind::Control && e.code() == Some(12))
        .map(|e| e.unit_start())
        .collect();
    // Only bind an explicit pitch to the paragraph starting at the
    // very next UTF-16 unit. Table pitches need the grid's row mapping.
    let pitches: Vec<_> = doc
        .document_text_flow()
        .into_iter()
        .flat_map(|f| f.events())
        .filter(|e| e.rule_parent_offset_candidate().is_none())
        .filter_map(|e| Some((e.unit_end(), e.fixed_pitch_mm100_candidate()?)))
        .filter(|(_, v)| (100..=5000).contains(v))
        .collect();
    let mut breaks = Vec::new();
    let mut previous = None;
    let mut at = 0;
    let mut row = 0;
    // A source query re-creates the style resolver. Bound work by the input
    // size, and never split a surrogate pair or an encoded control sequence.
    let cost = doc
        .raw_streams()
        .iter()
        .map(|s| s.bytes().len())
        .sum::<usize>()
        .max(1);
    let mut budget = (64 * 1024 * 1024 / cost).min(8192);
    let source_runs = std::cell::LazyCell::new(|| doc.text_style_runs());
    let exact = crate::jtd::Positions::source(doc, &b.text).filter(|_| !source_runs.is_empty());
    let handled = exact.is_some();
    let mut runs = vec![Run { at: 0, style: base }];
    let mut push = |at: usize, style: Style| {
        if let Some(last) = runs.last_mut() {
            if last.at == at {
                last.style = style;
                return;
            }
            if last.style == style {
                return;
            }
        }
        runs.push(Run { at, style });
    };
    for (k, block) in doc.blocks().iter().enumerate() {
        let Block::Paragraph(p) = block else {
            previous = None;
            continue;
        };
        if k < 2048
            && let Some(attrs) = doc.paragraph_attribute_candidate(k)
            && let Some(para) = b.paragraphs.get_mut(row)
        {
            let indent = ((attrs.continuing_indent_mm100() + 250) / 500).min(10) as u8;
            para.indent = indent;
            para.first = (i32::from(attrs.first_indent_mm100()) - 500 * i32::from(indent))
                .clamp(-5000, 5000) as i16;
            para.after = (f32::from(attrs.after_spacing_permille()) * base.points() * 25.4 / 720.)
                .round()
                .min(5000.) as u16;
        }
        for inline in p.inlines() {
            let (text, span) = match inline {
                Inline::Text(v) => (v.text(), v.source_span()),
                Inline::Ruby(r) => (r.base_text(), r.base_source_span()),
                Inline::Unknown(_) => {
                    previous = None;
                    continue;
                }
            };
            let end = at + text.len();
            if span.is_none() {
                previous = None;
            }
            if b.text.get(at..end) != Some(text) {
                return Ok(());
            }
            if !text.is_empty() {
                push(at, base);
                if let Some(span) = span {
                    if (at == 0 || b.text.as_bytes()[at - 1] == b'\n')
                        && let Ok(i) = pitches.binary_search_by_key(&span.unit_start(), |v| v.0)
                        && let Some(p) = b.paragraphs.get_mut(row)
                    {
                        p.pitch = Some(pitches[i].1);
                    }
                    if fields.len() <= 4096 {
                        let next = fields
                            .partition_point(|f| f.value_span().unit_start() < span.unit_start());
                        if let Some(field) = fields
                            .get(next)
                            .filter(|f| f.value_span() == span && f.cached_value() == text)
                        {
                            use rjtd_model::DocumentTextFieldKind as K;
                            let kind = match field.kind() {
                                K::PrintingDate => Some(StoredField::PrintDate),
                                K::PageNumber => Some(StoredField::Page),
                                K::Hyperlink if StoredField::web_address(field.argument()) => {
                                    Some(StoredField::Link(field.argument().to_string()))
                                }
                                _ => None,
                            };
                            if let Some(kind) = kind {
                                references.push(Reference {
                                    base: at..end,
                                    kind,
                                });
                            }
                        }
                    }
                    if let [eq] = equations.as_slice()
                        && eq.record_span().unit_start() == span.unit_end() + 1
                        && b.text.as_bytes().get(end) == Some(&b'\n')
                    {
                        formula_at = Some(end + 1)
                    }
                    if let Some((left, byte)) = previous
                        && left < span.unit_start()
                        && b.text.get(byte..at) == Some("\n")
                    {
                        // A paragraph separator and formatting may intervene.
                        // The LF already exists in the draft. Don't split the
                        // next run or add a second break for an adjacent FF.
                        let first = feeds.partition_point(|&u| u <= left);
                        let last = feeds.partition_point(|&u| u < span.unit_start());
                        if first < last && paragraph_feed(doc, left, span.unit_start()) {
                            breaks.push(byte);
                        }
                    }
                    if end < b.text.len() && feeds.binary_search(&span.unit_end()).is_ok() {
                        breaks.push(end);
                    }
                    previous = Some((span.unit_end(), end));
                    if Some(span.unit_end()) == image {
                        anchor = Some(at + text.len());
                    }
                    // A floating frame can precede the first visible run.
                    // Its anchor is the paragraph start, not an inline suffix.
                    if at == 0 && image.is_some_and(|u| u < span.unit_start()) {
                        anchor = Some(0);
                    }
                    if let [n] = notes.as_slice()
                        && n.marker() == text
                        && n.body_marker_span().unit_start().checked_add(1)
                            == Some(span.unit_start())
                        && span.unit_end().checked_add(1) == Some(n.body_marker_span().unit_end())
                        && n.text().chars().count() <= 512
                        && !n.text().trim().is_empty()
                        && !n.text().chars().any(char::is_control)
                        && b.notes.is_empty()
                        && b.readings(at..end).is_empty()
                    {
                        b.notes.push(Footnote {
                            base: at..end,
                            text: n.text().to_owned(),
                        });
                    }
                    let tc = combos
                        .binary_search_by_key(&span.unit_start(), |v| v.value_span().unit_start())
                        .ok()
                        .and_then(|i| combos.get(i))
                        .is_some_and(|g| g.value_span() == span && g.text() == text);
                    if tc {
                        let mut s = base;
                        if budget > 0 {
                            s = style(doc, span, base);
                            budget -= 1;
                        }
                        s.combine = Combine::Letters;
                        push(at, s);
                    } else {
                        let count = text.encode_utf16().count();
                        if !handled
                            && span.unit_end().checked_sub(span.unit_start()) == Some(count)
                            && !source_runs.is_empty()
                        {
                            span_styles(
                                text,
                                span.unit_start(),
                                base,
                                &source_runs,
                                false,
                                |offset, s| push(at + offset, s),
                            );
                        } else if !handled
                            && count <= budget
                            && count <= 1024
                            && span.unit_end().checked_sub(span.unit_start()) == Some(count)
                        {
                            let mut pos = span.unit_start();
                            for (off, c) in text.char_indices() {
                                let z = pos + c.len_utf16();
                                let unit = TextSourceSpan::new(pos * 2, z * 2, pos, z);
                                push(at + off, style(doc, &unit, base));
                                pos = z;
                            }
                            budget -= count;
                        } else if !handled {
                            let uniform = if budget > 0 {
                                budget -= 1;
                                style(doc, span, base)
                            } else {
                                base
                            };
                            push(at, uniform);
                        }
                    }
                }
                row += text.matches('\n').count();
            } else {
                previous = None;
            }
            at = end;
        }
        at += 1;
        row += 1;
    }
    if let Some(positions) = exact {
        // The block projection omits paragraph delimiters. At a paragraph
        // boundary preserve the actual LF style, including explicit resets.
        runs = styles_for_positions(&positions, &b.text, base, &source_runs);
    }
    runs.dedup_by(|a, b| a.style == b.style);
    b.runs = runs;
    crate::jtd::read_paragraphs(doc, b, base);
    b.references = references;
    if let Some((index, cols, cuts)) = table(doc, b) {
        for at in &mut breaks {
            *at += cuts.partition_point(|v| v <= at);
        }
        let rows = cuts.len() / cols + usize::from(cuts.len() % cols != 0);
        for (i, cut) in cuts.into_iter().enumerate().rev() {
            b.replace(
                cut..cut,
                if (i + 1) % cols == 0 { "\n" } else { "\t" },
                b.style(cut),
            )?;
        }
        for p in b.paragraphs.iter_mut().skip(index).take(rows) {
            p.table = 1;
        }
    } else {
        let len = b.text.len();
        picture(doc, b, anchor)?;
        if let Some(a) = anchor
            && b.text.len() > len
        {
            for at in &mut breaks {
                if a <= *at {
                    *at += b.text.len() - len
                }
            }
        }
    }
    // A JSEQ snapshot contains glyphs and positions, not a formula tree.
    // Preserve their order, face and top alignment as ordinary editable text.
    if let (Some(pos), [eq]) = (formula_at, equations.as_slice())
        && doc.table_candidates().is_empty()
        && image.is_none()
        && breaks.is_empty()
        && eq.glyphs().len() <= 1024
        && eq
            .glyphs()
            .iter()
            .all(|g| !g.text().contains(['\t', '\n', '\r', '\u{fffc}']))
        && let Some(max) = eq
            .glyphs()
            .iter()
            .map(|g| g.font_size_mm100())
            .max()
            .filter(|n| *n > 0)
    {
        let body = eq.glyphs().iter().map(|g| g.text()).collect::<String>();
        if !body.is_empty() && crate::document::validate(&body).is_ok() {
            b.replace(pos..pos, &format!("{body}\n"), base)?;
            let y = eq.glyphs()[0].position_mm100()[1];
            let mut at = pos;
            let mut styles = Vec::new();
            for g in eq.glyphs() {
                let mut s = Style {
                    family: Family::Serif,
                    italic: g.italic(),
                    color: 0,
                    ..base
                };
                let size = g.font_size_mm100();
                if g.position_mm100()[1] == y && (0.6..0.72).contains(&(size as f32 / max as f32)) {
                    s.script = Script::Super;
                    s.set_points(max as f32 * 72. / 2540.);
                } else {
                    s.set_points(size as f32 * 72. / 2540.);
                }
                if !g.text().is_empty() {
                    styles.push(Run { at, style: s });
                }
                at += g.text().len();
            }
            styles.push(Run { at, style: base });
            let first = b.runs.partition_point(|r| r.at < pos);
            let last = b.runs.partition_point(|r| r.at <= at);
            b.runs.splice(first..last, styles);
            b.runs.dedup_by(|a, b| a.style == b.style);
        }
    }
    // A section record can already contribute a newline. In this case
    // only mark the following paragraph, preserving its existing attributes.
    breaks.dedup();
    if breaks.len() <= 1023 {
        for pos in breaks.into_iter().rev() {
            let mut new = pos;
            if b.text.as_bytes().get(pos) == Some(&b'\n') {
                new += 1
            } else if !b.text[..pos].ends_with('\n') {
                if b.paragraphs[b.row_at(pos)].table != 0 {
                    continue;
                }
                b.replace(pos..pos, "\n", b.style(pos))?;
                new += 1;
            }
            let index = b.row_at(new);
            b.paragraphs[index].before = Break::Page;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{document::DocumentFile, draft::Draft, layout::Layout, odt, render::Source};
    use std::path::PathBuf;

    #[test]
    fn inline_japanese_typography_and_footnote_survive_edits() {
        let mut d = Draft::new("東京12日本語の注釈\n漢字");
        let mut b = d.book().clone();
        b.setup.vertical = true;
        b.setup.landscape = true;
        b.runs[0].style.set_points(10.5);
        b.format(6..8, Format::DigitPair).unwrap();
        d.apply(b, 0, 6).unwrap();
        d.set_reading_at("とうきょう", true).unwrap();
        d.select(26, 26);
        d.set_note("出典 & 注釈 <1>").unwrap();
        let before = d.book().clone();
        d.select(0, 0);
        d.replace("前").unwrap();
        assert_eq!(d.book().notes[0].base, 29..31);
        assert!(d.undo());
        assert_eq!(*d.book(), before);
        d.select(0, d.text().len());
        let mut pasted = Draft::new("");
        let paste = pasted.paste_package(d.selected(), &d.copy_package().unwrap());
        // A vertical pair must not become a horizontal text group in a
        // destination with a different writing direction.
        assert_eq!(paste, Err(crate::locale::Problem::JtdDigits));
        assert!(pasted.text().is_empty());
        let mut vertical = Book::new("");
        vertical.setup.vertical = true;
        let mut pasted = Draft::from_book(vertical);
        pasted
            .paste_package(d.selected(), &d.copy_package().unwrap())
            .unwrap();
        assert_eq!(pasted.book().notes, before.notes);
        let loaded = odt::decode(&odt::encode(&before).unwrap()).unwrap();
        assert_eq!(loaded.notes, before.notes);
        assert_eq!(loaded.ruby, before.ruby);
        assert_eq!(loaded.setup, before.setup);
        assert_eq!(loaded.style(6).combine, Combine::Letters);
        assert_eq!(loaded.style(8).points(), 10.5);
        let layout = Layout::new(&loaded).unwrap();
        assert!(!layout.pages[0].notes.is_empty());
        let lines = &layout.pages[0].lines;
        assert!(lines[0].below_space > 0.);
        assert!(lines[1].top > lines[0].top);
        for line in lines {
            for stop in &line.stops {
                let (x, y, _, _) = layout.physical(stop.x, line.center(), 0., 0.);
                assert_eq!(layout.hit(0, x, y), stop.byte);
            }
        }
        let source = Source::Draft(&loaded, &layout);
        let _ = source.raster(0, 750).unwrap();
        assert!(source.pdf().unwrap().starts_with(b"%PDF-"));
        let m = before.notes[0].base.clone();
        d.select(m.start, m.end);
        d.set_note("").unwrap();
        assert!(d.book().notes.is_empty());
        assert!(!d.text().contains("*1"));
    }

    fn fixture(name: &str) -> Book {
        let dir = PathBuf::from(std::env::var_os("OPENJTD_FIXTURES").unwrap());
        let name = if name.contains('.') {
            name.to_string()
        } else {
            format!("{name}.jtd")
        };
        let data = std::fs::read(dir.join(&name)).unwrap();
        let (file, b) = DocumentFile::decode(name.clone(), &data).unwrap();
        let original = file.original.unwrap();
        assert_eq!(original.document().source_containers()[0].bytes(), data);
        let layout = Layout::new(&b).unwrap();
        let src = Source::Draft(&b, &layout);
        let _ = src.raster(0, 540).unwrap();
        let re = odt::decode(&odt::encode(&b).unwrap()).unwrap();
        assert_eq!(b.text, re.text, "{name}");
        assert_eq!(b.setup, re.setup, "{name}");
        assert_eq!(b.notes, re.notes, "{name}");
        assert_eq!(b.references, re.references, "{name}");
        assert_eq!(
            (&b.header, &b.footer, &b.even_header, &b.even_footer),
            (&re.header, &re.footer, &re.even_header, &re.even_footer),
            "{name}"
        );
        assert_eq!(b.ruby, re.ruby, "{name}");
        assert_eq!(b.paragraphs, re.paragraphs, "{name}");
        for (at, c) in b.text.char_indices() {
            if !matches!(c, '\n' | '\t') {
                assert_eq!(b.style(at), re.style(at), "{name} at {at}");
            }
        }
        b
    }
    #[test]
    #[ignore = "requires controlled OPENJTD_FIXTURES"]
    fn controlled_native_roundtrips() {
        let dir = PathBuf::from(std::env::var_os("OPENJTD_FIXTURES").unwrap());
        let mut cases: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|v| v.unwrap().path())
            .filter(|p| {
                matches!(
                    p.extension().and_then(|s| s.to_str()),
                    Some("jtd" | "jtt" | "jttc")
                )
            })
            .collect();
        cases.sort();
        assert!(!cases.is_empty());
        for path in &cases {
            let name = path.file_name().unwrap().to_str().unwrap();
            eprintln!("Checking {name}");
            fixture(name);
        }
        eprintln!("Checked {} native documents", cases.len());
    }
    #[test]
    #[ignore = "requires controlled OPENJTD_FIXTURES"]
    fn native_spacing() {
        let plain = fixture("plain-body-line-spacing");
        assert_eq!(plain.paragraphs[0].pitch, Some(1000));
        let body = fixture("table-body-line-spacing");
        assert_eq!(body.paragraphs[0].pitch, Some(1000));
        assert!(body.paragraphs.iter().skip(1).all(|p| p.pitch.is_none()));
        let cell = fixture("table-cell-line-spacing");
        assert_eq!(
            cell.paragraphs.iter().find(|p| p.table != 0).unwrap().pitch,
            Some(1000)
        );
        for v in ["writing-vertical", "writing-tatechuyoko", "page-landscape"] {
            let b = fixture(v);
            assert!(b.runs.iter().any(|r| r.style.tracking == 630), "{v}");
        }
        assert!(
            fixture("writing-horizontal-control")
                .runs
                .iter()
                .all(|r| r.style.tracking == 0)
        );
    }
    #[test]
    #[ignore = "requires controlled OPENJTD_FIXTURES"]
    fn native_japanese_examples() {
        let b = fixture("writing-tatechuyoko");
        assert!(b.setup.vertical);
        assert_eq!(b.setup.margin, 30);
        let pos = b.text.find("12、34").unwrap();
        assert_eq!(b.style(pos).combine, Combine::Letters);
        assert_eq!(b.style(pos + 5).combine, Combine::Letters);
        assert_eq!(b.style(b.text.find("123").unwrap()).combine, Combine::None);
        let b = fixture("writing-vertical");
        assert!(b.setup.vertical);
        assert_eq!(b.style(b.text.find("12").unwrap()).combine, Combine::None);
        assert!(!fixture("writing-horizontal-control").setup.vertical);
        let b = fixture("ruby-footnote");
        assert_eq!(b.ruby[0].reading, "にほんご");
        assert_eq!(b.notes[0].text, "NOTE-A");
        assert_eq!(&b.text[b.notes[0].base.clone()], "*1");
    }
    #[test]
    #[ignore = "requires controlled OPENJTD_FIXTURES"]
    fn native_attributes() {
        let b = fixture("character-style-runs");
        let s = |word: &str| b.style(b.text.find(word).unwrap());
        assert!(s("BOLD").bold);
        assert!(s("ITALIC").italic);
        assert!(s("UNDERLINE").underline);
        assert_eq!(s("SUPER").script, Script::Super);
        assert_eq!(s("SUB").script, Script::Sub);
        assert_eq!(s("COLOR").color, 0xff0000);
        assert_eq!(s("SIZE").points(), 14.);
        assert_eq!(s("NORMAL").points(), 10.5);
        assert_eq!(
            fixture("paragraph-hanging-indent").paragraphs[0].first,
            -1000
        );
        assert!(fixture("paragraph-first-indent").paragraphs[0].first > 0);
        assert!(fixture("paragraph-after-space").paragraphs[0].after > 0);
    }
    #[test]
    #[ignore = "requires controlled OPENJTD_FIXTURES"]
    fn native_objects() {
        let b = fixture("table-2x5");
        assert_eq!(b.paragraphs.iter().filter(|p| p.table != 0).count(), 2);
        assert_eq!(b.text.matches('\t').count(), 8);
        assert!(b.text.ends_with("BODY-AFTER"));
        for name in [
            "image-inline",
            "image-floating-wrap",
            "image-floating-front",
        ] {
            let b = fixture(name);
            assert_eq!(b.text.matches('\u{fffc}').count(), 1, "{name}");
            let pic = b.paragraphs[0].picture.as_ref().unwrap();
            let expected = match name {
                "image-inline" => Placement::Inline,
                "image-floating-wrap" => Placement::Wrap,
                _ => Placement::Front,
            };
            assert_eq!(pic.frame.placement, expected);
            let layout = Layout::new(&b).unwrap();
            let page = &layout.pages[0];
            let fig = &page.images[0];
            let line = &page.lines[0];
            let offset = b.text.find('\u{fffc}').unwrap();
            if expected == Placement::Inline {
                assert!(offset > 0);
                assert_eq!(line.x(offset), fig.x);
                assert!(line.height >= fig.h);
                assert!(line.x(offset + 3) >= fig.x + fig.w - 0.1);
            } else {
                assert_eq!(offset, 0);
                assert!((fig.x - layout.margin - 2648. * 96. / 2540.).abs() < 0.2);
                if expected == Placement::Wrap {
                    assert!(line.x(0) > fig.x + fig.w)
                } else {
                    assert!((line.x(0) - layout.margin).abs() < 0.2)
                }
            }
            let bytes = odt::encode(&b).unwrap();
            let restored = odt::decode(&bytes).unwrap();
            assert_eq!(
                restored.paragraphs[0].picture.as_ref().unwrap().frame,
                pic.frame
            );
            assert!(
                Source::Draft(&b, &layout)
                    .pdf()
                    .unwrap()
                    .starts_with(b"%PDF")
            );
        }
    }
    #[test]
    #[ignore = "requires controlled OPENJTD_FIXTURES"]
    fn native_page_breaks() {
        for name in [
            "pages-explicit-base",
            "pages-mixed-section",
            "table-of-contents",
            "running-odd-even",
        ] {
            let b = fixture(name);
            assert_eq!(
                b.paragraphs
                    .iter()
                    .filter(|p| p.before == Break::Page)
                    .count(),
                2,
                "{name}"
            );
            assert_eq!(Layout::new(&b).unwrap().pages.len(), 3);
            assert!(!b.text.contains("123PAGE-B"));
            if name == "pages-mixed-section" {
                let layout = Layout::new(&b).unwrap();
                assert_eq!(
                    layout
                        .pages
                        .iter()
                        .map(|p| p.width > p.height)
                        .collect::<Vec<_>>(),
                    [false, true, false]
                );
                for (i, pg) in layout.pages.iter().enumerate() {
                    let rendered = Source::Draft(&b, &layout).raster(i, 400).unwrap();
                    assert!((rendered.width - pg.width).abs() < 0.01);
                    assert!((rendered.height - pg.height).abs() < 0.01);
                }
            }
            let decoded = odt::decode(&odt::encode(&b).unwrap()).unwrap();
            assert_eq!(Layout::new(&decoded).unwrap().pages.len(), 3);
        }
    }
    #[test]
    #[ignore = "requires controlled OPENJTD_FIXTURES"]
    fn native_running() {
        let b = fixture("running-odd-even");
        assert_eq!(b.header, "HEADER-ODD");
        assert_eq!(b.even_header, "HEADER-EVEN");
        assert!(b.setup.facing && b.setup.numbers);
        assert!(fixture("running-first-page-off").setup.hide_first);
        assert!(fixture("page-landscape").setup.landscape);
    }
}
