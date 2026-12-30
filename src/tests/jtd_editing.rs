use super::*;

fn loaded(data: Vec<u8>) -> Loaded {
    Loaded {
        name: "Nihime-reading.jtd".into(),
        bytes: data.into(),
        #[cfg(not(target_arch = "wasm32"))]
        path: None,
    }
}

fn opening() -> Book {
    let mut b = Book::new(concat!(
        "春の朗読会\n",
        "봄 낭독회     /     Spring readings\n",
        "四月の土曜日、図書室で短い詩を読みます。日本語でも韓国語でも、お好きな言葉でご参加ください。聞くだけの方も歓迎します。\n",
        "4月12日　プログラム\n",
        "時間\t内容\t会場\n",
        "13:30\t開場・本の交換\t中庭\n",
        "14:00\t詩の朗読\t図書室\n",
        "15:00\t感想を語る会\t図書室\n",
        "\n",
        "持ち物\n",
        "詩集を一冊お持ちください。会場にも貸し出し用の本をご用意します。\n",
        "함께 읽고 싶은 시집이 있다면 한 권 가져오세요.\n",
        "ことばの会"
    ));
    b.header = "ことばの会　　春号".into();
    b.setup.numbers = true;
    b.setup.set_margins([2400, 2400, 2150, 1900]);
    for p in &mut b.paragraphs[4..=7] {
        p.table = 1;
        p.align = Align::Center;
    }
    b.paragraphs[3].align = Align::Center;
    b.paragraphs[1].after = 550;
    b.paragraphs[2].first = 450;
    b.paragraphs[2].after = 550;
    b.paragraphs[11].after = 450;
    b.paragraphs[12].align = Align::Right;
    for (row, size, color) in [
        (0, 28, 0x1c364d),
        (1, 12, 0x317164),
        (3, 14, 0x1c364d),
        (4, 12, 0x317164),
        (9, 16, 0x1c364d),
        (11, 12, 0x317164),
        (12, 11, 0x1c364d),
    ] {
        let range = b.row_text(row);
        b.format(range.clone(), Format::Size(size)).unwrap();
        b.format(range.clone(), Format::Ink(color)).unwrap();
        if matches!(row, 0 | 3 | 4 | 9) {
            b.format(range, Format::Bold).unwrap();
        }
    }
    let end = b.row_text(0).end;
    b.format(0..end, Format::Face(Family::Serif)).unwrap();
    let title = b.text.find("朗読会").unwrap();
    b.ruby.push(Ruby {
        base: title..end,
        reading: "ろうどくかい".into(),
        below: false,
    });
    let mut d = Draft::new("");
    d.apply(b, 0, 0).unwrap();
    let at = d.book().row_text(10).end;
    d.select(at, at);
    d.set_note("貸し出し用の本は、当日受付でお返しください。")
        .unwrap();
    d.book().clone()
}

pub(super) fn example(app: &mut Editor) -> Vec<u8> {
    act(app, Cmd::New);
    let b = opening();
    app.draft.apply(b.clone(), 0, 0).unwrap();
    app.layout = Layout::new(&b).unwrap();
    act(app, Cmd::Panel(Panel::JtdSave(true)));
    assert!(app.available(Cmd::Accept));
    let data = app.output(Output::SaveJtd).unwrap();
    let _ = app
        .saved(Output::SaveJtd, Ok(Some(loaded(data.clone()))))
        .unwrap();
    assert_eq!(app.draft.book(), &b);
    assert!(!app.draft.dirty() && app.saves_jtd());
    assert_eq!(app.output(Output::SaveJtd).unwrap(), data);
    let _ = app.perform(Pending::File(loaded(data.clone()))).unwrap();
    assert_eq!(app.draft.book(), &b);
    assert_eq!(app.mode, Mode::Edit);
    data
}

#[test]
fn save_a_copy_reopen_change_a_cell_and_undo() {
    let mut app = editor();
    let raw = example(&mut app);
    let initial = app.output(Output::Svg).unwrap();
    let start = app.draft.text().find("開場・本の交換").unwrap();
    app.draft.select(start, start + "開場・本の交換".len());
    app.insert("本の交換会").unwrap();
    assert!(app.draft.dirty());
    let copy = app.output(Output::SaveJtd).unwrap();
    assert_ne!(copy, raw);
    let (_, b) = DocumentFile::decode("copy.jtd".into(), &copy).unwrap();
    assert_eq!(app.draft.book(), &b);
    assert_ne!(app.output(Output::Svg).unwrap(), initial);
    act(&mut app, Cmd::Mode(Mode::Original));
    assert_eq!(app.output(Output::Svg).unwrap(), initial);
    let txt = String::from_utf8(app.output(Output::Text).unwrap()).unwrap();
    assert!(txt.contains("開場・本の交換"));
    act(&mut app, Cmd::Mode(Mode::Edit));
    act(&mut app, Cmd::Undo);
    assert_eq!(app.output(Output::SaveJtd).unwrap(), raw);
}

#[test]
fn save_dialog_catches_unsupported_styles_before_writing() {
    let mut app = editor();
    let sample = app.output(Output::SaveJtd).unwrap();
    assert_eq!(
        DocumentFile::decode("sample.jtd".into(), &sample)
            .unwrap()
            .1,
        *app.draft.book()
    );
    act(&mut app, Cmd::New);
    app.insert("sample").unwrap();
    app.draft.select(0, 6);
    // An opened ODT or an imported draft may already carry this format.
    let mut imported = app.draft.book().clone();
    imported.runs[0].style.strike = true;
    app.draft.apply(imported, 0, 6).unwrap();
    act(&mut app, Cmd::Panel(Panel::JtdSave(true)));
    assert!(!app.available(Cmd::Accept));
    assert!(matches!(
        app.output(Output::SaveJtd),
        Err(Problem::JtdDecoration)
    ));
    assert!(app.draft.dirty() && app.output(Output::Document).is_ok());
}

#[test]
fn save_mixed_content_with_a_picture_after_a_formatted_paragraph() {
    let mut app = editor();
    let _ = example(&mut app);
    let start = app.draft.text().find("開場・本の交換").unwrap();
    app.draft.select(start, start + "開場・本の交換".len());
    app.insert("本と詩集の交換会").unwrap();
    let end = app.draft.text().len();
    app.draft.select(end, end);
    app.insert("\n").unwrap();
    let raw = resvg::tiny_skia::Pixmap::new(80, 40)
        .unwrap()
        .encode_png()
        .unwrap();
    let _ = app
        .handle(Message::Loaded(
            Ok(Some(Loaded {
                name: "pic.png".into(),
                #[cfg(not(target_arch = "wasm32"))]
                path: None,
                bytes: raw.into(),
            })),
            true,
        ))
        .unwrap();
    let copy = app.output(Output::SaveJtd).unwrap();
    let (file, b) = DocumentFile::decode("copy.jtd".into(), &copy).unwrap();
    assert_eq!(app.draft.book(), &b);
    assert!(b.paragraphs.iter().any(|p| p.picture.is_some()));
    let new = nihime::source_copy::encode(&DocumentFile::example(), &b).unwrap();
    assert_eq!(copy, new);
    assert!(matches!(file.original_source(), Some(Source::Draft(..))));
}

#[test]
fn ordinary_save_starts_as_jtd_and_preserves_explicit_odt_choice() {
    let mut app = editor();
    for name in ["", "from-text.txt", "base.jtt", "template.jttc"] {
        if name.is_empty() {
            act(&mut app, Cmd::New);
            assert!(app.file.name.ends_with(".jtd"));
        } else {
            let data = if name.ends_with(".txt") {
                b"Hello".to_vec()
            } else {
                nihime::source_copy::create_jtd(&Book::new("Hello")).unwrap()
            };
            let _ = app
                .perform(Pending::File(Loaded {
                    name: name.to_owned(),
                    bytes: data.into(),
                    path: Some(PathBuf::from(name)),
                }))
                .unwrap();
        }
        assert!(app.saves_jtd());
        assert!(!app.saved_jtd);
        act(&mut app, Cmd::Mode(Mode::Edit));
        app.insert("日本語 서울").unwrap();
        key(&mut app, "KeyS", true, false, false);
        assert_eq!(app.panel, Some(Panel::JtdSave(true)));
        let bytes = app.output(Output::SaveJtd).unwrap();
        assert_eq!(&bytes[..8], &[208, 207, 17, 224, 161, 177, 26, 225]);
        let (_, again) = DocumentFile::decode("check.jtd".into(), &bytes).unwrap();
        assert_eq!(&again, app.draft.book());
        let _ = app.saved(Output::SaveJtd, Ok(Some(loaded(bytes)))).unwrap();
        assert!(app.saved_jtd && !app.draft.dirty());
        let odt = app.output(Output::Document).unwrap();
        let _ = app
            .saved(
                Output::Document,
                Ok(Some(Loaded {
                    name: "copy.odt".into(),
                    path: None,
                    bytes: odt.into(),
                })),
            )
            .unwrap();
        assert!(!app.saves_jtd() && !app.saved_jtd);
        assert!(
            app.menu_items(Panel::File)
                .iter()
                .any(|i| i.cmd == Cmd::Panel(Panel::JtdSave(true)))
        );
    }
}
#[test]
fn unsupported_rich_edits_do_not_change_a_normal_document() {
    let mut app = editor();
    act(&mut app, Cmd::New);
    app.insert("文字").unwrap();
    app.draft.select(0, 6);
    let b = app.draft.book().clone();
    assert_eq!(
        app.change(|d| {
            let mut foreign = b.clone();
            foreign.runs[0].style.strike = true;
            d.paste_package(&b.text, &nihime::odt::encode(&foreign)?)
        }),
        Err(Problem::JtdDecoration)
    );
    assert_eq!(app.draft.book(), &b);
    key(&mut app, "Enter", true, true, false);
    assert_eq!(app.draft.book(), &b);
    act(&mut app, Cmd::Undo);
    assert!(app.draft.text().is_empty());
}

#[test]
#[ignore = "requires controlled OPENJTD_FIXTURES"]
fn switching_modes_and_editing_does_not_move_the_next_native_cell() {
    let fixtures = std::path::PathBuf::from(std::env::var_os("OPENJTD_FIXTURES").unwrap());
    for name in ["table-1x3.jtd", "table-3x3.jtd", "table-cross-page.jtd"] {
        let raw = std::fs::read(fixtures.join(name)).unwrap();
        let mut app = editor();
        let _ = app.perform(Pending::File(loaded(raw.clone()))).unwrap();
        assert_eq!(app.mode, Mode::Original);
        let original = app.output(Output::Svg).unwrap();
        let point = |app: &Editor, name: &str| {
            let at = app.draft.text().find(name).unwrap();
            let (p, i) = app.layout.locate(at);
            let line = &app.layout.pages[p].lines[i];
            let xy = (line.x(at), line.center());
            assert_eq!(app.layout.hit(p, xy.0, xy.1), at);
            (p, xy)
        };
        app.set_mode(Mode::Edit).unwrap();
        let next = point(&app, "R01C02");
        let first = point(&app, "R01C01");
        assert!((first.1.0 * 25.4 / 96. - 37.5).abs() < 0.12);
        let start = app.draft.text().find("R01C01").unwrap();
        app.draft.select(start, start + 6);
        app.insert("X9").unwrap();
        assert_eq!(point(&app, "X9"), first);
        assert_eq!(point(&app, "R01C02"), next);
        let copy = app.output(Output::SaveJtd).unwrap();
        let (_, reopened) = DocumentFile::decode(name.to_string(), &copy).unwrap();
        assert_eq!(&reopened, app.draft.book());
        app.set_mode(Mode::Preview).unwrap();
        assert_eq!(point(&app, "R01C02"), next);
        app.set_mode(Mode::Original).unwrap();
        assert_eq!(app.output(Output::Svg).unwrap(), original);
        app.set_mode(Mode::Edit).unwrap();
        act(&mut app, Cmd::Undo);
        assert_eq!(app.output(Output::SaveJtd).unwrap(), raw);
    }
}
