//! Copy a single, unambiguous ruled grid from the model's page view.
//! Missing lines are just missing ink. We do not infer a merged-cell
//! relationship or assign a stored table ID from these coordinates.
use super::*;
use rjtd_model::{Block, Document, Inline};

#[derive(Clone)]
struct Segment {
    a: f32,
    b: f32,
    at: f32,
    horizontal: bool,
    rule: CellRule,
}
struct Label {
    x: f32,
    y: f32,
    text: String,
    align: Align,
}
#[derive(Default)]
struct Grid {
    body: Vec<(usize, f32, f32, f32, String)>,
    segments: Vec<Segment>,
    labels: Vec<Label>,
}

impl Grid {
    fn read(svg: &str) -> Option<Self> {
        let mut xml = Reader::from_str(svg);
        let mut lines = Self::default();
        let (mut borders, mut texts) = (false, false);
        let mut align = Align::Left;
        let mut stack = Vec::new();
        let mut has_grid = false;
        loop {
            match xml.read_event().ok()? {
                Event::Start(e) if e.name().as_ref() == b"g" => {
                    stack.push((borders, texts, align));
                    let backed = attr(&e, "data-source-backed").as_deref() == Some("true")
                        && attr(&e, "data-reference-backed").as_deref() == Some("false");
                    match attr(&e, "class").as_deref() {
                        Some("rjtd-native-rule-borders") if backed => {
                            if has_grid {
                                return None;
                            }
                            borders = true;
                            has_grid = true;
                        }
                        Some("rjtd-native-control-table-text" | "rjtd-native-rule-flow-text")
                            if backed =>
                        {
                            texts = true
                        }
                        _ => {}
                    }
                    if texts && let Some(anchor) = attr(&e, "text-anchor") {
                        align = match anchor.as_str() {
                            "middle" => Align::Center,
                            "end" => Align::Right,
                            _ => Align::Left,
                        }
                    }
                }
                Event::End(e) if e.name().as_ref() == b"g" => {
                    (borders, texts, align) = stack.pop()?
                }
                Event::Start(e)
                    if !texts
                        && !borders
                        && e.name().as_ref() == b"text"
                        && lines.body.len() < 8
                        && attr(&e, "class").as_deref() == Some("rjtd-text")
                        && attr(&e, "data-text-advance-candidate").as_deref() == Some("true") =>
                {
                    if let (Some(at), Some(x), Some(y), Some(em)) = (
                        attr(&e, "data-source-unit-start").and_then(|v| v.parse::<usize>().ok()),
                        number(&e, "x"),
                        number(&e, "y"),
                        number(&e, "font-size"),
                    ) {
                        let raw = xml.read_text(e.name()).ok()?;
                        if raw.len() <= 8192
                            && let Ok(t) = std::str::from_utf8(&raw)
                            && !t.contains('<')
                            && let Ok(text) = quick_xml::escape::unescape(t)
                        {
                            lines.body.push((at, x, y, em, text.into_owned()));
                        }
                    }
                }
                Event::Empty(e) if borders && e.name().as_ref() == b"line" => {
                    if lines.segments.len() >= 15000 {
                        return None;
                    }
                    let x = number(&e, "x1")?;
                    let y = number(&e, "y1")?;
                    let right = number(&e, "x2")?;
                    let bottom = number(&e, "y2")?;
                    let horizontal = (y - bottom).abs() < 0.02;
                    let (a, b, at) = if horizontal {
                        (x, right, y)
                    } else if (x - right).abs() < 0.02 {
                        (y, bottom, x)
                    } else {
                        return None;
                    };
                    let rule = CellRule {
                        weight: measure(number(&e, "stroke-width")?).clamp(1, 1000),
                        color: rgb(&e, "stroke")?,
                        edges: 0,
                        dashed: attr(&e, "stroke-dasharray").is_some(),
                    };
                    lines.segments.push(Segment {
                        a: a.min(b),
                        b: a.max(b),
                        at,
                        horizontal,
                        rule,
                    });
                }
                Event::Start(e) if texts && e.name().as_ref() == b"text" => {
                    if lines.labels.len() >= 4096 {
                        return None;
                    }
                    let raw = xml.read_text(e.name()).ok()?;
                    let raw = std::str::from_utf8(&raw).ok()?;
                    if raw.contains('<') {
                        return None;
                    }
                    let text = quick_xml::escape::unescape(raw).ok()?.into_owned();
                    if !text.is_empty() {
                        lines.labels.push(Label {
                            x: number(&e, "x")?,
                            y: number(&e, "y")?,
                            text,
                            align,
                        });
                    }
                }
                Event::Eof => break,
                _ => {}
            }
        }
        has_grid.then_some(lines)
    }
    // Use the displayed baseline interval of a long leading paragraph.
    // This is an editable percentage, not a decoded fixed-pitch attribute.
    // Verify that all sampled lines are consecutive slices of the same run.
    fn body_leading(&self, d: &Document, b: &Book) -> Option<u16> {
        let Block::Paragraph(p) = d.blocks().first()? else {
            return None;
        };
        let [Inline::Text(run)] = p.inlines() else {
            return None;
        };
        let span = run.source_span()?;
        if b.paragraphs.first()?.pitch.is_some() || !b.text.starts_with(run.text()) {
            return None;
        }
        let mut unit = span.unit_start();
        let mut rest = run.text();
        let (_, left, top, size, _) = self.body.first()?;
        let size = *size;
        if (size - crate::layout::pixels(b.style(0))).abs() > 0.12 || size <= 0. {
            return None;
        }
        let mut ys = Vec::new();
        for (at, x, y, em, text) in &self.body {
            if *at >= span.unit_end() {
                break;
            }
            if *at != unit || (x - left).abs() > 0.15 || (*em - size).abs() > 0.1 || text.is_empty()
            {
                return None;
            }
            rest = rest.strip_prefix(text)?;
            unit += text.encode_utf16().count();
            ys.push(*y);
        }
        if ys.len() < 3 {
            return None;
        }
        let pitch = (ys.last()? - top) / (ys.len() - 1) as f32;
        if ys
            .windows(2)
            .any(|pair| ((pair[1] - pair[0]) - pitch).abs() > 0.15)
        {
            return None;
        }
        let percent = (pitch / size * 100.).round() as u16;
        (100..=300).contains(&percent).then_some(percent)
    }
    fn axis(&self, horizontal: bool) -> Vec<f32> {
        let mut values = self
            .segments
            .iter()
            .filter(|l| l.horizontal == horizontal)
            .map(|l| l.at)
            .collect::<Vec<_>>();
        if !horizontal {
            // An invisible vertical rule still splits the horizontal runs.
            // Vertical strokes themselves are subdivided along text lines.
            values.extend(
                self.segments
                    .iter()
                    .filter(|s| s.horizontal)
                    .flat_map(|s| [s.a, s.b]),
            );
        }
        values.sort_by(f32::total_cmp);
        values.dedup_by(|a, b| (*a - *b).abs() < 0.1);
        values
    }
    // A table at a page cut can end without a painted horizontal rule.
    // The source side strokes still bound its last visible cell.
    fn close_bottom(&self, y: &mut Vec<f32>) -> Option<()> {
        let edge = self
            .segments
            .iter()
            .filter(|s| !s.horizontal)
            .map(|s| s.b)
            .max_by(f32::total_cmp)?;
        if edge <= *y.last()? {
            return None;
        }
        y.push(edge);
        Some(())
    }

    fn paint(&self, x: &[f32], y: &[f32]) -> CellRule {
        let mut rule = CellRule {
            edges: 0,
            ..Default::default()
        };
        for (i, (horizontal, at, a, b)) in [
            (true, y[0], x[0], x[1]),
            (false, x[1], y[0], y[1]),
            (true, y[1], x[0], x[1]),
            (false, x[0], y[0], y[1]),
        ]
        .into_iter()
        .enumerate()
        {
            if let Some(segment) = self.segments.iter().find(|s| {
                s.horizontal == horizontal
                    && (s.at - at).abs() < 0.1
                    && s.b > a + 0.1
                    && s.a < b - 0.1
            }) {
                rule = CellRule {
                    edges: rule.edges | (1 << i),
                    ..segment.rule
                };
            }
        }
        rule
    }
}

// Locate the complete source interval in the draft, even when the original
// row order interleaves fragments of a wrapped cell. No substring search:
// each fragment has to be a whole mapped inline, in order, with no omissions.
fn body_interval(d: &Document, b: &Book, labels: &[Label]) -> Option<std::ops::Range<usize>> {
    let mut pos = 0usize;
    let mut found = None;
    let mut index = 0;
    for block in d.blocks() {
        let Block::Paragraph(p) = block else {
            return None;
        };
        for i in p.inlines() {
            let Inline::Text(text) = i else { return None };
            let end = pos.checked_add(text.text().len())?;
            if b.text.get(pos..end) != Some(text.text()) {
                return None;
            }
            if index < labels.len() && text.text().trim() == labels[index].text.trim() {
                if index == 0 {
                    if pos > 0 && !b.text[..pos].ends_with('\n') {
                        return None;
                    }
                    found = Some(pos);
                }
                text.source_span()?;
                index += 1;
                if index == labels.len() {
                    return Some(found?..end);
                }
            } else if index > 0 {
                return None;
            }
            pos = end;
        }
        pos += 1;
    }
    None
}
fn slot(axis: &[f32], at: f32) -> Option<usize> {
    axis.windows(2)
        .position(|v| v[0] - 0.1 <= at && at < v[1] + 0.1)
}
/// Reuse the checked native rule axes with engines predating recorded cells.
/// A missing stroke is not evidence of another equally spaced column.
pub(crate) fn cell_bounds(svg: &str, continues: bool) -> Option<Vec<[f32; 4]>> {
    let grid = Grid::read(svg)?;
    let x = grid.axis(false);
    let mut y = grid.axis(true);
    if continues
        && !y.is_empty()
        && x.len() > 1
        && grid.labels.len() == y.len().checked_mul(x.len() - 1)?
    {
        grid.close_bottom(&mut y)?;
    }
    if !(3..=21).contains(&x.len()) || !(2..=101).contains(&y.len()) {
        return None;
    }
    Some(
        y.windows(2)
            .flat_map(|ys| {
                x.windows(2)
                    .map(move |xs| [xs[0], ys[0], xs[1] - xs[0], ys[1] - ys[0]])
            })
            .collect(),
    )
}

fn min_height(ys: &[f32]) -> u16 {
    let mm = ((ys[1] - ys[0]) * 2540. / 96.).round();
    if (100. ..=10000.).contains(&mm) {
        mm as u16
    } else {
        0
    }
}

pub(super) fn apply(d: &Document, book: &mut Book, svg: &str) -> Option<()> {
    let grid = Grid::read(svg)?;
    if let Some(n) = grid.body_leading(d, book) {
        book.paragraphs[0].leading = n;
    }
    let x = grid.axis(false);
    let y = grid.axis(true);
    let rows = book
        .paragraphs
        .iter()
        .enumerate()
        .filter_map(|(i, p)| (p.table != 0).then_some(i))
        .collect::<Vec<_>>();
    if grid.segments.is_empty() {
        for row in rows {
            let cols = book.text[book.row_text(row)].matches('\t').count() + 1;
            book.paragraphs[row].rules = vec![
                CellRule {
                    edges: 0,
                    ..Default::default()
                };
                cols
            ];
        }
        return Some(());
    }
    if !(3..=21).contains(&x.len()) || !(2..=101).contains(&y.len()) {
        return None;
    }
    let (width, height) = (x.len() - 1, y.len() - 1);
    if width * height * grid.segments.len() > 4_000_000 {
        return None;
    }
    let start = if !rows.is_empty() {
        if rows.len() != height
            || rows.iter().enumerate().any(|(i, &r)| {
                r != rows[0] + i || book.text[book.row_text(r)].matches('\t').count() + 1 != width
            })
        {
            return None;
        }
        rows[0]
    } else {
        let interval = body_interval(d, book, &grid.labels)?;
        let first = book.row_at(interval.start);
        if !book.references.is_empty()
            || !book.notes.is_empty()
            || !book.ruby.is_empty()
            || book
                .paragraphs
                .iter()
                .any(|p| p.picture.is_some() || !p.shapes.is_empty())
        {
            return None;
        }
        let mut cells = vec![vec![String::new(); width]; height];
        for label in &grid.labels {
            if label.text.contains(['\t', '\n', '\r']) {
                return None;
            }
            let data = &mut cells[slot(&y, label.y)?][slot(&x, label.x)?];
            if !data.is_empty() {
                data.push('\u{2028}')
            }
            data.push_str(&label.text)
        }
        let mut value = cells
            .iter()
            .map(|r| r.join("\t"))
            .collect::<Vec<_>>()
            .join("\n");
        if !book.text[interval.end..].is_empty() && !book.text[interval.end..].starts_with('\n') {
            value.push('\n')
        }
        let mut draft = book.clone();
        let style = draft.style(interval.start);
        draft.replace(interval, &value, style).ok()?;
        for r in &mut draft.paragraphs[first..first + height] {
            r.table = 1
        }
        draft.validate().ok()?;
        *book = draft;
        first
    };
    let mut aligns = vec![vec![None; width]; height];
    for label in &grid.labels {
        if let (Some(r), Some(c)) = (slot(&y, label.y), slot(&x, label.x)) {
            let a = &mut aligns[r][c];
            *a = Some(match *a {
                Some(prev) if prev != label.align => Align::Left,
                _ => label.align,
            });
        }
    }
    // A table header pitch can apply to only one row. Corroborate the
    // stored distance against adjacent lines in that same rendered cell.
    let mut pitches = d
        .document_text_flow()
        .into_iter()
        .flat_map(|f| f.events())
        .filter(|e| e.rule_parent_offset_candidate().is_some())
        .filter_map(|e| e.fixed_pitch_mm100_candidate())
        .filter(|p| (100..=5000).contains(p));
    if let Some(pitch) = pitches.next()
        && pitches.next().is_none()
    {
        let mut last = vec![None::<(usize, f32)>; width];
        let mut matched = Vec::new();
        for label in &grid.labels {
            if let (Some(c), Some(r)) = (slot(&x, label.x), slot(&y, label.y)) {
                if let Some((prev, top)) = last[c]
                    && prev == r
                    && (label.y - top - f32::from(pitch) * 96. / 2540.).abs() < 0.05
                {
                    matched.push(r);
                }
                last[c] = Some((r, label.y));
            }
        }
        matched.sort_unstable();
        matched.dedup();
        if let [r] = matched.as_slice() {
            book.paragraphs[start + *r].pitch = Some(pitch)
        }
    }
    for (i, ys) in y.windows(2).enumerate() {
        let p = &mut book.paragraphs[start + i];
        p.rules = x.windows(2).map(|xs| grid.paint(xs, ys)).collect();
        p.row_height = min_height(ys);
        p.set_alignments(aligns[i].iter().map(|a| a.unwrap_or(p.align)).collect());
    }
    Some(())
}

// Require the entire rectangular text matrix to match, in order, on all
// painted pages. Do not turn an automatic page boundary into a manual break.
pub(super) fn paginated(core: &DocumentCore, b: &mut Book) -> Option<()> {
    let rows = b
        .paragraphs
        .iter()
        .enumerate()
        .filter_map(|(i, p)| (p.table != 0).then_some(i))
        .collect::<Vec<_>>();
    let &start = rows.first()?;
    let columns = b.text[b.row_text(start)].matches('\t').count() + 1;
    if rows.len() > 100 || !(2..=20).contains(&columns) {
        return None;
    }
    let mut result = Vec::new();
    let mut bytes = 0;
    for page in 0..core.page_count() {
        let svg = core.render_page_svg(page).ok()?;
        bytes += svg.len();
        if bytes > 8 * 1024 * 1024 {
            return None;
        }
        let grid = Grid::read(&svg)?;
        if page == 0
            && let Some(n) = grid.body_leading(core.document(), b)
        {
            b.paragraphs[0].leading = n;
        }
        if grid.labels.is_empty() && grid.segments.is_empty() {
            continue;
        }
        let x = grid.axis(false);
        let mut y = grid.axis(true);
        // A continued table may have no horizontal stroke at the page cut.
        // Bound the final row by the visible side strokes. The absent lower
        // edge remains absent, and a clipped height is never a row minimum.
        let split = page + 1 < core.page_count()
            && !y.is_empty()
            && grid.labels.len() == y.len() * columns
            && result.len() + y.len() < rows.len();
        if split {
            grid.close_bottom(&mut y)?;
        }
        if x.len() != columns + 1
            || y.len() < 2
            || y.len() > rows.len() + 1
            || grid.labels.len() != (y.len() - 1) * columns
        {
            return None;
        }
        for (ys, labels) in y.windows(2).zip(grid.labels.chunks_exact(columns)) {
            let index = *rows.get(result.len())?;
            let text = &b.text[b.row_text(index)];
            if index != start + result.len() || text.matches('\t').count() + 1 != columns {
                return None;
            }
            for ((xs, label), value) in x.windows(2).zip(labels).zip(text.split('\t')) {
                if !(xs[0] - 0.1..=xs[1] + 0.1).contains(&label.x)
                    || !(ys[0] - 0.1..=ys[1] + 0.1).contains(&label.y)
                    || value.trim() != label.text.trim()
                {
                    return None;
                }
            }
            let rules = x
                .windows(2)
                .map(|xs| grid.paint(xs, ys))
                .collect::<Vec<_>>();
            let clipped = split && ys[1] == *y.last()?;
            result.push((rules, if clipped { 0 } else { min_height(ys) }));
        }
    }
    if result.len() != rows.len() {
        return None;
    }
    for (index, (rules, height)) in rows.into_iter().zip(result) {
        b.paragraphs[index].rules = rules;
        b.paragraphs[index].row_height = height;
    }
    Some(())
}
