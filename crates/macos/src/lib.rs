//! The controller owns one opaque session. Returned strings remain valid until
//! the next edit, cancellation or free. No client calls occur while Rust borrows the session.
#![cfg(target_os = "macos")]
mod host;
mod runtime;
mod view;
pub use host::{SETTINGS_KEY, VERSION, services, user_root};
#[cfg(any(test, feature = "samples"))]
use modian_core::Options;
use modian_core::appearance::{self, Highlight, Motif};
use modian_core::{Command, Engine, Key, Stage};
pub use modian_profile as store;
#[cfg(test)]
use view::md_page;

use std::panic::{AssertUnwindSafe, catch_unwind};

// Mirrors MDStyle in Panel.h. Keep the wire IDs independent of Rust enum layout.
#[repr(C)]
struct Style {
    colors: [u32; 9],
    radius: u8,
    serif: bool,
    highlight: u8,
    motif: u8,
}

#[unsafe(no_mangle)]
extern "C" fn md_style(skin: usize, dark: bool, accent: usize) -> Style {
    let style = appearance::skin(skin);
    let p = appearance::palette_for(skin, accent, dark);
    Style {
        colors: [
            p.canvas,
            p.paper,
            p.ink,
            p.muted,
            p.edge,
            p.accent,
            p.on_accent,
            p.soft,
            p.detail,
        ],
        radius: style.radius,
        serif: style.serif,
        highlight: match style.highlight {
            Highlight::Block => 0,
            Highlight::Pill => 1,
            Highlight::Outline => 2,
            Highlight::Rail => 3,
            Highlight::Underline => 4,
            Highlight::Seal => 5,
        },
        motif: match style.motif {
            Motif::Ink => 0,
            Motif::Bamboo => 1,
            Motif::Waves => 2,
            Motif::Plum => 3,
            Motif::Lantern => 4,
            Motif::Moon => 5,
            Motif::Mountain => 6,
            Motif::Cloud => 7,
            Motif::Seal => 8,
            Motif::Weave => 9,
            Motif::Lotus => 10,
            Motif::Snow => 11,
            Motif::Ginkgo => 12,
        },
    }
}

struct Session {
    engine: Engine,
    revision: Option<u64>,
    pending: Option<Engine>,
    text: String,
    chinese: bool,
    next_chinese: bool,
    sound: u8,
}
const PASS: u8 = 0;
const READY: u8 = 1;
const SETTINGS: u8 = 2;
const WORDS: u8 = 3;
const CTRL: u8 = 1;
const SHIFT: u8 = 2;
const DIGIT: u8 = 4;
const PAD: u8 = 8;
const CAPS: u8 = 16;

impl Session {
    fn new(engine: Engine, revision: Option<u64>) -> Self {
        let chinese = !engine.options().start_english;
        Self {
            engine,
            revision,
            pending: None,
            text: String::new(),
            chinese,
            next_chinese: chinese,
            sound: 0,
        }
    }
    fn view(&self) -> &Engine {
        self.pending.as_ref().unwrap_or(&self.engine)
    }
    fn discard(&mut self) {
        self.pending = None;
        self.text.clear();
        self.next_chinese = self.chinese;
        self.sound = 0;
    }
    fn prepare(&mut self, cmd: Command, after_digit: bool) -> u8 {
        self.discard();
        let mut next = self.engine.clone();
        match cmd {
            Command::Settings => return SETTINGS,
            Command::Dictionary => return WORDS,
            Command::Toggle if !next.composing() => self.next_chinese = !self.chinese,
            Command::Input(_) | Command::Toggle | Command::FinishSwitch => {
                let key = if let Command::Input(k) = cmd {
                    k
                } else {
                    self.next_chinese = !self.chinese;
                    next.finish_switch()
                };
                if after_digit && next.decimal_mark(key).is_some() {
                    return PASS;
                }
                let Some(text) = next.feed(key) else {
                    return PASS;
                };
                self.text = text;
                if next.alert(key) {
                    self.sound = next.options().general_tone as u8 + 1;
                }
            }
            change => {
                let mut options = next.options().clone();
                if !change.change(&mut options) {
                    return PASS;
                }
                next.configure(options);
            }
        }
        self.pending = Some(next);
        READY
    }
    fn translate(&self, c: u16, vk: u16, flags: u8) -> Option<Command> {
        let e = &self.engine;
        let o = e.options();
        let composing = e.composing();
        let ctrl = flags & CTRL != 0;
        let shift = flags & SHIFT != 0;
        if ctrl && !shift && composing && (49..=57).contains(&vk) {
            let key = Key::Promote(usize::from(vk - 49));
            if e.accepts(key) {
                return Some(Command::Input(key));
            }
        }
        if (ctrl || shift) && vk > 0 && vk < 256 {
            let chord = usize::from(vk) + usize::from(ctrl) * 256 + usize::from(shift) * 512;
            if let Some(cmd) = e.shortcut(chord, self.chinese, composing) {
                return Some(cmd);
            }
        }
        if ctrl {
            return None;
        }
        // Mac keyboards label backspace "delete". Its hardware key is mapped
        // before inspecting characters: clients send 0x08, 0x7f or no text.
        let key = match (vk, c) {
            (8, _) => Key::Backspace,
            (46, _) => Key::Delete,
            (_, 8 | 0x7f) => Key::Backspace,
            (_, 0xf728) => Key::Delete,
            (9, _) | (_, 9 | 25) if shift && composing && o.tab_pages => Key::PagePrev,
            (_, 0xf700..=0xf703 | 0xf729 | 0xf72b | 3 | 13) if shift => return None,
            (_, 0xf700 | 0xf702) => Key::Prev,
            (_, 0xf701 | 0xf703) => Key::Next,
            (_, 0xf72c) => Key::PagePrev,
            (_, 0xf72d) => Key::PageNext,
            (_, 0xf729) => Key::Home,
            (_, 0xf72b) => Key::End,
            (_, 3 | 10) => Key::Enter,
            (_, 9 | 13 | 27 | 32..=126) => Key::from(c as u8 as char),
            _ => return None,
        };
        if flags & PAD != 0 && !o.numpad && (48..=57).contains(&c) && e.stage() != Stage::English {
            return None;
        }
        if !self.chinese && !composing && o.temp_chinese && key.matches(o.temp_key) {
            return Some(Command::Input(Key::OnceChinese));
        }
        if !composing && (!self.chinese || flags & CAPS != 0) {
            return o
                .full_width
                .then(|| key.printable().map(|ch| Command::Input(Key::Wide(ch))))
                .flatten();
        }
        if !composing && !e.accepts(key) {
            return None;
        }
        Some(Command::Input(key))
    }
}

#[unsafe(no_mangle)]
extern "C" fn md_new() -> *mut Session {
    Box::into_raw(Box::new(runtime::open()))
}
#[cfg(feature = "samples")]
#[unsafe(no_mangle)]
extern "C" fn md_sample(skin: usize, size: usize, vertical: bool) -> *mut Session {
    let o = Options {
        skin,
        font_size: size,
        vertical,
        ..Options::default()
    };
    Box::into_raw(Box::new(Session::new(Engine::new(o, services()), None)))
}
#[unsafe(no_mangle)]
unsafe extern "C" fn md_free(session: *mut Session) {
    if !session.is_null() {
        // SAFETY: the controller owns this non-null allocation exactly once.
        drop(unsafe { Box::from_raw(session) });
    }
}
#[unsafe(no_mangle)]
extern "C" fn md_cancel(s: &mut Session) {
    s.discard();
    s.engine.reset();
    runtime::sync(s);
}
#[unsafe(no_mangle)]
extern "C" fn md_decimal(s: &Session, c: u16) -> bool {
    c < 128 && s.engine.decimal_mark(Key::Char(c as u8 as char)).is_some()
}
#[unsafe(no_mangle)]
extern "C" fn md_needs_english_context(s: &Session) -> bool {
    s.pending
        .as_ref()
        .is_some_and(|next| next.needs_english_context(s.engine.composing()))
}
#[unsafe(no_mangle)]
extern "C" fn md_set_english_context(s: &mut Session, left: u16, right: u16) {
    if let Some(next) = &mut s.pending {
        let unit = |c: u16| char::from_u32(u32::from(c)).filter(|&c| c != '\0');
        next.set_english_context(unit(left), unit(right));
    }
}
#[unsafe(no_mangle)]
extern "C" fn md_key(s: &mut Session, c: u16, vk: u16, flags: u8) -> u8 {
    catch_unwind(AssertUnwindSafe(|| {
        runtime::sync(s);
        match s.translate(c, vk, flags) {
            Some(cmd) => s.prepare(cmd, flags & DIGIT != 0),
            None => {
                s.discard();
                if !s.engine.composing() {
                    s.engine.break_sequence();
                }
                PASS
            }
        }
    }))
    .unwrap_or(PASS)
}
#[unsafe(no_mangle)]
extern "C" fn md_shift(s: &mut Session, right: bool) -> bool {
    runtime::sync(s);
    s.engine
        .shift_tap(right)
        .is_some_and(|c| s.prepare(c, false) == READY)
}
#[unsafe(no_mangle)]
extern "C" fn md_action(s: &mut Session, index: usize) -> bool {
    use Command::*;
    let commands = [Toggle, Scheme, Width, Marks, Script, Single, Floating];
    commands
        .get(index)
        .is_some_and(|&c| s.prepare(c, false) == READY)
}
#[unsafe(no_mangle)]
extern "C" fn md_choose(s: &mut Session, index: usize) -> bool {
    let o = s.engine.options();
    if !o.mouse_select || index >= s.engine.page_items().len() {
        return false;
    }
    let absolute = s.engine.page() * o.page_size + index;
    catch_unwind(AssertUnwindSafe(|| {
        s.prepare(Command::Input(Key::Choose(absolute)), false) == READY
    }))
    .unwrap_or(false)
}
#[unsafe(no_mangle)]
extern "C" fn md_accept(s: &mut Session) {
    if let Some(mut next) = s.pending.take() {
        let changes = next.take_changes();
        if s.revision.is_some() && !changes.is_empty() {
            runtime::publish(&next, changes);
        }
        s.engine = next;
        s.chinese = s.next_chinese;
        runtime::sync(s);
    }
}

#[cfg(test)]
mod tests;
