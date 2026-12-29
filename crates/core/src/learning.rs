use crate::{Candidate, Engine, Source, Stage, valid_code, valid_entry};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Learning {
    pub action: char,
    pub code: String,
    pub word: String,
}
impl Learning {
    pub fn new(action: char, code: &str, word: &str) -> Self {
        Self {
            action,
            code: code.into(),
            word: word.into(),
        }
    }
    pub fn parse(line: &str) -> Option<Self> {
        let mut parts = line.splitn(3, '\t');
        let (action, code, word) = (crate::one(parts.next()?)?, parts.next()?, parts.next()?);
        (matches!(action, 'P' | 'A' | 'H') && valid_entry(code, word))
            .then(|| Self::new(action, code, word))
    }
    pub fn line(&self) -> String {
        format!("{}\t{}\t{}", self.action, self.code, self.word)
    }
    pub fn parse_all(s: &str) -> Option<Vec<Self>> {
        let mut rows = Vec::new();
        for line in s.trim_start_matches('\u{feff}').lines() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if rows.len() >= 2048 {
                return None;
            }
            rows.push(Self::parse(line)?);
        }
        Some(rows)
    }
    pub fn apply(&self, entries: &mut Vec<Self>) {
        entries.retain(|r| {
            !(r.code == self.code && (r.word == self.word || self.action == 'P' && r.action == 'P'))
        });
        if self.action != 'R' {
            entries.insert(0, self.clone())
        }
        entries.truncate(2048)
    }
}
// Preserve recency order for Learning::apply and eviction. Index persisted
// rows by their first two letters. Rebuilding the links after a promotion
// is linear, and does not require sorting or copying strings.
#[derive(Clone, Default)]
pub(super) struct History {
    entries: Vec<Learning>,
    heads: Vec<usize>,
    next: Vec<usize>,
}
impl History {
    const END: usize = usize::MAX;
    fn bucket(code: &str) -> Option<usize> {
        valid_code(code).then(|| {
            let bytes = code.as_bytes();
            let first = usize::from(bytes[0] - b'a');
            let second = bytes.get(1).map_or(0, |&b| usize::from(b - b'a') + 1);
            first * 26 + second
        })
    }
    fn reindex(&mut self) {
        self.heads.clear();
        if self.entries.is_empty() {
            return;
        }
        self.heads.resize(25 * 26, Self::END);
        self.next.resize(self.entries.len(), Self::END);
        for (i, row) in self.entries.iter().enumerate().rev() {
            if let Some(slot) = Self::bucket(&row.code) {
                self.next[i] = std::mem::replace(&mut self.heads[slot], i);
            }
        }
    }
    fn matching<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a Learning> {
        let first = Self::bucket(key)
            .and_then(|slot| self.heads.get(slot))
            .copied();
        std::iter::successors(first, |&i| self.next.get(i).copied())
            .take_while(|&i| i != Self::END)
            .map(|i| &self.entries[i])
            .filter(move |row| row.code == key)
    }
}
fn ideographs(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| ('\u{3400}'..='\u{9fff}').contains(&c))
}
fn common(s: &str) -> bool {
    !s.is_empty()
        && s.chars().all(|c| {
            if c < '\u{3400}' {
                return true;
            }
            let mut buf = [0; 4];
            let (data, _, lost) = encoding_rs::GBK.encode(c.encode_utf8(&mut buf));
            !lost && data.len() == 2 && (0xb0..=0xf7).contains(&data[0]) && data[1] >= 0xa1
        })
}
fn tail(text: &str, n: usize) -> &str {
    let Some((idx, _)) = text.char_indices().rev().nth(n.saturating_sub(1)) else {
        return text;
    };
    &text[idx..]
}
impl Engine {
    /// Reuse an already indexed history without retaining any typed text.
    pub fn share_learning(&mut self, source: &Self) {
        if self.options.table == source.options.table
            && !Arc::ptr_eq(&self.learned, &source.learned)
        {
            self.learned = source.learned.clone();
        }
    }
    pub fn set_learned(&mut self, entries: Vec<Learning>) {
        let mut history = History {
            entries,
            ..History::default()
        };
        history.reindex();
        self.learned = Arc::new(history);
    }
    pub fn take_changes(&mut self) -> Vec<Learning> {
        std::mem::take(&mut self.changes)
    }
    pub(crate) fn record(&mut self, change: Learning, persist: bool) {
        if !valid_entry(&change.code, &change.word) {
            return;
        }
        if persist {
            if self.learned.entries.first() == Some(&change) {
                return;
            }
            let data = Arc::make_mut(&mut self.learned);
            change.apply(&mut data.entries);
            data.reindex();
            if self.changes.len() < 64 {
                self.changes.push(change);
            }
        } else if self.interim.first() != Some(&change) {
            change.apply(Arc::make_mut(&mut self.interim));
        }
    }
    pub(super) fn has_rank_changes(&self, code: &str) -> bool {
        self.options.mode != 2
            && valid_code(code)
            && (self.interim.iter().any(|r| r.code == code)
                || (!self.learned.entries.is_empty()
                    && self.learned.matching(code).next().is_some()))
    }
    pub(crate) fn filter(&mut self) {
        let o = &self.options;
        let rare = self.stage == Stage::Rare;
        let single = o.single_only || (o.phrase_full && !self.pinyin() && self.code.len() < 4);
        let items = Arc::make_mut(&mut self.candidates);
        if valid_code(&self.code) && o.mode != 2 {
            for row in self
                .interim
                .iter()
                .filter(|r| r.code == self.code)
                .chain(self.learned.matching(&self.code))
            {
                let pos = items.iter().position(|c| c.text == row.word);
                match row.action {
                    'H' if !rare => {
                        if let Some(i) = pos {
                            items.remove(i);
                        }
                    }
                    'P' => {
                        if let Some(i) = pos {
                            items[..=i].rotate_right(1)
                        } else {
                            items.insert(0, Candidate::new(&row.word, &self.code, Source::Learned))
                        }
                    }
                    'A' if pos.is_none() => {
                        let before = items
                            .iter()
                            .position(|c| c.source == Source::Completion)
                            .unwrap_or(items.len());
                        items.insert(
                            before,
                            Candidate::new(&row.word, &self.code, Source::Learned),
                        );
                    }
                    _ => (),
                }
            }
        }
        if !rare && (single || o.common_only) {
            items.retain(|c| {
                c.source == Source::Time
                    || ((!single || c.text.chars().count() == 1)
                        && (!o.common_only || c.source == Source::User || common(&c.text)))
            });
        }
        if o.traditional {
            for c in items.iter_mut().filter(|c| c.source != Source::Repeat) {
                c.text = (self.services.traditional)(&c.text).into();
            }
        }
    }
    fn missed(&mut self, id: String, code: &str, word: &str) {
        let counts = Arc::make_mut(&mut self.misses);
        if counts.len() > 1024 {
            counts.clear()
        }
        let n = counts.entry(id).or_default();
        *n = n.saturating_add(1);
        if *n >= self.options.hide_count {
            self.record(Learning::new('H', code, word), false)
        }
    }
    pub(crate) fn learn(&mut self, c: &Candidate) {
        let o = self.options.clone();
        if matches!(c.source, Source::Symbol | Source::Time | Source::Literal) {
            self.recent.clear();
            return;
        }
        let single = c.text.chars().count() == 1;
        if c.is_word() && valid_code(&self.code) && !o.traditional {
            let rank = o.auto_rank && !single && self.candidates.len() > 1;
            if rank || (c.source == Source::Learned && o.auto_phrase == 2) {
                self.record(
                    Learning::new(if rank { 'P' } else { 'A' }, &self.code, &c.text),
                    true,
                );
            }
            if o.smart_hide && self.candidates.len() > 1 {
                let code = self.code.clone();
                for i in 0..self.candidates.len() {
                    let entry = &self.candidates[i];
                    if !entry.is_word() || entry.source == Source::User {
                        continue;
                    }
                    let key = format!("{code}\t{}", entry.text);
                    if entry.text == c.text {
                        Arc::make_mut(&mut self.misses).remove(&key);
                    } else {
                        self.missed(key, &code, &entry.text.clone())
                    }
                }
            }
        }
        if !ideographs(&c.text) {
            self.recent.clear();
            return;
        }
        self.recent.push_str(&c.text);
        self.recent = tail(&self.recent, 16).into();
        if (o.auto_phrase != 0 || o.smart_hide) && single && !o.traditional {
            for n in 2..=self.recent.chars().count().min(4) {
                let word = tail(&self.recent, n).to_owned();
                let known = self.table.reverse(&word);
                if known.is_empty() && o.auto_phrase != 0 {
                    self.record(Learning::new('A', &self.table.encode(&word), &word), false)
                }
                if !known.is_empty() && o.smart_hide {
                    self.missed(word.clone(), known, &word)
                }
            }
        }
    }
    pub(crate) fn predict(&mut self, text: &str) {
        if self.once || self.options.single_only || !ideographs(text) {
            return;
        }
        if self.options.phrase_hint && text.chars().count() == 1 {
            for n in (2..=self.recent.chars().count().min(6)).rev() {
                let word = tail(&self.recent, n);
                let key = self.table.reverse(word);
                if !key.is_empty() {
                    self.stage = Stage::Lookup;
                    self.code = key.into();
                    Arc::make_mut(&mut self.candidates).push(Candidate::new(
                        word,
                        key,
                        Source::Prediction,
                    ));
                    return;
                }
            }
        }
        if !self.options.predict {
            return;
        }
        self.table
            .predict(text, Arc::make_mut(&mut self.candidates));
        if self.candidates.is_empty() && text.chars().count() > 1 {
            self.table
                .predict(tail(text, 1), Arc::make_mut(&mut self.candidates));
        }
        if !self.candidates.is_empty() {
            self.stage = Stage::Prediction;
            self.code = "+".into();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persisted_index_keeps_recency_order_and_copy_on_write() {
        let mut entries: Vec<_> = (0..2048)
            .map(|i| {
                Learning::new(
                    'A',
                    ["a", "khlg", "b", "kh", "khl", "khla"][i % 6],
                    &format!("item-{i}"),
                )
            })
            .collect();
        let mut engine = Engine::default();
        engine.set_learned(entries.clone());
        let before = engine.clone();
        for change in [
            Learning::new('P', "khlg", "item-4"),
            Learning::new('P', "khlg", "new"),
            Learning::new('H', "a", "item-9"),
            Learning::new('A', "c", "added"),
        ] {
            change.apply(&mut entries);
            engine.record(change, true);
            assert_eq!(engine.learned.entries, entries);
            for key in ["a", "b", "c", "kh", "khl", "khla", "khlg", "xy"] {
                assert!(
                    engine
                        .learned
                        .matching(key)
                        .eq(entries.iter().filter(|row| row.code == key))
                );
            }
        }
        assert_eq!(before.learned.entries[0].word, "item-0");
        assert_eq!(
            before.learned.matching("khlg").next().unwrap().word,
            "item-1"
        );
    }
}
