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

fn attr(e: &BytesStart<'_>, name: &str) -> Option<String> {
    let a = e.try_get_attribute(name.as_bytes()).ok()??;
    Some(std::str::from_utf8(&a.value).ok()?.to_owned())
}
fn number(e: &BytesStart<'_>, name: &str) -> Option<f32> {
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
            && sizes
                .iter()
                .all(|(w, h)| (12000..=60000).contains(w) && (12000..=60000).contains(h))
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
    if !tables && candidates.is_empty() || candidates.len() > 256 {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{document::DocumentFile, layout::Layout, odt, render::Source};
    use std::path::PathBuf;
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
