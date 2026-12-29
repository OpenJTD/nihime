use super::*;
use crate::{
    commands::{Cmd as C, Panel as P},
    icons::Icon as I,
    surface::Surface,
};
use iced::{
    Center, Color, Element, Fill, Font, border, color,
    widget::{
        button, column, container, image, mouse_area, opaque, row, scrollable, space, stack, text,
        tooltip,
    },
};
use nihime::book::Format as F;
use std::time::Duration;
mod dialogs;
mod navigation;
mod popups;
mod toolbar;

type View<'a> = Element<'a, Message>;
const TOOLS: f32 = 34.;
const FOOTER: f32 = 28.;
const INSET: f32 = 7.;
#[derive(Clone, Copy)]
struct Colors {
    paper: Color,
    bar: Color,
    desk: Color,
    ink: Color,
    dim: Color,
    line: Color,
    field_edge: Color,
    hover: Color,
    chosen: Color,
    accent: Color,
    error: Color,
}
fn rgb(c: u32) -> Color {
    Color::from_rgb8((c >> 16) as u8, (c >> 8) as u8, c as u8)
}
#[derive(PartialEq, Clone, Copy)]
enum Look {
    Quiet,
    Active,
    Primary,
    Field,
    Danger,
    Focus,
}
fn style(c: Colors, kind: Look, status: button::Status) -> button::Style {
    let mut back = match kind {
        Look::Active => c.chosen,
        Look::Primary => color!(0x1958bd),
        Look::Field => c.paper,
        Look::Focus => c.hover,
        _ => Color::TRANSPARENT,
    };
    if matches!(status, button::Status::Hovered | button::Status::Pressed) {
        back = if kind == Look::Primary {
            if status == button::Status::Pressed {
                color!(0x0d3883)
            } else {
                color!(0x11489f)
            }
        } else if status == button::Status::Pressed || kind == Look::Active {
            c.chosen
        } else {
            c.hover
        };
    }
    let ink = if status == button::Status::Disabled {
        c.dim.scale_alpha(0.52)
    } else {
        match kind {
            Look::Primary => Color::WHITE,
            Look::Active => c.accent,
            Look::Danger => c.error,
            _ => c.ink,
        }
    };
    button::Style {
        background: Some(back.into()),
        text_color: ink,
        border: match kind {
            Look::Field => {
                border::rounded(2)
                    .width(1)
                    .color(if status == button::Status::Hovered {
                        c.accent
                    } else {
                        c.field_edge
                    })
            }
            Look::Focus => border::rounded(3).width(1).color(c.accent),
            Look::Active => border::rounded(3)
                .width(1)
                .color(c.accent.scale_alpha(0.26)),
            _ => border::rounded(3),
        },
        ..Default::default()
    }
}
fn look(active: bool) -> Look {
    if active { Look::Active } else { Look::Quiet }
}
fn gap() -> View<'static> {
    space().width(Fill).into()
}
fn line(c: Color) -> View<'static> {
    container(space())
        .width(Fill)
        .height(1)
        .style(move |_| container::background(c))
        .into()
}
fn background(c: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::background(c)
}

impl Editor {
    fn colors(&self) -> Colors {
        if self.dark() {
            Colors {
                paper: color!(0x27292e),
                bar: color!(0x303238),
                desk: color!(0x191b1f),
                ink: color!(0xeff1f5),
                dim: color!(0xbac0cc),
                line: color!(0x484c55),
                field_edge: color!(0x747983),
                hover: color!(0x444953),
                chosen: color!(0x253f69),
                accent: color!(0xbdd7ff),
                error: color!(0xffb0a4),
            }
        } else {
            Colors {
                paper: Color::WHITE,
                bar: color!(0xf6f7f9),
                desk: color!(0xdedfe1),
                ink: color!(0x21252c),
                dim: color!(0x505763),
                line: color!(0xced1d6),
                field_edge: color!(0xaeb3bb),
                hover: color!(0xe7eaf0),
                chosen: color!(0xddeaff),
                accent: color!(0x144fae),
                error: color!(0xa2342e),
            }
        }
    }
    fn label(&self, s: impl Into<String>, size: f32) -> text::Text<'static> {
        text(s.into())
            .size(size)
            .font(self.ui_font())
            .shaping(text::Shaping::Advanced)
            .wrapping(text::Wrapping::None)
    }
    fn paragraph(&self, s: impl Into<String>, size: f32) -> text::Text<'static> {
        self.label(s, size).wrapping(text::Wrapping::WordOrGlyph)
    }
    fn icon(&self, i: I, size: f32, active: bool) -> iced::widget::Image {
        image(self.icons.get(i, self.dark(), active))
            .width(size)
            .height(size)
    }
    fn sep(&self) -> View<'static> {
        container(
            container(space())
                .height(19)
                .width(1)
                .style(background(self.colors().line)),
        )
        .padding([0, 5])
        .into()
    }
    fn control<'a>(
        &self,
        content: impl Into<View<'a>>,
        cmd: Cmd,
        kind: Look,
    ) -> button::Button<'a, Message> {
        let c = self.colors();
        button(content)
            .on_press_maybe(self.available(cmd).then_some(Message::Do(cmd)))
            .style(move |_, s| style(c, kind, s))
            .padding([6, 9])
    }
    fn hint(&self, body: impl Into<View<'static>>, tip: impl Into<String>) -> View<'static> {
        let c = self.colors();
        tooltip(
            body,
            self.label(tip, 12.).color(c.paper),
            tooltip::Position::FollowCursor,
        )
        .padding(7)
        .gap(10)
        .delay(Duration::from_millis(550))
        .style(move |_| container::Style {
            background: Some(c.ink.into()),
            border: border::rounded(5),
            ..Default::default()
        })
        .into()
    }
    fn slot(&self) -> f32 {
        if self.size.width < 700. { 32. } else { 30. }
    }
    fn tool(&self, icon: I, cmd: Cmd, tip: &str, active: bool) -> View<'static> {
        let enabled = self.available(cmd);
        let icon = self
            .icon(icon, 18., active)
            .opacity(if enabled { 1. } else { 0.32 });
        let b = self
            .control(
                container(icon).center_x(self.slot()).center_y(26),
                cmd,
                look(active),
            )
            .padding(0);
        self.hint(b, tip)
    }
    fn choose(&self, label: &str, cmd: Cmd, active: bool) -> View<'static> {
        self.control(self.label(label, 13.), cmd, look(active))
            .padding([7, 10])
            .into()
    }
    fn drop_button(&self, body: View<'static>, p: P, width: f32) -> View<'static> {
        let inner = row![body, gap(), self.icon(I::Down, 11., false)]
            .spacing(2)
            .align_y(Center);
        let ctl = self
            .control(container(inner).center_y(24), C::Panel(p), Look::Field)
            .width(width)
            .padding([0, 6]);
        let tip = if p == P::Face {
            self.draft.style().family.name()
        } else {
            p.title(self.lang())
        };
        self.hint(ctl, tip)
    }
    fn modes(&self, labels: bool) -> View<'static> {
        let l = self.lang();
        let mut group = row![].spacing(2).align_y(Center);
        for (mode, icon, name) in [
            (Mode::Edit, I::Write, l.t("편집", "Edit", "編集")),
            (
                Mode::Preview,
                I::Preview,
                l.t("미리 보기", "Preview", "プレビュー"),
            ),
            (Mode::Original, I::Original, l.t("원본", "Original", "原本")),
        ] {
            if mode == Mode::Original && self.file.original.is_none() {
                continue;
            }
            let selected = self.mode == mode;
            let mut content = row![self.icon(icon, 16., selected)]
                .align_y(Center)
                .spacing(6);
            if labels {
                content = content.push(self.label(name, 12.));
            }
            let b = self
                .control(
                    container(content).center_y(26),
                    C::Mode(mode),
                    look(selected),
                )
                .padding([0, if labels { 8 } else { 7 }]);
            group = group.push(self.hint(b, name));
        }
        group.into()
    }
    pub fn view(&self) -> View<'_> {
        let c = self.colors();
        let mut screen = column![];
        let mut anchor = None;
        if self.prefs.tools {
            let (commands, x) = self.commands_bar();
            anchor = x.map(|x| (x, TOOLS - 1.));
            screen = screen.push(commands).push(line(c.line));
            if self.mode == Mode::Edit {
                let (formatting, x) = self.format_bar();
                anchor = x.map(|x| (x, 2. * TOOLS - 1.)).or(anchor);
                screen = screen.push(formatting).push(line(c.line));
            }
        }
        if self.searching() {
            screen = screen.push(self.search_bar()).push(line(c.line));
        }
        if matches!(self.notice, Some(Notice::Problem(_)))
            && self.panel.is_none_or(|p| !p.dialog())
            && self.pending.is_none()
        {
            screen = screen.push(self.notice_bar());
        }
        screen = screen.push(Element::new(Surface(self)));
        #[cfg(not(target_arch = "wasm32"))]
        if self.mode == Mode::Edit
            && let Some(ime) = &self.ime
        {
            screen = screen.push(line(c.line)).push(self.ime_bar(ime));
        }
        screen = screen.push(line(c.line)).push(self.footer());
        let base = container(screen)
            .width(Fill)
            .height(Fill)
            .style(background(c.desk));
        if let Some(panel) = self.panel.filter(|p| !p.search()) {
            let modal = panel.dialog();
            let cover = container(space())
                .width(Fill)
                .height(Fill)
                .style(background(if modal {
                    Color::from_rgba8(15, 21, 34, 0.28)
                } else {
                    Color::TRANSPARENT
                }));
            let outside = mouse_area(cover).on_press(Message::Do(C::Close));
            let card = if modal {
                self.dialog(panel)
            } else {
                self.popup(panel, anchor)
            };
            stack![base, opaque(outside), card].into()
        } else {
            base.into()
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn ime_bar(&self, ime: &ime::Input) -> View<'static> {
        let c = self.colors();
        let l = self.lang();
        let s = &ime.state;
        let mode = if ime.enabled {
            "あ  Nihime"
        } else {
            "A  System"
        };
        let kind = if ime.enabled {
            Look::Active
        } else {
            Look::Quiet
        };
        let toggle = button(self.label(mode, 13.))
            .on_press_maybe(
                (ime.available() && !self.composing && self.body_active())
                    .then_some(Message::ImeToggle),
            )
            .padding([4, 9])
            .style(move |_, status| style(c, kind, status));
        let mut bar = row![toggle, self.sep()].align_y(Center).spacing(5);
        if !ime.available() {
            bar = bar.push(
                self.label(
                    l.t("입력기 로드 실패", "IME unavailable", "読み込み失敗"),
                    12.,
                )
                .color(c.error),
            );
        } else if ime.enabled {
            if !s.active() {
                let learning = if ime.profile.enabled() {
                    l.t("사용자 학습 켜짐", "Personal learning on", "個人学習オン")
                } else {
                    l.t("사용자 학습 꺼짐", "Personal learning off", "個人学習オフ")
                };
                bar = bar.push(
                    button(self.label(learning, 12.))
                        .on_press(Message::ImeLearning)
                        .padding([4, 9])
                        .style(move |_, status| style(c, Look::Quiet, status)),
                );
                if ime.document_error {
                    bar = bar.push(
                        self.label(
                            l.t(
                                "문서 사전 오류",
                                "Document dictionary error",
                                "文書辞書エラー",
                            ),
                            12.,
                        )
                        .color(c.error),
                    );
                }
                if ime.learning_error {
                    bar = bar.push(
                        self.label(
                            l.t("학습 파일 오류", "Profile error", "学習ファイルエラー"),
                            12.,
                        )
                        .color(c.error),
                    );
                }
                bar = bar.push(
                    self.label(
                        l.t(
                            "로마자 입력   Space 변환   Enter 확정   Esc 취소",
                            "Romaji   Space convert   Enter confirm   Esc cancel",
                            "ローマ字入力   Space 変換   Enter 確定   Esc 取消",
                        ),
                        12.,
                    )
                    .color(c.dim),
                );
            } else {
                let count = s.candidates.len();
                let label = if count == 0 {
                    s.reading()
                } else {
                    format!("{} / {}", s.index + 1, count)
                };
                bar = bar.push(self.label(label, 15.).color(c.accent));
                if s.pending {
                    bar = bar.push(self.label("…", 15.));
                }
                if let Some(err) = s.error {
                    bar = bar.push(self.label(format!("{err} !"), 12.).color(c.error));
                }
                for (i, word) in s.candidates.iter().enumerate().skip(s.index).take(5) {
                    let kind = if i == s.index {
                        Look::Active
                    } else {
                        Look::Quiet
                    };
                    bar = bar.push(
                        button(self.label(word, 15.))
                            .padding([3, 7])
                            .style(move |_, status| style(c, kind, status))
                            .on_press(Message::ImePick(word.clone())),
                    );
                }
            }
        }
        container(bar)
            .clip(true)
            .width(Fill)
            .height(36)
            .align_y(Center)
            .padding([0, 8])
            .style(background(c.bar))
            .into()
    }
    fn footer(&self) -> View<'static> {
        let l = self.lang();
        let c = self.colors();
        let w = self.size.width;
        let (line_no, col) = self.draft.line_column();
        let scene = self.scene();
        let paired = self.paired_pages().is_some();
        let mut bar = row![].align_y(Center).spacing(2);
        if !cfg!(target_os = "macos") && !self.prefs.tools {
            bar = bar.push(self.menu_button()).push(self.sep());
        }
        bar = bar
            .push(self.tool(
                I::Previous,
                C::Navigate(-1),
                if paired {
                    l.t("이전 용지", "Previous sheet", "前の用紙")
                } else {
                    l.t("이전 쪽", "Previous page", "前のページ")
                },
                false,
            ))
            .push(
                self.hint(
                    self.control(
                        self.label(self.page_label(), 12.),
                        C::Panel(P::GoTo),
                        Look::Quiet,
                    )
                    .padding(5),
                    if paired {
                        l.t(
                            "쪽 이동 · 한 장에 두 쪽",
                            "Go to page · Two pages per sheet",
                            "ページへ移動 · 1枚に2ページ",
                        )
                    } else {
                        P::GoTo.title(l)
                    },
                ),
            )
            .push(self.tool(
                I::Next,
                C::Navigate(1),
                if paired {
                    l.t("다음 용지", "Next sheet", "次の用紙")
                } else {
                    l.t("다음 쪽", "Next page", "次のページ")
                },
                false,
            ));
        if self.busy || self.composing {
            let msg = if self.busy {
                l.t("처리 중…", "Working…", "処理中…")
            } else {
                l.t("입력 중", "Composing", "変換中")
            };
            bar = bar.push(self.label(msg, 12.).color(c.accent));
        } else if let Some(note) = self.notice.filter(|n| !matches!(n, Notice::Problem(_))) {
            let full = self.notice_text(note);
            let label = match note {
                Notice::Imported if self.saves_jtd() => l
                    .t(
                        "JTD 원본 · 편집 탭에서 수정",
                        "JTD original · Choose Edit to revise",
                        "JTD 原本 · 編集に切り替えて変更",
                    )
                    .to_string(),
                Notice::Imported => l.t("ODT로 저장", "Save as ODT", "ODT で保存").to_string(),
                Notice::Foreign => l
                    .t(
                        "서식 확인 · 새 ODT로 저장",
                        "Check layout · Save as ODT",
                        "書式を確認し ODT で保存",
                    )
                    .to_string(),
                _ => full.clone(),
            };
            let compact = match note {
                Notice::Saved(fmt) => format!("{} ✓", fmt.ext().to_ascii_uppercase()),
                Notice::Replaced(n) => format!("{n} ✓"),
                Notice::Imported => self.save_label().to_string(),
                Notice::Foreign => "ODT *".to_string(),
                Notice::Problem(_) => unreachable!(),
            };
            let msg = self
                .label(if w >= 610. { label } else { compact }, 12.)
                .color(c.accent);
            bar = bar.push(
                self.hint(
                    button(msg)
                        .on_press(Message::Dismiss)
                        .style(move |_, s| style(c, Look::Quiet, s))
                        .padding([3, 5]),
                    full,
                ),
            );
        } else if self.mode == Mode::Edit && w >= 545. {
            let cursor = match l {
                Language::Ko => format!("{line_no}줄  {col}열"),
                Language::En => format!("Ln {line_no}   Col {col}"),
                Language::Ja => format!("{line_no} 行  {col} 列"),
            };
            bar = bar
                .push(self.sep())
                .push(self.label(cursor, 12.).color(c.dim));
            if w >= 725. {
                let selected = self.draft.selected().chars().filter(|c| *c != '\n').count();
                let count = if selected == 0 {
                    self.draft.characters.to_string()
                } else {
                    format!("{selected} / {}", self.draft.characters)
                };
                bar = bar.push(self.sep()).push(
                    self.label(format!("{count} {}", l.t("자", "characters", "文字")), 12.)
                        .color(c.dim),
                );
            }
            if w >= 975.
                && let Some(cell) = self.draft.cell()
            {
                bar = bar.push(self.sep()).push(
                    self.label(
                        format!(
                            "{} {} × {}",
                            P::Table.title(l),
                            cell.row - cell.rows.start + 1,
                            cell.col + 1
                        ),
                        12.,
                    )
                    .color(c.accent),
                );
            }
        }
        bar = bar.push(gap());
        if w >= 760. && self.draft.dirty() {
            bar = bar
                .push(
                    self.label(l.t("저장 안 됨", "Unsaved", "未保存"), 12.)
                        .color(c.dim),
                )
                .push(self.sep());
        }
        if w >= 655. {
            for (icon, n, tip) in [
                (I::Single, 1, l.t("한 쪽", "Single page", "1 ページ")),
                (I::Double, 2, l.t("두 쪽", "Two pages", "見開き")),
                (I::Quad, 4, l.t("네 쪽", "Four pages", "4 ページ")),
            ] {
                bar = bar.push(self.tool(icon, C::Pages(n), tip, self.viewport.pages == n));
            }
            bar = bar.push(self.sep());
        }
        bar = bar
            .push(self.tool(
                I::Minus,
                C::ZoomBy(-10),
                l.t("축소", "Zoom out", "縮小"),
                false,
            ))
            .push(
                self.hint(
                    self.control(
                        self.label(format!("{}%", scene.percent()), 12.),
                        C::Panel(P::Zoom),
                        Look::Quiet,
                    )
                    .padding([4, 7]),
                    P::Zoom.title(l),
                ),
            )
            .push(self.tool(
                I::Plus,
                C::ZoomBy(10),
                l.t("확대", "Zoom in", "拡大"),
                false,
            ));
        if w >= 405. {
            bar = bar.push(self.tool(
                I::Fit,
                C::Zoom(Zoom::Width),
                l.t("쪽 너비에 맞춤", "Fit width", "幅に合わせる"),
                self.viewport.zoom == Zoom::Width,
            ));
        }
        container(bar)
            .width(Fill)
            .center_y(FOOTER - 1.)
            .padding([0., INSET])
            .style(background(c.paper))
            .into()
    }
    fn notice_text(&self, note: Notice) -> String {
        let l = self.lang();
        match note {
            Notice::Problem(e) => e.message(l).to_owned(),
            Notice::Saved(fmt) => {
                #[cfg(target_arch = "wasm32")]
                let download =
                    !matches!(fmt, Output::Document | Output::SaveJtd) || !browser::direct_save();
                #[cfg(not(target_arch = "wasm32"))]
                let download = false;
                let v = if download {
                    l.t(
                        "다운로드 시작",
                        "Download started",
                        "ダウンロードを開始しました",
                    )
                } else if fmt == Output::Document {
                    l.t("문서 저장 완료", "Document saved", "保存しました")
                } else {
                    l.t("내보내기 완료", "Exported", "書き出しました")
                };
                format!("{v} · {}", fmt.ext().to_ascii_uppercase())
            }
            Notice::Replaced(n) => match l {
                Language::Ko => format!("{n}개를 바꿨습니다."),
                Language::En => format!("Replaced {n}."),
                Language::Ja => format!("{n} 件を置換しました。"),
            },
            Notice::Imported => l
                .t(
                    "편집 탭에서 수정할 수 있습니다.",
                    "Choose Edit to revise the document.",
                    "編集に切り替えて変更できます。",
                )
                .to_string(),
            Notice::Foreign => l
                .t(
                    "일부 서식은 달라질 수 있습니다. 새 ODT로 저장합니다.",
                    "Some formatting may differ. Save to a new ODT file.",
                    "一部の書式が変わる場合があります。新しい ODT に保存します。",
                )
                .to_string(),
        }
    }
    fn notice_bar(&self) -> View<'static> {
        let Some(Notice::Problem(problem)) = self.notice else {
            return space().into();
        };
        let c = self.colors();
        let label = problem.message(self.lang());
        let ink = c.error;
        let close = button(self.icon(I::Close, 14., false))
            .on_press(Message::Dismiss)
            .padding(7)
            .style(move |_, s| style(c, Look::Quiet, s));
        let body = row![self.paragraph(label, 13.).color(ink).width(Fill), close]
            .spacing(5)
            .align_y(Center);
        container(body)
            .padding([3, 16])
            .width(Fill)
            .style(background(c.paper))
            .into()
    }
}
