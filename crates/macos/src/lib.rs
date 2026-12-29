//! The controller owns one opaque session. Returned strings remain valid until
//! the next prepare or free. No client calls occur while Rust borrows the session.
use modian_core::appearance::{self, Highlight, Motif};
use modian_core::{Engine, Key, Options};
use std::ffi::{CString, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};

// Mirrors MDStyle in Panel.h. Keep the wire IDs independent of Rust enum layout.
#[repr(C)]
struct Style {
    colors: [u32; 9],
    radius: u8,
    serif: bool,
    highlight: u8,
    motif: u8,
    name: *const u8,
    name_len: usize,
    tone: *const u8,
    tone_len: usize,
}

#[unsafe(no_mangle)]
extern "C" fn md_skin_count() -> usize {
    appearance::SKINS.len()
}

#[unsafe(no_mangle)]
extern "C" fn md_style(skin: usize, dark: bool, accent: usize) -> Style {
    let style = appearance::skin(skin);
    let p = appearance::palette(
        &Options {
            skin,
            accent,
            ..Default::default()
        },
        dark,
    );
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
        name: style.name.as_ptr(),
        name_len: style.name.len(),
        tone: style.tone.as_ptr(),
        tone_len: style.tone.len(),
    }
}

struct Session {
    engine: Engine,
    pending: Option<Engine>,
    output: Vec<CString>,
}

#[unsafe(no_mangle)]
extern "C" fn md_new(scheme: i32, count: usize, hints: bool) -> *mut Session {
    let options = Options {
        page_size: count.clamp(3, 9),
        show_code: hints,
        table: usize::from(scheme == 1),
        mode: if scheme == 2 { 2 } else { 0 },
        ..Options::default()
    };
    Box::into_raw(Box::new(Session {
        engine: Engine::new(options, Default::default()),
        pending: None,
        output: Default::default(),
    }))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn md_free(session: *mut Session) {
    if !session.is_null() {
        drop(unsafe { Box::from_raw(session) });
    }
}

// Cocoa function-key characters are outside printable ASCII.
fn decode(c: u16) -> Option<Key> {
    Some(match c {
        0x7f => Key::Backspace,
        0xf700 | 0xf702 => Key::Prev,
        0xf701 | 0xf703 => Key::Next,
        0xf72c => Key::PagePrev,
        0xf72d => Key::PageNext,
        0xf729 => Key::Home,
        0xf72b => Key::End,
        3 => Key::Enter,
        9 | 13 | 27 | 32..=126 => Key::from(c as u8 as char),
        _ => return None,
    })
}

fn prepare(s: &mut Session, key: Key, digit_before: bool) -> Option<()> {
    s.pending = None;
    if !s.engine.accepts(key) || (digit_before && s.engine.decimal_mark(key).is_some()) {
        return None;
    }
    let mut next = s.engine.clone();
    let text = next.feed(key)?;
    // Text, preedit, code, mode, then alternating candidate and hint strings.
    let mut fields = vec![
        CString::new(text).ok()?,
        CString::new(next.inline_text()).ok()?,
    ];
    if next.composing() {
        fields.push(CString::new(next.panel_code()).ok()?);
        fields.push(CString::new(next.description()).ok()?);
        for item in next.page_items() {
            fields.push(CString::new(item.text.as_str()).ok()?);
            fields.push(CString::new(next.candidate_hint(item)).ok()?);
        }
    }
    s.output = fields;
    s.pending = Some(next);
    Some(())
}

#[unsafe(no_mangle)]
extern "C" fn md_prepare(s: &mut Session, c: u16, digit_before: bool) -> bool {
    catch_unwind(AssertUnwindSafe(|| prepare(s, decode(c)?, digit_before)))
        .ok()
        .flatten()
        .is_some()
}

#[repr(C)]
#[derive(Default)]
struct Page {
    visible: bool,
    selected: usize,
    page: usize,
    pages: usize,
    count: usize,
}

#[unsafe(no_mangle)]
extern "C" fn md_page(s: &Session) -> Page {
    let Some(e) = &s.pending else {
        return Page::default();
    };
    Page {
        visible: e.composing(),
        selected: e.selected() % e.options().page_size,
        page: e.page(),
        pages: e.page_count(),
        count: e.page_items().len(),
    }
}

#[unsafe(no_mangle)]
extern "C" fn md_choose(s: &mut Session, index: usize) -> bool {
    if index >= s.engine.page_items().len() {
        return false;
    }
    let absolute = s.engine.page() * s.engine.options().page_size + index;
    catch_unwind(AssertUnwindSafe(|| {
        prepare(s, Key::Choose(absolute), false)
    }))
    .ok()
    .flatten()
    .is_some()
}

#[unsafe(no_mangle)]
extern "C" fn md_output(s: &Session, index: usize) -> *const c_char {
    s.output.get(index).map_or(std::ptr::null(), |v| v.as_ptr())
}

#[unsafe(no_mangle)]
extern "C" fn md_accept(s: &mut Session) {
    if let Some(next) = s.pending.take() {
        s.engine = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn skins_and_mouse_selection() {
        for i in 0..md_skin_count() {
            for dark in [true, false] {
                let style = md_style(i, dark, 0);
                assert_eq!(style.colors[5], appearance::skin_palette(i, dark).accent);
                assert_eq!(style.motif as usize, i);
            }
        }
        let mut s = unsafe { Box::from_raw(md_new(0, 3, false)) };
        for c in "khlg".encode_utf16() {
            assert!(md_prepare(&mut s, c, false));
            md_accept(&mut s);
        }
        assert!(!md_choose(&mut s, usize::MAX));
        assert!(md_choose(&mut s, 1));
        assert_eq!(s.output[0].to_str().unwrap(), "跨国");
        assert!(!md_page(&s).visible);
    }

    #[test]
    fn client_transactions() {
        let mut s = unsafe { Box::from_raw(md_new(0, 5, true)) };
        assert!(md_prepare(&mut s, 119, false));
        assert!(!s.engine.composing());
        assert!(!md_prepare(&mut s, 46, true));
        let mut text = String::new();
        for c in "wqvx\u{7f}b khlg w\x1b".encode_utf16() {
            assert!(md_prepare(&mut s, c, false));
            text.push_str(s.output[0].to_str().unwrap());
            md_accept(&mut s);
        }
        assert_eq!(text, "你好中国");
        assert!(!s.engine.composing());
    }
}
