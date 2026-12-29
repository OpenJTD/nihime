//! Glyph positions in a right-to-left column. The paper, images, running
//! labels and page numbers retain their physical orientation.
use super::*;
use unicode_segmentation::UnicodeSegmentation;

pub(super) fn emphasis(out: &mut String, x: f32, y: f32, s: Style) {
    let color = s.color;
    let r = (pixels(s) * 0.075).max(0.7);
    write!(
        out,
        r##"<circle cx="{x}" cy="{y}" r="{r}" fill="#{color:06x}"/>"##
    )
    .unwrap();
}

fn adjusted(c: char, em: f32) -> (f32, f32) {
    if "、。，．".contains(c) {
        (0.48 * em, -0.42 * em)
    } else if "ぁぃぅぇぉっゃゅょゎァィゥェォッャュョヮヵヶ".contains(c) {
        (0.09 * em, -0.08 * em)
    } else {
        (0., 0.)
    }
}

pub(super) fn vertical_reading(
    out: &mut String,
    text: &str,
    x: f32,
    top: f32,
    space: f32,
    size: f32,
    color: u32,
) {
    if text.is_empty() {
        return;
    }
    let n = text.graphemes(true).count() as f32;
    let em = size.min(space / n);
    let gap = (space / n).min(em * 1.6);
    let y = top + (space - n * gap) * 0.5;
    for (i, g) in text.graphemes(true).enumerate() {
        let c = g.chars().next().unwrap();
        let font = Family::Sans.for_char(c).name();
        let (dx, dy) = adjusted(c, em);
        let x = x + dx;
        let y = y + (i as f32 + 0.5) * gap + em * 0.35 + dy;
        let t = quick_xml::escape::escape(g);
        write!(out,r##"<text x="{x}" y="{y}" font-family="{font}" font-size="{em}" fill="#{color:06x}" text-anchor="middle">{t}</text>"##).unwrap();
    }
}

pub(super) fn split_note(
    out: &mut String,
    text: &str,
    origin: (f32, f32),
    space: f32,
    em: f32,
    vertical: bool,
) {
    let mid = text.graphemes(true).count().div_ceil(2);
    let split = text
        .grapheme_indices(true)
        .nth(mid)
        .map_or(text.len(), |(i, _)| i);
    let (x, y) = origin;
    for (part, v) in [(&text[..split], -0.26), (&text[split..], 0.26)] {
        if vertical {
            vertical_reading(out, part, x - v * em, y, space, em * 0.48, LABEL_COLOR);
        } else {
            fitted_label(
                out,
                part,
                x,
                y + (v + 0.17) * em,
                space,
                Some(em * 0.48),
                LABEL_COLOR,
            );
        }
    }
}

pub(super) fn vertical_line(
    out: &mut String,
    outline: &mut Option<String>,
    book: &Book,
    layout: &Sheet,
    line: &Line,
    max_em: f32,
) {
    let center = layout.width - line.center();
    if let Some(label) = &line.bullet {
        fitted_label(
            out,
            label,
            center - 11.,
            line.stops[0].x - 7.,
            22.,
            Some(max_em.min(16.)),
            LABEL_COLOR,
        );
    }
    let mut i = 0;
    while i + 1 < line.stops.len() {
        let a = line.stops[i];
        i += usize::from(a.members.max(1));
        let z = line.stops[i];
        let text = &book.text[a.byte..z.byte];
        let c = text.chars().next().unwrap();
        if matches!(c, '\t' | '\u{fffc}' | '\u{2028}') {
            continue;
        }
        let mut s = book.display_style(a.byte);
        s.family = s.family.for_char(c);
        let em = line.em(s);
        let height = z.x - a.x;
        let mid = (a.x + z.x) * 0.5;
        if let Some(fill) = s.fill.take() {
            write!(
                out,
                r##"<rect x="{}" y="{}" width="{}" height="{height}" fill="#{fill:06x}"/>"##,
                center - em * 0.54,
                a.x,
                em * 1.08
            )
            .unwrap();
        }
        if s.emphasis && !c.is_whitespace() {
            emphasis(out, center + max_em * 0.62, mid, s);
        }
        for (yes, dx) in [(s.underline, 0.55), (s.strike, 0.)] {
            if yes {
                write!(
                    out,
                    r##"<path d="M{} {}V{}" stroke="#{:06x}" stroke-width="{}"/>"##,
                    center + em * dx,
                    a.x,
                    z.x,
                    s.color,
                    em * 0.055
                )
                .unwrap();
            }
        }
        s.underline = false;
        s.strike = false;
        if s.combine == Combine::Lines {
            split_note(out, text, (center, a.x), height, em, true);
            continue;
        }
        let small = if s.script == Script::Normal { 1. } else { 0.65 };
        let x = center
            + match s.script {
                Script::Normal => 0.,
                Script::Super => em * 0.28,
                Script::Sub => -em * 0.28,
            };
        s.script = Script::Normal;
        let combined =
            s.combine == Combine::Letters && text.bytes().all(|b| b.is_ascii_alphanumeric());
        let measure = if combined {
            text.chars().map(|v| s.family.advance(v, em)).sum::<f32>()
        } else {
            s.family.advance(c, em)
        };
        let rotate = !combined && sideways(c);
        let scale = if combined {
            small * (em / measure.max(0.5)).min(1.)
        } else {
            small
        };
        let (dx, dy) = adjusted(c, em);
        let transform = if rotate {
            format!("translate({x} {mid}) rotate(90) scale({scale})")
        } else {
            format!("translate({} {}) scale({scale} {small})", x + dx, mid + dy)
        };
        let group = format!(r#"<g transform="{transform}">"#);
        out.push_str(&group);
        if s.bold
            && let Some(v) = outline
        {
            v.push_str(&group);
        }
        span(
            out,
            outline,
            text,
            s,
            -measure * 0.5..measure * 0.5,
            (em * 0.35, em),
            1.,
        );
        if s.bold
            && let Some(v) = outline
        {
            v.push_str("</g>");
        }
        out.push_str("</g>");
    }
}
