//! Geometry of the continuous paper view. Only visible sheets need bitmap storage.
use super::{Editor, Mode, Zoom};
use iced::{Point, Rectangle, Size, Vector};
use nihime::{
    layout::{Layout, Line, Sheet},
    locale::Result,
    render::Page,
};
use std::cell::RefCell;

pub struct Viewport {
    /// Requested sheet and whether the second face was selected.
    pub page_hint: Option<(usize, bool)>,
    pub size: Size,
    pub zoom: Zoom,
    pub pages: u8,
    pub offset: Vector,
    pub cache: RefCell<Vec<(usize, Result<Page>)>>,
    pub original: Option<Size>,
    pub original_sizes: Vec<Size>,
}
impl Default for Viewport {
    fn default() -> Self {
        Self {
            size: Size::new(1180., 710.),
            zoom: Zoom::Auto,
            pages: 1,
            page_hint: None,
            offset: Vector::ZERO,
            cache: RefCell::new(Vec::new()),
            original: None,
            original_sizes: Vec::new(),
        }
    }
}
pub struct Scene {
    pub scale: f32,
    pub size: Size,
    pub page: Size,
    pub count: usize,
    pub offset: Vector,
    pub limit: Vector,
    pub gap: f32,
    cols: usize,
    start: f32,
    frames: Vec<Rectangle>,
    row_tops: Vec<f32>,
}
impl Scene {
    pub fn new(view: &Viewport, mut paper: Size, count: usize, sizes: &[Size]) -> Self {
        for v in sizes {
            paper.width = paper.width.max(v.width);
            paper.height = paper.height.max(v.height);
        }
        let size = view.size;
        let gap = if size.width < 600. { 10. } else { 20. };
        let cols = if view.pages > 1 { 2 } else { 1 };
        let rows = if view.pages == 4 { 2 } else { 1 };
        let fit_width =
            ((size.width - gap * (cols + 1) as f32 - 6.) / cols as f32 / paper.width).max(0.08);
        let fit_height =
            ((size.height - gap * (rows + 1) as f32) / rows as f32 / paper.height).max(0.08);
        let scale = match view.zoom {
            // Let one sheet fill a wide workspace without enlarging spreads.
            Zoom::Auto if view.pages == 1 => fit_width.min(1.2),
            Zoom::Auto => fit_width.min(1.),
            Zoom::Percent(n) => f32::from(n) / 100.,
            Zoom::Width => fit_width,
            Zoom::Page => fit_width.min(fit_height),
        }
        .clamp(0.08, 4.);
        let page = Size::new(paper.width * scale, paper.height * scale);
        let across = (page.width + gap) * cols as f32 + gap;
        let start = gap + ((size.width - across) / 2.).max(0.);
        let mut frames = Vec::new();
        let mut row_tops = Vec::new();
        let mut down = (page.height + gap) * count.div_ceil(cols) as f32 + gap;
        if !sizes.is_empty() {
            down = gap;
            for row in sizes.chunks(cols) {
                row_tops.push(down - gap);
                let mut height = 0f32;
                for (column, v) in row.iter().enumerate() {
                    let w = v.width * scale;
                    let h = v.height * scale;
                    let x = start + column as f32 * (page.width + gap) + (page.width - w) * 0.5;
                    frames.push(Rectangle {
                        x,
                        y: down,
                        width: w,
                        height: h,
                    });
                    height = height.max(h)
                }
                down += height + gap;
            }
        }
        let limit = Vector::new(
            (across + 6. - size.width).max(0.),
            (down - size.height).max(0.),
        );
        let mut result = Self {
            frames,
            row_tops,
            scale,
            size,
            page,
            count,
            offset: Vector::ZERO,
            limit,
            gap,
            cols,
            start,
        };
        result.offset = result.clamp(view.offset);
        result
    }
    pub fn clamp(&self, v: Vector) -> Vector {
        Vector::new(v.x.clamp(0., self.limit.x), v.y.clamp(0., self.limit.y))
    }
    pub fn percent(&self) -> u16 {
        (100. * self.scale).round() as u16
    }
    pub fn paper(&self, index: usize) -> Rectangle {
        if let Some(p) = self.frames.get(index) {
            return Rectangle {
                x: p.x - self.offset.x,
                y: p.y - self.offset.y,
                ..*p
            };
        }
        Rectangle {
            x: self.start + (index % self.cols) as f32 * (self.page.width + self.gap)
                - self.offset.x,
            y: self.gap + (index / self.cols) as f32 * (self.page.height + self.gap)
                - self.offset.y,
            width: self.page.width,
            height: self.page.height,
        }
    }
    fn row_at(&self, y: f32) -> usize {
        if self.row_tops.is_empty() {
            (y / (self.page.height + self.gap)).floor() as usize
        } else {
            self.row_tops.partition_point(|v| *v <= y).saturating_sub(1)
        }
    }
    pub fn visible(&self) -> std::ops::Range<usize> {
        let start = self.row_at(self.offset.y) * self.cols;
        let end = (self.row_at(self.offset.y + self.size.height) + 1) * self.cols;
        start.min(self.count)..end.min(self.count)
    }
    pub fn first(&self) -> usize {
        let top = self.offset.y + (self.size.height * 0.35).min(self.page.height * 0.48);
        (self.row_at(top) * self.cols).min(self.count.saturating_sub(1))
    }
    pub fn at_page(&self, index: usize) -> Vector {
        let row = index / self.cols;
        let y = self
            .row_tops
            .get(row)
            .copied()
            .unwrap_or(row as f32 * (self.page.height + self.gap));
        self.clamp(Vector::new(0., y))
    }
    pub fn hit(&self, layout: &Layout, point: Point) -> (usize, usize) {
        let x = ((point.x + self.offset.x - self.start + self.gap / 2.)
            / (self.page.width + self.gap))
            .floor() as usize;
        let y = self.row_at(point.y + self.offset.y - self.gap / 2.);
        let index = (y * self.cols + x.min(self.cols - 1)).min(self.count - 1);
        let p = self.paper(index);
        let byte = layout.hit(
            index,
            (point.x - p.x) / self.scale,
            (point.y - p.y) / self.scale,
        );
        (index, byte)
    }
    pub fn caret(&self, editor: &Editor) -> Rectangle {
        let byte = editor.draft.focus();
        let (page, row) = editor.visible_layout().locate(byte);
        let p = self.paper(page);
        let Some(line) = editor.visible_layout().pages[page].lines.get(row) else {
            return p;
        };
        let h = line.em(editor.draft.style()).min(line.height).max(4.);
        let (x, y, w, h) = editor.visible_layout().pages[page].physical(
            line.x(byte),
            line.center() - h * 0.5,
            1.8 / self.scale,
            h,
        );
        Rectangle {
            x: p.x + x * self.scale,
            y: p.y + y * self.scale,
            width: w * self.scale,
            height: h * self.scale,
        }
    }
    pub fn scroll_into_view(&self, r: Rectangle) -> Vector {
        let delta = |x: f32, right: f32, w: f32| {
            let pad = 20f32.min(w * 0.1);
            if x < pad {
                x - pad
            } else if right > w - pad {
                right - w + pad
            } else {
                0.
            }
        };
        self.clamp(
            self.offset
                + Vector::new(
                    delta(r.x, r.x + r.width, self.size.width),
                    delta(r.y, r.y + r.height, self.size.height),
                ),
        )
    }
    pub fn scrollbar(&self, vertical: bool) -> Option<Rectangle> {
        let (limit, extent, pos) = if vertical {
            (self.limit.y, self.size.height, self.offset.y)
        } else {
            (self.limit.x, self.size.width, self.offset.x)
        };
        if limit < 1. || extent < 40. {
            return None;
        }
        let travel = extent - 10.;
        let length = (travel * extent / (extent + limit)).clamp(28., travel);
        let start = 3. + pos / limit * (travel - length);
        Some(if vertical {
            Rectangle {
                x: self.size.width - 9.,
                y: start,
                width: 6.,
                height: length,
            }
        } else {
            Rectangle {
                x: start,
                y: self.size.height - 9.,
                width: length,
                height: 6.,
            }
        })
    }
}
fn second_face(sheet: &Sheet, line: &Line) -> bool {
    // The block axis of vertical text already starts at the right edge.
    let from_start = if sheet.vertical {
        line.center()
    } else {
        line.stops[0].x
    };
    from_start >= sheet.width / 2.
}

impl Editor {
    pub fn visible_layout(&self) -> &Layout {
        self.reflow.as_ref().unwrap_or(&self.layout)
    }
    pub fn refresh_width(&mut self) {
        let view = &self.viewport;
        let on = self.mode == Mode::Edit
            && !matches!(
                self.file.draft_source(self.draft.book(), &self.layout),
                nihime::render::Source::Measured(..)
            )
            && view.size.width < 620.
            && view.pages == 1
            && view.zoom == Zoom::Auto
            && self.draft.book().setup.columns == 1;
        let width = view.size.width - if view.size.width < 600. { 26. } else { 46. };
        // Respect the real layout if a wide table cannot be narrowed safely.
        self.reflow = if on {
            Layout::fit_text(self.draft.book(), width).ok()
        } else {
            None
        };
    }
    pub fn scene(&self) -> Scene {
        let size = Size::new(self.visible_layout().width, self.visible_layout().height);
        let paper = if self.mode == Mode::Original {
            self.viewport.original.unwrap_or(size)
        } else {
            size
        };
        let layout = self.visible_layout();
        let sizes: Vec<_>;
        let variable: &[Size] = if self.mode == Mode::Original {
            self.viewport.original_sizes.as_slice()
        } else if layout
            .pages
            .iter()
            .any(|s| s.width != size.width || s.height != size.height)
        {
            sizes = layout
                .pages
                .iter()
                .map(|s| Size::new(s.width, s.height))
                .collect();
            &sizes
        } else {
            &[]
        };
        Scene::new(&self.viewport, paper, self.source().count(), variable)
    }
    pub fn active_page(&self) -> usize {
        let scene = self.scene();
        if let Some((n, _)) = self.viewport.page_hint.filter(|&(p, _)| p < scene.count) {
            let frame = scene.paper(n);
            if frame.y < scene.size.height && frame.y + frame.height > 0. {
                return n;
            }
        }
        if self.mode == Mode::Edit {
            let p = self.visible_layout().locate(self.draft.focus()).0;
            let rect = scene.paper(p);
            if rect.y <= scene.size.height * 0.8 && rect.y + rect.height > scene.size.height * 0.2 {
                return p;
            }
        }
        scene.first()
    }
    /// Only the navigation control uses logical numbers. Scrolling and the
    /// display list, including PDF export, continue to address sheets.
    pub fn paired_pages(&self) -> Option<usize> {
        if self.mode == Mode::Original {
            self.file.original_paired_pages
        } else {
            self.visible_layout().paired_pages
        }
    }

    pub fn first_page_number(&self) -> usize {
        let per_sheet = if self.paired_pages().is_some() { 2 } else { 1 };
        self.active_page() * per_sheet + 1
    }

    pub fn caret_face(&self, index: usize) -> Option<bool> {
        let layout = self.visible_layout();
        let (page, row) = layout.locate(self.draft.focus());
        if page != index {
            return None;
        }
        let sheet = &layout.pages[page];
        let line = sheet.lines.get(row)?;
        Some(layout.paired_pages.is_some() && second_face(sheet, line))
    }

    pub fn current_second_face(&self, index: usize) -> bool {
        self.paired_pages().is_some_and(|n| 2 * index + 1 < n)
            && self
                .viewport
                .page_hint
                .filter(|&(sheet, _)| sheet == index)
                .map(|(_, second)| second)
                .or_else(|| self.caret_face(index))
                .unwrap_or(false)
    }

    pub fn page_label(&self) -> String {
        let start = self.first_page_number();
        let source = self.source();
        match self.paired_pages() {
            Some(n) if start < n => format!("{start}–{} / {n}", start + 1),
            Some(n) => format!("{start} / {n}"),
            None => format!("{start} / {}", source.count()),
        }
    }

    pub fn go_to_number(&mut self, n: usize) -> Result<()> {
        let source = self.source();
        let paired = self.paired_pages();
        if n == 0 || n > paired.unwrap_or_else(|| source.count()) {
            return Err(nihime::locale::Problem::Page);
        }
        if paired.is_some() {
            self.go_face((n - 1) / 2, n.is_multiple_of(2));
        } else {
            self.go(n - 1);
        }
        Ok(())
    }
    pub fn reveal(&mut self) {
        self.viewport.page_hint = None;
        let scene = self.scene();
        self.viewport.offset = if self.mode == Mode::Edit {
            scene.scroll_into_view(scene.caret(self))
        } else {
            scene.offset
        };
    }
    pub fn go(&mut self, index: usize) {
        self.go_face(index, false);
    }

    /// Place the leading edge of the requested face in the viewport. A
    /// vertical manuscript starts on the right, including its odd last page.
    pub fn sheet_origin(&self, scene: &Scene, index: usize) -> Vector {
        let mut dest = scene.at_page(index);
        if self.paired_pages().is_some() && scene.limit.x > 0. {
            let page = scene.paper(index);
            let vertical = self.visible_layout().vertical;
            let right = vertical ^ self.current_second_face(index);
            let x = page.x + scene.offset.x + if right { page.width / 2. } else { 0. };
            dest.x = if vertical {
                x + page.width / 2. + scene.gap - scene.size.width
            } else {
                x - scene.gap
            };
        }
        scene.clamp(dest)
    }

    pub fn go_face(&mut self, index: usize, second: bool) {
        let scene = self.scene();
        let n = index.min(scene.count.saturating_sub(1));
        let paired = self.paired_pages().is_some();
        self.viewport.page_hint = Some((n, paired && second));
        self.viewport.offset = self.sheet_origin(&scene, n);
        if self.mode == Mode::Edit {
            let sheet = &self.visible_layout().pages[n];
            let top = sheet
                .lines
                .iter()
                .find(|line| !paired || second_face(sheet, line) == second);
            if let Some(top) = top {
                self.draft.select(top.start(), top.start());
                if scene.limit.x > 0. {
                    let scene = self.scene();
                    self.viewport.offset.x = scene.scroll_into_view(scene.caret(self)).x;
                }
            }
        }
    }
    pub fn set_zoom(&mut self, zoom: Zoom, pages: u8) {
        let prev = self.scene();
        let from = self.active_page();
        let proportion =
            ((prev.offset.y - prev.at_page(from).y) / (prev.paper(from).height + prev.gap)).max(0.);
        self.viewport.zoom = zoom;
        self.viewport.pages = pages;
        self.refresh_width();
        self.viewport.cache.get_mut().clear();
        let scene = self.scene();
        let mut dest = self.sheet_origin(&scene, from);
        if !matches!(zoom, Zoom::Page) {
            dest.y += proportion * (scene.paper(from).height + scene.gap);
        }
        self.viewport.offset = scene.clamp(dest);
    }
}
