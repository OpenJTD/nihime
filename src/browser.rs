//! Native DOM input keeps the OS text service, clipboard and touch keyboard
//! working while the paper, selection and undo history remain in Rust.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use iced::{
    Rectangle, Renderer,
    advanced::{Layout, Widget, layout, mouse, renderer, widget::Tree},
    futures::channel::mpsc,
};
use nihime::draft;
use std::cell::RefCell;
use wasm_bindgen::prelude::*;

thread_local! {
    static SENDER:RefCell<Option<mpsc::UnboundedSender<Message>>>=const{RefCell::new(None)};
    static SAVE:RefCell<Option<(Output,Loaded)>>=const{RefCell::new(None)};
    static EDITABLE:RefCell<Option<Arc<Book>>>=const{RefCell::new(None)};
}
pub fn messages() -> mpsc::UnboundedReceiver<Message> {
    let (tx, rx) = mpsc::unbounded();
    SENDER.set(Some(tx));
    rx
}
fn send(msg: Message) {
    SENDER.with_borrow(|sender| {
        if let Some(tx) = sender {
            let _ = tx.unbounded_send(msg);
        }
    });
}
#[wasm_bindgen]
pub fn input(text: String, anchor: usize, focus: usize) {
    send(Message::Input(text, anchor, focus))
}
#[wasm_bindgen]
pub fn select_range(anchor: usize, focus: usize) {
    send(Message::Selection(anchor, focus))
}
#[wasm_bindgen]
pub fn composition(active: bool) {
    send(Message::Composition(active))
}
#[wasm_bindgen]
pub fn opened(name: String, data: Vec<u8>, picture: bool, inline: bool) {
    let file = Ok(Some(Loaded {
        name,
        bytes: data.into(),
    }));
    send(if inline && picture {
        Message::InlineImage(file)
    } else {
        Message::Loaded(file, picture)
    });
}
#[wasm_bindgen]
pub fn font_file(data: Vec<u8>, too_large: bool) {
    let result = if too_large {
        Err(Problem::FontLimit)
    } else {
        nihime::fonts::load_font(data)
    };
    send(Message::FontFile(result));
}
#[wasm_bindgen]
pub fn open_failed(limit: bool) {
    send(Message::Loaded(
        Err(if limit {
            Problem::FileSize
        } else {
            Problem::Read
        }),
        false,
    ))
}
#[wasm_bindgen]
pub fn field_value(id: &str, value: String) {
    let field = match id {
        "find" => Field::Needle,
        "replace" => Field::Replacement,
        "number" => Field::Number,
        "header" => Field::Header,
        "footer" => Field::Footer,
        "reading" => Field::Reading,
        "note" => Field::Footnote,
        "link" => Field::Link,
        "even-header" => Field::EvenHeader,
        "even-footer" => Field::EvenFooter,
        _ => return,
    };
    send(Message::Value(field, value));
}
#[wasm_bindgen]
pub fn submit(id: &str, shift: bool) {
    let cmd = match id {
        "find" => Cmd::Find(shift),
        "replace" => Cmd::ReplaceOne,
        "number" | "header" | "footer" | "even-header" | "even-footer" | "note" | "reading"
        | "link" => Cmd::Accept,
        _ => return,
    };
    send(Message::Do(cmd))
}
#[wasm_bindgen]
pub fn key(code: String, primary: bool, shift: bool, alt: bool, menu: bool) -> bool {
    let handled = shortcut(&code, primary, shift, alt).is_some()
        || matches!(
            code.as_str(),
            "Tab"
                | "PageUp"
                | "PageDown"
                | "ArrowUp"
                | "ArrowDown"
                | "ArrowLeft"
                | "ArrowRight"
                | "Home"
                | "End"
                | "Enter"
                | "NumpadEnter"
                | "Delete"
                | "Backspace"
        )
        || menu && code == "Space";
    if handled {
        send(Message::WebKey(code, primary, shift, alt));
    }
    handled
}
#[wasm_bindgen]
pub fn start_blank() {
    send(Message::Do(Cmd::New))
}
#[wasm_bindgen]
pub fn font_limit() -> usize {
    document::MAX_FONT
}
#[wasm_bindgen]
pub fn file_limit() -> usize {
    document::MAX_FILE
}
#[wasm_bindgen]
pub fn paste_result(value: Option<String>) {
    send(Message::Paste(value))
}
// A synchronous copy event cannot wait for the next Iced frame. Share only
// the current editable snapshot, and package the exact DOM-selected range.
#[wasm_bindgen]
pub fn copy_range(start: usize, end: usize, plain: &str) -> Option<String> {
    EDITABLE.with_borrow(|slot| {
        let b = slot.as_ref()?;
        let cursor = draft::from_dom(&b.text, start, end);
        let a = draft::offset(&b.text, cursor.selection?);
        let z = draft::offset(&b.text, cursor.position);
        if b.text.get(a..z)? != plain {
            return None;
        }
        let excerpt = b.excerpt(a..z).ok()?;
        Some(STANDARD.encode(nihime::odt::encode(&excerpt).ok()?))
    })
}
#[wasm_bindgen]
pub fn cut_selection() {
    send(Message::Do(Cmd::Clear));
}
#[wasm_bindgen]
pub fn paste_rich(text: String, data: &str) {
    if data.len() <= document::MAX_FILE.div_ceil(3) * 4
        && text.len() <= document::MAX_TEXT
        && let Ok(bytes) = STANDARD.decode(data)
    {
        send(Message::RichPaste(text, bytes));
    } else {
        send(Message::Paste(None));
    }
}
pub fn copy(text: &str, bytes: &[u8]) -> bool {
    copy_formatted(text, &STANDARD.encode(bytes))
}
pub fn hold_save(fmt: Output, data: Loaded) {
    SAVE.set(Some((fmt, data)));
}
#[wasm_bindgen]
pub fn save_result(status: &str, name: String) {
    let Some((fmt, mut data)) = SAVE.take() else {
        return;
    };
    if status == "download" && fmt == Output::SaveJtd {
        send(Message::Saved(Output::Jtd, Ok(Some(data))));
        return;
    }
    let result = match status {
        "saved" => {
            data.name = name;
            Ok(Some(data))
        }
        "cancel" => Ok(None),
        "conflict" => Err(Problem::Conflict),
        _ => Err(Problem::Write),
    };
    send(Message::Saved(fmt, result))
}
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace=openjtd)]
    pub fn locale() -> String;
    #[wasm_bindgen(js_namespace=openjtd)]
    pub fn settings() -> Option<String>;
    #[wasm_bindgen(js_namespace=openjtd,catch)]
    fn prefs(value: &str) -> std::result::Result<(), JsValue>;
    #[wasm_bindgen(js_namespace=openjtd)]
    pub fn pick(image: bool, inline: bool);
    #[wasm_bindgen(js_namespace=openjtd)]
    pub fn pick_font();
    #[wasm_bindgen(js_namespace=openjtd)]
    pub fn new_window() -> bool;
    #[wasm_bindgen(js_namespace=openjtd)]
    pub fn reset_destination();
    #[wasm_bindgen(js_namespace=openjtd)]
    pub fn direct_save() -> bool;
    #[wasm_bindgen(js_namespace=openjtd)]
    pub fn dialog_scroll(offset: f32, top: f32, height: f32);
    #[wasm_bindgen(js_namespace=openjtd)]
    fn copy_formatted(text: &str, package: &str) -> bool;
    #[wasm_bindgen(js_namespace=openjtd)]
    pub fn paste();
    #[wasm_bindgen(js_namespace=openjtd,catch)]
    pub fn print_pages(html: &str) -> std::result::Result<(), JsValue>;
    #[wasm_bindgen(js_namespace=openjtd,catch)]
    pub fn save_copy(
        name: &str,
        bytes: &[u8],
        mime: &str,
        choose: bool,
        jtd: bool,
    ) -> std::result::Result<(), JsValue>;
    #[wasm_bindgen(js_namespace=openjtd)]
    fn status(title: &str, lang: &str, editing: bool, dirty: bool, form: &str, mode: &str);
    #[wasm_bindgen(js_namespace=openjtd)]
    fn set_text(text: &str, anchor: usize, focus: usize);
    #[wasm_bindgen(js_namespace=openjtd)]
    pub fn position(x: f32, y: f32, height: f32);
    #[wasm_bindgen(js_namespace=openjtd)]
    fn place_field(id: &str, label: &str, value: &str, left: f32, top: f32, width: f32, dark: bool);
}
pub fn save_settings(json: &str) -> Result<()> {
    prefs(json).map_err(|_| Problem::Settings)
}
pub fn reflect(app: &Editor, sync: bool) {
    EDITABLE.set(app.body_active().then(|| app.draft.shared_book()));
    let panel = match app.panel {
        Some(Panel::Find) => "find",
        Some(Panel::Replace) => "replace",
        Some(Panel::GoTo | Panel::Zoom) => "number",
        Some(Panel::Setup) if app.setup.facing => "setup-facing",
        Some(Panel::Setup) => "setup",
        Some(Panel::Footnote) => "note",
        Some(Panel::Link) => "link",
        Some(Panel::Help) => "help",
        Some(Panel::Settings) => "settings",
        Some(Panel::Reading) => "reading",
        Some(_) => "menu",
        None => "",
    };
    let mode = match app.mode {
        Mode::Original => "original",
        Mode::Edit => "edit",
        Mode::Preview => "preview",
    };
    status(
        &app.title(),
        app.lang().code(),
        app.body_active(),
        app.draft.dirty(),
        panel,
        mode,
    );
    if sync && !app.composing {
        let text = app.draft.text();
        let (a, b) = draft::to_dom(text, app.draft.cursor());
        set_text(text, a, b);
    }
}
pub struct FieldSpot {
    field: Field,
    label: String,
    value: String,
    dark: bool,
}
impl FieldSpot {
    pub fn new(field: Field, label: &str, value: &str, dark: bool) -> Self {
        Self {
            field,
            label: label.to_owned(),
            value: value.into(),
            dark,
        }
    }
}
impl Widget<Message, Theme, Renderer> for FieldSpot {
    fn size(&self) -> Size<iced::Length> {
        Size::new(iced::Fill, iced::Length::Fixed(34.))
    }
    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(Size::new(limits.max().width, 34.))
    }
    fn draw(
        &self,
        _: &Tree,
        _: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
        let b = layout.bounds();
        place_field(
            self.field.id(),
            &self.label,
            &self.value,
            b.x,
            b.y,
            b.width,
            self.dark,
        );
    }
}
