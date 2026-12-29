//! Local document state. Explicit ruby stays in the document.
use std::{io, ops::Range, sync::Arc};

type Pair = (Range<usize>, Arc<str>);
// Version 2 caches from editor-lab can carry extra rows keyed by byte offset.
// Preserve them across saves, without consulting them during conversion.
type ExtraRow = (usize, bool, u64, u64);
const LIMIT: usize = 4096;
#[derive(Default, Clone)]
pub struct DocumentDictionary {
    pairs: Arc<Vec<Pair>>,
    extra: Arc<Vec<ExtraRow>>,
}

fn valid(y: &str, w: &str) -> bool {
    !y.is_empty()
        && y.len() <= 384
        && y.chars().all(|c| matches!(c, 'ぁ'..='ゖ' | 'ー'))
        && !w.is_empty()
        && w.len() <= 384
        && !w.chars().any(char::is_control)
}

impl DocumentDictionary {
    pub fn is_empty(&self) -> bool {
        self.pairs.is_empty() && self.extra.is_empty()
    }

    pub fn record(&mut self, start: usize, reading: &str, word: &str) {
        if !valid(reading, word) {
            return;
        }
        let Some(end) = start.checked_add(word.len()) else {
            return;
        };
        let pairs = Arc::make_mut(&mut self.pairs);
        pairs.retain(|(r, _)| r.end <= start || r.start >= end);
        if pairs.len() >= LIMIT {
            pairs.remove(0);
        }
        pairs.push((start..end, Arc::from(reading)));
    }

    pub fn edited(&self, start: usize, end: usize, after: usize) -> Self {
        let keep = self.extra.partition_point(|row| row.0 <= start);
        Self {
            extra: if keep == self.extra.len() {
                self.extra.clone()
            } else {
                Arc::new(self.extra[..keep].to_vec())
            },
            pairs: Arc::new(
                self.pairs
                    .iter()
                    .filter_map(|(r, y)| {
                        if r.end <= start {
                            Some((r.clone(), y.clone()))
                        } else if r.start >= end {
                            Some((r.start - end + after..r.end - end + after, y.clone()))
                        } else {
                            None
                        }
                    })
                    .collect(),
            ),
        }
    }

    // Ruby spans are sorted and non-overlapping in both Book and the replay.
    pub fn entries<'a, T>(
        &'a self,
        text: &'a str,
        sel: Range<usize>,
        ruby: &'a [T],
        span: fn(&T) -> (Range<usize>, &str),
    ) -> impl Iterator<Item = (&'a str, &'a str)> + 'a {
        let outside = move |r: &Range<usize>| r.end <= sel.start || r.start >= sel.end;
        ruby.iter()
            .map(span)
            .filter(move |(r, _)| outside(r))
            .map(move |(r, y)| (y, &text[r]))
            .chain(
                self.pairs
                    .iter()
                    .filter(move |(r, _)| {
                        let i = ruby.partition_point(|v| span(v).0.end <= r.start);
                        outside(r) && ruby.get(i).is_none_or(|v| span(v).0.start >= r.end)
                    })
                    .map(move |(r, y)| (y.as_ref(), &text[r.clone()])),
            )
    }

    pub fn encode(&self, identity: &str, text: &str) -> io::Result<Vec<u8>> {
        let rows: Vec<_> = self
            .pairs
            .iter()
            .map(|(r, y)| (r.start, r.end, y.as_ref()))
            .collect();
        let stamp = fingerprint(text.as_bytes());
        if self.extra.is_empty() {
            return Ok(serde_json::to_vec(&(1u32, identity, stamp, rows))?);
        }
        Ok(serde_json::to_vec(&(
            2u32,
            identity,
            stamp,
            rows,
            self.extra.as_slice(),
        ))?)
    }

    pub fn decode(data: &[u8], identity: &str, text: &str) -> io::Result<Self> {
        let invalid = || io::Error::new(io::ErrorKind::InvalidData, "invalid document dictionary");
        if data.len() > 2_097_152 {
            return Err(invalid());
        }
        let mut fields: Vec<serde_json::Value> = serde_json::from_slice(data)?;
        if !matches!(
            (fields.first().and_then(|v| v.as_u64()), fields.len()),
            (Some(1), 4) | (Some(2), 5)
        ) || fields[1].as_str() != Some(identity)
            || fields[3].as_array().ok_or_else(invalid)?.len() > LIMIT
        {
            return Err(invalid());
        }
        if fields[2].as_u64().ok_or_else(invalid)? != fingerprint(text.as_bytes()) {
            return Ok(Self::default());
        }
        let rows: Vec<(usize, usize, String)> = serde_json::from_value(fields[3].take())?;
        let extra: Vec<ExtraRow> = if fields.len() == 5 {
            if fields[4].as_array().ok_or_else(invalid)?.len() > 256 {
                return Err(invalid());
            }
            serde_json::from_value(fields[4].take())?
        } else {
            Vec::new()
        };
        if extra
            .iter()
            .any(|r| r.0 == 0 || !text.is_char_boundary(r.0))
            || extra.windows(2).any(|w| w[0].0 >= w[1].0)
        {
            return Err(invalid());
        }
        let mut ranges = Vec::new();
        let mut pairs = Vec::new();
        for (start, end, y) in rows {
            let w = text.get(start..end).ok_or_else(invalid)?;
            if !valid(&y, w) {
                return Err(invalid());
            }
            ranges.push((start, end));
            pairs.push((start..end, Arc::from(y)));
        }
        ranges.sort_unstable();
        if ranges.windows(2).any(|w| w[0].1 > w[1].0) {
            return Err(invalid());
        }
        Ok(Self {
            pairs: Arc::new(pairs),
            extra: Arc::new(extra),
        })
    }
}

// Stable local cache key / stale text check, not a security boundary.
pub fn fingerprint(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_checks_document_and_span_integrity() {
        let mut d = DocumentDictionary::default();
        d.record(0, "きよ", "清");
        let data = d.encode("a", "清").unwrap();
        assert!(DocumentDictionary::decode(&data, "b", "清").is_err());
        assert!(
            DocumentDictionary::decode(&data, "a", "東")
                .unwrap()
                .is_empty()
        );
        let stamp = fingerprint("清".as_bytes());
        for rows in [
            serde_json::json!([[0, 1, "きよ"]]),
            serde_json::json!([[0, 3, "きよ"], [0, 3, "せい"]]),
            serde_json::json!([[0, 3, "invalid"]]),
        ] {
            let bad = serde_json::to_vec(&(1, "a", stamp, rows)).unwrap();
            assert!(DocumentDictionary::decode(&bad, "a", "清").is_err());
        }
    }

    #[test]
    fn document_cache_versions_and_extra_row_validation() {
        let text = "人を探す。手を出";
        let mut d = DocumentDictionary::default();
        d.record("人を".len(), "さが", "探");
        let legacy = d.encode("source", text).unwrap();
        assert!(legacy.starts_with(b"[1,"));
        let old = DocumentDictionary::decode(&legacy, "source", text).unwrap();
        assert_eq!(old.pairs.len(), 1);
        assert!(old.extra.is_empty());
        let stamp = fingerprint(text.as_bytes());
        let rows = [(6, 9, "さが")];
        let extra = [(9, false, 17_u64, 21_u64), (15, true, 33, 42)];
        let data = serde_json::to_vec(&(2, "source", stamp, rows, extra)).unwrap();
        let restored = DocumentDictionary::decode(&data, "source", text).unwrap();
        assert_eq!(restored.encode("source", text).unwrap(), data);
        assert_eq!(restored.edited(9, 12, 9).extra.as_slice(), &extra[..1]);
        assert_eq!(restored.pairs, d.pairs);
        assert!(DocumentDictionary::decode(&data, "copy", text).is_err());
        assert!(
            DocumentDictionary::decode(&data, "source", "書き直した")
                .unwrap()
                .is_empty()
        );
        for invalid in [
            vec![0],
            vec![1],
            vec![text.len() + 3],
            vec![3, 3],
            vec![6, 3],
        ] {
            let rows = invalid
                .iter()
                .map(|i| (*i, false, 17_u64, 21_u64))
                .collect::<Vec<_>>();
            let bad = serde_json::to_vec(&(2, "source", stamp, Vec::<usize>::new(), rows)).unwrap();
            assert!(DocumentDictionary::decode(&bad, "source", text).is_err());
        }
        let too_many: Vec<_> = (1..=257).map(|i| (i, false, 1, 1)).collect();
        let text = "a".repeat(257);
        let stamp = fingerprint(text.as_bytes());
        let bad = serde_json::to_vec(&(2, "source", stamp, Vec::<usize>::new(), too_many)).unwrap();
        assert!(DocumentDictionary::decode(&bad, "source", &text).is_err());
    }
}
