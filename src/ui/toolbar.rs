//! AppKit provides the menu bar on macOS. Other targets use one menu button
//! in the command row, or the footer when both toolbars are hidden.
use super::*;
use iced::widget::column;

impl Editor {
    pub(super) fn menu_button(&self) -> View<'static> {
        self.tool(
            I::Menu,
            C::Panel(P::More),
            P::More.title(self.lang()),
            self.panel == Some(P::More),
        )
    }

    // Use full labels in tooltips even when only the icon fits.
    pub(super) fn commands_bar(&self) -> (View<'static>, Option<f32>) {
        let w = self.size.width;
        let l = self.lang();
        let editing = self.mode == Mode::Edit;
        let mut controls = FormatBar::new(self);
        if !cfg!(target_os = "macos") {
            controls.add(self.menu_button(), self.slot(), Some(P::More));
        }
        let mut tools = |group: &[(f32, I, C, &str)]| {
            let mut visible = group.iter().filter(|(min, ..)| w >= *min).peekable();
            if visible.peek().is_some() && !controls.items.is_empty() {
                controls.sep();
            }
            for (_, icon, cmd, label) in visible {
                let active = matches!(*cmd, C::Panel(p) if self.panel == Some(p));
                controls.tool(*icon, *cmd, label, active);
            }
        };
        tools(&[
            (
                425.,
                I::New,
                C::New,
                l.t("새 문서", "New document", "新規作成"),
            ),
            (0., I::Open, C::Open, l.t("열기", "Open", "開く")),
            (0., I::Save, C::Save, self.save_label()),
        ]);
        tools(&[
            (
                if editing { 630. } else { 0. },
                I::Print,
                C::Export(Output::Print),
                l.t("인쇄", "Print", "印刷"),
            ),
            (
                if editing { 630. } else { 0. },
                I::Pdf,
                C::Export(Output::Pdf),
                l.t("PDF 내보내기", "Export PDF", "PDF に書き出す"),
            ),
        ]);
        if editing {
            tools(&[
                (0., I::Undo, C::Undo, l.t("실행 취소", "Undo", "元に戻す")),
                (0., I::Redo, C::Redo, l.t("다시 실행", "Redo", "やり直す")),
            ]);
            tools(&[
                (720., I::Cut, C::Cut, l.t("잘라내기", "Cut", "切り取り")),
                (720., I::Copy, C::Copy, l.t("복사", "Copy", "コピー")),
                (
                    720.,
                    I::Paste,
                    C::Paste,
                    l.t("붙여넣기", "Paste", "貼り付け"),
                ),
            ]);
            tools(&[
                (390., I::Find, C::Panel(P::Find), P::Find.title(l)),
                (710., I::Replace, C::Panel(P::Replace), P::Replace.title(l)),
            ]);
            let table = if self.draft.cell().is_some() {
                P::Table
            } else {
                P::InsertTable
            };
            tools(&[
                (0., I::Table, C::Panel(table), table.title(l)),
                (
                    460.,
                    I::Picture,
                    C::Image,
                    l.t("그림 삽입", "Insert image", "画像を挿入"),
                ),
                (560., I::Symbols, C::Panel(P::Symbols), P::Symbols.title(l)),
                (540., I::Reading, C::Panel(P::Reading), P::Reading.title(l)),
                (
                    795.,
                    I::PageBreak,
                    C::PageBreak,
                    l.t("쪽 나누기", "Page break", "改ページ"),
                ),
            ]);
        } else {
            tools(&[(390., I::Find, C::Panel(P::Find), P::Find.title(l))]);
        }
        if editing && w >= 620. {
            let vertical = self.draft.book().setup.vertical;
            controls.sep();
            controls.tool(
                if vertical { I::Vertical } else { I::Horizontal },
                C::Panel(P::Writing),
                P::Writing.title(l),
                vertical || self.panel == Some(P::Writing),
            );
        }
        let mut bar = row(controls.items).align_y(Center);
        if editing {
            if w >= 900. {
                bar = bar.push(self.tool(
                    I::Combine,
                    C::Format(F::DigitPair),
                    l.t("세로 안 가로쓰기", "Horizontal in vertical", "縦中横"),
                    self.draft.style().combine == Combine::Letters,
                ));
                bar = bar.push(self.tool(
                    I::Footnote,
                    C::Panel(P::Footnote),
                    P::Footnote.title(l),
                    self.draft.book().note_at(self.draft.focus()).is_some(),
                ));
            }
            if w >= 895. {
                let setup = self
                    .draft
                    .book()
                    .setup_at(self.draft.cursor().position.line);
                let orientation = if setup.landscape {
                    l.t("가로 용지", "Landscape", "横向き")
                } else {
                    l.t("세로 용지", "Portrait", "縦向き")
                };
                let label = if w >= 1130. {
                    format!("{}  {orientation}", setup.paper.name())
                } else {
                    setup.paper.name().to_string()
                };
                let content = row![self.icon(I::Setup, 18., false), self.label(label, 12.)]
                    .spacing(5)
                    .align_y(Center);
                let setup = self
                    .control(
                        container(content).center_y(26),
                        C::Panel(P::Setup),
                        Look::Quiet,
                    )
                    .padding([0, 6]);
                bar = bar
                    .push(self.sep())
                    .push(self.hint(setup, P::Setup.title(l)));
            }
        } else if w >= 650. {
            let label = if self.mode == Mode::Original {
                l.t(
                    "원본 문서 · 읽기 전용",
                    "Original document · Read only",
                    "原本 · 読み取り専用",
                )
            } else {
                l.t("편집본 미리 보기", "Print preview", "印刷プレビュー")
            };
            bar = bar
                .push(self.sep())
                .push(self.label(label, 12.).color(self.colors().dim));
        }
        if editing && w >= 1190. {
            bar = bar.push(self.tool(
                I::Marks,
                C::ToggleMarks,
                l.t("문단 부호와 공백", "Formatting marks", "編集記号"),
                self.marks,
            ));
        }
        if w >= 1160. || !editing && w >= 660. {
            bar = bar.push(self.sep()).push(self.tool(
                I::Outline,
                C::Panel(P::Navigate),
                P::Navigate.title(l),
                self.panel == Some(P::Navigate),
            ));
        }
        bar = bar
            .push(gap())
            .push(self.modes(w >= 1000. || !editing && w >= 825.));
        (self.band(bar.into()), controls.anchor)
    }

    fn band(&self, body: View<'static>) -> View<'static> {
        container(body)
            .width(Fill)
            .center_y(TOOLS - 1.)
            .padding([0., INSET])
            .style(background(self.colors().bar))
            .into()
    }

    pub(super) fn format_bar(&self) -> (View<'static>, Option<f32>) {
        if let Some(pic) = self.draft.selected_image() {
            return (self.image_bar(pic), None);
        }
        let w = self.size.width;
        let l = self.lang();
        let style = self.draft.style();
        let para = self.para();
        let mut bar = FormatBar::new(self);
        if w >= 790. {
            let styles = self.menu_items(P::Style);
            let name = styles
                .iter()
                .find(|s| s.selected)
                .map_or(P::Style.title(l), |s| s.label.as_str());
            bar.field(P::Style, self.label(name, 12.).into(), 120.);
        }
        if w >= 535. {
            let name = style.family.name();
            let mut width = 0.;
            let mut label = name.to_string();
            let ui = if self.lang() == Language::Ko {
                Family::Korean
            } else {
                Family::Sans
            };
            for (i, c) in name.char_indices() {
                width += ui.for_char(c).advance(c, 12.);
                if width > 113. {
                    label.truncate(i);
                    label.push('…');
                    break;
                }
            }
            bar.field(P::Face, self.label(label, 12.).into(), 152.);
        }
        let size = row![
            self.label(style.points().to_string(), 13.),
            self.label("pt", 11.).color(self.colors().dim)
        ]
        .spacing(3)
        .align_y(Center);
        bar.field(P::Size, size.into(), 68.);
        if w >= 1100. {
            bar.tool(
                I::Grow,
                C::Format(F::SizeBy(1)),
                l.t("글자 키우기", "Increase font size", "文字を大きく"),
                false,
            );
            bar.tool(
                I::Shrink,
                C::Format(F::SizeBy(-1)),
                l.t("글자 줄이기", "Decrease font size", "文字を小さく"),
                false,
            );
        }
        bar.sep();
        for (icon, cmd, active, tip) in [
            (I::Bold, F::Bold, style.bold, l.t("굵게", "Bold", "太字")),
            (
                I::Italic,
                F::Italic,
                style.italic,
                l.t("기울임", "Italic", "斜体"),
            ),
            (
                I::Underline,
                F::Underline,
                style.underline,
                l.t("밑줄", "Underline", "下線"),
            ),
        ] {
            bar.tool(icon, C::Format(cmd), tip, active);
        }
        {
            let swatch = container(space())
                .width(17)
                .height(3)
                .style(background(rgb(style.color)));
            let graphic = column![self.icon(I::Ink, 17., false), swatch].align_x(Center);
            let content = row![graphic, self.icon(I::Down, 10., false)]
                .align_y(Center)
                .spacing(2);
            let button = self
                .control(
                    container(content).center_x(39).center_y(26),
                    C::Panel(P::Ink),
                    look(self.panel == Some(P::Ink)),
                )
                .padding(0);
            bar.add(self.hint(button, P::Ink.title(l)), 39., Some(P::Ink));
        }
        if w >= 1040. {
            bar.tool(
                I::Clear,
                C::Format(F::Clear),
                l.t(
                    "글자 서식 지우기",
                    "Clear text formatting",
                    "文字書式のクリア",
                ),
                false,
            );
        }
        bar.sep();
        if w >= 715. {
            for item in self.menu_items(P::Align) {
                if let C::Format(f) = item.cmd
                    && let Some(align) = f.alignment()
                {
                    bar.tool(alignment_icon(align), item.cmd, &item.label, item.selected);
                }
            }
        } else {
            bar.tool(
                alignment_icon(self.alignment()),
                C::Panel(P::Align),
                P::Align.title(l),
                self.panel == Some(P::Align),
            );
        }
        if w >= 1010. {
            bar.sep();
            let leading = row![
                self.icon(I::Leading, 17., false),
                self.label(para.line_height(), 12.)
            ]
            .align_y(Center)
            .spacing(5);
            bar.field(P::Leading, leading.into(), 96.);
        } else if w >= 365. {
            bar.tool(
                I::Leading,
                C::Panel(P::Leading),
                P::Leading.title(l),
                self.panel == Some(P::Leading),
            );
        }
        if w >= 955. {
            bar.tool(
                I::Outdent,
                C::Format(F::Indent(-1)),
                l.t("내어쓰기", "Decrease indent", "インデントを減らす"),
                false,
            );
            bar.tool(
                I::Indent,
                C::Format(F::Indent(1)),
                l.t("들여쓰기", "Increase indent", "インデントを増やす"),
                false,
            );
        }
        (self.band(row(bar.items).align_y(Center).into()), bar.anchor)
    }

    fn image_bar(&self, pic: &Picture) -> View<'static> {
        let l = self.lang();
        let w = self.size.width;
        let mut bar = row![].align_y(Center);
        if w >= 615. {
            let (x, y) = pic.paper_size(
                self.draft
                    .book()
                    .setup_at(self.draft.cursor().position.line),
                self.para().indent,
            );
            let mm = 25.4 / 96.;
            let name = l.t("그림", "Image", "画像");
            bar = bar
                .push(self.label(format!("{name}   {:.0} × {:.0} mm", x * mm, y * mm), 12.))
                .push(self.sep());
        }
        bar = bar
            .push(self.tool(
                I::Minus,
                C::ResizeImage(-1),
                l.t("그림 축소", "Shrink image", "画像を縮小"),
                false,
            ))
            .push(self.tool(
                I::Plus,
                C::ResizeImage(1),
                l.t("그림 확대", "Enlarge image", "画像を拡大"),
                false,
            ));
        if w >= 430. {
            bar = bar.push(self.choose(
                l.t("원래 크기", "Reset size", "元のサイズ"),
                C::ResizeImage(0),
                false,
            ));
        }
        bar = bar.push(self.choose(
            if w < 560. {
                l.t("배치", "Flow", "配置")
            } else {
                P::Picture.title(l)
            },
            C::Panel(P::Picture),
            false,
        ));
        bar = bar.push(self.sep());
        for item in self.menu_items(P::Align).into_iter().take(3) {
            if let C::Format(f) = item.cmd
                && let Some(align) = f.alignment()
            {
                bar = bar.push(self.tool(
                    alignment_icon(align),
                    item.cmd,
                    &item.label,
                    item.selected,
                ));
            }
        }
        bar = bar.push(self.sep()).push(self.control(
            self.label(l.t("삭제", "Delete", "削除"), 13.),
            C::Clear,
            Look::Danger,
        ));
        self.band(bar.into())
    }
}

fn alignment_icon(align: Align) -> I {
    match align {
        Align::Left => I::Left,
        Align::Center => I::Center,
        Align::Right => I::Right,
        Align::Justify | Align::Distribute => I::Menu,
    }
}

struct FormatBar<'a> {
    app: &'a Editor,
    items: Vec<View<'static>>,
    x: f32,
    anchor: Option<f32>,
}

impl<'a> FormatBar<'a> {
    fn new(app: &'a Editor) -> Self {
        Self {
            app,
            items: Vec::new(),
            x: INSET,
            anchor: None,
        }
    }
    fn add(&mut self, item: View<'static>, width: f32, panel: Option<P>) {
        if panel.is_some() && panel == self.app.panel {
            self.anchor = Some(self.x);
        }
        self.items.push(item);
        self.x += width;
    }
    fn field(&mut self, panel: P, body: View<'static>, width: f32) {
        self.add(self.app.drop_button(body, panel, width), width, Some(panel));
        self.add(space().width(4).into(), 4., None);
    }
    fn sep(&mut self) {
        self.add(self.app.sep(), 11., None);
    }
    fn tool(&mut self, icon: I, cmd: C, tip: &str, selected: bool) {
        let panel = if let C::Panel(p) = cmd { Some(p) } else { None };
        self.add(
            self.app.tool(icon, cmd, tip, selected),
            self.app.slot(),
            panel,
        );
    }
}
