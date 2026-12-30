//! One display list for the editable page, print preview and vector PDF.
use crate::projection::{PageInk, running_text};
use crate::{
    book::{Book, Combine, Family, Primitive, Script, Shape, Style},
    layout::{Layout, Line, Sheet, pixels, sideways},
    locale::{Problem, Result},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use iced::widget::image::Handle;
use resvg::{
    tiny_skia::{Color, Pixmap, Transform},
    usvg,
};
use rjtd_model::DocumentCore;
use std::fmt::Write as _;

mod vertical;
use vertical::{emphasis, split_note, vertical_line, vertical_reading};

fn options() -> usvg::Options<'static> {
    let mut opts = usvg::Options {
        font_family: Family::Sans.name().into(),
        languages: vec!["ja".into(), "ko".into(), "en".into()],
        fontdb: crate::fonts::database(),
        ..Default::default()
    };
    opts.font_resolver.select_font = Box::new(|font, _| {
        let find = |name: &str| Family::named(name).map(Family::id);
        font.families()
            .iter()
            .find_map(|family| match family {
                usvg::FontFamily::Named(name) => find(name),
                usvg::FontFamily::Serif => find(Family::Serif.name()),
                _ => None,
            })
            .or_else(|| find(Family::Sans.name()))
    });
    // Never resolve document-supplied external files or URLs.
    opts.image_href_resolver.resolve_string = Box::new(|_, _| None);
    opts
}

pub struct Page {
    pub handle: Handle,
    pub width: f32,
    pub height: f32,
}
impl Page {
    pub fn png(&self) -> Result<Vec<u8>> {
        let Handle::Rgba {
            width,
            height,
            pixels,
            ..
        } = &self.handle
        else {
            return Err(Problem::Image);
        };
        let size = resvg::tiny_skia::IntSize::from_wh(*width, *height).ok_or(Problem::Page)?;
        let pixmap = Pixmap::from_vec(pixels.to_vec(), size).ok_or(Problem::Page)?;
        pixmap.encode_png().map_err(|_| Problem::Image)
    }
}

#[derive(Clone, Copy)]
pub enum Source<'a> {
    Draft(&'a Book, &'a Layout),
    Measured(&'a Book, &'a Layout, &'a DocumentCore),
    Original(&'a DocumentCore),
}
impl Source<'_> {
    pub fn count(self) -> usize {
        match self {
            Self::Draft(_, layout) | Self::Measured(_, layout, _) => layout.pages.len(),
            Self::Original(doc) => doc.page_count() as usize,
        }
    }
    fn tree(self, index: usize, printing: bool) -> Result<usvg::Tree> {
        self.display_tree(index, printing, false)
    }
    fn display_tree(self, index: usize, printing: bool, marks: bool) -> Result<usvg::Tree> {
        if index >= self.count() {
            return Err(Problem::Page);
        }
        let svg = match self {
            Self::Draft(book, layout) => {
                sheet_svg(book, layout, index, printing, marks, &PageInk::default())?
            }
            Self::Measured(book, layout, doc) => {
                // Edits can create extra sheets beyond the source artwork.
                let ink = if index < doc.page_count() as usize {
                    crate::projection::page_ink(doc, index, book)?
                } else {
                    PageInk::default()
                };
                sheet_svg(book, layout, index, printing, marks, &ink)?
            }
            Self::Original(doc) => doc
                .render_page_svg(index as u32)
                .map_err(|_| Problem::Page)?,
        };
        if svg.len() > 32 * 1024 * 1024 {
            return Err(Problem::TooComplex);
        }
        let tree = usvg::Tree::from_str(&svg, &options()).map_err(|_| Problem::Page)?;
        let ratio = tree.size().width() / tree.size().height();
        if !(0.1..=10.).contains(&ratio) {
            return Err(Problem::Page);
        }
        Ok(tree)
    }
    /// Serialize the same resolved, offline display tree as the preview. An
    /// exported page must not retain external resources or require our fonts.
    pub fn svg(self, index: usize) -> Result<Vec<u8>> {
        let tree = self.tree(index, false)?;
        let svg = tree.to_string(&usvg::WriteOptions {
            preserve_text: false,
            coordinates_precision: 3,
            indent: usvg::Indent::None,
            ..Default::default()
        });
        if svg.len() > 64 * 1024 * 1024 {
            return Err(Problem::TooComplex);
        }
        Ok(svg.into_bytes())
    }
    pub fn raster(self, index: usize, side: u32) -> Result<Page> {
        self.screen(index, side, false)
    }
    pub fn screen(self, index: usize, side: u32, marks: bool) -> Result<Page> {
        let tree = self.display_tree(index, false, marks)?;
        let (width, height) = (tree.size().width(), tree.size().height());
        let scale = side.clamp(256, 2400) as f32 / width.max(height);
        let mut pixels = Pixmap::new(
            (width * scale).round() as u32,
            (height * scale).round() as u32,
        )
        .ok_or(Problem::Page)?;
        pixels.fill(Color::WHITE);
        resvg::render(
            &tree,
            Transform::from_scale(scale, scale),
            &mut pixels.as_mut(),
        );
        Ok(Page {
            handle: Handle::from_rgba(pixels.width(), pixels.height(), pixels.take()),
            width,
            height,
        })
    }
    /// Print independently of the browser's PDF plug-in. Convert text to
    /// outlines once and isolate each page in a non-interactive image.
    pub fn print_html(self) -> Result<String> {
        if !crate::layout::pages_fit(self.count()) {
            return Err(Problem::TooComplex);
        }
        let mut out = String::from(
            r#"<!doctype html><meta charset="utf-8"><title>Nihime</title><style>html,body{padding:0;margin:0}img{display:block;width:100%;height:auto;break-inside:avoid;break-after:page}img:last-of-type{break-after:auto}@page{margin:0}</style>"#,
        );
        for n in 0..self.count() {
            let tree = self.tree(n, false)?;
            let (w, h) = (tree.size().width() * 0.75, tree.size().height() * 0.75);
            let artwork = tree.to_string(&usvg::WriteOptions {
                preserve_text: false,
                coordinates_precision: 2,
                indent: usvg::Indent::None,
                ..Default::default()
            });
            if out.len() + artwork.len().saturating_mul(4) / 3 > 64 * 1024 * 1024 {
                return Err(Problem::TooComplex);
            }
            write!(out,r#"<style>@page sheet{n}{{size:{w:.2}pt {h:.2}pt;margin:0}}</style><img style="page:sheet{n}" alt="{}" src="data:image/svg+xml;base64,"#,n+1).unwrap();
            STANDARD.encode_string(&artwork, &mut out);
            out.push_str("\">");
        }
        Ok(out)
    }
    pub fn pdf(self) -> Result<Vec<u8>> {
        use pdf_writer::{Content, Name, Pdf, Rect, Ref};
        use std::collections::BTreeMap;
        if !crate::layout::pages_fit(self.count()) {
            return Err(Problem::Pdf);
        }
        let mut pdf = Pdf::new();
        let mut next = Ref::new(1);
        let catalog = next.bump();
        let root = next.bump();
        pdf.catalog(catalog).pages(root);
        let pages = (0..self.count()).map(|_| next.bump()).collect::<Vec<_>>();
        pdf.pages(root)
            .count(pages.len() as i32)
            .kids(pages.iter().copied());
        for (i, page_ref) in pages.into_iter().enumerate() {
            let tree = self.tree(i, true)?;
            let w = tree.size().width() * 0.75;
            let h = tree.size().height() * 0.75;
            let (chunk, form) = svg2pdf::to_chunk(
                &tree,
                svg2pdf::ConversionOptions {
                    embed_text: true,
                    ..Default::default()
                },
            )
            .map_err(|_| Problem::Pdf)?;
            let mut ids = BTreeMap::new();
            let chunk = chunk.renumber(|id| *ids.entry(id).or_insert_with(|| next.bump()));
            pdf.extend(&chunk);
            if pdf.len() > 64 * 1024 * 1024 {
                return Err(Problem::TooComplex);
            }
            let content = next.bump();
            let sheet = Name(b"Sheet");
            {
                let mut page = pdf.page(page_ref);
                page.parent(root)
                    .media_box(Rect::new(0., 0., w, h))
                    .contents(content);
                page.resources()
                    .x_objects()
                    .pair(sheet, *ids.get(&form).ok_or(Problem::Pdf)?);
            }
            let mut commands = Content::new();
            commands.transform([w, 0., 0., h, 0., 0.]).x_object(sheet);
            pdf.stream(content, &commands.finish());
        }
        Ok(pdf.finish())
    }
}

pub fn draw_shape(out: &mut String, s: &Shape, rect: [f32; 4]) {
    let [x, y, w, h] = rect;
    let fill = s
        .fill
        .map_or_else(|| "none".into(), |rgb| format!("#{rgb:06x}"));
    let pen = f32::from(s.weight) * 96. / 2540.;
    let attrs = format!(
        r##"fill="{fill}" stroke="#{:06x}" stroke-width="{pen:.3}""##,
        s.line
    );
    match s.kind {
        Primitive::Rectangle => write!(
            out,
            r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" {attrs}/>"#
        ),
        Primitive::Ellipse => write!(
            out,
            r#"<ellipse cx="{}" cy="{}" rx="{}" ry="{}" {attrs}/>"#,
            x + w / 2.,
            y + h / 2.,
            w / 2.,
            h / 2.
        ),
        Primitive::Falling | Primitive::Rising => {
            let (y1, y2) = if s.kind == Primitive::Rising {
                (y + h, y)
            } else {
                (y, y + h)
            };
            write!(
                out,
                r#"<line x1="{x}" y1="{y1}" x2="{}" y2="{y2}" {attrs}/>"#,
                x + w
            )
        }
    }
    .unwrap()
}
fn formatting_marks(out: &mut String, book: &Book, layout: &Sheet, line: &Line) {
    let center = line.center();
    for pair in line.stops.windows(2) {
        let value = &book.text[pair[0].byte..pair[1].byte];
        if !matches!(value, " " | "\t" | "　") {
            continue;
        }
        let pos = (pair[0].x + pair[1].x) / 2.;
        let (x, y, _, _) = layout.physical(pos, center, 0., 0.);
        if value == " " {
            write!(
                out,
                r##"<circle cx="{x}" cy="{y}" r="1.3" fill="#5186ab"/>"##
            )
            .unwrap();
        } else {
            let symbol = if value == "　" {
                "□"
            } else if layout.vertical {
                "↓"
            } else {
                "→"
            };
            write!(out,r##"<text x="{x}" y="{}" font-size="11" text-anchor="middle" fill="#5186ab">{symbol}</text>"##,y+4.).unwrap();
        }
    }
    let end = line.end();
    if end == book.text.len() || book.text.as_bytes().get(end) == Some(&b'\n') {
        let (x, y, _, _) = layout.physical(line.x(end) + 6., center, 0., 0.);
        write!(
            out,
            r##"<text x="{x}" y="{}" font-size="12" text-anchor="middle" fill="#5186ab">¶</text>"##,
            y + 4.
        )
        .unwrap();
    }
}
fn sheet_svg(
    book: &Book,
    layout: &Layout,
    index: usize,
    printing: bool,
    marks: bool,
    ink: &PageInk,
) -> Result<String> {
    let sheet = &layout.pages[index];
    let (w, h) = (sheet.width, sheet.height);
    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><rect width="{w}" height="{h}" fill="white"/>"#
    );
    out.push_str(&ink.svg);
    for cell in &sheet.grid {
        let (x, y, w, h) = sheet.physical(cell.x, cell.y, cell.w, cell.h);
        if let Some(rule) = cell.rule {
            // Map the logical edge directions through the same page transform
            // as the cell contents, including a vertical page.
            let mut points = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
            if layout.vertical {
                points.rotate_left(1)
            }
            let dash = if rule.dashed {
                r#" stroke-dasharray="5 3""#
            } else {
                ""
            };
            let weight = f32::from(rule.weight) * 96. / 2540.;
            for i in 0..4 {
                if rule.edges & (1 << i) == 0 {
                    continue;
                }
                let (x1, y1) = points[i];
                let (x2, y2) = points[(i + 1) % 4];
                write!(out,r##"<line x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" stroke="#{:06x}" stroke-width="{weight:.3}"{dash}/>"##,rule.color).unwrap();
            }
        } else {
            let shade = if cell.head { "#eef4f4" } else { "white" };
            write!(out,r##"<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{shade}" stroke="#76908f" stroke-width=".9"/>"##).unwrap();
        }
    }
    let [left, right, top, bottom] = layout.edges;
    let (header, footer, numbers) = running_text(book, index);
    let footer_y = h - bottom * 0.5 + 3.;
    if numbers && !ink.number {
        let (x, align) = if footer.is_empty() {
            (w / 2., "middle")
        } else {
            (w - right, "end")
        };
        write!(out,r##"<text x="{x}" y="{footer_y}" font-size="12" text-anchor="{align}" fill="#455756">{}</text>"##,index+1).unwrap();
    }
    if !ink.header {
        running(&mut out, header, left, top * 0.5 + 4., w - left - right);
    }
    if !ink.footer {
        running(
            &mut out,
            footer,
            left,
            footer_y,
            w - left - right - if book.setup.numbers { 38. } else { 0. },
        );
    }
    for row in &sheet.notes {
        let extent = if layout.vertical {
            h - top - bottom
        } else {
            w - left - right
        };
        let width = (extent - 6. * 96. / 25.4 * (book.setup.columns - 1) as f32)
            / f32::from(book.setup.columns);
        if row.first {
            let (x, y, w, h) = sheet.physical(row.inline, row.block - 5., width.min(127.), 0.8);
            write!(
                out,
                r##"<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="#455756"/>"##
            )
            .unwrap();
        }
        if layout.vertical {
            vertical_reading(
                &mut out,
                &row.text,
                sheet.width - row.block - 8.,
                row.inline,
                (row.text.chars().count() as f32 * 12.).min(width),
                12.,
                LABEL_COLOR,
            );
        } else {
            running(&mut out, &row.text, row.inline, row.block + 12., width);
        }
    }
    // A PDF text object with both stroke and fill is extracted twice by some
    // readers. Flatten just the synthetic bold outline, keeping one text layer.
    let mut outline = printing.then(String::new);
    for line in &sheet.lines {
        write_line(&mut out, &mut outline, book, sheet, line);
        if marks {
            formatting_marks(&mut out, book, sheet, line)
        }
    }
    if let Some(body) = outline.filter(|s| !s.is_empty()) {
        let layer = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}">{body}</svg>"#
        );
        let paths = usvg::Tree::from_str(&layer, &options())
            .map_err(|_| Problem::Pdf)?
            .to_string(&usvg::WriteOptions {
                preserve_text: false,
                ..Default::default()
            });
        out.push_str(&paths);
    }
    for drawing in &sheet.drawings {
        draw_shape(
            &mut out,
            &book.paragraphs[drawing.row].shapes[drawing.index],
            drawing.rect,
        );
    }
    for fig in &sheet.images {
        write!(
            out,
            r#"<image x="{}" y="{}" width="{}" height="{}" xlink:href="data:{};base64,"#,
            fig.x, fig.y, fig.w, fig.h, fig.picture.mime
        )
        .unwrap();
        STANDARD.encode_string(&fig.picture.bytes, &mut out);
        out.push_str("\"/>");
    }
    out.push_str("</svg>");
    Ok(out)
}

const LABEL_COLOR: u32 = 0x455756;

fn running(out: &mut String, label: &str, x: f32, y: f32, available: f32) {
    fitted_label(out, label, x, y, available, None, LABEL_COLOR)
}
fn fitted_label(
    out: &mut String,
    label: &str,
    x: f32,
    y: f32,
    available: f32,
    reading_size: Option<f32>,
    color: u32,
) {
    if label.is_empty() {
        return;
    }
    let width = label
        .chars()
        .map(|c| Family::Sans.for_char(c).advance(c, 1.))
        .sum::<f32>();
    let em = (available / width.max(1.)).min(reading_size.unwrap_or(12.));
    let x = if reading_size.is_some() {
        x + (available - width * em) / 2.
    } else {
        x
    };
    write!(
        out,
        r##"<text x="{x}" y="{y}" xml:space="preserve" font-size="{em}" fill="#{color:06x}">"##
    )
    .unwrap();
    let mut last = None;
    for c in label.chars() {
        let f = Family::Sans.for_char(c);
        if last != Some(f) {
            if last.is_some() {
                out.push_str("</tspan>");
            }
            write!(out, r#"<tspan font-family="{}">"#, f.name()).unwrap();
            last = Some(f);
        }
        out.push_str(&quick_xml::escape::escape(c.to_string()));
    }
    out.push_str("</tspan></text>");
}

fn write_line(
    out: &mut String,
    outline: &mut Option<String>,
    book: &Book,
    layout: &Sheet,
    line: &Line,
) {
    let stops = &line.stops;
    let at = |i: usize| {
        let a = stops[i].byte;
        let slice = &book.text[a..stops[i + 1].byte];
        let c = slice.chars().next().unwrap();
        let mut s = book.display_style(a);
        if let Some(family) = line.source_face {
            s.family = family;
        }
        if line.positioned_script {
            s.script = Script::Normal;
        }
        let context = if c == ' ' && i > 0 {
            book.text[stops[i - 1].byte..a].chars().next().unwrap_or(c)
        } else {
            c
        };
        s.family = s.family.for_char(context);
        (s, c)
    };
    let max_em = stops[..stops.len() - 1]
        .iter()
        .map(|p| line.em(book.style(p.byte)))
        .fold(0.0f32, f32::max);
    let y = if line.source_em.is_some() {
        line.top + max_em
    } else {
        line.center() + max_em * 0.35
    };
    for ruby in book.readings(line.start()..line.end()) {
        let a = ruby.base.start.max(line.start());
        let z = ruby.base.end.min(line.end());
        if a >= z {
            continue;
        }
        let x = line.x(a);
        let width = line.x(z) - x;
        if width <= 0. {
            continue;
        }
        // Only long bases split across rows. Divide their readings once,
        // without repeating the whole annotation on each row.
        let reading = if a == ruby.base.start && z == ruby.base.end {
            &ruby.reading[..]
        } else {
            let total = book.text[ruby.base.clone()].chars().count();
            let length = ruby.reading.chars().count();
            let split = |at| {
                let part = book.text[ruby.base.start..at].chars().count();
                ruby.reading
                    .char_indices()
                    .nth(length * part / total)
                    .map_or(ruby.reading.len(), |(i, _)| i)
            };
            &ruby.reading[split(a)..split(z)]
        };
        let first = stops.partition_point(|s| s.byte < a);
        let last = stops.partition_point(|s| s.byte < z);
        let em = stops[first..last]
            .iter()
            .map(|s| line.em(book.style(s.byte)))
            .fold(0.0f32, f32::max);
        let color = book.ruby_color(ruby);
        let offset = if ruby.below {
            em * 0.78
        } else {
            -em * 0.78 - line.emphasis_space
        };
        if layout.vertical {
            vertical_reading(
                out,
                reading,
                layout.width - line.center() - offset,
                x,
                width,
                em * 0.48,
                color,
            );
        } else {
            fitted_label(
                out,
                reading,
                x,
                line.center() + offset + em * 0.16,
                width,
                Some(em * 0.48),
                color,
            );
        }
    }
    if layout.vertical {
        return vertical_line(out, outline, book, layout, line, max_em);
    }
    if let Some(tag) = &line.bullet {
        write!(out,r##"<text x="{}" y="{y}" text-anchor="end" font-size="{}" fill="#233738">{tag}</text>"##,stops[0].x-8.,max_em.clamp(10.,20.)).unwrap();
    }
    let mut i = 0;
    while i + 1 < stops.len() {
        let (style, c) = at(i);
        if matches!(c, '\t' | '\u{fffc}' | '\u{2028}') {
            i += 1;
            continue;
        }
        let start = i;
        if style.combine == Combine::Lines {
            i += usize::from(stops[i].members.max(1));
            split_note(
                out,
                &book.text[stops[start].byte..stops[i].byte],
                (stops[start].x, line.center()),
                stops[i].x - stops[start].x,
                line.em(style),
                false,
            );
            continue;
        }
        if style.emphasis {
            emphasis(
                out,
                (stops[i].x + stops[i + 1].x) * 0.5,
                line.center() - max_em * 0.62,
                style,
            );
        }
        loop {
            let gap = stops[i + 1].x - stops[i].x;
            let expanded = (gap - style.family.advance(at(i).1, line.em(style))).abs() > 0.05;
            i += 1;
            if expanded || style.emphasis || i + 1 >= stops.len() {
                break;
            }
            let (next, ch) = at(i);
            if next != style || matches!(ch, '\t' | '\u{fffc}' | '\u{2028}') {
                break;
            }
        }
        let text = &book.text[stops[start].byte..stops[i].byte];
        let gap = stops[i].x - stops[start].x;
        let em = line.em(style);
        // A substituted font may be wider than a measured half-width cell.
        // Constrain the glyph, leaving the next caret at its measured origin.
        let scale = if line.source_em.is_some() {
            let natural = text
                .chars()
                .map(|c| style.family.advance(c, em))
                .sum::<f32>();
            if natural > gap + 0.05 && gap > 0. {
                gap / natural
            } else {
                1.
            }
        } else {
            1.
        };
        span(
            out,
            outline,
            text,
            style,
            stops[start].x..stops[i].x,
            (y, em),
            scale,
        );
    }
}
fn span(
    out: &mut String,
    outline: &mut Option<String>,
    text: &str,
    s: Style,
    range: std::ops::Range<f32>,
    (y, em): (f32, f32),
    scale: f32,
) {
    let std::ops::Range { start: x, end } = range;
    let (y, em) = match s.script {
        Script::Normal => (y, em),
        Script::Super => (y - em * 0.38, em * 0.65),
        Script::Sub => (y + em * 0.16, em * 0.65),
    };
    let color = s.color;
    let face = quick_xml::escape::escape(s.family.name());
    if let Some(fill) = s.fill {
        write!(
            out,
            r##"<rect x="{x}" y="{}" width="{}" height="{}" fill="#{fill:06x}"/>"##,
            y - em * 0.92,
            end - x,
            em * 1.16
        )
        .unwrap();
    }
    let start = out.len();
    write!(
        out,
        r#"<text x="{x}" y="{y}" xml:space="preserve" font-family="{face}" font-size="{em}""#
    )
    .unwrap();
    if s.italic || scale != 1. {
        let shear = if s.italic { -0.2 } else { 0. };
        let dx = x * (1. - scale) - shear * y;
        write!(out, r#" transform="matrix({scale} 0 {shear} 1 {dx} 0)""#).unwrap();
    }
    let escaped = quick_xml::escape::escape(text);
    if s.bold {
        let stroke = format!(
            r##" stroke="#{color:06x}" stroke-width="{}" stroke-linejoin="round""##,
            em * 0.034
        );
        if let Some(layer) = outline {
            write!(
                layer,
                r#"{}{stroke} fill="none">{escaped}</text>"#,
                &out[start..]
            )
            .unwrap();
        } else {
            out.push_str(&stroke);
        }
    }
    write!(out, r##" fill="#{color:06x}">{escaped}</text>"##).unwrap();
    for (on, dy) in [(s.strike, -0.33), (s.underline, 0.11)] {
        if on {
            write!(out,r##"<path d="M{x} {}H{end}" fill="none" stroke="#{color:06x}" stroke-width="{}"/>"##,y+dy*em,em*0.06).unwrap();
        }
    }
}
/// Rasterize toolbar drawings at 3x for HiDPI screens.
pub fn shape_preview(items: &[Shape], index: usize) -> Result<Option<Handle>> {
    if items.is_empty() {
        return Ok(None);
    }
    let (mut w, mut h) = (14500.0f32, 6000.0f32);
    for s in items {
        let [x, y, a, b] = s.rect.map(f32::from);
        w = w.max(x + a);
        h = h.max(y + b);
    }
    let scale = (300. / w).min(116. / h);
    let mut xml = String::from(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="320" height="136"><rect width="320" height="136" fill="#ffffff"/>"##,
    );
    for s in items {
        let [x, y, a, b] = s.rect.map(|n| f32::from(n) * scale);
        let weight = (f32::from(s.weight) * scale * 2540. / 96.).round().max(16.) as u16;
        draw_shape(&mut xml, &Shape { weight, ..*s }, [10. + x, 10. + y, a, b])
    }
    if let Some(s) = items.get(index) {
        let [x, y, w, h] = s.rect.map(|n| f32::from(n) * scale);
        write!(xml,r##"<rect x="{}" y="{}" width="{}" height="{}" fill="none" stroke="#1265d8" stroke-dasharray="3 2"/>"##,x+7.,y+7.,w+6.,h+6.).unwrap()
    }
    xml.push_str("</svg>");
    let tree = usvg::Tree::from_str(&xml, &usvg::Options::default()).map_err(|_| Problem::Image)?;
    let mut pixmap = Pixmap::new(640, 272).ok_or(Problem::Image)?;
    resvg::render(&tree, Transform::from_scale(2., 2.), &mut pixmap.as_mut());
    Ok(Some(Handle::from_rgba(640, 272, pixmap.take())))
}

pub fn icon(paths: &str, color: &str, accent: &str) -> Handle {
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" fill="none" color="{accent}" stroke="{color}" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round">{paths}</svg>"#
    );
    let bitmap = icon_bitmap(&svg);
    Handle::from_rgba(bitmap.width(), bitmap.height(), icon_rgba(&bitmap))
}

fn icon_bitmap(svg: &str) -> Pixmap {
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default()).expect("built-in icon");
    let mut pixmap = Pixmap::new(72, 72).unwrap();
    resvg::render(&tree, Transform::from_scale(3.0, 3.0), &mut pixmap.as_mut());
    pixmap
}

fn icon_rgba(pixmap: &Pixmap) -> Vec<u8> {
    pixmap
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect()
}

#[cfg(target_os = "macos")]
pub fn window_mark_png() -> Vec<u8> {
    icon_bitmap(include_str!("../assets/mark.svg"))
        .encode_png()
        .expect("built-in window logo")
}

#[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
pub fn window_icon() -> iced::window::Icon {
    let mark = icon_bitmap(include_str!("../assets/mark.svg"));
    iced::window::icon::from_rgba(icon_rgba(&mark), mark.width(), mark.height())
        .expect("built-in window logo")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{book::*, document::DocumentFile, draft::Draft, structure::TableEdit};

    #[test]
    fn ruby_tracks_the_base_ink_in_both_directions() {
        let mut book = Book::new("東京");
        book.ruby.push(Ruby {
            base: 0..6,
            reading: "とうきょう".into(),
            below: false,
        });
        for vertical in [false, true] {
            book.setup.vertical = vertical;
            for ink in [0xa52243, 0] {
                book.format(0..6, Format::Ink(ink)).unwrap();
                let layout = Layout::new(&book).unwrap();
                for printing in [false, true] {
                    let svg =
                        sheet_svg(&book, &layout, 0, printing, false, &PageInk::default()).unwrap();
                    let label = svg.split("<text ").find(|s| s.contains('と')).unwrap();
                    assert!(label.contains(&format!("fill=\"#{ink:06x}\"")));
                }
            }
        }
    }

    fn ink(page: &Page) {
        let Handle::Rgba { pixels, .. } = &page.handle else {
            panic!("expected RGBA")
        };
        assert!(
            pixels
                .chunks_exact(4)
                .filter(|c| c[0] < 145 && c[3] > 0)
                .count()
                > 100
        );
    }
    fn output(name: &str, data: &[u8]) {
        if let Some(dir) = std::env::var_os("OPENJTD_TEST_OUTPUT") {
            std::fs::write(std::path::Path::new(&dir).join(name), data).unwrap();
        }
    }
    #[test]
    fn mixed_script_table_and_page_break() {
        let mut d = Draft::new("Nihime  서울 日本語\n漢字とひらがな & < >\n");
        let start = d.text().find("日本語").unwrap();
        d.select(start, start + "日本語".len());
        d.set_reading("にほんご").unwrap();
        d.select(0, "Nihime".len());
        for op in [
            Format::Bold,
            Format::Italic,
            Format::Size(24),
            Format::Underline,
            Format::Ink(0x602344),
        ] {
            d.format(op).unwrap();
        }
        d.select(d.text().len(), d.text().len());
        d.insert_table(2, 2).unwrap();
        d.replace("이름").unwrap();
        d.edit_table(TableEdit::Next).unwrap();
        d.replace("住所").unwrap();
        d.select(d.text().len(), d.text().len());
        d.insert_page_break().unwrap();
        d.replace("두 번째 페이지\nPage 2").unwrap();
        let mut b = d.book().clone();
        b.header = "서울 & 東京".into();
        b.footer = "Nihime 편집".into();
        b.setup.numbers = true;
        d.apply(b, d.anchor(), d.focus()).unwrap();
        let layout = Layout::new(d.book()).unwrap();
        let source = Source::Draft(d.book(), &layout);
        assert_eq!(source.count(), 2);
        assert_eq!(layout.pages[0].grid.len(), 4);
        assert_eq!(layout.locate(d.focus()).0, 1);
        let cell = &layout.pages[0].grid[1];
        assert_eq!(
            layout.pages[0].hit(cell.x + 4., cell.y + 10.),
            d.text().find("住所").unwrap()
        );
        assert_eq!(
            layout.pages[0].hit(cell.x + cell.w - 4., cell.y + 10.),
            d.text().find("住所").unwrap() + 6
        );
        assert!(source.raster(2, 900).is_err());
        ink(&source.raster(0, 1150).unwrap());
        let pdf = source.pdf().unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        output("mixed.pdf", &pdf);
    }
    #[test]
    fn flowing_columns_keep_grapheme_boundaries() {
        let mut b = Book::new(&"次の段落で 한글か\u{3099} English text. ".repeat(300));
        b.setup.columns = 2;
        let layout = Layout::new(&b).unwrap();
        assert!(layout.pages.len() >= 2);
        let sheet = &layout.pages[0];
        assert!(sheet.lines.iter().any(|l| l.stops[0].x > layout.width / 2.));
        for line in &sheet.lines {
            for stop in &line.stops {
                assert!(b.text.is_char_boundary(stop.byte));
                assert!(!b.text[stop.byte..].starts_with('\u{3099}'));
                assert_eq!(line.at(stop.x), stop.byte);
            }
        }
    }
    #[test]
    fn image_is_visible_and_deleted_with_its_anchor() {
        let mut pic = Pixmap::new(64, 64).unwrap();
        pic.fill(Color::BLACK);
        let mut d = Draft::new("");
        d.insert_picture(Picture::parse(pic.encode_png().unwrap().into()).unwrap())
            .unwrap();
        let layout = Layout::new(d.book()).unwrap();
        let source = Source::Draft(d.book(), &layout);
        ink(&source.raster(0, 1000).unwrap());
        d.select(0, 0);
        d.replace("x\n").unwrap();
        assert!(d.book().paragraphs[1].picture.is_some());
        d.select(2, 5);
        d.replace("").unwrap();
        assert!(d.book().paragraphs.iter().all(|p| p.picture.is_none()));
        assert!(d.undo());
        assert!(d.book().paragraphs[1].picture.is_some());
    }
    #[test]
    #[ignore = "requires a nonempty local OPENJTD_SAMPLE"]
    fn local_jtd_body_and_original_page() {
        let path = std::env::var("OPENJTD_SAMPLE").unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let (file, body) = DocumentFile::decode(path, &bytes).unwrap();
        assert!(!body.text.trim().is_empty());
        let doc = file.original.as_ref().unwrap();
        let source = Source::Original(doc);
        ink(&source.raster(0, 1400).unwrap());
        let before = doc.document().plain_text();
        let mut d = Draft::from_book(body);
        d.replace("追記").unwrap();
        assert_eq!(doc.document().plain_text(), before);
        assert!(d.dirty() && d.undo());
        output("source.pdf", &source.pdf().unwrap());
    }
}
