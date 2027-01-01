use crate::{Candidate, Engine, Key, Learning, Source, Stage, format_number, valid_code};
use std::sync::Arc;

// Keep addresses, paths, numbers and literal phrases intact. Allow contractions
// and hyphenated names, but require a letter somewhere in the word.
fn english_word(word: &str) -> bool {
    word.bytes().any(|b| b.is_ascii_alphabetic())
        && word
            .split(['-', '\''])
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric()))
}

// Keep only boundary information, never a copy of text from the editor.
#[derive(Clone, Copy, Default)]
pub(super) struct WordSpacing {
    left_word: bool,
    right_word: bool,
    last_english: bool,
}
impl WordSpacing {
    pub(super) fn apply(&mut self, text: &mut String, temporary: bool) {
        let word = temporary
            && english_word(
                text.trim_matches(' ')
                    .trim_end_matches(['.', '!', '?', ',', ':', ';']),
            );
        let ends_word = text.ends_with(char::is_alphanumeric);
        let before = self.left_word
            && (word || (!temporary && self.last_english))
            && text.starts_with(char::is_alphanumeric);
        // Only pad the end if text already follows the replacement.
        // Otherwise wait for the next word, so punctuation, newlines and
        // leaving the field never require editing a previous insertion.
        let after = word && ends_word && self.right_word;
        if before {
            text.reserve(1 + usize::from(after));
            text.insert(0, ' ');
        }
        if after {
            text.push(' ');
        }
        self.left_word = ends_word && !after;
        self.right_word = false;
        self.last_english = word && self.left_word;
    }
}

impl Engine {
    pub(crate) fn trigger(&self, c: Option<char>, partial: bool) -> bool {
        let o = &self.options;
        if !o.english_fallback
            || o.triggers.is_empty()
            || self.code.len() > 8
            || c.is_some_and(|k| !k.is_ascii_graphic())
        {
            return false;
        }
        // Match the pending key separately; do not allocate a temporary
        // composition string for every possible English trigger.
        o.triggers.split_ascii_whitespace().any(|p| {
            let Some(rest) = p.strip_prefix(self.code.as_str()) else {
                return false;
            };
            let rest = match c {
                Some(ch) => match rest.strip_prefix(ch) {
                    Some(tail) => tail,
                    None => return false,
                },
                None => rest,
            };
            if partial {
                !rest.is_empty()
            } else {
                rest.is_empty()
            }
        })
    }
    pub(crate) fn symbols(&mut self) {
        let group = if self.stage == Stage::Symbols {
            (self.symbol_group + 1) % 5
        } else {
            0
        };
        self.cancel();
        self.symbol_group = group;
        self.stage = Stage::Symbols;
        let o = &self.options;
        self.code = format!("F{}", group + 1);
        self.candidates = Arc::new(
            [&o.symbols, &o.math, &o.units, &o.serials, &o.custom][group]
                .chars()
                .filter(|&c| c > ' ')
                .map(|ch| Candidate::new(&ch.to_string(), "", Source::Symbol))
                .collect(),
        );
    }
    pub(crate) fn quick(&mut self) {
        self.stage = Stage::Quick;
        self.code = (self.options.quick_key as u8 as char).to_string();
        for (&key, phrase) in &self.options.quick {
            let mut label = format!("{key}  ");
            let mut n = 0;
            for c in phrase.chars() {
                n += c.len_utf16();
                if n > 22 {
                    label.push('…');
                    break;
                }
                match c {
                    '\r' => (),
                    '\n' => label.push('↵'),
                    '\t' => label.push(' '),
                    _ => label.push(c),
                }
            }
            Arc::make_mut(&mut self.candidates).push(Candidate::new(
                &label,
                &key.to_string(),
                Source::Literal,
            ));
        }
    }
    fn english_suggestions(&mut self) {
        self.clear_candidates();
        self.selected = 0;
        let raw = &self.code[usize::from(self.prefixed)..];
        if raw.is_empty() {
            return;
        }
        if self.options.number_words {
            self.candidates = Arc::new(
                format_number(raw)
                    .iter()
                    .map(|s| Candidate::new(s, "", Source::Literal))
                    .collect(),
            )
        }
        if self.candidates.is_empty() {
            Arc::make_mut(&mut self.candidates).push(Candidate::new(raw, "", Source::Literal))
        }
    }
    /// Query the editor once, before the first inline mark replaces its selection.
    pub fn needs_english_context(&self, was_composing: bool) -> bool {
        !was_composing
            && self.composing()
            && (self.stage == Stage::English || self.spacing.last_english)
            && self.options.english_word_spaces
    }

    /// Characters just outside the replacement range. None means a document
    /// boundary. If a client declines access the last commit is the fallback.
    pub fn set_english_context(&mut self, previous: Option<char>, following: Option<char>) {
        self.spacing.left_word = previous.is_some_and(char::is_alphanumeric);
        self.spacing.right_word = following.is_some_and(char::is_alphanumeric);
        self.spacing.last_english &= previous.is_some_and(|c| c.is_ascii_alphanumeric());
    }
    pub(crate) fn english(&mut self, key: Key) -> Option<String> {
        let o = self.options.clone();
        match key {
            Key::Escape => self.cancel(),
            Key::Backspace => {
                self.code.pop();
                if self.code.is_empty() {
                    self.cancel()
                } else {
                    self.english_suggestions()
                }
            }
            Key::Char(c) if key.matches(o.temp_key) && self.prefixed && self.code.len() == 1 => {
                let mark = self.punctuation(c).unwrap_or_else(|| c.to_string());
                return Some(self.commit(mark, false));
            }
            Key::Next => self.move_by(1),
            Key::Prev => self.move_by(-1),
            _ if self.list().len() > 1
                && (key.matches(o.temp_key) || o.shortcuts && key.matches(o.second_key)) =>
            {
                return Some(self.pick(1));
            }
            _ if self.list().len() > 1 && o.shortcuts && key.matches(o.third_key) => {
                return Some(self.pick(2));
            }
            Key::Char(' ') if self.list().len() > 1 => return Some(self.pick(self.selected)),
            _ if key == Key::Enter || key == Key::Char(' ') && o.temp_space != 2 => {
                let start = usize::from(self.prefixed && self.code.len() > 1);
                let mut text = self.code[start..].to_owned();
                if key == Key::Char(' ') && o.temp_space == 1 {
                    text.push(' ');
                }
                return Some(self.commit(text, false));
            }
            Key::Char(c @ ' '..='~') => {
                if self.code.len() < 240 {
                    self.code.push(c);
                    self.english_suggestions()
                }
            }
            _ => return None,
        }
        Some(String::new())
    }
    fn manage(&mut self, key: Key) {
        let deleting = self.stage == Stage::Delete;
        self.stage = Stage::Normal;
        if key == Key::Delete {
            if !deleting && !self.candidates.is_empty() {
                self.stage = Stage::Delete
            }
            return;
        }
        let slot = match key {
            Key::Char(c @ '1'..='9') if deleting => c as usize - '1' as usize,
            Key::Promote(slot) if !deleting => slot,
            _ => return,
        };
        if slot >= self.options.page_size {
            return;
        }
        let Some(item) = self.page_items().get(slot) else {
            return;
        };
        if item.is_word() && valid_code(&self.code) && !self.options.traditional {
            self.record(
                Learning::new(if deleting { 'H' } else { 'P' }, &self.code, &item.text),
                true,
            );
            self.refresh()
        }
    }
    pub(crate) fn special(&mut self, key: Key) -> Option<String> {
        let o = &self.options;
        match key {
            Key::Add => {
                let chars: Vec<_> = self.recent.chars().collect();
                if chars.len() >= 2 {
                    self.cancel();
                    for n in 2..=chars.len().min(10) {
                        let word: String = chars[chars.len() - n..].iter().collect();
                        let code = self.table.encode(&word);
                        if valid_code(&code) {
                            Arc::make_mut(&mut self.candidates).push(Candidate::new(
                                &word,
                                &code,
                                Source::Learned,
                            ))
                        }
                    }
                    if !self.candidates.is_empty() {
                        self.stage = Stage::Create;
                        self.code = "+".into();
                    }
                }
                return Some(String::new());
            }
            Key::Lookup => {
                let word = if !self.recent.is_empty() {
                    self.recent.clone()
                } else if !self.last.is_empty() {
                    self.last.clone()
                } else {
                    self.candidates
                        .get(self.selected)
                        .map(|c| c.text.to_string())
                        .unwrap_or_default()
                };
                if !word.is_empty() {
                    self.cancel();
                    self.stage = Stage::Lookup;
                    self.code = self.table.reverse(&word).into();
                    if self.code.is_empty() {
                        self.code = self.table.encode(&word)
                    }
                    if self.code.is_empty() {
                        self.code = "?".into()
                    }
                    Arc::make_mut(&mut self.candidates).push(Candidate::new(
                        &word,
                        &self.code,
                        Source::Prediction,
                    ));
                    for c in word.chars() {
                        let ch = c.to_string();
                        if ch != word {
                            Arc::make_mut(&mut self.candidates).push(Candidate::new(
                                &ch,
                                self.table.reverse(&ch),
                                Source::Prediction,
                            ))
                        }
                    }
                }
                return Some(String::new());
            }
            Key::ShowRare => {
                if self.stage == Stage::Rare {
                    self.cancel()
                } else {
                    self.stage = Stage::Rare;
                    if self.composing() {
                        self.refresh()
                    } else {
                        self.code = "*".into();
                        self.prefixed = true
                    }
                }
                return Some(String::new());
            }
            _ => (),
        }
        match self.stage {
            Stage::Create => match key {
                Key::Escape | Key::Backspace => self.cancel(),
                Key::Enter | Key::Char(' ') => return Some(self.pick(self.selected)),
                Key::Char('a'..='z') => {
                    self.cancel();
                    return self.normal(key);
                }
                _ => return None,
            },
            Stage::Quick => match key {
                Key::Escape | Key::Backspace => self.cancel(),
                Key::Enter => return Some(self.pick(self.selected)),
                Key::Char(c) if key.matches(o.quick_key) => {
                    let value = self.punctuation(c).unwrap_or_else(|| c.to_string());
                    return Some(self.commit(value, false));
                }
                Key::Char(c @ 'a'..='z') => {
                    if let Some(word) = o.quick.get(&c) {
                        return Some(self.commit(word.clone(), false));
                    }
                    let ch = o.quick_key as u8 as char;
                    let mark = self.punctuation(ch).unwrap_or_else(|| ch.to_string());
                    self.cancel();
                    return Some(mark + &self.normal(key).unwrap_or_default());
                }
                _ => return None,
            },
            Stage::Symbols => match key {
                Key::Char(c @ 'a'..='z') => return Some(self.pick(c as usize - 'a' as usize)),
                Key::Escape | Key::Enter | Key::Backspace => self.cancel(),
                Key::Char(c)
                    if c != ' '
                        && !c.is_ascii_digit()
                        && ![o.prev_key, o.next_key, o.second_key, o.third_key]
                            .contains(&(c as usize)) =>
                {
                    return Some(self.commit(c.to_string(), false));
                }
                _ => return None,
            },
            Stage::Lookup | Stage::Prediction => match key {
                Key::Escape | Key::Enter | Key::Backspace => self.cancel(),
                Key::Char(' ') if self.stage == Stage::Lookup => self.cancel(),
                Key::Char(c)
                    if !matches!(c, ' ' | '1'..='9')
                        && !key.matches(o.prev_key)
                        && !key.matches(o.next_key) =>
                {
                    self.cancel();
                    if !self.accepts(key) {
                        return Some(self.commit(c.to_string(), false));
                    }
                    return None;
                }
                _ => return None,
            },
            _ if self.stage == Stage::Delete || matches!(key, Key::Delete | Key::Promote(_)) => {
                self.manage(key)
            }
            Stage::Rare if self.prefixed && matches!(key, Key::Char('a'..='z')) => {
                self.code.clear();
                self.prefixed = false;
                return None;
            }
            _ => return None,
        }
        Some(String::new())
    }
}
