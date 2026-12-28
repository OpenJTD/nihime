//! Index the editor and the immutable JTD model separately. Byte offsets
//! are valid only for the draft that was on screen when the panel opened.
use super::*;
use rjtd_model::{Document, DocumentCore};
use std::ops::Range;

pub const ROWS: usize = 8;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Section {
    #[default]
    Edited,
    Contents,
    Objects,
    Details,
    Storage,
    Body,
    Sheets,
}

impl Section {
    pub fn tab(self) -> Self {
        if self == Self::Storage {
            Self::Details
        } else {
            self
        }
    }
    pub fn title(self, l: Language) -> &'static str {
        match self {
            Self::Edited => l.t("편집본", "Draft", "編集内容"),
            Self::Contents => l.t("목차", "Contents", "目次"),
            Self::Objects => l.t("개체", "Objects", "オブジェクト"),
            Self::Storage => l.t("내부 파일", "Storage", "内部ファイル"),
            Self::Body => l.t("원문", "Text", "原文"),
            Self::Details => l.t("원본 정보", "Source", "原本情報"),
            Self::Sheets => l.t("시트", "Sheets", "シート"),
        }
    }
}
#[derive(Clone)]
pub enum Target {
    Info,
    Storage,
    Extract(Output),
    Edited(Range<usize>),
    Original(usize),
    Text(String),
    Picture(usize, usize),
    Sheet(usize),
}
impl Target {
    pub fn label(&self, l: Language) -> &'static str {
        match self {
            Target::Info => "",
            Target::Extract(_) => l.t("추출", "Extract", "抽出"),
            Target::Storage | Target::Sheet(_) => l.t("열기", "Open", "開く"),
            Target::Text(_) | Target::Picture(..) => l.t("삽입", "Insert", "挿入"),
            Target::Edited(_) | Target::Original(_) => l.t("이동", "Go", "移動"),
        }
    }
}
pub struct Entry {
    pub key: String,
    pub value: String,
    pub target: Target,
}
#[derive(Default)]
pub struct Navigator {
    pub entries: Vec<Entry>,
    pub section: Section,
    pub page: usize,
    pub truncated: bool,
    pub copied: bool,
    pub cursor: Option<usize>,
    // A sheet-only archive has no root body to show. Keep the previous
    // document open until the user selects a readable sheet.
    pub picker: Option<Arc<Document>>,
}
fn short(label: &str) -> String {
    let mut c = label
        .split_whitespace()
        .flat_map(|s| s.chars().chain([' ']));
    let mut text = c.by_ref().take(94).collect::<String>();
    if c.next().is_some() {
        text.push('…')
    }
    text.trim().to_owned()
}
impl Navigator {
    fn push(&mut self, k: impl AsRef<str>, v: impl AsRef<str>, target: Target) {
        if self.entries.len() >= 4096 {
            self.truncated = true;
            return;
        }
        self.entries.push(Entry {
            key: short(k.as_ref()),
            value: short(v.as_ref()),
            target,
        });
    }
    fn info(&mut self, key: &str, value: impl ToString) {
        self.push(key, value.to_string(), Target::Info);
    }
    fn text(&mut self, name: impl AsRef<str>, s: &str) {
        let value = document::normalize(s);
        let action = if !value.trim().is_empty()
            && value.len() <= 4096
            && document::validate(&value).is_ok()
            && !value.contains('\u{fffc}')
        {
            Target::Text(value)
        } else {
            Target::Info
        };
        self.push(name, s, action)
    }
    fn original_text(&mut self, doc: &Document) -> Result<()> {
        use unicode_segmentation::UnicodeSegmentation;
        let text = document::normalize(&document::source_text(doc)?);
        // Split long lines into bounded display runs without losing the original
        // spaces. The clipboard and export read the complete, untouched model.
        for (i, line) in text.split_terminator('\n').enumerate() {
            let mut graphemes = line.graphemes(true).peekable();
            let mut key = (i + 1).to_string();
            loop {
                if self.entries.len() == 4096 {
                    self.truncated = true;
                    return Ok(());
                }
                self.entries.push(Entry {
                    key: std::mem::take(&mut key),
                    value: graphemes.by_ref().take(96).collect(),
                    target: Target::Info,
                });
                if graphemes.peek().is_none() {
                    break;
                }
            }
        }
        Ok(())
    }
    fn edited(&mut self, l: Language, b: &Book, layout: &Layout) {
        let mut pos = 0;
        let mut table = 0;
        let mut page = 0;
        for (line, p) in b.text.split('\n').zip(&b.paragraphs) {
            let end = pos + line.len();
            let label = if p.table != 0 && p.table != table {
                Some(Panel::Table.title(l))
            } else if p.picture.is_some() {
                Some(l.t("그림", "Picture", "画像"))
            } else if !line.is_empty()
                && (b.style(pos).size >= 16
                    || b.style(pos).bold && line.chars().take(61).count() <= 60)
            {
                Some(l.t("제목", "Heading", "見出し"))
            } else {
                None
            };
            if let Some(label) = label {
                while layout
                    .pages
                    .get(page + 1)
                    .and_then(|p| p.lines.first())
                    .is_some_and(|line| line.start() <= pos)
                {
                    page += 1;
                }
                let n = page + 1;
                self.push(
                    format!("{label} · {n}"),
                    line.replace('\u{fffc}', "▧"),
                    Target::Edited(pos..end),
                );
            }
            table = p.table;
            pos = end + 1;
        }
        for field in &b.references {
            let (key, label) = match &field.kind {
                StoredField::Link(url) => (Panel::Link.title(l), url.as_str()),
                StoredField::Page => (
                    l.t("저장된 쪽 번호", "Stored page number", "保存したページ番号"),
                    &b.text[field.base.clone()],
                ),
                StoredField::PrintDate => (
                    l.t("저장된 인쇄일", "Stored print date", "保存した印刷日"),
                    &b.text[field.base.clone()],
                ),
            };
            self.push(key, label, Target::Edited(field.base.clone()))
        }
        for r in &b.ruby {
            self.push(
                Panel::Reading.title(l),
                format!("{}  ·  {}", &b.text[r.base.clone()], r.reading),
                Target::Edited(r.base.clone()),
            )
        }
        for n in &b.notes {
            self.push(
                Panel::Footnote.title(l),
                format!("{}  {}", &b.text[n.base.clone()], n.text),
                Target::Edited(n.base.clone()),
            )
        }
        for (i, page) in layout.pages.iter().enumerate() {
            if let Some(line) = page.lines.first() {
                let from = line.start();
                let preview = b.text[from..].chars().take(78).collect::<String>();
                self.push(
                    format!("{} {}", Panel::Page.title(l), i + 1),
                    preview,
                    Target::Edited(from..from),
                );
            }
        }
    }
    fn contents(&mut self, l: Language, core: &DocumentCore) {
        let d = core.document();
        for item in d.toc_entries() {
            let target = item
                .page_label()
                .trim()
                .parse::<usize>()
                .ok()
                .filter(|&p| (1..=core.page_count() as usize).contains(&p))
                .map_or(Target::Info, |p| Target::Original(p - 1));
            self.push(
                format!("{} {}", Panel::Page.title(l), item.page_label()),
                item.title(),
                target,
            )
        }
        for name in d.bookmark_name_candidates() {
            self.info(l.t("책갈피", "Bookmark", "ブックマーク"), name.name());
        }
        for n in 0..core.page_count().min(4096) {
            self.push(
                format!("{} {}", Panel::Page.title(l), n + 1),
                l.t("원본 보기", "Original", "原本表示"),
                Target::Original(n as usize),
            );
        }
    }
    fn objects(&mut self, l: Language, d: &Document) {
        for field in d.text_field_candidates() {
            let key = format!(
                "{} · {}",
                l.t("필드", "Field", "フィールド"),
                field.kind().as_str()
            );
            self.text(key, field.cached_value());
            if !field.argument().is_empty() {
                self.info(l.t("참조", "Reference", "参照先"), field.argument())
            }
        }
        for v in d.auto_texts() {
            self.text(l.t("상용구", "AutoText", "定型文"), v.text())
        }
        for v in d.footnote_text_candidates() {
            self.text(
                format!("{} {}", Panel::Footnote.title(l), v.marker()),
                v.text(),
            )
        }
        for v in d.equation_candidates() {
            let text = v.glyphs().iter().map(|g| g.text()).collect::<String>();
            self.text(l.t("수식 문자", "Equation glyphs", "数式の文字"), &text);
        }
        for shape in d.figure_shape_candidates() {
            self.info(
                l.t("도형", "Shape", "図形"),
                format!("{} · {}", shape.kind(), geometry(shape.frame_mm100())),
            );
        }
        for image in d.image_frame_candidates() {
            self.info(
                l.t("그림", "Picture", "画像"),
                format!(
                    "{} · {}",
                    image.mode().as_str(),
                    geometry(image.geometry_mm100())
                ),
            );
        }
        // Payloads are separate from placement evidence. Let the user
        // recover a supported picture even if its anchor was ambiguous.
        for (object, stream) in d.object_stream_candidates().iter().enumerate() {
            for (part, data) in stream.image_payload_spans().iter().enumerate() {
                let target = if matches!(data.mime(), "image/png" | "image/jpeg")
                    && data.len() <= document::MAX_FILE
                {
                    Target::Picture(object, part)
                } else {
                    Target::Info
                };
                self.push(
                    format!(
                        "{} {}.{}",
                        l.t("저장된 그림", "Embedded image", "埋め込み画像"),
                        object + 1,
                        part + 1
                    ),
                    format!("{}  ·  {} B", data.mime(), data.len()),
                    target,
                );
            }
        }
        for t in d.table_candidates() {
            self.info(
                Panel::Table.title(l),
                format!("{} × {}", t.intervals().len(), t.max_column_segment_count()),
            )
        }
        if let Some(areas) = d.running_text_source_candidate() {
            for slot in areas.slots() {
                if !slot.text().trim().is_empty() {
                    self.text(
                        l.t("머리말·꼬리말", "Running text", "ヘッダー・フッター"),
                        slot.text(),
                    )
                }
            }
        }
    }
    fn details(&mut self, l: Language, c: &DocumentCore) {
        let d = c.document();
        self.info(l.t("원본", "Original", "原本"), c.file_name());
        if !d.source_containers().is_empty() {
            self.push(
                Section::Storage.title(l),
                l.t(
                    "원본 컨테이너와 스트림",
                    "Original containers and streams",
                    "原本のコンテナとストリーム",
                ),
                Target::Storage,
            );
        }
        if let Some(title) = d.metadata().title() {
            self.info(l.t("제목", "Title", "タイトル"), title)
        }
        self.info(
            l.t("표시 쪽 수", "Rendered pages", "表示ページ数"),
            c.page_count(),
        );
        if let Some(n) = d.metadata().saved_logical_page_count_candidate() {
            self.info(l.t("저장된 쪽 수", "Stored pages", "保存ページ数"), n)
        }
        self.info(
            Panel::Writing.title(l),
            if c.writing_mode() == rjtd_model::WritingMode::VerticalRl {
                l.t("세로쓰기", "Vertical", "縦書き")
            } else {
                l.t("가로쓰기", "Horizontal", "横書き")
            },
        );
        if let Some((w, h)) = d.page_size_mm100_candidate() {
            self.info(
                Panel::Setup.title(l),
                format!("{:.2} × {:.2} mm", w as f32 / 100., h as f32 / 100.),
            )
        }
        if let Some(m) = d.page_margins_mm100_candidate() {
            self.info(
                l.t("여백", "Margins", "余白"),
                format!(
                    "{} mm",
                    m.map(|n| format!("{:.2}", f32::from(n) / 100.)).join(" / ")
                ),
            )
        }
        if let Some(sections) = d.section_source_candidate() {
            let sizes = [sections.default_size_mm100(), sections.custom_size_mm100()];
            for (page, custom) in sections.custom_style_pages().iter().enumerate() {
                let (w, h) = sizes[usize::from(*custom)];
                self.push(
                    format!("{} {}", Panel::Page.title(l), page + 1),
                    format!("{:.2} × {:.2} mm", w as f32 / 100., h as f32 / 100.),
                    if page < c.page_count() as usize {
                        Target::Original(page)
                    } else {
                        Target::Info
                    },
                );
            }
        }
        if let Some(enabled) = d.english_justification_candidate() {
            self.info(
                l.t("영문 균등 배치", "English justification", "欧文の両端揃え"),
                if enabled {
                    l.t("켜짐", "On", "オン")
                } else {
                    l.t("꺼짐", "Off", "オフ")
                },
            );
        }
        if let Some(spacing) = d.character_spacing_percent_candidate() {
            self.info(
                l.t("자간", "Character spacing", "文字間隔"),
                format!("{spacing}%"),
            )
        }
        if let Some(flow) = d.document_text_flow() {
            let pitches: std::collections::BTreeSet<_> = flow
                .events()
                .iter()
                .filter_map(|e| e.fixed_pitch_mm100_candidate())
                .collect();
            for pitch in pitches {
                self.info(
                    Panel::Leading.title(l),
                    format!("{:.2} mm", f32::from(pitch) / 100.),
                )
            }
        }
        self.info(
            l.t("세로 안 가로쓰기", "Horizontal in vertical", "縦中横"),
            d.tatechuyoko_candidates().len(),
        );
        self.info(
            l.t("쪽 표시", "Page marks", "ページ記号"),
            d.page_marks().len(),
        );
        self.info(
            l.t("용지 표시", "Paper marks", "用紙記号"),
            d.paper_marks().len(),
        );
        if let Some(lines) = d.source_line_range_candidates() {
            self.info(l.t("원본 행", "Source lines", "原本の行"), lines.len());
        }
        self.info(
            l.t("미해석 서식", "Unknown styles", "未解析の書式"),
            d.unknown_styles().len(),
        );
        self.info(
            l.t("미해석 개체", "Unknown objects", "未解析のオブジェクト"),
            d.unknown_objects().len(),
        );
        self.info(
            l.t("분석한 스트림", "Model streams", "解析済みのストリーム"),
            d.raw_streams().len(),
        );
        for f in d.fonts() {
            self.info(Panel::Face.title(l), f.name())
        }
    }
    fn storage(&mut self, l: Language, d: &Document) {
        for (i, source) in d.source_containers().iter().enumerate() {
            let label = if i == 0 {
                l.t("입력 파일", "Input file", "入力ファイル")
            } else {
                l.t("내부 문서", "Inner document", "内部文書")
            };
            let action = if source.bytes().len() <= document::MAX_STREAM {
                Target::Extract(Output::Container(i))
            } else {
                Target::Info
            };
            self.push(
                format!("{} · CFB {}", label, i + 1),
                format!("{} B", source.bytes().len()),
                action,
            );
            let Ok(entries) = source.directory_entries() else {
                self.info(
                    label,
                    l.t(
                        "목록을 읽을 수 없습니다.",
                        "Directory unavailable.",
                        "一覧を読み取れません。",
                    ),
                );
                continue;
            };
            for item in entries {
                if self.truncated {
                    return;
                }
                let kind = item.kind().as_str();
                if kind == "root" || kind == "unknown" && item.name().is_empty() && item.size() == 0
                {
                    continue;
                }
                let name = item.path().map(str::to_owned).unwrap_or_else(|| {
                    format!(
                        "[{}] {}",
                        l.t("경로 없음", "No path", "パスなし"),
                        item.name()
                    )
                });
                let key = format!("CFB {} · #{}", i + 1, item.id());
                let action = if kind == "stream" && item.size() <= document::MAX_STREAM as u64 {
                    Target::Extract(Output::Stream(i, item.id()))
                } else {
                    Target::Info
                };
                let value = match kind {
                    "storage" => format!("{name}/"),
                    "stream" => format!("{} B · {name}", item.size()),
                    _ => format!("? · {name}"),
                };
                self.push(key, value, action);
            }
        }
    }
    fn sheets(&mut self, l: Language, d: &Document) -> Result<()> {
        let inventory = d.document_sheets().map_err(|_| Problem::InvalidJtd)?;
        for (i, sheet) in inventory.sheets.iter().enumerate() {
            let label = sheet
                .name_candidate()
                .map(str::to_owned)
                .unwrap_or_else(|| format!("{} {}", Section::Sheets.title(l), i + 1));
            self.push(
                label,
                sheet.body().path().unwrap_or_default(),
                Target::Sheet(i),
            );
        }
        Ok(())
    }
}
fn geometry([x, y, w, h]: [u16; 4]) -> String {
    format!(
        "{:.1} × {:.1} mm  ·  ({:.1}, {:.1})",
        f32::from(w) / 100.,
        f32::from(h) / 100.,
        f32::from(x) / 100.,
        f32::from(y) / 100.
    )
}
impl Editor {
    pub fn navigate_section(&mut self, section: Section) -> Result<()> {
        let l = self.lang();
        let mut nav = Navigator {
            section,
            ..Default::default()
        };
        if section == Section::Edited {
            nav.edited(l, self.draft.book(), &self.layout);
        } else if section == Section::Sheets {
            let doc = self
                .archive
                .as_deref()
                .or_else(|| self.file.original.as_ref().map(DocumentCore::document))
                .ok_or(Problem::InvalidJtd)?;
            nav.sheets(l, doc)?;
        } else {
            let original = self.file.original.as_ref().ok_or(Problem::InvalidJtd)?;
            match section {
                Section::Contents => nav.contents(l, original),
                Section::Objects => nav.objects(l, original.document()),
                Section::Details => nav.details(l, original),
                Section::Storage => nav.storage(l, original.document()),
                Section::Body => nav.original_text(original.document())?,
                _ => unreachable!(),
            }
        }
        self.nav = nav;
        Ok(())
    }
    pub fn choose_archive(&mut self, data: &Loaded) -> Result<()> {
        let doc = Document::open_sheet_archive_with_limits(&data.bytes, Default::default())
            .map_err(|_| Problem::InvalidJtd)?;
        let mut nav = Navigator {
            section: Section::Sheets,
            ..Default::default()
        };
        nav.sheets(self.lang(), &doc)?;
        // Do not offer recovery of a damaged or protected root as an empty document.
        if !doc
            .document_sheets()
            .map_err(|_| Problem::InvalidJtd)?
            .sheets
            .iter()
            .any(|s| s.storage_id_candidate().is_some())
        {
            return Err(Problem::InvalidJtd);
        }
        nav.picker = Some(Arc::new(doc));
        self.nav = nav;
        self.panel = Some(Panel::Navigate);
        Ok(())
    }
    pub fn visit(&mut self, index: usize) -> Result<Task<Message>> {
        if self.panel != Some(Panel::Navigate) {
            return Ok(Task::none());
        }
        let target = self
            .nav
            .entries
            .get(index)
            .ok_or(Problem::Input)?
            .target
            .clone();
        match target {
            Target::Info => return Ok(Task::none()),
            Target::Storage => return self.command(Cmd::Section(Section::Storage)),
            Target::Extract(format) => return self.command(Cmd::Export(format)),
            Target::Picture(object, part) => {
                let data = self
                    .file
                    .original
                    .as_ref()
                    .ok_or(Problem::InvalidJtd)?
                    .document()
                    .object_stream_candidates()
                    .get(object)
                    .and_then(|s| s.image_payload_spans().get(part))
                    .filter(|d| d.len() <= document::MAX_FILE)
                    .ok_or(Problem::Image)?;
                let picture = Picture::parse(Arc::from(data.payload()))?;
                let collapse = self.mode != Mode::Edit;
                self.set_mode(Mode::Edit)?;
                self.change(move |d| {
                    if collapse {
                        d.select(d.focus(), d.focus())
                    }
                    d.insert_picture(picture)
                })?;
            }
            Target::Text(value) => {
                if self.mode != Mode::Edit {
                    // A selection hidden by Original/Preview is not a replacement request.
                    let caret = self.draft.focus();
                    self.draft.select(caret, caret);
                }
                self.set_mode(Mode::Edit)?;
                self.insert(&value)?;
            }
            Target::Edited(range) => {
                self.set_mode(Mode::Edit)?;
                self.draft.select(range.start, range.end);
                self.reveal()
            }
            Target::Original(page) => {
                self.set_mode(Mode::Original)?;
                self.go(page)
            }
            Target::Sheet(i) => {
                let archive = if let Some(d) = self.nav.picker.as_ref().or(self.archive.as_ref()) {
                    d.clone()
                } else {
                    Arc::new(
                        self.file
                            .original
                            .as_ref()
                            .ok_or(Problem::InvalidJtd)?
                            .document()
                            .clone(),
                    )
                };
                let inventory = archive.document_sheets().map_err(|_| Problem::InvalidJtd)?;
                let sheet = inventory.sheets.get(i).ok_or(Problem::InvalidJtd)?;
                let raw = sheet.plain_text().map_err(|_| Problem::InvalidJtd)?;
                let text = document::normalize(&raw);
                document::validate(&text)?;
                let name = sheet
                    .name_candidate()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or("Sheet");
                let safe = name
                    .chars()
                    .filter(|c| c.is_alphanumeric() || " -_".contains(*c))
                    .take(80)
                    .collect::<String>();
                let data = Loaded {
                    name: format!("{safe}-{}.txt", i + 1),
                    bytes: Arc::from(text.into_bytes()),
                    #[cfg(not(target_arch = "wasm32"))]
                    path: None,
                };
                let from_picker = self.nav.picker.is_some();
                self.nav = Navigator::default();
                let open = Pending::Sheet(archive, data);
                // File open already passed through the unsaved edits prompt.
                return if from_picker {
                    self.perform(open)
                } else {
                    self.request(open)
                };
            }
        }
        self.panel = None;
        self.nav = Navigator::default();
        Ok(Task::none())
    }
}

impl Editor {
    pub fn sections(&self) -> &'static [Section] {
        use Section::*;
        if self.nav.picker.is_some() {
            &[Sheets]
        } else if let Some(core) = &self.file.original {
            if core.document().document_text_flow().is_some() {
                &[Edited, Contents, Objects, Details, Body, Sheets]
            } else {
                &[Edited, Contents, Objects, Details, Sheets]
            }
        } else if self.archive.is_some() {
            &[Edited, Sheets]
        } else {
            &[Edited]
        }
    }
    pub fn navigator_key(&mut self, key: &str) -> Result<Task<Message>> {
        match key {
            "Backspace" if self.nav.section == Section::Storage => {
                return self.command(Cmd::Section(Section::Details));
            }
            "ArrowRight" | "ArrowLeft" => {
                let sections = self.sections();
                if sections.len() > 1 {
                    let i = sections
                        .iter()
                        .position(|&s| s == self.nav.section.tab())
                        .unwrap_or(0);
                    let next = if key == "ArrowRight" {
                        i + 1
                    } else {
                        i + sections.len() - 1
                    };
                    self.navigate_section(sections[next % sections.len()])?
                }
            }
            "PageDown" | "PageUp" => {
                let offset = if key == "PageDown" { 1 } else { -1 };
                return self.command(Cmd::IndexPage(self.nav.page.saturating_add_signed(offset)));
            }
            "ArrowUp" | "ArrowDown" | "Home" | "End" => {
                let next = key == "ArrowDown" || key == "Home";
                let from = match key {
                    "Home" | "End" => None,
                    _ => self.nav.cursor,
                };
                let valid = |&(i, e): &(usize, &Entry)| {
                    !matches!(e.target, Target::Info)
                        && from.is_none_or(|n| if next { i > n } else { i < n })
                };
                let mut iter = self.nav.entries.iter().enumerate().filter(valid);
                if let Some((i, _)) = if next { iter.next() } else { iter.next_back() } {
                    self.nav.cursor = Some(i);
                    self.nav.page = i / ROWS;
                }
            }
            "Enter" => {
                if let Some(i) = self.nav.cursor {
                    return self.visit(i);
                }
            }
            _ => {}
        }
        Ok(Task::none())
    }
}
