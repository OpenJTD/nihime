use super::*;
use crate::navigator::{ROWS, Target};
use iced::widget::column;

impl Editor {
    pub(super) fn navigation_panel(&self) -> View<'static> {
        let l = self.lang();
        let nav = &self.nav;
        let c = self.colors();
        let mut content = column![].spacing(9);
        let narrow = self.size.width < 530.;
        if nav.picker.is_none() {
            let mut tabs = row![].spacing(4);
            for (n, section) in self.sections().iter().copied().enumerate() {
                if narrow && n == 3 {
                    content = content.push(tabs);
                    tabs = row![].spacing(4);
                }
                tabs = tabs.push(
                    self.control(
                        self.label(section.title(l), 12.),
                        C::Section(section),
                        look(section == nav.section.tab()),
                    )
                    .padding([6, 8]),
                );
            }
            content = content.push(tabs);
        }
        let hint = match nav.section {
            Section::Edited => l.t(
                "제목과 주석을 선택하거나 쪽으로 이동합니다.",
                "Select headings or annotations, or go to a page.",
                "見出しや注を選択するか、ページに移動します。",
            ),
            Section::Objects => l.t(
                "원본에 저장된 글과 그림을 편집본에 삽입합니다.",
                "Insert stored text or pictures into the draft.",
                "原本の文字や画像を編集中の文書に挿入できます。",
            ),
            Section::Storage => l.t(
                "원본 데이터에는 숨겨진 정보가 포함될 수 있습니다. 추출 한도는 16 MiB입니다.",
                "Source data can include hidden information. Extract up to 16 MiB per file.",
                "原本には非表示の情報が含まれることがあります。抽出は各 16 MiB までです。",
            ),
            Section::Body => l.t(
                "편집하기 전 원문과 줄바꿈입니다.",
                "Original text with its source line breaks.",
                "編集前の本文を元の改行で表示します。",
            ),
            Section::Details => l.t(
                "원본의 저장 정보와 분석 결과입니다.",
                "Stored properties and interpretation of the original.",
                "原本の保存情報と解析結果です。",
            ),
            Section::Sheets => l.t(
                "시트를 선택하면 해당 본문을 별도 텍스트 문서로 엽니다.",
                "Open a sheet as a separate text document.",
                "シートを選ぶと本文を別のテキスト文書として開きます。",
            ),
            Section::Contents => l.t(
                "원본에 저장된 목차와 책갈피, 표시 가능한 쪽입니다.",
                "Stored contents, bookmarks and available original pages.",
                "原本の目次、ブックマークと表示可能なページです。",
            ),
        };
        content = content.push(self.paragraph(hint, 12.).color(c.dim));
        if nav.section == Section::Storage {
            content = content.push(self.choose(
                &format!("‹  {}", Section::Details.title(l)),
                C::Section(Section::Details),
                false,
            ));
        }
        if nav.section == Section::Body && !nav.entries.is_empty() {
            let copy = if nav.copied {
                l.t("복사됨 ✓", "Copied ✓", "コピー済み ✓")
            } else {
                l.t("전체 복사", "Copy all", "すべてコピー")
            };
            content = content.push(
                row![
                    self.choose(copy, C::CopySource, false),
                    self.choose(
                        l.t("TXT 저장", "Save TXT", "TXT 保存"),
                        C::Export(Output::SourceText),
                        false
                    ),
                ]
                .spacing(6),
            );
        }
        let start = nav.page * ROWS;
        if nav.entries.is_empty() {
            content = content.push(self.paragraph(
                l.t(
                    "표시할 항목이 없습니다.",
                    "No items to display.",
                    "表示する項目がありません。",
                ),
                14.,
            ));
        }
        for (i, item) in nav.entries.iter().enumerate().skip(start).take(ROWS) {
            let action = item.target.label(l);
            let active = nav.cursor == Some(i);
            let key = self.paragraph(&item.key, 12.).color(c.dim);
            let value = self.paragraph(&item.value, 13.).width(Fill);
            if nav.section == Section::Body {
                content = content.push(
                    row![key.width(43), value]
                        .spacing(5)
                        .align_y(iced::Alignment::Start),
                );
                continue;
            }
            let mut entry = if narrow {
                row![column![key, value].spacing(3).width(Fill)]
            } else {
                row![key.width(135.), value].spacing(8)
            };
            let interactive = !matches!(item.target, Target::Info);
            if interactive {
                entry = entry.push(self.label(action, 12.).color(c.accent))
            }
            let body = entry.width(Fill).align_y(Center);
            let control: View<'static> = if interactive {
                self.control(body, C::Visit(i), look(active))
                    .padding([5, 7])
                    .width(Fill)
                    .into()
            } else {
                container(body).padding([5, 7]).width(Fill).into()
            };
            content = content.push(line(c.line)).push(control)
        }
        if nav.entries.len() > ROWS {
            let last = nav.entries.len().div_ceil(ROWS);
            let number = format!("{} / {}", nav.page + 1, last);
            let mut page = row![gap()].spacing(8).align_y(Center);
            if nav.page > 0 {
                page = page.push(self.tool(
                    I::Previous,
                    C::IndexPage(nav.page - 1),
                    l.t("이전", "Previous", "前へ"),
                    false,
                ))
            }
            page = page.push(self.label(number, 13.));
            if nav.page + 1 < last {
                page = page.push(self.tool(
                    I::Next,
                    C::IndexPage(nav.page + 1),
                    l.t("다음", "Next", "次へ"),
                    false,
                ))
            }
            content = content.push(page)
        }
        if nav.truncated {
            content = content.push(
                self.paragraph(
                    l.t(
                        "처음 4,096개 항목만 표시합니다.",
                        "Showing the first 4,096 items.",
                        "最初の4,096件を表示しています。",
                    ),
                    12.,
                )
                .color(c.dim),
            )
        }
        content.into()
    }
}
