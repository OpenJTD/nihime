use super::*;
use crate::{book::*, draft::Draft, structure::TableEdit};
fn example() -> Book {
    let mut d = Draft::new("한글  日本語 <sample> & English\n\n가나다\tひらがな\nTable\nSection");
    d.select(0, 6);
    for cmd in [
        Format::Bold,
        Format::Italic,
        Format::Underline,
        Format::Script(Script::Super),
        Format::Ink(0x8a2630),
        Format::Face(Family::Batang),
        Format::Size(18),
        Format::AlignCenter,
    ] {
        d.format(cmd).unwrap();
    }
    let at = d.text().find("Table").unwrap();
    d.select(at, at + 5);
    d.insert_table(2, 2).unwrap();
    d.replace("항목").unwrap();
    d.edit_table(TableEdit::Next).unwrap();
    d.replace("値").unwrap();
    d.edit_table(TableEdit::Next).unwrap();
    d.replace("한글").unwrap();
    d.edit_table(TableEdit::Next).unwrap();
    d.replace("123").unwrap();
    let end = d.text().len();
    d.select(end, end);
    d.insert_page_break().unwrap();
    d.replace("다음 페이지").unwrap();
    let mut b = d.book().clone();
    let at = b.text.find("日本語").unwrap();
    b.ruby.push(Ruby {
        base: at..at + 9,
        reading: "にほんご & <日本>".into(),
        below: true,
    });
    b.format(at..at + 3, Format::Bold).unwrap();
    b.setup = Setup {
        paper: Paper::Letter,
        landscape: true,
        vertical: true,
        facing: true,
        hide_first: true,
        margin: 16,
        margins: Some([1600, 2000, 2800, 1830]),
        columns: 2,
        numbers: true,
    };
    b.even_header = "Even 頁".into();
    b.even_footer = "A & B".into();
    b.header = "서울 & 東京  2026".into();
    b.footer = "Nihime <1>".into();
    b
}
#[test]
fn standard_package() {
    let bytes = encode(&example()).unwrap();
    assert_eq!(&bytes[30..38], b"mimetype");
    assert!(bytes[38..].starts_with(MIME.as_bytes()));
    if let Some(dir) = std::env::var_os("OPENJTD_TEST_OUTPUT") {
        std::fs::write(std::path::Path::new(&dir).join("rich.odt"), bytes).unwrap();
    }
}

#[test]
fn rich_round_trip() {
    let b = example();
    let loaded = decode(&encode(&b).unwrap()).unwrap();
    assert_eq!(b.text, loaded.text);
    assert_eq!(b.paragraphs, loaded.paragraphs);
    assert_eq!(b.ruby, loaded.ruby);
    assert_eq!(b.setup, loaded.setup);
    assert_eq!(b.header, loaded.header);
    assert_eq!(b.even_header, loaded.even_header);
    assert_eq!(b.even_footer, loaded.even_footer);
    assert_eq!(b.footer, loaded.footer);
    for (at, c) in b.text.char_indices() {
        if c != '\n' && c != '\t' {
            assert_eq!(b.style(at), loaded.style(at), "character {c} at {at}");
        }
    }
    assert_eq!(decode(&encode(&loaded).unwrap()).unwrap(), loaded);
}
#[test]
fn large_document_many_shapes_round_trip() {
    let mut book = Book::new("図");
    book.paragraphs[0].shapes = vec![TEST_SHAPE; 257];
    let restored = decode(&encode(&book).unwrap()).unwrap();
    assert_eq!(restored.paragraphs[0].shapes.len(), 257);
}
#[test]
fn large_document_many_small_images_round_trip() {
    let image = Picture::parse(
        resvg::tiny_skia::Pixmap::new(1, 1)
            .unwrap()
            .encode_png()
            .unwrap()
            .into(),
    )
    .unwrap();
    let mut book = Book::new(&vec!["\u{fffc}"; 513].join("\n"));
    for p in &mut book.paragraphs {
        p.picture = Some(image.clone());
    }
    let restored = decode(&encode(&book).unwrap()).unwrap();
    assert_eq!(restored.paragraphs, book.paragraphs);
}
#[test]
fn pictures_round_trip_as_assets() {
    let image = resvg::tiny_skia::Pixmap::new(42, 16)
        .unwrap()
        .encode_png()
        .unwrap();
    let mut d = Draft::new("before\nafter");
    d.select(7, 7);
    d.insert_picture(Picture::parse(image.into()).unwrap())
        .unwrap();
    let bytes = encode(d.book()).unwrap();
    if let Some(dir) = std::env::var_os("OPENJTD_TEST_OUTPUT") {
        std::fs::write(std::path::Path::new(&dir).join("illustrated.odt"), &bytes).unwrap();
    }
    let output = decode(&bytes).unwrap();
    assert_eq!(d.text(), output.text);
    assert_eq!(d.book().paragraphs, output.paragraphs);
}
#[test]
fn fitted_image_is_stable_in_landscape_columns() {
    let bytes = resvg::tiny_skia::Pixmap::new(1300, 250)
        .unwrap()
        .encode_png()
        .unwrap();
    let mut d = Draft::new("表紙");
    d.insert_picture(Picture::parse(bytes.into()).unwrap())
        .unwrap();
    let mut book = d.book().clone();
    book.setup.columns = 3;
    book.setup.landscape = true;
    let saved = encode(&book).unwrap();
    assert_eq!(saved, encode(&decode(&saved).unwrap()).unwrap());
}

#[test]
fn small_paper_is_kept_in_the_document_and_in_sections() {
    let mut b = Book::new("文庫\n新書\n文庫");
    b.setup.set_size(10500, 14800);
    assert_eq!(b.setup.paper, Paper::Custom(10500, 14800));
    b.paragraphs[1].before = Break::Page;
    b.paragraphs[1].paper = Some([17900, 10500]);
    b.paragraphs[2].before = Break::Page;
    let read = decode(&encode(&b).unwrap()).unwrap();
    assert_eq!(read, b);
    let layout = crate::layout::Layout::new(&read).unwrap();
    assert_eq!(layout.pages.len(), 3);
    assert!(layout.pages[1].width > layout.pages[1].height);
    assert_eq!(layout.pages[0].width, layout.pages[2].width);
    b.paragraphs[1].paper = Some([4999, 14800]);
    assert!(b.validate().is_err());
}

#[test]
fn paper_at_a_page_break_round_trips_with_one_running_header() {
    let mut b = Book::new("一枚目\nSecond\n마지막");
    b.header = "原本".into();
    b.footer = "Copyright".into();
    b.setup.numbers = true;
    b.paragraphs[1].before = Break::Page;
    b.paragraphs[2].before = Break::Page;
    let mut wide = b.setup;
    wide.landscape = true;
    b.paragraphs[1].paper = Some(wide.paper_mm100());
    b.runs.push(Run {
        at: 3,
        style: b.runs[0].style,
    });
    b.runs[0].style.tracking = 125;
    b.format(0..3, Format::Pitch(820)).unwrap();
    let bytes = encode(&b).unwrap();
    let r = decode(&bytes).unwrap();
    assert_eq!(r.paragraphs, b.paragraphs);
    assert_eq!(r.header, b.header);
    assert_eq!(r.footer, b.footer);
    assert_eq!(r.runs, b.runs);
    assert_eq!(encode(&r).unwrap(), bytes);
    let layout = crate::layout::Layout::new(&r).unwrap();
    assert_eq!(layout.pages.len(), 3);
    assert!(layout.pages[0].width < layout.pages[1].width);
    assert_eq!(layout.pages[0].width, layout.pages[2].width);
    let source = crate::render::Source::Draft(&r, &layout);
    if let Some(dir) = std::env::var_os("OPENJTD_TEST_OUTPUT") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::write(dir.join("sections.odt"), bytes).unwrap();
        std::fs::write(dir.join("sections.pdf"), source.pdf().unwrap()).unwrap();
    }
    assert!(!r.setup_at(2).landscape);
}
