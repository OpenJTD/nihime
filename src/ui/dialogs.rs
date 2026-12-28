use super::*;
use iced::widget::column;
impl Editor {
    fn field(&self, field: Field, placeholder: &str) -> View<'static> {
        let value = match field {
            Field::Needle => &self.needle,
            Field::Replacement => &self.replace,
            Field::Number => &self.number,
            Field::Header => &self.header_text,
            Field::Footer => &self.footer_text,
            Field::Reading => &self.reading,
            Field::Footnote => &self.note,
            Field::Link => &self.url,
            Field::EvenHeader => &self.even_header,
            Field::EvenFooter => &self.even_footer,
        };
        #[cfg(not(target_arch = "wasm32"))]
        {
            let submit = match field {
                Field::Needle => C::Find(false),
                Field::Replacement => C::ReplaceOne,
                _ => C::Accept,
            };
            iced::widget::text_input(placeholder, value)
                .font(self.ui_font())
                .size(14)
                .padding(8)
                .width(Fill)
                .id(field.id())
                .on_input(move |s| Message::Value(field, s))
                .on_submit(Message::Do(submit))
                .into()
        }
        #[cfg(target_arch = "wasm32")]
        {
            Element::new(browser::FieldSpot::new(
                field,
                placeholder,
                value,
                self.dark(),
            ))
        }
    }
    pub(super) fn search_bar(&self) -> View<'static> {
        let l = self.lang();
        let c = self.colors();
        let replacing = self.panel == Some(P::Replace);
        let count = if self.needle.is_empty() {
            0
        } else {
            self.draft.text().matches(&self.needle).count()
        };
        let narrow = self.size.width < 800.;
        let mut find = row![
            self.field(Field::Needle, P::Find.title(l)),
            self.label(count.to_string(), 12.).color(c.dim),
            self.tool(
                I::Previous,
                C::Find(true),
                l.t("이전 결과", "Previous match", "前を検索"),
                false
            ),
            self.tool(
                I::Next,
                C::Find(false),
                l.t("다음 결과", "Next match", "次を検索"),
                false
            ),
        ]
        .spacing(5)
        .align_y(Center);
        let button = if replacing {
            l.t("찾기", "Find", "検索")
        } else {
            l.t("바꾸기", "Replace", "置換")
        };
        let switch = self.choose(
            button,
            C::Panel(if replacing { P::Find } else { P::Replace }),
            false,
        );
        let close = self.tool(I::Close, C::Close, l.t("닫기", "Close", "閉じる"), false);
        let replace = row![
            self.field(
                Field::Replacement,
                l.t("바꿀 내용", "Replace with", "置換後の文字列")
            ),
            self.choose(l.t("바꾸기", "Replace", "置換"), C::ReplaceOne, false),
            self.choose(
                l.t("모두 바꾸기", "Replace all", "すべて置換"),
                C::ReplaceAll,
                false
            )
        ]
        .spacing(4)
        .align_y(Center);
        let content = if replacing && narrow {
            column![find.push(switch).push(close), replace].spacing(5)
        } else {
            if replacing {
                find = find.push(replace);
            }
            column![find.push(switch).push(close)]
        };
        container(content)
            .width(Fill)
            .padding([6, 12])
            .style(background(c.paper))
            .into()
    }
    pub(super) fn value_button(&self, label: &str, msg: Message, selected: bool) -> View<'static> {
        let c = self.colors();
        let k = if selected { Look::Active } else { Look::Field };
        button(self.label(label, 13.))
            .on_press(msg)
            .style(move |_, s| style(c, k, s))
            .padding([7, 10])
            .into()
    }
    pub(super) fn step(
        &self,
        name: &str,
        value: String,
        down: Message,
        up: Message,
    ) -> View<'static> {
        row![
            self.label(name, 13.),
            gap(),
            self.value_button("−", down, false),
            container(self.label(value, 14.)).center_x(72),
            self.value_button("+", up, false)
        ]
        .align_y(Center)
        .spacing(6)
        .into()
    }
    fn picture_panel(&self) -> View<'static> {
        let l = self.lang();
        let f = self.frame;
        let pick = |placement: Placement, label: &str| {
            let update = if placement.floating() {
                if f.placement.floating() {
                    Frame { placement, ..f }
                } else {
                    Frame {
                        placement,
                        gap: 200,
                        ..Default::default()
                    }
                }
            } else {
                Frame {
                    placement,
                    ..Default::default()
                }
            };
            self.value_button(label, Message::Frame(update), f.placement == placement)
        };
        let mut form = column![
            row![
                pick(Placement::Block, l.t("본문 위아래", "Above text", "上下")),
                pick(Placement::Inline, l.t("글자처럼", "Inline", "行内"))
            ]
            .spacing(6),
            row![
                pick(Placement::Wrap, l.t("글 둘레", "Wrap text", "回り込み")),
                pick(Placement::Front, l.t("글 앞으로", "In front", "前面"))
            ]
            .spacing(6)
        ]
        .spacing(10);
        if f.placement.floating() {
            for (i, label) in [
                l.t("가로 위치", "Horizontal", "横位置"),
                l.t("세로 위치", "Vertical", "縦位置"),
                l.t("글 간격", "Text gap", "文字との間隔"),
            ]
            .into_iter()
            .enumerate()
            {
                if i == 2 && f.placement == Placement::Front {
                    continue;
                }
                let get = |n: i16| {
                    let mut next = f;
                    let target = if i == 2 {
                        &mut next.gap
                    } else {
                        &mut next.offset[i]
                    };
                    *target =
                        target
                            .saturating_add_signed(n)
                            .min(if i == 2 { 2000 } else { 42000 });
                    let value = f32::from(*target) / 100.;
                    (Message::Frame(next), format!("{value:.2} mm"))
                };
                let step = if i == 2 { 100 } else { 500 };
                form = form.push(self.step(label, get(0).1, get(-step).0, get(step).0))
            }
            form = form.push(
                self.paragraph(
                    l.t(
                        "문단 시작을 기준으로 용지 안에 배치합니다.",
                        "Offsets start at the paragraph and stay inside the page.",
                        "段落の開始位置を基準に用紙内に配置します。",
                    ),
                    12.,
                )
                .color(self.colors().dim),
            );
        }
        form.into()
    }
    fn setup_panel(&self) -> View<'static> {
        let l = self.lang();
        let s = self.setup;
        let mut page = row![].spacing(5);
        for paper in [Paper::A4, Paper::A3, Paper::B5, Paper::Letter] {
            page = page.push(self.value_button(
                paper.name(),
                Message::Setup(Setup { paper, ..s }),
                s.paper == paper,
            ));
        }
        let orientation = row![
            self.value_button(
                l.t("세로", "Portrait", "縦向き"),
                Message::Setup(Setup {
                    landscape: false,
                    ..s
                }),
                !s.landscape
            ),
            self.value_button(
                l.t("가로", "Landscape", "横向き"),
                Message::Setup(Setup {
                    landscape: true,
                    ..s
                }),
                s.landscape
            ),
        ]
        .spacing(6);
        let margin = |v: i8| {
            Message::Setup(Setup {
                margin: s.margin.saturating_add_signed(v).clamp(5, 60),
                ..s
            })
        };
        let (w, h) = s.dimensions_mm();
        let toggle = |name: &str, active: bool, change: Setup| {
            row![
                self.label(name, 13.),
                gap(),
                self.value_button(
                    if active {
                        l.t("켬", "On", "オン")
                    } else {
                        l.t("끔", "Off", "オフ")
                    },
                    Message::Setup(change),
                    active
                )
            ]
            .align_y(Center)
        };
        let mut margins = column![toggle(
            l.t("여백 개별 설정", "Separate margins", "余白を個別に設定"),
            s.margins.is_some(),
            Setup {
                margins: if s.margins.is_some() {
                    None
                } else {
                    Some(s.mm100())
                },
                ..s
            }
        )]
        .spacing(7);
        if let Some(m) = s.margins {
            let names = [
                l.t("왼쪽", "Left", "左"),
                l.t("오른쪽", "Right", "右"),
                l.t("위쪽", "Top", "上"),
                l.t("아래쪽", "Bottom", "下"),
            ];
            for (i, label) in names.into_iter().enumerate() {
                let adjust = |step: i16| {
                    let mut values = m;
                    values[i] = m[i].saturating_add_signed(step).clamp(500, 6000);
                    Message::Setup(Setup {
                        margins: Some(values),
                        ..s
                    })
                };
                margins = margins.push(self.step(
                    label,
                    format!("{:.2} mm", f32::from(m[i]) / 100.),
                    adjust(-100),
                    adjust(100),
                ))
            }
        } else {
            margins = margins.push(self.step(
                l.t("여백", "Margins", "余白"),
                format!("{} mm", s.margin),
                margin(-1),
                margin(1),
            ))
        }
        let paper_controls = column![page, orientation].spacing(9);
        let mut fields = column![
            self.label(
                format!("{}    {w} × {h} mm", l.t("용지", "Paper", "用紙")),
                13.
            )
            .color(self.colors().dim),
            paper_controls,
            row![
                self.label(P::Writing.title(l), 13.),
                gap(),
                self.value_button(
                    l.t("가로쓰기", "Horizontal", "横書き"),
                    Message::Setup(Setup {
                        vertical: false,
                        ..s
                    }),
                    !s.vertical
                ),
                self.value_button(
                    l.t("세로쓰기", "Vertical", "縦書き"),
                    Message::Setup(Setup {
                        vertical: true,
                        ..s
                    }),
                    s.vertical
                )
            ]
            .align_y(Center)
            .spacing(5),
            line(self.colors().line),
            margins,
            toggle(
                l.t("쪽 번호", "Page numbers", "ページ番号"),
                s.numbers,
                Setup {
                    numbers: !s.numbers,
                    ..s
                }
            ),
            toggle(
                l.t(
                    "첫 쪽 머리말·꼬리말 숨김",
                    "Skip first page",
                    "先頭ページでは非表示"
                ),
                s.hide_first,
                Setup {
                    hide_first: !s.hide_first,
                    ..s
                }
            ),
            toggle(
                l.t("홀수·짝수 쪽 따로", "Different even pages", "奇数・偶数別"),
                s.facing,
                Setup {
                    facing: !s.facing,
                    ..s
                }
            ),
            self.field(
                Field::Header,
                if s.facing {
                    l.t("홀수 쪽 머리말", "Odd page header", "奇数ページのヘッダー")
                } else {
                    l.t("머리말", "Header", "ヘッダー")
                }
            ),
            self.field(
                Field::Footer,
                if s.facing {
                    l.t("홀수 쪽 꼬리말", "Odd page footer", "奇数ページのフッター")
                } else {
                    l.t("꼬리말", "Footer", "フッター")
                }
            ),
        ];
        if s.facing {
            fields = fields
                .push(self.field(
                    Field::EvenHeader,
                    l.t("짝수 쪽 머리말", "Even page header", "偶数ページのヘッダー"),
                ))
                .push(self.field(
                    Field::EvenFooter,
                    l.t("짝수 쪽 꼬리말", "Even page footer", "偶数ページのフッター"),
                ));
        }
        fields.spacing(12).into()
    }
    fn table_panel(&self) -> View<'static> {
        let l = self.lang();
        let (r, c) = self.table;
        let mut sample = column![].spacing(3);
        for i in 1..=6 {
            let mut cells = row![].spacing(3);
            for j in 1..=8 {
                let colors = self.colors();
                let active = i <= r && j <= c;
                cells = cells.push(
                    button(space().width(25).height(16))
                        .padding(0)
                        .style(move |_, s| {
                            style(colors, if active { Look::Active } else { Look::Field }, s)
                        })
                        .on_press(Message::TableSize(i, j)),
                );
            }
            sample = sample.push(cells);
        }
        column![
            container(sample).center_x(Fill),
            self.step(
                l.t("행", "Rows", "行"),
                r.to_string(),
                Message::TableSize((r - 1).max(1), c),
                Message::TableSize((r + 1).min(100), c)
            ),
            self.step(
                l.t("열", "Columns", "列"),
                c.to_string(),
                Message::TableSize(r, (c - 1).max(1)),
                Message::TableSize(r, (c + 1).min(20))
            ),
        ]
        .spacing(12)
        .into()
    }
    fn symbols(&self) -> View<'static> {
        let mut grid = column![].spacing(4);
        let size = ((self.size.width - 110.) / 8.).clamp(24., 40.);
        for (i, chunk) in crate::menus::SYMBOLS.chunks(8).enumerate() {
            let mut line = row![].spacing(4);
            for (n, s) in chunk.iter().enumerate() {
                let face = Family::Sans.for_char(s.chars().next().unwrap());
                let label = self.label(*s, 17.).font(Font::with_name(face.name()));
                let k = if self.menu_index == Some(i * 8 + n) {
                    Look::Focus
                } else {
                    Look::Field
                };
                line = line.push(
                    self.control(container(label).center(size), C::Symbol(s), k)
                        .padding(0),
                );
            }
            grid = grid.push(line)
        }
        container(grid).center_x(Fill).into()
    }
    fn settings_panel(&self) -> View<'static> {
        let l = self.lang();
        let c = self.colors();
        let heading = |icon, name| {
            row![
                self.icon(icon, 16., false),
                self.label(name, 13.).color(c.dim)
            ]
            .spacing(7)
            .align_y(Center)
        };
        let mut options = column![
            heading(I::Globe, l.t("표시 언어", "Interface language", "表示言語")),
            space().height(3)
        ]
        .spacing(3);
        for (i, item) in self.menu_items(P::Settings).into_iter().enumerate() {
            if item.cmd == C::Theme(Appearance::System) {
                options = options
                    .push(space().height(7))
                    .push(line(c.line))
                    .push(space().height(7))
                    .push(heading(
                        if self.dark() { I::Moon } else { I::Sun },
                        l.t("화면 테마", "Theme", "テーマ"),
                    ))
                    .push(space().height(3));
            }
            options = options.push(self.entry(item, i));
        }
        options.into()
    }

    fn info_panel(&self) -> View<'static> {
        let l = self.lang();
        let c = self.colors();
        let mut list = column![self.paragraph(&self.file.name, 16.).color(c.accent)].spacing(12);
        for (name, val) in [
            (
                l.t("편집본 쪽 수", "Edited pages", "編集ページ数"),
                self.layout.pages.len().to_string(),
            ),
            (
                l.t("문단 수", "Paragraphs", "段落数"),
                self.draft.book().paragraphs.len().to_string(),
            ),
            (
                l.t("글자 수", "Characters", "文字数"),
                self.draft.characters.to_string(),
            ),
            (
                l.t("공백 제외", "Without spaces", "空白を除く"),
                self.draft
                    .text()
                    .chars()
                    .filter(|c| !c.is_whitespace())
                    .count()
                    .to_string(),
            ),
            (
                l.t("그림", "Images", "画像"),
                self.draft
                    .book()
                    .paragraphs
                    .iter()
                    .filter(|p| p.picture.is_some())
                    .count()
                    .to_string(),
            ),
            (
                P::Reading.title(l),
                self.draft.book().ruby.len().to_string(),
            ),
            (
                P::Writing.title(l),
                if self.draft.book().setup.vertical {
                    l.t("세로쓰기", "Vertical", "縦書き")
                } else {
                    l.t("가로쓰기", "Horizontal", "横書き")
                }
                .into(),
            ),
            (
                P::Footnote.title(l),
                self.draft.book().notes.len().to_string(),
            ),
            (
                P::Link.title(l),
                self.draft
                    .book()
                    .references
                    .iter()
                    .filter(|r| matches!(r.kind, StoredField::Link(_)))
                    .count()
                    .to_string(),
            ),
            (
                l.t("도형", "Shapes", "図形"),
                self.draft
                    .book()
                    .paragraphs
                    .iter()
                    .map(|p| p.shapes.len())
                    .sum::<usize>()
                    .to_string(),
            ),
            (
                P::Table.title(l),
                self.draft
                    .book()
                    .paragraphs
                    .iter()
                    .enumerate()
                    .filter(|(i, p)| {
                        p.table != 0
                            && (*i == 0 || self.draft.book().paragraphs[*i - 1].table != p.table)
                    })
                    .count()
                    .to_string(),
            ),
            (l.t("용지", "Paper", "用紙"), {
                let (w, h) = self
                    .draft
                    .book()
                    .setup_at(self.draft.cursor().position.line)
                    .dimensions_mm();
                format!("{w} × {h} mm")
            }),
            (
                l.t("편집본 형식", "Working format", "保存形式"),
                if self.saves_jtd() {
                    "一太郎 (.jtd)".into()
                } else {
                    "OpenDocument Text (.odt)".into()
                },
            ),
        ] {
            list = list.push(row![
                self.label(name, 13.).color(c.dim),
                gap(),
                self.label(val, 13.)
            ]);
        }
        if let Some(doc) = &self.file.original {
            list = list.push(self.paragraph(
                format!(
                    "{} · {} {}",
                    l.t("원본", "Original", "原本"),
                    doc.page_count(),
                    l.t("쪽", "pages", "ページ")
                ),
                13.,
            ));
        }
        list.into()
    }
    fn help_panel(&self) -> View<'static> {
        let c = self.colors();
        let mut list = column![].spacing(8);
        let mut seen = std::collections::BTreeSet::new();
        for panel in [
            P::File,
            P::Edit,
            P::Format,
            P::Writing,
            P::Character,
            P::Align,
            P::Leading,
            P::Page,
            P::Insert,
            P::Table,
            P::View,
        ] {
            list = list.push(self.label(panel.title(self.lang()), 14.).color(c.accent));
            for item in self
                .menu_items(panel)
                .into_iter()
                .filter(|i| !i.keys.is_empty() && seen.insert(i.keys.clone()))
            {
                list = list.push(row![
                    self.label(item.label, 13.),
                    gap(),
                    self.label(item.keys, 12.).color(c.dim)
                ]);
            }
        }
        list.into()
    }
    pub(super) fn dialog(&self, p: P) -> View<'static> {
        let l = self.lang();
        let c = self.colors();
        let mut title = row![].align_y(Center);
        if p == P::Help {
            title = title
                .push(self.icon(I::Keyboard, 20., false))
                .push(space().width(7));
        }
        let title = title
            .push(self.label(p.title(l), 17.))
            .push(gap())
            .push(self.tool(I::Close, C::Close, l.t("닫기", "Close", "閉じる"), false));
        let mut footer = row![].align_y(Center).spacing(6);
        let mut ok = l.t("적용", "Apply", "適用");
        let body: View<'static> = match p {
            P::Picture=>self.picture_panel(),
            P::Settings => self.settings_panel(),
            P::Setup => self.setup_panel(),
            P::Link=>column![
                self.paragraph(self.draft.selected().chars().take(90).collect::<String>(),14.).color(c.accent),
                self.field(Field::Link,"https://"),
                self.paragraph(l.t("주소를 비우면 기존 링크만 해제됩니다. 문서의 주소는 자동으로 열지 않습니다.","Clear the address to remove a link. Links never open automatically.","空欄でリンクを解除します。文書内のアドレスは自動で開きません。"),13.).color(c.dim)
            ].spacing(10).into(),
            P::Footnote => column![
                self.label(l.t("각주 내용","Note text","脚注の内容"),13.).color(c.dim),
                self.field(Field::Footnote,l.t("각주 입력","Enter a footnote","脚注を入力")),
                self.paragraph(if self.draft.book().note_at(self.draft.focus()).is_some(){
                    l.t("빈칸으로 적용하면 본문의 각주 표시도 삭제됩니다.","Clear the text to remove the note and its reference.","空欄で適用すると脚注と参照記号を削除します。")
                }else{l.t("커서 위치에 각주 번호를 넣고 본문 아래에 내용을 표시합니다.","Insert a reference at the caret and place the note below the text.","カーソル位置に参照記号を付け、本文の下に脚注を置きます。")},13.).color(c.dim)
            ].spacing(10).into(),
            P::Reading => column![
                self.paragraph(
                    self.draft.selected().chars().take(100).collect::<String>(),
                    18.
                )
                .color(c.accent),
                self.field(Field::Reading, l.t("읽는 법", "Reading", "ふりがな")),
                row![
                    self.value_button(if self.draft.book().setup.vertical {l.t("오른쪽","Right","右側")}else{l.t("위","Above","上")},Message::Below(false),!self.below),
                    self.value_button(if self.draft.book().setup.vertical {l.t("왼쪽","Left","左側")}else{l.t("아래","Below","下")},Message::Below(true),self.below)
                ].spacing(6),
                self.paragraph(
                    l.t(
                        "빈칸으로 적용하면 선택 영역의 후리가나가 사라집니다.",
                        "Apply with an empty field to remove readings from the selection.",
                        "空欄のまま適用すると選択範囲のルビを削除します。"
                    ),
                    13.
                )
                .color(c.dim)
            ]
            .spacing(10)
            .into(),
            P::InsertTable => {
                ok = l.t("삽입", "Insert", "挿入");
                self.table_panel()
            }
            P::Symbols => self.symbols(),
            P::Navigate=>self.navigation_panel(),
            P::Stats => self.info_panel(),
            P::JtdSave(_) | P::SourceCopy => {
                let direct=p==P::JtdSave(false);
                let export=p==P::SourceCopy;
                let detail=if export {
                    ok=l.t("사본 만들기","Export copy","コピーを作成");
                    l.t("현재 편집본은 그대로 열어 둡니다.","Keeps the current working file and its unsaved changes.","現在の文書と未保存の変更をそのまま保持します。")
                } else {
                    ok=if direct {l.t("저장","Save","保存")}else{l.t("JTD 저장…","Save JTD…","JTD 保存…")};
                    if direct && !cfg!(target_arch="wasm32"){
                        l.t("같은 폴더에 원본 백업(.bak)을 만든 뒤 이 파일을 바꿉니다.","Replaces this file after creating a .bak backup beside it.","同じフォルダに原本の .bak を作成してから上書きします。")
                    }else if direct {
                        l.t("선택한 JTD 파일을 업데이트합니다.","Updates the selected JTD file.","選択した JTD を更新します。")
                    } else if cfg!(target_arch="wasm32") {
                        l.t("새 파일에 저장합니다. 다운로드만 가능한 경우 편집본은 미저장 상태로 남습니다.","Choose a new file. A download alone leaves edits marked unsaved.","新規ファイルに保存します。ダウンロードのみの場合は未保存のままです。")
                    } else {
                        l.t("기존 파일과 다른 새 파일명을 선택하세요.","Choose an unused filename.","未使用のファイル名を選択してください。")
                    }
                };
                #[cfg(nihime_jtd_writer)]
                let warning = l.t(
                    "실험 기능입니다. 저장 전에 다시 열어 본문·서식·개체를 대조합니다. 글꼴은 이름만 저장합니다. 이치타로 호환성은 확인되지 않았습니다.",
                    "Experimental. Nihime reopens the copy to check text, formatting and objects. Fonts are stored by name. Ichitaro compatibility is unverified.",
                    "試験機能です。保存前に本文・書式・オブジェクトを再読込して照合します。フォントは名前のみ保存します。一太郎での互換性は未確認です。"
                );
                #[cfg(nihime_jtd_writer)]
                let warning=nihime::source_copy::save_issue(&self.file,self.draft.book()).map_or(warning,|p|p.message(l));
                #[cfg(not(nihime_jtd_writer))]
                let warning = l.t(
                        "실험 기능입니다. 일반 본문의 같은 길이 교체만 지원합니다. 원본의 메타데이터와 이전 쪽 배치가 남으며, 일태랑에서 다시 열기는 확인되지 않았습니다.",
                        "Experimental. Only same-length plain text substitutions are supported. Original metadata and cached layout remain. Reopening in Ichitaro is unverified.",
                        "試験機能です。本文の同じ長さの置換のみ対応します。元のメタデータと保存時のレイアウトが残ります。一太郎での再読込は未確認です。"
                );
                let mut details = column![
                    self.paragraph(&self.file.name,14.).color(c.accent),
                    self.paragraph(detail,14.),
                    self.paragraph(warning,13.).color(c.dim)
                ].spacing(10);
                #[cfg(nihime_jtd_writer)]
                if self.file.original.is_some() && !self.file.jtd_source {
                    details=details.push(self.paragraph(l.t(
                        "편집 화면의 내용으로 새 JTD를 만듭니다. 해석되지 않은 원본 개체는 옮겨지지 않습니다.",
                        "Creates a new JTD from the editable content. Unrecognized template objects stay in the original.",
                        "編集画面の内容から新しい JTD を作成します。未解読のオブジェクトは原本にのみ残ります。"
                    ),13.).color(c.dim));
                } else if self.file.original.is_some() {
                    details=details.push(self.paragraph(l.t("원본의 메타데이터와 이전 쪽 배치가 남을 수 있습니다.","Original metadata and cached page layout may remain.","元のメタデータと保存時のレイアウトが残ることがあります。"),13.).color(c.dim));
                }
                if !export {
                    if direct {
                        details=details.push(self.choose(l.t("다른 이름으로 저장…","Save JTD as…","別名で保存…"),C::SaveAs,false));
                    }
                    details=details.push(self.choose(l.t("ODT로 저장…","Save as ODT…","ODT で保存…"), C::SaveOdt,false));
                }
                details.into()
            }
            P::Help => self.help_panel(),
            P::Zoom => {
                let mut presets = row![].spacing(3);
                for z in [75, 100, 125, 150] {
                    presets = presets.push(self.choose(
                        &format!("{z}%"),
                        C::Zoom(Zoom::Percent(z)),
                        self.scene().percent() == z,
                    ));
                }
                column![
                    presets,
                    self.choose(
                        l.t(
                            "자동 · 좁은 창에서 본문 맞춤",
                            "Auto · Reflow on narrow screens",
                            "自動 · 狭い画面で本文を折り返す"
                        ),
                        C::Zoom(Zoom::Auto),
                        self.viewport.zoom == Zoom::Auto
                    ),
                    row![self.field(Field::Number, "10–400"), self.label("%", 14.)]
                        .spacing(10)
                        .align_y(Center),
                    row![
                        self.choose(
                            l.t("쪽 너비", "Fit width", "幅に合わせる"),
                            C::Zoom(Zoom::Width),
                            self.viewport.zoom == Zoom::Width
                        ),
                        self.choose(
                            l.t("한 쪽 전체", "Fit page", "全体を表示"),
                            C::Zoom(Zoom::Page),
                            self.viewport.zoom == Zoom::Page
                        )
                    ]
                    .spacing(6),
                ]
                .spacing(10)
                .into()
            }
            P::GoTo => {
                ok = l.t("쪽 이동", "Go to page", "ページへ");
                footer = footer.push(self.choose(
                    l.t("줄 이동", "Go to line", "行へ"),
                    C::GoLine,
                    false,
                ));
                column![
                    self.label(
                        l.t(
                            "쪽 번호 또는 줄 번호",
                            "Page or line number",
                            "ページ番号または行番号"
                        ),
                        13.
                    ),
                    self.field(Field::Number, "1"),
                ]
                .spacing(6)
                .into()
            }
            P::Confirm => {
                ok = l.t("저장", "Save", "保存");
                footer = footer.push(self.control(
                    self.label(l.t("저장 안 함", "Discard", "保存しない"), 13.),
                    C::Discard,
                    Look::Danger,
                ));
                column![
                    self.paragraph(&self.file.name, 14.).color(c.accent),
                    self.paragraph(
                        l.t(
                            "저장하지 않으면 이 문서의 변경 내용이 사라집니다.",
                            "Unsaved changes to this document will be lost.",
                            "保存しないと、この文書への変更が失われます。"
                        ),
                        14.
                    )
                ]
                .spacing(10)
                .into()
            }
            _ => unreachable!(),
        };
        let mut content = column![title, body].spacing(17);
        if let Some(Notice::Problem(e)) = self.notice {
            content = content.push(self.paragraph(e.message(l), 13.).color(c.error));
            if e == Problem::Conflict && self.pending.is_some() && p == P::Confirm {
                content = content.push(self.choose(
                    l.t("다른 이름으로 저장", "Save as", "名前を付けて保存"),
                    C::SaveAs,
                    false,
                ));
            }
        }
        if p == P::Settings {
            let done = self
                .control(
                    self.label(l.t("완료", "Done", "完了"), 13.),
                    C::Close,
                    Look::Primary,
                )
                .padding([7, 18]);
            content = content.push(footer.push(gap()).push(done));
        } else if !matches!(p, P::Symbols | P::Stats | P::Help | P::Navigate) {
            footer = footer
                .push(gap())
                .push(self.choose(l.t("취소", "Cancel", "キャンセル"), C::Close, false))
                .push(
                    self.control(self.label(ok, 13.), C::Accept, Look::Primary)
                        .padding([8, 15]),
                );
            content = content.push(footer);
        }
        let max_h = (self.size.height - 46.).max(155.);
        let scroller = scrollable(container(content).width(Fill).padding(15)).id("dialog");
        #[cfg(target_arch = "wasm32")]
        let scroller = scroller.on_scroll(|v| {
            let b = v.bounds();
            Message::DialogScroll(v.absolute_offset().y, b.y, b.height)
        });
        let card = self.card(
            container(scroller).max_height(max_h).into(),
            (self.size.width - 24.).clamp(280., if p == P::Navigate { 590. } else { 430. }),
        );
        container(card).center(Fill).into()
    }
}
