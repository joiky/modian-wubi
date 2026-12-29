//! The controller owns one opaque session. Returned strings remain valid until
//! the next prepare or free. No client calls occur while Rust borrows the session.
use modian_core::{Engine, Key, Options};
use std::ffi::{CString, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};

struct Session {
    engine: Engine,
    pending: Option<Engine>,
    output: [CString; 3],
}

#[unsafe(no_mangle)]
extern "C" fn md_new(scheme: i32) -> *mut Session {
    let options = Options {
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
    let mut panel = String::new();
    if next.composing() {
        panel.push_str(next.panel_code());
        if next.page_count() > 1 {
            panel.push_str(&format!("  {}/{}", next.page() + 1, next.page_count()));
        }
        for (i, item) in next.page_items().iter().enumerate() {
            let marker = if i == next.selected() % next.options().page_size {
                "▸"
            } else {
                " "
            };
            panel.push_str(&format!(
                "\n{marker} {}  {}  {}",
                i + 1,
                item.text,
                next.candidate_hint(item)
            ));
        }
    }
    s.output = [
        CString::new(text).ok()?,
        CString::new(next.inline_text()).ok()?,
        CString::new(panel).ok()?,
    ];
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
    fn client_transactions() {
        let mut s = unsafe { Box::from_raw(md_new(0)) };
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
