#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(target_arch = "wasm32")]
use browser as platform;
#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
use native as platform;
mod actions;
#[cfg(target_os = "macos")]
mod apple;
mod commands;
mod files;
mod icons;
#[cfg(not(target_arch = "wasm32"))]
mod ime;
mod input;
mod menus;
mod navigator;
use navigator::{Navigator, Section};
mod prefs;
mod scene;
mod surface;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
mod ui;

use commands::*;
use iced::{Event, Point, Size, Subscription, Task, Theme, Vector, event, keyboard, window};
use nihime::{
    book::*,
    document::{self, DocumentFile},
    draft::Draft,
    fonts,
    layout::Layout,
    locale::{Language, Problem, Result},
    render::{self, Source},
    structure::TableEdit,
};
use prefs::{Appearance, Preferences};
use scene::Viewport;
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
use std::sync::Arc;

const INITIAL: Size = Size::new(1220., 850.);
fn main() -> iced::Result {
    #[cfg(target_os = "macos")]
    apple::install();
    iced::application(Editor::boot, Editor::update, Editor::view)
        .title(Editor::title)
        .subscription(Editor::subscription)
        .window(window::Settings {
            size: INITIAL,
            #[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
            icon: Some(render::window_icon()),
            min_size: Some(Size::new(360., 360.)),
            position: window::Position::Centered,
            exit_on_close_request: false,
            ..Default::default()
        })
        .theme(|s: &Editor| if s.dark() { Theme::Dark } else { Theme::Light })
        .font(fonts::JAPANESE)
        .font(fonts::KOREAN)
        .default_font(iced::Font::with_name(Family::Sans.name()))
        .run()
}

#[derive(Debug, Clone)]
struct Loaded {
    name: String,
    bytes: Arc<[u8]>,
    #[cfg(not(target_arch = "wasm32"))]
    path: Option<PathBuf>,
}
enum Pending {
    Blank,
    File(Loaded),
    Sheet(Arc<rjtd_model::Document>, Loaded),
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Needle,
    Replacement,
    Number,
    Header,
    Footer,
    EvenHeader,
    EvenFooter,
    Footnote,
    Link,
    Reading,
}
impl Field {
    fn id(self) -> &'static str {
        match self {
            Self::Needle => "find",
            Self::Replacement => "replace",
            Self::Number => "number",
            Self::Header => "header",
            Self::Footer => "footer",
            Self::EvenHeader => "even-header",
            Self::EvenFooter => "even-footer",
            Self::Footnote => "note",
            Self::Link => "link",
            Self::Reading => "reading",
        }
    }
}
#[derive(Debug, Clone)]
enum Message {
    Ready,
    Size(Size),
    Area(Size),
    Focused(bool),
    System(bool),
    Scroll(Vector),
    Point(Point, bool, u8),
    Do(Cmd),
    Key(keyboard::Event),
    #[cfg(not(target_arch = "wasm32"))]
    ImeToggle,
    #[cfg(not(target_arch = "wasm32"))]
    ImeLearning,
    #[cfg(not(target_arch = "wasm32"))]
    ImePick(String),
    #[cfg(not(target_arch = "wasm32"))]
    ImeResult(u64, nihime_ime::Reply),
    Composition(bool),
    #[cfg(not(target_arch = "wasm32"))]
    Commit(String),
    Value(Field, String),
    #[cfg(not(target_arch = "wasm32"))]
    FontFilter(String),
    #[cfg(not(target_arch = "wasm32"))]
    ChooseFont,
    Setup(Setup),
    Frame(Frame),
    InlineImage(Result<Option<Loaded>>),
    #[cfg(target_arch = "wasm32")]
    FontFile(Result<Family>),
    Below(bool),
    TableSize(usize, usize),
    Loaded(Result<Option<Loaded>>, bool),
    Saved(Output, Result<Option<Loaded>>),
    #[cfg(not(target_arch = "wasm32"))]
    Printed(Result<()>),
    #[cfg(not(target_os = "macos"))]
    Paste(Option<String>),
    #[cfg(target_arch = "wasm32")]
    RichPaste(String, Vec<u8>),
    Dismiss,
    #[cfg(not(target_arch = "wasm32"))]
    Drop(PathBuf),
    #[cfg(target_os = "macos")]
    Finder(PathBuf),
    #[cfg(target_os = "macos")]
    Apple(u32),
    #[cfg(target_arch = "wasm32")]
    Input(String, usize, usize),
    #[cfg(target_arch = "wasm32")]
    DialogScroll(f32, f32, f32),
    #[cfg(target_arch = "wasm32")]
    Selection(usize, usize),
    #[cfg(target_arch = "wasm32")]
    WebKey(String, bool, bool, bool),
}
#[derive(Debug, Clone, Copy)]
enum Notice {
    Problem(Problem),
    Saved(Output),
    Replaced(usize),
    Imported,
    Foreign,
}
struct Editor {
    file: DocumentFile,
    draft: Draft,
    layout: Layout,
    reflow: Option<Layout>,
    prefs: Preferences,
    system_language: Language,
    system_dark: bool,
    icons: icons::Icons,
    mode: Mode,
    viewport: Viewport,
    nav: Navigator,
    marks: bool,
    frame: Frame,
    archive: Option<Arc<rjtd_model::Document>>,
    size: Size,
    focused: bool,
    #[cfg(not(target_arch = "wasm32"))]
    ime: Option<ime::Input>,
    composing: bool,
    busy: bool,
    // Only a successful JTD write in this session authorizes the quick path.
    saved_jtd: bool,
    panel: Option<Panel>,
    menu_index: Option<usize>,
    font_filter: String,
    notice: Option<Notice>,
    needle: String,
    replace: String,
    number: String,
    setup: Setup,
    table: (usize, usize),
    header_text: String,
    footer_text: String,
    reading: String,
    below: bool,
    note: String,
    url: String,
    even_header: String,
    even_footer: String,
    pending: Option<Pending>,
    #[cfg(not(target_arch = "wasm32"))]
    opened: Option<Loaded>,
    #[cfg(not(target_arch = "wasm32"))]
    direct: bool,
    #[cfg(target_arch = "wasm32")]
    recent: Vec<Loaded>,
}
fn opening_senryu(text: &str) -> Result<Book> {
    let mut book = Book::new(&document::normalize(text.trim_end()));
    book.setup.vertical = true;
    let all = 0..book.text.len();
    book.format(all.clone(), Format::Face(Family::Serif))?;
    book.format(all.clone(), Format::Size(20))?;
    book.format(all, Format::Ink(0))?;
    let title = book.row_text(0);
    book.format(title, Format::Size(25))?;
    for row in 2..=4 {
        book.format(book.row_text(row), Format::Indent(3))?;
    }
    let signature = book.row_text(6);
    book.format(signature.clone(), Format::Indent(10))?;
    book.format(signature.clone(), Format::Size(16))?;
    book.ruby.push(Ruby {
        base: signature,
        reading: "みこと".into(),
        below: false,
    });
    book.validate()?;
    Ok(book)
}

impl Editor {
    fn boot() -> (Self, Task<Message>) {
        let (prefs, error) = Preferences::load();
        let book = opening_senryu(document::EXAMPLE).expect("bundled senryu");
        let layout = Layout::new(&book).expect("bundled example");
        let editor = Self {
            file: DocumentFile::example(),
            draft: Draft::from_book(book),
            layout,
            reflow: None,
            prefs,
            system_language: prefs::system_language(),
            system_dark: false,
            mode: Mode::Edit,
            viewport: Viewport::default(),
            nav: Navigator::default(),
            marks: false,
            frame: Frame::default(),
            archive: None,
            icons: icons::Icons::new(),
            size: INITIAL,
            focused: true,
            #[cfg(not(target_arch = "wasm32"))]
            ime: ime::Input::configured(),
            composing: false,
            busy: false,
            saved_jtd: false,
            panel: None,
            menu_index: None,
            font_filter: String::new(),
            needle: String::new(),
            replace: String::new(),
            number: String::new(),
            setup: Setup::default(),
            table: (3, 3),
            header_text: String::new(),
            footer_text: String::new(),
            reading: String::new(),
            below: false,
            note: String::new(),
            url: String::new(),
            even_header: String::new(),
            even_footer: String::new(),
            notice: error.map(Notice::Problem),
            pending: None,
            #[cfg(not(target_arch = "wasm32"))]
            opened: None,
            #[cfg(not(target_arch = "wasm32"))]
            direct: false,
            #[cfg(target_arch = "wasm32")]
            recent: Vec::new(),
        };
        #[cfg(not(target_arch = "wasm32"))]
        let start = if cfg!(test) {
            Message::Ready
        } else {
            native::startup()
        };
        #[cfg(target_arch = "wasm32")]
        let start = Message::Ready;
        (
            editor,
            Task::batch([
                Task::done(start),
                iced::system::theme().map(|m| Message::System(m == iced::theme::Mode::Dark)),
            ]),
        )
    }
    fn lang(&self) -> Language {
        self.prefs.language.unwrap_or(self.system_language)
    }
    fn refresh_language(&mut self) {
        if self.prefs.language.is_none() {
            self.system_language = prefs::system_language();
        }
        if self.file.untitled {
            self.file = DocumentFile::blank(self.lang());
        }
    }
    fn ui_font(&self) -> iced::Font {
        let family = if self.lang() == Language::Ko {
            Family::Korean
        } else {
            Family::Sans
        };
        iced::Font::with_name(family.name())
    }
    fn dark(&self) -> bool {
        match self.prefs.theme {
            Appearance::System => self.system_dark,
            Appearance::Dark => true,
            Appearance::Light => false,
        }
    }
    fn title(&self) -> String {
        let dirty = if self.draft.dirty() { "● " } else { "" };
        format!("{dirty}{} — {}", self.file.name, self.lang().product())
    }
    fn body_active(&self) -> bool {
        !self.busy && self.panel.is_none() && self.mode == Mode::Edit
    }
    fn searching(&self) -> bool {
        self.panel.is_some_and(Panel::search)
    }
    fn source(&self) -> Source<'_> {
        if self.mode == Mode::Original
            && let Some(source) = self.file.original_source()
        {
            return source;
        }
        self.file
            .draft_source(self.draft.book(), self.visible_layout())
    }
    fn subscription(&self) -> Subscription<Message> {
        let events = event::listen_with(|event, status, _| match event {
            Event::Window(window::Event::Opened { size, .. } | window::Event::Resized(size)) => {
                Some(Message::Size(size))
            }
            Event::Window(window::Event::Focused) => Some(Message::Focused(true)),
            Event::Window(window::Event::Unfocused) => Some(Message::Focused(false)),
            Event::Window(window::Event::CloseRequested) => Some(Message::Do(Cmd::Quit)),
            #[cfg(not(target_arch = "wasm32"))]
            Event::Window(window::Event::FileDropped(path)) => Some(Message::Drop(path)),
            Event::Keyboard(e @ keyboard::Event::KeyPressed { .. })
                if status == event::Status::Ignored =>
            {
                Some(Message::Key(e))
            }
            _ => None,
        });
        let system =
            iced::system::theme_changes().map(|m| Message::System(m == iced::theme::Mode::Dark));
        Subscription::batch([
            events,
            system,
            #[cfg(target_arch = "wasm32")]
            Subscription::run(browser::messages),
            #[cfg(target_os = "macos")]
            Subscription::run(apple::messages),
        ])
    }
    fn update(&mut self, msg: Message) -> Task<Message> {
        #[cfg(target_os = "macos")]
        let refresh_menu = matches!(
            msg,
            Message::Ready
                | Message::Loaded(_, false)
                | Message::Do(Cmd::New | Cmd::Discard | Cmd::Language(_))
        );
        #[cfg(target_os = "macos")]
        let before = (
            self.lang(),
            self.file.original.is_some(),
            self.file.jtd_source,
            self.saves_jtd(),
        );
        #[cfg(target_arch = "wasm32")]
        let sync = !matches!(
            msg,
            Message::Scroll(_)
                | Message::Focused(_)
                | Message::Composition(_)
                | Message::System(_)
                | Message::Value(..)
                | Message::Size(_)
                | Message::Area(_)
        );
        #[cfg(target_arch = "wasm32")]
        let from_dom = matches!(msg, Message::Input(..) | Message::Selection(..));
        let result = self.handle(msg);
        #[cfg(target_os = "macos")]
        if refresh_menu
            || before
                != (
                    self.lang(),
                    self.file.original.is_some(),
                    self.file.jtd_source,
                    self.saves_jtd(),
                )
        {
            apple::menus(self);
        }
        #[cfg(target_arch = "wasm32")]
        browser::reflect(self, sync && (!from_dom || result.is_err()));
        match result {
            Ok(task) => task,
            Err(e) => {
                self.notice = Some(Notice::Problem(e));
                Task::none()
            }
        }
    }

    fn handle(&mut self, msg: Message) -> Result<Task<Message>> {
        use Message as M;
        #[cfg(not(target_arch = "wasm32"))]
        if self.internal_ime() && self.body_active() {
            match &msg {
                M::Do(_) | M::ImeToggle | M::Point(..) | M::Drop(_) => self.commit_ime()?,
                #[cfg(target_os = "macos")]
                M::Apple(_) | M::Finder(_) => self.commit_ime()?,
                #[cfg(not(target_os = "macos"))]
                M::Paste(_) => self.commit_ime()?,
                M::Loaded(..) | M::InlineImage(_) => self.cancel_ime(),
                _ => {}
            }
        }
        match msg {
            #[cfg(not(target_arch = "wasm32"))]
            M::ImeToggle => {
                if !self.composing
                    && let Some(ime) = &mut self.ime
                    && ime.available()
                {
                    ime.enabled = !ime.enabled;
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            M::ImeLearning => {
                if let Some(ime) = &mut self.ime
                    && !ime.state.active()
                {
                    ime.toggle_learning();
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            M::ImeResult(id, reply) => {
                if let Some(ime) = &mut self.ime {
                    let sel = self.draft.selection();
                    let body = self.draft.text();
                    ime.state.apply_with_dictionary(
                        id,
                        reply,
                        &ime.profile,
                        &body[..sel.start],
                        &body[sel.end..],
                        self.draft.conversion_entries(sel),
                    );
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            M::ImePick(word) => {
                if self.body_active()
                    && let Some(ime) = &mut self.ime
                    && let Some(i) = ime.state.candidates.iter().position(|w| w == &word)
                {
                    ime.state.pick(i);
                    self.commit_ime()?;
                }
            }
            M::Ready => {}
            #[cfg(target_arch = "wasm32")]
            M::FontFile(result) => {
                if self.panel == Some(Panel::Face) && self.mode == Mode::Edit {
                    self.panel = None;
                    return self.command(Cmd::Format(Format::Face(result?)));
                }
            }
            M::System(dark) => self.system_dark = dark,
            M::Focused(active) => {
                self.focused = active;
                if !active {
                    self.composing = false;
                } else if self.prefs.language.is_none() {
                    self.refresh_language();
                }
            }
            M::Size(size) => {
                self.size = size;
            }
            M::Area(area) => {
                let resized = self.viewport.size.width != area.width;
                self.viewport.size = area;
                if resized {
                    self.refresh_width();
                    self.viewport.cache.get_mut().clear();
                }
                self.viewport.offset = self.scene().offset;
            }
            M::Scroll(offset) => {
                self.viewport.page_hint = None;
                self.viewport.offset = self.scene().clamp(offset);
            }
            #[cfg(target_arch = "wasm32")]
            M::Loaded(..) | M::InlineImage(..) if self.busy => return Ok(Task::none()),
            M::InlineImage(data) => {
                self.busy = false;
                if self.pending.is_none()
                    && let Some(image) = data?
                {
                    if self.mode != Mode::Edit {
                        return Err(Problem::Image);
                    }
                    let picture = Picture::parse(image.bytes)?;
                    self.change(|d| d.insert_inline_picture(picture))?;
                }
            }
            M::Loaded(data, image) => {
                self.busy = false;
                if self.pending.is_some() {
                    return Ok(Task::none());
                }
                if let Some(source) = data? {
                    if image {
                        if self.mode != Mode::Edit {
                            return Err(Problem::Image);
                        }
                        let picture = Picture::parse(source.bytes)?;
                        self.change(|d| d.insert_picture(picture))?;
                    } else {
                        return self.request(Pending::File(source));
                    }
                }
            }
            M::Saved(fmt, data) => return self.saved(fmt, data),
            #[cfg(not(target_arch = "wasm32"))]
            M::Printed(result) => {
                self.busy = false;
                result?;
            }
            M::Dismiss => self.notice = None,
            #[cfg(target_arch = "wasm32")]
            M::DialogScroll(offset, top, height) => browser::dialog_scroll(offset, top, height),
            #[cfg(target_os = "macos")]
            M::Finder(path) => {
                if self.busy
                    || self.pending.is_some()
                    || self.draft.dirty()
                    || !self.file.sample && !self.file.untitled
                {
                    native::new_window(Some(&path))?;
                } else {
                    return Ok(self.read(path, false));
                }
            }
            _ if self.busy => {}
            #[cfg(target_os = "macos")]
            M::Apple(tag) => {
                if let Some(cmd) = apple::resolve(self, tag) {
                    return self.command(cmd);
                }
            }
            M::Composition(active) => self.composing = active,
            #[cfg(not(target_arch = "wasm32"))]
            M::Commit(text) => {
                self.composing = false;
                if self.body_active() && !self.internal_ime() && !text.is_empty() {
                    self.insert(&text)?;
                }
            }
            #[cfg(not(target_os = "macos"))]
            M::Paste(text) => {
                if self.body_active() {
                    self.insert(&text.ok_or(Problem::Clipboard)?)?;
                }
            }
            #[cfg(target_arch = "wasm32")]
            M::RichPaste(text, bytes) => {
                if self.body_active() {
                    self.change(|d| d.paste_package(&document::normalize(&text), &bytes))?;
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            M::FontFilter(query) => {
                if self.panel == Some(Panel::Face) {
                    self.font_filter = query.chars().take(100).collect();
                    self.menu_index = (!self.font_filter.is_empty()).then_some(0);
                    return Ok(iced::widget::operation::snap_to(
                        "menu",
                        iced::widget::operation::RelativeOffset { x: 0., y: 0. },
                    ));
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            M::ChooseFont => {
                if self.panel == Some(Panel::Face) {
                    return self.handle_key("Enter", false, false, false, None);
                }
            }
            M::Value(field, value) => match field {
                Field::Needle => self.needle = value,
                Field::Replacement => self.replace = value,
                Field::Number => self.number = value,
                Field::Header => self.header_text = value,
                Field::Footer => self.footer_text = value,
                Field::EvenHeader => self.even_header = value,
                Field::EvenFooter => self.even_footer = value,
                Field::Footnote => self.note = value,
                Field::Link => self.url = value,
                Field::Reading => self.reading = value,
            },
            M::Frame(f) => self.frame = f,
            M::Setup(s) => {
                if s.columns == self.setup.columns {
                    self.setup = s
                }
            }
            M::Below(b) => self.below = b,
            M::TableSize(r, c) => self.table = (r, c),
            M::Point(point, shift, clicks) => self.point(point, shift, clicks)?,
            M::Key(event) => return self.key(event),
            M::Do(cmd) => return self.command(cmd),
            #[cfg(not(target_arch = "wasm32"))]
            M::Drop(path) => {
                if self.pending.is_none() {
                    let image = path.extension().is_some_and(|ext| {
                        ["png", "jpg", "jpeg"]
                            .iter()
                            .any(|s| ext.eq_ignore_ascii_case(s))
                    });
                    if image && self.mode != Mode::Edit {
                        return Err(Problem::Image);
                    }
                    return Ok(self.read(path, image));
                }
            }
            #[cfg(target_arch = "wasm32")]
            M::Input(text, a, b) if self.body_active() => {
                let cursor = nihime::draft::from_dom(&text, a, b);
                self.change(|d| d.commit(text, cursor))?;
            }
            #[cfg(target_arch = "wasm32")]
            M::Selection(a, b) if self.body_active() => {
                self.draft
                    .move_to(nihime::draft::from_dom(self.draft.text(), a, b));
                self.reveal();
            }
            #[cfg(target_arch = "wasm32")]
            M::WebKey(code, primary, shift, alt) => {
                return self.handle_key(&code, primary, shift, alt, None);
            }
            #[cfg(target_arch = "wasm32")]
            M::Selection(..) | M::Input(..) => {}
        }
        Ok(Task::none())
    }
    fn save_prefs(&mut self) {
        if let Err(e) = self.prefs.save() {
            self.notice = Some(Notice::Problem(e));
        }
    }
}
