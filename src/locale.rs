use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Ko,
    #[default]
    En,
    Ja,
}

impl Language {
    pub const ALL: [Self; 3] = [Self::Ko, Self::En, Self::Ja];

    pub fn detect(locale: &str) -> Self {
        match locale
            .split(['-', '_', '.'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str()
        {
            "ko" => Self::Ko,
            "ja" => Self::Ja,
            _ => Self::En,
        }
    }
    pub fn code(self) -> &'static str {
        self.t("ko", "en", "ja")
    }
    pub fn product(self) -> &'static str {
        self.t("니히메", "Nihime", "二姫")
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Ko => "한국어",
            Self::En => "English",
            Self::Ja => "日本語",
        }
    }
    pub fn t<'a>(self, ko: &'a str, en: &'a str, ja: &'a str) -> &'a str {
        match self {
            Self::Ko => ko,
            Self::En => en,
            Self::Ja => ja,
        }
    }
    pub fn untitled(self) -> &'static str {
        self.t("제목 없음", "Untitled", "無題")
    }
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub enum Problem {
    FileSize,
    TextSize,
    BadText,
    Unsupported,
    InvalidJtd,
    Stream,
    InvalidOdt,
    UnsupportedOdt,
    Read,
    Write,
    Conflict,
    Name,
    Page,
    Image,
    TooComplex,
    Pdf,
    Print,
    Clipboard,
    Table,
    Select,
    Input,
    Settings,
    Window,
    NoMatch,
    SourceCopy,
    JtdLength,
    JtdFormat,
    JtdNote,
    JtdDecoration,
    JtdParagraph,
    JtdSection,
    JtdObject,
    JtdTable,
    JtdDigits,
    #[cfg(target_arch = "wasm32")]
    Font,
    #[cfg(target_arch = "wasm32")]
    FontLimit,
    Backup,
    Running,
    Ruby,
    Note,
    Link,
    Sheet,
    Export,
}

pub type Result<T> = std::result::Result<T, Problem>;

impl Problem {
    pub fn message(self, l: Language) -> &'static str {
        use Problem::*;
        match self {
            Link=>l.t("HTTP 또는 HTTPS 주소를 입력하세요. 링크는 주석과 겹치지 않는 한 줄에 넣을 수 있습니다.","Use an HTTP or HTTPS address on one line outside other annotations.","HTTP または HTTPS のアドレスを入力し、他の注と重ならない 1 行を選択してください。"),
            Note=>l.t("각주는 한 줄에 512자까지 입력할 수 있습니다. 루비와 겹치지 않는 위치를 선택하세요.","Use up to 512 characters on one line. Place the note outside phonetic guides.","脚注は 1 行 512 文字以内です。ルビと重ならない位置を選んでください。"),
            Sheet=>l.t("이 문서 시트의 본문을 읽을 수 없습니다.","Could not read this document sheet.","この文書シートの本文を読み込めません。"),
            Export=>l.t("이 보기에서는 내보낼 수 없습니다. 원본과 파일 형식을 확인하세요.","This view cannot be exported in the selected format.","この表示は選択した形式で書き出せません。"),
            Ruby=>l.t("한 줄에서 읽는 법을 붙일 글자를 선택하세요.","Select text on one line for a phonetic guide.","ルビを付ける文字を 1 行内で選択してください。"),
            Running=>l.t("머리말과 꼬리말은 각각 한 줄, 80자까지 입력하세요.","Use a single line of up to 80 characters per header or footer.","ヘッダーとフッターはそれぞれ 1 行 80 文字以内にしてください。"),
            SourceCopy=>l.t("이 위치의 글자는 JTD로 저장할 수 없습니다. ODT로 저장하면 편집 내용을 유지할 수 있습니다.","This text cannot be safely changed in the JTD. Save as ODT to keep the edits.","この箇所の変更は JTD で保存できません。編集内容は ODT で保存してください。"),
            JtdLength=>l.t("본문 길이가 바뀌었습니다. 같은 길이로 수정하거나 ODT로 저장하세요.","Text length changed. Restore the original length or save as ODT.","本文の長さが変わりました。元の長さに戻すか ODT で保存してください。"),
            #[cfg(target_arch="wasm32")]
            Font=>l.t("글꼴을 열지 못했습니다. 단일 TTF 또는 OTF 파일을 선택하세요.","Cannot open this font. Choose a single TTF or OTF face.","このフォントを開けません。単一の TTF または OTF を選んでください。"),
            #[cfg(target_arch="wasm32")]
            FontLimit=>l.t("글꼴은 파일당 16MB, 탭당 16종과 총 64MB까지 지원합니다.","Choose fonts up to 16 MB each, 16 families and 64 MB per tab.","フォントは各 16 MB、タブあたり 16 種類、合計 64 MB までです。"),
            JtdNote=>l.t("JTD에는 *1 각주 한 개만 추가할 수 있습니다.","JTD supports a single *1 footnote.","JTD に追加できる脚注は *1 の 1 件だけです。"),
            JtdDecoration=>l.t("이 문자 장식이나 자간은 JTD에 기록할 수 없습니다.","JTD cannot preserve this decoration or character spacing.","この文字装飾や字間は JTD に保存できません。"),
            JtdParagraph=>l.t("목록과 양쪽·배분 정렬은 JTD에 기록할 수 없습니다.","JTD cannot preserve lists, justification or distributed alignment.","リスト、両端揃え、均等割り付けは JTD に保存できません。"),
            JtdSection=>l.t("JTD에는 한 단과 문서 전체의 용지 설정을 사용할 수 있습니다.","Use a single column and one paper setup for the whole JTD.","JTD では段組みを 1 段にし、文書全体に同じ用紙設定を使用してください。"),
            JtdObject=>l.t("이 개체의 변경은 JTD에 기록할 수 없습니다.","This object change cannot be written to JTD.","このオブジェクトの変更は JTD に保存できません。"),
            JtdTable=>l.t("이 표의 병합 방향, 행 높이 또는 선·문단 설정을 JTD에 저장할 수 없습니다.","JTD cannot preserve this table’s merge direction, row height, border or paragraph settings.","この表の結合方向、行の高さ、罫線や段落の設定は JTD に保存できません。"),
            JtdDigits=>l.t("세로 안 가로쓰기는 세로 문서의 반각 숫자 두 자리만 지원합니다.","Use two ASCII digits at a time in vertical text.","縦中横は縦書き文書の半角数字 2 桁に対応します。"),
            JtdFormat=>l.t("서식이나 개체 변경을 JTD에 보존할 수 없습니다. ODT로 저장하세요.","The JTD cannot retain these formatting or object changes. Save as ODT.","書式やオブジェクトの変更は JTD に保存できません。ODT で保存してください。"),
            Backup=>l.t("백업을 만들 수 없어 원본을 유지했습니다. 다른 이름으로 저장하세요.","Could not create a backup. The original is unchanged. Use Save as.","バックアップを作成できません。原本は変更していません。別名で保存してください。"),
            FileSize => l.t("16 MiB 이하의 파일을 선택하세요.","Choose a file up to 16 MiB.","16 MiB 以下のファイルを選んでください。"),
            TextSize => l.t("본문은 1 MiB, 2만 줄까지 편집할 수 있습니다.","Text is limited to 1 MiB and 20,000 lines.","本文の上限は 1 MiB、2 万行です。"),
            BadText => l.t("UTF-8 텍스트인지 확인하세요.","Choose a valid UTF-8 text file.","UTF-8 形式のテキストを選んでください。"),
            Unsupported => l.t("JTD, JTT, JTTC, ODT, TXT 파일을 선택하세요.","Choose a JTD, JTT, JTTC, ODT or TXT file.","JTD・JTT・JTTC・ODT・TXT を選んでください。"),
            Stream => l.t("원본 데이터를 온전히 읽지 못해 추출하지 않았습니다.", "Could not read the complete source data. Nothing was extracted.", "原本のデータを完全に読み取れないため、抽出できませんでした。"),
            InvalidJtd => l.t("일태랑 문서를 읽지 못했습니다. 파일 형식과 손상 여부를 확인하세요.","Could not read the Ichitaro document. Check the file format and contents.","一太郎文書を読み込めません。ファイルを確認してください。"),
            InvalidOdt => l.t("ODT 문서를 읽지 못했습니다. 파일을 확인하세요.","Could not read this ODT file. Check its contents.","ODT 文書を開けません。ファイルを確認してください。"),
            UnsupportedOdt => l.t("이 ODT의 일부 구조를 안전하게 읽을 수 없습니다.","This ODT uses a structure the editor cannot safely import.","この ODT の構造には対応していません。"),
            Read => l.t("파일을 열 수 없습니다. 경로와 권한을 확인하세요.","Cannot open the file. Check its location and permissions.","ファイルの場所とアクセス権を確認してください。"),
            Write => l.t("저장하지 못했습니다. 다른 위치를 선택하세요.","Could not save. Choose another location.","保存できませんでした。別の保存先を選んでください。"),
            Conflict => l.t("디스크의 파일이 바뀌었습니다. 다른 이름으로 저장하세요.","The file on disk has changed. Use Save As to keep both versions.","ファイルが別の場所で変更されました。別名で保存してください。"),
            Name => l.t("파일 이름과 확장자를 확인하세요.","Check the filename and extension.","ファイル名と拡張子を確認してください。"),
            Page => l.t("쪽을 표시할 수 없습니다. 쪽 번호와 용지를 확인하세요.","Cannot display this page. Check the page number and paper settings.","ページ番号と用紙の設定を確認してください。"),
            Image => l.t("PNG 또는 JPEG 그림을 선택하세요. 최대 8 MiB, 1600만 화소입니다.","Choose PNG or JPEG up to 8 MiB and 16 megapixels.","8 MiB・1600 万画素までの PNG または JPEG を選んでください。"),
            TooComplex => l.t("문서가 너무 복잡합니다. 분량이나 개체 수를 줄이세요.","The document is too complex. Reduce its length or number of objects.","文書が複雑すぎます。分量やオブジェクト数を減らしてください。"),
            Pdf => l.t("PDF를 만들지 못했습니다. 용지와 문서 크기를 확인하세요.","PDF creation failed. Check the page setup and document size.","PDF を作成できません。用紙と文書サイズを確認してください。"),
            Print => l.t("인쇄 대화상자를 열 수 없습니다. PDF로 내보내세요.","Could not open the print dialog. Export PDF instead.","印刷画面を開けません。PDF に書き出してください。"),
            Clipboard => l.t("클립보드에 접근할 수 없습니다. 키보드 단축키를 사용하세요.","Clipboard access unavailable. Use the keyboard shortcut.","クリップボードにアクセスできません。キーボードで操作してください。"),
            Table => l.t("표의 셀을 선택하세요. 한 표는 100행, 20열까지 지원합니다.","Select a table cell. A table can have up to 100 rows and 20 columns.","表のセルを選択してください。上限は 100 行・20 列です。"),
            Select => l.t("먼저 본문을 선택하세요.","Select some text first.","先に本文を選択してください。"),
            Input => l.t("입력값을 확인하세요.","Check the value and try again.","入力値を確認してください。"),
            Settings => l.t("설정 변경을 저장하지 못했습니다.","Could not save preferences.","設定を保存できませんでした。"),
            Window => l.t("새 창을 열 수 없습니다.","Could not open a new window.","新しいウィンドウを開けません。"),
            NoMatch => l.t("일치하는 내용이 없습니다.","No matches found.","一致する文字列がありません。"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chooses_supported_locale_without_changing_content() {
        for (tag, l) in [
            ("ko_KR.UTF-8", Language::Ko),
            ("EN-US", Language::En),
            ("ja-JP", Language::Ja),
            ("fr", Language::En),
        ] {
            assert_eq!(Language::detect(tag), l);
            assert_eq!(Language::detect(l.code()), l);
        }
    }
}
