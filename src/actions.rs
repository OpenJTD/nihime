use super::*;
use nihime::book::Format as F;

impl Editor {
    /// Try the whole edit against a cheap history snapshot. A failed reflow
    /// cannot leave invalid page indices, partial edits or a lost redo chain.
    pub fn change(&mut self, op: impl FnOnce(&mut Draft) -> Result<()>) -> Result<()> {
        let mut draft = self.draft.clone();
        op(&mut draft)?;
        let changed = !std::ptr::eq(draft.book(), self.draft.book());
        if changed {
            // Rich paste, IME replacement and a multi-paragraph selection
            // also pass here. Keep the old history intact on a rejected edit.
            if let Some(reason) = nihime::source_copy::unsupported_creation(draft.book())
                && nihime::source_copy::unsupported_creation(self.draft.book()).is_none()
            {
                return Err(reason);
            }
            let layout = self.file.edit_layout(draft.book())?;
            self.layout = layout;
            self.viewport.cache.get_mut().clear();
            self.notice = None;
        }
        self.draft = draft;
        if changed {
            self.refresh_width();
        }
        self.reveal();
        Ok(())
    }
    pub fn insert(&mut self, s: &str) -> Result<()> {
        let text = document::normalize(s);
        self.change(|d| d.replace(&text))
    }
    pub fn set_mode(&mut self, mode: Mode) -> Result<()> {
        if mode == self.mode {
            return Ok(());
        }
        let page = self.active_page();
        let second = self.current_second_face(page);
        let mut first = None;
        if mode == Mode::Original {
            let doc = self.file.original.as_ref().ok_or(Problem::InvalidJtd)?;
            if self.viewport.original.is_none() {
                let p = self
                    .file
                    .original_source()
                    .ok_or(Problem::InvalidJtd)?
                    .raster(0, 1700)?;
                self.viewport.original = Some(Size::new(p.width, p.height));
                if let Some(section) = doc.document().section_source_candidate()
                    && section.custom_style_pages().len() == doc.page_count() as usize
                {
                    let sizes = [section.default_size_mm100(), section.custom_size_mm100()];
                    self.viewport.original_sizes = section
                        .custom_style_pages()
                        .iter()
                        .map(|custom| {
                            let (w, h) = sizes[usize::from(*custom)];
                            Size::new(w as f32 * 96. / 2540., h as f32 * 96. / 2540.)
                        })
                        .collect();
                }
                first = Some(p);
            }
        }
        let source_change = self.mode == Mode::Original || mode == Mode::Original;
        let reflow = self.reflow.is_some();
        self.mode = mode;
        self.refresh_width();
        if self.marks {
            self.viewport.cache.get_mut().clear();
        }
        if reflow != self.reflow.is_some() {
            self.viewport.cache.get_mut().clear();
            let page = self.visible_layout().locate(self.draft.focus()).0;
            self.viewport.offset = self.scene().at_page(page);
        }
        if source_change {
            self.viewport.cache.get_mut().clear();
            if let Some(p) = first {
                self.viewport.cache.get_mut().push((0, Ok(p)));
            }
            let scene = self.scene();
            let sheet = page.min(scene.count.saturating_sub(1));
            self.viewport.page_hint = Some((sheet, self.paired_pages().is_some() && second));
            self.viewport.offset = self.sheet_origin(&scene, sheet);
        }
        if mode == Mode::Edit {
            // A measured draft and its original share sheet addresses.
            // Preserve a visited blank sheet and do not jump to a stale caret.
            let second = second && self.paired_pages().is_some();
            if matches!(self.source(), Source::Measured(..))
                && self.caret_face(page) != Some(second)
            {
                self.go_face(page, second);
            } else {
                self.reveal();
            }
        }
        Ok(())
    }
    // Keep existing objects visible, but never offer creation of a second
    // footnote, another picture at a shared anchor, or speculative row items.
    fn in_profile(&self, cmd: Cmd) -> bool {
        let book = self.draft.book();
        match cmd {
            Cmd::Panel(Panel::Footnote) => {
                book.notes.is_empty() || book.note_at(self.draft.focus()).is_some()
            }
            Cmd::InlineImage => self.para().picture.is_none(),
            Cmd::Format(F::DigitPair) => self.draft.can_group_digits(),
            Cmd::Direction(false) if book.setup.vertical => !book
                .runs
                .iter()
                .any(|r| r.style.combine == Combine::Letters),
            Cmd::Format(cmd) if !cmd.allowed_in_table() => self.para().table == 0,
            _ => true,
        }
    }
    pub fn available(&self, cmd: Cmd) -> bool {
        if self.busy {
            return false;
        }
        if self.mode != Mode::Edit && cmd.enabled_for_edit_only() {
            return false;
        }
        if !self.in_profile(cmd) {
            return false;
        }
        match cmd {
            Cmd::Accept if matches!(self.panel, Some(Panel::JtdSave(_) | Panel::SourceCopy)) => {
                nihime::source_copy::save_issue(&self.file, self.draft.book()).is_none()
            }
            Cmd::ToggleMarks => self.mode == Mode::Edit,
            Cmd::Undo => self.draft.can_undo(),
            Cmd::Redo => self.draft.can_redo(),
            Cmd::Cut | Cmd::Copy | Cmd::Clear => {
                self.mode == Mode::Edit && !self.draft.selection().is_empty()
            }
            Cmd::Mode(Mode::Original) => self.file.original.is_some(),
            Cmd::Panel(Panel::Reading | Panel::Footnote | Panel::Writing | Panel::Link) => {
                self.mode == Mode::Edit
            }
            Cmd::Table(op @ (TableEdit::MergeDown | TableEdit::Split)) => self.draft.can_merge(op),
            Cmd::Table(TableEdit::AddColumn | TableEdit::DeleteColumn) => {
                self.draft.can_edit_columns()
            }
            Cmd::Table(TableEdit::ToggleBoundary) => {
                self.draft.cell().is_some_and(|c| c.row + 1 < c.rows.end)
            }
            Cmd::Table(_) | Cmd::Panel(Panel::Add | Panel::Delete | Panel::Borders) => {
                self.draft.cell().is_some()
            }
            Cmd::Panel(Panel::Picture) => {
                self.mode == Mode::Edit && self.draft.selected_image().is_some()
            }
            Cmd::Panel(Panel::InsertTable)
            | Cmd::PageBreak
            | Cmd::RemoveBreak
            | Cmd::Image
            | Cmd::InlineImage => self.mode == Mode::Edit && self.draft.cell().is_none(),
            Cmd::Navigate(delta) if delta < 0 => self.active_page() > 0,
            Cmd::Navigate(_) => self.active_page() + 1 < self.source().count(),
            Cmd::Panel(
                Panel::Insert
                | Panel::Format
                | Panel::Table
                | Panel::Setup
                | Panel::Symbols
                | Panel::Style
                | Panel::Face
                | Panel::Size
                | Panel::Character
                | Panel::Paragraph
                | Panel::Ink
                | Panel::Leading
                | Panel::Align,
            ) => self.mode == Mode::Edit,
            Cmd::ClearRecent => !self.recent_names().is_empty(),
            Cmd::Find(_) | Cmd::ReplaceAll | Cmd::ReplaceOne => !self.needle.is_empty(),
            _ => true,
        }
    }
    fn show(&mut self, p: Panel) -> Result<Task<Message>> {
        self.menu_index = None;
        if p.search() {
            self.set_mode(Mode::Edit)?;
            let text = self.draft.selected();
            if !text.is_empty() && text.len() <= 512 && !text.contains('\n') {
                self.needle = text.to_string();
            }
        } else if self.panel == Some(p) {
            self.panel = None;
            return Ok(Task::none());
        }
        match p {
            Panel::Picture => {
                self.frame = self.draft.selected_image().ok_or(Problem::Select)?.frame
            }
            Panel::Navigate => self.navigate_section(if self.mode == Mode::Original {
                Section::Contents
            } else {
                Section::Edited
            })?,
            Panel::GoTo => {
                let second = self.current_second_face(self.active_page());
                self.number = (self.first_page_number() + usize::from(second)).to_string();
            }
            Panel::Link => {
                let sel = self.draft.selection();
                self.url = match self.draft.book().reference_at(sel.start) {
                    Some(Reference {
                        base,
                        kind: StoredField::Link(url),
                    }) if sel.is_empty() || sel == *base => url.clone(),
                    _ if StoredField::web_address(self.draft.selected()) => {
                        self.draft.selected().into()
                    }
                    _ => String::new(),
                };
            }
            Panel::Footnote => {
                self.note = self
                    .draft
                    .book()
                    .note_at(self.draft.focus())
                    .map(|n| n.text.clone())
                    .unwrap_or_default();
            }
            Panel::Reading => {
                self.panel = None;
                let mut base = self.draft.selection();
                if base.is_empty() {
                    let ruby = self
                        .draft
                        .book()
                        .ruby
                        .iter()
                        .find(|r| r.base.contains(&base.start))
                        .or_else(|| {
                            self.draft
                                .book()
                                .ruby
                                .iter()
                                .find(|r| r.base.end == base.start)
                        })
                        .ok_or(Problem::Ruby)?;
                    base = ruby.base.clone();
                    self.draft.select(base.start, base.end);
                }
                if self.draft.selected().contains(['\n', '\t', '\u{fffc}']) {
                    return Err(Problem::Ruby);
                }
                self.below = self
                    .draft
                    .book()
                    .readings(base.clone())
                    .iter()
                    .any(|r| r.base == base && r.below);
                self.reading = self
                    .draft
                    .book()
                    .readings(base.clone())
                    .iter()
                    .find(|r| r.base == base)
                    .map(|r| r.reading.clone())
                    .unwrap_or_default();
            }
            Panel::Zoom => self.number = self.scene().percent().to_string(),
            Panel::Setup => {
                self.setup = self.draft.book().setup;
                self.header_text = self.draft.book().header.clone();
                self.footer_text = self.draft.book().footer.clone();
                self.even_header = self.draft.book().even_header.clone();
                self.even_footer = self.draft.book().even_footer.clone();
            }
            _ => {}
        }
        self.panel = Some(p);
        #[cfg(not(target_arch = "wasm32"))]
        if p == Panel::Face {
            use iced::widget::operation;
            self.font_filter.clear();
            let current = self.draft.style().family;
            let items = self.menu_items(p);
            self.menu_index = items
                .iter()
                .position(|item| item.cmd == Cmd::Format(nihime::book::Format::Face(current)));
            let fraction =
                self.menu_index.unwrap_or(0) as f32 / items.len().saturating_sub(1).max(1) as f32;
            return Ok(operation::focus("font-search").chain(operation::snap_to(
                "menu",
                operation::RelativeOffset { x: 0., y: fraction },
            )));
        }
        if p == Panel::More {
            self.menu_index = Some(0);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if p.search()
            || matches!(
                p,
                Panel::GoTo | Panel::Zoom | Panel::Reading | Panel::Footnote | Panel::Link
            )
        {
            use iced::widget::operation;
            let field = if p.search() {
                Field::Needle
            } else if p == Panel::Link {
                Field::Link
            } else if p == Panel::Footnote {
                Field::Footnote
            } else if p == Panel::Reading {
                Field::Reading
            } else {
                Field::Number
            }
            .id();
            return Ok(operation::focus(field).chain(operation::select_all(field)));
        }
        Ok(Task::none())
    }
    fn accept(&mut self, by_line: bool) -> Result<Task<Message>> {
        let number = || {
            self.number
                .trim()
                .parse::<usize>()
                .map_err(|_| Problem::Input)
        };
        match self.panel {
            Some(Panel::Confirm) => return self.save_document(false),
            Some(Panel::JtdSave(as_new)) => return self.save(Output::SaveJtd, as_new),
            Some(Panel::Picture) => {
                let frame = self.frame;
                self.change(|d| d.position_picture(frame))?;
            }
            Some(Panel::Link) => {
                let address = self.url.clone();
                self.change(|d| d.set_link(&address))?;
            }
            Some(Panel::Footnote) => {
                let text = self.note.clone();
                self.change(|d| d.set_note(&text))?;
            }
            Some(Panel::Reading) => {
                let reading = self.reading.clone();
                let below = self.below;
                self.change(|d| d.set_reading_at(&reading, below))?;
            }
            Some(Panel::SourceCopy) => {
                return self.save(Output::Jtd, true);
            }
            Some(Panel::GoTo) if by_line => {
                let n = number()?;
                if n == 0 || n > self.draft.book().paragraphs.len() {
                    return Err(Problem::Input);
                }
                self.set_mode(Mode::Edit)?;
                let at = self.draft.book().line_start(n - 1);
                self.draft.select(at, at);
                self.reveal();
            }
            Some(Panel::GoTo) => {
                self.go_to_number(number()?)?;
            }
            Some(Panel::Zoom) => {
                let n = number()?;
                if !(10..=400).contains(&n) {
                    return Err(Problem::Input);
                }
                self.set_zoom(Zoom::Percent(n as u16), self.viewport.pages);
            }
            Some(Panel::Setup) => {
                let mut setup = self.setup;
                if let Some(edges) = setup.margins {
                    setup.set_margins(edges)
                }
                let header = self.header_text.clone();
                let footer = self.footer_text.clone();
                let even_header = self.even_header.clone();
                let even_footer = self.even_footer.clone();
                self.change(|d| {
                    let mut b = d.book().clone();
                    b.setup = setup;
                    b.header = header;
                    b.footer = footer;
                    b.even_header = if setup.facing {
                        even_header
                    } else {
                        String::new()
                    };
                    b.even_footer = if setup.facing {
                        even_footer
                    } else {
                        String::new()
                    };
                    d.apply(b, d.anchor(), d.focus())
                })?;
            }
            Some(Panel::InsertTable) => {
                let (rows, cols) = self.table;
                self.change(|d| d.insert_table(rows, cols))?;
            }
            Some(Panel::Find | Panel::Replace) => return self.command(Cmd::Find(false)),
            _ => {}
        }
        self.panel = None;
        Ok(Task::none())
    }
    fn search(&mut self, cmd: Cmd) -> Result<()> {
        self.set_mode(Mode::Edit)?;
        let needle = self.needle.clone();
        let replacement = self.replace.clone();
        match cmd {
            Cmd::ReplaceAll => {
                let mut count = 0;
                self.change(|d| {
                    count = d.replace_all(&needle, &replacement)?;
                    Ok(())
                })?;
                self.notice = Some(Notice::Replaced(count));
            }
            Cmd::ReplaceOne if self.draft.selected() == needle => {
                self.change(|d| d.replace(&replacement))?;
                if self.draft.text().contains(&needle) {
                    self.draft.find(&needle, false)?;
                }
                self.notice = Some(Notice::Replaced(1));
            }
            _ => {
                self.draft.find(&needle, cmd == Cmd::Find(true))?;
                self.notice = None;
            }
        }
        self.reveal();
        Ok(())
    }
    fn copy(&mut self, cut: bool) -> Result<Task<Message>> {
        let text = self.draft.selected().to_owned();
        #[cfg(target_os = "macos")]
        {
            if !openjtd_host::write_selection(&text, &self.draft.copy_package()?) {
                return Err(Problem::Clipboard);
            }
            if cut {
                self.insert("")?;
            }
            Ok(Task::none())
        }
        #[cfg(target_arch = "wasm32")]
        {
            if !browser::copy(&text, &self.draft.copy_package()?) {
                return Err(Problem::Clipboard);
            }
            if cut {
                self.insert("")?;
            }
            Ok(Task::none())
        }
        #[cfg(not(any(target_arch = "wasm32", target_os = "macos")))]
        {
            if cut {
                self.insert("")?;
            }
            Ok(iced::clipboard::write(text))
        }
    }

    pub fn command(&mut self, cmd: Cmd) -> Result<Task<Message>> {
        if self.composing && cmd != Cmd::Close {
            return Ok(Task::none());
        }
        if self.pending.is_some()
            && !matches!(
                cmd,
                Cmd::Accept | Cmd::Discard | Cmd::Close | Cmd::SaveAs | Cmd::SaveOdt
            )
        {
            return Ok(Task::none());
        }
        if cmd == Cmd::Find(false) && self.needle.is_empty() {
            return self.show(Panel::Find);
        }
        if !self.available(cmd) {
            return Ok(Task::none());
        }
        if let Cmd::Panel(p) = cmd {
            return self.show(p);
        }
        self.menu_index = None;
        match cmd {
            #[cfg(target_arch = "wasm32")]
            Cmd::PickFont => {
                if self.panel == Some(Panel::Face) {
                    browser::pick_font();
                }
                return Ok(Task::none());
            }
            Cmd::CopySource => {
                if self.panel != Some(Panel::Navigate) || self.nav.section != Section::Body {
                    return Ok(Task::none());
                }
                let doc = self.file.original.as_ref().ok_or(Problem::InvalidJtd)?;
                let text = document::source_text(doc.document())?;
                if text.is_empty() {
                    return Ok(Task::none());
                }
                #[cfg(target_arch = "wasm32")]
                {
                    if !browser::copy(&text, &[]) {
                        return Err(Problem::Clipboard);
                    }
                    self.nav.copied = true;
                    return Ok(Task::none());
                }
                #[cfg(not(target_arch = "wasm32"))]
                {
                    self.nav.copied = true;
                    return Ok(iced::clipboard::write(text));
                }
            }
            Cmd::Section(section) => {
                if self.panel == Some(Panel::Navigate) && self.nav.picker.is_none() {
                    self.navigate_section(section)?;
                }
                return Ok(Task::none());
            }
            Cmd::IndexPage(page) => {
                if self.panel == Some(Panel::Navigate) {
                    self.nav.page =
                        page.min(self.nav.entries.len().saturating_sub(1) / navigator::ROWS);
                    self.nav.cursor = None;
                }
                return Ok(Task::none());
            }
            Cmd::Visit(index) => return self.visit(index),
            Cmd::Close => {
                self.nav = Navigator::default();
                if self.panel.take().is_some() {
                    self.pending = None;
                } else if self.mode != Mode::Edit {
                    self.set_mode(Mode::Edit)?;
                } else {
                    let p = self.draft.focus();
                    self.draft.select(p, p);
                }
                self.notice = None;
                return Ok(Task::none());
            }
            Cmd::Accept | Cmd::GoLine => return self.accept(cmd == Cmd::GoLine),
            Cmd::Find(_) | Cmd::ReplaceOne | Cmd::ReplaceAll => {
                if !self.searching() {
                    self.panel = None;
                }
                self.search(cmd)?;
                return Ok(Task::none());
            }
            _ => {}
        }
        let adjusting =
            self.panel == Some(Panel::Settings) && matches!(cmd, Cmd::Language(_) | Cmd::Theme(_));
        if self.pending.is_none() && !adjusting {
            self.panel = None;
        }
        self.notice = None;
        match cmd {
            Cmd::New => return self.request(Pending::Blank),
            Cmd::Quit => return self.request(Pending::Quit),
            Cmd::NewWindow => {
                #[cfg(not(target_arch = "wasm32"))]
                native::new_window(None)?;
                #[cfg(target_arch = "wasm32")]
                if !browser::new_window() {
                    return Err(Problem::Window);
                }
            }
            Cmd::Open | Cmd::Image | Cmd::InlineImage => {
                return self.open(cmd != Cmd::Open, cmd == Cmd::InlineImage);
            }
            Cmd::Recent(i) => return self.recent(i),
            Cmd::ClearRecent => {
                self.prefs.recent.clear();
                #[cfg(target_arch = "wasm32")]
                self.recent.clear();
                self.save_prefs();
            }
            Cmd::Save | Cmd::SaveAs => return self.save_document(cmd == Cmd::SaveAs),
            Cmd::SaveOdt => return self.save(Output::Document, true),
            Cmd::Export(format) => return self.save(format, true),
            Cmd::Discard => {
                if let Some(next) = self.pending.take() {
                    return self.perform(next);
                }
            }
            Cmd::Undo | Cmd::Redo => self.change(|d| {
                if cmd == Cmd::Undo {
                    d.undo();
                } else {
                    d.redo();
                }
                Ok(())
            })?,
            Cmd::Cut | Cmd::Copy => return self.copy(cmd == Cmd::Cut),
            Cmd::Paste => {
                #[cfg(target_os = "macos")]
                {
                    let (text, bytes) =
                        openjtd_host::read_selection(document::MAX_TEXT, document::MAX_FILE)
                            .ok_or(Problem::Clipboard)?;
                    if bytes.is_empty() {
                        self.insert(&text)?;
                    } else {
                        self.change(|d| d.paste_package(&text, &bytes))?;
                    }
                }
                #[cfg(not(any(target_arch = "wasm32", target_os = "macos")))]
                return Ok(iced::clipboard::read().map(Message::Paste));
                #[cfg(target_arch = "wasm32")]
                browser::paste();
            }
            Cmd::Clear => self.insert("")?,
            Cmd::SelectAll => {
                self.set_mode(Mode::Edit)?;
                self.draft.select(0, self.draft.text().len());
            }
            Cmd::Mode(mode) => self.set_mode(mode)?,
            Cmd::Zoom(z) => self.set_zoom(z, self.viewport.pages),
            Cmd::ZoomBy(n) => {
                let percent = self
                    .scene()
                    .percent()
                    .saturating_add_signed(n)
                    .clamp(10, 400);
                self.set_zoom(Zoom::Percent(percent), self.viewport.pages);
            }
            Cmd::Pages(n) => self.set_zoom(if n == 1 { Zoom::Auto } else { Zoom::Page }, n),
            Cmd::Navigate(n) => self.go(self.active_page().saturating_add_signed(n as isize)),
            Cmd::Direction(vertical) => self.change(|d| {
                let mut b = d.book().clone();
                b.setup.vertical = vertical;
                d.apply(b, d.anchor(), d.focus())
            })?,
            Cmd::Format(command) => {
                self.change(|d| d.format(command))?;
                if let F::Ink(color) = command {
                    self.prefs.use_color(color);
                    self.save_prefs();
                }
            }
            Cmd::Table(op) => self.change(|d| d.edit_table(op))?,
            Cmd::ResizeImage(step) => self.change(|d| d.resize_picture(step))?,
            Cmd::RemoveBreak => {
                self.change(|d| {
                    let mut b = d.book().clone();
                    let p = &mut b.paragraphs[d.cursor().position.line];
                    p.before = Break::None;
                    p.paper = None;
                    d.apply(b, d.anchor(), d.focus())
                })?;
            }
            Cmd::PageBreak => self.change(Draft::insert_page_break)?,
            Cmd::Symbol(text) => self.insert(text)?,
            Cmd::ToggleMarks => {
                self.marks = !self.marks;
                self.viewport.cache.get_mut().clear();
            }
            Cmd::ToggleTools => {
                self.prefs.tools = !self.prefs.tools;
                self.save_prefs();
            }
            Cmd::Language(l) => {
                self.prefs.language = l;
                self.refresh_language();
                self.save_prefs();
            }
            Cmd::Theme(t) => {
                self.prefs.theme = t;
                self.save_prefs();
            }
            #[cfg(target_arch = "wasm32")]
            Cmd::PickFont => unreachable!(),
            Cmd::Panel(_)
            | Cmd::Visit(_)
            | Cmd::CopySource
            | Cmd::Section(_)
            | Cmd::IndexPage(_)
            | Cmd::Close
            | Cmd::Accept
            | Cmd::GoLine
            | Cmd::Find(_)
            | Cmd::ReplaceOne
            | Cmd::ReplaceAll => unreachable!(),
        }
        Ok(Task::none())
    }
    pub fn alignment(&self) -> Align {
        let p = self.para();
        if p.cell_alignments.is_empty() {
            p.align
        } else {
            p.alignment(self.draft.cell().map_or(0, |c| c.col))
        }
    }
    pub fn para(&self) -> &Para {
        &self.draft.book().paragraphs[self.draft.cursor().position.line]
    }
}
