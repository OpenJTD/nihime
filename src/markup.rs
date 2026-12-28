//! Semantic exports of the edited document. Original view uses rjtd's
//! separate source exporters and never reads this projection.
use crate::{
    book::*,
    locale::{Problem, Result},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::fmt::Write;

fn escape(out: &mut String, value: &str, markdown: bool) {
    for ch in value.chars() {
        match ch {
            '\u{2028}' => out.push_str("<br>"),
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ if markdown && "\\*_{}[]()#+-!|~.\u{60}".contains(ch) => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
}
fn span(out: &mut String, s: Style, data: &str, md: bool) {
    if md {
        if s.bold {
            out.push_str("**")
        }
        if s.italic {
            out.push('*')
        }
        if s.strike {
            out.push_str("~~")
        }
        if s.underline {
            out.push_str("<u>")
        }
    } else {
        write!(
            out,
            r##"<span style="font-size:{}pt;color:#{:06x};"##,
            s.points(),
            s.color
        )
        .unwrap();
        if s.bold {
            out.push_str("font-weight:700;")
        }
        if s.italic {
            out.push_str("font-style:italic;")
        }
        if matches!(s.family, Family::Installed(_)) {
            write!(
                out,
                "font-family:'{}',sans-serif;",
                quick_xml::escape::escape(s.family.name())
            )
            .unwrap();
        } else if matches!(s.family, Family::Serif | Family::Batang) {
            out.push_str("font-family:serif;")
        }
        if s.underline || s.strike {
            out.push_str("text-decoration:");
            if s.underline {
                out.push_str("underline ")
            }
            if s.strike {
                out.push_str("line-through")
            }
            out.push(';')
        }
        if s.tracking != 0 {
            write!(out, "letter-spacing:{}pt;", f32::from(s.tracking) / 100.).unwrap()
        }
        if s.emphasis {
            out.push_str("text-emphasis:dot;")
        }
        if s.combine == Combine::Letters {
            out.push_str("text-combine-upright:all;")
        }
        if s.combine == Combine::Lines {
            out.push_str("font-size:55%;")
        }
        if let Some(fill) = s.fill {
            write!(out, "background:#{fill:06x};").unwrap()
        }
        out.push_str("\">")
    }
    let tags = match s.script {
        Script::Super => ("<sup>", "</sup>"),
        Script::Sub => ("<sub>", "</sub>"),
        Script::Normal => ("", ""),
    };
    out.push_str(tags.0);
    escape(out, data, md);
    out.push_str(tags.1);
    if md {
        if s.underline {
            out.push_str("</u>")
        }
        if s.strike {
            out.push_str("~~")
        }
        if s.italic {
            out.push('*')
        }
        if s.bold {
            out.push_str("**")
        }
    } else {
        out.push_str("</span>")
    }
}
fn content(book: &Book, mut start: usize, end: usize, out: &mut String, md: bool) {
    // Only split at annotated boundaries and style transitions, not per scalar.
    let mut run = book.runs.partition_point(|s| s.at <= start);
    let mut field = book.references.partition_point(|r| r.base.end <= start);
    let mut reading = book.ruby.partition_point(|r| r.base.end <= start);
    let mut note = book.notes.partition_point(|n| n.base.end <= start);
    while start < end {
        let mut to = book.runs.get(run).map_or(end, |s| s.at.min(end));
        let link = book.references.get(field);
        if let Some(r) = link {
            if let StoredField::Link(url) = &r.kind
                && r.base.start == start
            {
                write!(
                    out,
                    r#"<a href="{}">"#,
                    quick_xml::escape::escape(url.as_str())
                )
                .unwrap();
            }
            to = to.min(if r.base.start > start {
                r.base.start
            } else {
                r.base.end
            });
        }
        let ruby = book.ruby.get(reading);
        if let Some(r) = ruby {
            if r.base.start == start {
                let color = book.ruby_color(r);
                let position = if r.below { ";ruby-position:under" } else { "" };
                write!(out, r##"<ruby style="color:#{color:06x}{position}">"##).unwrap();
            }
            to = to.min(if r.base.start > start {
                r.base.start
            } else {
                r.base.end
            });
        }
        let marker = book.notes.get(note);
        if let Some(n) = marker {
            if n.base.start == start {
                write!(out, r##"<a href="#note{}">"##, note + 1).unwrap()
            }
            to = to.min(if n.base.start > start {
                n.base.start
            } else {
                n.base.end
            });
        }
        span(out, book.style(start), &book.text[start..to], md);
        if let Some(r) = ruby.filter(|r| r.base.end == to) {
            out.push_str("<rt>");
            escape(out, &r.reading, false);
            out.push_str("</rt></ruby>");
            reading += 1;
        }
        if let Some(r) = link.filter(|r| r.base.end == to) {
            if matches!(r.kind, StoredField::Link(_)) {
                out.push_str("</a>")
            }
            field += 1;
        }
        if marker.is_some_and(|n| n.base.end == to) {
            out.push_str("</a>");
            note += 1
        }
        if book.runs.get(run).is_some_and(|r| r.at == to) {
            run += 1
        }
        start = to;
    }
}
fn alignment(align: Align) -> &'static str {
    match align {
        Align::Left => "start",
        Align::Right => "end",
        Align::Center => "center",
        Align::Justify | Align::Distribute => "justify",
    }
}

fn cell(out: &mut String, book: &Book, row: usize, index: usize) -> bool {
    let para = &book.paragraphs[row];
    if let Some((top, m)) = book.merge_at(row, index) {
        if top != row || m.col != index {
            return false;
        }
        out.push_str("<td");
        if m.cols > 1 {
            write!(out, r#" colspan="{}""#, m.cols).unwrap();
        }
        if m.rows > 1 {
            write!(out, r#" rowspan="{}""#, m.rows).unwrap();
        }
    } else {
        out.push_str("<td");
    }
    write!(
        out,
        r#" style="text-align:{};line-height:{};"#,
        alignment(para.alignment(index)),
        para.line_height()
    )
    .unwrap();
    if para.row_height != 0 {
        write!(out, "block-size:{}mm;", f32::from(para.row_height) / 100.).unwrap()
    }
    if let Some(rule) = para.rules.get(index) {
        let dash = if rule.dashed { "dashed" } else { "solid" };
        write!(
            out,
            "border:{}mm {dash} #{:06x};",
            f32::from(rule.weight) / 100.,
            rule.color
        )
        .unwrap();
        for (i, side) in ["block-start", "inline-end", "block-end", "inline-start"]
            .iter()
            .enumerate()
        {
            if rule.edges & (1 << i) == 0 {
                write!(out, "border-{side}:none;").unwrap()
            }
        }
    }
    out.push_str("\">");
    true
}

// Emit only the numeric primitives in the draft. Never copy SVG or active
// content from a file into an HTML or Markdown export.
fn drawing(out: &mut String, shapes: &[Shape]) {
    if shapes.is_empty() {
        return;
    }
    let mut w = 0.;
    let mut h = 0.;
    let mut paths = String::new();
    for s in shapes {
        let rect = s.rect.map(|n| f32::from(n) * 96. / 2540.);
        w = f32::max(w, rect[0] + rect[2]);
        h = f32::max(h, rect[1] + rect[3]);
        crate::render::draw_shape(&mut paths, s, rect);
    }
    write!(out,r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" style="display:block;overflow:visible;max-width:100%">{paths}</svg>"#).unwrap()
}

pub fn export(book: &Book, html: bool) -> Result<String> {
    book.validate()?;
    let mut out = String::new();
    if html {
        let direction = if book.setup.vertical {
            "vertical-rl"
        } else {
            "horizontal-tb"
        };
        write!(out,r#"<!doctype html><meta charset="utf-8"><title>Nihime</title><style>body{{writing-mode:{direction};margin:2em;font-family:sans-serif}}p,td,li{{white-space:pre-wrap;overflow-wrap:anywhere}}p{{min-block-size:1em;margin:0}}table{{border-collapse:collapse}}td{{border:1px solid currentColor;padding:.3em}}img{{max-width:100%}}</style><body>"#).unwrap();
    }
    let mut pos = 0;
    let mut seq = 0;
    for (row, (para, line)) in book
        .paragraphs
        .iter()
        .zip(book.text.split('\n'))
        .enumerate()
    {
        let table = para.table != 0;
        let md = !html && !table;
        let mut cell_open = false;
        if table {
            if row == 0 || book.paragraphs[row - 1].table != para.table {
                out.push_str("<table>\n")
            }
            out.push_str("<tr>");
            cell_open = cell(&mut out, book, row, 0);
        } else if html {
            let align = alignment(para.align);
            let br = match para.before {
                Break::Page => "page",
                Break::Column => "column",
                _ => "auto",
            };
            write!(out,"<p style=\"text-align:{align};line-height:{};margin-inline-start:{}mm;text-indent:{}mm;margin-block-end:{}mm;break-before:{br}\">",para.line_height(),u16::from(para.indent)*5,f32::from(para.first)/100.,f32::from(para.after)/100.).unwrap();
        }
        drawing(&mut out, &para.shapes);
        if para.list != List::Number {
            seq = 0
        }
        match para.list {
            List::Bullet => out.push_str(if md { "- " } else { "• " }),
            List::Number => {
                seq += 1;
                write!(out, "{seq}. ").unwrap()
            }
            _ => {}
        }
        let mut last = 0;
        let mut col = 0;
        for (i, ch) in line
            .char_indices()
            .filter(|(_, c)| *c == '\u{fffc}' || table && *c == '\t')
        {
            content(book, pos + last, pos + i, &mut out, md);
            if ch == '\t' {
                if cell_open {
                    out.push_str("</td>");
                }
                col += 1;
                cell_open = cell(&mut out, book, row, col);
            } else if let Some(pic) = &para.picture {
                write!(
                    out,
                    "<img alt=\"\" width=\"{}\" src=\"data:{};base64,",
                    pic.display_width, pic.mime
                )
                .unwrap();
                STANDARD.encode_string(&pic.bytes, &mut out);
                out.push_str("\">");
            }
            last = i + ch.len_utf8();
        }
        content(book, pos + last, pos + line.len(), &mut out, md);
        if table {
            if cell_open {
                out.push_str("</td>");
            }
            out.push_str("</tr>\n");
            if book
                .paragraphs
                .get(row + 1)
                .is_none_or(|p| p.table != para.table)
            {
                out.push_str("</table>\n\n")
            }
        } else if html {
            out.push_str("</p>\n")
        } else {
            out.push_str(if para.list == List::None {
                "\n\n"
            } else {
                "\n"
            })
        }
        pos += line.len() + 1;
        if out.len() > 48 * 1024 * 1024 {
            return Err(Problem::TooComplex);
        }
    }
    if !book.notes.is_empty() {
        out.push_str("<hr>\n");
        for (i, note) in book.notes.iter().enumerate() {
            write!(out, "<p id=\"note{}\">", i + 1).unwrap();
            escape(&mut out, &book.text[note.base.clone()], false);
            out.push(' ');
            escape(&mut out, &note.text, false);
            out.push_str("</p>\n");
        }
    }
    if html {
        out.push_str("</body>")
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn export_objects_spacing_and_cell_rules() {
        let mut b = Book::new("表\nA\u{2028}B\tC");
        b.paragraphs[0].shapes.push(crate::book::TEST_SHAPE);
        b.paragraphs[0].pitch = Some(1000);
        b.paragraphs[1].table = 1;
        b.paragraphs[1].rules = vec![CellRule {
            edges: 13,
            dashed: true,
            ..Default::default()
        }];
        b.runs[0].style.tracking = 630;
        let h = export(&b, true).unwrap();
        for item in [
            "<ellipse",
            "line-height:10mm",
            "letter-spacing:6.3pt",
            "A<br>B",
            "border-inline-end:none",
            "dashed",
        ] {
            assert!(h.contains(item), "{item}");
        }
    }
    #[test]
    fn merged_table_omits_covered_slots_in_both_exports() {
        let mut b = Book::new("A\t\tB\n\t\tC");
        for p in &mut b.paragraphs {
            p.table = 1;
        }
        b.paragraphs[0].merges.push(CellMerge {
            col: 0,
            cols: 2,
            rows: 2,
        });
        for html in [false, true] {
            let out = export(&b, html).unwrap();
            assert!(out.contains(r#"<td colspan="2" rowspan="2""#));
            assert_eq!(out.matches("<td ").count(), 3);
            assert_eq!(out.matches("</td>").count(), 3);
            assert!(out.contains(">C</span></td></tr>"));
        }
    }

    #[test]
    fn export_edited_annotations_tables_and_untrusted_text() {
        let mut b = Book::new("東京*1\nA\t<script>\nB\t&");
        b.setup.vertical = true;
        b.ruby.push(Ruby {
            base: 0..6,
            reading: "とうきょう".into(),
            below: false,
        });
        b.notes.push(Footnote {
            base: 6..8,
            text: "a & b".into(),
        });
        b.paragraphs[1].table = 3;
        b.paragraphs[2].table = 3;
        b.format(3..6, Format::Bold).unwrap();
        b.format(0..6, Format::Ink(0x8a3344)).unwrap();
        for html in [true, false] {
            let out = export(&b, html).unwrap();
            assert!(out.contains("<rt>とうきょう</rt>"));
            assert!(out.contains(r##"<ruby style="color:#8a3344">"##));
            assert!(out.contains("a &amp; b"));
            assert_eq!(out.matches("<tr>").count(), 2);
            assert!(out.contains("&lt;script&gt;") && !out.contains("<script>"));
            assert!(if html {
                out.contains("vertical-rl")
            } else {
                out.contains("**京**")
            });
        }
    }
}
