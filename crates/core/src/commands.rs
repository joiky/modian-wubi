//! Host-independent bindings. Chords use the stable key numbers stored in
//! profiles. Host code only translates physical keys and system modifiers.
use crate::{Engine, Key, Options, Source, Stage};

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Command {
    Input(Key),
    FinishSwitch,
    Toggle,
    Settings,
    Dictionary,
    Trial,
    Skins,
    PanelSettings,
    Scheme,
    Script,
    Width,
    Marks,
    Single,
    Floating,
}
impl Command {
    pub fn change(self, o: &mut Options) -> bool {
        match self {
            Command::Scheme => o.mode = if o.mode == 1 { 0 } else { 1 },
            Command::Script => o.traditional = !o.traditional,
            Command::Width => o.full_width = !o.full_width,
            Command::Marks => o.punctuation = !o.punctuation,
            Command::Single => o.single_only = !o.single_only,
            Command::Floating => o.status_bar = usize::from(o.status_bar == 0),
            _ => return false,
        }

        true
    }
}
impl Engine {
    pub fn shortcut(&self, chord: usize, chinese: bool, composing: bool) -> Option<Command> {
        if chord == 0 {
            return None;
        }
        let o = self.options();
        use Command::*;
        if chord == o.key_settings {
            return Some(Settings);
        }
        if chord == o.key_dictionary {
            return Some(Dictionary);
        }
        if chord == o.key_language {
            return Some(Toggle);
        }
        if chord == o.key_width && !composing {
            return Some(Width);
        }
        if chord == o.key_punctuation && !composing {
            return Some(Marks);
        }
        if chord == o.key_status {
            return Some(Floating);
        }
        if chinese {
            if chord == o.key_scheme {
                return Some(Scheme);
            }
            if chord == o.key_script {
                return Some(Script);
            }
            if chord == o.key_single {
                return Some(Single);
            }
            if chord == o.key_symbols {
                return Some(Input(Key::Symbols));
            }
            if chord == o.key_rare {
                return Some(Input(Key::ShowRare));
            }
            if chord == o.key_lookup {
                return Some(if self.recent().is_empty() && !composing {
                    Dictionary
                } else {
                    Input(Key::Lookup)
                });
            }
            if chord == o.key_add {
                return Some(if self.recent().chars().count() < 2 {
                    Dictionary
                } else {
                    Input(Key::Add)
                });
            }
        }

        None
    }
    pub fn shift_tap(&self, right: bool) -> Option<Command> {
        let o = self.options();
        if o.shift_pick && !self.list().is_empty() && self.stage() != Stage::English {
            return Some(Command::Input(if right { Key::Third } else { Key::Second }));
        }
        let side = o.switch_side == 0 || o.switch_side == if right { 2 } else { 1 };
        (o.shift_switch && side).then_some(Command::Toggle)
    }
    pub fn finish_switch(&self) -> Key {
        match self.options().shift_action {
            2 => Key::Escape,
            _ if self.stage() == Stage::English => Key::Enter,
            1 if !self.list().is_empty() => Key::Choose(self.selected()),
            _ => Key::Raw,
        }
    }
    pub fn alert(&self, key: Key) -> bool {
        let o = self.options();
        if key.printable().is_some() && self.stage() == Stage::Normal {
            let invalid = self.list().is_empty()
                && self.composing()
                && self.code() != "z"
                && !self.awaiting_pinyin();
            let many = self
                .list()
                .get(1)
                .is_some_and(|item| item.source != Source::Completion);
            return o.alert_empty && invalid || o.alert_many && many || o.key_sound;
        }

        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bindings_are_shared_and_contextual() {
        use Command::*;
        let e = Engine::default();
        assert_eq!(e.shortcut(0, true, false), None);
        assert_eq!(e.shortcut(891, false, false), Some(Settings));
        assert_eq!(e.shortcut(890, false, false), Some(Dictionary));
        assert_eq!(e.shortcut(447, true, false), Some(Dictionary));
        assert_eq!(e.shortcut(447, true, true), Some(Input(Key::Lookup)));
        assert_eq!(e.shortcut(443, true, false), Some(Dictionary));
        assert_eq!(e.shortcut(544, true, false), Some(Width));
        assert_eq!(e.shortcut(544, true, true), None);
        assert_eq!(e.shortcut(330, false, false), None);
        assert_eq!(e.shortcut(330, true, false), Some(Script));
        assert_eq!(e.shortcut(539, true, false), Some(Input(Key::Symbols)));
        assert_eq!(e.shift_tap(false), Some(Toggle));
        let mut e = Engine::new(
            Options {
                shift_pick: true,
                switch_side: 1,
                ..Options::default()
            },
            Default::default(),
        );
        assert_eq!(e.shift_tap(true), None);
        for ch in "khlg".chars() {
            e.feed(ch.into());
        }
        assert_eq!(e.shift_tap(false), Some(Input(Key::Second)));
        assert_eq!(e.shift_tap(true), Some(Input(Key::Third)));
        assert_eq!(e.finish_switch(), Key::Raw);
        e.feed(' '.into());
        assert_eq!(e.shortcut(443, true, false), Some(Input(Key::Add)));
        for c in [Width, Marks, Script, Scheme, Single, Floating] {
            let mut o = Options::default();
            assert!(c.change(&mut o));
            assert_ne!(o, Options::default());
            assert!(c.change(&mut o));
            assert_eq!(o, Options::default());
        }
    }
}
