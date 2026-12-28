use super::{MAX_XML, MIME};
use crate::{
    book::*,
    document::MAX_FILE,
    locale::{Problem, Result},
    structure::cells,
};
use std::{
    fmt::Write,
    io::{Cursor, Write as IoWrite},
    ops::Range,
};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

const NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" office:version="1.3""#;
const HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8"?>"#;

fn paper_layout(setup: Setup, name: &str) -> String {
    let (w, h) = setup.dimensions_mm();
    let orientation = if setup.landscape {
        "landscape"
    } else {
        "portrait"
    };
    let direction = if setup.vertical {
        r#" style:writing-mode="tb-rl""#
    } else {
        ""
    };
    let margins = if let Some(m) = setup.margins {
        let [left, right, top, bottom] = m.map(|v| f32::from(v) / 100.);
        format!(
            r#"fo:margin-left="{left:.2}mm" fo:margin-right="{right:.2}mm" fo:margin-top="{top:.2}mm" fo:margin-bottom="{bottom:.2}mm""#
        )
    } else {
        format!(r#"fo:margin="{}mm""#, setup.margin)
    };
    format!(
        r#"<style:page-layout style:name="{name}"><style:page-layout-properties fo:page-width="{w}mm" fo:page-height="{h}mm" {margins} style:print-orientation="{orientation}"{direction}><style:columns fo:column-count="{}" fo:column-gap="6mm"/></style:page-layout-properties></style:page-layout>"#,
        setup.columns
    )
}
fn styles(book: &Book) -> Result<String> {
    let setup = book.setup;
    let sizes: std::collections::BTreeSet<_> =
        book.paragraphs.iter().filter_map(|p| p.paper).collect();
    if sizes.len() > 1024 {
        return Err(Problem::TooComplex);
    }
    let mut out =
        format!(r#"{HEAD}<office:document-styles {NS}><office:styles/><office:automatic-styles>"#);
    out.push_str(&paper_layout(setup, "PL"));
    for &[w, h] in &sizes {
        let mut v = setup;
        v.set_size(w.into(), h.into());
        out.push_str(&paper_layout(v, &format!("PL{w}_{h}")));
    }
    out.push_str(r#"</office:automatic-styles><office:master-styles><style:master-page style:name="Standard" style:page-layout-name="PL">"#);
    let mut s = String::new();
    for (role, main, even) in [
        ("header", &book.header, &book.even_header),
        ("footer", &book.footer, &book.even_footer),
    ] {
        let numbered = role == "footer" && setup.numbers;
        if !main.is_empty() || numbered || setup.facing {
            for (suffix, body) in [("", main), ("-left", even)] {
                if !suffix.is_empty() && !setup.facing {
                    continue;
                }
                write!(s, "<style:{role}{suffix}><text:p>").unwrap();
                encoded_text(&mut s, body);
                if numbered {
                    if !body.is_empty() {
                        s.push_str("<text:tab/>");
                    }
                    s.push_str("<text:page-number>1</text:page-number>");
                }
                write!(s, "</text:p></style:{role}{suffix}>").unwrap();
            }
        }
        if setup.hide_first {
            write!(s, "<style:{role}-first><text:p/></style:{role}-first>").unwrap();
        }
    }
    out.push_str(&s);
    out.push_str("</style:master-page>");
    for [w, h] in sizes {
        write!(out,r#"<style:master-page style:name="Paper{w}_{h}" style:page-layout-name="PL{w}_{h}">{s}</style:master-page>"#).unwrap();
        if out.len() > MAX_XML {
            return Err(Problem::TooComplex);
        }
    }
    out.push_str("</office:master-styles></office:document-styles>");
    Ok(out)
}

fn text_style(out: &mut String, index: usize, style: Style) {
    let size = style.points();
    let face = quick_xml::escape::escape(style.family.name());
    let color = style.color;
    write!(out,r##"<style:style style:name="T{index}" style:family="text"><style:text-properties style:font-name="{face}" style:font-name-asian="{face}" fo:font-size="{size}pt" style:font-size-asian="{size}pt" fo:color="#{color:06x}""##).unwrap();
    if style.tracking != 0 {
        write!(
            out,
            r#" fo:letter-spacing="{}pt""#,
            f32::from(style.tracking) / 100.
        )
        .unwrap();
    }
    if style.emphasis {
        out.push_str(r#" style:text-emphasize="dot above""#);
    }
    match style.script {
        Script::Super => out.push_str(r#" style:text-position="super 65%""#),
        Script::Sub => out.push_str(r#" style:text-position="sub 65%""#),
        Script::Normal => {}
    }
    match style.combine {
        Combine::Letters => out.push_str(r#" style:text-combine="letters""#),
        Combine::Lines => out.push_str(r#" style:text-combine="lines""#),
        Combine::None => {}
    }
    if style.bold {
        out.push_str(r#" fo:font-weight="bold" style:font-weight-asian="bold""#);
    }
    if style.italic {
        out.push_str(r#" fo:font-style="italic" style:font-style-asian="italic""#);
    }
    if style.underline {
        out.push_str(r#" style:text-underline-style="solid" style:text-underline-width="auto""#);
    }
    if style.strike {
        out.push_str(r#" style:text-line-through-style="solid""#);
    }
    if let Some(c) = style.fill {
        write!(out, r##" fo:background-color="#{c:06x}""##).unwrap();
    }
    out.push_str("/></style:style>");
}

fn paragraph_style(out: &mut String, index: usize, p: &Para, mixed: bool, col: usize) {
    let id = para_style_name(p, index, col);
    let master = if mixed && p.before == Break::Page {
        let name = p
            .paper
            .map_or_else(|| "Standard".to_string(), |[w, h]| format!("Paper{w}_{h}"));
        format!(r#" style:master-page-name="{name}""#)
    } else {
        String::new()
    };
    let align = match p.alignment(col) {
        Align::Left => "start",
        Align::Right => "end",
        Align::Center => "center",
        Align::Justify | Align::Distribute => "justify",
    };
    write!(out,r#"<style:style style:name="{id}" style:family="paragraph"{master}><style:paragraph-properties fo:text-align="{align}" fo:line-height="{}" fo:margin-left="{}mm""#,p.line_height(),p.indent*5).unwrap();
    if p.first != 0 {
        write!(out, r#" fo:text-indent="{}mm""#, f32::from(p.first) / 100.).unwrap();
    }
    if p.after != 0 {
        write!(
            out,
            r#" fo:margin-bottom="{}mm""#,
            f32::from(p.after) / 100.
        )
        .unwrap();
    }
    if p.alignment(col) == Align::Distribute {
        out.push_str(r#" style:justify-single-word="true" fo:text-align-last="justify""#);
    }
    match p.before {
        Break::Page => out.push_str(r#" fo:break-before="page""#),
        Break::Column => out.push_str(r#" fo:break-before="column""#),
        Break::None => {}
    }
    out.push_str("/></style:style>");
}

fn encoded_text(out: &mut String, s: &str) {
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\t' => out.push_str("<text:tab/>"),
            '\u{2028}' => out.push_str("<text:line-break/>"),
            ' ' => {
                let mut spaces = 1;
                while it.next_if_eq(&' ').is_some() {
                    spaces += 1;
                }
                write!(out, r#"<text:s text:c="{spaces}"/>"#).unwrap()
            }
            _ => out.push(c),
        }
    }
}

fn image_path(i: usize, p: &Picture) -> String {
    let extension = if p.mime == "image/png" { "png" } else { "jpg" };
    format!("Pictures/figure{i}.{extension}")
}

fn para_style_name(p: &Para, row: usize, col: usize) -> String {
    if p.alignment(col) == p.align {
        format!("P{row}")
    } else {
        format!("P{row}_{col}")
    }
}
fn paragraph(out: &mut String, b: &Book, row: usize, range: Range<usize>, col: usize) {
    let id = para_style_name(&b.paragraphs[row], row, col);
    write!(out, r#"<text:p text:style-name="{id}">"#).unwrap();
    for (i, s) in b.paragraphs[row].shapes.iter().enumerate() {
        let [x, y, w, h] = s.rect.map(|v| f32::from(v) / 100.);
        let attrs = format!(
            r#"draw:style-name="S{row}_{i}" draw:z-index="{i}" text:anchor-type="paragraph""#
        );
        match s.kind {
            Primitive::Rectangle | Primitive::Ellipse => {
                let kind = if s.kind == Primitive::Rectangle {
                    "rect"
                } else {
                    "ellipse"
                };
                write!(out,r#"<draw:{kind} {attrs} svg:x="{x:.2}mm" svg:y="{y:.2}mm" svg:width="{w:.2}mm" svg:height="{h:.2}mm"/>"#).unwrap()
            }
            Primitive::Rising | Primitive::Falling => {
                let (a, z) = if s.kind == Primitive::Rising {
                    (y + h, y)
                } else {
                    (y, y + h)
                };
                write!(out,r#"<draw:line {attrs} svg:x1="{x:.2}mm" svg:y1="{a:.2}mm" svg:x2="{:.2}mm" svg:y2="{z:.2}mm"/>"#,x+w).unwrap()
            }
        }
    }
    let img = b.paragraphs[row].picture.as_ref();
    let mut i = b.runs.partition_point(|r| r.at <= range.start) - 1;
    let mut ruby = b.readings(range.clone()).iter().peekable();
    let mut field_index = b.references.partition_point(|r| r.base.end <= range.start);
    let mut note_index = b.notes.partition_point(|n| n.base.end <= range.start);
    let mut start = range.start;
    while start < range.end {
        let mut end = range.end.min(b.runs.get(i + 1).map_or(range.end, |r| r.at));
        if let Some(field) = b.references.get(field_index) {
            if field.base.start == start {
                match &field.kind {
                    StoredField::Link(url) => write!(
                        out,
                        r#"<text:a xlink:type="simple" xlink:href="{}">"#,
                        quick_xml::escape::escape(url.as_str())
                    )
                    .unwrap(),
                    kind => {
                        // ODF number/date fields contain character data only.
                        let tag = if *kind == StoredField::Page {
                            "page-number"
                        } else {
                            "print-date"
                        };
                        let label = quick_xml::escape::escape(&b.text[field.base.clone()]);
                        write!(out,r#"<text:span text:style-name="T{i}"><text:{tag} text:fixed="true">{label}</text:{tag}></text:span>"#).unwrap();
                        start = field.base.end;
                        i = b.runs.partition_point(|r| r.at <= start) - 1;
                        field_index += 1;
                        continue;
                    }
                }
            }
            end = end.min(if field.base.start > start {
                field.base.start
            } else {
                field.base.end
            });
        }
        if let Some(note) = b.notes.get(note_index) {
            if note.base.start == start {
                let marker = quick_xml::escape::escape(&b.text[note.base.clone()]);
                write!(out,r#"<text:span text:style-name="T{i}"><text:note text:id="note{note_index}" text:note-class="footnote"><text:note-citation text:label="{marker}">{marker}</text:note-citation><text:note-body><text:p>"#).unwrap();
                encoded_text(out, &note.text);
                out.push_str("</text:p></text:note-body></text:note></text:span>");
                start = note.base.end;
                i = b.runs.partition_point(|r| r.at <= start) - 1;
                note_index += 1;
                continue;
            }
            if note.base.start > start {
                end = end.min(note.base.start);
            }
        }
        if let Some(r) = ruby.peek() {
            if start == r.base.start {
                out.push_str(if r.below {
                    r#"<text:ruby text:style-name="Below"><text:ruby-base>"#
                } else {
                    "<text:ruby><text:ruby-base>"
                });
            }
            end = end.min(if start < r.base.start {
                r.base.start
            } else {
                r.base.end
            });
        }
        write!(out, r#"<text:span text:style-name="T{i}">"#).unwrap();
        let slice = &b.text[start..end];
        if let Some(pic) = img.filter(|_| slice.contains('\u{fffc}')) {
            let (before, after) = slice.split_once('\u{fffc}').unwrap();
            encoded_text(out, before);
            let (width, height) = pic.paper_size(b.setup_at(row), b.paragraphs[row].indent);
            let (w, h) = (width * 25.4 / 96., height * 25.4 / 96.);
            let path = image_path(row, pic);
            let mut anchor = String::from("text:anchor-type=\"as-char\"");
            if pic.frame.placement.floating() {
                let [x, y] = pic.frame.offset.map(|n| f32::from(n) / 100.);
                anchor =
                    format!(r#"text:anchor-type="paragraph" svg:x="{x:.2}mm" svg:y="{y:.2}mm""#);
            }
            write!(out,r#"<draw:frame draw:name="Picture{row}" draw:style-name="G{row}" {anchor} svg:width="{w:.3}mm" svg:height="{h:.3}mm"><draw:image xlink:href="{path}" xlink:type="simple" xlink:show="embed" xlink:actuate="onLoad"/></draw:frame>"#).unwrap();
            encoded_text(out, after);
        } else {
            encoded_text(out, slice);
        }
        out.push_str("</text:span>");
        if b.references
            .get(field_index)
            .is_some_and(|r| end == r.base.end)
        {
            out.push_str("</text:a>");
            field_index += 1;
        }
        if let Some(r) = ruby.next_if(|r| end == r.base.end) {
            write!(
                out,
                r#"</text:ruby-base><text:ruby-text text:style-name="RubyInk{:06x}">{}</text:ruby-text></text:ruby>"#,
                b.ruby_color(r),
                quick_xml::escape::escape(r.reading.as_str())
            )
            .unwrap();
        }
        if b.runs.get(i + 1).is_some_and(|r| r.at == end) {
            i += 1;
        }
        start = end;
    }
    out.push_str("</text:p>");
}

fn content(book: &Book) -> Result<String> {
    let mut out = format!("{HEAD}<office:document-content {NS}><office:font-face-decls>");
    let names: std::collections::BTreeSet<_> = book
        .runs
        .iter()
        .map(|run| run.style.family.name())
        .collect();
    for family in names {
        let name = quick_xml::escape::escape(family);
        write!(
            out,
            r#"<style:font-face style:name="{name}" svg:font-family="'{name}'"/>"#
        )
        .unwrap();
    }
    out.push_str(r##"</office:font-face-decls><office:automatic-styles><style:style style:family="table-cell" style:name="Cell"><style:table-cell-properties fo:border="0.6pt solid #99a8a5" fo:padding="1.6mm"/></style:style><text:list-style style:name="Bullet"><text:list-level-style-bullet text:level="1" text:bullet-char="•"/></text:list-style><text:list-style style:name="Number"><text:list-level-style-number text:level="1" style:num-format="1" style:num-suffix="."/></text:list-style>"##);
    let ruby_colors = book
        .ruby
        .iter()
        .map(|r| book.ruby_color(r))
        .collect::<std::collections::BTreeSet<_>>();
    for color in ruby_colors {
        write!(out, r##"<style:style style:name="RubyInk{color:06x}" style:family="text"><style:text-properties fo:color="#{color:06x}"/></style:style>"##).unwrap();
    }
    if book.ruby.iter().any(|r| r.below) {
        out.push_str(r#"<style:style style:name="Below" style:family="ruby"><style:ruby-properties style:ruby-position="below"/></style:style>"#);
    }
    for (i, r) in book.runs.iter().enumerate() {
        text_style(&mut out, i, r.style);
        if out.len() > MAX_XML {
            return Err(Problem::TooComplex);
        }
    }
    let mixed = book.paragraphs.iter().any(|p| p.paper.is_some());
    for (i, p) in book.paragraphs.iter().enumerate() {
        paragraph_style(&mut out, i, p, mixed, 0);
        for col in 1..p.cell_alignments.len() {
            if p.alignment(col) != p.align {
                paragraph_style(&mut out, i, p, mixed, col)
            }
        }
        if p.table != 0 && p.row_height > 0 {
            write!(out,r#"<style:style style:name="R{i}" style:family="table-row"><style:table-row-properties style:min-row-height="{:.2}mm"/></style:style>"#,f32::from(p.row_height)/100.).unwrap();
        }
        for (col, rule) in p.rules.iter().enumerate().filter(|_| p.table != 0) {
            write!(out,r#"<style:style style:name="C{i}_{col}" style:family="table-cell"><style:table-cell-properties fo:padding="1.6mm""#).unwrap();
            let kind = if rule.dashed { "dashed" } else { "solid" };
            let stroke = format!(
                "{:.2}mm {kind} #{:06x}",
                f32::from(rule.weight) / 100.,
                rule.color
            );
            for (k, edge) in ["top", "right", "bottom", "left"].iter().enumerate() {
                write!(
                    out,
                    r#" fo:border-{edge}="{}""#,
                    if rule.edges & (1 << k) != 0 && rule.weight > 0 {
                        stroke.as_str()
                    } else {
                        "none"
                    }
                )
                .unwrap();
            }
            out.push_str("/></style:style>");
        }
        for (j, s) in p.shapes.iter().enumerate() {
            write!(out,r##"<style:style style:name="S{i}_{j}" style:family="graphic"><style:graphic-properties style:wrap="run-through" style:run-through="foreground" style:horizontal-pos="from-left" style:horizontal-rel="paragraph" style:vertical-pos="from-top" style:vertical-rel="paragraph" draw:stroke="solid" svg:stroke-width="{:.2}mm" svg:stroke-color="#{:06x}""##,f32::from(s.weight)/100.,s.line).unwrap();
            if let Some(rgb) = s.fill {
                write!(out, r##" draw:fill="solid" draw:fill-color="#{rgb:06x}""##).unwrap()
            } else {
                out.push_str(r#" draw:fill="none""#)
            }
            out.push_str("/></style:style>");
        }
        if let Some(image) = &p.picture {
            let gap = f32::from(image.frame.gap) / 100.;
            let wrap = match image.frame.placement {
                Placement::Block => "none",
                Placement::Inline => "dynamic",
                Placement::Wrap => "parallel",
                Placement::Front => "run-through",
            };
            write!(out,r#"<style:style style:name="G{i}" style:family="graphic"><style:graphic-properties style:wrap="{wrap}" fo:margin="{gap:.2}mm""#).unwrap();
            if image.frame.placement.floating() {
                out.push_str(r#" style:horizontal-pos="from-left" style:horizontal-rel="paragraph" style:vertical-pos="from-top" style:vertical-rel="paragraph""#);
                if image.frame.placement == Placement::Front {
                    out.push_str(r#" style:run-through="foreground""#)
                }
            }
            out.push_str("/></style:style>");
        }
    }
    out.push_str("</office:automatic-styles><office:body><office:text>");
    let mut start = 0;
    let mut list = List::None;
    let mut table = 0;
    let lines = book.text.split('\n').collect::<Vec<_>>();
    for (i, (p, line)) in book.paragraphs.iter().zip(&lines).enumerate() {
        if out.len() > MAX_XML {
            return Err(Problem::TooComplex);
        }
        if table != 0 && table != p.table {
            out.push_str("</table:table>");
            table = 0;
        }
        let item = if p.table == 0 { p.list } else { List::None };
        if item != list {
            if list != List::None {
                out.push_str("</text:list>");
            }
            if item != List::None {
                let style = if item == List::Bullet {
                    "Bullet"
                } else {
                    "Number"
                };
                write!(out, r#"<text:list text:style-name="{style}">"#).unwrap();
            }
            list = item;
        }
        if p.table != 0 {
            if table == 0 {
                table = p.table;
                let columns = book.paragraphs[i..]
                    .iter()
                    .take_while(|q| q.table == table)
                    .zip(&lines[i..])
                    .map(|(_, l)| l.matches('\t').count() + 1)
                    .max()
                    .unwrap_or(1);
                write!(out,r#"<table:table table:name="Table{i}"><table:table-column table:number-columns-repeated="{columns}"/>"#).unwrap();
            }
            if p.row_height > 0 {
                write!(out, r#"<table:table-row table:style-name="R{i}">"#).unwrap()
            } else {
                out.push_str("<table:table-row>")
            }
            for (col, r) in cells(line, start).into_iter().enumerate() {
                let style = if col < p.rules.len() {
                    format!("C{i}_{col}")
                } else {
                    "Cell".to_owned()
                };
                if book.covered(i, col) {
                    write!(
                        out,
                        r#"<table:covered-table-cell table:style-name="{style}"/>"#
                    )
                    .unwrap();
                    continue;
                }
                write!(
                    out,
                    r#"<table:table-cell table:style-name="{style}" office:value-type="string""#
                )
                .unwrap();
                if let Some((_, m)) = book.merge_at(i, col) {
                    write!(
                        out,
                        r#" table:number-columns-spanned="{}" table:number-rows-spanned="{}""#,
                        m.cols, m.rows
                    )
                    .unwrap();
                }
                out.push('>');
                paragraph(&mut out, book, i, r, col);
                out.push_str("</table:table-cell>");
            }
            out.push_str("</table:table-row>");
        } else {
            if list != List::None {
                out.push_str("<text:list-item>");
            }
            paragraph(&mut out, book, i, start..start + line.len(), 0);
            if list != List::None {
                out.push_str("</text:list-item>");
            }
        }
        start += line.len() + 1;
    }
    if table != 0 {
        out.push_str("</table:table>");
    }
    if list != List::None {
        out.push_str("</text:list>");
    }
    out.push_str("</office:text></office:body></office:document-content>");
    if out.len() > MAX_XML {
        return Err(Problem::TooComplex);
    }
    Ok(out)
}

// ODF gives the paragraph and cell separators structure, not character runs.
// Assign their implicit style before numbering automatic styles so exporting,
// opening and exporting again produces the same package.
fn canonical(book: &Book) -> Book {
    let mut out = book.clone();
    out.runs.clear();
    let mut run = 0;
    let mut row = 0;
    for (at, c) in book.text.char_indices() {
        if book.runs.get(run + 1).is_some_and(|r| r.at == at) {
            run += 1;
        }
        let structural = c == '\n' || c == '\t' && book.paragraphs[row].table != 0;
        let style = if structural {
            Style::default()
        } else {
            book.runs[run].style
        };
        if out.runs.last().is_none_or(|r| r.style != style) {
            out.runs.push(Run { at, style });
        }
        if c == '\n' {
            row += 1;
        }
    }
    if out.runs.is_empty() {
        out.runs.push(Run {
            at: 0,
            style: Style::default(),
        });
    }
    out
}

pub fn encode(book: &Book) -> Result<Vec<u8>> {
    book.validate()?;
    // Five package members plus one per picture. Keep the classic ZIP
    // directory bound consistent with the reader.
    if book
        .paragraphs
        .iter()
        .filter(|p| p.picture.is_some())
        .count()
        > u16::MAX as usize - 5
    {
        return Err(Problem::TooComplex);
    }
    let book = &canonical(book);
    book.validate()?;
    let mut archive = ZipWriter::new(Cursor::new(Vec::<u8>::new()));
    let mut add = |name: &str, bytes: &[u8], compress: bool| -> Result<()> {
        let method = if compress {
            CompressionMethod::Deflated
        } else {
            CompressionMethod::Stored
        };
        let options = SimpleFileOptions::default().compression_method(method);
        archive
            .start_file(name, options)
            .map_err(|_| Problem::Write)?;
        archive.write_all(bytes).map_err(|_| Problem::Write)
    };
    add("mimetype", MIME.as_bytes(), false)?;
    let mut manifest = format!(
        r#"{HEAD}<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.3"><manifest:file-entry manifest:full-path="/" manifest:version="1.3" manifest:media-type="{MIME}"/>"#
    );
    let meta = format!(
        r#"{HEAD}<office:document-meta {NS} xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0"><office:meta><meta:generator>Nihime/{}</meta:generator></office:meta></office:document-meta>"#,
        env!("CARGO_PKG_VERSION")
    );
    for (name, xml) in [
        ("content.xml", content(book)?),
        ("styles.xml", styles(book)?),
        ("meta.xml", meta),
    ] {
        add(name, xml.as_bytes(), true)?;
        write!(
            manifest,
            r#"<manifest:file-entry manifest:full-path="{name}" manifest:media-type="text/xml"/>"#
        )
        .unwrap();
    }
    for (i, p) in book.paragraphs.iter().enumerate() {
        if let Some(pic) = &p.picture {
            let path = image_path(i, pic);
            add(&path, &pic.bytes, false)?;
            write!(
                manifest,
                r#"<manifest:file-entry manifest:full-path="{path}" manifest:media-type="{}"/>"#,
                pic.mime
            )
            .unwrap();
        }
    }
    manifest.push_str("</manifest:manifest>");
    add("META-INF/manifest.xml", manifest.as_bytes(), true)?;
    let result = archive.finish().map_err(|_| Problem::Write)?.into_inner();
    if result.len() > MAX_FILE {
        return Err(Problem::FileSize);
    }
    Ok(result)
}
