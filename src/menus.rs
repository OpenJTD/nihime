//! Command names are shared by menus, keyboard help and pointer tooltips.
use super::*;
use commands::{Cmd as C, Panel as P};
use nihime::book::Format as F;

pub struct Item {
    pub cmd: Cmd,
    pub label: String,
    pub keys: String,
    pub selected: bool,
}
impl Item {
    fn new(cmd: Cmd, label: impl Into<String>, keys: &str) -> Self {
        let keys = if cfg!(target_os = "macos") {
            keys.replace("Ctrl", "⌘")
                .replace("Alt", "⌥")
                .replace("Shift", "⇧")
                .replace('+', " ")
        } else {
            keys.to_string()
        };
        Self {
            cmd,
            label: label.into(),
            keys,
            selected: false,
        }
    }
}
pub fn clip(s: &str, len: usize) -> String {
    if s.chars().count() <= len {
        return s.to_owned();
    }
    let mut r = s.chars().take(len.saturating_sub(1)).collect::<String>();
    r.push('…');
    r
}
pub const SWATCHES: [u32; 42] = [
    0x182525, 0x384b50, 0x52636b, 0x76848b, 0xa6b2b7, 0xd5dfe1, 0xffffff, 0x882831, 0xaa4719,
    0x966409, 0x21693b, 0x116657, 0x1b538f, 0x663d99, 0xc63f45, 0xe8792a, 0xe1a302, 0x45a04a,
    0x1ca589, 0x2878cc, 0x8553c1, 0xf46473, 0xf59b63, 0xffcf3d, 0x75c475, 0x5cd7bf, 0x62a4ed,
    0xbe82ea, 0xffb6be, 0xffcda6, 0xffe983, 0xaceda9, 0x9eeade, 0xb3d7ff, 0xd2bbff, 0xfde6e9,
    0xffebd9, 0xfff6bd, 0xe4f6ce, 0xd7f7eb, 0xe0efff, 0xf1e3ff,
];
pub const SYMBOLS: [&str; 64] = [
    "※", "〒", "々", "〆", "〇", "〃", "〜", "・", "「", "」", "『", "』", "【", "】", "〈", "〉",
    "○", "●", "□", "■", "△", "▲", "☆", "★", "←", "→", "↑", "↓", "↔", "⇒", "⇔", "…", "①", "②", "③",
    "④", "⑤", "⑥", "⑦", "⑧", "±", "×", "÷", "≠", "≤", "≥", "∞", "√", "℃", "㎡", "㎞", "㎏", "％",
    "￥", "₩", "€", "§", "◎", "◇", "◆", "—", "“", "”", "♪",
];
impl Editor {
    pub fn menu_items(&self, p: P) -> Vec<Item> {
        let l = self.lang();
        let mut items = Vec::new();
        let mut push = |cmd, label: &str, keys: &str| items.push(Item::new(cmd, label, keys));
        macro_rules! a {($cmd:expr,$ko:expr,$en:expr,$ja:expr $(,$key:expr)?)=>{push($cmd,l.t($ko,$en,$ja),a!(@key $($key)?))};(@key $k:expr)=>{$k};(@key)=>{""}}
        macro_rules! sub {($p:ident $(,$key:expr)?)=>{push(C::Panel(P::$p),P::$p.title(l),a!(@key $($key)?))}}
        match p {
            P::File => {
                a!(C::New, "새 문서", "New", "新規作成", "Ctrl+N");
                a!(
                    C::NewWindow,
                    "새 창",
                    "New window",
                    "新しいウィンドウ",
                    "Ctrl+Shift+N"
                );
                a!(C::Open, "열기…", "Open…", "開く…", "Ctrl+O");
                sub!(Recent, "Ctrl+Alt+O");
                push(C::Save, self.save_label(), "Ctrl+S");
                a!(
                    C::SaveAs,
                    "다른 이름으로 저장…",
                    "Save as…",
                    "名前を付けて保存…",
                    "Ctrl+Shift+S"
                );
                #[cfg(nihime_jtd_writer)]
                if !self.saves_jtd() {
                    a!(
                        C::Panel(P::JtdSave(true)),
                        "JTD로 저장…",
                        "Save as JTD…",
                        "JTD で保存…"
                    );
                }
                if self.saves_jtd() {
                    a!(C::SaveOdt, "ODT로 저장…", "Save as ODT…", "ODT で保存…");
                }
                a!(
                    C::Export(Output::Pdf),
                    "PDF 내보내기",
                    "Export PDF",
                    "PDF に書き出す",
                    "Ctrl+E"
                );
                a!(
                    C::Export(Output::Text),
                    "텍스트 내보내기",
                    "Export text",
                    "テキストに書き出す"
                );
                sub!(Exports, "Ctrl+Shift+E");
                if self.file.jtd_source {
                    sub!(SourceCopy);
                }
                a!(
                    C::Export(Output::Print),
                    "인쇄…",
                    "Print…",
                    "印刷…",
                    "Ctrl+P"
                );
                sub!(Stats);
                #[cfg(not(target_arch = "wasm32"))]
                a!(
                    C::Quit,
                    "창 닫기",
                    "Close window",
                    "ウィンドウを閉じる",
                    "Ctrl+W"
                );
            }
            P::Recent => {
                for (i, name) in self.recent_names().iter().enumerate() {
                    push(C::Recent(i), &clip(name, 27), "");
                }
                a!(
                    C::ClearRecent,
                    "최근 목록 지우기",
                    "Clear recents",
                    "履歴を消去"
                );
            }
            P::Edit => {
                a!(C::Undo, "실행 취소", "Undo", "元に戻す", "Ctrl+Z");
                a!(C::Redo, "다시 실행", "Redo", "やり直す", "Ctrl+Shift+Z");
                a!(C::Cut, "잘라내기", "Cut", "切り取り", "Ctrl+X");
                a!(C::Copy, "복사", "Copy", "コピー", "Ctrl+C");
                a!(C::Paste, "붙여넣기", "Paste", "貼り付け", "Ctrl+V");
                a!(C::Clear, "삭제", "Delete", "削除", "Delete");
                a!(
                    C::SelectAll,
                    "전체 선택",
                    "Select all",
                    "すべて選択",
                    "Ctrl+A"
                );
                sub!(Find, "Ctrl+F");
                sub!(Replace, "Ctrl+F2");
                a!(
                    C::Find(false),
                    "다시 찾기",
                    "Find next",
                    "次を検索",
                    "Ctrl+L"
                );
                sub!(GoTo, "Alt+G");
            }
            P::Exports => {
                let source = self.mode == Mode::Original;
                let label = if source {
                    l.t("원본", "Original", "原本")
                } else {
                    l.t("편집본", "Edited", "編集内容")
                };
                for (kind, title) in [
                    (Output::Pdf, "PDF"),
                    (Output::Text, "TXT"),
                    (Output::Html, "HTML"),
                    (Output::Markdown, "Markdown"),
                ] {
                    push(C::Export(kind), &format!("{title} · {label}"), "");
                }
                for (kind, title) in [(Output::Png, "PNG"), (Output::Svg, "SVG")] {
                    push(
                        C::Export(kind),
                        &format!(
                            "{title} · {} {}",
                            l.t("현재 쪽", "Current page", "現在のページ"),
                            self.export_page() + 1
                        ),
                        "",
                    );
                }
                if self.file.original.is_some() {
                    a!(
                        C::Export(Output::Json),
                        "원본 분석 데이터 · JSON",
                        "Original document data · JSON",
                        "原本の解析データ · JSON"
                    );
                    if self
                        .file
                        .original
                        .as_ref()
                        .is_some_and(|c| c.document().document_text_flow().is_some())
                    {
                        a!(
                            C::Export(Output::SourceText),
                            "원본 줄바꿈 유지 · TXT",
                            "Source line breaks · TXT",
                            "原本の改行を保持 · TXT"
                        );
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    a!(
                        C::Export(Output::SourcePdf),
                        "원본 PDF · rjtd",
                        "Original PDF · rjtd",
                        "原本の PDF · rjtd"
                    );
                }
            }
            P::View => {
                a!(C::Mode(Mode::Edit), "편집", "Edit", "編集");
                a!(C::Mode(Mode::Preview), "미리 보기", "Preview", "プレビュー");
                if self.file.original.is_some() {
                    a!(C::Mode(Mode::Original), "원본 보기", "Original", "原本表示");
                }
                a!(C::Pages(1), "한 쪽", "Single page", "1 ページ");
                a!(C::Pages(2), "두 쪽", "Two pages", "見開き");
                a!(C::Pages(4), "네 쪽", "Four pages", "4 ページ");
                a!(
                    C::Zoom(Zoom::Width),
                    "쪽 너비에 맞춤",
                    "Fit width",
                    "幅に合わせる"
                );
                a!(
                    C::Zoom(Zoom::Page),
                    "쪽 전체에 맞춤",
                    "Fit page",
                    "全体を表示"
                );
                sub!(Zoom);
                a!(
                    C::ToggleTools,
                    "도구 모음",
                    "Toolbar",
                    "ツールバー",
                    "Ctrl+F1"
                );
                if !cfg!(target_os = "macos") {
                    sub!(Settings, "Ctrl+,");
                }
                sub!(More, "F10");
                sub!(Help, "F1");
                sub!(Navigate, "F8");
                a!(
                    C::ToggleMarks,
                    "문단 부호와 공백",
                    "Formatting marks",
                    "編集記号",
                    "Ctrl+Shift+8"
                );
            }
            P::Insert => {
                sub!(InsertTable);
                a!(C::Image, "그림 삽입…", "Insert image…", "画像を挿入…");
                sub!(Link, "Ctrl+K");
                a!(
                    C::InlineImage,
                    "글자 사이에 그림 삽입…",
                    "Insert inline image…",
                    "文字間に画像を挿入…"
                );
                sub!(Symbols, "Alt+F10");
                sub!(Reading, "Alt+R");
                sub!(Footnote, "Ctrl+Alt+F");
                a!(
                    C::PageBreak,
                    "쪽 나누기",
                    "Page break",
                    "改ページ",
                    "Ctrl+Enter"
                );
            }
            P::Writing => {
                a!(C::Direction(false), "가로쓰기", "Horizontal", "横書き");
                a!(C::Direction(true), "세로쓰기", "Vertical", "縦書き");
                a!(
                    C::Format(F::DigitPair),
                    "세로 안 가로쓰기",
                    "Horizontal in vertical",
                    "縦中横",
                    "Alt+Shift+T"
                );
                sub!(Reading, "Alt+R");
                a!(
                    C::Format(F::Script(Script::Super)),
                    "위 첨자",
                    "Superscript",
                    "上付き文字"
                );
                a!(
                    C::Format(F::Script(Script::Sub)),
                    "아래 첨자",
                    "Subscript",
                    "下付き文字"
                );
            }
            P::Format => {
                sub!(Writing, "Alt+V");
                sub!(Character, "Alt+L");
                sub!(Paragraph, "Alt+T");
                sub!(Style, "F6");
                sub!(Face);
                sub!(Size);
                sub!(Ink);
                sub!(Align);
                sub!(Leading);
                a!(
                    C::Format(F::Clear),
                    "글자 서식 지우기",
                    "Clear text formatting",
                    "文字書式のクリア"
                );
            }
            P::Page => {
                sub!(Setup, "F7");
                a!(
                    C::Direction(false),
                    "가로쓰기",
                    "Horizontal writing",
                    "横書き"
                );
                a!(C::Direction(true), "세로쓰기", "Vertical writing", "縦書き");
                sub!(GoTo, "Alt+G");
                a!(
                    C::PageBreak,
                    "쪽 나누기",
                    "Page break",
                    "改ページ",
                    "Ctrl+Enter"
                );
                a!(
                    C::RemoveBreak,
                    "나누기 해제",
                    "Remove break",
                    "区切りを解除"
                );
                a!(
                    C::Navigate(-1),
                    "이전 쪽",
                    "Previous page",
                    "前のページ",
                    "Page Up"
                );
                a!(
                    C::Navigate(1),
                    "다음 쪽",
                    "Next page",
                    "次のページ",
                    "Page Down"
                );
            }
            P::Table => {
                sub!(InsertTable);
                a!(
                    C::Table(TableEdit::SelectCell),
                    "셀 선택",
                    "Select cell",
                    "セルを選択",
                    "Ctrl+Alt+T"
                );
                a!(
                    C::Table(TableEdit::Next),
                    "다음 셀",
                    "Next cell",
                    "次のセル",
                    "Tab"
                );
                a!(
                    C::Table(TableEdit::Previous),
                    "이전 셀",
                    "Previous cell",
                    "前のセル",
                    "Shift+Tab"
                );
                sub!(Add, "Alt+Enter");
                sub!(Delete, "Alt+Delete");
                sub!(Borders);
                a!(
                    C::Table(TableEdit::MergeDown),
                    "아래 셀과 병합",
                    "Merge down",
                    "下のセルと結合"
                );
                a!(
                    C::Table(TableEdit::Split),
                    "셀 병합 해제",
                    "Unmerge cells",
                    "セル結合を解除"
                );
                a!(
                    C::Table(TableEdit::DeleteTable),
                    "표 삭제",
                    "Delete table",
                    "表を削除"
                );
            }
            P::Borders => {
                let set = |rule| C::Table(TableEdit::Rules(rule));
                a!(set(CellRule::default()), "실선", "Solid", "実線");
                a!(
                    set(CellRule {
                        weight: 65,
                        ..Default::default()
                    }),
                    "굵은 선",
                    "Thick",
                    "太線"
                );
                a!(
                    set(CellRule {
                        dashed: true,
                        ..Default::default()
                    }),
                    "파선",
                    "Dashed",
                    "破線"
                );
                a!(
                    set(CellRule {
                        color: 0xff0000,
                        ..Default::default()
                    }),
                    "빨간색",
                    "Red",
                    "赤"
                );
                a!(
                    set(CellRule {
                        edges: 0,
                        ..Default::default()
                    }),
                    "테두리 없음",
                    "No borders",
                    "罫線なし"
                );
                a!(
                    C::Table(TableEdit::ToggleBoundary),
                    "아래 경계선 전환",
                    "Toggle lower edge",
                    "下の罫線を切り替え"
                );
            }
            P::Add => {
                a!(
                    C::Table(TableEdit::AddRow),
                    "아래에 행 추가",
                    "Insert row below",
                    "下に行を挿入"
                );
                a!(
                    C::Table(TableEdit::AddColumn),
                    "오른쪽에 열 추가",
                    "Insert column right",
                    "右に列を挿入"
                );
            }
            P::Delete => {
                a!(
                    C::Table(TableEdit::DeleteRow),
                    "행 삭제",
                    "Delete row",
                    "行を削除"
                );
                a!(
                    C::Table(TableEdit::DeleteColumn),
                    "열 삭제",
                    "Delete column",
                    "列を削除"
                );
            }
            P::Settings => {
                push(
                    C::Language(None),
                    l.t("시스템 언어", "System language", "システム言語"),
                    self.system_language.name(),
                );
                for lang in Language::ALL {
                    push(C::Language(Some(lang)), lang.name(), lang.code());
                }
                a!(
                    C::Theme(Appearance::System),
                    "시스템 설정",
                    "System",
                    "システム設定"
                );
                a!(C::Theme(Appearance::Light), "라이트", "Light", "ライト");
                a!(C::Theme(Appearance::Dark), "다크", "Dark", "ダーク");
            }
            P::More => {
                sub!(File);
                sub!(Edit);
                sub!(View);
                sub!(Insert);
                sub!(Format);
                sub!(Page);
                sub!(Table);
                sub!(Settings, "Ctrl+,");
                sub!(Help);
            }
            P::Character => {
                sub!(Face);
                sub!(Size);
                sub!(Ink);
                a!(C::Format(F::Bold), "굵게", "Bold", "太字", "Ctrl+B");
                a!(C::Format(F::Italic), "기울임", "Italic", "斜体", "Ctrl+I");
                a!(
                    C::Format(F::Underline),
                    "밑줄",
                    "Underline",
                    "下線",
                    "Ctrl+U"
                );
                a!(
                    C::Format(F::SizeBy(1)),
                    "글자 키우기",
                    "Increase size",
                    "文字を大きく",
                    "Ctrl+]"
                );
                a!(
                    C::Format(F::SizeBy(-1)),
                    "글자 줄이기",
                    "Decrease size",
                    "文字を小さく",
                    "Ctrl+["
                );
            }
            P::Paragraph => {
                sub!(Align);
                a!(
                    C::Format(F::First(500)),
                    "첫 줄 들여쓰기 +5 mm",
                    "First line +5 mm",
                    "字下げ +5 mm"
                );
                a!(
                    C::Format(F::First(-500)),
                    "첫 줄 들여쓰기 −5 mm",
                    "First line −5 mm",
                    "字下げ −5 mm"
                );
                a!(
                    C::Format(F::After(100)),
                    "문단 아래 +1 mm",
                    "Space after +1 mm",
                    "段落後 +1 mm"
                );
                a!(
                    C::Format(F::After(-100)),
                    "문단 아래 −1 mm",
                    "Space after −1 mm",
                    "段落後 −1 mm"
                );
                sub!(Leading);
                a!(
                    C::Format(F::Indent(1)),
                    "들여쓰기",
                    "Increase indent",
                    "インデントを増やす"
                );
                a!(
                    C::Format(F::Indent(-1)),
                    "내어쓰기",
                    "Decrease indent",
                    "インデントを減らす"
                );
            }
            P::Style => {
                a!(C::Format(F::Style(0)), "본문", "Normal text", "本文");
                a!(C::Format(F::Style(1)), "제목 1", "Heading 1", "見出し 1");
                a!(C::Format(F::Style(2)), "제목 2", "Heading 2", "見出し 2");
                a!(C::Format(F::Style(3)), "제목 3", "Heading 3", "見出し 3");
            }
            P::Align => {
                a!(
                    C::Format(F::AlignLeft),
                    "왼쪽 정렬",
                    "Align left",
                    "左揃え",
                    "Ctrl+Shift+L"
                );
                a!(
                    C::Format(F::AlignCenter),
                    "가운데 정렬",
                    "Center",
                    "中央揃え",
                    "Alt+Shift+C"
                );
                a!(
                    C::Format(F::AlignRight),
                    "오른쪽 정렬",
                    "Align right",
                    "右揃え",
                    "Alt+Shift+H"
                );
            }
            P::Leading => {
                for n in [4, 5, 6, 7, 8, 10, 12] {
                    push(
                        C::Format(F::Pitch(n * 100)),
                        &format!("{} {n} mm", l.t("고정", "Fixed", "固定")),
                        "",
                    );
                }
                for n in [100, 120, 140, 150, 160, 170, 180, 200, 250, 300] {
                    push(C::Format(F::Leading(n)), &format!("{n}%"), "");
                }
                a!(
                    C::Format(F::LeadingBy(10)),
                    "간격 늘이기",
                    "Increase spacing",
                    "行間を広げる",
                    "Alt+Shift+Z"
                );
                a!(
                    C::Format(F::LeadingBy(-10)),
                    "간격 줄이기",
                    "Decrease spacing",
                    "行間を狭める",
                    "Alt+Shift+A"
                );
            }
            P::Face => {
                for face in Family::matching(&self.font_filter) {
                    push(C::Format(F::Face(face)), face.name(), "");
                }
                #[cfg(target_arch = "wasm32")]
                a!(
                    C::PickFont,
                    "글꼴 파일 사용…",
                    "Use a font file…",
                    "フォントファイルを使用…"
                );
            }
            P::Size => {
                for n in [
                    6, 8, 9, 10, 11, 12, 13, 14, 15, 16, 18, 20, 22, 24, 26, 28, 32, 36, 42, 48,
                    54, 60, 72, 84, 96,
                ] {
                    push(C::Format(F::Size(n)), &format!("{n} pt"), "");
                }
            }
            P::Ink => {
                for &c in self.prefs.colors.iter().chain(SWATCHES.iter()) {
                    push(C::Format(F::Ink(c)), &format!("#{c:06X}"), "");
                }
                a!(
                    C::Format(F::Ink(Style::default().color)),
                    "기본 글자색",
                    "Default text color",
                    "標準の文字色"
                );
            }
            P::Symbols => {
                for symbol in SYMBOLS {
                    push(C::Symbol(symbol), symbol, "");
                }
            }
            _ => {}
        }
        let style = self.draft.style();
        let para = self.para();
        for i in &mut items {
            i.selected = match i.cmd {
                C::Mode(mode) => self.mode == mode,
                C::Theme(theme) => self.prefs.theme == theme,
                C::Language(lang) => self.prefs.language == lang,
                C::Zoom(z) => self.viewport.zoom == z,
                C::Pages(n) => self.viewport.pages == n,
                C::ToggleTools => self.prefs.tools,
                C::ToggleMarks => self.marks && self.mode == Mode::Edit,
                C::Direction(v) => v == self.draft.book().setup.vertical,
                C::Format(f) => match f {
                    F::Bold => style.bold,
                    F::Italic => style.italic,
                    F::DigitPair => style.combine == Combine::Letters,
                    F::Script(v) => style.script == v,
                    F::Underline => style.underline,
                    F::Style(_) => {
                        // These are presets, not persistent style IDs.
                        let mut preset = Style::default();
                        f.apply(Style::default(), &mut preset);
                        style == preset
                            && para.leading == 170
                            && para.pitch.is_none()
                            && para.indent == 0
                            && para.first == 0
                            && para.after == 0
                            && para.list == List::None
                            && self.alignment() == Align::Left
                    }
                    F::Face(f) => f == style.family,
                    F::Size(n) => n == style.size && !style.half_point,
                    F::AlignLeft | F::AlignCenter | F::AlignRight => {
                        f.alignment() == Some(self.alignment())
                    }
                    F::Leading(n) => n == para.leading && para.pitch.is_none(),
                    F::Pitch(n) => Some(n) == para.pitch,
                    F::Ink(c) => c == style.color,
                    _ => false,
                },
                _ => false,
            }
        }
        items
    }
}
