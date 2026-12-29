use crate::{Candidate, Source};
use std::cmp::Reverse;
#[path = "prefix.rs"]
mod prefix;

#[derive(Clone, Copy)]
struct Index(&'static [u8]);
static WUBI86: Index = Index(include_bytes!(concat!(env!("OUT_DIR"), "/wubi86.bin")));
static WUBI98: Index = Index(include_bytes!(concat!(env!("OUT_DIR"), "/wubi98.bin")));
static PINYIN: Index = Index(include_bytes!(concat!(env!("OUT_DIR"), "/pinyin.bin")));

impl Index {
    // See the MDUTF804 layout emitted by build.rs. Wubi codes fit in their
    // row, while pinyin codes can be longer and live in the UTF-8 pool.
    const HEADER: usize = 24;
    const ROW: usize = 12;
    const SHORTLIST: usize = 8 + 48 * 4;

    fn u32(self, pos: usize) -> usize {
        u32::from_le_bytes(self.0[pos..pos + 4].try_into().unwrap()) as usize
    }
    fn len(self) -> usize {
        self.u32(8)
    }
    fn code_bytes(self, i: usize) -> &'static [u8] {
        let entry = Self::HEADER + i * Self::ROW;
        let len = self.0[entry + 11] as usize;
        let start = if self.u32(12) == 0 {
            self.u32(20) + self.u32(entry)
        } else {
            entry
        };
        &self.0[start..start + len]
    }
    fn word_bytes(self, i: usize) -> &'static [u8] {
        let packed = self.u32(Self::HEADER + i * Self::ROW + 4);
        let start = self.u32(20) + (packed & 0xff_ffff);
        &self.0[start..start + (packed >> 24)]
    }
    fn code(self, i: usize) -> &'static str {
        std::str::from_utf8(self.code_bytes(i)).expect("invalid compiled code")
    }
    fn word(self, i: usize) -> &'static str {
        std::str::from_utf8(self.word_bytes(i)).expect("invalid compiled word")
    }
    fn weight(self, i: usize) -> u64 {
        (self.u32(Self::HEADER + i * Self::ROW + 8) & 0xff_ffff) as u64
    }
    fn by_word(self, index: usize) -> usize {
        self.u32(Self::HEADER + self.len() * Self::ROW + index * 4)
    }
    fn prefix_range(self, key: &str) -> Option<(usize, usize)> {
        let slot = prefix::slot(key.as_bytes())?;
        let offset = self.u32(20) - self.u32(16) - prefix::BYTES + slot * 4;
        Some((self.u32(offset), self.u32(offset + 4)))
    }
    fn lower(self, key: &str, reverse: bool) -> usize {
        let (mut l, mut r) = (0, if reverse { self.u32(12) } else { self.len() });
        if !reverse && let Some((first, end)) = self.prefix_range(key) {
            if key.len() <= 2 {
                return first;
            }
            (l, r) = (first, end);
        } else if reverse
            && r > 0
            && let Some(ch @ '\u{3400}'..='\u{9fff}') = key.chars().next()
        {
            let start = Self::HEADER + self.len() * Self::ROW + r * 4;
            let offset = start + (ch as usize - 0x3400) * 4;
            l = self.u32(offset);
            if key.len() == ch.len_utf8() {
                return l;
            }
            r = self.u32(offset + 4);
        }
        while l < r {
            let mid = l + (r - l) / 2;
            let word = if reverse {
                self.word_bytes(self.by_word(mid))
            } else {
                self.code_bytes(mid)
            };
            if word < key.as_bytes() {
                l = mid + 1
            } else {
                r = mid
            }
        }
        l
    }
    fn matching(self, key: &str) -> impl Iterator<Item = usize> {
        (self.lower(key, false)..self.len())
            .take_while(move |&i| self.code_bytes(i).starts_with(key.as_bytes()))
    }
    fn shortlist(self, key: &str) -> Option<impl Iterator<Item = usize>> {
        let mut prefix = [0; 8];
        prefix.get_mut(..key.len())?.copy_from_slice(key.as_bytes());
        let end = self.u32(20);
        let lists = &self.0[end - self.u32(16)..end];
        let lists = lists.as_chunks::<{ Self::SHORTLIST }>().0;
        let at = lists.binary_search_by(|row| row[..8].cmp(&prefix)).ok()?;
        let rows = lists[at][8..].as_chunks::<4>().0;
        Some(rows.iter().map(|&b| u32::from_le_bytes(b) as usize))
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
            if idx.word_bytes(i) == text.as_bytes() {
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
        // The compiler has already deduplicated (code, word) pairs. Only
        // compare against candidates supplied by earlier sources.
        let prior = out.len();
        for i in idx.lower(key, false)..idx.len() {
            if idx.code_bytes(i) != key.as_bytes() {
                break;
            }
            let word = idx.word(i);
            if out[..prior].iter().any(|c| c.text == word) {
                continue;
            }
            let (hint, src) = if py {
                (self.reverse(word), Source::Pinyin)
            } else {
                (idx.code(i), Source::Wubi)
            };
            out.push(Candidate::from_table(word, hint, src));
        }
    }
    pub(crate) fn complete(self, key: &str, py: bool, out: &mut Vec<Candidate>) {
        if key.is_empty() || (!py && key.len() >= 4) || out.len() >= 30 {
            return;
        }
        let idx = self.index(py);
        if let Some(rows) = idx.shortlist(key) {
            self.append_completions(py, rows, out);
            return;
        }
        // Keep only the best 48 matches. Equal ranks retain upstream order.
        let mut best: Vec<(u64, usize)> = Vec::new();
        for i in idx.matching(key) {
            let code = idx.code_bytes(i);
            if code.len() == key.len() {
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
        self.append_completions(py, best.into_iter().map(|(_, i)| i), out);
    }
    fn append_completions(
        self,
        py: bool,
        rows: impl Iterator<Item = usize>,
        out: &mut Vec<Candidate>,
    ) {
        let idx = self.index(py);
        for i in rows {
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
            out.push(Candidate::from_table(word, hint, Source::Completion));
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
        // Inline, zero-padded codes let us test all specified letters at
        // once. Keep the length check because z must match a real letter.
        let mut bytes = [0; 4];
        bytes[..key.len()].copy_from_slice(key.as_bytes());
        let expected = u32::from_le_bytes(bytes);
        let mask = u32::from_le_bytes(bytes.map(|b| if b == b'z' { 0 } else { 255 }));
        let prefix_mask = (1u32 << (8 * prefix.len())) - 1;
        let start = idx.lower(prefix, false);
        let rows =
            &idx.0[Index::HEADER + start * Index::ROW..Index::HEADER + idx.len() * Index::ROW];
        let prior = out.len();
        let mut seen = std::collections::HashSet::new();
        for (offset, row) in rows.as_chunks::<{ Index::ROW }>().0.iter().enumerate() {
            let different = u32::from_le_bytes(row[..4].try_into().unwrap()) ^ expected;
            if different & prefix_mask != 0 || out.len() >= 300 {
                break;
            }
            if different & mask != 0 || row[11] as usize != key.len() {
                continue;
            }
            let i = start + offset;
            let word = idx.word(i);
            if seen.insert(word) && !out[..prior].iter().any(|c| c.text == word) {
                out.push(Candidate::from_table(word, idx.code(i), Source::Wildcard))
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
                out.push(Candidate::from_table(word, idx.code(i), Source::Prediction))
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
    fn dictionary_rows_borrow_immutable_table_bytes() {
        for table in [Table::Jidian86, Table::Wubi98] {
            for (key, pinyin) in [("khlg", false), ("yi", true)] {
                let idx = table.index(pinyin);
                let mut rows = Vec::new();
                table.exact(key, pinyin, &mut rows);
                assert!(!rows.is_empty());
                let first = idx.lower(key, false);
                for (i, c) in rows.iter().enumerate() {
                    assert_eq!(c.text.as_ptr(), idx.word(first + i).as_ptr());
                    let hint = if pinyin {
                        table.reverse(&c.text)
                    } else {
                        idx.code(first + i)
                    };
                    if !hint.is_empty() {
                        assert_eq!(c.hint.as_ptr(), hint.as_ptr());
                    }
                }
            }
        }
    }

    #[test]
    fn forward_ranges_cover_all_short_codes_and_bound_longer_ones() {
        for idx in [WUBI86, WUBI98, PINYIN] {
            let mut at = 0;
            for first in b'a'..=b'z' {
                for second in b'`'..=b'z' {
                    let mut key = String::from(first as char);
                    if second > b'`' {
                        key.push(second as char);
                    }
                    let (start, end) = idx.prefix_range(&key).unwrap();
                    assert_eq!(start, at);
                    assert_eq!(start, idx.lower(&key, false));
                    while at < idx.len()
                        && idx.code_bytes(at).starts_with(key.as_bytes())
                        && (key.len() > 1 || idx.code_bytes(at).len() == 1)
                    {
                        let code = idx.code(at);
                        if at == 0 || code != idx.code(at - 1) {
                            assert_eq!(idx.lower(code, false), at);
                        }
                        at += 1;
                    }
                    assert_eq!(end, at);
                }
            }
            assert_eq!(at, idx.len());
            for other in ["", "a!", "Z", "时间"] {
                assert_eq!(idx.prefix_range(other), None);
            }
        }
    }

    #[test]
    fn all_tables_sorted_and_indexed() {
        for idx in [WUBI86, WUBI98, PINYIN] {
            assert_eq!(&idx.0[..8], b"MDUTF804");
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
                    if i == 0 || idx.word(idx.by_word(i - 1)) != word {
                        assert_eq!(idx.lower(word, true), i, "{word:?}");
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

    #[test]
    fn every_shortlist_matches_a_stable_full_sort() {
        for idx in [WUBI86, WUBI98, PINYIN] {
            let shape = idx.u32(12) > 0;
            let end = idx.u32(20);
            let lists = &idx.0[end - idx.u32(16)..end];
            assert!(!lists.is_empty());
            for list in lists.as_chunks::<{ Index::SHORTLIST }>().0 {
                let key = std::str::from_utf8(&list[..8])
                    .unwrap()
                    .trim_end_matches('\0');
                let mut expected: Vec<_> =
                    idx.matching(key).filter(|&i| idx.code(i) != key).collect();
                expected.sort_by_key(|&i| {
                    (
                        if shape { idx.code(i).len() } else { 0 },
                        Reverse(idx.weight(i)),
                    )
                });
                expected.truncate(48);
                let actual: Vec<_> = idx.shortlist(key).unwrap().collect();
                assert_eq!(actual, expected, "{key:?}");
            }
        }
    }

    #[test]
    fn wildcard_masks_match_letter_by_letter() {
        for table in [Table::Jidian86, Table::Wubi98] {
            let idx = table.index(false);
            for key in ["wz", "wzz", "wzzz", "wzvb", "khzg", "kzzg", "wqvz", "azaz"] {
                let mut expected = Vec::new();
                for i in idx.matching(key.split_once('z').unwrap().0) {
                    let code = idx.code(i);
                    if code.len() == key.len()
                        && key
                            .bytes()
                            .zip(code.bytes())
                            .all(|(k, v)| k == b'z' || k == v)
                        && !expected.iter().any(|c: &Candidate| c.text == idx.word(i))
                    {
                        expected.push(Candidate::new(idx.word(i), code, Source::Wildcard));
                    }
                    if expected.len() == 300 {
                        break;
                    }
                }
                let mut actual = Vec::new();
                table.wildcard(key, &mut actual);
                assert_eq!(actual, expected, "{key:?}");
            }
        }
    }
}
