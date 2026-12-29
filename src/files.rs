use super::*;

impl Editor {
    pub fn request(&mut self, pending: Pending) -> Result<Task<Message>> {
        self.panel = None;
        if self.draft.dirty() {
            self.pending = Some(pending);
            self.panel = Some(Panel::Confirm);
            return Ok(Task::none());
        }
        self.perform(pending)
    }
    pub fn perform(&mut self, pending: Pending) -> Result<Task<Message>> {
        self.panel = None;
        self.notice = None;
        let mut archive = None;
        let (file, book, loaded) = match pending {
            Pending::Quit => {
                #[cfg(not(target_arch = "wasm32"))]
                return Ok(iced::exit());
                #[cfg(target_arch = "wasm32")]
                return Ok(Task::none());
            }
            Pending::Blank => (DocumentFile::blank(self.lang()), Book::new(""), None),
            Pending::Sheet(source, data) => {
                let (file, book) = DocumentFile::decode(data.name.clone(), &data.bytes)?;
                archive = Some(source);
                (file, book, None)
            }
            Pending::File(data) => {
                let (file, book) = match DocumentFile::decode(data.name.clone(), &data.bytes) {
                    Err(Problem::InvalidJtd) => {
                        self.choose_archive(&data)?;
                        return Ok(Task::none());
                    }
                    other => other?,
                };
                (file, book, Some(data))
            }
        };
        let layout = file.edit_layout(&book)?;
        // No part of the previous session is destroyed until decoding and layout succeed.
        let original = file.original.is_some();
        let odt = file.name.to_ascii_lowercase().ends_with(".odt");
        let canonical = if let Some(data) = loaded.as_ref().filter(|_| odt) {
            nihime::odt::encode(&book).is_ok_and(|bytes| bytes == data.bytes.as_ref())
        } else {
            false
        };
        self.draft = Draft::from_book(book);
        #[cfg(target_arch = "wasm32")]
        browser::reset_destination();
        self.layout = layout;
        self.file = file;
        self.saved_jtd = false;
        self.archive = archive;
        self.nav = Navigator::default();
        self.viewport.cache.get_mut().clear();
        self.viewport.original = None;
        self.viewport.original_sizes.clear();
        self.viewport.page_hint = None;
        self.viewport.offset = Vector::ZERO;
        self.mode = Mode::Edit;
        self.refresh_width();
        self.composing = false;
        self.needle.clear();
        self.replace.clear();
        self.notice = if original {
            Some(Notice::Imported)
        } else if odt && !canonical {
            Some(Notice::Foreign)
        } else {
            None
        };
        if let Some(data) = &loaded {
            self.remember(data);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            if let Some(ime) = &mut self.ime {
                ime.sync_document(&mut self.draft, loaded.as_ref(), false);
            }
            self.opened = loaded;
            self.direct = canonical;
        }
        if original {
            if matches!(self.file.original_source(), Some(Source::Draft(..))) {
                self.notice = None;
            } else {
                self.set_mode(Mode::Original)?;
            }
        }
        Ok(Task::none())
    }
    pub fn remember(&mut self, source: &Loaded) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            native::remember(&mut self.prefs, source);
            self.save_prefs();
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.recent.retain(|item| item.name != source.name);
            self.recent.insert(0, source.clone());
            let mut size = 0;
            self.recent.truncate(8);
            self.recent.retain(|f| {
                size += f.bytes.len();
                size <= 32 * 1024 * 1024
            });
        }
    }
    pub fn recent_names(&self) -> Vec<String> {
        #[cfg(not(target_arch = "wasm32"))]
        return self
            .prefs
            .recent
            .iter()
            .map(|p| {
                p.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        #[cfg(target_arch = "wasm32")]
        return self.recent.iter().map(|f| f.name.clone()).collect();
    }
    pub fn recent(&mut self, index: usize) -> Result<Task<Message>> {
        #[cfg(not(target_arch = "wasm32"))]
        return Ok(self.read(
            self.prefs.recent.get(index).ok_or(Problem::Read)?.clone(),
            false,
        ));
        #[cfg(target_arch = "wasm32")]
        return self.request(Pending::File(
            self.recent.get(index).ok_or(Problem::Read)?.clone(),
        ));
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn read(&mut self, path: PathBuf, image: bool) -> Task<Message> {
        self.busy = true;
        Task::perform(async move { native::read(&path) }, move |d| {
            Message::Loaded(d.map(Some), image)
        })
    }
    pub fn open(&mut self, image: bool, inline: bool) -> Result<Task<Message>> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.busy = true;
            Ok(Task::perform(native::open(self.lang(), image), move |v| {
                if inline {
                    Message::InlineImage(v)
                } else {
                    Message::Loaded(v, image)
                }
            }))
        }
        #[cfg(target_arch = "wasm32")]
        {
            browser::pick(image, inline);
            Ok(Task::none())
        }
    }
    pub fn export_page(&self) -> usize {
        let page = self.active_page();
        if self.mode == Mode::Edit
            && let Some(reflow) = &self.reflow
        {
            let pos = reflow
                .pages
                .get(page)
                .and_then(|p| p.lines.first())
                .map_or(self.draft.focus(), |l| l.start());
            self.layout.locate(pos).0
        } else {
            page
        }
    }
    pub fn output(&self, fmt: Output) -> Result<Vec<u8>> {
        let printed = if self.mode == Mode::Original {
            self.source()
        } else {
            self.file.draft_source(self.draft.book(), &self.layout)
        };
        match fmt {
            Output::Document => nihime::odt::encode(self.draft.book()),
            Output::SaveJtd if !self.file.jtd_source && self.file.original.is_some() => {
                nihime::source_copy::create_jtd(self.draft.book())
            }
            Output::SaveJtd | Output::Jtd => {
                nihime::source_copy::encode(&self.file, self.draft.book())
            }
            #[cfg(not(target_os = "macos"))]
            Output::Print => Ok(printed.print_html()?.into_bytes()),
            #[cfg(target_os = "macos")]
            Output::Print => printed.pdf(),
            Output::Pdf => printed.pdf(),
            Output::Svg => printed.svg(self.export_page()),
            Output::Png => printed.raster(self.export_page(), 2400)?.png(),
            Output::Container(i) | Output::Stream(i, _) => {
                // Physical IDs keep duplicate or missing path names unambiguous.
                // Never present a recovered prefix as the original stream.
                let source = self
                    .file
                    .original
                    .as_ref()
                    .and_then(|c| c.document().source_containers().get(i))
                    .ok_or(Problem::Stream)?;
                if let Output::Stream(_, id) = fmt {
                    let snapshot = source
                        .read_stream_with_limit(id, document::MAX_STREAM)
                        .map_err(|_| Problem::Stream)?;
                    if !snapshot.is_complete() {
                        return Err(Problem::Stream);
                    }
                    Ok(snapshot.bytes().to_owned())
                } else if source.bytes().len() <= document::MAX_STREAM {
                    Ok(source.bytes().to_owned())
                } else {
                    Err(Problem::Stream)
                }
            }
            Output::SourceText => {
                let source = self.file.original.as_ref().ok_or(Problem::InvalidJtd)?;
                Ok(document::source_text(source.document())?.into_bytes())
            }
            Output::Json => {
                let doc = self
                    .file
                    .original
                    .as_ref()
                    .ok_or(Problem::InvalidJtd)?
                    .document();
                // The full model dump repeats candidate and per-record evidence.
                let raw_len: usize = doc.raw_streams().iter().map(|s| s.bytes().len()).sum();
                if raw_len > 16 * 1024 * 1024 {
                    return Err(Problem::TooComplex);
                }
                let json = rjtd_export::to_json(doc);
                if json.len() > 64 * 1024 * 1024 {
                    return Err(Problem::TooComplex);
                }
                Ok(json.into_bytes())
            }
            #[cfg(not(target_arch = "wasm32"))]
            Output::SourcePdf => {
                let doc = self.file.original.as_ref().ok_or(Problem::InvalidJtd)?;
                if !nihime::layout::pages_fit(doc.page_count() as usize) {
                    return Err(Problem::TooComplex);
                }
                rjtd_export::to_pdf_with_file_name(doc.document(), doc.file_name())
                    .map_err(|_| Problem::Pdf)
            }
            Output::Text | Output::Html | Output::Markdown => {
                let text = if let Source::Original(doc) = printed {
                    match fmt {
                        Output::Text => rjtd_export::to_plain_text(doc.document()),
                        Output::Html => rjtd_export::to_html(doc.document()),
                        _ => rjtd_export::to_markdown(doc.document()),
                    }
                } else {
                    let (Source::Draft(book, _) | Source::Measured(book, _, _)) = printed else {
                        unreachable!()
                    };
                    if fmt == Output::Text {
                        book.text.replace('\u{fffc}', "")
                    } else {
                        nihime::markup::export(book, fmt == Output::Html)?
                    }
                };
                Ok(text.into_bytes())
            }
        }
    }
    pub fn saves_jtd(&self) -> bool {
        !self.file.name.to_ascii_lowercase().ends_with(".odt")
    }
    pub fn save_label(&self) -> &'static str {
        if self.saves_jtd() {
            self.lang().t("저장 (.jtd)", "Save (.jtd)", "保存 (.jtd)")
        } else {
            self.lang().t("저장 (.odt)", "Save (.odt)", "保存 (.odt)")
        }
    }
    pub fn save_document(&mut self, as_new: bool) -> Result<Task<Message>> {
        if !self.saves_jtd() {
            return self.save(Output::Document, as_new);
        }
        #[cfg(not(target_arch = "wasm32"))]
        let bound = self.opened.as_ref().is_some_and(|f| f.path.is_some());
        #[cfg(target_arch = "wasm32")]
        let bound = browser::direct_save();
        // A template, a text file and a drop with no bound destination
        // always require a fresh JTD target. Never reuse their source path.
        let bound = bound && self.file.jtd_source;
        if bound && !as_new {
            if !self.draft.dirty() {
                self.panel = None;
                return Ok(Task::none());
            }
            if self.saved_jtd && self.pending.is_none() {
                return self.save(Output::SaveJtd, false);
            }
        }
        self.panel = Some(Panel::JtdSave(as_new || !bound));
        self.notice = None;
        Ok(Task::none())
    }
    pub fn save(&mut self, fmt: Output, _as_copy: bool) -> Result<Task<Message>> {
        let bytes: Arc<[u8]> = self.output(fmt)?.into();
        let name = if matches!(fmt, Output::Svg | Output::Png) {
            self.file
                .export_name(&format!("p{:03}.{}", self.export_page() + 1, fmt.ext()))
        } else if let Output::Container(i) = fmt {
            self.file.export_name(&format!("container-{}.cfb", i + 1))
        } else if let Output::Stream(i, id) = fmt {
            self.file
                .export_name(&format!("container-{}.stream-{id}.bin", i + 1))
        } else if fmt == Output::SourceText {
            self.file.export_name("source.txt")
        } else if fmt == Output::SaveJtd && !self.file.jtd_source {
            self.file.export_name("jtd")
        } else if matches!(fmt, Output::SaveJtd | Output::Jtd) {
            let original = self.file.export_name("jtd");
            format!("{}-edited.jtd", original.trim_end_matches(".jtd"))
        } else {
            self.file.export_name(fmt.ext())
        };
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.busy = true;
            if fmt == Output::Print {
                return Ok(Task::perform(native::print(bytes, name), Message::Printed));
            }
            let direct = !_as_copy
                && (fmt == Output::Document && self.direct
                    || fmt == Output::SaveJtd && self.saves_jtd() && self.file.jtd_source);
            let old = if direct { self.opened.clone() } else { None };
            let source = self.opened.as_ref().and_then(|o| o.path.clone());
            Ok(Task::perform(
                native::save(self.lang(), name, fmt, bytes, old, source),
                move |res| Message::Saved(fmt, res),
            ))
        }
        #[cfg(target_arch = "wasm32")]
        {
            if fmt == Output::Print {
                browser::print_pages(std::str::from_utf8(&bytes).map_err(|_| Problem::Print)?)
                    .map_err(|_| Problem::Print)?;
                return Ok(Task::none());
            }
            let choose = _as_copy || self.pending.is_some() && !browser::direct_save();
            browser::save_copy(&name, &bytes, fmt.mime(), choose, fmt == Output::SaveJtd)
                .map_err(|_| Problem::Write)?;
            self.busy = true;
            browser::hold_save(fmt, Loaded { name, bytes });
            Ok(Task::none())
        }
    }
    pub fn saved(&mut self, fmt: Output, data: Result<Option<Loaded>>) -> Result<Task<Message>> {
        self.busy = false;
        let Some(data) = data? else {
            return Ok(Task::none());
        };
        if fmt == Output::SaveJtd {
            let (verified, book) = DocumentFile::decode(data.name.clone(), &data.bytes)?;
            if !verified.jtd_source || book != *self.draft.book() {
                return Err(Problem::SourceCopy);
            }
            self.layout = verified.edit_layout(&book)?;
            self.file = verified;
            self.refresh_width();
            self.viewport.original = None;
            self.viewport.original_sizes.clear();
            self.viewport.cache.get_mut().clear();
            self.nav = Navigator::default();
        }
        if matches!(fmt, Output::Jtd | Output::SaveJtd | Output::Document) {
            self.panel = if fmt == Output::Jtd && self.pending.is_some() {
                Some(Panel::Confirm)
            } else {
                None
            };
        }
        self.notice = Some(Notice::Saved(fmt));
        if matches!(fmt, Output::Document | Output::SaveJtd) {
            self.saved_jtd = fmt == Output::SaveJtd;
            self.file.name = data.name.clone();
            self.file.untitled = false;
            self.file.sample = false;
            self.draft.mark_saved();
            self.remember(&data);
            #[cfg(not(target_arch = "wasm32"))]
            {
                if let Some(ime) = &mut self.ime {
                    ime.sync_document(&mut self.draft, Some(&data), true);
                }
                self.opened = Some(data);
                self.direct = fmt == Output::Document;
            }
            if let Some(pending) = self.pending.take() {
                return self.perform(pending);
            }
        }
        Ok(Task::none())
    }
}
