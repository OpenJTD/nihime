use super::*;
mod jtd_editing;
use iced::{
    Color, Font, Pixels, Rectangle, Renderer,
    advanced::{Layout as WidgetLayout, Shell, clipboard, input_method, layout, mouse, widget},
};
fn editor() -> Editor {
    let (mut app, _) = Editor::boot();
    app.prefs = Preferences::default();
    app.prefs.language = Some(Language::Ko);
    app.notice = None;
    app
}
fn act(app: &mut Editor, cmd: Cmd) {
    let _ = app.command(cmd).unwrap();
}
fn key(app: &mut Editor, code: &str, primary: bool, shift: bool, alt: bool) {
    let _ = app.handle_key(code, primary, shift, alt, None).unwrap();
}

#[test]
fn opening_senryu_accepts_windows_line_endings() {
    let lf = document::normalize(document::EXAMPLE);
    let crlf = lf.replace('\n', "\r\n");
    assert_eq!(opening_senryu(&crlf).unwrap(), opening_senryu(&lf).unwrap());
}

#[test]
fn opening_senryu_has_ruby_only_on_the_signature_and_a_clean_history() {
    let app = editor();
    let book = app.draft.book();
    assert_eq!(app.file.name, "一姫二太郎.jtd");
    assert!(book.setup.vertical);
    assert_eq!(
        book.text,
        "一姫二太郎\n\n一太郎\n続いて二姫\nこれもあり\n\n御眞"
    );
    assert!(!app.draft.dirty() && !app.draft.can_undo());
    assert_eq!(book.ruby.len(), 1);
    let ruby = &book.ruby[0];
    assert_eq!(&book.text[ruby.base.clone()], "御眞");
    assert_eq!(ruby.reading, "みこと");
    assert!(book.runs.iter().all(|run| run.style.color == 0));
    assert!(app.saves_jtd());
    assert_eq!(app.file.export_name("jtd"), "一姫二太郎.jtd");
    assert!(!ruby.below);
    let odt = app.output(Output::Document).unwrap();
    let reopened = nihime::odt::decode(&odt).unwrap();
    assert_eq!(reopened.ruby, book.ruby);
    assert_eq!(reopened.text, book.text);
    {
        let bytes = app.output(Output::SaveJtd).unwrap();
        let (_, reopened) = DocumentFile::decode("一姫二太郎.jtd".into(), &bytes).unwrap();
        assert_eq!(&reopened, book);
    }
}

#[test]
fn ime_conversion_and_cancellation_through_the_live_widget() {
    let mut app = editor();
    act(&mut app, Cmd::New);
    let renderer = Renderer::new(Font::with_name(Family::Sans.name()), Pixels(16.));
    let mut tree = widget::Tree::new(app.view().as_widget());
    let bounds = Rectangle::with_size(INITIAL);
    let mut dispatch = |app: &mut Editor, event: input_method::Event| {
        let mut messages = Vec::new();
        {
            let mut root = app.view();
            tree.diff(root.as_widget());
            let root = root.as_widget_mut();
            let node = root.layout(&mut tree, &renderer, &layout::Limits::new(INITIAL, INITIAL));
            root.update(
                &mut tree,
                &Event::InputMethod(event),
                WidgetLayout::new(&node),
                mouse::Cursor::Unavailable,
                &renderer,
                &mut clipboard::Null,
                &mut Shell::new(&mut messages),
                &bounds,
            );
        }
        for m in messages {
            let _ = app.update(m);
        }
    };
    use input_method::Event as Ime;
    dispatch(&mut app, Ime::Opened);
    dispatch(&mut app, Ime::Preedit("に".into(), Some(3..3)));
    dispatch(&mut app, Ime::Preedit("にほん".into(), Some(9..9)));
    assert!(app.composing && app.draft.text().is_empty() && !app.draft.dirty());
    dispatch(&mut app, Ime::Preedit("".into(), None));
    dispatch(&mut app, Ime::Commit("日本".into()));
    dispatch(&mut app, Ime::Preedit("한".into(), None));
    dispatch(&mut app, Ime::Closed);
    assert_eq!(app.draft.text(), "日本");
    assert_eq!(app.draft.characters, 2);
    act(&mut app, Cmd::Undo);
    assert_eq!(app.draft.text(), "");
    act(&mut app, Cmd::Redo);
    assert_eq!(app.draft.text(), "日本");
}
#[test]
fn invalid_import_cancel_and_exports_keep_unsaved_draft() {
    let mut app = editor();
    act(&mut app, Cmd::New);
    app.insert("春 서울").unwrap();
    act(&mut app, Cmd::Quit);
    assert!(app.pending.is_some());
    act(&mut app, Cmd::Close);
    assert!(app.pending.is_none());
    let bad = Loaded {
        name: "invalid.jtd".into(),
        bytes: Arc::from([0u8; 128]),
        path: None,
    };
    let _ = app.update(Message::Loaded(Ok(Some(bad)), false));
    let _ = app.update(Message::Do(Cmd::Discard));
    assert!(matches!(
        app.notice,
        Some(Notice::Problem(Problem::InvalidJtd))
    ));
    assert_eq!(app.draft.text(), "春 서울");
    let _ = app
        .saved(
            Output::Text,
            Ok(Some(Loaded {
                name: "x.txt".into(),
                path: None,
                bytes: app.output(Output::Text).unwrap().into(),
            })),
        )
        .unwrap();
    assert!(app.draft.dirty());
    act(&mut app, Cmd::New);
    act(&mut app, Cmd::Discard);
    assert_eq!(app.draft.text(), "");
    assert!(!app.draft.dirty() && !app.draft.can_undo());
}
#[test]
fn shortcuts_format_multilingual_text_table_breaks_and_history() {
    let mut app = editor();
    act(&mut app, Cmd::New);
    for lang in Language::ALL {
        act(&mut app, Cmd::Language(Some(lang)));
        assert!(app.file.name.starts_with(lang.untitled()));
    }
    app.insert("서울 京都 Hello").unwrap();
    key(&mut app, "KeyA", true, false, false);
    key(&mut app, "KeyB", true, false, false);
    key(&mut app, "KeyC", false, true, true);
    assert!(app.draft.style().bold);
    assert_eq!(app.para().align, Align::Center);
    key(&mut app, "End", true, false, false);
    key(&mut app, "Enter", true, false, false);
    app.insert("table").unwrap();
    assert_eq!(app.layout.pages.len(), 2);
    act(&mut app, Cmd::Panel(Panel::InsertTable));
    act(&mut app, Cmd::Accept);
    app.insert("ячейка").unwrap();
    key(&mut app, "Tab", false, false, false);
    app.insert("項目").unwrap();
    assert_eq!(app.draft.cell().unwrap().col, 1);
    act(&mut app, Cmd::Table(TableEdit::DeleteColumn));
    assert!(!app.draft.text().contains("項目"));
    key(&mut app, "KeyZ", true, false, false);
    assert!(app.draft.text().contains("項目"));
    let bytes = app.output(Output::Document).unwrap();
    let _ = app
        .perform(Pending::File(Loaded {
            name: "test.odt".into(),
            bytes: bytes.into(),
            path: None,
        }))
        .unwrap();
    assert!(app.direct);
    assert_eq!(app.layout.pages.len(), 2);
    assert_eq!(app.draft.book().paragraphs[0].align, Align::Center);
    act(&mut app, Cmd::Pages(2));
    assert_eq!(app.scene().visible(), 0..2);
    act(&mut app, Cmd::Pages(4));
    assert!(app.scene().scale < 0.5);
    app.needle = "Hello".into();
    app.replace = "Hello again".into();
    act(&mut app, Cmd::ReplaceAll);
    assert!(app.draft.text().contains("Hello again"));
}
#[test]
fn disabled_commands_cannot_destroy_text_and_oversize_edits_rollback() {
    let mut app = editor();
    act(&mut app, Cmd::New);
    app.insert("a👨‍👩‍👧‍👦").unwrap();
    key(&mut app, "Backspace", false, false, false);
    assert_eq!(app.draft.text(), "a");
    let before = app.draft.text().to_owned();
    assert!(app.change(|d| d.insert_table(101, 2)).is_err());
    assert_eq!(app.draft.text(), before);
    act(&mut app, Cmd::Mode(Mode::Preview));
    key(&mut app, "Backspace", false, false, false);
    act(&mut app, Cmd::PageBreak);
    assert_eq!(app.draft.text(), before);
    act(&mut app, Cmd::Close);
    assert_eq!(app.mode, Mode::Edit);
}
#[test]
fn preference_palette_is_bounded_unique_and_ordered() {
    let mut prefs = Preferences::default();
    for n in 0..9 {
        prefs.use_color(n);
    }
    prefs.use_color(5);
    assert_eq!(prefs.colors, [5, 8, 7, 6, 4, 3, 2]);
}
#[test]
#[ignore = "set OPENJTD_TEST_OUTPUT to render an offscreen editor sample"]
fn offscreen_editor() {
    use iced::advanced::{graphics, renderer};
    use resvg::tiny_skia::{Mask, Pixmap};
    use std::borrow::Cow;
    let dir = PathBuf::from(std::env::var_os("OPENJTD_TEST_OUTPUT").unwrap());
    {
        let mut fonts = graphics::text::font_system().write().unwrap();
        for bytes in [fonts::JAPANESE, fonts::KOREAN] {
            fonts.load_font(Cow::Borrowed(bytes));
        }
    }
    let mut app = editor();
    let sample = std::env::var("OPENJTD_SCREEN").unwrap_or_else(|_| "desktop".into());
    app.system_language =
        Language::detect(&std::env::var("OPENJTD_LANG").unwrap_or_else(|_| "ko".into()));
    app.prefs.language = None;
    app.prefs.theme = if std::env::var_os("OPENJTD_DARK").is_some() {
        Appearance::Dark
    } else {
        Appearance::Light
    };
    let w = std::env::var("OPENJTD_WIDTH")
        .ok()
        .and_then(|n| n.parse::<u32>().ok())
        .unwrap_or(1220)
        .clamp(360, 1500);
    let h = if w < 700 { 700 } else { 830 };
    let size = Size::new(w as f32, h as f32);
    let _ = app.update(Message::Size(size));
    match sample.as_str() {
        "writing" | "navigator" | "typesetting" | "verticaljtd" => {
            let mut d = Draft::new(
                "春の散歩道\n\n三月の終わり、京都の小さな町を歩きました。\n川沿いの桜は、もうすぐ満開です。橋の向こうから\n自転車のベルが聞こえ、花びらが一枚、水面に落ちました。\n\n駅前の喫茶店は、朝の10時に開きます。\n次の休日には、ここで手紙を書こうと思います。\n\n　四月二日　　京都にて",
            );
            d.select(0, 0);
            d.format(Format::Style(1)).unwrap();
            let start = d.text().find("京都").unwrap();
            d.select(start, start + 6);
            d.set_reading("きょうと").unwrap();
            let at = d.text().find("満開").unwrap();
            d.select(at, at + 6);
            d.format(Format::Ink(0x9c3859)).unwrap();
            let at = d.text().find("10").unwrap();
            let mut book = d.book().clone();
            book.setup.vertical = true;
            book.setup.margin = 24;
            book.format(0..book.text.len(), Format::Face(Family::Serif))
                .unwrap();
            d.apply(book, at, at + 2).unwrap();
            d.format(Format::DigitPair).unwrap();
            d.select(0, 0);
            app.layout = Layout::new(d.book()).unwrap();
            app.draft = d;
            app.draft.mark_saved();
            app.refresh_width();
            if sample == "verticaljtd" {
                let bytes = app.output(Output::SaveJtd).unwrap();
                let (file, reopened) =
                    DocumentFile::decode("Nihime-vertical.jtd".into(), &bytes).unwrap();
                assert_eq!(&reopened, app.draft.book());
                assert!(matches!(file.original_source(), Some(Source::Draft(..))));
                std::fs::write(dir.join("Nihime-vertical.jtd"), bytes).unwrap();
                std::fs::write(
                    dir.join("Nihime-vertical.pdf"),
                    app.output(Output::Pdf).unwrap(),
                )
                .unwrap();
            }
            if sample == "writing" {
                let odt = app.output(Output::Document).unwrap();
                let reopened = nihime::odt::decode(&odt).unwrap();
                assert!(reopened.setup.vertical);
                assert_eq!(reopened.ruby, app.draft.book().ruby);
                assert_eq!(reopened.style(at).combine, Combine::Letters);
                std::fs::write(dir.join("Nihime-vertical.odt"), odt).unwrap();
                std::fs::write(
                    dir.join("Nihime-vertical.pdf"),
                    app.output(Output::Pdf).unwrap(),
                )
                .unwrap();
            }
            if sample == "navigator" {
                act(&mut app, Cmd::Panel(Panel::Navigate))
            }
            if sample == "typesetting" {
                act(&mut app, Cmd::Panel(Panel::Writing))
            }
        }
        "fonts" | "fontsearch" => {
            act(&mut app, Cmd::Panel(Panel::Face));
            if sample == "fontsearch" {
                let _ = app.update(Message::FontFilter("gothic".into()));
            }
        }
        "reading" | "cells" | "jdtsave" | "sourcepage" => {
            let data = jtd_editing::example(&mut app);
            if sample == "reading" {
                std::fs::write(dir.join("Nihime-reading.jtd"), data).unwrap();
                let raw = Source::Original(app.file.original.as_ref().unwrap());
                std::fs::write(dir.join("engine.svg"), raw.svg(0).unwrap()).unwrap();
                std::fs::write(
                    dir.join("engine.png"),
                    raw.raster(0, 1090).unwrap().png().unwrap(),
                )
                .unwrap();
                std::fs::write(
                    dir.join("Nihime-reading.pdf"),
                    app.output(Output::Pdf).unwrap(),
                )
                .unwrap();
                std::fs::write(
                    dir.join("page.png"),
                    app.source().raster(0, 1090).unwrap().png().unwrap(),
                )
                .unwrap();
            }
            match sample.as_str() {
                "cells" => {
                    let at = app.draft.book().row_text(4).start;
                    app.draft.select(at, at);
                    act(&mut app, Cmd::Panel(Panel::Table))
                }
                "jdtsave" => act(&mut app, Cmd::SaveAs),
                "sourcepage" => act(&mut app, Cmd::Mode(Mode::Original)),
                _ => {}
            }
        }
        "colors" => act(&mut app, Cmd::Panel(Panel::Ink)),
        "settings" => act(&mut app, Cmd::Panel(Panel::Setup)),
        "preferences" => act(&mut app, Cmd::Panel(Panel::Settings)),
        "file" => act(&mut app, Cmd::Panel(Panel::File)),
        "search" => act(&mut app, Cmd::Panel(Panel::Replace)),
        _ => {}
    }
    let mut renderer = Renderer::new(Font::with_name(Family::Sans.name()), Pixels(16.));
    let mut tree = widget::Tree::new(app.view().as_widget());
    let bounds = Rectangle::with_size(size);
    let frame = |root: &mut iced::Element<'_, Message>, tree: &mut widget::Tree| {
        tree.diff(root.as_widget());
        let node = root
            .as_widget_mut()
            .layout(tree, &renderer, &layout::Limits::new(size, size));
        let mut messages = Vec::new();
        root.as_widget_mut().update(
            tree,
            &Event::Window(window::Event::RedrawRequested(iced::time::Instant::now())),
            WidgetLayout::new(&node),
            mouse::Cursor::Unavailable,
            &renderer,
            &mut clipboard::Null,
            &mut Shell::new(&mut messages),
            &bounds,
        );
        (node, messages)
    };

    // Measure the viewport with the live widget. The second redraw picks up
    // the new size and button states without baking toolbar heights into tests.
    let (_, messages) = frame(&mut app.view(), &mut tree);
    for msg in messages {
        if let Message::Area(_) = msg {
            let _ = app.update(msg);
        }
    }
    let mut root = app.view();
    let (node, _) = frame(&mut root, &mut tree);
    root.as_widget().draw(
        &tree,
        &mut renderer,
        &if app.dark() {
            Theme::Dark
        } else {
            Theme::Light
        },
        &renderer::Style {
            text_color: if app.dark() {
                Color::WHITE
            } else {
                Color::BLACK
            },
        },
        WidgetLayout::new(&node),
        mouse::Cursor::Unavailable,
        &bounds,
    );
    let mut pixels = Pixmap::new(w, h).unwrap();
    let mut mask = Mask::new(w, h).unwrap();
    let viewport = graphics::Viewport::with_physical_size(Size::new(w, h), 1.);
    renderer.draw(
        &mut pixels.as_mut(),
        &mut mask,
        &viewport,
        &[bounds],
        Color::WHITE,
    );
    assert!(pixels.pixels().iter().filter(|p| p.red() < 145).count() > 2000);
    assert!(sample.chars().all(|c| c.is_ascii_alphanumeric()));
    // The software surface is BGRA on little-endian desktops.
    #[cfg(target_endian = "little")]
    for p in pixels.data_mut().chunks_exact_mut(4) {
        p.swap(0, 2);
    }
    pixels.save_png(dir.join(format!("{sample}.png"))).unwrap();
}

#[test]
fn select_picture_by_position_resize_align_reopen_and_remove() {
    let mut app = editor();
    act(&mut app, Cmd::New);
    let raw = resvg::tiny_skia::Pixmap::new(180, 60)
        .unwrap()
        .encode_png()
        .unwrap();
    let _ = app
        .handle(Message::Loaded(
            Ok(Some(Loaded {
                name: "pic.png".into(),
                path: None,
                bytes: raw.into(),
            })),
            true,
        ))
        .unwrap();
    for zoom in [Zoom::Percent(100), Zoom::Auto] {
        act(&mut app, Cmd::Zoom(zoom));
        let scene = app.scene();
        let frame = scene.paper(0);
        let pic = &app.layout.pages[0].images[0];
        // Click the same location on the sheet at both scales.
        let point = Point::new(
            frame.x + (pic.x + 10.) * scene.scale,
            frame.y + (pic.y + 12.) * scene.scale,
        );
        app.draft.select(0, 0);
        app.point(point, false, 1).unwrap();
        assert!(app.draft.selected_image().is_some(), "{zoom:?}");
    }
    act(&mut app, Cmd::ResizeImage(-1));
    act(&mut app, Cmd::Format(Format::AlignCenter));
    let bytes = app.output(Output::Document).unwrap();
    let reopened = nihime::odt::decode(&bytes).unwrap();
    assert_eq!(reopened.paragraphs[0].align, Align::Center);
    assert_eq!(
        reopened.paragraphs[0]
            .picture
            .as_ref()
            .unwrap()
            .display_width,
        150
    );
    act(&mut app, Cmd::Clear);
    assert!(app.layout.pages[0].images.is_empty());
    act(&mut app, Cmd::Undo);
    assert_eq!(app.layout.pages[0].images.len(), 1);
}

#[test]
fn narrow_editing_keeps_real_paper_and_spread_navigation() {
    let mut app = editor();
    let before = app.layout.pages.len();
    let _ = app.update(Message::Area(Size::new(360., 570.)));
    assert_eq!(app.scene().percent(), 100);
    assert!(app.visible_layout().width < 360.);
    assert!(app.layout.width > 790.);
    assert_eq!(before, app.layout.pages.len());
    act(&mut app, Cmd::Mode(Mode::Preview));
    assert!(app.visible_layout().width > 790.);
    act(&mut app, Cmd::Mode(Mode::Edit));
    act(&mut app, Cmd::New);
    for i in 1..=5 {
        if i > 1 {
            act(&mut app, Cmd::PageBreak);
        }
        app.insert(&i.to_string()).unwrap();
    }
    act(&mut app, Cmd::Mode(Mode::Preview));
    act(&mut app, Cmd::Pages(2));
    app.go(0);
    for index in 1..5 {
        act(&mut app, Cmd::Navigate(1));
        assert_eq!(app.active_page(), index);
    }
    act(&mut app, Cmd::Pages(4));
    app.go(0);
    act(&mut app, Cmd::Navigate(1));
    assert_eq!(app.active_page(), 1);
}

#[test]
fn menus_and_readings_keep_the_selection_and_isolate_the_clipboard() {
    let mut app = editor();
    act(&mut app, Cmd::New);
    app.insert("東京の春").unwrap();
    app.draft.select(0, 6);
    key(&mut app, "F10", false, false, false);
    assert_eq!(app.panel, Some(Panel::More));
    for _ in 0..4 {
        key(&mut app, "ArrowDown", false, false, false);
    }
    key(&mut app, "Enter", false, false, false);
    assert_eq!(app.panel, Some(Panel::Format));
    act(&mut app, Cmd::Panel(Panel::Ink));
    key(&mut app, "ArrowDown", false, false, false);
    key(&mut app, "ArrowRight", false, false, false);
    key(&mut app, "Space", false, false, false);
    assert_eq!(app.draft.selected(), "東京");
    assert_eq!(app.draft.style().color, menus::SWATCHES[1]);
    key(&mut app, "KeyR", false, false, true);
    let _ = app.update(Message::Value(Field::Reading, "とうきょう".into()));
    act(&mut app, Cmd::Accept);
    app.draft.select(3, 3);
    key(&mut app, "KeyR", false, false, true);
    assert_eq!(app.reading, "とうきょう");
    assert_eq!(app.draft.selected(), "東京");
    act(&mut app, Cmd::Close);
    assert_eq!(app.output(Output::Text).unwrap(), "東京の春".as_bytes());
    let mut d = Draft::new("見出し\n");
    d.select(d.text().len(), d.text().len());
    d.paste_package(app.draft.selected(), &app.draft.copy_package().unwrap())
        .unwrap();
    assert_eq!(d.book().ruby.len(), 1);
    assert_eq!(d.book().style("見出し\n".len()).color, menus::SWATCHES[1]);
}

#[test]
fn wide_sheet_zoom_is_view_only_and_styles_follow_the_selection() {
    let mut app = editor();
    let text = app.draft.text().to_string();
    let paper = app.layout.width;
    let _ = app.update(Message::Area(Size::new(1220., 700.)));
    assert_eq!(app.scene().percent(), 120);
    act(&mut app, Cmd::Zoom(Zoom::Percent(100)));
    assert_eq!(app.scene().percent(), 100);
    assert_eq!(app.layout.width, paper);
    assert!(!app.draft.dirty());

    act(&mut app, Cmd::Format(Format::Style(2)));
    let items = app.menu_items(Panel::Style);
    assert!(items[2].selected);
    assert_eq!(items.iter().filter(|item| item.selected).count(), 1);
    act(&mut app, Cmd::Format(Format::AlignCenter));
    assert!(
        !app.menu_items(Panel::Style)
            .iter()
            .any(|item| item.selected)
    );
    assert_eq!(app.draft.text(), text);
}

#[test]
fn language_setting_follows_system_unless_explicit_and_preserves_selection() {
    let mut app = editor();
    app.prefs = Preferences::default();
    for (tag, expected) in [
        ("ko-KR", Language::Ko),
        ("ja_JP", Language::Ja),
        ("en-GB", Language::En),
        ("de-DE", Language::En),
        ("", Language::En),
    ] {
        app.system_language = Language::detect(tag);
        assert_eq!(app.lang(), expected);
        let product = match expected {
            Language::Ko => "니히메",
            Language::En => "Nihime",
            Language::Ja => "二姫",
        };
        assert_eq!(app.title(), format!("{} — {product}", app.file.name));
    }
    let old: Preferences = serde_json::from_str(r#"{"language":"ja","tools":false}"#).unwrap();
    assert_eq!(old.language, Some(Language::Ja));
    assert!(!old.tools);
    act(&mut app, Cmd::New);
    app.insert("京都 Seoul").unwrap();
    app.draft.select(0, "京都".len());
    key(&mut app, "Comma", true, false, false);
    assert_eq!(app.panel, Some(Panel::Settings));
    let options = app.menu_items(Panel::Settings);
    assert!(options[0].selected);
    assert!(options[1..=3].iter().all(|item| !item.selected));
    act(&mut app, Cmd::Language(Some(Language::Ja)));
    assert_eq!(app.panel, Some(Panel::Settings));
    assert_eq!(app.lang(), Language::Ja);
    assert_eq!(app.file.name, "無題.jtd");
    assert_eq!(app.title(), format!("● {} — 二姫", app.file.name));
    let saved = serde_json::to_string(&app.prefs).unwrap();
    let reopened: Preferences = serde_json::from_str(&saved).unwrap();
    assert_eq!(reopened.language, Some(Language::Ja));
    key(&mut app, "Home", false, false, false);
    key(&mut app, "Enter", false, false, false);
    assert_eq!(app.prefs.language, None);
    assert_eq!(app.lang(), prefs::system_language());
    act(&mut app, Cmd::Theme(Appearance::Dark));
    let auto = serde_json::to_value(&app.prefs).unwrap();
    assert!(auto.get("language").is_none());
    key(&mut app, "Escape", false, false, false);
    assert!(app.panel.is_none());
    assert_eq!(app.draft.selected(), "京都");
    assert_eq!(app.draft.text(), "京都 Seoul");
}

#[cfg(target_os = "macos")]
#[test]
fn mac_menu_uses_settings_and_a_readable_window_mark() {
    let app = editor();
    assert_eq!(apple::resolve(&app, 3), Some(Cmd::Panel(Panel::Settings)));
    let mark = resvg::tiny_skia::Pixmap::decode_png(&render::window_mark_png()).unwrap();
    assert_eq!((mark.width(), mark.height()), (72, 72));
    assert!(
        mark.pixels()
            .iter()
            .any(|p| p.alpha() == 255 && p.blue() > p.red())
    );
}

#[test]
fn navigation_keyboard_writing_and_edited_output() {
    let mut app = editor();
    act(&mut app, Cmd::New);
    app.insert("東京12\n来年").unwrap();
    app.draft.select(0, 6);
    key(&mut app, "KeyR", false, false, true);
    app.reading = "とうきょう".into();
    app.below = true;
    act(&mut app, Cmd::Accept);
    act(&mut app, Cmd::Direction(true));
    app.draft.select(6, 8);
    key(&mut app, "KeyT", false, true, true);
    assert_eq!(app.draft.book().style(6).combine, Combine::Letters);
    app.draft.select(8, 8);
    key(&mut app, "KeyF", true, false, true);
    app.note = "日本の首都".into();
    act(&mut app, Cmd::Accept);
    key(&mut app, "F8", false, false, false);
    assert_eq!(app.panel, Some(Panel::Navigate));
    key(&mut app, "Home", false, false, false);
    key(&mut app, "Enter", false, false, false);
    assert_eq!(app.draft.selected(), "東京");
    key(&mut app, "KeyE", true, true, false);
    assert_eq!(app.panel, Some(Panel::Exports));
    act(&mut app, Cmd::Close);
    let saved = app.output(Output::Document).unwrap();
    assert_eq!(&nihime::odt::decode(&saved).unwrap(), app.draft.book());
    for output in [Output::Markdown, Output::Html] {
        let data = String::from_utf8(app.output(output).unwrap()).unwrap();
        assert!(data.contains("<rt>とうきょう</rt>") && data.contains("日本の首都"));
    }
    assert!(app.output(Output::Svg).unwrap().starts_with(b"<svg"));
    assert!(app.output(Output::Png).unwrap().starts_with(b"\x89PNG"));
    assert!(app.output(Output::Json).is_err());
    assert!(app.output(Output::Pdf).unwrap().starts_with(b"%PDF-"));
}

#[test]
#[ignore = "requires controlled OPENJTD_FIXTURES"]
fn storage_keeps_container_and_directory_ids_separate() {
    use navigator::Target;
    let dir = PathBuf::from(std::env::var_os("OPENJTD_FIXTURES").unwrap());
    let mut app = editor();
    for name in ["ruby-footnote.jtd", "template-jttc.jttc"] {
        let bytes = std::fs::read(dir.join(name)).unwrap();
        let _ = app
            .perform(Pending::File(Loaded {
                name: name.into(),
                bytes: bytes.clone().into(),
                path: None,
            }))
            .unwrap();
        act(&mut app, Cmd::Panel(Panel::Navigate));
        act(&mut app, Cmd::Section(Section::Details));
        key(&mut app, "Home", false, false, false);
        key(&mut app, "Enter", false, false, false);
        assert_eq!(app.nav.section, Section::Storage);
        assert_eq!(app.output(Output::Container(0)).unwrap(), bytes);
        let doc = app.file.original.as_ref().unwrap().document();
        let last = doc.source_containers().len() - 1;
        if name.ends_with("jttc") {
            assert!(last > 0);
            assert_ne!(app.output(Output::Container(last)).unwrap(), bytes);
        }
        let body = doc
            .raw_streams()
            .iter()
            .find(|s| s.name().ends_with("DocumentText"))
            .unwrap();
        let output = app
            .nav
            .entries
            .iter()
            .find_map(|row| match row.target {
                Target::Extract(fmt @ Output::Stream(index, _))
                    if index == last && row.value.ends_with("/DocumentText") =>
                {
                    Some(fmt)
                }
                _ => None,
            })
            .unwrap();
        assert_eq!(app.output(output).unwrap(), body.bytes());
        assert_eq!(
            app.output(Output::Stream(last, usize::MAX)),
            Err(Problem::Stream)
        );
        assert!(app.output(Output::Container(last + 1)).is_err());
        key(&mut app, "Backspace", false, false, false);
        assert_eq!(app.nav.section, Section::Details);
        assert_eq!(app.mode, Mode::Original);
        assert!(!app.draft.dirty());
    }
}

#[test]
#[ignore = "requires controlled OPENJTD_FIXTURES"]
fn navigate_and_export_original_separately_from_the_draft() {
    let dir = PathBuf::from(std::env::var_os("OPENJTD_FIXTURES").unwrap());
    let mut app = editor();
    let open = |app: &mut Editor, file: &str| {
        let _ = app
            .perform(Pending::File(Loaded {
                name: file.into(),
                bytes: std::fs::read(dir.join(file)).unwrap().into(),
                path: None,
            }))
            .unwrap();
        assert_eq!(app.mode, Mode::Original);
        act(app, Cmd::Panel(Panel::Navigate));
    };
    open(&mut app, "pages-mixed-section.jtd");
    for view in [Mode::Original, Mode::Edit, Mode::Preview] {
        app.set_mode(view).unwrap();
        let s = app.scene();
        assert_eq!(s.count, 3);
        let [a, b, c] = [0, 1, 2].map(|i| s.paper(i));
        assert!(a.height > a.width && b.width > b.height && c.height > c.width);
        assert!((c.y - (b.y + b.height + s.gap)).abs() < 0.05);
    }
    open(&mut app, "table-of-contents.jtd");
    assert_eq!(app.nav.section, Section::Contents);
    act(&mut app, Cmd::Section(Section::Body));
    let exact = app.output(Output::SourceText).unwrap();
    assert!(
        app.nav
            .entries
            .iter()
            .any(|item| item.value.contains("PAGE-A"))
    );
    assert_ne!(exact, app.output(Output::Text).unwrap());
    assert_eq!(app.mode, Mode::Original);
    act(&mut app, Cmd::Section(Section::Contents));
    let page = app
        .nav
        .entries
        .iter()
        .position(|e| matches!(e.target, navigator::Target::Original(1)))
        .unwrap();
    act(&mut app, Cmd::Visit(page));
    assert_eq!(app.active_page(), 1);
    for fmt in [Output::Text, Output::Html, Output::Markdown, Output::Json] {
        let bytes = app.output(fmt).unwrap();
        let data = std::str::from_utf8(&bytes).unwrap();
        assert!(data.contains("PAGE-A"), "{fmt:?}");
        if fmt == Output::Json {
            let _: serde_json::Value = serde_json::from_str(data).unwrap();
        }
    }
    assert!(app.output(Output::SourcePdf).unwrap().starts_with(b"%PDF-"));
    act(&mut app, Cmd::Mode(Mode::Edit));
    app.insert("EditedX").unwrap();
    assert_eq!(exact, app.output(Output::SourceText).unwrap());
    for fmt in [Output::Text, Output::Html, Output::Markdown] {
        assert!(
            String::from_utf8(app.output(fmt).unwrap())
                .unwrap()
                .contains("EditedX")
        );
    }
    act(&mut app, Cmd::Mode(Mode::Original));
    assert!(
        !String::from_utf8(app.output(Output::Html).unwrap())
            .unwrap()
            .contains("EditedX")
    );
    for name in [
        "equation-native.jtd",
        "ruby-footnote.jtd",
        "image-inline.jtd",
        "shapes-fill.jtd",
        "fields-bookmark-link.jtd",
        "table-2x5.jtd",
    ] {
        open(&mut app, name);
        for sec in [Section::Details, Section::Objects] {
            act(&mut app, Cmd::Section(sec));
            assert!(!app.nav.entries.is_empty(), "{name}: {sec:?}");
        }
        if name == "image-inline.jtd" {
            let old = app.draft.text().to_owned();
            app.draft.select(0, old.len());
            let i = app
                .nav
                .entries
                .iter()
                .position(|e| matches!(e.target, navigator::Target::Picture(..)))
                .unwrap();
            act(&mut app, Cmd::Visit(i));
            assert_eq!(app.mode, Mode::Edit);
            assert_eq!(app.draft.text().matches('\u{fffc}').count(), 2);
            assert!(app.draft.text().starts_with(&old));
            act(&mut app, Cmd::Undo);
            assert_eq!(app.draft.text(), old);
        }
        if name == "equation-native.jtd" {
            let i = app
                .nav
                .entries
                .iter()
                .position(|e| matches!(e.target, navigator::Target::Text(_)))
                .unwrap();
            act(&mut app, Cmd::Visit(i));
            assert!(app.draft.dirty() && app.mode == Mode::Edit);
            act(&mut app, Cmd::Undo);
            assert!(!app.draft.dirty())
        }
    }
    open(&mut app, "ruby-footnote.jtd");
    act(&mut app, Cmd::Section(Section::Sheets));
    let i = app
        .nav
        .entries
        .iter()
        .position(|e| matches!(e.target, navigator::Target::Sheet(_)))
        .unwrap();
    act(&mut app, Cmd::Visit(i));
    assert!(app.draft.text().contains("日本語"));
    assert_eq!(app.mode, Mode::Edit);
    assert!(app.archive.is_some() && app.file.original.is_none());
    app.insert("test").unwrap();
    act(&mut app, Cmd::Panel(Panel::Navigate));
    act(&mut app, Cmd::Section(Section::Sheets));
    act(&mut app, Cmd::Visit(i));
    assert_eq!(app.panel, Some(Panel::Confirm));
    assert!(app.draft.text().contains("test"));
}

#[test]
fn image_bounds_and_link_changes_share_undo_and_cancel() {
    let mut app = editor();
    act(&mut app, Cmd::New);
    app.insert("前後").unwrap();
    app.draft.select(3, 3);
    let bytes = resvg::tiny_skia::Pixmap::new(100, 50)
        .unwrap()
        .encode_png()
        .unwrap();
    let _ = app
        .handle(Message::InlineImage(Ok(Some(Loaded {
            name: "test.png".into(),
            path: None,
            bytes: bytes.into(),
        }))))
        .unwrap();
    assert_eq!(app.draft.text(), "前\u{fffc}後");
    assert!(app.draft.selected_image().is_some());
    act(&mut app, Cmd::Panel(Panel::Picture));
    let frame = Frame {
        placement: Placement::Wrap,
        offset: [1512, 820],
        gap: 160,
    };
    let _ = app.update(Message::Frame(frame));
    act(&mut app, Cmd::Accept);
    assert_eq!(app.draft.selected_image().unwrap().frame, frame);
    act(&mut app, Cmd::Undo);
    assert_eq!(
        app.draft.selected_image().unwrap().frame.placement,
        Placement::Inline
    );
    act(&mut app, Cmd::New);
    act(&mut app, Cmd::Discard);
    key(&mut app, "KeyJ", false, false, true);
    assert!(app.panel.is_none());
    app.insert("前\n後").unwrap();
    app.draft.select(0, 3);
    key(&mut app, "KeyK", true, false, false);
    app.url = "file:///tmp/document".into();
    assert!(matches!(app.command(Cmd::Accept), Err(Problem::Link)));
    assert!(app.draft.book().references.is_empty());
    app.url = "https://example.com/?k=1&text=a".into();
    act(&mut app, Cmd::Accept);
    assert_eq!(app.draft.book().references.len(), 1);
    let bytes = app.output(Output::Document).unwrap();
    let b = nihime::odt::decode(&bytes).unwrap();
    assert_eq!(b.references, app.draft.book().references);
}

#[test]
fn cell_rules_soft_break_margins_and_vertical_hit_testing() {
    let mut app = editor();
    act(&mut app, Cmd::New);
    app.change(|d| d.insert_table(2, 2)).unwrap();
    app.insert("上").unwrap();
    key(&mut app, "Enter", false, true, false);
    app.insert("下").unwrap();
    assert_eq!(&app.draft.text()[..9], "上\u{2028}下");
    let rule = CellRule {
        dashed: true,
        ..Default::default()
    };
    act(&mut app, Cmd::Table(TableEdit::Rules(rule)));
    act(&mut app, Cmd::Table(TableEdit::ToggleBoundary));
    assert_eq!(app.draft.book().paragraphs[0].rules[0].edges, 11);
    assert_eq!(app.draft.book().paragraphs[1].rules[0].edges, 14);
    act(&mut app, Cmd::Panel(Panel::Setup));
    app.setup.set_margins([2300, 2600, 3800, 1200]);
    app.setup.vertical = true;
    act(&mut app, Cmd::Accept);
    let bytes = app.output(Output::Document).unwrap();
    let b = nihime::odt::decode(&bytes).unwrap();
    assert_eq!(b.setup, app.draft.book().setup);
    assert_eq!(b.text, app.draft.text());
    let layout = Layout::new(&b).unwrap();
    let border = &layout.pages[0].grid[0];
    assert_eq!(border.x, layout.edges[2]);
    assert_eq!(border.y, layout.edges[1]);
    assert_eq!(border.rule.unwrap().edges, 11);
    let line = &layout.pages[0].lines[1];
    assert_eq!(line.start(), 6);
    let (x, y, ..) = layout.physical(line.x(6), line.center(), 0., 0.);
    assert_eq!(layout.hit(0, x, y), 6);
}

#[test]
#[ignore = "requires controlled OPENJTD_FIXTURES"]
fn saving_an_open_jtd_rebinds_the_source_and_retains_undo() {
    let dir = std::env::temp_dir().join(format!("nihime-save-test-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("문서.JTD");
    let fixture =
        PathBuf::from(std::env::var_os("OPENJTD_FIXTURES").unwrap()).join("plain-body-font14.jtd");
    let original = std::fs::read(fixture).unwrap();
    std::fs::write(&path, &original).unwrap();
    let mut app = editor();
    let _ = app
        .perform(Pending::File(native::read(&path).unwrap()))
        .unwrap();
    let first = app.draft.text().to_owned();
    act(&mut app, Cmd::Mode(Mode::Edit));
    let (at, c) = first
        .char_indices()
        .find(|(_, c)| c.is_alphanumeric() && *c != '春')
        .unwrap();
    app.draft.select(at, at + c.len_utf8());
    app.insert("春").unwrap();
    let revised = app.draft.text().to_owned();
    key(&mut app, "KeyS", true, true, false);
    assert_eq!(app.panel, Some(Panel::JtdSave(true)));
    let _ = app.saved(Output::SaveJtd, Ok(None)).unwrap();
    assert!(app.draft.dirty());
    act(&mut app, Cmd::Close);
    key(&mut app, "KeyS", true, false, false);
    assert_eq!(app.panel, Some(Panel::JtdSave(false)));
    let out = app.output(Output::SaveJtd).unwrap();
    let result = iced::futures::executor::block_on(native::save(
        app.lang(),
        "문서.JTD".into(),
        Output::SaveJtd,
        out.into(),
        app.opened.clone(),
        Some(path.clone()),
    ));
    let _ = app.saved(Output::SaveJtd, result).unwrap();
    assert!(!app.draft.dirty());
    assert_eq!(app.panel, None);
    assert!(app.saves_jtd());
    assert_eq!(
        app.output(Output::SaveJtd).unwrap(),
        std::fs::read(&path).unwrap()
    );
    assert_eq!(std::fs::read(dir.join("문서.JTD.bak")).unwrap(), original);
    act(&mut app, Cmd::Undo);
    assert!(app.draft.dirty());
    assert_eq!(app.draft.text(), first);
    assert_eq!(app.output(Output::SaveJtd).unwrap(), original);
    act(&mut app, Cmd::Redo);
    assert_eq!(app.draft.text(), revised);
    app.insert("more").unwrap();
    act(&mut app, Cmd::New);
    act(&mut app, Cmd::Accept);
    assert_eq!(app.panel, Some(Panel::JtdSave(false)));
    {
        let bytes = app.output(Output::SaveJtd).unwrap();
        let (_, check) = DocumentFile::decode("edited.jtd".into(), &bytes).unwrap();
        assert_eq!(&check, app.draft.book());
    }
    assert!(app.pending.is_some() && app.draft.dirty());
    let odt = app.output(Output::Document).unwrap();
    assert_eq!(nihime::odt::decode(&odt).unwrap().text, app.draft.text());
    let _ = app
        .saved(
            Output::Document,
            Ok(Some(Loaded {
                name: "new.odt".into(),
                bytes: odt.into(),
                path: None,
            })),
        )
        .unwrap();
    assert!(app.draft.text().is_empty() && app.pending.is_none());
    std::fs::remove_file(path).unwrap();
    std::fs::remove_file(dir.join("문서.JTD.bak")).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
#[ignore = "requires installed desktop fonts"]
fn choose_an_installed_font_and_keep_selection_and_undo() {
    let mut app = editor();
    act(&mut app, Cmd::New);
    app.insert("test font test").unwrap();
    app.draft.select(5, 9);
    let before = app.output(Output::Png).unwrap();
    let family = Family::named("Menlo")
        .or_else(|| {
            Family::matching("")
                .find(|f| matches!(f, Family::Installed(_)) && f.for_char('f') == *f)
        })
        .unwrap();
    act(&mut app, Cmd::Panel(Panel::Face));
    let _ = app.update(Message::FontFilter("____unavailable____".into()));
    assert!(app.menu_items(Panel::Face).is_empty());
    let _ = app.update(Message::ChooseFont);
    assert_eq!(app.panel, Some(Panel::Face));
    let _ = app.update(Message::FontFilter(family.name().to_uppercase()));
    let index = app
        .menu_items(Panel::Face)
        .iter()
        .position(|item| item.cmd == Cmd::Format(nihime::book::Format::Face(family)))
        .unwrap();
    for _ in 0..index {
        key(&mut app, "ArrowDown", false, false, false);
    }
    let _ = app.update(Message::ChooseFont);
    assert_eq!(app.panel, None);
    assert_eq!(app.draft.selected(), "font");
    assert_eq!(app.draft.book().style(5).family, family);
    assert_ne!(app.output(Output::Png).unwrap(), before);
    assert!(app.output(Output::Pdf).unwrap().starts_with(b"%PDF"));
    let odt = app.output(Output::Document).unwrap();
    assert_eq!(nihime::odt::decode(&odt).unwrap().style(5).family, family);
    {
        assert!(
            app.menu_items(Panel::File)
                .iter()
                .any(|m| m.cmd == Cmd::Save && m.label.contains(".jtd"))
        );
        let bytes = app.output(Output::SaveJtd).unwrap();
        let (file, book) = DocumentFile::decode("new.jtd".into(), &bytes).unwrap();
        assert_eq!(book, *app.draft.book());
        let core = file.original.unwrap();
        let runs = core.document().text_font_runs();
        // The view's default face can occupy the first font slot. Check
        // the selected "font" range and the default on each side instead.
        assert_eq!(book.style(0).family, Family::Sans);
        assert_eq!(book.style(5).family, family);
        assert_eq!(book.style(9).family, Family::Sans);
        assert!(runs.iter().any(|(range, name)| {
            range.start == 16 + 5 && range.end == 16 + 9 && *name == family.name()
        }));
    }
    act(&mut app, Cmd::Undo);
    assert_eq!(app.draft.book().style(5).family, Family::Sans);
    act(&mut app, Cmd::Redo);
    assert_eq!(app.draft.book().style(5).family, family);
}

#[test]
fn only_standard_commands_are_available() {
    let mut app = editor();
    act(&mut app, Cmd::New);
    app.insert("日本語 10").unwrap();
    app.draft.select(0, 6);
    assert_eq!(
        app.menu_items(Panel::Align)
            .iter()
            .map(|m| m.cmd)
            .collect::<Vec<_>>(),
        [
            Cmd::Format(Format::AlignLeft),
            Cmd::Format(Format::AlignCenter),
            Cmd::Format(Format::AlignRight)
        ]
    );
    for (k, m, s, a) in [
        ("KeyD", false, true, true),
        ("KeyJ", false, false, true),
        ("KeyP", false, true, true),
        ("KeyM", true, true, false),
        ("Enter", true, true, false),
    ] {
        assert!(commands::shortcut(k, m, s, a).is_none(), "{k}");
    }
    let mut setup = app.setup;
    setup.columns = 2;
    let _ = app.update(Message::Setup(setup));
    assert_eq!(app.setup.columns, 1);
    app.draft.select(0, 0);
    app.draft.set_note("첫 각주").unwrap();
    let end = app.draft.text().len();
    app.draft.select(end, end);
    assert!(!app.available(Cmd::Panel(Panel::Footnote)));
    app.draft.select(0, 0);
    assert!(app.available(Cmd::Panel(Panel::Footnote)));
}

#[test]
fn two_up_page_numbers_map_to_sheets_including_an_unpaired_last_face() {
    let mut app = editor();
    let mut b = Book::new("一\n三\n五");
    for p in &mut b.paragraphs[1..] {
        p.before = nihime::book::Break::Page;
    }
    app.layout = Layout::new(&b).unwrap();
    app.layout.paired_pages = Some(5);
    app.draft = Draft::from_book(b);
    app.mode = Mode::Edit;
    app.viewport.size = iced::Size::new(940., 630.);
    for (page, sheet, label) in [
        (2, 0, "1–2 / 5"),
        (3, 1, "3–4 / 5"),
        (4, 1, "3–4 / 5"),
        (5, 2, "5 / 5"),
        (1, 0, "1–2 / 5"),
    ] {
        app.go_to_number(page).unwrap();
        assert_eq!(app.active_page(), sheet);
        assert_eq!(app.page_label(), label);
        assert_eq!(app.first_page_number(), 2 * sheet + 1);
    }
    assert_eq!(app.go_to_number(0), Err(Problem::Page));
    assert_eq!(app.go_to_number(6), Err(Problem::Page));
    app.layout.paired_pages = None;
    app.go_to_number(3).unwrap();
    assert_eq!(app.page_label(), "3 / 3");
    assert_eq!(app.go_to_number(4), Err(Problem::Page));
}

#[test]
fn zoomed_two_up_navigation_reveals_the_requested_side_in_reading_order() {
    for vertical in [false, true] {
        let mut app = editor();
        let mut b = Book::new("一\n二\n三");
        b.setup.landscape = true;
        b.setup.vertical = vertical;
        b.paragraphs[2].before = nihime::book::Break::Page;
        app.layout = Layout::new(&b).unwrap();
        app.layout.paired_pages = Some(3);
        let half = app.layout.width / 2.;
        let second = &mut app.layout.pages[0].lines[1];
        if vertical {
            second.top += half;
        } else {
            for s in &mut second.stops {
                s.x += half;
            }
        }
        app.draft = Draft::from_book(b);
        app.mode = Mode::Edit;
        app.viewport.size = Size::new(390., 604.);
        for p in [1, 2, 3, 2] {
            app.set_zoom(Zoom::Page, 1);
            app.go_to_number(p).unwrap();
            app.set_zoom(Zoom::Percent(100), 1);
            let scene = app.scene();
            let caret = scene.caret(&app);
            assert!(caret.x >= 0. && caret.x + caret.width <= scene.size.width);
            assert_eq!(app.draft.focus(), (p - 1) * "一\n".len());
            assert_eq!(scene.offset.x > half / 2., vertical ^ (p == 2));
            act(&mut app, Cmd::Panel(Panel::GoTo));
            assert_eq!(app.number, p.to_string());
            act(&mut app, Cmd::Accept);
        }
    }
}

#[test]
fn nihime_ime_composition_is_one_edit() {
    let mut app = editor();
    act(&mut app, Cmd::New);
    let mut input = ime::Input::default();
    input.enabled = true;
    app.ime = Some(input);
    let _ = app
        .handle_key("KeyA", false, false, false, Some("a"))
        .unwrap();
    assert_eq!(app.draft.text(), "");
    key(&mut app, "Escape", false, false, false);
    assert!(!app.draft.can_undo());
    let _ = app
        .handle_key("KeyA", false, false, false, Some("a"))
        .unwrap();
    let state = &mut app.ime.as_mut().unwrap().state;
    let id = state.request("", "").id;
    let _ = app.update(Message::ImeResult(
        id,
        nihime_ime::Reply::Candidates(vec!["亜".into(), "阿".into()]),
    ));
    key(&mut app, "ShiftLeft", false, true, false);
    assert_eq!(app.draft.text(), "");
    key(&mut app, "Space", false, false, false);
    key(&mut app, "Enter", false, false, false);
    assert_eq!(app.draft.text(), "阿");
    assert!(app.draft.undo());
    assert_eq!(app.draft.text(), "");
    assert!(!app.draft.can_undo());
}

#[test]
fn ime_learns_only_confirmed_choices() {
    let root = std::env::temp_dir().join(format!("nihime-editor-ime-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let path = root.join("profile.json");
    let mut app = editor();
    act(&mut app, Cmd::New);
    let mut input = ime::Input::default();
    input.enabled = true;
    input.profile = nihime_ime::Profile::open(path.clone()).unwrap();
    app.ime = Some(input);
    let convert = |app: &mut Editor| {
        let s = &mut app.ime.as_mut().unwrap().state;
        s.push('a');
        let id = s.request("", "").id;
        let _ = app.update(Message::ImeResult(
            id,
            nihime_ime::Reply::Candidates(vec!["亜".into(), "阿".into()]),
        ));
    };
    convert(&mut app);
    key(&mut app, "Space", false, false, false);
    app.cancel_ime();
    convert(&mut app);
    app.commit_ime().unwrap();
    assert!(!path.exists());
    assert!(app.draft.undo());
    convert(&mut app);
    let _ = app.update(Message::ImePick("阿".into()));
    assert_eq!(app.draft.text(), "阿");
    assert!(path.exists());
    assert!(app.draft.undo());
    convert(&mut app);
    assert_eq!(app.ime.as_ref().unwrap().state.selected(), "阿");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn ime_ruby_excludes_replacement_and_tracks_undo() {
    let mut app = editor();
    act(&mut app, Cmd::New);
    app.draft = Draft::new("御眞。");
    app.draft.select(0, "御眞".len());
    app.draft.set_reading("ミコト").unwrap();
    let mut input = ime::Input::default();
    input.enabled = true;
    app.ime = Some(input);
    let convert = |app: &mut Editor| {
        let s = &mut app.ime.as_mut().unwrap().state;
        s.clear();
        for c in "mikoto".chars() {
            s.push(c)
        }
        let id = s.request("", "").id;
        let _ = app.update(Message::ImeResult(
            id,
            nihime_ime::Reply::Candidates(vec!["命".into()]),
        ));
        app.ime.as_ref().unwrap().state.selected()
    };
    let folder = std::env::temp_dir().join(format!("nihime-ruby-{}", std::process::id()));
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(
        folder.join("romaji.json"),
        r#"{"mapping":{"mi":"み","ko":"こ","to":"と"}}"#,
    )
    .unwrap();
    app.ime.as_mut().unwrap().state = nihime_ime::Composition::load(&folder).unwrap();
    std::fs::remove_dir_all(folder).unwrap();
    assert_eq!(convert(&mut app), "命");
    let end = app.draft.text().len();
    app.draft.select(end, end);
    assert_eq!(convert(&mut app), "御眞");
    assert!(app.draft.undo());
    app.draft.select(end, end);
    assert_eq!(convert(&mut app), "命");
}

#[test]
fn ime_document_confirmation_tracks_edits_without_writing_ruby() {
    let mut app = editor();
    act(&mut app, Cmd::New);
    let folder = std::env::temp_dir().join(format!("nihime-confirmed-test-{}", std::process::id()));
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(
        folder.join("romaji.json"),
        r#"{"mapping":{"ki":"き","yo":"よ"}}"#,
    )
    .unwrap();
    let mut input = ime::Input::default();
    input.enabled = true;
    input.state = nihime_ime::Composition::load(&folder).unwrap();
    std::fs::remove_dir_all(folder).unwrap();
    app.ime = Some(input);
    let convert = |app: &mut Editor, words: Vec<String>| {
        let sel = app.draft.selection();
        let text = app.draft.text();
        let s = &mut app.ime.as_mut().unwrap().state;
        s.clear();
        for c in "kiyo".chars() {
            s.push(c)
        }
        let id = s.request(&text[..sel.start], &text[sel.end..]).id;
        let _ = app.update(Message::ImeResult(id, nihime_ime::Reply::Candidates(words)));
    };
    convert(&mut app, vec!["清".into()]);
    app.commit_ime().unwrap();
    assert_eq!(app.draft.conversion_entries(0..0).count(), 0);
    assert!(app.draft.undo());
    convert(&mut app, vec!["清".into()]);
    key(&mut app, "Enter", false, false, false);
    assert_eq!(app.draft.text(), "清");
    assert!(app.draft.book().ruby.is_empty());
    assert_eq!(app.draft.conversion_entries(0..3).count(), 0);
    assert!(app.draft.undo());
    assert_eq!(app.draft.conversion_entries(0..0).count(), 0);
    assert!(app.draft.redo());
    app.draft.select(0, 0);
    app.insert("名。").unwrap();
    convert(&mut app, vec!["寄与".into()]);
    assert_eq!(
        app.ime.as_ref().unwrap().state.candidates,
        ["寄与", "清", "きよ"]
    );
    let _ = app.update(Message::ImePick("清".into()));
    assert_eq!(app.draft.conversion_entries(0..0).count(), 2);
    app.draft.select(6, 9);
    app.draft.set_reading("せい").unwrap();
    assert_eq!(
        app.draft.conversion_entries(0..0).collect::<Vec<_>>(),
        [("せい", "清"), ("きよ", "清")]
    );
    app.draft.select(6, 12);
    app.insert("").unwrap();
    assert_eq!(app.draft.conversion_entries(0..0).count(), 0);
    assert!(app.draft.undo());
    assert_eq!(app.draft.conversion_entries(0..0).count(), 2);
    app.draft = Draft::new("名。");
    convert(&mut app, vec!["寄与".into()]);
    assert_eq!(app.ime.as_ref().unwrap().state.candidates, ["寄与", "きよ"]);
}

#[test]
fn ime_document_dictionary_reopens_and_isolates_copies() {
    let root = std::env::temp_dir().join(format!("nihime-dictionary-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let dir = root.join("cache");
    let new_editor = || {
        let mut app = editor();
        act(&mut app, Cmd::New);
        let mut input = ime::Input::default();
        input.dictionary_dir = Some(dir.clone());
        app.ime = Some(input);
        app
    };
    for (name, fmt) in [
        ("original.odt", Output::Document),
        ("original.jtd", Output::SaveJtd),
    ] {
        let mut app = new_editor();
        let path = root.join(name);
        app.insert("清。橋").unwrap();
        app.draft.select(6, 9);
        app.draft.set_reading("はし").unwrap();
        let plain = app.output(fmt).unwrap();
        app.draft.remember_conversion(0, "きよ", "清");
        app.draft.remember_conversion(6, "きょう", "橋");
        assert_eq!(plain, app.output(fmt).unwrap());
        std::fs::write(&path, &plain).unwrap();
        let _ = app
            .saved(fmt, Ok(Some(native::read(&path).unwrap())))
            .unwrap();
        assert!(!app.ime.as_ref().unwrap().document_error);
        let mut next = new_editor();
        let _ = next
            .perform(Pending::File(native::read(&path).unwrap()))
            .unwrap();
        assert_eq!(
            next.draft.conversion_entries(0..0).collect::<Vec<_>>(),
            [("はし", "橋"), ("きよ", "清")]
        );
        let copy = root.join(format!("copy-{name}"));
        std::fs::copy(&path, &copy).unwrap();
        let _ = next
            .perform(Pending::File(native::read(&copy).unwrap()))
            .unwrap();
        assert_eq!(
            next.draft.conversion_entries(0..0).collect::<Vec<_>>(),
            [("はし", "橋")]
        );
        let mut changed = Draft::new("別。橋");
        native::document_dictionary(&dir, &path, &mut changed, false).unwrap();
        assert!(changed.dictionary().is_empty());
    }
    std::fs::remove_dir_all(root).unwrap();
}
