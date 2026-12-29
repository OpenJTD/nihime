use std::collections::HashMap;

fn kana(c: char) -> char {
    if ('ァ'..='ヶ').contains(&c) {
        char::from_u32(c as u32 - 96).unwrap()
    } else {
        c
    }
}

// Build just the requested reading's bucket from the current document snapshot.
#[derive(Default)]
pub(crate) struct Bucket {
    pub words: Vec<String>,
    pub promote: bool,
}

impl Bucket {
    pub fn lookup<'a>(reading: &str, entries: impl Iterator<Item = (&'a str, &'a str)>) -> Self {
        if reading.is_empty() || !reading.chars().all(|c| matches!(c, 'ぁ'..='ゖ' | 'ー')) {
            return Self::default();
        }
        let mut counts = HashMap::new();
        for (y, w) in entries {
            if y.len() != reading.len()
                || !y.chars().map(kana).eq(reading.chars())
                || w.is_empty()
                || w.len() > 384
                || w == reading
                || w.chars().any(|c| {
                    c.is_control()
                        || matches!(
                            c,
                            '\u{ee00}'..='\u{eeff}' | '\u{fffc}' | '\u{2028}' | '\u{2029}'
                        )
                })
            {
                continue;
            }
            *counts.entry(w).or_insert(0usize) += 1;
        }
        let mut ranked: Vec<_> = counts.into_iter().collect();
        ranked.sort_unstable_by_key(|&(w, n)| (std::cmp::Reverse(n), w));
        // A repeated unambiguous mapping can win inside prose. Short stems
        // and competing readings are suggestions, never forced over context.
        let promote = ranked.len() == 1 && ranked[0].1 >= 2 && reading.chars().count() >= 2;
        Self {
            words: ranked
                .into_iter()
                .take(5)
                .map(|(w, _)| w.to_owned())
                .collect(),
            promote,
        }
    }

    pub fn merge(&self, candidates: &mut Vec<String>, isolated: bool) {
        let mut at = usize::from(!(self.promote || (isolated && self.words.len() == 1)))
            .min(candidates.len());
        for w in &self.words {
            if let Some(i) = candidates.iter().position(|s| s == w) {
                if i < at {
                    continue;
                }
                candidates[at..=i].rotate_right(1);
            } else {
                candidates.insert(at, w.clone());
            }
            at += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Composition, Profile, Reply};
    #[test]
    fn ambiguity_keeps_context_and_filters_duplicate_and_invalid_entries() {
        let entries = [
            ("ハシ", "箸"),
            ("はし", "箸"),
            ("はし", "橋"),
            ("はし", "\u{fffc}"),
            ("はし", "\n"),
            ("べつ", "端"),
        ];
        let bucket = Bucket::lookup("はし", entries.into_iter());
        assert_eq!(bucket.words, ["箸", "橋"]);
        let mut words = vec!["端".to_string(), "橋".to_string()];
        bucket.merge(&mut words, true);
        assert_eq!(words, ["端", "箸", "橋"]);
    }
    #[test]
    fn repeated_ruby_survives_neural_ranking_but_not_manual_selection_or_reset() {
        let mut s = Composition::default();
        s.table.insert("ki".into(), "き".into());
        s.table.insert("yo".into(), "よ".into());
        for c in "kiyo".chars() {
            s.push(c)
        }
        let id = s.request("前", "").id;
        let profile = Profile::default();
        s.apply_with_dictionary(
            id,
            Reply::Candidates(vec!["寄与".into()]),
            &profile,
            "前",
            "",
            [("キヨ", "清"), ("きよ", "清")].into_iter(),
        );
        s.apply_with_learning(id, Reply::Ranked("寄与".into()), &profile, "前", "");
        assert_eq!(s.selected(), "清");
        s.cycle(false);
        s.apply_with_learning(id, Reply::Ranked("清".into()), &profile, "前", "");
        assert_eq!(s.selected(), "寄与");
        let next = s.request("", "").id;
        s.apply_with_learning(
            next,
            Reply::Candidates(vec!["寄与".into()]),
            &profile,
            "",
            "",
        );
        assert!(!s.candidates.iter().any(|w| w == "清"));
    }
}
