use crate::render;
use iced::widget::image::Handle;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    New,
    Open,
    Save,
    Pdf,
    Cut,
    Copy,
    Paste,
    Replace,
    PageBreak,
    Symbols,
    Reading,
    Vertical,
    Horizontal,
    Footnote,
    Combine,
    Marks,
    Outline,
    Setup,
    Clear,
    Grow,
    Shrink,
    Outdent,
    Keyboard,
    Undo,
    Redo,
    Write,
    Preview,
    Original,
    Minus,
    Plus,
    Previous,
    Next,
    Menu,
    Down,
    Globe,
    Moon,
    Sun,
    Check,
    Close,
    Bold,
    Italic,
    Underline,
    Ink,
    Left,
    Center,
    Right,
    Leading,
    Table,
    Picture,
    Find,
    Print,
    Single,
    Double,
    Quad,
    Fit,
    Indent,
}

impl Icon {
    fn drawing(self) -> &'static str {
        match self {
            Self::Menu => r#"<path d="M3 6h18M3 12h18M3 18h18"/>"#,
            Self::Down => r#"<path d="m6 9 6 6 6-6"/>"#,
            Self::Globe => {
                r#"<circle cx="12" cy="12" r="9"/><ellipse cx="12" cy="12" rx="4" ry="9"/><path d="M3 12h18"/>"#
            }
            Self::Moon => r#"<path d="M21 14a9 9 0 1 1-11-11 8 8 0 0 0 11 11Z"/>"#,
            Self::Sun => {
                r#"<circle cx="12" cy="12" r="4"/><path d="M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5"/>"#
            }
            Self::Check => r#"<path d="m4 12 5 5L20 6"/>"#,
            Self::Close => r#"<path d="M5 5l14 14M19 5 5 19"/>"#,
            Self::Bold => {
                r#"<path stroke-width="3.1" d="M7 4h6a4 4 0 0 1 0 8H7h7a4 4 0 0 1 0 8H7Z"/>"#
            }
            Self::Italic => r#"<path d="M11 4h8M5 20h8M15 4 9 20"/>"#,
            Self::Underline => r#"<path d="M6 3v8a6 6 0 0 0 12 0V3M4 21h16"/>"#,
            Self::Ink => r#"<path d="M5 18 12 3l7 15M8 12h8"/>"#,
            Self::Left => r#"<path d="M3 5h18M3 10h12M3 15h18M3 20h10"/>"#,
            Self::Center => r#"<path d="M3 5h18M6 10h12M3 15h18M7 20h10"/>"#,
            Self::Right => r#"<path d="M3 5h18M9 10h12M3 15h18M11 20h10"/>"#,
            Self::Leading => {
                r#"<path d="M11 5h10M11 12h10M11 19h10M5 4v16M2 7l3-3 3 3m-6 10 3 3 3-3"/>"#
            }
            Self::Table => {
                r#"<path fill="currentColor" stroke="none" d="M3 4h18v5H3z"/><rect x="2.5" y="3.5" width="19" height="17" rx="1"/><path d="M3 9h18M3 14.5h18M9 9v11m6-11v11"/>"#
            }
            Self::Picture => {
                r##"<rect x="2.5" y="3.5" width="19" height="17" rx="1.5"/><circle cx="8" cy="9" r="2.2" fill="#eea52a" stroke="none"/><path d="m3.5 18 5-5 3.5 3 5-6 3.5 4v5.5h-17Z" fill="currentColor" stroke="none"/>"##
            }
            Self::Find => {
                r#"<circle cx="10" cy="10" r="7"/><path stroke-width="3.3" stroke="currentColor" d="m15 15 6 6"/>"#
            }
            Self::Replace => r#"<path d="M4 10V7h15m-3-3 3 3-3 3M20 14v3H5m3 3-3-3 3-3"/>"#,
            Self::Print => {
                r#"<path d="M6 8V3h12v5M6 17H2V8h20v9h-4m0 4H6v-7h12z"/><path stroke="currentColor" d="M6 11h2m1 6h6"/>"#
            }
            Self::Pdf => {
                r##"<path d="M4 9V2h11l5 5v2m-5-7v5h5M4 19v3h16v-3"/><path stroke="#e04237" stroke-width="1.85" d="M3 17v-6h2.7q3.5 1.7 0 3.5H3m7-3.5h1.7q5.7 3 0 6H10zm8 6v-6h3.5M18 14h2.5"/>"##
            }
            Self::Cut => {
                r#"<path d="M5 3l11 13m3-13L8 16"/><g stroke="currentColor" stroke-width="2.3"><circle cx="6.2" cy="18" r="3.1"/><circle cx="17.8" cy="18" r="3.1"/></g>"#
            }
            Self::Copy => {
                r#"<path d="M6 16H3V2h11v3"/><path d="M9 7h12v15H9z"/><path stroke="currentColor" d="M12 11h6m-6 3.5h6M12 18h3"/>"#
            }
            Self::Paste => {
                r##"<path d="M7 5H3v15h4M14 5h3v2"/><rect x="7" y="2" width="7" height="5" rx="1" fill="#f5bd56"/><path d="M10 10h11v12H10zm3 4h5m-5 4h3"/>"##
            }
            Self::Symbols => {
                r#"<path stroke-width="2.1" d="M3 16v4h7v-2a7.5 7.5 0 1 1 4 0v2h7v-4"/>"#
            }
            Self::Reading => {
                r#"<path stroke="currentColor" d="M3 7l2-4 2 4m3 0 2-4 2 4m3 0 2-4 2 4"/><path d="M4 10h16M12 10v11M8 21h8"/>"#
            }
            Self::Vertical => {
                r#"<path d="M4 4v11m4-11v15m4-15v10"/><path stroke="currentColor" stroke-width="2" d="M18 3v17m-3-3 3 3 3-3"/>"#
            }
            Self::Horizontal => {
                r#"<path d="M3 4h15M3 8h18M3 12h12"/><path stroke="currentColor" stroke-width="2" d="M3 18h17m-3-3 3 3-3 3"/>"#
            }
            Self::Footnote => {
                r#"<path d="M4 16 9 5l5 11m-8-4h6M3 20h18"/><path stroke="currentColor" d="m16 5 2-2v7m-2 0h4"/>"#
            }
            Self::Combine => {
                r#"<path d="m4 10 3-2v8m-3 0h6m3-6a3 3 0 1 1 5 2l-5 4h7"/><path stroke="currentColor" d="M9 4h6m-6 16h6"/>"#
            }
            Self::Marks => {
                r#"<path d="M12 21V4h5v17M20 4H9a5 5 0 0 0 0 10h3"/><path fill="currentColor" stroke="none" d="M12 4v10H9a5 5 0 0 1 0-10Z"/>"#
            }
            Self::Outline => {
                r#"<path d="M3 3h18v18H3zM9 3v18M12 7h6m-6 4h6m-6 4h4"/><path stroke="currentColor" d="M6 7v.5M6 11v.5M6 15v.5"/>"#
            }
            Self::PageBreak => {
                r#"<path d="M5 8V3h14v5M5 16v5h14v-5"/><path stroke="currentColor" stroke-width="2.2" d="M2 12h3m4 0h6m4 0h3"/>"#
            }
            Self::Setup => {
                r#"<path d="M4 2h16v20H4z"/><path stroke="currentColor" d="M7 6h10M8 5v14m-1-1h10M16 5v14"/>"#
            }
            Self::Clear => {
                r#"<path d="M3 7V4h14v3M10 4 7 20M4 20h6"/><path stroke="currentColor" d="m14 14 7 7m0-7-7 7"/>"#
            }
            Self::Grow => {
                r#"<path d="M3 20 9 5l6 15M5 15h8"/><path stroke="none" fill="currentColor" d="m14 9 4.5-6L23 9z"/>"#
            }
            Self::Shrink => {
                r#"<path d="m3 20 5-12 5 12M5 16h6"/><path stroke="none" fill="currentColor" d="m14 4 4.5 6L23 4z"/>"#
            }
            Self::Keyboard => {
                r#"<rect x="1.8" y="5" width="20.4" height="14" rx="2"/><path d="M6 9h.4M10 9h.4M14 9h.4M18 9h.4M6 12h.4M10 12h.4M14 12h.4M18 12h.4M8 15h8"/>"#
            }
            Self::Single => r#"<path d="M5 3h14v18H5Z"/>"#,
            Self::Double => r#"<path d="M2 5h8v14H2zM14 5h8v14h-8z"/>"#,
            Self::Quad => r#"<path d="M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z"/>"#,
            Self::Fit => r#"<path d="M3 5v14M21 5v14M6 12h12m-3-3 3 3-3 3M9 9l-3 3 3 3"/>"#,
            Self::Indent => {
                r#"<path d="M3 4h18M12 9h9m-9 5h9M3 20h18"/><path fill="currentColor" stroke="none" d="m3 8 6 4-6 4z"/>"#
            }
            Self::Outdent => {
                r#"<path d="M3 4h18M12 9h9m-9 5h9M3 20h18"/><path fill="currentColor" stroke="none" d="m8 8-6 4 6 4z"/>"#
            }
            Self::New => {
                r#"<path d="M14 2H4v20h16V8zm0 0v6h6"/><path stroke="currentColor" stroke-width="2.2" d="M9 14h6m-3-3v6"/>"#
            }
            Self::Open => {
                r##"<path d="M2 19V5h8l2 2h8v4"/><path d="m2 19 3-9h17l-3 9z" fill="#f6bf58"/>"##
            }
            Self::Save => {
                r#"<path d="M3 3h14l4 4v14H3z" fill="currentColor" stroke="currentColor"/><path d="M7 2.5h9V9H7zM6 13h12v8H6z" fill="white" stroke="none"/><path d="M13 4v3m-4 9h6" stroke="currentColor"/>"#
            }
            Self::Undo => r#"<path d="M8 5 3 10l5 5m-4-5h11a6 6 0 0 1 6 6v2"/>"#,
            Self::Redo => r#"<path d="m16 5 5 5-5 5m4-5H9a6 6 0 0 0-6 6v2"/>"#,
            Self::Write => r#"<path d="m4 15 12-12 5 5-12 12-6 1zm9-9 5 5M14 20h7"/>"#,
            Self::Preview => {
                r#"<path d="M2 12s3.7-7 10-7 10 7 10 7-3.7 7-10 7S2 12 2 12Z"/><circle cx="12" cy="12" r="3"/>"#
            }
            Self::Original => r#"<path d="M12 6Q8 3 2 5v14q6-2 10 1 4-3 10-1V5q-6-2-10 1v14"/>"#,
            Self::Minus => r#"<path d="M5 12h14"/>"#,
            Self::Plus => r#"<path d="M5 12h14m-7-7v14"/>"#,
            Self::Previous => r#"<path d="m15 5-7 7 7 7"/>"#,
            Self::Next => r#"<path d="m9 5 7 7-7 7"/>"#,
        }
    }
}

pub struct Icons(HashMap<(Icon, u8), Handle>);
impl Icons {
    pub fn new() -> Self {
        use Icon::*;
        let mut images = HashMap::new();
        for icon in [
            New, Open, Save, Pdf, Cut, Copy, Paste, Replace, PageBreak, Symbols, Reading, Vertical,
            Horizontal, Footnote, Combine, Marks, Outline, Setup, Clear, Grow, Shrink, Outdent,
            Keyboard, Undo, Redo, Write, Preview, Original, Minus, Plus, Previous, Next, Menu,
            Down, Globe, Moon, Sun, Check, Close, Bold, Italic, Underline, Ink, Left, Center,
            Right, Leading, Table, Picture, Find, Print, Single, Double, Quad, Fit, Indent,
        ] {
            for (tone, (color, accent)) in [
                ("#343940", "#245ac0"),
                ("#e0e3e9", "#85b2ff"),
                ("#124fae", "#124fae"),
                ("#bdd7ff", "#bdd7ff"),
            ]
            .into_iter()
            .enumerate()
            {
                images.insert(
                    (icon, tone as u8),
                    render::icon(icon.drawing(), color, accent),
                );
            }
        }
        Self(images)
    }
    pub fn get(&self, icon: Icon, dark: bool, active: bool) -> Handle {
        self.0[&(icon, u8::from(dark) + 2 * u8::from(active))].clone()
    }
}
