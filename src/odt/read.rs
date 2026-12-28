use super::{MAX_XML, MIME};
use crate::{
    book::*,
    document::{MAX_FILE, MAX_TEXT},
    locale::{Problem, Result},
};
use Problem::{InvalidOdt as Invalid, UnsupportedOdt as Unsupported};
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};
use std::{
    collections::HashMap,
    io::{Cursor, Read},
    sync::Arc,
};
use zip::ZipArchive;

type Archive<'a> = ZipArchive<Cursor<&'a [u8]>>;

fn member(archive: &mut Archive<'_>, name: &str, limit: usize) -> Result<Vec<u8>> {
    let mut file = archive.by_name(name).map_err(|_| Invalid)?;
    if file.size() > limit as u64 {
        return Err(Problem::TooComplex);
    }
    let mut data = Vec::new();
    (&mut file)
        .take(limit as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|_| Invalid)?;
    if data.len() > limit || data.len() as u64 != file.size() {
        return Err(Invalid);
    }
    Ok(data)
}

pub fn decode(bytes: &[u8]) -> Result<Book> {
    if bytes.len() > MAX_FILE {
        return Err(Problem::FileSize);
    }
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|_| Invalid)?;
    if archive.len() > 512 || member(&mut archive, "mimetype", 100)? != MIME.as_bytes() {
        return Err(Invalid);
    }
    let mut state = State::default();
    if archive
        .file_names()
        .any(|n| n.is_ok_and(|name| name == "styles.xml"))
    {
        parse(
            &member(&mut archive, "styles.xml", MAX_XML)?,
            &mut state,
            &mut archive,
        )?;
    }
    parse(
        &member(&mut archive, "content.xml", MAX_XML)?,
        &mut state,
        &mut archive,
    )?;
    if !state.found_text || state.paras.is_empty() {
        return Err(Unsupported);
    }
    let book = Book {
        text: state.text,
        paragraphs: state.paras,
        runs: state.runs,
        ruby: state.ruby,
        setup: state.setup,
        header: state.header,
        footer: state.footer,
        even_header: state.even_header,
        even_footer: state.even_footer,
        notes: state.notes,
        references: state.references,
    };
    book.validate()?;
    Ok(book)
}

#[derive(Default)]
struct State {
    text: String,
    paras: Vec<Para>,
    runs: Vec<Run>,
    setup: Setup,
    found_text: bool,
    styles: HashMap<String, (Style, Para)>,
    papers: HashMap<String, [u16; 2]>,
    masters: HashMap<String, [u16; 2]>,
    list_kinds: HashMap<String, List>,
    below: std::collections::HashSet<String>,
    images: usize,
    ruby: Vec<Ruby>,
    header: String,
    footer: String,
    even_header: String,
    even_footer: String,
    notes: Vec<Footnote>,
    references: Vec<Reference>,
}

fn attr(e: &BytesStart<'_>, name: &str) -> String {
    e.try_get_attribute(name.as_bytes())
        .ok()
        .flatten()
        .and_then(|a| {
            std::str::from_utf8(&a.value)
                .ok()
                .and_then(|s| quick_xml::escape::unescape(s).ok())
                .map(|s| s.into_owned())
        })
        .unwrap_or_default()
}
fn mm(s: &str) -> Option<f32> {
    for (unit, k) in [("mm", 1.), ("cm", 10.), ("in", 25.4), ("pt", 25.4 / 72.)] {
        if let Some(n) = s.strip_suffix(unit) {
            return n
                .parse::<f32>()
                .ok()
                .map(|v| v * k)
                .filter(|v| v.is_finite());
        }
    }
    None
}
fn color(value: &str) -> Option<u32> {
    value
        .strip_prefix('#')
        .filter(|v| v.len() == 6)
        .and_then(|v| u32::from_str_radix(v, 16).ok())
}

fn read_style(s: &mut Style, e: &BytesStart<'_>) {
    let name = attr(e, "style:font-name");
    if let Some(f) =
        Family::named(&name).or_else(|| Family::ALL.into_iter().find(|f| name.contains(f.name())))
    {
        s.family = f;
    }
    if let Some(size) = attr(e, "fo:font-size")
        .strip_suffix("pt")
        .and_then(|n| n.parse::<f32>().ok())
    {
        s.set_points(size);
    }
    if let Some(c) = color(&attr(e, "fo:color")) {
        s.color = c;
    }
    if let Some(c) = color(&attr(e, "fo:background-color")) {
        s.fill = Some(c);
    }
    match attr(e, "style:text-combine").as_str() {
        "letters" => s.combine = Combine::Letters,
        "lines" => s.combine = Combine::Lines,
        "none" => s.combine = Combine::None,
        _ => {}
    }
    let mark = attr(e, "style:text-emphasize");
    if !mark.is_empty() {
        s.emphasis = !mark.starts_with("none");
    }
    if let Some(v) = mm(&attr(e, "fo:letter-spacing")) {
        s.tracking = (v * 7200. / 25.4).round().clamp(-150., 6000.) as i16;
    }
    match attr(e, "style:text-position").split_whitespace().next() {
        Some("super") => s.script = Script::Super,
        Some("sub") => s.script = Script::Sub,
        Some(_) => s.script = Script::Normal,
        _ => {}
    }
    for (target, key) in [
        (&mut s.bold, "fo:font-weight"),
        (&mut s.italic, "fo:font-style"),
        (&mut s.underline, "style:text-underline-style"),
        (&mut s.strike, "style:text-line-through-style"),
    ] {
        let v = attr(e, key);
        if !v.is_empty() {
            *target = !matches!(v.as_str(), "none" | "normal");
        }
    }
}
fn read_para(p: &mut Para, e: &BytesStart<'_>) {
    p.align = match attr(e, "fo:text-align").as_str() {
        "center" => Align::Center,
        "end" | "right" => Align::Right,
        "justify" if attr(e, "fo:text-align-last") == "justify" => Align::Distribute,
        "justify" => Align::Justify,
        _ => Align::Left,
    };
    p.before = match attr(e, "fo:break-before").as_str() {
        "page" => Break::Page,
        "column" => Break::Column,
        _ if p.paper.is_some() => Break::Page,
        _ => Break::None,
    };
    p.indent = (mm(&attr(e, "fo:margin-left")).unwrap_or_default() / 5.)
        .round()
        .clamp(0., 10.) as u8;
    if let Some(n) = mm(&attr(e, "fo:text-indent")) {
        p.first = (n * 100.).round().clamp(-5000., 5000.) as i16;
    }
    if let Some(n) = mm(&attr(e, "fo:margin-bottom")) {
        p.after = (n * 100.).round().clamp(0., 5000.) as u16;
    }
    let height = attr(e, "fo:line-height");
    if let Some(n) = height.strip_suffix('%').and_then(|v| v.parse::<u16>().ok()) {
        p.leading = n.clamp(100, 300);
        p.pitch = None;
    } else if let Some(v) = mm(&height).filter(|v| (1. ..=50.).contains(v)) {
        p.leading = 170;
        p.pitch = Some((v * 100.).round() as u16);
    }
}

impl State {
    fn running_line(&mut self, slot: Option<u8>) -> Result<&mut String> {
        match slot {
            Some(1) => Ok(&mut self.header),
            Some(2) => Ok(&mut self.even_header),
            Some(5) => Ok(&mut self.footer),
            Some(6) => Ok(&mut self.even_footer),
            _ => Err(Unsupported),
        }
    }
    fn append(&mut self, s: &str, style: Style) -> Result<()> {
        if self.text.len() + s.len() > MAX_TEXT {
            return Err(Problem::TextSize);
        }
        if self.runs.last().is_none_or(|r| r.style != style) {
            let at = self.text.len();
            if self.runs.last().is_some_and(|r| r.at == at) {
                self.runs.pop();
            }
            self.runs.push(Run { at, style });
        }
        self.text.push_str(s);
        Ok(())
    }
    fn paragraph(&mut self, para: Para) -> Result<()> {
        if self.paras.len() >= 20_000 {
            return Err(Problem::TextSize);
        }
        if !self.paras.is_empty() {
            self.append("\n", Style::default())?;
        }
        if self.runs.is_empty() {
            self.runs.push(Run {
                at: 0,
                style: Style::default(),
            });
        }
        self.paras.push(para);
        Ok(())
    }
}
// Consume the nested note independently so its paragraph cannot end the body
// paragraph. Unsupported compound notes leave the current document untouched.
fn read_note(reader: &mut Reader<&[u8]>) -> Result<(String, String)> {
    let mut marker = String::new();
    let mut body = String::new();
    let mut part = 0;
    let mut paras = 0;
    for _ in 0..4096 {
        let target = if part == 1 { &mut marker } else { &mut body };
        match reader.read_event().map_err(|_| Invalid)? {
            Event::Start(e) => match e.name().as_ref() {
                b"text:note-citation" if part == 0 => part = 1,
                b"text:note-body" if part == 0 => part = 2,
                b"text:p" if part == 2 && paras == 0 => {
                    paras += 1;
                }
                b"text:span" if part > 0 => {}
                b"text:s" if part > 0 => {
                    let n = attr(&e, "text:c").parse::<usize>().unwrap_or(1);
                    if n > 512 {
                        return Err(Problem::Note);
                    }
                    target.push_str(&" ".repeat(n));
                }
                _ => return Err(Unsupported),
            },
            Event::End(e) => match e.name().as_ref() {
                b"text:note" if part == 0 && paras == 1 => return Ok((marker, body)),
                b"text:note-body" | b"text:note-citation" => part = 0,
                b"text:p" | b"text:span" | b"text:s" => {}
                _ => return Err(Invalid),
            },
            Event::Text(e) if part > 0 => target.push_str(&e.decode().map_err(|_| Invalid)?),
            Event::GeneralRef(e) if part > 0 => {
                let entity = format!("&{};", e.decode().map_err(|_| Invalid)?);
                target.push_str(&quick_xml::escape::unescape(&entity).map_err(|_| Invalid)?);
            }
            Event::Text(e) if e.iter().all(u8::is_ascii_whitespace) => {}
            _ => return Err(Unsupported),
        }
        if marker.len() > 80 || body.len() > 2048 {
            return Err(Problem::Note);
        }
    }
    Err(Problem::TooComplex)
}

fn parse(bytes: &[u8], state: &mut State, archive: &mut Archive<'_>) -> Result<()> {
    let mut reader = Reader::from_str(std::str::from_utf8(bytes).map_err(|_| Invalid)?);
    reader.config_mut().expand_empty_elements = true;
    let mut depth: usize = 0;
    let mut active_style = None;
    let mut layout_name = String::new();
    let mut main_layout = true;
    let mut list_id = String::new();
    let mut in_text = false;
    let mut in_para = false;
    let mut table = 0;
    let mut table_counter = 0;
    let mut cell = 0;
    let mut cell_used = false;
    let mut lists = Vec::new();
    let mut inline = Vec::new();
    let mut face = Style::default();
    let mut rules = HashMap::<String, CellRule>::new();
    let mut graphics = HashMap::<String, Frame>::new();
    let mut shapes = HashMap::<String, Shape>::new();
    let mut shape_count = 0;
    let mut frame = None;
    let mut frame_width = None;
    let mm100 = |value: &str| {
        (mm(value).unwrap_or_default() * 100.)
            .round()
            .clamp(0., u16::MAX as f32) as u16
    };
    let mut running: Option<u8> = None;
    let mut ruby_start = None;
    let mut below = false;
    let mut reading = None::<String>;
    let mut running_paragraph = false;
    let mut in_number = false;
    let mut field: Option<(usize, StoredField)> = None;
    let mut count = 0;
    loop {
        count += 1;
        if count > 850_000
            || depth > 100
            || state.styles.len() > 100_000
            || state.runs.len() > 65_536
        {
            return Err(Problem::TooComplex);
        }
        match reader.read_event().map_err(|_| Invalid)? {
            Event::Start(e) => {
                depth += 1;
                if reading.is_some() {
                    return Err(Unsupported);
                }
                match e.name().as_ref() {
                    b"style:page-layout" => {
                        layout_name = attr(&e, "style:name");
                        main_layout = state.papers.is_empty();
                        if state.papers.len() >= 1025 {
                            return Err(Problem::TooComplex);
                        }
                    }
                    b"style:master-page" => {
                        let key = attr(&e, "style:page-layout-name");
                        if let Some(&size) = state.papers.get(&key) {
                            let first = state.masters.is_empty();
                            state.masters.insert(attr(&e, "style:name"), size);
                            if !first {
                                // All editor sections share running text. Do not
                                // concatenate duplicated headers from each master.
                                reader.read_to_end(e.name()).map_err(|_| Invalid)?;
                                depth -= 1;
                            }
                        }
                    }
                    b"style:page-layout-properties" => {
                        let size = [
                            mm100(&attr(&e, "fo:page-width")),
                            mm100(&attr(&e, "fo:page-height")),
                        ];
                        if size.iter().all(|v| (12000..=60000).contains(v)) {
                            state.papers.insert(layout_name.clone(), size);
                        }
                        if !main_layout {
                            continue;
                        }
                        state.setup.vertical =
                            matches!(attr(&e, "style:writing-mode").as_str(), "tb-rl" | "tb");
                        let w = mm(&attr(&e, "fo:page-width")).unwrap_or(210.);
                        let h = mm(&attr(&e, "fo:page-height")).unwrap_or(297.);
                        state
                            .setup
                            .set_size((w * 100.).round() as u32, (h * 100.).round() as u32);
                        let uniform = mm(&attr(&e, "fo:margin")).unwrap_or(20.);
                        let margins = ["left", "right", "top", "bottom"].map(|edge| {
                            (mm(&attr(&e, &format!("fo:margin-{edge}"))).unwrap_or(uniform) * 100.)
                                .round()
                                .clamp(500., 6000.) as u16
                        });
                        state.setup.set_margins(margins);
                    }
                    b"style:columns" if main_layout => {
                        state.setup.columns = attr(&e, "fo:column-count")
                            .parse::<u8>()
                            .unwrap_or(1)
                            .clamp(1, 3)
                    }
                    b"style:header" => running = Some(1),
                    b"style:footer" => running = Some(5),
                    b"style:header-left" | b"style:footer-left" => {
                        state.setup.facing = true;
                        running = Some(if e.name().as_ref() == b"style:header-left" {
                            2
                        } else {
                            6
                        });
                    }
                    b"style:header-first" | b"style:footer-first" => {
                        state.setup.hide_first = true;
                        running = Some(0);
                    }
                    b"text:p" | b"text:h" if running.is_some() => running_paragraph = true,
                    b"text:page-number" if running_paragraph => {
                        state.setup.numbers = true;
                        in_number = true;
                    }
                    b"text:s" if running_paragraph && !in_number => {
                        let n = attr(&e, "text:c").parse::<usize>().unwrap_or(1);
                        if n > 80 {
                            return Err(Problem::Running);
                        }
                        let line = state.running_line(running)?;
                        if line.len() + n > 320 {
                            return Err(Problem::Running);
                        }
                        line.push_str(&" ".repeat(n));
                    }
                    b"style:style" => {
                        let name = attr(&e, "style:name");
                        let mut parent = state
                            .styles
                            .get(&attr(&e, "style:parent-style-name"))
                            .cloned()
                            .unwrap_or_default();
                        if let Some(&size) = state.masters.get(&attr(&e, "style:master-page-name"))
                        {
                            parent.1.paper = (size != state.setup.paper_mm100()).then_some(size)
                        }
                        state.styles.insert(name.clone(), parent);
                        active_style = Some(name);
                    }
                    b"style:table-row-properties" => {
                        if let Some(k) = &active_style
                            && let Some((_, p)) = state.styles.get_mut(k)
                        {
                            let min = mm100(&attr(&e, "style:min-row-height"));
                            let fixed = mm100(&attr(&e, "style:row-height"));
                            p.row_height = min.max(fixed).min(20000);
                        }
                    }
                    b"style:table-cell-properties" => {
                        if let Some(name) = &active_style {
                            let mut rule = CellRule {
                                edges: 0,
                                ..Default::default()
                            };
                            let mut seen = false;
                            for (i, edge) in ["top", "right", "bottom", "left"].iter().enumerate() {
                                let line = attr(&e, &format!("fo:border-{edge}"));
                                if line.is_empty() {
                                    continue;
                                }
                                seen = true;
                                if line == "none" {
                                    continue;
                                }
                                let mut parts = line.split_ascii_whitespace();
                                let size = mm100(parts.next().ok_or(Unsupported)?);
                                if size == 0 || size > 1000 {
                                    return Err(Unsupported);
                                }
                                let dashed = match parts.next() {
                                    Some("solid") => false,
                                    Some("dashed") => true,
                                    _ => return Err(Unsupported),
                                };
                                let ink =
                                    color(parts.next().ok_or(Unsupported)?).ok_or(Unsupported)?;
                                if rule.edges != 0
                                    && (rule.color, rule.weight, rule.dashed) != (ink, size, dashed)
                                {
                                    return Err(Unsupported);
                                }
                                rule = CellRule {
                                    edges: rule.edges | 1 << i,
                                    color: ink,
                                    weight: size,
                                    dashed,
                                };
                            }
                            if seen {
                                rules.insert(name.clone(), rule);
                            }
                        }
                    }
                    b"style:graphic-properties" => {
                        if let Some(key) = &active_style {
                            if attr(&e, "draw:stroke") == "solid" {
                                let fill = match attr(&e, "draw:fill").as_str() {
                                    "solid" => Some(
                                        color(&attr(&e, "draw:fill-color")).ok_or(Unsupported)?,
                                    ),
                                    "none" | "" => None,
                                    _ => return Err(Unsupported),
                                };
                                // Geometry and kind come from the drawing element.
                                shapes.insert(
                                    key.clone(),
                                    Shape {
                                        kind: Primitive::Rectangle,
                                        rect: [0; 4],
                                        fill,
                                        line: color(&attr(&e, "svg:stroke-color"))
                                            .unwrap_or(0x204878),
                                        weight: mm100(&attr(&e, "svg:stroke-width")),
                                    },
                                );
                            }
                            let placement = match attr(&e, "style:wrap").as_str() {
                                "dynamic" => Placement::Inline,
                                "parallel" | "left" | "right" => Placement::Wrap,
                                "run-through" => Placement::Front,
                                _ => Placement::Block,
                            };
                            graphics.insert(
                                key.clone(),
                                Frame {
                                    placement,
                                    gap: mm100(&attr(&e, "fo:margin")),
                                    offset: [0; 2],
                                },
                            );
                        }
                    }
                    b"style:ruby-properties" => {
                        if let Some(name) = &active_style
                            && attr(&e, "style:ruby-position") == "below"
                        {
                            state.below.insert(name.clone());
                        }
                    }
                    b"style:text-properties" => {
                        if let Some(k) = &active_style
                            && let Some((s, _)) = state.styles.get_mut(k)
                        {
                            read_style(s, &e);
                        }
                    }
                    b"style:paragraph-properties" => {
                        if let Some(k) = &active_style
                            && let Some((_, p)) = state.styles.get_mut(k)
                        {
                            read_para(p, &e);
                        }
                    }
                    b"text:list-style" => list_id = attr(&e, "style:name"),
                    b"text:list-level-style-number" | b"text:list-level-style-bullet" => {
                        let list = if e.name().as_ref().ends_with(b"number") {
                            List::Number
                        } else {
                            List::Bullet
                        };
                        state.list_kinds.entry(list_id.clone()).or_insert(list);
                    }
                    b"office:text" => {
                        in_text = true;
                        state.found_text = true;
                    }
                    _ if !in_text => {}
                    b"text:list" => lists.push(
                        state
                            .list_kinds
                            .get(&attr(&e, "text:style-name"))
                            .copied()
                            .unwrap_or(List::Bullet),
                    ),
                    b"table:table" => {
                        if table != 0 {
                            return Err(Unsupported);
                        }
                        table_counter += 1;
                        table = table_counter;
                    }
                    b"table:table-row" => {
                        if table == 0 || !attr(&e, "table:number-rows-repeated").is_empty() {
                            return Err(Unsupported);
                        }
                        cell = 0;
                        let row_height = state
                            .styles
                            .get(&attr(&e, "table:style-name"))
                            .map_or(0, |(_, v)| v.row_height);
                        state.paragraph(Para {
                            table,
                            row_height,
                            ..Para::default()
                        })?;
                    }
                    b"table:table-cell" | b"table:covered-table-cell" => {
                        if !attr(&e, "table:number-columns-repeated").is_empty()
                            || table == 0
                            || cell >= 20
                        {
                            return Err(Unsupported);
                        }
                        let covered = e.name().as_ref() == b"table:covered-table-cell";
                        let row = state.paras.len().checked_sub(1).ok_or(Invalid)?;
                        if state.paras[row].table != table {
                            return Err(Invalid);
                        }
                        let expected = state
                            .paras
                            .iter()
                            .rev()
                            .take(100)
                            .take_while(|p| p.table == table)
                            .enumerate()
                            .any(|(dy, p)| {
                                p.merges
                                    .iter()
                                    .any(|m| dy < m.rows && cell >= m.col && cell - m.col < m.cols)
                            });
                        if expected != covered {
                            return Err(Invalid);
                        }
                        let span = |key: &str, max: usize| -> Result<usize> {
                            let count = attr(&e, key);
                            if count.is_empty() {
                                return Ok(1);
                            }
                            count
                                .parse()
                                .ok()
                                .filter(|n| (1..=max).contains(n))
                                .ok_or(Invalid)
                        };
                        let cols = span("table:number-columns-spanned", 20 - cell)?;
                        let rows = span("table:number-rows-spanned", 100)?;
                        if cols + rows > 2 {
                            if covered {
                                return Err(Invalid);
                            }
                            state.paras[row].merges.push(CellMerge {
                                col: cell,
                                cols,
                                rows,
                            });
                        }
                        if cell > 0 {
                            state.append("\t", Style::default())?;
                        }
                        if let Some(rule) = rules.get(&attr(&e, "table:style-name")) {
                            if cell >= 20 {
                                return Err(Problem::Table);
                            }
                            let p = state.paras.last_mut().ok_or(Invalid)?;
                            p.rules.resize(cell, CellRule::default());
                            p.rules.push(*rule);
                        }
                        cell += 1;
                        cell_used = covered;
                    }
                    b"text:tracked-changes" | b"draw:object" | b"office:annotation" => {
                        return Err(Unsupported);
                    }
                    b"text:p" | b"text:h" => {
                        if in_para {
                            return Err(Unsupported);
                        }
                        let (s, mut para) = state
                            .styles
                            .get(&attr(&e, "text:style-name"))
                            .cloned()
                            .unwrap_or_default();
                        para.list = lists.last().copied().unwrap_or_default();
                        if table != 0 {
                            if cell_used || cell == 0 {
                                return Err(Unsupported);
                            }
                            cell_used = true;
                            para.table = table;
                            if cell == 1 {
                                let current = state.paras.last_mut().ok_or(Invalid)?;
                                para.rules = std::mem::take(&mut current.rules);
                                para.merges = std::mem::take(&mut current.merges);
                                para.row_height = current.row_height;
                                *current = para;
                            } else {
                                if cell > 20 {
                                    return Err(Problem::Table);
                                }
                                let current = state.paras.last_mut().ok_or(Invalid)?;
                                if para.align != current.align
                                    || !current.cell_alignments.is_empty()
                                {
                                    current.cell_alignments.resize(cell - 1, current.align);
                                    current.cell_alignments.push(para.align);
                                }
                            }
                        } else {
                            state.paragraph(para)?;
                        }
                        in_para = true;
                        face = s;
                    }
                    b"text:note" if in_para => {
                        if attr(&e, "text:note-class") != "footnote"
                            || ruby_start.is_some()
                            || state.notes.len() >= 1024
                        {
                            return Err(Unsupported);
                        }
                        let (marker, text) = read_note(&mut reader)?;
                        let start = state.text.len();
                        state.append(&marker, face)?;
                        state.notes.push(Footnote {
                            base: start..state.text.len(),
                            text,
                        });
                        depth -= 1;
                    }
                    b"text:ruby" if in_para => {
                        below = state.below.contains(&attr(&e, "text:style-name"))
                    }
                    b"text:ruby-base" if in_para => {
                        if ruby_start.is_some() {
                            return Err(Unsupported);
                        }
                        ruby_start = Some(state.text.len());
                    }
                    b"text:ruby-text" if in_para => reading = Some(String::new()),
                    b"text:a" | b"text:page-number" | b"text:print-date" if in_para => {
                        if field.is_some() || state.references.len() >= 4096 {
                            return Err(Unsupported);
                        }
                        let kind = match e.name().as_ref() {
                            b"text:a" => {
                                let url = attr(&e, "xlink:href");
                                if !StoredField::web_address(&url) {
                                    return Err(Unsupported);
                                }
                                StoredField::Link(url)
                            }
                            b"text:page-number" => StoredField::Page,
                            _ => StoredField::PrintDate,
                        };
                        field = Some((state.text.len(), kind));
                    }
                    b"text:span" if in_para => {
                        inline.push(face);
                        if let Some((s, _)) = state.styles.get(&attr(&e, "text:style-name")) {
                            face = *s;
                        }
                    }
                    b"text:s" if in_para => {
                        let n = attr(&e, "text:c").parse::<usize>().unwrap_or(1);
                        if n > MAX_TEXT {
                            return Err(Problem::TooComplex);
                        }
                        state.append(&" ".repeat(n), face)?;
                    }
                    b"text:tab" if in_para => state.append("\t", face)?,
                    b"text:line-break" if in_para && table != 0 => {
                        state.append("\u{2028}", face)?
                    }
                    b"text:line-break" if in_para => {
                        if table != 0 {
                            return Err(Unsupported);
                        }
                        let mut p = state.paras.last().cloned().ok_or(Invalid)?;
                        p.before = Break::None;
                        p.paper = None;
                        p.picture = None;
                        p.shapes.clear();
                        state.paragraph(p)?;
                    }
                    b"draw:rect" | b"draw:ellipse" | b"draw:line" if in_para => {
                        shape_count += 1;
                        if shape_count > 256
                            || table != 0
                            || attr(&e, "text:anchor-type") != "paragraph"
                            || !attr(&e, "draw:transform").is_empty()
                        {
                            return Err(Unsupported);
                        }
                        let mut s = *shapes
                            .get(&attr(&e, "draw:style-name"))
                            .ok_or(Unsupported)?;
                        let coord = |name| mm100(&attr(&e, name));
                        if e.name().as_ref() == b"draw:line" {
                            let [x1, y1, x2, y2] =
                                ["svg:x1", "svg:y1", "svg:x2", "svg:y2"].map(coord);
                            s.rect = [x1.min(x2), y1.min(y2), x2.abs_diff(x1), y2.abs_diff(y1)];
                            s.kind = if (y2 < y1) == (x1 < x2) {
                                Primitive::Rising
                            } else {
                                Primitive::Falling
                            };
                        } else {
                            s.rect = ["svg:x", "svg:y", "svg:width", "svg:height"].map(coord);
                            s.kind = if e.name().as_ref() == b"draw:rect" {
                                Primitive::Rectangle
                            } else {
                                Primitive::Ellipse
                            };
                        }
                        state.paras.last_mut().ok_or(Invalid)?.shapes.push(s);
                    }
                    b"draw:frame" if in_para => {
                        let mut f = graphics
                            .get(&attr(&e, "draw:style-name"))
                            .copied()
                            .unwrap_or_default();
                        if f.placement.floating() && attr(&e, "text:anchor-type") == "paragraph" {
                            f.offset = [mm100(&attr(&e, "svg:x")), mm100(&attr(&e, "svg:y"))];
                        } else if f.placement.floating() {
                            f.placement = Placement::Inline;
                        }
                        frame = Some(f);
                        frame_width =
                            mm(&attr(&e, "svg:width")).map(|v| (v * 96. / 25.4).round() as u32);
                    }
                    b"draw:image" if in_para => {
                        let href = attr(&e, "xlink:href");
                        if !href.starts_with("Pictures/")
                            || href.contains("..")
                            || state.images >= MAX_FILE
                        {
                            return Err(Unsupported);
                        }
                        let data = member(
                            archive,
                            &href,
                            (MAX_FILE - state.images).min(8 * 1024 * 1024),
                        )?;
                        state.images += data.len();
                        let p = state.paras.last_mut().ok_or(Invalid)?;
                        if p.picture.is_some() {
                            return Err(Unsupported);
                        }
                        let mut picture = Picture::parse(Arc::from(data))?;
                        if let Some(width) = frame_width.take() {
                            Arc::make_mut(&mut picture).display_width = width.clamp(1, 12000);
                        }
                        Arc::make_mut(&mut picture).frame = frame.take().unwrap_or_default();
                        p.picture = Some(picture);
                        state.append("\u{fffc}", face)?;
                    }
                    _ => {}
                }
            }
            Event::End(e) => {
                depth = depth.checked_sub(1).ok_or(Invalid)?;
                match e.name().as_ref() {
                    b"style:style" => active_style = None,
                    b"style:header"
                    | b"style:footer"
                    | b"style:header-left"
                    | b"style:footer-left"
                    | b"style:header-first"
                    | b"style:footer-first" => {
                        running = None;
                        running_paragraph = false;
                    }
                    b"text:p" | b"text:h" if running_paragraph => running_paragraph = false,
                    b"text:a" | b"text:page-number" | b"text:print-date" if in_para => {
                        let (start, kind) = field.take().ok_or(Invalid)?;
                        if start < state.text.len() {
                            state.references.push(Reference {
                                base: start..state.text.len(),
                                kind,
                            })
                        }
                    }
                    b"text:page-number" => in_number = false,
                    b"draw:frame" => {
                        frame_width = None;
                        frame = None
                    }
                    b"office:text" => in_text = false,
                    _ if !in_text => {}
                    b"text:list" => {
                        lists.pop();
                    }
                    b"table:table" => table = 0,
                    b"text:p" | b"text:h" => {
                        in_para = false;
                        inline.clear();
                    }
                    b"text:span" if in_para => face = inline.pop().ok_or(Invalid)?,
                    b"text:ruby-text" if in_para => {
                        let base = ruby_start.take().ok_or(Invalid)?..state.text.len();
                        let reading = reading.take().ok_or(Invalid)?;
                        if state.ruby.len() >= 16_384 {
                            return Err(Problem::TooComplex);
                        }
                        state.ruby.push(Ruby {
                            base,
                            reading,
                            below,
                        });
                    }
                    b"text:ruby" if ruby_start.is_some() => return Err(Invalid),
                    _ => {}
                }
            }
            Event::Text(e) if running_paragraph && !in_number => {
                let line = state.running_line(running)?;
                line.push_str(&e.decode().map_err(|_| Invalid)?);
                if line.len() > 320 {
                    return Err(Problem::Running);
                }
            }
            Event::GeneralRef(e) if running_paragraph && !in_number => {
                let entity = format!("&{};", e.decode().map_err(|_| Invalid)?);
                let line = state.running_line(running)?;
                line.push_str(&quick_xml::escape::unescape(&entity).map_err(|_| Invalid)?);
                if line.len() > 320 {
                    return Err(Problem::Running);
                }
            }
            Event::Text(e) if in_para => {
                let s = e.decode().map_err(|_| Invalid)?;
                if let Some(v) = &mut reading {
                    v.push_str(&s)
                } else {
                    state.append(&s, face)?
                }
            }
            Event::CData(e) if in_para => {
                let s = e.decode().map_err(|_| Invalid)?;
                if let Some(v) = &mut reading {
                    v.push_str(&s)
                } else {
                    state.append(&s, face)?
                }
            }
            Event::GeneralRef(e) if in_para => {
                let name = e.decode().map_err(|_| Invalid)?;
                let entity = format!("&{name};");
                let s = quick_xml::escape::unescape(&entity).map_err(|_| Invalid)?;
                if let Some(v) = &mut reading {
                    v.push_str(&s)
                } else {
                    state.append(&s, face)?
                }
            }
            Event::DocType(_) => return Err(Unsupported),
            Event::Eof => break,
            _ => {}
        }
    }
    if depth != 0 || ruby_start.is_some() || reading.is_some() || field.is_some() {
        return Err(Invalid);
    }
    Ok(())
}
