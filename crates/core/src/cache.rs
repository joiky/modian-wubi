//! A small cache of immutable dictionary results. Each configuration has its
//! own cache, shared with transactional edit snapshots. No selected position,
//! committed text, user phrase, learned rank or time suggestion is retained.
use crate::{Candidate, Engine, Source, Stage};
use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex},
};

const MAX_KEYS: usize = 128;
const MAX_ROWS: usize = 4096;
const MAX_BYTES: usize = 512 * 1024;
type List = Arc<Vec<Candidate>>;

#[derive(Default)]
pub(super) struct Index {
    entries: HashMap<u64, (List, usize)>,
    order: VecDeque<u64>,
    rows: usize,
    bytes: usize,
}
pub(super) type Cache = Arc<Mutex<Index>>;

impl Index {
    fn add(&mut self, key: u64, items: &List) {
        if items.is_empty() || items.len() > MAX_ROWS || self.entries.contains_key(&key) {
            return;
        }
        let mut bytes = items.capacity() * size_of::<Candidate>();
        for c in items.iter() {
            if !matches!(
                c.source,
                Source::Wubi | Source::Pinyin | Source::Completion | Source::Wildcard
            ) {
                return;
            }
            for value in [&c.text, &c.hint] {
                if let std::borrow::Cow::Owned(s) = value {
                    bytes += s.capacity();
                }
            }
        }
        if bytes > MAX_BYTES {
            return;
        }
        while self.order.len() >= MAX_KEYS
            || self.rows + items.len() > MAX_ROWS
            || self.bytes + bytes > MAX_BYTES
        {
            let Some(old) = self.order.pop_front() else {
                return;
            };
            if let Some((list, cost)) = self.entries.remove(&old) {
                self.rows -= list.len();
                self.bytes -= cost;
            }
        }
        self.rows += items.len();
        self.bytes += bytes;
        self.order.push_back(key);
        self.entries.insert(key, (items.clone(), bytes));
    }
}

impl Engine {
    fn cache_key(&self) -> Option<u64> {
        let code = self.code.as_str();
        if self.stage != Stage::Normal
            || code.is_empty()
            || code.len() > 8
            || code == "z"
            || !code.bytes().all(|c| c.is_ascii_lowercase())
            || (self.options.clock_words
                && matches!(code, "year" | "date" | "week" | "time" | "now"))
            || self.has_rank_changes(code)
        {
            return None;
        }
        let mut bytes = [0; 8];
        bytes[..code.len()].copy_from_slice(code.as_bytes());
        Some(u64::from_le_bytes(bytes))
    }

    pub(super) fn refresh(&mut self) {
        self.selected = 0;
        let key = self.cache_key();
        if let Some(k) = key
            && let Ok(cache) = self.cache.try_lock()
            && let Some((items, _)) = cache.entries.get(&k)
        {
            self.candidates = items.clone();
            return;
        }
        self.lookup_uncached();
        if let Some(k) = key
            && let Ok(mut cache) = self.cache.try_lock()
        {
            cache.add(k, &self.candidates);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn eviction_is_bounded_and_held_pages_are_valid() {
        let mut index = Index::default();
        let held = Arc::new(vec![Candidate::new("中国", "khlg", Source::Wubi); 120]);
        for i in 0..1000 {
            index.add(i, &held);
            assert!(
                index.entries.len() <= MAX_KEYS
                    && index.bytes <= MAX_BYTES
                    && index.rows <= MAX_ROWS
            );
        }
        assert!(!index.entries.contains_key(&0));
        assert!(index.entries.contains_key(&999));
        assert_eq!(held[0].text, "中国");
        let mut small = Index::default();
        for i in 0..200 {
            small.add(i, &Arc::new(vec![held[0].clone()]));
        }
        assert_eq!(small.order.len(), MAX_KEYS);
        small.add(
            999,
            &Arc::new(vec![Candidate::new("我的词", "aa", Source::User)]),
        );
        assert!(!small.entries.contains_key(&999));
    }
    use crate::{Clock, Key, Learning, Options, Services};

    fn lookup(e: &mut Engine, key: &str) -> Arc<Vec<Candidate>> {
        e.cancel();
        for c in key.chars() {
            e.feed(c.into());
        }
        e.candidate_snapshot()
    }

    #[test]
    fn reuse_results_without_reusing_state_or_stale_ranks() {
        let mut e = Engine::default();
        let first = lookup(&mut e, "khlg");
        e.feed(Key::Next);
        let mut other = e.clone();
        let again = lookup(&mut other, "khlg");
        assert!(Arc::ptr_eq(&first, &again));
        assert_eq!(other.selected(), 0);
        assert_eq!(e.selected(), 1);
        e.set_learned(vec![Learning::new('P', "khlg", "跨国")]);
        assert_eq!(lookup(&mut e, "khlg")[0].text, "跨国");
        assert_eq!(lookup(&mut other, "khlg")[0].text, "中国");
        e.set_learned(Vec::new());
        assert_eq!(lookup(&mut e, "khlg")[0].text, "中国");
        let o = Options {
            user: vec![("khlg".into(), "自选词".into())],
            ..Options::default()
        };
        e.configure(o);
        assert_eq!(lookup(&mut e, "khlg")[0].text, "自选词");
        assert_eq!(lookup(&mut other, "khlg")[0].text, "中国");
    }

    #[test]
    fn contention_falls_back_to_the_same_results_across_modes() {
        for table in [0, 1] {
            for mode in 0..3 {
                let mut e = Engine::new(
                    Options {
                        table,
                        mode,
                        auto_rank: true,
                        smart_hide: true,
                        user: vec![("abcd".into(), "自选词".into())],
                        ..Options::default()
                    },
                    Services::default(),
                );
                let mut reference = Engine::new(e.options().clone(), Services::default());
                // Force the non-blocking path to recompute every page.
                let cache = reference.cache.clone();
                let _held = cache.lock().unwrap();
                let mut state = 43u32;
                let keys = b"abcdefghijklmnopqrstuvwxyzz 1234,.=-;	";
                for round in 0..48 {
                    if round % 8 == 0 {
                        let history = if round % 16 == 0 {
                            vec![Learning::new('H', "khlg", "中国")]
                        } else {
                            vec![]
                        };
                        e.set_learned(history.clone());
                        reference.set_learned(history);
                    }
                    for ch in b"khlg2wqvb z nihao xyzabcd "
                        .iter()
                        .copied()
                        .chain((0..24).map(|_| {
                            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                            keys[(state as usize) % keys.len()]
                        }))
                    {
                        let key = Key::from(char::from(ch));
                        assert_eq!(e.feed(key), reference.feed(key));
                        assert_eq!(e.stage(), reference.stage());
                        assert_eq!(e.code(), reference.code());
                        assert_eq!(e.selected(), reference.selected());
                        assert_eq!(e.list(), reference.list());
                        assert_eq!(e.take_changes(), reference.take_changes());
                    }
                }
            }
        }
    }

    #[test]
    fn cache_never_freezes_the_clock_or_repeat() {
        use std::sync::atomic::{AtomicU16, Ordering};
        static NOW: AtomicU16 = AtomicU16::new(10);
        let mut e = Engine::new(
            Options::default(),
            Services {
                clock: || {
                    Some(Clock {
                        year: 2026,
                        month: 1,
                        day: NOW.fetch_add(1, Ordering::Relaxed),
                        hour: 17,
                        minute: 2,
                        second: 45,
                        weekday: 3,
                    })
                },
                ..Default::default()
            },
        );
        assert_ne!(lookup(&mut e, "date"), lookup(&mut e, "date"));
        for word in ["khlg", "wqvb"] {
            let items = lookup(&mut e, word);
            e.feed(Key::Choose(0));
            assert_eq!(lookup(&mut e, "z")[0].text, items[0].text);
        }
    }
}
