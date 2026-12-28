use super::*;
use crate::book::{CellMerge, Run};

impl Book {
    /// Structural tabs, row boundaries and picture anchors have no printable
    /// glyph. Keep their style independent of adjacent text and selections.
    pub(crate) fn normalize_structural_styles(&mut self) {
        if !self
            .paragraphs
            .iter()
            .any(|p| p.table != 0 || p.picture.is_some())
        {
            return;
        }
        let mut ids = 0;
        let mut prior = 0;
        let mut start = 0;
        let mut separators = Vec::new();
        let mut covered_until = [0; 20];
        for (i, (p, line)) in self
            .paragraphs
            .iter_mut()
            .zip(self.text.split('\n'))
            .enumerate()
        {
            let id = p.table;
            if id != 0 {
                if prior != id {
                    ids += 1;
                }
                p.table = ids;
                let cols = line.matches('\t').count() + 1;
                if cols <= 20 {
                    for m in &p.merges {
                        covered_until[m.col..m.col + m.cols].fill(i + m.rows);
                    }
                    if p.align != crate::book::Align::Left || !p.cell_alignments.is_empty() {
                        let align = (0..cols)
                            .map(|j| {
                                if covered_until[j] > i && !p.merges.iter().any(|m| m.col == j) {
                                    crate::book::Align::Left
                                } else {
                                    p.alignment(j)
                                }
                            })
                            .collect();
                        p.set_alignments(align);
                    }
                }
                separators.extend(
                    line.match_indices(['\t', '\u{2028}'])
                        .map(|(at, ch)| (start + at, ch.len())),
                );
                if start + line.len() < self.text.len() {
                    separators.push((start + line.len(), 1));
                }
            } else if p.picture.is_some() {
                separators.extend(
                    line.match_indices('\u{fffc}')
                        .map(|(at, ch)| (start + at, ch.len())),
                );
            }
            start += line.len() + 1;
            prior = id;
        }
        if self.runs.len() == 1 && self.runs[0].style == Style::default() {
            return;
        }
        let mut fresh: Vec<Run> = Vec::new();
        let mut original = self.runs.iter().copied().peekable();
        let mut separators = separators.into_iter().peekable();
        while let Some((at, len)) = separators.next() {
            while let Some(run) = original.next_if(|r| r.at < at) {
                fresh.push(run);
            }
            let after = at + len;
            original.next_if(|r| r.at == at);
            fresh.push(Run {
                at,
                style: Style::default(),
            });
            if after < self.text.len()
                && separators.peek().is_none_or(|(next, _)| *next != after)
                && original.peek().is_none_or(|r| r.at > after)
            {
                fresh.push(Run {
                    at: after,
                    style: self.style(after),
                });
            }
        }
        fresh.extend(original);
        fresh.dedup_by(|a, b| a.style == b.style);
        self.runs = fresh;
    }

    pub fn merge_at(&self, row: usize, col: usize) -> Option<(usize, CellMerge)> {
        let id = self.paragraphs.get(row)?.table;
        if id == 0 {
            return None;
        }
        for i in (row.saturating_sub(99)..=row).rev() {
            let p = &self.paragraphs[i];
            if p.table != id {
                break;
            }
            if let Some(m) = p
                .merges
                .iter()
                .find(|m| row - i < m.rows && col >= m.col && col - m.col < m.cols)
            {
                return Some((i, *m));
            }
        }
        None
    }

    pub fn covered(&self, row: usize, col: usize) -> bool {
        self.merge_at(row, col)
            .is_some_and(|(r, m)| r != row || m.col != col)
    }

    pub(crate) fn validate_merges(&self) -> Result<()> {
        if !self.paragraphs.iter().any(|p| !p.merges.is_empty()) {
            return Ok(());
        }
        let mut occupied = [0; 20];
        let mut table = 0;
        for (row, (p, line)) in self
            .paragraphs
            .iter()
            .zip(self.text.split('\n'))
            .enumerate()
        {
            if p.table != table && occupied.iter().any(|end| *end > row) {
                return Err(Problem::Table);
            }
            table = p.table;
            if table == 0 {
                if !p.merges.is_empty() {
                    return Err(Problem::Table);
                }
                continue;
            }
            let width = line.split('\t').count();
            if width > 20 || occupied[width..].iter().any(|end| *end > row) {
                return Err(Problem::Table);
            }
            let mut owner = [false; 20];
            let mut previous = 0;
            for &m in &p.merges {
                if m.cols == 0
                    || m.rows == 0
                    || m.cols > 20
                    || m.rows > 100
                    || m.cols + m.rows < 3
                    || m.col < previous
                    || m.col >= width
                    || m.cols > width - m.col
                    || m.rows > self.paragraphs.len() - row
                    || occupied[m.col..m.col + m.cols].iter().any(|end| *end > row)
                {
                    return Err(Problem::Table);
                }
                occupied[m.col..m.col + m.cols].fill(row + m.rows);
                owner[m.col] = true;
                previous = m.col + m.cols;
            }
            for (col, value) in line.split('\t').enumerate() {
                if occupied[col] > row && !owner[col] && !value.is_empty() {
                    return Err(Problem::Table);
                }
            }
        }
        Ok(())
    }
    fn merge_region(&self, c: &Cell, op: TableEdit) -> Option<CellMerge> {
        let current = self.merge_at(c.row, c.col).map_or(
            CellMerge {
                col: c.col,
                cols: 1,
                rows: 1,
            },
            |(_, m)| m,
        );
        // An imported horizontal span is preserved but cannot be expanded
        // or split with the vertical cell commands.
        if current.cols != 1 {
            return None;
        }
        match op {
            TableEdit::Split if current.rows > 1 => Some(current),
            TableEdit::MergeDown => {
                let next = c.row + current.rows;
                if next >= c.rows.end {
                    return None;
                }
                let extra = match self.merge_at(next, c.col) {
                    None => 1,
                    Some((row, span)) if row == next && span.cols == 1 => span.rows,
                    _ => return None,
                };
                Some(CellMerge {
                    rows: current.rows + extra,
                    ..current
                })
            }
            _ => None,
        }
    }

    pub(super) fn change_spans(&mut self, c: &Cell, op: TableEdit) -> Result<Range<usize>> {
        let region = self.merge_region(c, op).ok_or(Problem::Table)?;
        let mut parts = Vec::new();
        for row in c.row..c.row + region.rows {
            let range = self.row_text(row);
            let col = cells(&self.text[range.clone()], range.start);
            parts.push(col.get(c.col).ok_or(Problem::Table)?.clone());
            self.paragraphs[row].merges.retain(|m| m.col != c.col);
        }
        if op == TableEdit::Split {
            return Ok(c.text.clone());
        }
        let mut end = c.text.end;
        // Move runs and annotations together. No structural delimiters move,
        // and undo retains each cell's original text and metadata.
        let mut extra = 0;
        for src in parts.into_iter().skip(1).filter(|r| !r.is_empty()) {
            let src = src.start + extra..src.end + extra;
            let mut joined = self.text[src.clone()].to_owned();
            if end > c.text.start {
                joined.insert(0, ' ');
                extra += 1;
            }
            let dst = end + joined.len() - src.len();
            let style = self.style(src.start);
            let inner = self
                .runs
                .iter()
                .filter(|r| r.at > src.start && r.at < src.end)
                .map(|r| Run {
                    at: dst + r.at - src.start,
                    style: r.style,
                })
                .collect::<Vec<_>>();
            macro_rules! annotations {
                ($field:ident) => {{
                    let mut moved = Vec::new();
                    for item in &self.$field {
                        if item.base.start < src.end && item.base.end > src.start {
                            if item.base.start < src.start || item.base.end > src.end {
                                return Err(Problem::Table);
                            }
                            let mut copy = item.clone();
                            copy.base =
                                dst + item.base.start - src.start..dst + item.base.end - src.start;
                            moved.push(copy);
                        }
                    }
                    moved
                }};
            }
            let ruby = annotations!(ruby);
            let notes = annotations!(notes);
            let refs = annotations!(references);
            self.replace(src, "", Style::default())?;
            self.replace(end..end, &joined, style)?;
            self.ruby.extend(ruby);
            self.notes.extend(notes);
            self.references.extend(refs);
            self.runs.extend(inner);
            self.runs.sort_by_key(|r| r.at);
            self.runs.dedup_by(|a, b| a.style == b.style);
            end += joined.len();
        }
        self.ruby.sort_by_key(|a| a.base.start);
        self.notes.sort_by_key(|a| a.base.start);
        self.references.sort_by_key(|a| a.base.start);
        self.paragraphs[c.row].merges.push(region);
        self.paragraphs[c.row].merges.sort_by_key(|m| m.col);
        Ok(c.text.start..end)
    }
}

impl Draft {
    pub fn can_merge(&self, op: TableEdit) -> bool {
        self.cell()
            .and_then(|c| self.book().merge_region(&c, op))
            .is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::{Draft, TableEdit::*};
    use crate::{book::Format, layout::Layout, odt};

    fn example() -> Draft {
        let mut d = Draft::new("");
        d.insert_table(2, 3).unwrap();
        for (i, s) in ["A", "東京", "C", "서울", "5", "6"].into_iter().enumerate() {
            if i != 0 {
                d.edit_table(Next).unwrap();
            }
            d.replace(s).unwrap();
        }
        d.select(2, 8);
        d.format(Format::Bold).unwrap();
        d.set_reading("とうきょう").unwrap();
        d.select(0, 0);
        d
    }

    #[test]
    fn merge_geometry_readings_and_navigation_survive_odt() {
        let mut d = example();
        d.select(2, 2);
        d.edit_table(MergeDown).unwrap();
        assert_eq!(d.text(), "A\t東京 5\tC\n서울\t\t6\n");
        assert!(d.book().style(2).bold);
        assert!(!d.book().style(9).bold);
        assert_eq!(d.book().ruby[0].base, 2..8);
        let layout = Layout::new(d.book()).unwrap();
        let grid = &layout.pages[0].grid;
        assert_eq!(grid.len(), 5);
        assert_eq!(grid[0].w, grid[1].w);
        assert_eq!(grid[1].h, grid[0].h + grid[3].h);
        let copy = odt::decode(&odt::encode(d.book()).unwrap()).unwrap();
        assert_eq!(copy.text, d.text());
        assert_eq!(copy.paragraphs, d.book().paragraphs);
        assert_eq!(copy.ruby, d.book().ruby);
        d.edit_table(Next).unwrap();
        assert_eq!(d.selected(), "C");
        d.edit_table(Next).unwrap();
        assert_eq!(d.selected(), "서울");
        d.edit_table(Next).unwrap();
        assert_eq!(d.selected(), "6");
        d.edit_table(Previous).unwrap();
        d.edit_table(Previous).unwrap();
        d.edit_table(Previous).unwrap();
        assert_eq!(d.cell().unwrap().col, 1);
        d.edit_table(Split).unwrap();
        assert_eq!(Layout::new(d.book()).unwrap().pages[0].grid.len(), 6);
        d.undo();
        assert!(d.can_merge(Split));
        d.undo();
        assert_eq!(d.book(), example().book());
    }

    #[test]
    fn row_insertion_extends_only_the_vertical_span() {
        let mut d = example();
        d.edit_table(MergeDown).unwrap();
        d.edit_table(AddRow).unwrap();
        let (_, m) = d.book().merge_at(2, 0).unwrap();
        assert_eq!((m.cols, m.rows), (1, 3));
        d.edit_table(AddColumn).unwrap();
        let (_, m) = d.book().merge_at(2, 0).unwrap();
        assert_eq!((m.cols, m.rows), (1, 3));
        d.edit_table(DeleteTable).unwrap();
        assert!(d.cell().is_none());
    }

    #[test]
    fn imported_horizontal_span_is_preserved_without_span_editing() {
        let mut b = crate::book::Book::new("A\t\nC\tD\n");
        b.paragraphs[0].table = 1;
        b.paragraphs[1].table = 1;
        b.paragraphs[0].merges.push(crate::book::CellMerge {
            col: 0,
            cols: 2,
            rows: 1,
        });
        b.validate().unwrap();
        let loaded = odt::decode(&odt::encode(&b).unwrap()).unwrap();
        assert_eq!(loaded.paragraphs[0].merges, b.paragraphs[0].merges);
        let mut d = Draft::from_book(loaded.clone());
        d.select(0, 0);
        for op in [MergeDown, Split, AddColumn, DeleteColumn] {
            assert!(d.edit_table(op).is_err());
            assert_eq!(d.book(), &loaded);
        }
    }
}
