use super::*;
use iced::futures::channel::mpsc;
use openjtd_host::Event as HostEvent;
use serde_json::{Value, json};
use std::sync::{Mutex, OnceLock};

static RECEIVER: OnceLock<Mutex<Option<mpsc::UnboundedReceiver<Message>>>> = OnceLock::new();

pub fn install() {
    let (tx, rx) = mpsc::unbounded();
    let _ = RECEIVER.set(Mutex::new(Some(rx)));
    openjtd_host::install(&render::window_mark_png(), move |event| {
        let message = match event {
            HostEvent::Open(path) => Message::Finder(path),
            HostEvent::Command(i) => Message::Apple(i),
        };
        let _ = tx.unbounded_send(message);
    });
}
pub fn messages() -> mpsc::UnboundedReceiver<Message> {
    RECEIVER
        .get()
        .expect("host initialized")
        .lock()
        .unwrap()
        .take()
        .expect("one subscription")
}

const GROUPS: [Panel; 7] = [
    Panel::File,
    Panel::Edit,
    Panel::View,
    Panel::Insert,
    Panel::Format,
    Panel::Page,
    Panel::Table,
];
fn group(panel: Panel) -> u32 {
    (GROUPS.iter().position(|p| *p == panel).unwrap() as u32 + 1) * 100
}
pub fn resolve(app: &Editor, tag: u32) -> Option<Cmd> {
    match tag {
        1 => Some(Cmd::Panel(Panel::Stats)),
        2 => Some(Cmd::Quit),
        3 => Some(Cmd::Panel(Panel::Settings)),
        4 => Some(Cmd::Panel(Panel::Help)),
        _ => {
            let index = tag.checked_div(100)?.checked_sub(1)? as usize;
            let p = *GROUPS.get(index)?;
            app.menu_items(p)
                .get((tag % 100) as usize)
                .map(|item| item.cmd)
        }
    }
}
pub fn menus(app: &Editor) {
    if cfg!(test) {
        return;
    }
    let l = app.lang();
    let mut all: Vec<Value> = vec![json!([
        l.product(),
        [
            [Panel::Stats.title(l), 1, ""],
            [format!("{}…", Panel::Settings.title(l)), 3, ","],
            [],
            [l.t("니히메 종료", "Quit Nihime", "二姫を終了"), 2, "q"]
        ]
    ])];
    for p in GROUPS {
        let mut items = Vec::new();
        for (index, item) in app.menu_items(p).iter().enumerate() {
            if matches!(
                (p, index),
                (Panel::File, 4 | 6) | (Panel::Edit, 2 | 7) | (Panel::Table, 4)
            ) {
                items.push(json!([]));
            }
            items.push(json!([item.label, group(p) + index as u32, ""]));
        }
        all.push(json!([p.title(l), items]));
    }
    all.push(json!([
        l.t("도움말", "Help", "ヘルプ"),
        [[Panel::Help.title(l), 4, ""]]
    ]));
    openjtd_host::menus(&Value::Array(all).to_string());
}
