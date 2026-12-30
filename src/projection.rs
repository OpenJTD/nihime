//! Recover editable appearance from rjtd's public model and page view.
//! Nothing read here is interpreted as a decoded binary-format attribute.
//! Geometry must match a known model candidate on a single rendered page.
use crate::{book::*, locale::Result};
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};
use rjtd_model::DocumentCore;
mod grid;
pub(crate) use grid::cell_bounds;

pub(crate) fn attr(e: &BytesStart<'_>, name: &str) -> Option<String> {
    let a = e.try_get_attribute(name.as_bytes()).ok()??;
    Some(std::str::from_utf8(&a.value).ok()?.to_owned())
}
pub(crate) fn number(e: &BytesStart<'_>, name: &str) -> Option<f32> {
    attr(e, name)?
        .parse::<f32>()
        .ok()
        .filter(|x| x.is_finite() && x.abs() < 10000.)
}
fn rgb(e: &BytesStart<'_>, name: &str) -> Option<u32> {
    let value = attr(e, name)?;
    if value.len() != 7 {
        return None;
    }
    u32::from_str_radix(value.strip_prefix('#')?, 16).ok()
}
fn measure(n: f32) -> u16 {
    (n * 2540. / 96.).round().clamp(0., 65535.) as u16
}

// Convert only the four primitives supported by our drawing editor. These
// coordinates already include the line-mark offset and physical pen width.
fn shape(e: &BytesStart<'_>, left: f32, top: f32) -> Option<Shape> {
    let kind = attr(e, "data-primitive-kind")?;
    let pen = number(e, "stroke-width")?;
    let (kind, x, y, w, h) = match kind.as_str() {
        "ellipse" => {
            let rx = number(e, "rx")?;
            let ry = number(e, "ry")?;
            (
                Primitive::Ellipse,
                number(e, "cx")? - rx,
                number(e, "cy")? - ry,
                2. * rx,
                2. * ry,
            )
        }
        "rectangle" | "line" => {
            let path = attr(e, "d")?;
            let mut points = path
                .split_ascii_whitespace()
                .filter(|c| !matches!(*c, "M" | "L" | "Z"))
                .map(str::parse::<f32>)
                .collect::<std::result::Result<Vec<_>, _>>()
                .ok()?;
            if points.iter().any(|v| !v.is_finite()) {
                return None;
            }
            match points.as_mut_slice() {
                [x, y, x2, _, _, y2, ..] if kind == "rectangle" => {
                    (Primitive::Rectangle, *x, *y, *x2 - *x, *y2 - *y)
                }
                [x, y, x2, y2] if kind == "line" => {
                    let dir = if (*x2 > *x) == (*y2 > *y) {
                        Primitive::Falling
                    } else {
                        Primitive::Rising
                    };
                    (
                        dir,
                        x.min(*x2),
                        y.min(*y2),
                        (*x2 - *x).abs(),
                        (*y2 - *y).abs(),
                    )
                }
                _ => return None,
            }
        }
        _ => return None,
    };
    let rect = [x - left, y - top, w, h].map(measure);
    if rect[2] == 0 || rect[3] == 0 || pen > 37. {
        return None;
    }
    Some(Shape {
        kind,
        rect,
        line: rgb(e, "stroke")?,
        fill: rgb(e, "fill"),
        weight: measure(pen),
    })
}

// The 60% profile adds space after a full-width cell. The model keeps
// Latin advances independent and treats horizontal-in-vertical as one cell.
fn tracking(b: &mut Book) {
    use unicode_segmentation::UnicodeSegmentation;
    let mut runs: Vec<Run> = Vec::new();
    for (at, cluster) in b.text.grapheme_indices(true) {
        let mut s = b.style(at);
        if !cluster.is_ascii() || s.combine == Combine::Letters {
            s.tracking = (s.points() * 60.).round() as i16;
        }
        if runs.last().is_none_or(|r| r.style != s) {
            if runs.len() >= 16384 {
                return;
            }
            runs.push(Run { at, style: s });
        }
    }
    if !runs.is_empty() {
        b.runs = runs
    }
}

pub(crate) fn apply(core: &DocumentCore, b: &mut Book) -> Result<()> {
    let d = core.document();
    if let Some(section) = d.section_source_candidate() {
        let sizes = [section.default_size_mm100(), section.custom_size_mm100()];
        let pages = section.custom_style_pages();
        if pages.len() == core.page_count() as usize
            && !pages.is_empty()
            && b.paragraphs
                .iter()
                .filter(|p| p.before == Break::Page)
                .count()
                + 1
                == pages.len()
            && sizes.iter().all(|&(w, h)| Paper::supports_size(w, h))
        {
            let main = sizes[usize::from(pages[0])];
            b.setup.set_size(main.0, main.1);
            for (p, custom) in b
                .paragraphs
                .iter_mut()
                .filter(|p| p.before == Break::Page)
                .zip(&pages[1..])
            {
                let size = sizes[usize::from(*custom)];
                p.paper = (size != main).then_some([size.0 as u16, size.1 as u16]);
            }
        }
    }
    if d.character_spacing_percent_candidate() == Some(60)
        && (b.setup.vertical || b.setup.landscape)
        && d.section_source_candidate().is_none()
        && let Ok(svg) = core.render_page_svg(0)
        && svg.contains(if b.setup.vertical {
            r#"class="rjtd-native-vertical-text""#
        } else {
            r#"class="rjtd-native-tracking""#
        })
    {
        tracking(b);
    }
    if (2..=12).contains(&core.page_count())
        && !b.setup.vertical
        && !d.table_candidates().is_empty()
    {
        grid::paginated(core, b);
    }
    if core.page_count() != 1 || b.setup.vertical {
        return Ok(());
    }
    let candidates = d.figure_shape_candidates();
    let tables = !d.table_candidates().is_empty();
    if !tables && candidates.is_empty() {
        return Ok(());
    }
    let Ok(svg) = core.render_page_svg(0) else {
        return Ok(());
    };
    if svg.len() > 8 * 1024 * 1024 {
        return Ok(());
    }
    if tables {
        grid::apply(d, b, &svg);
    }
    if candidates.is_empty() || b.paragraphs[0].table != 0 {
        return Ok(());
    }
    let mut reader = Reader::from_str(&svg);
    let mut drawings = Vec::new();
    let [left, _, top, _] = b.setup.edges();
    loop {
        match reader.read_event() {
            Ok(Event::Empty(e)) if attr(&e, "class").as_deref() == Some("rjtd-native-figure") => {
                let Some(c) = candidates.get(drawings.len()) else {
                    return Ok(());
                };
                if attr(&e, "data-object-id").and_then(|v| v.parse::<u16>().ok())
                    != Some(c.object_id())
                    || attr(&e, "data-paint-slot-candidate").and_then(|v| v.parse::<usize>().ok())
                        != Some(c.slot())
                    || attr(&e, "data-primitive-kind").as_deref() != Some(c.kind())
                {
                    return Ok(());
                }
                let Some(s) = shape(&e, left, top) else {
                    return Ok(());
                };
                drawings.push(s);
            }
            Ok(Event::Eof) => break,
            Err(_) => return Ok(()),
            _ => {}
        }
    }
    if drawings.len() == candidates.len() {
        b.paragraphs[0].shapes = drawings;
    }
    Ok(())
}

#[derive(Default)]
pub(crate) struct PageInk {
    pub svg: String,
    pub header: bool,
    pub footer: bool,
    pub number: bool,
}

pub(crate) fn running_text(b: &Book, page: usize) -> (&str, &str, bool) {
    if page == 0 && b.setup.hide_first {
        ("", "", false)
    } else if page % 2 == 1 && b.setup.facing {
        (&b.even_header, &b.even_footer, b.setup.numbers)
    } else {
        (&b.header, &b.footer, b.setup.numbers)
    }
}

/// Read only non-body layers from rjtd's display list, one page at a time.
/// The draft owns all ordinary text and any user-editable running matter.
pub(crate) fn page_ink(core: &DocumentCore, index: usize, b: &Book) -> Result<PageInk> {
    use crate::locale::Problem;
    let svg = core
        .render_page_svg(index as u32)
        .map_err(|_| Problem::Page)?;
    // A painted number can exist without an editable /Header profile.
    // Do not infer a disabled switch from a missing source property.
    let paint_only_number = !b.setup.numbers
        && svg.contains(r#"class="rjtd-native-running-pageNumber""#)
        && core.document().running_text_source_candidate().is_none();
    non_body_layers(&svg, b, index, paint_only_number)
}

fn non_body_layers(svg: &str, b: &Book, index: usize, paint_only_number: bool) -> Result<PageInk> {
    use crate::locale::Problem;
    if svg.len() > 32 * 1024 * 1024 {
        return Err(Problem::TooComplex);
    }
    let mut xml = Reader::from_str(svg);
    let mut ink = PageInk::default();
    let (head, foot, numbers) = running_text(b, index);
    let show_number = numbers || (paint_only_number && (index != 0 || !b.setup.hide_first));
    let header = b.header.is_empty() && b.even_header.is_empty();
    loop {
        let start = xml.buffer_position() as usize;
        let event = xml.read_event().map_err(|_| Problem::Page)?;
        let (e, open) = match event {
            Event::Start(e) => (e, true),
            Event::Empty(e) => (e, false),
            Event::Eof => break,
            _ => continue,
        };
        if open && e.name().as_ref() == b"defs" {
            xml.read_to_end(e.name()).map_err(|_| Problem::Page)?;
            let defs = &svg[start..xml.buffer_position() as usize];
            // A path may refer to paint outside its own element. Keep the
            // model's local paint definitions, never the original text.
            if [
                r#"<defs><linearGradient id="rjtd-art-"#,
                r#"<defs><linearGradient id="fdm-"#,
                r#"<defs><radialGradient id="fdm-"#,
                r#"<defs><pattern id="run-screen-"#,
            ]
            .iter()
            .any(|prefix| defs.starts_with(prefix))
            {
                ink.svg.push_str(defs);
            }
            continue;
        }
        let Some(class) = attr(&e, "class") else {
            continue;
        };
        // Preserve the original anchor, font and page-number decoration
        // only for a matching live field. Clearing a header must remove it.
        if open && e.name().as_ref() == b"text" && class.starts_with("rjtd-native-running-") {
            let body = xml.read_to_end(e.name()).map_err(|_| Problem::Page)?;
            if attr(&e, "data-source").as_deref() != Some("/Header+DocumentViewStyles") {
                continue;
            }
            let label = &svg[body.start as usize..body.end as usize];
            let present = match class.as_str() {
                "rjtd-native-running-header"
                    if !head.is_empty() && label == quick_xml::escape::escape(head) =>
                {
                    &mut ink.header
                }
                "rjtd-native-running-footer"
                    if !foot.is_empty() && label == quick_xml::escape::escape(foot) =>
                {
                    &mut ink.footer
                }
                "rjtd-native-running-pageNumber"
                    if show_number
                        && (label == (index + 1).to_string()
                            || label == format!("- {} -", index + 1)) =>
                {
                    &mut ink.number
                }
                _ => continue,
            };
            if !*present {
                *present = true;
                ink.svg
                    .push_str(&svg[start..xml.buffer_position() as usize]);
            }
            continue;
        }
        let keep = match (e.name().as_ref(), class.as_str()) {
            (
                b"g",
                "rjtd-native-rule-borders"
                | "rjtd-native-control-table-border"
                | "rjtd-poster"
                | "rjtd-document-text-sparse-table-borders"
                | "rjtd-fdm-vector-primitives"
                | "rjtd-jseq-formula-projection"
                | "rjtd-jseq-formula-text-projection"
                | "rjtd-success-data-test-title-art"
                | "rjtd-success-data-test-cone-diagram"
                | "rjtd-success-data-test-fdm-reference-projection"
                | "rjtd-success-data-test-answer-sheet-hatch"
                | "rjtd-layout-box-text-projection",
            ) => true,
            // The answer sheet includes body labels as well as graphics.
            // Keep only its rules, diagram and embedded diagram labels.
            (
                b"path",
                "rjtd-recorded-outline"
                | "rjtd-recorded-art"
                | "rjtd-success-data-test-answer-sheet-triangle"
                | "rjtd-success-data-test-answer-sheet-right-angle",
            )
            | (b"line", "rjtd-recorded-connector" | "rjtd-success-data-test-answer-sheet-rule")
            | (b"text", "rjtd-success-data-test-answer-sheet-fdm-text")
            | (b"rect", "rjtd-recorded-frame" | "rjtd-recorded-shading")
            | (b"image", "rjtd-recorded-picture") => true,
            (b"text", "rjtd-running-header") | (b"rect", "rjtd-recorded-header-panel") => header,
            (b"text", "rjtd-page-number") => !b.setup.numbers,
            _ => false,
        };
        if keep {
            if open {
                xml.read_to_end(e.name()).map_err(|_| Problem::Page)?;
            }
            ink.svg
                .push_str(&svg[start..xml.buffer_position() as usize]);
        }
    }
    Ok(ink)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{document::DocumentFile, layout::Layout, odt, render::Source};
    use std::path::PathBuf;

    #[test]
    fn measured_ink_does_not_duplicate_body_or_edited_headers() {
        let svg = r#"<svg><g class="rjtd-poster"><g><path d="M 0 0"/></g></g>
            <text class="rjtd-text">earlier body</text>
            <text class="rjtd-running-header">header</text>
            <text class="rjtd-page-number">23</text>
            <g class="rjtd-fdm-vector-primitives"><path d="M 2 4"/></g>
            <text class="rjtd-text rjtd-shanai-lan-text">earlier label</text></svg>"#;
        let mut b = Book::new("edited body");
        let ink = non_body_layers(svg, &b, 0, false).unwrap().svg;
        assert!(ink.contains("header") && ink.contains("23"));
        assert!(!ink.contains("earlier"));
        b.header = "new".into();
        b.setup.numbers = true;
        let ink = non_body_layers(svg, &b, 0, false).unwrap().svg;
        assert!(!ink.contains("<text"));
        assert_eq!(ink.matches("<path").count(), 2);
        assert!(non_body_layers(r#"<g class="rjtd-poster"><path/>"#, &b, 0, false).is_err());
    }

    #[test]
    fn running_fields_match_the_live_page_and_do_not_restore_deleted_labels() {
        let svg = r#"<svg>
            <text class="rjtd-native-running-header" data-source="/Header+DocumentViewStyles">A&amp;B</text>
            <text class="rjtd-native-running-footer" data-source="/Header+DocumentViewStyles">Even</text>
            <text class="rjtd-native-running-pageNumber" data-source="/Header+DocumentViewStyles">- 2 -</text></svg>"#;
        let mut b = Book::new("draft");
        b.setup.facing = true;
        b.setup.numbers = true;
        b.setup.hide_first = true;
        b.even_header = "A&B".into();
        b.even_footer = "Even".into();
        let ink = non_body_layers(svg, &b, 1, false).unwrap();
        assert!(ink.header && ink.footer && ink.number);
        assert_eq!(ink.svg.matches("<text ").count(), 3);
        assert!(non_body_layers(svg, &b, 0, false).unwrap().svg.is_empty());
        b.even_header.clear();
        b.even_footer = "changed".into();
        b.setup.numbers = false;
        assert!(non_body_layers(svg, &b, 1, false).unwrap().svg.is_empty());
    }

    #[test]
    fn a_printed_number_without_an_editable_profile_is_not_a_disabled_number() {
        let svg = r#"<svg><text class="rjtd-native-running-pageNumber"
            data-source="/Header+DocumentViewStyles">- 1 -</text></svg>"#;
        let mut book = Book::new("body");
        let ink = non_body_layers(svg, &book, 0, true).unwrap();
        assert!(ink.number && ink.svg.contains("- 1 -"));
        assert!(
            non_body_layers(svg, &book, 0, false)
                .unwrap()
                .svg
                .is_empty()
        );
        assert!(non_body_layers(svg, &book, 1, true).unwrap().svg.is_empty());
        book.setup.hide_first = true;
        assert!(non_body_layers(svg, &book, 0, true).unwrap().svg.is_empty());
    }

    #[test]
    fn measured_art_keeps_its_paint_and_lines_without_repeating_table_text() {
        let svg = r##"<svg><defs><linearGradient id="rjtd-art-1-0"/></defs>
            <path class="rjtd-recorded-art" fill="url(#rjtd-art-1-0)"/>
            <line class="rjtd-recorded-connector"/>
            <g class="rjtd-success-data-test-answer-sheet">
                <line class="rjtd-success-data-test-answer-sheet-rule"/>
                <text class="rjtd-success-data-test-answer-sheet-text">old answer</text>
            </g></svg>"##;
        let ink = non_body_layers(svg, &Book::new("new answer"), 0, false)
            .unwrap()
            .svg;
        assert!(ink.contains("linearGradient") && ink.contains("url(#rjtd-art-1-0)"));
        assert_eq!(ink.matches("<line ").count(), 2);
        assert!(!ink.contains("old answer"));
    }

    #[test]
    fn measured_layers_keep_fill_servers_and_rotated_pictures() {
        let svg = r##"<svg>
            <defs><linearGradient id="fdm-1-2"/></defs>
            <defs><radialGradient id="fdm-1-3"/></defs>
            <defs><pattern id="run-screen-1-4"><path d="M0 0Z"/></pattern></defs>
            <path class="rjtd-recorded-outline" fill="url(#fdm-1-2)"/>
            <path class="rjtd-recorded-outline" fill="url(#fdm-1-3)"/>
            <rect class="rjtd-recorded-shading" fill="url(#run-screen-1-4)"/>
            <image class="rjtd-recorded-picture" transform="matrix(-1 0 0 -1 20 30)"/>
            <text class="rjtd-text">stale body</text>
        </svg>"##;
        let ink = non_body_layers(svg, &Book::new("draft"), 0, false)
            .unwrap()
            .svg;
        for id in ["fdm-1-2", "fdm-1-3", "run-screen-1-4"] {
            assert_eq!(ink.matches(id).count(), 2);
        }
        assert!(ink.contains(r#"transform="matrix(-1 0 0 -1 20 30)""#));
        assert!(!ink.contains("stale body"));
    }

    fn load(name: &str) -> Book {
        let p = PathBuf::from(std::env::var_os("OPENJTD_FIXTURES").unwrap())
            .join(format!("{name}.jtd"));
        let (_, b) =
            DocumentFile::decode("sample.jtd".to_owned(), &std::fs::read(p).unwrap()).unwrap();
        b
    }
    #[test]
    #[ignore = "requires controlled OPENJTD_FIXTURES"]
    fn ruled_table_projections_survive_odt() {
        for (name, rows) in [
            ("table-align-center", 1),
            ("table-align-right", 1),
            ("table-border-red", 2),
            ("table-border-none", 2),
            ("table-border-thick", 2),
            ("table-border-dashed", 2),
            ("table-border-one-edge", 2),
            ("table-space-only", 2),
            ("table-empty-cells", 2),
            ("table-hard-linebreak", 2),
            ("table-merge-vertical", 2),
            ("table-2x5", 2),
            ("table-cross-page", 3),
            ("table-page2", 3),
            ("table-near-bottom", 3),
        ] {
            let b = load(name);
            if matches!(
                name,
                "table-cross-page" | "table-page2" | "table-near-bottom"
            ) {
                let layout = Layout::new(&b).unwrap();
                let counts = layout
                    .pages
                    .iter()
                    .map(|p| p.grid.len())
                    .collect::<Vec<_>>();
                let expected = match name {
                    "table-cross-page" => vec![4, 2],
                    "table-page2" => vec![0, 6],
                    _ => vec![6],
                };
                assert_eq!(
                    counts,
                    expected,
                    "{name}, {}% leading, lines {:?}",
                    b.paragraphs[0].leading,
                    layout
                        .pages
                        .iter()
                        .map(|p| p.lines.len())
                        .collect::<Vec<_>>()
                );
            }
            let table = b
                .paragraphs
                .iter()
                .filter(|p| p.table != 0)
                .collect::<Vec<_>>();
            assert_eq!(table.len(), rows, "{name}: {:?}", b.text);
            let rule = table[0]
                .rules
                .first()
                .unwrap_or_else(|| panic!("{name} has no borders"));
            match name {
                "table-cross-page" => {
                    assert_eq!(table[1].rules[0].edges & 4, 0);
                    assert_eq!(table[1].row_height, 0);
                    assert!(table[0].row_height > 1000);
                }
                "table-page2" => assert!(table.iter().all(|p| p.row_height > 1000)),
                "table-align-center" | "table-align-right" => {
                    assert_eq!(
                        table[0].alignment(0),
                        if name.ends_with("center") {
                            Align::Center
                        } else {
                            Align::Right
                        }
                    );
                    assert_eq!(table[0].alignment(1), Align::Left);
                }
                "table-border-red" => assert_eq!(rule.color, 0xff0000),
                "table-border-none" => assert_eq!(rule.edges, 0),
                "table-border-thick" => assert!(rule.weight > 21),
                "table-border-dashed" => assert!(rule.dashed),
                "table-border-one-edge" => assert!(
                    table
                        .iter()
                        .flat_map(|r| r.rules.iter())
                        .any(|r| r.edges != 15)
                ),
                "table-empty-cells" => assert!(b.text.contains("\tR01C02\nR02C01\t")),
                "table-hard-linebreak" => assert!(b.text.contains("TEXT-A\u{2028}TEXT-B\tA2")),
                "table-merge-vertical" => assert_eq!(rule.edges & 4, 0),
                _ => {}
            }
            let bytes = odt::encode(&b).unwrap();
            let reopened = odt::decode(&bytes).unwrap();
            assert_eq!(reopened.text, b.text, "{name}");
            assert_eq!(
                reopened
                    .paragraphs
                    .iter()
                    .filter(|p| p.table != 0)
                    .map(|p| &p.rules)
                    .collect::<Vec<_>>(),
                table.iter().map(|p| &p.rules).collect::<Vec<_>>(),
                "{name}"
            );
            assert_eq!(odt::encode(&reopened).unwrap(), bytes, "{name}");
            assert!(Layout::new(&reopened).is_ok());
        }
    }
    #[test]
    #[ignore = "requires controlled OPENJTD_FIXTURES"]
    fn cached_fields_and_safe_links_roundtrip() {
        let b = load("fields-bookmark-link");
        assert_eq!(b.references.len(), 3, "{:?}", b.references);
        assert!(matches!(b.references[0].kind, StoredField::PrintDate));
        assert!(matches!(b.references[1].kind, StoredField::Page));
        assert!(matches!(b.references[2].kind, StoredField::Link(_)));
        let restored = odt::decode(&odt::encode(&b).unwrap()).unwrap();
        assert_eq!(restored.text, b.text);
        assert_eq!(restored.references, b.references);
        assert!(
            crate::markup::export(&restored, true)
                .unwrap()
                .contains("<a href=\"https://example.com\">")
        );
    }
    #[test]
    #[ignore = "requires controlled OPENJTD_FIXTURES"]
    fn ordered_vector_shapes_and_formula_text_survive_import() {
        for (name, first) in [
            ("shapes-fill", Primitive::Rectangle),
            ("shapes-order", Primitive::Ellipse),
            ("shapes-stroke", Primitive::Rectangle),
        ] {
            let b = load(name);
            let s = &b.paragraphs[0].shapes;
            assert_eq!(s.len(), 3, "{name}");
            assert_eq!(s[0].kind, first);
            assert_eq!(s[2].kind, Primitive::Rising);
            assert_eq!(s[0].fill.is_none(), name == "shapes-stroke");
            let layout = Layout::new(&b).unwrap();
            assert_eq!(layout.pages[0].drawings.len(), 3);
            let bytes = odt::encode(&b).unwrap();
            let reopened = odt::decode(&bytes).unwrap();
            assert_eq!(&reopened.paragraphs[0].shapes, s);
            assert_eq!(odt::encode(&reopened).unwrap(), bytes);
            assert!(
                Source::Draft(&b, &layout)
                    .pdf()
                    .unwrap()
                    .starts_with(b"%PDF")
            );
        }
        let b = load("equation-native");
        let at = b.text.find("x2+y2=z2").expect("stored equation glyphs");
        assert!(b.style(at).italic);
        assert_eq!(b.style(at + 1).script, Script::Super);
        assert_eq!(
            odt::decode(&odt::encode(&b).unwrap())
                .unwrap()
                .style(at + 1)
                .script,
            Script::Super
        );
    }
}
