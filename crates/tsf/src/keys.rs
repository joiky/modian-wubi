//! Windows virtual keys and modifier policy. No hooks, clipboard or input injection.
use super::*;
use crate::service::{Service_Impl, State};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState;

const SHIFT: usize = 16;
const CTRL: usize = 17;
const ALT: usize = 18;
pub(crate) fn held(k: usize) -> bool {
    unsafe { GetKeyState(k as i32) < 0 }
}
fn system_chord() -> bool {
    held(ALT) || held(91) || held(92)
}
fn shift_key(vk: usize) -> bool {
    matches!(vk, 16 | 160 | 161)
}

#[derive(Default)]
pub(crate) struct Keys {
    down: RefCell<[u64; 4]>,
    shift: Cell<bool>,
    right: Cell<bool>,
    // Fallback for text stores that cannot expose a preceding character.
    // Never consult or consume this hint while probing a punctuation key.
    pub(crate) digit_hint: Cell<bool>,
}
impl Keys {
    pub fn clear(&self) {
        self.shift.set(false);
        self.digit_hint.set(false)
    }
    pub fn focus_lost(&self) {
        self.clear();
        self.down.replace([0; 4]);
    }
    fn mark(&self, vk: usize, pressed: bool) {
        if vk >= 256 {
            return;
        }
        let flag = 1u64 << (vk % 64);
        let word = &mut self.down.borrow_mut()[vk / 64];
        if pressed {
            *word |= flag
        } else {
            *word &= !flag
        }
    }
    fn was_taken(&self, vk: usize) -> bool {
        vk < 256 && self.down.borrow()[vk / 64] & (1u64 << (vk % 64)) != 0
    }
}
impl State {
    fn key_for(&self, ctx: &ITfContext, vk: usize) -> Option<Command> {
        if !self.can_input() || system_chord() || !edit::accepts(ctx) {
            self.key_state.digit_hint.set(false);
            return None;
        }
        let command = self.map_key(ctx, vk);
        if command.is_none() {
            // A delegated key may only reach OnTestKeyDown. Repeating the
            // same query must lead to the same decision and the same hint.
            self.key_state
                .digit_hint
                .set(matches!(vk, 48..=57 | 96..=105) && !held(SHIFT) && !held(CTRL));
        }
        command
    }
    fn map_key(&self, ctx: &ITfContext, vk: usize) -> Option<Command> {
        let shift = held(SHIFT);
        let control = held(CTRL);
        let same = self.same(ctx);
        let pending = self.pending();
        let e = self.engine.borrow();
        let composing = same && (e.composing() || pending);
        let o = e.options();
        if control && !shift && composing && (49..=57).contains(&vk) {
            let pin = Key::Promote(vk - 49);
            if e.accepts(pin) {
                return Some(Command::Input(pin));
            }
        }
        if (control || shift) && vk < 256 {
            let chord = vk + (control as usize) * 256 + (shift as usize) * 512;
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
            if self.chinese.get() {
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
                    return Some(if e.recent().is_empty() && !composing {
                        Dictionary
                    } else {
                        Input(Key::Lookup)
                    });
                }
                if chord == o.key_add {
                    return Some(if e.recent().chars().count() < 2 {
                        Dictionary
                    } else {
                        Input(Key::Add)
                    });
                }
            }
        }
        if control {
            return None;
        }
        if shift && vk == 9 && composing && o.tab_pages {
            return Some(Command::Input(Key::PagePrev));
        }
        if shift && matches!(vk, 35..=40 | 13) {
            return None;
        }
        if vk == 46 && composing && e.accepts(Key::Delete) {
            return Some(Command::Input(Key::Delete));
        }
        if !o.numpad && (96..=105).contains(&vk) && e.stage() != Stage::English {
            return None;
        }
        let caps = unsafe { GetKeyState(20) & 1 != 0 };
        let key = host::logical(vk, shift ^ (caps && (65..=90).contains(&vk)))?;
        if !self.chinese.get() && !composing && o.temp_chinese && key.matches(o.temp_key) {
            return Some(Command::Input(Key::OnceChinese));
        }
        if (!self.chinese.get() || caps) && !composing {
            return if o.full_width {
                key.printable().map(|c| Command::Input(Key::Wide(c)))
            } else {
                None
            };
        }
        if !composing && e.composing() {
            return matches!(key, Key::Char('a'..='z')).then_some(Command::Input(key));
        }
        if e.accepts(key)
            || (pending && same && key == Key::Tab && o.tab_pages)
            || (pending
                && same
                && matches!(
                    key,
                    Key::Char(' '..='~')
                        | Key::Escape
                        | Key::Backspace
                        | Key::Enter
                        | Key::Prev
                        | Key::Next
                        | Key::PagePrev
                        | Key::PageNext
                        | Key::Home
                        | Key::End
                ))
        {
            return Some(Command::Input(key));
        }
        None
    }
    fn test_down(&self, ctx: &ITfContext, vk: usize, lp: isize) -> bool {
        if !self.can_input() {
            return false;
        }
        if self.has_context() && !self.same(ctx) {
            self.abandon(true)
        }
        self.reload();
        let keys = &self.key_state;
        if shift_key(vk) {
            if lp & (1 << 30) == 0 {
                let right = vk == 161 || ((lp >> 16) & 255) == 0x36;
                keys.right.set(right);
                let valid = !system_chord() && !held(CTRL) && edit::accepts(ctx);
                let e = self.engine.borrow();
                let o = e.options();
                let side = o.switch_side == 0 || o.switch_side == if right { 2 } else { 1 };
                keys.shift.set(
                    valid
                        && (o.shift_switch && side
                            || (o.shift_pick
                                && !e.list().is_empty()
                                && e.stage() != Stage::English)),
                );
            }
            return false;
        }
        keys.shift.set(false);
        if self.key_for(ctx, vk).is_some() {
            return true;
        }
        if !matches!(vk, 17 | 162 | 163 | 18 | 91 | 92) {
            self.engine_mut().break_sequence()
        }
        if vk == 20
            || (self.pending() || self.engine.borrow().composing())
                && !held(CTRL)
                && !system_chord()
                && !matches!(vk, 17 | 18 | 91 | 92)
        {
            self.abandon(true)
        }
        false
    }
    fn key_up(&self, ctx: Option<&ITfContext>, vk: usize, apply: bool) -> bool {
        let keys = &self.key_state;
        if !shift_key(vk) {
            let used = keys.was_taken(vk);
            if apply {
                keys.mark(vk, false)
            }
            return used;
        }
        let used =
            keys.shift.get() && !held(CTRL) && !system_chord() && ctx.is_some_and(edit::accepts);
        if apply && keys.shift.replace(false) && used {
            let pick = {
                let e = self.engine.borrow();
                e.options().shift_pick && !e.list().is_empty() && e.stage() != Stage::English
            };
            let c = if pick {
                Command::Input(if keys.right.get() {
                    Key::Third
                } else {
                    Key::Second
                })
            } else {
                Command::Toggle
            };
            let _ = self.command(c);
        }
        used
    }
    fn down(&self, ctx: &ITfContext, vk: usize) -> bool {
        if shift_key(vk) {
            return false;
        }
        self.key_state.shift.set(false);
        let Some(cmd) = self.key_for(ctx, vk) else {
            return false;
        };
        let taken = match cmd {
            Command::Input(_) => self.request(ctx, cmd).unwrap_or(false),
            _ => self.command(cmd).is_ok(),
        };
        if taken && self.can_input() {
            self.key_state.mark(vk, true);
        }
        taken
    }
}
impl ITfKeyEventSink_Impl for Service_Impl {
    fn OnSetFocus(&self, fg: BOOL) -> Result<()> {
        guarded(|| {
            self.state.key_focus(fg.as_bool());
            Ok(())
        })
    }
    fn OnTestKeyDown(&self, c: Ref<ITfContext>, vk: WPARAM, lp: LPARAM) -> Result<BOOL> {
        guarded(|| {
            Ok(BOOL::from(
                c.as_ref()
                    .is_some_and(|ctx| self.state.test_down(ctx, vk.0, lp.0)),
            ))
        })
    }
    fn OnKeyDown(&self, c: Ref<ITfContext>, vk: WPARAM, _: LPARAM) -> Result<BOOL> {
        guarded(|| {
            Ok(BOOL::from(
                c.as_ref().is_some_and(|ctx| self.state.down(ctx, vk.0)),
            ))
        })
    }
    fn OnTestKeyUp(&self, c: Ref<ITfContext>, vk: WPARAM, _: LPARAM) -> Result<BOOL> {
        guarded(|| Ok(BOOL::from(self.state.key_up(c.as_ref(), vk.0, false))))
    }
    fn OnKeyUp(&self, c: Ref<ITfContext>, vk: WPARAM, _: LPARAM) -> Result<BOOL> {
        guarded(|| Ok(BOOL::from(self.state.key_up(c.as_ref(), vk.0, true))))
    }
    fn OnPreservedKey(&self, _: Ref<ITfContext>, _: *const GUID) -> Result<BOOL> {
        Ok(BOOL(0))
    }
}
