//! Keep projected vector ink separate from user-editable diagram labels.
use super::*;
use crate::projection::{attr, number};
use quick_xml::{Reader, events::Event};
use rjtd_model::{Block, Inline};

struct Label {
    parent: Range<usize>,
    fragment: Range<usize>,
    x: f32,
    y: f32,
    em: f32,
    text: String,
}

fn range(s: &str) -> Option<Range<usize>> {
    let (a, b) = s.split_once("..")?;
    let r = a.parse().ok()?..b.parse().ok()?;
    (!r.is_empty()).then_some(r)
}

// Input is rjtd's generated page, never SVG supplied by a file picker.
// Retain only the model's two non-text groups. Do not carry over any
// rendered label, even when it agrees with the current draft.
fn layers(svg: &str) -> Option<Vec<Label>> {
    let mut xml = Reader::from_str(svg);
    let mut labels = vec![];
    let mut vectors = false;
    loop {
        match xml.read_event().ok()? {
            Event::Start(e) if e.name().as_ref() == b"g" => {
                let class = attr(&e, "class")?;
                if class == "rjtd-shanai-lan-text-projection" {
                    continue;
                }
                if !matches!(
                    class.as_str(),
                    "rjtd-document-text-sparse-table-borders" | "rjtd-fdm-vector-primitives"
                ) {
                    return None;
                }
                vectors |= class == "rjtd-fdm-vector-primitives";
                xml.read_to_end(e.name()).ok()?;
            }
            Event::Start(e) if e.name().as_ref() == b"text" => {
                if attr(&e, "class")? != "rjtd-text rjtd-shanai-lan-text" {
                    return None;
                }
                let raw = xml.read_text(e.name()).ok()?;
                let text = quick_xml::escape::unescape(std::str::from_utf8(&raw).ok()?)
                    .ok()?
                    .into_owned();
                let parent = range(&attr(&e, "data-parent-text-run-unit-range")?)?;
                let fragment = range(&attr(&e, "data-fragment-source-unit-range")?)?;
                if text.trim().is_empty()
                    || fragment.len() != text.encode_utf16().count()
                    || fragment.end > parent.len()
                {
                    return None;
                }
                labels.push(Label {
                    parent,
                    fragment,
                    text,
                    x: number(&e, "x")?,
                    y: number(&e, "y")?,
                    em: number(&e, "font-size")?,
                });
            }
            Event::Eof => break,
            _ => (),
        }
    }
    (vectors && !labels.is_empty()).then_some(labels)
}

pub(super) fn read(core: &DocumentCore, book: &Book) -> Option<Rows> {
    let svg = core.render_page_svg(0).ok()?;
    if svg.len() > 8 * 1024 * 1024 {
        return None;
    }
    let labels = layers(&svg)?;
    let doc = core.document();
    if doc.blocks().len() != book.paragraphs.len() {
        return None;
    }
    let (w, h) = book.setup.dimensions();
    let mut anchors = Vec::new();
    let mut labels = labels.iter().peekable();
    let mut pos = 0;
    let mut baseline = 0.;
    let mut right = 0.;
    for (block, paragraph) in doc.blocks().iter().zip(book.text.split('\n')) {
        let Block::Paragraph(p) = block else {
            return None;
        };
        if paragraph.trim().is_empty() {
            pos += paragraph.len() + 1;
            continue;
        }
        let [Inline::Text(run)] = p.inlines() else {
            return None;
        };
        let span = run.source_span()?;
        if run.text() != paragraph
            || span.unit_end().checked_sub(span.unit_start())? != paragraph.encode_utf16().count()
        {
            return None;
        }
        let mut at = pos;
        let end = pos + paragraph.len();
        let mut unit = 0;
        while let Some(l) = labels.next_if(|l| l.parent.start == span.unit_start()) {
            // One visual run can include a paragraph terminator and padding.
            // Only the exact UTF-16 label subrange is assigned here.
            if l.parent.start.checked_add(l.fragment.end)? > span.unit_end()
                || l.y < baseline
                || l.y < l.em
                || l.y > h
                || !(1.0..=128.).contains(&l.em)
            {
                return None;
            }
            if l.y > baseline {
                right = 0.;
            }
            baseline = l.y;
            let em = l.em;
            let mut visible = at;
            for ch in book.text[at..end].chars() {
                if unit >= l.fragment.start {
                    break;
                }
                if !ch.is_whitespace() {
                    return None;
                }
                unit += ch.len_utf16();
                visible += ch.len_utf8();
            }
            if unit != l.fragment.start
                || !book.text[visible..end].starts_with(&l.text)
                || right > l.x
            {
                return None;
            }
            let top = baseline - em;
            at = visible + l.text.len();
            unit = l.fragment.end;
            let n = units(&l.text);
            let width = label_width(&l.text, em);
            right = l.x + width;
            if right > w {
                return None;
            }
            anchors.push(Slot {
                page: 0,
                bytes: visible..at,
                inline: l.x,
                top,
                em,
                step: width / n as f32,
                units: n,
            });
        }
        pos = end + 1;
    }
    if labels.next().is_some() {
        return None;
    }
    let slots = add_padding(&book.text, anchors, w)?;
    Some(Rows {
        source: book.clone(),
        pages: 1,
        paired: None,
        diagram: true,
        slots,
    })
}

fn label_width(text: &str, em: f32) -> f32 {
    text.chars()
        .map(|ch| {
            if ch.is_ascii() || matches!(ch, '\u{ff61}'..='\u{ff9f}') {
                em / 2.
            } else {
                em
            }
        })
        .sum()
}

// Expanding a label must not push its last character into a padding
// slot or displace its neighbour. Keep exact separators and recalculate
// only the space left between labels. Ambiguous splits use normal flow.
pub(super) fn relabel(rows: &Rows, text: &str, width: f32) -> Option<Vec<Slot>> {
    let source = &rows.source.text;
    let mut labels = Vec::new();
    let (mut old, mut at) = (0, 0);
    for s in &rows.slots {
        if source[s.bytes.clone()].trim().is_empty() {
            continue;
        }
        let gap = &source[old..s.bytes.start];
        let rest = text.get(at..)?.strip_prefix(gap)?;
        let label = rest.split_whitespace().next()?;
        if !rest.starts_with(label) {
            return None;
        }
        at += gap.len();
        let extent = label_width(label, s.em);
        let units = units(label);
        if s.inline + extent > width {
            return None;
        }
        labels.push(Slot {
            bytes: at..at + label.len(),
            units,
            step: extent / units as f32,
            ..s.clone()
        });
        old = s.bytes.end;
        at += label.len();
    }
    if source[old..] != text[at..] {
        return None;
    }
    add_padding(text, labels, width)
}

// A gap can contain several paragraphs made entirely of spaces. Split
// the free interval once so their caret ranges do not overlap.
fn add_padding(text: &str, anchors: Vec<Slot>, width: f32) -> Option<Vec<Slot>> {
    let mut slots = Vec::new();
    let mut pos = 0;
    let mut prev: Option<&Slot> = None;
    for next in anchors.iter().map(Some).chain([None]) {
        let limit = next.map_or(text.len(), |n| n.bytes.start);
        let gap = text.get(pos..limit)?;
        if !gap.trim().is_empty() {
            return None;
        }
        let mut x = prev.map_or(0., |s| s.inline + s.step * s.units as f32);
        let anchor = prev.or(next)?;
        let right = next
            .filter(|n| n.top == anchor.top)
            .map_or(width, |n| n.inline);
        let n = gap.split('\n').map(units).sum::<usize>();
        let step = ((right - x) / n.max(1) as f32).min(anchor.em / 2.);
        if right < x || (n > 0 && step <= 0.) {
            return None;
        }
        for part in gap.split('\n') {
            let count = units(part);
            let end = pos + part.len();
            if count != 0
                || (pos == 0 || text.as_bytes()[pos - 1] == b'\n')
                    && (end == text.len() || text.as_bytes()[end] == b'\n')
            {
                slots.push(Slot {
                    page: 0,
                    bytes: pos..end,
                    inline: x,
                    top: anchor.top,
                    em: anchor.em,
                    step,
                    units: count,
                });
            }
            x += step * count as f32;
            pos = end + 1;
        }
        if let Some(n) = next {
            slots.push(n.clone());
            pos = n.bytes.end;
        }
        prev = next;
    }
    Some(slots)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edited_diagram_labels_share_only_unused_space() {
        let anchor = |bytes, inline| Slot {
            page: 0,
            bytes,
            inline,
            top: 12.,
            em: 10.,
            step: 5.,
            units: 2,
        };
        let source = Book::new("東   西");
        let slots = add_padding(
            &source.text,
            vec![anchor(0..3, 10.), anchor(6..9, 50.)],
            90.,
        )
        .unwrap();
        let rows = Rows {
            source,
            slots,
            pages: 1,
            paired: None,
            diagram: true,
        };
        let edited = Book::new("東京   西");
        let layout = rows.layout(&edited).unwrap().unwrap();
        let labels = &layout.pages[0].lines;
        assert_eq!(&edited.text[labels[0].start()..labels[0].end()], "東京");
        assert_eq!(labels[2].stops[0].x, 50.);
        assert_eq!(labels[2].start(), "東京   ".len());
        assert!(rows.layout(&Book::new("東 西")).unwrap().is_none());
        assert!(
            rows.layout(&Book::new("あいうえお   西"))
                .unwrap()
                .is_none()
        );
    }
}
