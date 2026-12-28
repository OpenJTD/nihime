use super::{Appearance, Language};
use nihime::{book::*, structure::TableEdit};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Edit,
    Preview,
    Original,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zoom {
    Auto,
    Percent(u16),
    Width,
    Page,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    Document,
    Text,
    SourceText,
    Container(usize),
    Stream(usize, usize),
    Pdf,
    Print,
    Markdown,
    Html,
    Svg,
    Png,
    Json,
    #[cfg(not(target_arch = "wasm32"))]
    SourcePdf,
    Jtd,
    SaveJtd,
}
impl Output {
    pub fn ext(self) -> &'static str {
        match self {
            Self::Document => "odt",
            Self::Text | Self::SourceText => "txt",
            Self::Pdf | Self::Print => "pdf",
            Self::Jtd | Self::SaveJtd => "jtd",
            Self::Container(_) => "cfb",
            Self::Stream(..) => "bin",
            Self::Html => "html",
            Self::Markdown => "md",
            Self::Svg => "svg",
            Self::Png => "png",
            Self::Json => "json",
            #[cfg(not(target_arch = "wasm32"))]
            Self::SourcePdf => "pdf",
        }
    }
    #[cfg(target_arch = "wasm32")]
    pub fn mime(self) -> &'static str {
        match self {
            Self::Document => "application/vnd.oasis.opendocument.text",
            Self::Text | Self::SourceText => "text/plain;charset=utf-8",
            Self::Jtd | Self::SaveJtd | Self::Container(_) | Self::Stream(..) => {
                "application/octet-stream"
            }
            Self::Html => "text/html;charset=utf-8",
            Self::Markdown => "text/markdown;charset=utf-8",
            Self::Svg => "image/svg+xml",
            Self::Png => "image/png",
            Self::Json => "application/json",
            _ => "application/pdf",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    File,
    Exports,
    Navigate,
    Edit,
    View,
    Insert,
    Format,
    Page,
    Table,
    Borders,
    More,
    Recent,
    Settings,
    Face,
    Size,
    Style,
    Ink,
    Align,
    Leading,
    Character,
    Paragraph,
    Add,
    Delete,
    Find,
    Replace,
    GoTo,
    Zoom,
    Setup,
    Picture,
    InsertTable,
    Symbols,
    Stats,
    Confirm,
    Help,
    SourceCopy,
    JtdSave(bool),
    Reading,
    Footnote,
    Link,
    Writing,
}
impl Panel {
    pub fn dialog(self) -> bool {
        use Panel::*;
        matches!(
            self,
            Settings
                | GoTo
                | Zoom
                | Setup
                | Picture
                | InsertTable
                | Symbols
                | Stats
                | Navigate
                | Confirm
                | Help
                | JtdSave(_)
                | SourceCopy
                | Reading
                | Footnote
                | Link
        )
    }
    pub fn search(self) -> bool {
        matches!(self, Self::Find | Self::Replace)
    }
    pub fn title(self, l: Language) -> &'static str {
        use Panel::*;
        match self {
            Navigate => l.t("문서 탐색", "Navigator", "文書ナビ"),
            Exports => l.t(
                "다른 형식으로 내보내기",
                "Export as",
                "形式を選んで書き出し",
            ),
            File => l.t("파일", "File", "ファイル"),
            Link => l.t("하이퍼링크", "Hyperlink", "ハイパーリンク"),
            Footnote => l.t("각주", "Footnote", "脚注"),
            Writing => l.t("글자 배치", "Writing direction", "組方向と文字組み"),
            Reading => l.t("후리가나", "Phonetic guide", "ルビ"),
            Edit => l.t("편집", "Edit", "編集"),
            View => l.t("보기", "View", "表示"),
            Insert => l.t("삽입", "Insert", "挿入"),
            Format => l.t("서식", "Format", "書式"),
            Page => l.t("쪽", "Page", "ページ"),
            Borders => l.t("표 테두리", "Table borders", "表の罫線"),
            Table => l.t("표", "Table", "表"),
            More => l.t("메뉴", "Menu", "メニュー"),
            Recent => l.t("최근 문서", "Recent files", "最近使った文書"),
            Settings => l.t("설정", "Settings", "設定"),
            Face => l.t("글꼴", "Font", "フォント"),
            Size => l.t("글자 크기", "Font size", "文字サイズ"),
            Style => l.t("스타일", "Styles", "スタイル"),
            Ink => l.t("글자색", "Text color", "文字色"),
            Align => l.t("문단 정렬", "Alignment", "配置"),
            Leading => l.t("줄 간격", "Line spacing", "行間"),
            Character => l.t("글자 모양", "Character", "文字の書式"),
            Paragraph => l.t("문단 모양", "Paragraph", "段落の書式"),
            Add => l.t("행·열 추가", "Add row or column", "行・列を挿入"),
            Delete => l.t("행·열 삭제", "Delete row or column", "行・列を削除"),
            Find => l.t("찾기", "Find", "検索"),
            Replace => l.t("찾아 바꾸기", "Find and replace", "置換"),
            GoTo => l.t("이동", "Go to", "移動"),
            Zoom => l.t("확대·축소", "Zoom", "ズーム"),
            Picture => l.t("그림 배치", "Image layout", "画像の配置"),
            Setup => l.t("편집 용지", "Page setup", "用紙設定"),
            InsertTable => l.t("표 삽입", "Insert table", "表の挿入"),
            Symbols => l.t("문자표", "Symbols", "記号と特殊文字"),
            Stats => l.t("문서 정보", "Document info", "文書情報"),
            JtdSave(true) => l.t(
                "JTD 다른 이름으로 저장",
                "Save JTD as",
                "JTD に名前を付けて保存",
            ),
            JtdSave(false) => l.t("JTD 저장", "Save JTD", "JTD を保存"),
            SourceCopy => l.t(
                "JTD 사본 내보내기 · 실험적",
                "Export JTD copy · Experimental",
                "JTD コピーの書き出し · 試験機能",
            ),
            Confirm => l.t(
                "변경 내용을 저장할까요?",
                "Save changes?",
                "変更を保存しますか？",
            ),
            Help => l.t(
                "키보드 단축키",
                "Keyboard shortcuts",
                "キーボードショートカット",
            ),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Cmd {
    New,
    NewWindow,
    Open,
    #[cfg(target_arch = "wasm32")]
    PickFont,
    Recent(usize),
    ClearRecent,
    Save,
    SaveAs,
    SaveOdt,
    Export(Output),
    Quit,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    Clear,
    Find(bool),
    ReplaceOne,
    ReplaceAll,
    Panel(Panel),
    Close,
    Mode(Mode),
    Zoom(Zoom),
    ZoomBy(i16),
    Pages(u8),
    Navigate(i32),
    Section(super::Section),
    IndexPage(usize),
    CopySource,
    Visit(usize),
    Format(Format),
    Table(TableEdit),
    PageBreak,
    RemoveBreak,
    Image,
    InlineImage,
    ResizeImage(i8),
    Symbol(&'static str),
    Direction(bool),
    ToggleTools,
    ToggleMarks,
    Theme(Appearance),
    Language(Option<Language>),
    Accept,
    Discard,
    GoLine,
}

impl Cmd {
    pub fn enabled_for_edit_only(self) -> bool {
        use Cmd::*;
        matches!(
            self,
            Direction(_)
                | Format(_)
                | Table(_)
                | PageBreak
                | RemoveBreak
                | Image
                | InlineImage
                | ResizeImage(_)
                | Symbol(_)
                | Undo
                | Redo
                | Cut
                | Paste
                | Clear
                | ReplaceOne
                | ReplaceAll
        )
    }
}

pub fn shortcut(key: &str, primary: bool, shift: bool, alt: bool) -> Option<Cmd> {
    use super::commands::{Panel as P, Zoom as Z};
    use Cmd::*;
    use nihime::book::Format as F;
    let name = key
        .strip_prefix("Key")
        .or_else(|| key.strip_prefix("Digit"))
        .unwrap_or(key)
        .to_ascii_lowercase();
    let key = name.as_str();
    let command = match (primary, alt, shift, key) {
        (_, _, _, "escape") => Close,
        (false, false, _, "f6") => Panel(P::Style),
        (false, false, _, "f7") => Panel(P::Setup),
        (false, false, _, "f10") => Panel(P::More),
        (true, false, false, "comma" | ",") => Panel(P::Settings),
        (true, true, _, "o") => Panel(P::Recent),
        (true, true, _, "t") => Table(TableEdit::SelectCell),
        (false, true, false, "n") => New,
        (false, true, false, "g") => Panel(P::GoTo),
        (false, true, false, "l") => Panel(P::Character),
        (false, true, false, "t") => Panel(P::Paragraph),
        (false, true, false, "r") => Panel(P::Reading),
        (false, true, false, "v") => Panel(P::Writing),
        (false, false, false, "f8") => Panel(P::Navigate),
        (true, false, true, "e") => Panel(P::Exports),
        (true, true, false, "f") => Panel(P::Footnote),
        (false, true, true, "t") => Format(F::DigitPair),
        (false, true, true, "e") => Format(F::SizeBy(1)),
        (false, true, true, "r") => Format(F::SizeBy(-1)),
        (false, true, true, "z") => Format(F::LeadingBy(10)),
        (false, true, true, "a") => Format(F::LeadingBy(-10)),
        (false, true, true, "h") => Format(F::AlignRight),
        (false, true, true, "c") => Format(F::AlignCenter),
        (false, true, _, "enter") => Panel(P::Add),
        (false, true, _, "delete" | "backspace") => Panel(P::Delete),
        (false, true, _, "f10") => Panel(P::Symbols),
        (true, false, true, "n") => NewWindow,
        (true, false, _, "n") => New,
        (true, false, _, "o") => Open,
        (true, false, true, "s") => SaveAs,
        (true, false, _, "s") => Save,
        (true, false, _, "p") => Export(Output::Print),
        (true, false, _, "e") => Export(Output::Pdf),
        (true, false, _, "w" | "q") => Quit,
        (true, false, true, "z") | (true, false, _, "y") => Redo,
        (true, false, _, "z") => Undo,
        (true, false, _, "x") => Cut,
        (true, false, _, "c") => Copy,
        (true, false, _, "v") => Paste,
        (true, false, _, "a") => SelectAll,
        (true, false, _, "f") => Panel(P::Find),
        (true, false, _, "f2" | "h") => Panel(P::Replace),
        (true, false, true, "l") => Format(F::AlignLeft),
        (true, false, _, "l") => Find(false),
        (true, false, _, "g") => Find(shift),
        (true, false, false, "k") => Panel(P::Link),
        (true, false, _, "b") => Format(F::Bold),
        (true, false, _, "i") => Format(F::Italic),
        (true, false, _, "u") => Format(F::Underline),
        (true, false, _, "bracketright" | "]") => Format(F::SizeBy(1)),
        (true, false, _, "bracketleft" | "[") => Format(F::SizeBy(-1)),
        (true, false, false, "enter") => PageBreak,
        (true, false, _, "=" | "+" | "equal" | "numpadadd") => ZoomBy(10),
        (true, false, _, "-" | "minus" | "numpadsubtract") => ZoomBy(-10),
        (true, false, _, "0") => Zoom(Z::Percent(100)),
        (true, false, _, "f1") => ToggleTools,
        (true, false, true, "8" | "digit8" | "*") => ToggleMarks,
        (false, false, _, "f1") => Panel(P::Help),
        _ => return None,
    };
    Some(command)
}
