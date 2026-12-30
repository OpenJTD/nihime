//! Read the public display list. Diagnostics, reference-only text and
//! geometry with incompatible provenance cannot supply editable positions.
use super::*;
use serde_json::Value;

pub(super) fn number(v: &Value) -> Option<f32> {
    let n = v.as_f64()? as f32;
    n.is_finite().then_some(n)
}

pub(super) fn face(families: &str) -> Option<Family> {
    families
        .split(',')
        .find_map(|name| Family::named(name.trim().trim_matches(['\'', '"'])))
}

impl Rect {
    pub(super) fn read(op: &Value) -> Option<Self> {
        let v = &op["bbox"];
        Some(Self {
            x: number(&v["x"])?,
            y: number(&v["y"])?,
            w: number(&v["width"])?,
            h: number(&v["height"])?,
        })
    }
}
#[derive(Clone, Copy)]
pub(super) struct Label<'a> {
    pub(super) pos: Position,
    unit: u64,
    end: u64,
    pub(super) text: &'a str,
    pub(super) spaces: usize,
    pub(super) padding: Option<f32>,
    native: bool,
    pub(super) projected_width: f32,
    pub(super) ruby: Option<&'a str>,
    pub(super) stops: Option<&'a [Value]>,
}

impl<'a> Label<'a> {
    fn read(op: &'a Value, page: usize) -> Option<Self> {
        let native = match op["projectionKind"].as_str()? {
            "nativeControlTableTextProjection"
            | "nativeRuleFlowTextProjection"
            | "nativeControlFlowTextProjection"
                if op["placementDerived"] == true && op["referenceBacked"] == false =>
            {
                op["projectionKind"] == "nativeControlTableTextProjection"
            }
            "nativeTrackingCandidate"
                if matches!(
                    op["spacingBasis"].as_str(),
                    Some("document-view-style-1006" | "page-layout-style-4006")
                ) && op["characterSpacingPercentCandidate"] == 60
                    && op["lineMarkRecordIndex"].is_u64() =>
            {
                false
            }
            "fallback" => false,
            _ => return None,
        };
        let span = &op["source"]["jtdUnitRange"];
        let unit = span["start"].as_u64()?;
        let text = op["text"].as_str()?;
        let rect = Rect::read(op)?;
        let em = number(&op["fontSize"])?;
        let top = number(&op["baseline"])? - em;
        // Native horizontal tracking predates the general orientation
        // fields. Other projections must explicitly prove their direction.
        let tracking = op["projectionKind"] == "nativeTrackingCandidate";
        let end = span["end"].as_u64()?;
        if end <= unit
            || rect.w < 0.
            || rect.h <= 0.
            || !(1.0..=128.).contains(&em)
            || op
                .get("rotation")
                .map_or(!tracking, |r| number(r) != Some(0.))
            || op.get("isVertical").map_or(!tracking, |v| v != false)
            || op.get("orientation").is_some_and(|v| v != "horizontal")
            || op["diagnosticOnly"] == true
            || op["referenceBacked"] == true
            || text.contains(['\r', '\n', '\t', '\u{2028}'])
        {
            return None;
        }
        let family = op["fontFamily"]
            .as_str()?
            .split(',')
            .next()?
            .trim()
            .trim_matches(['\'', '"']);
        let face = face(op["fontFamily"].as_str()?);
        let script = match op["scriptCandidate"].as_str() {
            Some("super") => Script::Super,
            Some("sub") => Script::Sub,
            None => Script::Normal,
            _ => return None,
        };
        let step = match op["sourceLineBasis"].as_str() {
            None if op["projectionKind"] == "nativeTrackingCandidate"
                && number(&op["letterSpacingCandidate"])? > 0. =>
            {
                let pitch = em + number(&op["letterSpacingCandidate"])?;
                if text.chars().any(|c| c.is_ascii())
                    || (pitch * text.chars().count() as f32 - rect.w).abs() > 0.1
                {
                    return None;
                }
                Some(pitch / 2.)
            }
            Some("tracked-cell-pitch-candidate" | "stacked-face-tracking-candidate") => {
                let step = rect.w / units(text) as f32;
                if !(0.1..=256.).contains(&step) {
                    return None;
                }
                Some(step)
            }
            Some("section-line-height-candidate" | "legacy-source-line-candidate") | None => {
                match family {
                    "ＭＳ ゴシック" | "ＭＳ 明朝" | "MS Gothic" | "MS Mincho" => {
                        Some(em / 2.)
                    }
                    _ => uniform_pitch(op, text, em),
                }
            }
            _ => return None,
        };
        let (x, align) = match op["textAnchor"].as_str() {
            Some("middle") => (number(&op["anchorX"])?, Align::Center),
            Some("end") => (number(&op["anchorX"])?, Align::Right),
            Some("start") | None => (rect.x, Align::Left),
            _ => return None,
        };
        // Some proportional runs start with explicit half-em blanks. The
        // source includes these in the label, unlike external cell padding.
        let leading = text.bytes().take_while(|&b| b == b' ').count();
        let indent_spaces = if leading > 0
            && op["positions"]
                .as_array()
                .and_then(|v| v.get(..=leading))
                .is_some_and(|v| {
                    v.iter().enumerate().all(|(i, x)| {
                        number(x).is_some_and(|x| (x - i as f32 * em / 2.).abs() < 0.01)
                    })
                }) {
            leading
        } else {
            0
        };
        Some(Self {
            pos: Position {
                page,
                x,
                top,
                em,
                face,
                script,
                step,
                indent_spaces,
                scale: 1.,
                align,
                cell: None,
            },
            unit,
            end,
            text,
            spaces: op["leadingAsciiSpaceCount"]
                .as_u64()
                .unwrap_or(0)
                .try_into()
                .ok()?,
            padding: number(&op["paddingWidthCandidatePx"]),
            native,
            projected_width: rect.w,
            stops: op["positions"].as_array().map(Vec::as_slice),
            ruby: match op.get("rubyText") {
                Some(v) => Some(v.as_str()?),
                None => None,
            },
        })
    }
}

// A line of full-width glyphs may use a constant source pitch even when
// a substitute font is proportional. Require a complete vector of stops,
// including the right edge, and reject proportional or estimated advances.
fn uniform_pitch(op: &Value, text: &str, em: f32) -> Option<f32> {
    let stops = op["positions"].as_array()?;
    if stops.len() < 3
        || stops.len() != text.chars().count() + 1
        || op["projectionKind"] != "fallback"
        || text.chars().any(|c| c.is_ascii())
    {
        return None;
    }
    let pitch = number(stops.last()?)? / (stops.len() - 1) as f32;
    if (pitch - em).abs() > em * 0.05 {
        return None;
    }
    for (i, stop) in stops.iter().enumerate() {
        if (number(stop)? - pitch * i as f32).abs() > 0.01 {
            return None;
        }
    }
    Some(pitch / 2.)
}

// Associate visible runs with physical header units, not a search for a
// matching string. Two cells can contain exactly the same text.
#[derive(Default)]
struct Cells<'a> {
    rects: Vec<Rect>,
    headers: std::collections::BTreeMap<u64, usize>,
    text: Vec<&'a str>,
    previous: Option<(u64, u64, u64)>,
}

impl<'a> Cells<'a> {
    fn push(&mut self, op: &'a Value) -> Option<()> {
        let key = (
            op["tableIndex"].as_u64()?,
            op["rowIndex"].as_u64()?,
            op["columnIndex"].as_u64()?,
        );
        let units = op["headerUnits"].as_array()?;
        if op["projectionKind"] != "recordedTableCell"
            || op["source"] != "DocumentText"
            || op["sourceBacked"] != true
            || op["referenceBacked"] == true
            || op["diagnosticOnly"] == true
            || units.is_empty()
            || self.previous.is_some_and(|last| key <= last)
        {
            return None;
        }
        for unit in units {
            if self
                .headers
                .insert(unit.as_u64()?, self.rects.len())
                .is_some()
            {
                return None;
            }
        }
        self.previous = Some(key);
        self.rects.push(Rect::read(op)?);
        self.text.push(op["text"].as_str()?);
        Some(())
    }

    fn assign(&self, labels: &mut Vec<Label<'a>>, tables: bool) -> Option<()> {
        let mut groups: Vec<Vec<usize>> = vec![Vec::new(); self.rects.len()];
        for (i, l) in labels.iter_mut().enumerate() {
            let p = &mut l.pos;
            let mut matches = self
                .rects
                .iter()
                .enumerate()
                .filter(|(_, r)| r.contains(p.x, p.top + p.em / 2.));
            let Some((k, &r)) = matches.next() else {
                if l.native && (tables || !self.rects.is_empty()) {
                    return None;
                }
                continue;
            };
            if matches.next().is_some()
                || !self.headers.is_empty() && *self.headers.range(..=l.unit).next_back()?.1 != k
            {
                return None;
            }
            p.cell = Some(r);
            groups[k].push(i);
        }
        for (g, expected) in groups.iter().zip(&self.text) {
            // The model may emit empty physical lines or omit padding.
            // Verify their visible content here. The exact bytes, including
            // every editable space, are checked separately against the book.
            let actual = g
                .iter()
                .flat_map(|&i| labels[i].text.split_whitespace())
                .flat_map(str::chars);
            if !actual.eq(expected.split_whitespace().flat_map(str::chars)) {
                return None;
            }
        }
        if !tables || self.rects.is_empty() {
            return Some(());
        }
        // A wrapping cell can alternate physical lines with its neighbour.
        // A tabular book stores all of each cell before the next tab.
        let first = labels.iter().position(|l| l.pos.cell.is_some())?;
        let last = labels.iter().rposition(|l| l.pos.cell.is_some())?;
        if labels[first..=last].iter().any(|l| l.pos.cell.is_none()) {
            return None;
        }
        let sample = labels[first].pos;
        let mut ordered = Vec::with_capacity(labels.len());
        ordered.extend_from_slice(&labels[..first]);
        for (g, &r) in groups.iter().zip(&self.rects) {
            if g.is_empty() {
                // The book must also supply an empty field at this address.
                let pos = Position {
                    cell: Some(r),
                    x: r.x + (sample.em / 2.).min(r.w / 2.),
                    top: r.y + (r.h - sample.em) / 2.,
                    align: Align::Left,
                    indent_spaces: 0,
                    script: Script::Normal,
                    ..sample
                };
                ordered.push(Label {
                    pos,
                    unit: 0,
                    end: 0,
                    text: "",
                    spaces: 0,
                    padding: None,
                    native: true,
                    projected_width: 0.,
                    ruby: None,
                    stops: None,
                });
            } else {
                ordered.extend(g.iter().map(|&i| labels[i]));
            }
        }
        ordered.extend_from_slice(&labels[last + 1..]);
        *labels = ordered;
        Some(())
    }
}

pub(super) fn read(
    value: &Value,
    page: u32,
    (w, h): (f32, f32),
    tables: bool,
    ruled_bounds: impl FnOnce() -> Option<Vec<[f32; 4]>>,
) -> Option<(Vec<Rect>, Vec<Label<'_>>)> {
    let ops = value["root"]["ops"].as_array()?;
    let mut cells = Cells::default();
    let mut labels = vec![];
    let mut tracked = false;
    let mut ruled = false;
    let mut line_marks = true;
    for op in ops {
        match op["type"].as_str()? {
            "tableCell" => cells.push(op)?,
            "line"
                if op["projectionKind"] == "nativeRuleBorderProjection"
                    && op["sourceBacked"] == true
                    && op["referenceBacked"] == false =>
            {
                ruled = true
            }
            "textRun"
                if op["projectionKind"] == "frameLinkedTextProjection"
                    && op["sourceStream"] == "/LayoutBoxText"
                    && op["role"] == "frame-linked-cell-text"
                    && op["positionTablePresent"] == true =>
            {
                // The frame is in the independent artwork layer. Its labels
                // cannot substitute for any of the editable book's bytes.
                tracked = true;
            }
            "textRun" if op["projectionKind"] != "recorded-frame-text-candidate" => {
                line_marks &= op["pageAssignmentCandidate"] == true
                    && op["lineMarkRecordIndex"].as_u64().is_some();
                tracked |= matches!(
                    op["sourceLineBasis"].as_str(),
                    Some(
                        "stacked-face-tracking-candidate"
                            | "tracked-cell-pitch-candidate"
                            | "section-line-height-candidate"
                    )
                ) || op["projectionKind"] == "nativeControlTableTextProjection"
                    || op["projectionKind"] == "nativeTrackingCandidate";
                labels.push(Label::read(op, page as usize)?);
            }
            _ => (),
        }
    }
    if !tables && !tracked && !line_marks && cells.rects.is_empty() {
        return None;
    }
    if cells.rects.is_empty() && ruled && tables {
        cells.rects = ruled_bounds()?
            .into_iter()
            .map(|[x, y, w, h]| Rect { x, y, w, h })
            .collect();
    }
    if labels.is_empty()
        || labels.len() > 65536
        || cells.rects.len() > 4096
        || labels.len().saturating_mul(cells.rects.len()) > 4_000_000
        || cells.rects.iter().any(|r| {
            r.x < 0.
                || r.y < 0.
                || r.w < 1.
                || r.h < 1.
                || r.x + r.w > w + 0.15
                || r.y + r.h > h + 0.15
        })
    {
        return None;
    }
    labels.sort_by_key(|l| l.unit);
    if labels.windows(2).any(|a| a[0].end > a[1].unit) {
        return None;
    }
    cells.assign(&mut labels, tables)?;
    Some((cells.rects, labels))
}
