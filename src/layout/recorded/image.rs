//! A single embedded picture and its surrounding glyphs share one line.
//! Moving the picture without its neighbouring caret stops breaks hit testing.
use super::*;
use serde_json::Value;

pub(crate) struct ImageLine {
    source: Book,
    frame: Rect,
    positions: Vec<f32>,
    top: f32,
    em: f32,
    face: Option<Family>,
}

impl ImageLine {
    pub(crate) fn read(core: &DocumentCore, book: &Book) -> Option<Self> {
        let [p] = &book.paragraphs[..] else {
            return None;
        };
        let pic = p.picture.as_ref()?;
        let mode = match pic.frame.placement {
            Placement::Inline => "inline",
            Placement::Wrap => "wrap",
            Placement::Front => "front",
            _ => return None,
        };
        if core.page_count() != 1
            || book.setup.vertical
            || book.setup.columns != 1
            || !book.ruby.is_empty()
            || !book.notes.is_empty()
            || !p.shapes.is_empty()
            || p.table != 0
            || p.list != List::None
            || book.cost() > 8 * 1024 * 1024
        {
            return None;
        }
        let tree = core.get_page_layer_tree(0).ok()?;
        if tree.len() > 8 * 1024 * 1024 {
            return None;
        }
        let tree: Value = serde_json::from_str(&tree).ok()?;
        // Picture::parse normalizes PNG data. The original model's
        // frame/payload identity survives that lossless re-encoding.
        let [frame]: [_; 1] = core.document().image_frame_candidates().try_into().ok()?;
        let id = (frame.image_index(), frame.payload_index());
        Self::from_ops(&tree["root"]["ops"], book, pic, mode, id)
    }

    fn from_ops(
        ops: &Value,
        book: &Book,
        pic: &Picture,
        mode: &str,
        id: (usize, usize),
    ) -> Option<Self> {
        let ops = ops.as_array()?;
        let mut images = ops.iter().filter(|op| op["type"] == "image");
        let image = images.next()?;
        if images.next().is_some()
            || image["source"] != "DocumentText+Frame+singleEmbeddingContents"
            || image["modeCandidate"] != mode
            || image["referenceBacked"] != false
            || image["diagnosticOnly"] == true
            || image["objectCandidateIndex"].as_u64()? != id.0 as u64
            || image["payloadIndex"].as_u64()? != id.1 as u64
        {
            return None;
        }
        let frame = Rect::read(image)?;
        let (w, h) = book.setup.dimensions();
        if frame.x < 0.
            || frame.y < 0.
            || frame.w < 1.
            || frame.h < 1.
            || frame.x + frame.w > w
            || frame.y + frame.h > h
            || (frame.w - pic.display_width as f32).abs() > 1.
            || (frame.h - frame.w * pic.height as f32 / pic.width as f32).abs() > 1.
        {
            return None;
        }
        let mut glyphs = ops.iter().filter(|op| op["type"] == "textRun").peekable();
        let first = *glyphs.peek()?;
        let em = source::number(&first["fontSize"])?;
        let top = source::number(&first["baseline"])? - em;
        if !(1.0..=128.).contains(&em) || top < 0. || top + em > h {
            return None;
        }
        let mut x = Rect::read(first)?.x;
        let mut positions = vec![];
        let mut unit = 0;
        let mut marker = false;
        for text in book.text.graphemes(true) {
            if text == "\u{fffc}" {
                if marker {
                    return None;
                }
                marker = true;
                if pic.frame.placement == Placement::Inline {
                    if (x - frame.x).abs() > 0.1 {
                        return None;
                    }
                    positions.push(frame.x);
                    x = frame.x + frame.w;
                } else {
                    positions.push(x)
                }
                continue;
            }
            let op = glyphs.next()?;
            let r = Rect::read(op)?;
            let span = &op["source"]["jtdUnitRange"];
            if op["projectionKind"] != "nativeImageTextCandidate"
                || op["text"] != text
                || op["diagnosticOnly"] == true
                || op["referenceBacked"] == true
                || op["baseline"] != first["baseline"]
                || op["fontSize"] != first["fontSize"]
                || op["fontFamily"] != first["fontFamily"]
                || op["isVertical"] != false
                || source::number(&op["rotation"])? != 0.
                || span["start"].as_u64()? < unit
                || span["end"].as_u64()? <= span["start"].as_u64()?
                || r.x < 0.
                || r.x < x - 0.1
                || r.w <= 0.
                || r.x + r.w > w
            {
                return None;
            }
            unit = span["end"].as_u64()?;
            positions.push(r.x);
            x = r.x + r.w;
        }
        if !marker || glyphs.next().is_some() {
            return None;
        }
        positions.push(x);
        Some(Self {
            source: book.clone(),
            frame,
            positions,
            top,
            em,
            face: source::face(first["fontFamily"].as_str()?),
        })
    }

    pub(crate) fn apply(&self, book: &Book, layout: &mut Layout) {
        let [page] = &mut layout.pages[..] else {
            return;
        };
        let ([image], [line]) = (&mut page.images[..], &mut page.lines[..]) else {
            return;
        };
        // The glyph advances are valid only for the imported text and
        // frame. Colour, header and footer edits do not affect them.
        if book.text != self.source.text
            || book.setup != self.source.setup
            || book.paragraphs != self.source.paragraphs
            || !book.ruby.is_empty()
            || !book.notes.is_empty()
            || !same_metrics(&self.source, book)
            || line.stops.len() != self.positions.len()
            || line.stops.iter().any(|stop| {
                let now = book.style(stop.byte);
                let old = self.source.style(stop.byte);
                now.family != old.family || now.script != old.script
            })
        {
            return;
        }
        (image.x, image.y, image.w, image.h) =
            (self.frame.x, self.frame.y, self.frame.w, self.frame.h);
        line.top = self.top;
        line.height = self.em;
        line.source_em = Some(self.em);
        line.source_face = self.face;
        for (stop, &x) in line.stops.iter_mut().zip(&self.positions) {
            stop.x = x;
        }
        layout.measured = true;
    }
}
