use crate::{Engine, Key, Source, Stage};

pub fn standard_mark(c: char) -> Option<&'static str> {
    Some(match c {
        '/' | '\\' => "、",
        ',' => "，",
        '.' => "。",
        '!' => "！",
        '?' => "？",
        ':' => "：",
        ';' => "；",
        '(' => "（",
        ')' => "）",
        '[' => "【",
        ']' => "】",
        '<' => "《",
        '>' => "》",
        '~' => "～",
        '^' => "……",
        '_' => "——",
        '$' => "￥",
        '{' => "「",
        '}' => "」",
        _ => return None,
    })
}
pub fn wide_char(c: char) -> char {
    match c {
        ' ' => '\u{3000}',
        '!'..='~' => char::from_u32(c as u32 + 0xfee0).unwrap(),
        _ => c,
    }
}
/// Digits emitted by a half-width or full-width keyboard.
pub fn is_input_digit(c: char) -> bool {
    matches!(c, '0'..='9' | '０'..='９')
}
impl Engine {
    /// The host only needs to inspect the preceding character for these keys.
    /// A digit used to select a candidate or a mark inside a composition is
    /// handled by the normal input state machine.
    pub fn decimal_mark(&self, key: Key) -> Option<char> {
        if self.composing() {
            return None;
        }
        let ch = match key {
            Key::Char(ch) | Key::Wide(ch) => ch,
            Key::OnceChinese => self.options.temp_key as u8 as char,
            _ => return None,
        };
        (ch.is_ascii_punctuation() && self.options.decimal_marks.contains(ch)).then_some(ch)
    }
    pub(crate) fn punctuation(&mut self, c: char) -> Option<String> {
        let o = &self.options;
        if o.wide_space && c == ' ' {
            return Some("　".into());
        }
        if o.punctuation {
            if let Some(mark) = o.marks.get(&c) {
                return Some(mark.clone());
            }
            if c == '"' {
                self.open_double = !self.open_double;
                return Some(if self.open_double { "“" } else { "”" }.into());
            }
            if c == '\'' {
                self.open_single = !self.open_single;
                return Some(if self.open_single { "‘" } else { "’" }.into());
            }
            if let Some(mark) = standard_mark(c) {
                return Some(mark.into());
            }
        }
        o.full_width.then(|| wide_char(c).to_string())
    }
    pub fn accepts(&self, key: Key) -> bool {
        let o = &self.options;
        match key {
            Key::Wide(' '..='~') => o.full_width,
            Key::Wide(_) => false,
            Key::OnceChinese => o.temp_chinese && o.temp_key != 0,
            Key::Add | Key::Symbols | Key::Lookup | Key::ShowRare => true,
            Key::Delete | Key::Promote(_) => {
                o.manual_rank
                    && !o.traditional
                    && !self.candidates.is_empty()
                    && self.composing()
                    && matches!(self.stage, Stage::Normal | Stage::Delete)
            }
            Key::Select(i) => i < self.list().len(),
            Key::Raw => true,
            Key::Tab => self.composing() && o.tab_pages,
            Key::Char(c @ ' '..='~') => {
                self.composing()
                    || c.is_ascii_lowercase()
                    || key.matches(o.pinyin_key)
                    || key.matches(o.temp_key)
                    || (key.matches(o.quick_key) && !o.quick.is_empty())
                    || (o.shift_english && c.is_ascii_uppercase())
                    || (o.wide_space && c == ' ')
                    || o.full_width
                    || (o.punctuation
                        && (c == '"'
                            || c == '\''
                            || o.marks.contains_key(&c)
                            || standard_mark(c).is_some()))
            }
            Key::Char(_) => false,
            _ => self.composing(),
        }
    }

    /// None delegates the key to the host, Some("") updates a composition,
    /// and Some(text) commits text at the current selection.
    pub fn feed(&mut self, key: Key) -> Option<String> {
        let temporary = self.stage == Stage::English;
        let mut text = self.feed_inner(key)?;
        // Modify only the final edit, leaving the marked text, labels,
        // learned phrases and repeat value intact.
        if !text.is_empty() && self.options.english_word_spaces {
            self.spacing.apply(&mut text, temporary);
        }
        Some(text)
    }
    fn feed_inner(&mut self, key: Key) -> Option<String> {
        if !self.accepts(key) {
            return None;
        }
        let o = self.options.clone();
        match key {
            Key::Raw => {
                let literal =
                    self.stage == Stage::Normal || (self.stage == Stage::Rare && !self.prefixed);
                if !literal
                    || (self.once
                        && self.code.len() == 1
                        && self.code.as_bytes()[0] as usize == o.temp_key)
                {
                    self.cancel();
                    return Some(String::new());
                }
                return Some(self.commit(self.code.clone(), false));
            }
            Key::Choose(i) => return Some(self.pick(i)),
            Key::Select(i) => {
                self.selected = i;
                return Some(String::new());
            }
            Key::Wide(c) => return Some(self.commit(wide_char(c).to_string(), false)),
            Key::OnceChinese => {
                self.cancel();
                self.once = true;
                self.code.push(o.temp_key as u8 as char);
                return Some(String::new());
            }
            Key::Symbols => {
                self.symbols();
                return Some(String::new());
            }
            _ => (),
        }
        if self.stage == Stage::English {
            return self.english(key);
        }
        if let Some(result) = self.special(key) {
            return Some(result);
        }
        if self.once && self.code.len() == 1 && self.code.as_bytes()[0] as usize == o.temp_key {
            if key.matches(o.temp_key) {
                return Some(self.commit(self.code.clone(), false));
            }
            if matches!(key, Key::Escape | Key::Backspace | Key::Enter) {
                self.cancel();
                return Some(String::new());
            }
            self.code.clear();
        }
        if self.stage == Stage::Normal
            && key.matches(o.pinyin_key)
            && self.code.len() == 1
            && self.code.as_bytes()[0] as usize == o.pinyin_key
        {
            let mark = self
                .punctuation(o.pinyin_key as u8 as char)
                .unwrap_or_else(|| self.code.clone());
            return Some(self.commit(mark, false));
        }
        if !self.once && self.stage == Stage::Normal {
            if key.matches(o.temp_key) && !self.composing() {
                self.stage = Stage::English;
                self.prefixed = true;
                self.code.push(o.temp_key as u8 as char);
                return Some(String::new());
            }
            if !self.composing() && key.matches(o.quick_key) && !o.quick.is_empty() {
                self.quick();
                return Some(String::new());
            }
            if (o.shift_english
                && !o.full_width
                && !self.composing()
                && matches!(key, Key::Char('A'..='Z')))
                || key.printable().is_some() && self.trigger(key.printable(), false)
            {
                self.stage = Stage::English;
                self.prefixed = false;
                return self.english(key);
            }
        }
        match key {
            Key::Second => return Some(self.pick(self.page() * o.page_size + 1)),
            Key::Third => return Some(self.pick(self.page() * o.page_size + 2)),
            _ => (),
        }
        let key = match key {
            Key::Prev if o.arrow_pages => Key::PagePrev,
            Key::Next if o.arrow_pages => Key::PageNext,
            _ => key,
        };
        let once = self.once;
        let mut out = self.normal(key)?;
        if once && !out.is_empty() && self.composing() {
            out.push_str(&self.code);
            self.cancel()
        }
        if !self.composing() {
            self.once = false;
            self.stage = Stage::Normal;
            self.prefixed = false;
        }
        Some(out)
    }
    pub(crate) fn move_by(&mut self, amount: isize) {
        if let Some(next) = self
            .selected
            .checked_add_signed(amount)
            .filter(|&i| i < self.list().len())
        {
            self.selected = next;
        }
    }
    fn letter(&mut self, c: char) -> String {
        let o = self.options.clone();
        let mut prior = String::new();
        if self.code.len() == 4 && !self.pinyin() && !self.trigger(Some(c), true) {
            let exact = self.candidates.first().is_some_and(|v| {
                matches!(v.source, Source::Wubi | Source::User | Source::Wildcard)
            });
            if exact || o.mode != 0 || !self.table.has_prefix(&format!("{}{c}", self.code), true) {
                if !o.rollover {
                    return prior;
                }
                if self
                    .candidates
                    .get(self.selected)
                    .is_some_and(|v| v.source != Source::Completion)
                {
                    prior = self.pick(self.selected)
                } else {
                    self.cancel()
                }
                if matches!(self.stage, Stage::Lookup | Stage::Prediction) {
                    self.cancel()
                }
            }
        }
        if self.code.len() >= 48 {
            return prior;
        }
        self.code.push(c);
        self.refresh();
        if o.erase_invalid
            && self.code.len() >= 3
            && !self.pinyin()
            && self.candidates.is_empty()
            && !self.trigger(None, true)
            && !self.table.has_prefix(&self.code, false)
            && (o.mode != 0 || !self.table.has_prefix(&self.code, true))
        {
            if o.proofread {
                prior.push_str(&self.code)
            }
            self.cancel();
        }
        if o.automatic
            && self.code.len() == 4
            && self.candidates.len() == 1
            && !self.trigger(None, true)
            && matches!(self.candidates[0].source, Source::Wubi | Source::User)
        {
            prior += &self.pick(0);
        }
        prior
    }
    pub(crate) fn normal(&mut self, key: Key) -> Option<String> {
        let o = &self.options;
        let size = o.page_size;
        let start = self.page() * size;
        if let Key::Char(c) = key
            && (c.is_ascii_lowercase() || key.matches(o.pinyin_key) && !self.composing())
        {
            return Some(self.letter(c));
        }
        if self.composing() {
            match key {
                Key::Escape => self.cancel(),
                Key::Backspace => {
                    self.code.pop();
                    self.refresh()
                }
                Key::Enter if o.enter_action == 1 => self.cancel(),
                Key::Enter if o.enter_action == 2 && !self.candidates.is_empty() => {
                    return Some(self.pick(self.selected));
                }
                Key::Enter => return Some(self.commit(self.code.clone(), false)),
                Key::Char(' ') if !self.candidates.is_empty() => {
                    return Some(self.pick(self.selected));
                }
                Key::Char(' ') if o.space_invalid || o.proofread => {
                    return Some(self.commit(self.code.clone(), false));
                }
                Key::Char(' ') => self.cancel(),
                Key::Char(c @ '0'..='9') => {
                    let slot = c as usize - '0' as usize;
                    if (1..=size).contains(&slot) {
                        return Some(self.pick(start + slot - 1));
                    }
                }
                _ if o.shortcuts && (key.matches(o.second_key) || key.matches(o.third_key)) => {
                    return Some(self.pick(start + if key.matches(o.second_key) { 1 } else { 2 }));
                }
                _ if key == Key::PagePrev || key.matches(o.prev_key) => {
                    if start >= size {
                        self.selected = start - size
                    }
                }
                _ if matches!(key, Key::PageNext | Key::Tab) || key.matches(o.next_key) => {
                    if start + size < self.candidates.len() {
                        self.selected = start + size
                    }
                }
                Key::Prev => self.move_by(-1),
                Key::Next => self.move_by(1),
                Key::Home => self.selected = 0,
                Key::End => self.selected = self.candidates.len().saturating_sub(1),
                Key::Char(c @ ('[' | ']')) if o.brackets && !self.candidates.is_empty() => {
                    let mut letters = self.candidates[self.selected].text.chars();
                    if let Some(ch) = if c == '[' {
                        letters.next()
                    } else {
                        letters.next_back()
                    } {
                        return Some(self.commit(ch.to_string(), true));
                    }
                }
                Key::Char(c) => {
                    let suffix = self.punctuation(c).unwrap_or_else(|| c.to_string());
                    let mut out = if self.candidates.is_empty() {
                        self.commit(self.code.clone(), false)
                    } else {
                        self.pick(self.selected)
                    };
                    out.push_str(&suffix);
                    if matches!(self.stage, Stage::Lookup | Stage::Prediction) {
                        self.cancel()
                    }
                    self.recent.clear();
                    return Some(out);
                }
                _ => return None,
            }
            return Some(String::new());
        }
        let mark = self.punctuation(key.printable()?)?;
        self.recent.clear();
        Some(mark)
    }
}
