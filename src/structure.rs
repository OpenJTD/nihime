mod merge;
use crate::{
    book::{Book, Break, CellRule, Frame, Para, Picture, Placement, Style},
    draft::Draft,
    locale::{Problem, Result},
};
use std::{ops::Range, sync::Arc};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TableEdit {
    SelectCell,
    MergeDown,
    Split,
    Rules(CellRule),
    ToggleBoundary,
    Next,
    Previous,
    AddRow,
    AddColumn,
    DeleteRow,
    DeleteColumn,
    DeleteTable,
}

#[derive(Debug, Clone)]
pub struct Cell {
    pub rows: Range<usize>,
    pub row: usize,
    pub col: usize,
    pub columns: usize,
    pub text: Range<usize>,
}

pub fn cells(line: &str, first: usize) -> Vec<Range<usize>> {
    let mut start = first;
    line.split('\t')
        .map(|s| {
            let r = start..start + s.len();
            start = r.end + 1;
            r
        })
        .collect()
}

impl Book {
    pub fn row_text(&self, row: usize) -> Range<usize> {
        let i = self.line_start(row);
        i..i + self.text[i..].split('\n').next().unwrap_or("").len()
    }
    pub fn table_at(&self, row: usize, column: usize) -> Option<Cell> {
        let id = self.paragraphs.get(row)?.table;
        if id == 0 {
            return None;
        }
        let mut start = row;
        while start > 0 && self.paragraphs[start - 1].table == id {
            start -= 1;
        }
        let mut end = row + 1;
        while end < self.paragraphs.len() && self.paragraphs[end].table == id {
            end += 1;
        }
        let current = self.row_text(row);
        let ranges = cells(&self.text[current.clone()], current.start);
        let index = ranges
            .iter()
            .position(|r| r.end >= current.start + column)
            .unwrap_or(ranges.len() - 1);
        let section = &self.text[self.line_start(start)..self.row_text(end - 1).end];
        let columns = section
            .split('\n')
            .map(|s| s.matches('\t').count() + 1)
            .max()
            .unwrap_or(1);
        let (row, index, text) = if let Some((owner, m)) = self.merge_at(row, index) {
            let range = self.row_text(owner);
            let owner_cells = cells(&self.text[range.clone()], range.start);
            (owner, m.col, owner_cells.get(m.col)?.clone())
        } else {
            (row, index, ranges[index].clone())
        };
        Some(Cell {
            rows: start..end,
            row,
            col: index,
            columns,
            text,
        })
    }
}

impl Draft {
    pub fn cell(&self) -> Option<Cell> {
        let p = self.cursor().position;
        self.book().table_at(p.line, p.column)
    }
    pub fn can_edit_columns(&self) -> bool {
        self.cell().is_some_and(|cell| {
            self.book().paragraphs[cell.rows]
                .iter()
                .all(|row| row.merges.iter().all(|span| span.cols == 1))
        })
    }
    fn block(&self, content: &str) -> Result<(Book, usize, usize)> {
        if self.cell().is_some() {
            return Err(Problem::Table);
        }
        let mut b = self.book().clone();
        let r = self.selection();
        let prefix = if r.start == 0 || b.text.as_bytes()[r.start - 1] == b'\n' {
            ""
        } else {
            "\n"
        };
        let next = format!("{prefix}{content}\n");
        let start = r.start + prefix.len();
        b.replace(r, &next, Style::default())?;
        Ok((b, start, start + content.len() + 1))
    }
    pub fn insert_table(&mut self, rows: usize, cols: usize) -> Result<()> {
        if !(1..=100).contains(&rows) || !(1..=20).contains(&cols) {
            return Err(Problem::Table);
        }
        let row = "\t".repeat(cols - 1);
        let body = vec![row; rows].join("\n");
        let (mut book, start, _) = self.block(&body)?;
        let first = book.row_at(start);
        let table = book.paragraphs.iter().map(|p| p.table).max().unwrap_or(0) + 1;
        for p in &mut book.paragraphs[first..first + rows] {
            *p = Para {
                table,
                ..Para::default()
            };
        }
        self.apply(book, start, start)
    }
    pub fn insert_inline_picture(&mut self, mut picture: Arc<Picture>) -> Result<()> {
        if self.cell().is_some() {
            return Err(Problem::Image);
        }
        let sel = self.selection();
        let start = sel.start;
        let mut book = self.book().clone();
        book.replace(sel, "\u{fffc}", self.style())?;
        let row = book.row_at(start);
        if book.paragraphs[row].picture.is_some() {
            return Err(Problem::Image);
        }
        Arc::make_mut(&mut picture).frame = Frame {
            placement: Placement::Inline,
            ..Default::default()
        };
        book.paragraphs[row].picture = Some(picture);
        self.apply(book, start, start + '\u{fffc}'.len_utf8())
    }
    pub fn position_picture(&mut self, frame: Frame) -> Result<()> {
        self.selected_image().ok_or(Problem::Select)?;
        let mut b = self.book().clone();
        let p = &mut b.paragraphs[self.cursor().position.line];
        Arc::make_mut(p.picture.as_mut().ok_or(Problem::Image)?).frame = frame;
        self.apply(b, self.anchor(), self.focus())
    }
    pub fn insert_picture(&mut self, picture: Arc<Picture>) -> Result<()> {
        let (mut b, at, next) = self.block("\u{fffc}")?;
        let row = b.row_at(at);
        b.paragraphs[row] = Para {
            picture: Some(picture),
            ..Para::default()
        };
        self.apply(b, next, next)
    }
    pub fn selected_image(&self) -> Option<&Picture> {
        if self.selected() != "\u{fffc}" {
            return None;
        }
        self.book().paragraphs[self.cursor().position.line]
            .picture
            .as_deref()
    }
    pub fn resize_picture(&mut self, step: i8) -> Result<()> {
        let image = self.selected_image().ok_or(Problem::Select)?;
        let mut b = self.book().clone();
        let para = &mut b.paragraphs[self.cursor().position.line];
        let width = image.paper_size(b.setup, para.indent).0;
        let scaled = if step == 0 {
            image.width
        } else {
            (width * 1.2f32.powi(i32::from(step)))
                .round()
                .clamp(1., 12000.) as u32
        };
        let pic = Arc::make_mut(para.picture.as_mut().ok_or(Problem::Image)?);
        pic.display_width = scaled;
        self.apply(b, self.anchor(), self.focus())
    }
    pub fn insert_page_break(&mut self) -> Result<()> {
        if self.cell().is_some() {
            return Err(Problem::Table);
        }
        let mut b = self.book().clone();
        let r = self.selection();
        let at = r.start + 1;
        b.replace(r, "\n", self.style())?;
        let n = b.row_at(at);
        b.paragraphs[n].before = Break::Page;
        b.paragraphs[n].paper = None;
        self.apply(b, at, at)
    }
    pub fn edit_table(&mut self, op: TableEdit) -> Result<()> {
        let c = self.cell().ok_or(Problem::Table)?;
        let mut b = self.book().clone();
        let mut target = c.row;
        let mut col = c.col;
        let mut select = false;
        let table = b.paragraphs[c.row].table;
        let add_row = |b: &mut Book, after: usize| -> Result<()> {
            if c.rows.len() >= 100 {
                return Err(Problem::Table);
            }
            for i in c.rows.start..=after {
                for m in &mut b.paragraphs[i].merges {
                    if i + m.rows > after + 1 {
                        m.rows += 1;
                    }
                }
            }
            let at = b.row_text(after).end;
            b.replace(
                at..at,
                &format!("\n{}", "\t".repeat(c.columns - 1)),
                self.style(),
            )?;
            b.paragraphs[after + 1].table = table;
            b.paragraphs[after + 1].merges.clear();
            Ok(())
        };
        use TableEdit::*;
        match op {
            MergeDown | Split => {
                let selection = b.change_spans(&c, op)?;
                return self.apply(b, selection.start, selection.end);
            }
            Rules(rule) => {
                for row in c.rows {
                    b.paragraphs[row].rules = vec![rule; c.columns];
                }
                return self.apply(b, self.anchor(), self.focus());
            }
            ToggleBoundary => {
                if c.row + 1 >= c.rows.end {
                    return Err(Problem::Table);
                }
                for row in c.rows {
                    if b.paragraphs[row].rules.len() != c.columns {
                        b.paragraphs[row]
                            .rules
                            .resize(c.columns, CellRule::default())
                    }
                }
                let hide = b.paragraphs[c.row].rules[col].edges & 4 != 0;
                for (row, mask) in [(c.row, 4), (c.row + 1, 1)] {
                    let edge = &mut b.paragraphs[row].rules[col].edges;
                    if hide { *edge &= !mask } else { *edge |= mask }
                }
                return self.apply(b, self.anchor(), self.focus());
            }
            SelectCell => {
                self.select(c.text.start, c.text.end);
                return Ok(());
            }
            Next => {
                select = true;
                loop {
                    col += 1;
                    if col == c.columns {
                        target += 1;
                        col = 0;
                    }
                    if target == c.rows.end {
                        add_row(&mut b, c.rows.end - 1)?;
                        break;
                    }
                    if !b.covered(target, col) {
                        break;
                    }
                }
            }
            Previous => {
                select = true;
                while col != 0 || target != c.rows.start {
                    if col > 0 {
                        col -= 1;
                    } else {
                        target -= 1;
                        col = c.columns - 1;
                    }
                    if !b.covered(target, col) {
                        break;
                    }
                }
            }
            AddRow => {
                add_row(&mut b, c.row)?;
                target += 1;
            }
            AddColumn | DeleteColumn if op == AddColumn || c.columns > 1 => {
                if !self.can_edit_columns() || (op == AddColumn && c.columns == 20) {
                    return Err(Problem::Table);
                }
                for row in c.rows.clone().rev() {
                    let line = b.row_text(row);
                    let parts = cells(&b.text[line.clone()], line.start);
                    let Some(cell) = parts.get(col) else {
                        continue;
                    };
                    let p = &mut b.paragraphs[row];
                    p.merges.retain_mut(|m| {
                        if op == DeleteColumn && m.col == col {
                            return false;
                        }
                        if m.col > col {
                            if op == AddColumn {
                                m.col += 1;
                            } else {
                                m.col -= 1;
                            }
                        }
                        true
                    });
                    if !p.cell_alignments.is_empty() {
                        let mut a = (0..parts.len()).map(|k| p.alignment(k)).collect::<Vec<_>>();
                        if op == AddColumn {
                            a.insert(col + 1, a[col])
                        } else {
                            a.remove(col);
                        }
                        p.set_alignments(a);
                    }
                    let rules = &mut p.rules;
                    if let Some(rule) = rules.get(col).copied() {
                        if op == AddColumn {
                            rules.insert(col + 1, rule)
                        } else {
                            rules.remove(col);
                        }
                    }
                    if op == AddColumn {
                        b.replace(cell.end..cell.end, "\t", self.style())?;
                    } else if col + 1 < parts.len() {
                        b.replace(cell.start..cell.end + 1, "", Style::default())?;
                    } else if col > 0 {
                        b.replace(cell.start - 1..cell.end, "", Style::default())?;
                    }
                }
                col = if op == AddColumn {
                    col + 1
                } else {
                    col.min(c.columns - 2)
                };
            }
            DeleteRow | DeleteColumn | DeleteTable => {
                let remove = if op == DeleteRow {
                    for i in c.rows.start..c.row {
                        b.paragraphs[i].merges.retain_mut(|m| {
                            if i + m.rows > c.row {
                                m.rows -= 1;
                            }
                            m.cols + m.rows > 2
                        });
                    }
                    c.row..c.row + 1
                } else {
                    c.rows.clone()
                };
                let a = b.line_start(remove.start);
                let z = b.line_start(remove.end);
                let last = remove.end == b.paragraphs.len();
                b.replace(a..z, "", Style::default())?;
                if last {
                    b.paragraphs[remove.start] = Para::default();
                }
                if op != DeleteRow || c.rows.len() == 1 {
                    return self.apply(b, a, a);
                }
                target = c.row.min(c.rows.end - 2);
            }
            AddColumn => unreachable!(),
        }
        if let Some((owner, m)) = b.merge_at(target, col) {
            target = owner;
            col = m.col;
        }
        let range = b.row_text(target);
        let parts = cells(&b.text[range.clone()], range.start);
        let sel = parts.get(col).cloned().unwrap_or(range.end..range.end);
        self.apply(b, sel.start, if select { sel.end } else { sel.start })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn table_operations_keep_surrounding_text_and_undo() {
        let mut d = Draft::new("앞뒤");
        d.select(3, 3);
        d.insert_table(2, 2).unwrap();
        d.replace("東京").unwrap();
        d.edit_table(TableEdit::Next).unwrap();
        d.replace("서울").unwrap();
        d.edit_table(TableEdit::AddColumn).unwrap();
        d.replace("Busan").unwrap();
        assert_eq!(d.text(), "앞\n東京\t서울\tBusan\n\t\t\n뒤");
        d.edit_table(TableEdit::DeleteColumn).unwrap();
        assert_eq!(d.text(), "앞\n東京\t서울\n\t\n뒤");
        d.edit_table(TableEdit::AddRow).unwrap();
        assert_eq!(d.cell().unwrap().rows.len(), 3);
        d.edit_table(TableEdit::DeleteRow).unwrap();
        d.edit_table(TableEdit::DeleteTable).unwrap();
        assert_eq!(d.text(), "앞\n뒤");
        assert!(d.undo());
        assert_eq!(d.cell().unwrap().columns, 2);
    }
    #[test]
    fn cell_alignments_survive_column_edits_and_odt() {
        use crate::{
            book::{Align, Format},
            odt,
        };
        let mut d = Draft::new("");
        d.insert_table(2, 2).unwrap();
        d.replace("左").unwrap();
        d.format(Format::AlignCenter).unwrap();
        assert_eq!(d.book().paragraphs[0].alignment(1), Align::Left);
        d.edit_table(TableEdit::AddColumn).unwrap();
        assert_eq!(d.book().paragraphs[0].alignment(1), Align::Center);
        assert_eq!(d.book().paragraphs[0].alignment(2), Align::Left);
        d.format(Format::AlignRight).unwrap();
        d.replace("右").unwrap();
        let copy = odt::decode(&odt::encode(d.book()).unwrap()).unwrap();
        assert_eq!(copy.paragraphs, d.book().paragraphs);
        assert_eq!(copy.paragraphs[0].alignment(1), Align::Right);
        assert_eq!(copy.paragraphs[1].alignment(1), Align::Left);
        d.edit_table(TableEdit::DeleteColumn).unwrap();
        assert_eq!(d.book().paragraphs[0].alignment(0), Align::Center);
        assert_eq!(d.book().paragraphs[0].alignment(1), Align::Left);
        assert!(d.undo());
        assert_eq!(d.book().paragraphs[0].alignment(1), Align::Right);
    }
    #[test]
    fn explicit_breaks_survive_text_changes() {
        let mut d = Draft::new("a\nb");
        d.select(1, 1);
        d.insert_page_break().unwrap();
        d.replace("文").unwrap();
        assert_eq!(d.book().paragraphs[1].before, Break::Page);
        d.undo();
        d.undo();
        assert_eq!(d.text(), "a\nb");
    }
}
