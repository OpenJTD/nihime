use super::*;
use crate::menus::Item;
use iced::widget::column;

impl Editor {
    pub(super) fn card<'a>(&self, body: View<'a>, w: f32) -> View<'a> {
        let c = self.colors();
        opaque(
            container(body)
                .width(w)
                .padding(6)
                .style(move |_| container::Style {
                    border: border::rounded(5).width(1.).color(c.line),
                    shadow: iced::Shadow {
                        color: Color::from_rgba8(15, 23, 38, 0.18),
                        offset: iced::Vector::new(0., 3.),
                        blur_radius: 12.,
                    },
                    background: Some(c.paper.into()),
                    ..Default::default()
                }),
        )
    }
    pub(super) fn entry(&self, item: Item, index: usize) -> View<'static> {
        let c = self.colors();
        let active = self.menu_index == Some(index);
        let enabled = self.available(item.cmd);
        let tone = if !enabled {
            c.dim.scale_alpha(0.47)
        } else if item.selected {
            c.accent
        } else {
            c.ink
        };
        let mut row = row![].spacing(9).align_y(Center);
        if item.selected {
            row = row.push(self.icon(I::Check, 15., true));
        } else {
            row = row.push(space().width(15));
        }
        let mut name = self.label(item.label, 13.).color(tone);
        if let C::Language(Some(lang)) = item.cmd {
            name = name.font(Font::with_name(
                if lang == Language::Ko {
                    Family::Korean
                } else {
                    Family::Sans
                }
                .name(),
            ));
        }
        row = row.push(name).push(gap());
        if !item.keys.is_empty() {
            row = row.push(
                self.label(item.keys, 11.)
                    .color(if enabled { c.dim } else { tone }),
            );
        } else if matches!(item.cmd, C::Panel(_)) {
            row = row.push(
                self.icon(I::Next, 12., false)
                    .opacity(if enabled { 1. } else { 0.35 }),
            );
        }
        let kind = if active {
            Look::Focus
        } else {
            look(item.selected)
        };
        self.control(container(row).center_y(28).width(Fill), item.cmd, kind)
            .width(Fill)
            .padding([0, 9])
            .into()
    }
    fn swatch(&self, item: &Item, index: usize) -> View<'static> {
        let c = self.colors();
        let color = match item.cmd {
            C::Format(F::Ink(v)) => rgb(v),
            _ => c.paper,
        };
        let edge = if self.menu_index == Some(index) {
            c.accent
        } else {
            c.line
        };
        let width = if self.menu_index == Some(index) {
            2.
        } else {
            0.7
        };
        let checked = if item.selected {
            self.icon(I::Check, 15., false).opacity(1.)
        } else {
            self.icon(I::Check, 15., false).opacity(0.)
        };
        let dark = color.r * 0.30 + color.g * 0.59 + color.b * 0.11 < 0.54;
        let body = if dark && item.selected {
            image(self.icons.get(I::Check, true, false))
                .width(15)
                .height(15)
        } else {
            checked
        };
        let square = container(body).center(25).style(move |_| container::Style {
            background: Some(color.into()),
            border: border::rounded(4).width(width).color(edge),
            ..Default::default()
        });
        self.hint(
            self.control(square, item.cmd, Look::Quiet).padding(2),
            &item.label,
        )
    }
    fn palette(&self, p: P) -> View<'static> {
        let c = self.colors();
        let l = self.lang();
        let mut items = self.menu_items(p);
        let reset = items.pop().unwrap();
        let mut top = column![self.label(p.title(l), 13.).color(c.ink)].spacing(6);
        let n = self.prefs.colors.len();
        if n != 0 {
            let mut recent = row![].spacing(3);
            for (i, item) in items[..n].iter().enumerate() {
                recent = recent.push(self.swatch(item, i));
            }
            top = top
                .push(
                    self.label(l.t("최근 색상", "Recent colors", "最近使った色"), 11.)
                        .color(c.dim),
                )
                .push(recent)
                .push(line(c.line));
        }
        for (r, chunk) in items[n..].chunks(7).enumerate() {
            let mut colors = row![].spacing(3);
            for (j, item) in chunk.iter().enumerate() {
                colors = colors.push(self.swatch(item, n + r * 7 + j));
            }
            top = top.push(colors);
        }
        top = top.push(line(c.line)).push(self.entry(reset, items.len()));
        container(top).padding(6).into()
    }
    pub(super) fn popup(&self, p: P, anchor: Option<(f32, f32)>) -> View<'static> {
        let w = self.size.width;
        let palette = p == P::Ink;
        let size: f32 = if palette {
            250.
        } else {
            match p {
                P::Face if !cfg!(target_arch = "wasm32") => 302.,
                P::Face | P::Style => 212.,
                P::Size => 142.,
                P::More => 205.,
                P::File
                | P::Exports
                | P::Edit
                | P::Table
                | P::Page
                | P::Leading
                | P::Insert
                | P::Writing
                | P::Paragraph => 310.,
                P::Recent => 320.,
                _ => 274.,
            }
        };
        let size = size.min((w - 16.).max(110.));
        let offset = if let Some((_, y)) = anchor {
            y
        } else if !cfg!(target_os = "macos") && self.prefs.tools {
            TOOLS - 1.
        } else {
            0.
        };
        let x = anchor
            .map_or(INSET, |(x, _)| x)
            .clamp(6., (w - size - 8.).max(6.));
        let max_h = (self.size.height - offset - 16.).clamp(70., 548.);
        let content = if palette {
            self.palette(p)
        } else {
            let mut list = column![].spacing(1);
            let items = self.menu_items(p);
            if p == P::Face && items.is_empty() {
                list = list.push(
                    container(
                        self.label(
                            self.lang().t(
                                "일치하는 글꼴이 없습니다",
                                "No matching fonts",
                                "該当するフォントがありません",
                            ),
                            13.,
                        )
                        .color(self.colors().dim),
                    )
                    .padding(10),
                );
            }
            if p == P::Recent && items.len() == 1 {
                list = list.push(
                    container(
                        self.label(
                            self.lang().t(
                                "최근 문서 없음",
                                "No recent documents",
                                "履歴はありません",
                            ),
                            13.,
                        )
                        .color(self.colors().dim),
                    )
                    .padding(10),
                );
            }
            for (i, item) in items.into_iter().enumerate() {
                if matches!(
                    (p, i),
                    (P::File, 4 | 6 | 9)
                        | (P::Exports, 4 | 6)
                        | (P::Edit, 2 | 7)
                        | (P::View, 3 | 9)
                        | (P::Format, 4 | 8)
                        | (P::Writing, 2 | 6)
                        | (P::Table, 4 | 7 | 10 | 13)
                        | (P::Page, 4 | 7)
                        | (P::More, 7)
                ) {
                    list = list.push(line(self.colors().line));
                }
                list = list.push(self.entry(item, i));
            }
            list.into()
        };
        let body = scrollable(
            container(content)
                .padding(iced::Padding::new(0.).right(4))
                .width(Fill),
        )
        .id("menu")
        .height(iced::Shrink);
        #[cfg(not(target_arch = "wasm32"))]
        let card = if p == P::Face {
            let search = iced::widget::text_input(
                self.lang().t("글꼴 검색", "Search fonts", "フォントを検索"),
                &self.font_filter,
            )
            .id("font-search")
            .font(self.ui_font())
            .size(13)
            .padding([6, 8])
            .on_input(Message::FontFilter)
            .on_submit(Message::ChooseFont);
            self.card(
                column![search, container(body).max_height(max_h - 38.)]
                    .spacing(5)
                    .into(),
                size,
            )
        } else {
            self.card(container(body).max_height(max_h).into(), size)
        };
        #[cfg(target_arch = "wasm32")]
        let card = self.card(container(body).max_height(max_h).into(), size);
        container(card)
            .padding(iced::Padding::new(0.).top(offset).left(x))
            .into()
    }
}
