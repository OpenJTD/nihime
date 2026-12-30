use super::*;
use serde_json::{Value, json};

fn cell(col: u32, unit: u32, text: &str) -> Value {
    json!({"type":"tableCell", "projectionKind":"recordedTableCell",
        "source":"DocumentText", "sourceBacked":true,"decoded":false,
        "tableIndex":0,"rowIndex":0,"columnIndex":col,
        "headerUnits":[unit], "text":text,
        "bbox":{"x":30+col*110,"y":60,"width":110,"height":40}})
}
fn label(x: u32, unit: u32, text: &str) -> Value {
    json!({"type":"textRun","projectionKind":"nativeControlTableTextProjection",
        "placementDerived":true, "referenceBacked":false,"decoded":false,
        "source":{"jtdUnitRange":{"start":unit, "end":unit+text.len() as u32}},
        "bbox":{"x":x,"y":69,"width":28,"height":14},
        "fontFamily":"'ＭＳ ゴシック', sans-serif","fontSize":14,"baseline":83,
        "rotation":0,"isVertical":false,"text":text})
}
fn read(text: &str, ops: Vec<Value>, tables: bool) -> Option<Plan> {
    let mut book = Book::new(text);
    if tables {
        book.paragraphs[0].table = 1;
    }
    from_book(book, ops, tables)
}
fn from_book(book: Book, ops: Vec<Value>, tables: bool) -> Option<Plan> {
    let len = book.text.len();
    let tree = json!({"root":{"ops":ops}});
    let (grid, labels) = source::read(&tree, 0, book.setup.dimensions(), tables, || None)?;
    let mut plan = Plan {
        source: book,
        pages: vec![Page {
            dimensions: Setup::default().dimensions(),
            cells: grid,
        }],
        slots: vec![],
    };
    plan.map_page(labels)?;
    if tables {
        plan.check_fields()?;
    }
    (plan.slots.last()?.bytes.end == len).then_some(plan)
}

#[test]
fn table_padding_is_selectable_and_carets_survive_an_edit() {
    let mut a = label(50, 22, "A1");
    a["leadingAsciiSpaceCount"] = json!(2);
    a["paddingWidthCandidatePx"] = json!(15);
    let plan = read(
        "  A1\t日本",
        vec![
            cell(0, 10, "  A1"),
            cell(1, 40, "日本"),
            label(148, 52, "日本"),
            a,
        ],
        true,
    )
    .unwrap();
    let mut b = plan.source.clone();
    let layout = plan.layout(&b).unwrap().unwrap();
    let lines = &layout.pages[0].lines;
    assert_eq!(lines[0].x(0), 35.);
    assert_eq!(lines[0].x(2), 50.);
    assert_eq!(lines[0].x(4), 64.);
    assert_eq!(lines[1].x(8), 162.);
    assert_eq!(layout.hit(0, 202., 88.), b.text.len());
    b.replace(2..4, "入れ替え", b.style(2)).unwrap();
    let layout = plan.layout(&b).unwrap().unwrap();
    let second = b.text.find("日本").unwrap();
    assert_eq!(layout.hit(0, 148., 78.), second);
    assert_eq!(layout.pages[0].lines[1].start(), second);
    b.paragraphs[0].row_height = 1500;
    assert!(plan.layout(&b).unwrap().is_none());
}

#[test]
fn a_blank_field_has_a_hit_area_but_overset_text_reflows() {
    let plan = read(
        "\tB",
        vec![cell(0, 10, ""), cell(1, 40, "B"), label(148, 52, "B")],
        true,
    )
    .unwrap();
    let mut b = plan.source.clone();
    let layout = plan.layout(&b).unwrap().unwrap();
    assert_eq!(layout.pages[0].grid.len(), 2);
    assert_eq!(layout.hit(0, 131., 78.), 0);
    b.replace(0..0, "長".repeat(20).as_str(), b.style(0))
        .unwrap();
    let n = b.text.len();
    let layout = Layout::for_edit(&b, Some(&Imported::Recorded(Box::new(plan)))).unwrap();
    assert!(!layout.measured);
    assert_eq!(layout.pages.last().unwrap().lines.last().unwrap().end(), n);
}

#[test]
fn repeated_labels_need_distinct_source_owners_and_matching_bounds() {
    let ops = vec![
        cell(0, 10, "A"),
        cell(1, 40, "A"),
        label(50, 22, "A"),
        label(156, 52, "A"),
    ];
    assert!(read("A\tA", ops.clone(), true).is_some());
    for (i, k, v) in [
        (0, "headerUnits", json!([40])),
        (0, "referenceBacked", json!(true)),
        (1, "sourceBacked", json!(false)),
        (2, "diagnosticOnly", json!(true)),
        (2, "source", json!({"jtdUnitRange":{"start":22,"end":53}})),
        (3, "rotation", json!(180)),
    ] {
        let mut changed = ops.clone();
        changed[i][k] = v;
        assert!(read("A\tA", changed, true).is_none(), "{k}");
    }
    let mut swapped = ops;
    swapped[2]["bbox"]["x"] = json!(156);
    swapped[3]["bbox"]["x"] = json!(50);
    assert!(read("A\tA", swapped, true).is_none());
}

#[test]
fn local_edits_keep_implicit_cells_without_changing_the_book_structure() {
    let mut labels = vec![cell(0, 10, "水"), cell(1, 40, "水")];
    for (x, unit) in [(50, 22), (156, 52)] {
        let mut op = label(x, unit, "水");
        op["projectionKind"] = json!("fallback");
        op["sourceLineBasis"] = json!("tracked-cell-pitch-candidate");
        op["bbox"]["width"] = json!(16);
        labels.push(op);
    }
    let plan = read("水水", labels, false).unwrap();
    let mut b = plan.source.clone();
    assert_eq!(b.paragraphs[0].table, 0);
    b.replace(0.."水".len(), "食塩水", b.style(0)).unwrap();
    let l = plan.layout(&b).unwrap().unwrap();
    assert_eq!(l.hit(0, 156., 78.), "食塩水".len());
    assert_eq!(l.pages[0].lines[1].start(), "食塩水".len());
    let mut crossed = plan.source.clone();
    crossed
        .replace(0..crossed.text.len(), "塩", crossed.style(0))
        .unwrap();
    assert!(plan.layout(&crossed).unwrap().is_none());
}

#[test]
fn interleaved_source_lines_follow_their_cell_and_keep_utf8_boundaries() {
    let mut left = cell(0, 10, "水\n塩");
    left["headerUnits"] = json!([10, 55]);
    let mut lower = label(50, 69, "塩");
    lower["baseline"] = json!(99);
    let ops = vec![
        left,
        cell(1, 30, "水"),
        label(50, 22, "水"),
        label(156, 42, "水"),
        lower,
    ];
    let plan = read("水塩\t水", ops.clone(), true).unwrap();
    let mut b = plan.source.clone();
    b.replace(3..6, "食塩", b.style(3)).unwrap();
    let l = plan.layout(&b).unwrap().unwrap();
    assert_eq!(l.pages[0].lines[1].start(), 3);
    assert_eq!(l.hit(0, 156., 77.), b.text.rfind('水').unwrap());
    assert!(plan.ranges("水\t塩\t水").is_none());
    assert!(plan.ranges("水塩\n水").is_none());
    assert!(read("水\t塩水", ops, true).is_none());
}

#[test]
fn measured_face_and_script_do_not_change_the_book_or_override_draft_formatting() {
    let mut op = label(50, 22, "A1");
    op["fontFamily"] = json!("'BIZ UDPMincho', sans-serif");
    op["scriptCandidate"] = json!("super");
    op["fontSize"] = json!(7);
    let mut plan = read("A1", vec![cell(0, 10, "A1"), op], true).unwrap();
    plan.source.runs[0].style.script = Script::Super;
    plan.source.runs[0].style.family = Family::Sans;
    let mut b = plan.source.clone();
    let l = plan.layout(&b).unwrap().unwrap();
    let line = &l.pages[0].lines[0];
    assert_eq!(line.source_face, Some(Family::Serif));
    assert!(line.positioned_script);
    assert_eq!(line.em(b.style(0)), 7.);
    assert_eq!(b, plan.source);
    b.format(0..1, Format::Face(Family::Korean)).unwrap();
    let l = plan.layout(&b).unwrap().unwrap();
    assert_eq!(l.pages[0].lines[0].source_face, None);
    b.runs[0].style.script = Script::Normal;
    assert!(plan.layout(&b).unwrap().is_none());
}

#[test]
fn only_complete_uniform_positions_set_a_full_width_pitch() {
    let mut op = label(50, 22, "日本語");
    op["projectionKind"] = json!("fallback");
    op["pageAssignmentCandidate"] = json!(true);
    op["lineMarkRecordIndex"] = json!(0);
    op["fontFamily"] = json!("'BIZ UDPMincho'");
    op["positions"] = json!([0.0, 14.15, 28.30, 42.45]);
    let plan = read("日本語", vec![op.clone()], false).unwrap();
    let l = plan.layout(&plan.source).unwrap().unwrap();
    assert!((l.pages[0].lines[0].x(6) - 78.3).abs() < 0.001);
    for bad in [
        json!([0, 15, 28, 42]),
        json!([0, 14, 28]),
        json!([0, 20, 40, 60]),
    ] {
        op["positions"] = bad;
        assert!(
            read("日本語", vec![op.clone()], false).unwrap().slots[0]
                .pos
                .step
                .is_none()
        );
    }
    op["lineMarkRecordIndex"] = Value::Null;
    assert!(read("日本語", vec![op], false).is_none());
}

#[test]
fn half_em_indent_survives_a_proportional_font_substitution() {
    let mut a = label(50, 22, "  WORD");
    a["fontFamily"] = json!("'BIZ UDPGothic'");
    a["positions"] = json!([0., 7., 14., 22., 30., 38., 46.]);
    let plan = read("  WORD", vec![cell(0, 10, "  WORD"), a], true).unwrap();
    let l = plan.layout(&plan.source).unwrap().unwrap();
    assert_eq!(l.pages[0].lines[0].x(2), 64.);
    let mut b = plan.source.clone();
    b.replace(0..1, "", b.style(0)).unwrap();
    assert_eq!(
        plan.layout(&b).unwrap().unwrap().pages[0].lines[0].x(1),
        57.
    );
}

#[test]
fn ruby_requires_the_same_reading_and_complete_caret_positions() {
    let mut b = Book::new("漢字");
    b.ruby.push(Ruby {
        base: 0..6,
        reading: "かんじ".into(),
        below: false,
    });
    let mut a = label(50, 22, "漢字");
    a["projectionKind"] = json!("fallback");
    a["pageAssignmentCandidate"] = json!(true);
    a["lineMarkRecordIndex"] = json!(2);
    a["rubyText"] = json!("かんじ");
    a["positions"] = json!([0., 15., 28.]);
    let plan = from_book(b.clone(), vec![a.clone()], false).unwrap();
    let l = plan.layout(&b).unwrap().unwrap();
    assert_eq!(l.pages[0].lines[0].x(3), 65.);
    b.ruby[0].reading = "べつ".into();
    assert!(plan.layout(&b).unwrap().is_none());
    assert!(from_book(b, vec![a.clone()], false).is_none());
    a["positions"] = json!([0., 15., 14.]);
    assert!(from_book(plan.source, vec![a], false).is_none());
}

#[test]
#[ignore = "requires controlled OPENJTD_FIXTURES"]
fn measured_images_and_section_sheets_use_the_original_page_geometry() {
    let fixtures = std::path::PathBuf::from(std::env::var_os("OPENJTD_FIXTURES").unwrap());
    for name in [
        "image-inline.jtd",
        "image-floating-front.jtd",
        "image-floating-wrap.jtd",
        "page-landscape.jtd",
        "pages-mixed-section.jtd",
    ] {
        let raw = std::fs::read(fixtures.join(name)).unwrap();
        let (file, mut b) = crate::document::DocumentFile::decode(name.into(), &raw).unwrap();
        let l = file.edit_layout(&b).unwrap();
        assert!(l.measured, "{name}");
        assert_eq!(
            l.pages.len(),
            file.original.as_ref().unwrap().page_count() as usize
        );
        if name.starts_with("image-") {
            let [picture] = &l.pages[0].images[..] else {
                panic!("expected one picture")
            };
            assert!((picture.x * 25.4 / 96. - 56.48).abs() < 0.05);
            let line = &l.pages[0].lines[0];
            let after = b.text.find("AFTER").unwrap();
            assert_eq!(l.hit(0, line.x(after), line.center()), after);
            if name == "image-inline.jtd" {
                assert!((line.x(after) - picture.x - picture.w).abs() < 0.02);
            }
            b.format(after..after + 1, Format::Ink(0x0055aa)).unwrap();
            assert!(file.edit_layout(&b).unwrap().measured);
            b.replace(after..after + 5, "新しい文章", b.style(after))
                .unwrap();
            let l = file.edit_layout(&b).unwrap();
            assert!(!l.measured);
            assert_eq!(l.pages[0].lines.last().unwrap().end(), b.text.len());
        } else {
            assert_eq!(l.pages.len(), 3);
            let landscape: Vec<_> = l.pages.iter().map(|p| p.width > p.height).collect();
            assert_eq!(
                landscape,
                if name == "page-landscape.jtd" {
                    [true, true, true]
                } else {
                    [false, true, false]
                }
            );
        }
    }
}
