//! The input state machine. This crate has no OS handles, file access,
//! background workers, event loop, or platform-specific text representation.
#![forbid(unsafe_code)]
pub mod appearance;
mod cache;
mod commands;
pub use commands::Command;
mod dictionary;
mod input;
mod learning;
mod numbers;
pub mod panel;
mod profile;
mod special;

pub use dictionary::Table;
pub use input::{is_input_digit, standard_mark, wide_char};
pub use learning::Learning;
pub use numbers::{Clock, format_number};
pub use profile::*;
use std::{borrow::Cow, collections::BTreeMap, sync::Arc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Wubi,
    Pinyin,
    User,
    Completion,
    Repeat,
    Wildcard,
    Literal,
    Symbol,
    Prediction,
    Learned,
    Time,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    // Built-in candidates point directly into the read-only dictionary.
    // User text, conversions and computed values own their storage.
    pub text: Cow<'static, str>,
    pub hint: Cow<'static, str>,
    pub source: Source,
}
impl Candidate {
    pub fn new(text: &str, hint: &str, source: Source) -> Self {
        Self {
            text: Cow::Owned(text.into()),
            hint: Cow::Owned(hint.into()),
            source,
        }
    }
    fn from_table(text: &'static str, hint: &'static str, source: Source) -> Self {
        Self {
            text: Cow::Borrowed(text),
            hint: Cow::Borrowed(hint),
            source,
        }
    }
    fn is_word(&self) -> bool {
        matches!(self.source, Source::Wubi | Source::User | Source::Learned)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Backspace,
    Enter,
    Escape,
    Tab,
    Prev,
    Next,
    PagePrev,
    PageNext,
    Home,
    End,
    OnceChinese,
    Symbols,
    Lookup,
    ShowRare,
    Delete,
    Second,
    Third,
    Promote(usize),
    Wide(char),
    Raw,
    Add,
    Select(usize),
    Choose(usize),
}
impl From<char> for Key {
    fn from(c: char) -> Self {
        match c {
            '\r' | '\n' => Self::Enter,
            '\x1b' => Self::Escape,
            '\u{8}' => Self::Backspace,
            '\t' => Self::Tab,
            _ => Self::Char(c),
        }
    }
}
impl Key {
    pub fn printable(self) -> Option<char> {
        if let Self::Char(c @ ' '..='~') = self {
            Some(c)
        } else {
            None
        }
    }
    pub fn matches(self, v: usize) -> bool {
        self.printable().is_some_and(|c| c as usize == v)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    #[default]
    Normal,
    English,
    Symbols,
    Prediction,
    Lookup,
    Delete,
    Rare,
    Create,
    Quick,
}
#[derive(Clone, Copy)]
pub struct Services {
    pub clock: fn() -> Option<Clock>,
    pub traditional: fn(&str) -> String,
}
impl Default for Services {
    fn default() -> Self {
        Self {
            clock: || None,
            traditional: str::to_owned,
        }
    }
}

#[derive(Clone)]
pub struct Engine {
    options: Arc<Options>,
    table: Table,
    services: Services,
    code: String,
    candidates: Arc<Vec<Candidate>>,
    cache: cache::Cache,
    selected: usize,
    stage: Stage,
    last: String,
    open_double: bool,
    open_single: bool,
    prefixed: bool,
    spacing: special::WordSpacing,
    once: bool,
    symbol_group: usize,
    recent: String,
    learned: Arc<learning::History>,
    interim: Arc<Vec<Learning>>,
    misses: Arc<BTreeMap<String, usize>>,
    changes: Vec<Learning>,
}
impl Default for Engine {
    fn default() -> Self {
        Self::new(Options::default(), Services::default())
    }
}
impl Engine {
    pub fn new(options: Options, services: Services) -> Self {
        Self {
            table: Table::new(options.table),
            options: Self::prepare_options(options),
            services,
            code: String::new(),
            candidates: Arc::default(),
            cache: Default::default(),
            selected: 0,
            stage: Stage::Normal,
            last: String::new(),
            open_double: false,
            open_single: false,
            prefixed: false,
            spacing: Default::default(),
            once: false,
            symbol_group: 0,
            recent: String::new(),
            learned: Arc::default(),
            interim: Arc::default(),
            misses: Arc::default(),
            changes: Vec::new(),
        }
    }
    fn prepare_options(mut options: Options) -> Arc<Options> {
        options.page_size = options.page_size.clamp(3, 9);
        options.font_size = options.font_size.clamp(12, 36);
        options.user.sort_by(|a, b| a.0.cmp(&b.0));
        Arc::new(options)
    }
    pub fn configure(&mut self, options: Options) {
        if self.options.table != options.table {
            self.learned = Arc::default();
            self.interim = Arc::default();
            self.misses = Arc::default();
        }
        self.table = Table::new(options.table);
        self.options = Self::prepare_options(options);
        self.cache = Default::default();
        self.reset()
    }
    pub fn options(&self) -> &Options {
        &self.options
    }
    pub fn table(&self) -> Table {
        self.table
    }
    pub fn code(&self) -> &str {
        &self.code
    }
    pub fn composing(&self) -> bool {
        !self.code.is_empty()
    }
    pub fn list(&self) -> &[Candidate] {
        &self.candidates
    }
    /// Share the current candidates with a platform view. Subsequent edits
    /// replace or detach the engine's list, so the view can read it safely.
    pub fn candidate_snapshot(&self) -> Arc<Vec<Candidate>> {
        Arc::clone(&self.candidates)
    }
    pub fn selected(&self) -> usize {
        self.selected
    }
    pub fn stage(&self) -> Stage {
        self.stage
    }
    pub fn once(&self) -> bool {
        self.once
    }
    pub fn recent(&self) -> &str {
        &self.recent
    }
    pub fn symbol_group(&self) -> usize {
        self.symbol_group
    }
    pub fn page(&self) -> usize {
        self.selected / self.options.page_size
    }
    pub fn page_count(&self) -> usize {
        self.candidates.len().div_ceil(self.options.page_size)
    }
    pub fn page_items(&self) -> &[Candidate] {
        let first = self.page() * self.options.page_size;
        &self.candidates[first..(first + self.options.page_size).min(self.candidates.len())]
    }
    /// Code label shown above the candidates, including special input modes.
    pub fn panel_code(&self) -> &str {
        match self.stage() {
            Stage::English if !self.inline_text().is_empty() => self.inline_text(),
            Stage::Symbols => "Shift + Esc",
            Stage::Create => "造词",
            _ => self.code(),
        }
    }
    /// Share code visibility and completion suffixes across platform views.
    pub fn candidate_hint<'a>(&self, item: &'a Candidate) -> &'a str {
        let o = self.options();
        if matches!(self.stage(), Stage::Create | Stage::Lookup) {
            &item.hint
        } else if !o.show_code {
            ""
        } else if o.code_style == 1 && item.source == Source::Completion {
            item.hint.strip_prefix(self.code()).unwrap_or(&item.hint)
        } else if item.hint != self.code() || o.code_style == 2 {
            &item.hint
        } else {
            ""
        }
    }
    pub fn break_sequence(&mut self) {
        self.spacing = Default::default();
        self.recent.clear()
    }
    pub fn cancel(&mut self) {
        self.code.clear();
        self.clear_candidates();
        self.selected = 0;
        self.stage = Stage::Normal;
        self.prefixed = false;
        self.once = false;
    }
    pub fn reset(&mut self) {
        self.cancel();
        self.last.clear();
        self.break_sequence();
        self.changes.clear();
        self.open_double = false;
        self.open_single = false;
    }
    pub fn inline_text(&self) -> &str {
        if !self.options.inline_code
            || matches!(
                self.stage,
                Stage::Quick | Stage::Create | Stage::Lookup | Stage::Symbols | Stage::Prediction
            )
        {
            return "";
        }
        if self.prefixed && matches!(self.stage, Stage::English | Stage::Rare) {
            return self.code.get(1..).unwrap_or("");
        }
        if self.once
            && self.code.len() == 1
            && self.code.as_bytes()[0] as usize == self.options.temp_key
        {
            return "";
        }
        &self.code
    }
    /// A lone guide key starts input and is not an invalid spelling.
    pub fn awaiting_pinyin(&self) -> bool {
        self.stage == Stage::Normal
            && self.code.len() == 1
            && self.code.as_bytes()[0] as usize == self.options.pinyin_key
    }
    pub fn description(&self) -> &'static str {
        match self.stage {
            Stage::English => "临时英文",
            Stage::Symbols => {
                ["常用符号", "数学符号", "单位字母", "数字序号", "自定义符号"][self.symbol_group]
            }
            Stage::Lookup => "词组编码",
            Stage::Quick => "快捷短语",
            Stage::Create => "选词保存",
            Stage::Delete => "按序号隐藏",
            Stage::Prediction => "联想",
            Stage::Rare => "全部字词",
            Stage::Normal if self.awaiting_pinyin() => "临时拼音",
            Stage::Normal if self.once => "临时中文",
            Stage::Normal
                if self.code == "z" && self.options.mode != 2 && self.candidates.is_empty() =>
            {
                "输入拼音反查"
            }
            Stage::Normal => match self.candidates.get(self.selected).map(|c| c.source) {
                None => "无码 · 回退修改",
                Some(Source::Pinyin) => "拼音",
                Some(Source::User) => "自定义",
                Some(Source::Wildcard) => "通配",
                Some(Source::Repeat) => "复录",
                Some(Source::Learned) => "新词",
                Some(Source::Time) => "日期时间",
                _ if self.pinyin() => "拼音",
                _ => "五笔",
            },
        }
    }
    fn pinyin(&self) -> bool {
        self.options.mode == 2
            || self.code.len() > 4
            || self
                .code
                .as_bytes()
                .first()
                .is_some_and(|&c| c == b'z' || c as usize == self.options.pinyin_key)
    }
    // Editing is transactional. Keep the previous result available to the
    // host without copying every word when a key replaces the entire list.
    fn clear_candidates(&mut self) {
        if let Some(items) = Arc::get_mut(&mut self.candidates) {
            items.clear();
        } else {
            static EMPTY: std::sync::OnceLock<Arc<Vec<Candidate>>> = std::sync::OnceLock::new();
            self.candidates = EMPTY.get_or_init(Arc::default).clone();
        }
    }
    fn lookup_uncached(&mut self) {
        self.clear_candidates();
        if self.code.is_empty() {
            return;
        }
        let o = &self.options;
        let py = self.pinyin();
        let wildcard = o.wildcard_z && !py && self.code.contains('z');
        let mut key = self.code.as_str();
        if key == "z" && o.mode != 2 {
            if o.repeat && !self.last.is_empty() {
                Arc::make_mut(&mut self.candidates).push(Candidate::new(
                    &self.last,
                    "z",
                    Source::Repeat,
                ))
            }
            return;
        }
        if key.as_bytes()[0] as usize == o.pinyin_key
            || (key.starts_with('z')
                && o.mode != 2
                && (o.mode == 1 || !self.table.has_prefix(key, true)))
        {
            key = &key[1..];
        }
        if key.is_empty() {
            return;
        }
        let out = Arc::make_mut(&mut self.candidates);
        if !py && !wildcard {
            let first = o.user.partition_point(|(k, _)| k.as_str() < key);
            for (k, v) in &o.user[first..] {
                if k != key || out.len() >= 300 {
                    break;
                }
                if !v.is_empty() && !out.iter().any(|c| c.text == *v) {
                    out.push(Candidate::new(v, k, Source::User))
                }
            }
            self.table.exact(key, false, out);
        }
        if o.clock_words
            && o.mode != 2
            && matches!(
                self.code.as_str(),
                "year" | "date" | "week" | "time" | "now"
            )
            && let Some(now) = (self.services.clock)()
        {
            for text in now.suggestions(&self.code, o) {
                if !text.is_empty() && !out.iter().any(|c| c.text == text) {
                    out.push(Candidate::new(&text, &self.code, Source::Time));
                }
            }
        }
        if py || (o.mode == 0 && key.len() >= 2) {
            self.table.exact(key, true, out);
        }
        if wildcard {
            self.table.wildcard(key, out)
        }
        if o.complete && !wildcard {
            if !py {
                self.table.complete(key, false, out)
            }
            if (py || (o.mode == 0 && out.is_empty())) && out.len() < 5 {
                self.table.complete(key, true, out)
            }
        }
        self.filter()
    }
    fn commit(&mut self, value: String, remember: bool) -> String {
        if !remember {
            self.recent.clear()
        }
        if remember && self.options.repeat && !value.is_empty() {
            self.last.clone_from(&value)
        }
        self.cancel();
        value
    }
    fn pick(&mut self, index: usize) -> String {
        let Some(item) = self.candidates.get(index) else {
            return String::new();
        };
        if self.stage == Stage::English {
            return self.commit(item.text.to_string(), false);
        }
        let item = item.clone();
        if self.stage == Stage::Quick {
            if let Some(v) = one(&item.hint)
                .and_then(|k| self.options.quick.get(&k))
                .cloned()
            {
                return self.commit(v, false);
            }
            return String::new();
        }
        if self.stage == Stage::Create {
            self.record(Learning::new('A', &item.hint, &item.text), true);
            self.cancel();
            return String::new();
        }
        if self.stage == Stage::Lookup {
            self.cancel();
            return String::new();
        }
        let allow = self.stage == Stage::Normal && !self.once;
        let mut text = item.text.to_string();
        if allow
            && self.options.proofread
            && index == 0
            && let Some(other) = self
                .candidates
                .get(1)
                .filter(|c| c.source != Source::Completion)
        {
            text.push('〔');
            text.push_str(&other.text);
            text.push('〕')
        }
        self.learn(&item);
        let result = self.commit(text, item.source != Source::Literal);
        if self.options.repeat_drop && item.source == Source::Repeat {
            self.last.clear()
        }
        if allow {
            self.predict(&item.text)
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edit_snapshot_shares_the_list_until_it_is_rebuilt() {
        let mut original = Engine::default();
        for c in "khlg".chars() {
            original.feed(c.into());
        }
        let mut next = original.clone();
        next.feed(Key::Next);
        assert!(Arc::ptr_eq(&original.candidates, &next.candidates));
        assert_eq!((original.selected(), next.selected()), (0, 1));
        assert_eq!(next.feed(' '.into()).as_deref(), Some("跨国"));
        assert!(next.list().is_empty());
        assert_eq!(original.code(), "khlg");
        assert_eq!(original.list()[0].text, "中国");
        next.feed('w'.into());
        assert!(!Arc::ptr_eq(&original.candidates, &next.candidates));
        assert_eq!(original.feed(' '.into()).as_deref(), Some("中国"));
    }
}
