//! Shared by the editor, clipboard and JTD writer. A complete imported
//! document can retain properties that a new document cannot generate.
use super::{Book, Problem};

/// First property a fresh JTD cannot encode. Existing source data may be
/// preserved by source edits even when it cannot be created here.
pub fn unsupported_creation(book: &Book) -> Option<Problem> {
    use crate::book::{Align, Break, Combine, List, Para, StoredField};
    if book.notes.len() > 1
        || book
            .notes
            .first()
            .is_some_and(|n| book.text.get(n.base.clone()) != Some("*1"))
    {
        return Some(Problem::JtdNote);
    }
    if book.setup.columns != 1 {
        return Some(Problem::JtdSection);
    }
    for (i, run) in book.runs.iter().enumerate() {
        let s = run.style;
        if s.emphasis
            || s.strike
            || s.fill.is_some()
            || s.tracking != 0
            || s.combine == Combine::Lines
        {
            return Some(Problem::JtdDecoration);
        }
        if s.combine == Combine::Letters {
            let end = book.runs.get(i + 1).map_or(book.text.len(), |r| r.at);
            if !book.setup.vertical
                || book.text.get(run.at..end).is_none_or(|v| {
                    v.is_empty() || v.len() % 2 != 0 || !v.bytes().all(|c| c.is_ascii_digit())
                })
            {
                return Some(Problem::JtdDigits);
            }
        }
    }
    if book
        .references
        .iter()
        .any(|r| r.kind == StoredField::PrintDate)
    {
        return Some(Problem::JtdObject);
    }
    let mut table = 0;
    let mut pen = None;
    for p in &book.paragraphs {
        if p.before == Break::Column || p.paper.is_some() {
            return Some(Problem::JtdSection);
        }
        if !p.shapes.is_empty() {
            return Some(Problem::JtdObject);
        }
        if p.list != List::None
            || std::iter::once(&p.align)
                .chain(&p.cell_alignments)
                .any(|a| matches!(a, Align::Justify | Align::Distribute))
        {
            return Some(Problem::JtdParagraph);
        }
        if p.table != 0 {
            if table != p.table {
                pen = None;
            }
            if p.row_height != 0
                || p.leading != Para::default().leading
                || p.indent != 0
                || p.first != 0
                || p.after != 0
                || p.merges.iter().any(|m| m.cols != 1)
            {
                return Some(Problem::JtdTable);
            }
            for rule in &p.rules {
                let current = (rule.weight, rule.dashed, rule.color);
                if !matches!((rule.weight, rule.dashed), (21, _) | (65, false))
                    || pen.is_some_and(|v| v != current)
                {
                    return Some(Problem::JtdTable);
                }
                pen = Some(current);
            }
        }
        table = p.table;
    }
    None
}
