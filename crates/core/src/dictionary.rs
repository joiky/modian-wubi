use crate::{Candidate, Source};
use std::cmp::Reverse;

#[derive(Clone, Copy)]
struct Index(&'static [u8]);
static WUBI86: Index = Index(include_bytes!(concat!(env!("OUT_DIR"), "/wubi86.bin")));
static WUBI98: Index = Index(include_bytes!(concat!(env!("OUT_DIR"), "/wubi98.bin")));
static PINYIN: Index = Index(include_bytes!(concat!(env!("OUT_DIR"), "/pinyin.bin")));

impl Index {
    fn u32(self, pos: usize) -> usize {
        u32::from_le_bytes(self.0[pos..pos + 4].try_into().unwrap()) as usize
    }
    fn len(self) -> usize {
        self.u32(8)
    }
    fn part(self, i: usize, which: usize) -> &'static str {
        let entry = 16 + i * 16;
        let size_pos = entry + 8 + which * 2;
        let len = u16::from_le_bytes([self.0[size_pos], self.0[size_pos + 1]]) as usize;
        let start = 16 + self.len() * 16 + self.u32(12) * 4 + self.u32(entry + which * 4);
        std::str::from_utf8(&self.0[start..start + len]).expect("invalid compiled table")
    }
    fn code(self, i: usize) -> &'static str {
        self.part(i, 0)
    }
    fn word(self, i: usize) -> &'static str {
        self.part(i, 1)
    }
    fn weight(self, i: usize) -> u64 {
        self.u32(16 + i * 16 + 12) as u64
    }
    fn by_word(self, index: usize) -> usize {
        self.u32(16 + self.len() * 16 + index * 4)
    }
    fn lower(self, key: &str, reverse: bool) -> usize {
        let (mut l, mut r) = (0, if reverse { self.u32(12) } else { self.len() });
        while l < r {
            let mid = l + (r - l) / 2;
            let word = if reverse {
                self.word(self.by_word(mid))
            } else {
                self.code(mid)
            };
            if word < key { l = mid + 1 } else { r = mid }
        }
        l
    }
    fn matching(self, key: &str) -> impl Iterator<Item = usize> {
        (self.lower(key, false)..self.len()).take_while(move |&i| self.code(i).starts_with(key))
    }
}

#[derive(Clone, Copy, Default)]
pub enum Table {
    #[default]
    Jidian86,
    Wubi98,
}
impl Table {
    pub fn new(table: usize) -> Self {
        if table == 1 {
            Self::Wubi98
        } else {
            Self::Jidian86
        }
    }
    fn index(self, pinyin: bool) -> Index {
        if pinyin {
            PINYIN
        } else {
            match self {
                Self::Jidian86 => WUBI86,
                Self::Wubi98 => WUBI98,
            }
        }
    }
    pub fn size(self) -> usize {
        self.index(false).len()
    }
    pub fn pinyin_size(self) -> usize {
        PINYIN.len()
    }
    pub fn reverse(self, text: &str) -> &'static str {
        let idx = self.index(false);
        let at = idx.lower(text, true);
        if at < idx.len() {
            let i = idx.by_word(at);
            if idx.word(i) == text {
                return idx.code(i);
            }
        }
        ""
    }
    pub fn encode(self, text: &str) -> String {
        let count = text.chars().count();
        if count <= 1 {
            return self.reverse(text).to_owned();
        }
        let mut code = String::with_capacity(4);
        for (i, ch) in text.chars().enumerate() {
            if i >= 3 && i + 1 < count {
                continue;
            }
            let required = if count == 2 || (count == 3 && i == 2) {
                2
            } else {
                1
            };
            let full = self.reverse(ch.encode_utf8(&mut [0; 4]));
            let Some(prefix) = full.get(..required) else {
                return String::new();
            };
            code.push_str(prefix)
        }
        code
    }
    pub fn has_prefix(self, key: &str, py: bool) -> bool {
        !key.is_empty() && self.index(py).matching(key).next().is_some()
    }
    pub fn exact(self, key: &str, py: bool, out: &mut Vec<Candidate>) {
        if key.is_empty() {
            return;
        }
        let idx = self.index(py);
        for i in idx.matching(key) {
            if idx.code(i) != key {
                break;
            }
            let word = idx.word(i);
            if out.iter().any(|c| c.text == word) {
                continue;
            }
            let (hint, src) = if py {
                (self.reverse(word), Source::Pinyin)
            } else {
                (key, Source::Wubi)
            };
            out.push(Candidate::new(word, hint, src));
        }
    }
    pub(crate) fn complete(self, key: &str, py: bool, out: &mut Vec<Candidate>) {
        if key.is_empty() || (!py && key.len() >= 4) || out.len() >= 30 {
            return;
        }
        let idx = self.index(py);
        // Keep only the best 48 matches. Equal ranks retain upstream order.
        let mut best: Vec<(u64, usize)> = Vec::with_capacity(48);
        for i in idx.matching(key) {
            let code = idx.code(i);
            if code == key {
                continue;
            }
            let score = idx.weight(i) + if py { 0 } else { (5 - code.len() as u64) << 32 };
            if best.len() == 48 && score <= best[47].0 {
                continue;
            }
            let at = best.partition_point(|&(s, _)| s >= score);
            if best.len() == 48 {
                best.pop();
            }
            best.insert(at, (score, i));
        }
        for (_, i) in best {
            let word = idx.word(i);
            if out.iter().any(|c| c.text == word) {
                continue;
            }
            let rev = if py { self.reverse(word) } else { "" };
            // The 98 scheme has a separate shape table. Only display a
            // verified 98 reverse code, never a pinyin fallback as a shape.
            let hint = if !py || (rev.is_empty() && matches!(self, Self::Jidian86)) {
                idx.code(i)
            } else {
                rev
            };
            out.push(Candidate::new(word, hint, Source::Completion));
            if out.len() >= 30 {
                break;
            }
        }
    }
    pub(crate) fn wildcard(self, key: &str, out: &mut Vec<Candidate>) {
        let Some((prefix, _)) = key.split_once('z') else {
            return;
        };
        if prefix.is_empty() || !(2..=4).contains(&key.len()) {
            return;
        }
        let idx = self.index(false);
        for i in idx.matching(prefix) {
            if out.len() >= 300 {
                break;
            }
            let code = idx.code(i);
            if code.len() != key.len()
                || !key
                    .bytes()
                    .zip(code.bytes())
                    .all(|(k, v)| k == b'z' || k == v)
            {
                continue;
            }
            let word = idx.word(i);
            if !out.iter().any(|c| c.text == word) {
                out.push(Candidate::new(word, code, Source::Wildcard))
            }
        }
    }
    pub(crate) fn predict(self, prefix: &str, out: &mut Vec<Candidate>) {
        if prefix.is_empty() {
            return;
        }
        let idx = self.index(false);
        let mut words = Vec::new();
        for n in idx.lower(prefix, true)..idx.len() {
            let i = idx.by_word(n);
            let word = idx.word(i);
            if !word.starts_with(prefix) {
                break;
            }
            if word.len() > prefix.len() {
                words.push(i)
            }
            if words.len() >= 1024 {
                break;
            }
        }
        words.sort_by_key(|&i| Reverse(idx.weight(i)));
        for i in words {
            let word = &idx.word(i)[prefix.len()..];
            if !out.iter().any(|c| c.text == word) {
                out.push(Candidate::new(word, idx.code(i), Source::Prediction))
            }
            if out.len() >= 36 {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_tables_sorted_and_indexed() {
        for idx in [WUBI86, WUBI98, PINYIN] {
            assert_eq!(&idx.0[..8], b"MDUTF802");
            for i in 0..idx.len() {
                assert!(!idx.code(i).is_empty() && !idx.word(i).is_empty());
                if i > 0 {
                    assert!(idx.code(i - 1) <= idx.code(i));
                }
                if idx.u32(12) > 0 {
                    let word = idx.word(idx.by_word(i));
                    if i > 0 {
                        assert!(idx.word(idx.by_word(i - 1)) <= word);
                    }
                }
            }
            eprintln!("{} pairs", idx.len());
        }
        assert_eq!(Table::Jidian86.reverse("你"), "wqiy");
        assert_eq!(Table::Jidian86.encode("墨点"), "lfhk");
        assert_eq!(Table::Jidian86.reverse("极点"), "sehk");
        assert_eq!(Table::Wubi98.reverse("极点"), "sbhk");
    }
}
