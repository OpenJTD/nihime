use super::{Cmd, Editor, Message, Mode};
#[cfg(not(target_arch = "wasm32"))]
use iced::advanced::input_method::{self, InputMethod};
use iced::time::Instant;
use iced::{
    Color, Event, Length, Pixels, Point, Rectangle, Renderer, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget,
        image::{self, Renderer as _},
        layout, mouse,
        renderer::{self, Renderer as _},
        text::{self, Renderer as _},
        widget::{self, Tree},
    },
    keyboard, touch, window,
};
use std::time::Duration;

pub struct Surface<'a>(pub &'a Editor);

#[derive(Default)]
struct State {
    drag: Option<Drag>,
    clicks: Option<(Point, Instant, u8)>,
    shift: bool,
    primary: bool,
    #[cfg(not(target_arch = "wasm32"))]
    preedit: Option<input_method::Preedit>,
}
#[derive(Clone, Copy)]
enum Drag {
    Select,
    Scroll {
        vertical: bool,
        anchor: Point,
        initial: Vector,
    },
    Touch(Point),
}

fn quad(r: &mut Renderer, bounds: Rectangle, color: Color) {
    r.fill_quad(
        renderer::Quad {
            bounds,
            ..Default::default()
        },
        color,
    );
}
// These corner guides belong only to the editing surface. Use the real layout
// inset so a different page size, margin or zoom does not move them into text.
fn margin_guides(r: &mut Renderer, page: Rectangle, edges: [f32; 4]) {
    let [l, right, t, b] = edges;
    let margin = edges.into_iter().fold(f32::MAX, f32::min);
    let length = (margin - 3.).min(14.).floor();
    if length < 6. {
        return;
    }
    let ink = Color::from_rgb8(207, 211, 218);
    for (x, dx) in [(page.x + l, -length), (page.x + page.width - right, 0.)] {
        for (y, dy) in [(page.y + t, -length), (page.y + page.height - b, 0.)] {
            let x = x.round();
            let y = y.round();
            quad(
                r,
                Rectangle {
                    x: x + dx,
                    y,
                    width: length,
                    height: 1.,
                },
                ink,
            );
            quad(
                r,
                Rectangle {
                    x,
                    y: y + dy,
                    width: 1.,
                    height: length,
                },
                ink,
            );
        }
    }
}
fn translated(mut rect: Rectangle, origin: Rectangle) -> Rectangle {
    rect.x += origin.x;
    rect.y += origin.y;
    rect
}
fn error(r: &mut Renderer, app: &Editor, bounds: Rectangle, clip: Rectangle, why: &str) {
    r.fill_text(
        text::Text {
            content: why.into(),
            bounds: bounds.size(),
            size: Pixels(15.),
            line_height: Default::default(),
            font: app.ui_font(),
            align_x: text::Alignment::Center,
            align_y: iced::alignment::Vertical::Center,
            shaping: text::Shaping::Advanced,
            wrapping: text::Wrapping::WordOrGlyph,
        },
        bounds.center(),
        iced::color!(0x97332d),
        clip,
    );
}

impl Widget<Message, Theme, Renderer> for Surface<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<State>()
    }
    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(State::default())
    }
    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.max())
    }
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
        _: &Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        if !cursor.is_over(layout.bounds()) {
            return mouse::Interaction::None;
        }
        if matches!(state.drag, Some(Drag::Scroll { .. })) {
            return mouse::Interaction::Grabbing;
        }
        if let Some(p) = cursor.position_in(layout.bounds()) {
            let scene = self.0.scene();
            if p.x > scene.size.width - 12. || p.y > scene.size.height - 12. {
                return mouse::Interaction::default();
            }
            if self.0.mode == Mode::Edit && scene.visible().any(|n| scene.paper(n).contains(p)) {
                return mouse::Interaction::Text;
            }
        }
        mouse::Interaction::default()
    }

    fn draw(
        &self,
        _: &Tree,
        r: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let app = self.0;
        let scene = app.scene();
        let origin = layout.bounds();
        let Some(clip) = origin.intersection(viewport) else {
            return;
        };
        let visible = scene.visible();
        let mut cache = app.viewport.cache.borrow_mut();
        cache.retain(|(i, _)| visible.contains(i));
        let side = if app.viewport.pages == 4 {
            1050
        } else if app.viewport.pages == 2 {
            1500
        } else {
            2200
        };
        let side = (scene.page.height.max(scene.page.width) * 1.6)
            .round()
            .clamp(430., side as f32) as u32;
        let select = app.draft.selection();
        let caret = translated(scene.caret(app), origin);
        #[cfg(target_arch = "wasm32")]
        if app.body_active() {
            crate::browser::position(caret.x, caret.y, caret.height.max(caret.width));
        }
        r.with_layer(clip, |r| {
            for n in visible {
                let frame = translated(scene.paper(n), origin);
                if frame.intersection(&clip).is_none() {
                    continue;
                }
                let page = match cache.iter().position(|(i, _)| *i == n) {
                    Some(i) => &cache[i].1,
                    None => {
                        cache.push((
                            n,
                            app.source()
                                .screen(n, side, app.marks && app.mode == Mode::Edit),
                        ));
                        &cache.last().unwrap().1
                    }
                };
                let mut bounds = frame;
                if let Ok(p) = page
                    && app.mode == Mode::Original
                {
                    let factor = (frame.width / p.width).min(frame.height / p.height);
                    bounds.width = p.width * factor;
                    bounds.height = p.height * factor;
                    bounds.x += (frame.width - bounds.width) * 0.5;
                    bounds.y += (frame.height - bounds.height) * 0.5;
                }
                // Three local edges avoid blurring an entire sheet on every caret repaint.
                for (spread, dy, alpha) in [(5., 2., 0.035), (3., 1., 0.055), (1., 0., 0.14)] {
                    quad(
                        r,
                        Rectangle {
                            x: bounds.x - spread,
                            y: bounds.y + dy - spread,
                            width: bounds.width + 2. * spread,
                            height: bounds.height + 2. * spread,
                        },
                        Color::from_rgba8(19, 28, 43, alpha),
                    );
                }
                match page {
                    Ok(page) => r.draw_image(image::Image::new(page.handle.clone()), bounds, clip),
                    Err(e) => {
                        quad(r, bounds, Color::WHITE);
                        error(r, app, bounds, clip, e.message(app.lang()));
                    }
                }
            }
        });
        // Quads are drawn before images within a single Iced software layer.
        // A separate layer keeps selections and the caret above the paper.
        r.with_layer(clip, |r| {
            for n in scene.visible() {
                if app.mode != Mode::Edit {
                    break;
                }
                let bounds = translated(scene.paper(n), origin);
                let scale = scene.scale;
                if app.reflow.is_none() {
                    margin_guides(r, bounds, app.visible_layout().edges.map(|m| m * scale));
                }
                if !select.is_empty() {
                    for image in &app.visible_layout().pages[n].images {
                        if select.contains(&image.at) {
                            let rect = Rectangle {
                                x: bounds.x + image.x * scale,
                                y: bounds.y + image.y * scale,
                                width: image.w * scale,
                                height: image.h * scale,
                            };
                            r.fill_quad(
                                renderer::Quad {
                                    bounds: rect,
                                    border: iced::border::width(2.).color(iced::color!(0x1958bd)),
                                    ..Default::default()
                                },
                                Color::from_rgba8(38, 105, 225, 0.10),
                            );
                        }
                    }
                    for line in &app.visible_layout().pages[n].lines {
                        if select.end <= line.start() || select.start > line.end() {
                            continue;
                        }
                        let x = line.x(select.start.max(line.start()));
                        let right = line.x(select.end.min(line.end()));
                        let extra = if select.end > line.end() { 3. } else { 0. };
                        let (x, y, w, h) = app.visible_layout().pages[n].physical(
                            x,
                            line.top,
                            right - x + extra,
                            line.height,
                        );
                        let mark = Rectangle {
                            x: bounds.x + x * scale,
                            y: bounds.y + y * scale,
                            width: (w * scale).max(1.),
                            height: (h * scale).max(1.),
                        };
                        quad(
                            r,
                            mark,
                            if app.searching() {
                                Color::from_rgba8(255, 176, 27, 0.44)
                            } else {
                                Color::from_rgba8(44, 119, 235, 0.26)
                            },
                        );
                    }
                }
            }
            if app.body_active() && app.focused && select.is_empty() {
                quad(r, caret, iced::color!(0x124fae));
            }
            for vertical in [true, false] {
                if let Some(bar) = scene.scrollbar(vertical) {
                    let color = if app.dark() {
                        Color::from_rgba8(213, 218, 229, 0.42)
                    } else {
                        Color::from_rgba8(50, 56, 66, 0.32)
                    };
                    r.fill_quad(
                        renderer::Quad {
                            bounds: translated(bar, origin),
                            border: iced::border::rounded(4.),
                            ..Default::default()
                        },
                        color,
                    );
                }
            }
        });
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _: &Rectangle,
    ) {
        use mouse::{Button, Event as Mouse, ScrollDelta};
        let app = self.0;
        let bounds = layout.bounds();
        let scene = app.scene();
        let state = tree.state.downcast_mut::<State>();
        let point = |p: Point| Point::new(p.x - bounds.x, p.y - bounds.y);
        match event {
            Event::Window(window::Event::RedrawRequested(_)) => {
                if bounds.size() != app.viewport.size && bounds.width > 0. && bounds.height > 0. {
                    shell.publish(Message::Area(bounds.size()));
                }
                #[cfg(not(target_arch = "wasm32"))]
                if app.body_active() && !app.internal_ime() {
                    shell.request_input_method(&InputMethod::Enabled {
                        cursor: translated(scene.caret(app), bounds),
                        purpose: input_method::Purpose::Normal,
                        preedit: state.preedit.clone(),
                    });
                } else {
                    state.preedit = None;
                }
                return;
            }
            Event::Window(window::Event::Unfocused) => {
                state.drag = None;
                state.primary = false;
                state.shift = false;
                return;
            }
            Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => {
                state.primary = m.command();
                state.shift = m.shift();
                return;
            }
            _ => {}
        }
        if app.busy || app.panel.is_some_and(|p| !p.search()) {
            state.drag = None;
            return;
        }
        match event {
            #[cfg(not(target_arch = "wasm32"))]
            Event::InputMethod(evt) if app.body_active() && !app.internal_ime() => {
                use input_method::Event as Ime;
                match evt {
                    Ime::Opened => return,
                    Ime::Preedit(s, selection) => {
                        state.preedit = (!s.is_empty()).then(|| input_method::Preedit {
                            content: s.clone(),
                            selection: selection.clone(),
                            text_size: Some(Pixels(scene.caret(app).height)),
                        });
                        shell.publish(Message::Composition(!s.is_empty()));
                    }
                    Ime::Closed => {
                        state.preedit = None;
                        shell.publish(Message::Composition(false));
                    }
                    Ime::Commit(s) => {
                        state.preedit = None;
                        shell.publish(Message::Commit(s.clone()));
                    }
                }
                shell.request_redraw();
            }
            Event::Mouse(Mouse::WheelScrolled { delta }) if cursor.is_over(bounds) => {
                let (mut x, mut y) = match *delta {
                    ScrollDelta::Lines { x, y } => (x * 44., y * 44.),
                    ScrollDelta::Pixels { x, y } => (x, y),
                };
                if state.primary && y != 0. {
                    shell.publish(Message::Do(Cmd::ZoomBy(if y > 0. { 10 } else { -10 })));
                } else {
                    if state.shift && x == 0. {
                        std::mem::swap(&mut x, &mut y);
                    }
                    shell.publish(Message::Scroll(scene.offset - Vector::new(x, y)));
                }
            }
            Event::Mouse(Mouse::ButtonPressed(Button::Left)) if cursor.is_over(bounds) => {
                let Some(p) = cursor.position_in(bounds) else {
                    return;
                };
                for vertical in [true, false] {
                    if let Some(bar) = scene.scrollbar(vertical)
                        && bar.expand(4.).contains(p)
                    {
                        state.drag = Some(Drag::Scroll {
                            vertical,
                            anchor: p,
                            initial: scene.offset,
                        });
                        shell.capture_event();
                        return;
                    }
                }
                let now = Instant::now();
                let count = match state.clicks {
                    Some((v, t, n))
                        if now.saturating_duration_since(t) < Duration::from_millis(450)
                            && p.distance(v) < 5. =>
                    {
                        n % 3 + 1
                    }
                    _ => 1,
                };
                state.clicks = Some((p, now, count));
                state.drag = if count == 1 && app.mode == Mode::Edit {
                    Some(Drag::Select)
                } else {
                    None
                };
                shell.publish(Message::Point(p, state.shift, count));
            }
            Event::Mouse(Mouse::CursorMoved { position }) if state.drag.is_some() => {
                let p = point(*position);
                match state.drag {
                    Some(Drag::Select) => shell.publish(Message::Point(p, true, 1)),
                    Some(Drag::Scroll {
                        vertical,
                        anchor,
                        mut initial,
                    }) => {
                        if let Some(bar) = scene.scrollbar(vertical) {
                            if vertical {
                                initial.y += (p.y - anchor.y) * scene.limit.y
                                    / (scene.size.height - 10. - bar.height).max(1.);
                            } else {
                                initial.x += (p.x - anchor.x) * scene.limit.x
                                    / (scene.size.width - 10. - bar.width).max(1.);
                            }
                            shell.publish(Message::Scroll(initial));
                        }
                    }
                    _ => return,
                }
            }
            Event::Mouse(Mouse::ButtonReleased(Button::Left)) if state.drag.is_some() => {
                state.drag = None;
            }
            Event::Touch(touch::Event::FingerPressed { position, .. })
                if bounds.contains(*position) =>
            {
                state.drag = Some(Drag::Touch(*position));
                state.clicks = Some((*position, Instant::now(), 1));
            }
            Event::Touch(touch::Event::FingerMoved { position, .. }) => {
                let Some(Drag::Touch(old)) = state.drag else {
                    return;
                };
                if state
                    .clicks
                    .is_some_and(|(p, _, _)| position.distance(p) > 6.)
                {
                    state.clicks = None;
                }
                state.drag = Some(Drag::Touch(*position));
                shell.publish(Message::Scroll(scene.offset + (old - *position)));
            }
            Event::Touch(touch::Event::FingerLifted { position, .. })
                if matches!(state.drag, Some(Drag::Touch(_))) =>
            {
                state.drag = None;
                if state.clicks.take().is_some() {
                    shell.publish(Message::Point(point(*position), false, 1));
                }
            }
            Event::Touch(touch::Event::FingerLost { .. }) => state.drag = None,
            _ => return,
        }
        shell.capture_event();
    }
}
