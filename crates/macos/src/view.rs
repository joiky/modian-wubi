//! Borrowed UTF-8 and fixed-size wire structures for Panel.h. The Cocoa view
//! retains only its own strings and glyph runs, never a pointer to an engine.
use super::*;
use modian_core::panel::{CAPACITY, Layout, Metrics, Rect};
#[repr(C)]
pub(super) struct Page {
    pub(super) visible: bool,
    pub(super) vertical: bool,
    pub(super) numbers: bool,
    pub(super) mouse: bool,
    wheel: bool,
    pub(super) bold: bool,
    compact: bool,
    follow: bool,
    force: bool,
    chinese: bool,
    pub(super) traditional: bool,
    wide: bool,
    punctuation: bool,
    single: bool,
    show_mode: bool,
    pub(super) size: u8,
    pub(super) gap: u8,
    mode: u8,
    table: u8,
    status: u8,
    theme: u8,
    skin: u8,
    accent: u8,
    sound: u8,
    pub(super) selected: usize,
    pub(super) page: usize,
    pub(super) pages: usize,
    pub(super) count: usize,
}
#[unsafe(no_mangle)]
pub(super) extern "C" fn md_page(s: &Session) -> Page {
    let e = s.view();
    let o = e.options();
    Page {
        visible: e.composing(),
        vertical: o.vertical,
        numbers: o.show_number,
        mouse: o.mouse_select,
        wheel: o.wheel,
        bold: o.bold,
        compact: o.compact,
        follow: o.follow,
        force: o.force_follow,
        chinese: e.once() || s.next_chinese && e.stage() != Stage::English,
        traditional: o.traditional,
        wide: o.full_width,
        punctuation: o.punctuation,
        single: o.single_only,
        show_mode: o.show_mode,
        size: o.font_size as u8,
        gap: o.gap as u8,
        mode: o.mode as u8,
        table: o.table as u8,
        status: o.status_bar as u8,
        theme: o.theme as u8,
        skin: o.skin as u8,
        accent: o.accent as u8,
        sound: s.sound,
        selected: e.selected() % o.page_size,
        page: e.page(),
        pages: e.page_count(),
        count: e.page_items().len(),
    }
}
#[repr(C)]
struct Text {
    data: *const u8,
    length: usize,
}
#[unsafe(no_mangle)]
extern "C" fn md_output(s: &Session, index: usize) -> Text {
    let e = s.view();
    let value = match index {
        0 => &s.text,
        1 => e.inline_text(),
        2 => e.panel_code(),
        3 => e.description(),
        4..=21 => e.page_items().get((index - 4) / 2).map_or("", |item| {
            if index.is_multiple_of(2) {
                &item.text
            } else {
                e.candidate_hint(item)
            }
        }),
        22 => &e.options().typeface,
        23..=27 => appearance::status_labels(e.options(), md_page(s).chinese)[index - 23],
        #[cfg(feature = "samples")]
        28 => appearance::skin(e.options().skin).name,
        _ => "",
    };
    Text {
        data: value.as_ptr(),
        length: value.len(),
    }
}
#[repr(C)]
struct Measure {
    width: i32,
    height: i32,
    previous_width: i32,
    previous_height: i32,
    digit_width: i32,
    main_height: i32,
    digit_height: i32,
    code: i32,
    tag: i32,
    page: i32,
    words: [i32; CAPACITY],
    hints: [i32; CAPACITY],
}
#[repr(C)]
struct Geometry {
    layout: Layout,
    numbers: [Rect; CAPACITY],
    words: [Rect; CAPACITY],
    hints: [Rect; CAPACITY],
}
#[unsafe(no_mangle)]
extern "C" fn md_layout(page: &Page, m: &Measure) -> Geometry {
    let metrics = Metrics::new(
        page.size as i32,
        page.compact,
        page.numbers,
        96,
        m.digit_width,
        m.main_height,
        m.digit_height,
    )
    .with_previous_size(m.previous_width, m.previous_height);
    let n = page.count.min(CAPACITY);
    let widths: [i32; CAPACITY] =
        std::array::from_fn(|i| metrics.item_width(m.words[i], m.hints[i]));
    let layout = metrics.layout(
        m.width,
        m.height,
        page.vertical,
        m.code,
        m.tag,
        m.page,
        &widths[..n],
    );
    let mut result = Geometry {
        layout,
        numbers: Default::default(),
        words: Default::default(),
        hints: Default::default(),
    };
    for i in 0..n {
        let cell = layout.cells[i];
        let (word, hint) = metrics.text_bounds(cell, m.words[i], m.hints[i]);
        result.words[i] = word;
        result.hints[i] = hint.unwrap_or_default();
        result.numbers[i] = Rect {
            left: cell.left + 2,
            right: word.left - 1,
            ..cell
        };
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &Session, index: usize) -> &str {
        let value = md_output(s, index);
        // SAFETY: md_output borrows an immutable session. The UTF-8 slice
        // does not outlive the borrow or cross a call which mutates it.
        let bytes = unsafe { std::slice::from_raw_parts(value.data, value.length) };
        std::str::from_utf8(bytes).unwrap()
    }
    #[test]
    fn ffi_page_agrees_with_the_engine_and_text_bounds() {
        for vertical in [false, true] {
            let o = Options {
                vertical,
                page_size: 9,
                ..Options::default()
            };
            let mut s = Session::new(Engine::new(o, services()), None);
            assert_eq!(md_key(&mut s, 119, 87, 0), READY);
            md_accept(&mut s);
            let page = md_page(&s);
            assert_eq!(page.count, 9);
            assert_eq!(text(&s, 0), "");
            assert_eq!(text(&s, 1), "w");
            assert_eq!(text(&s, 2), "w");
            assert_eq!(text(&s, 3), "五笔");
            assert_eq!(text(&s, 22), s.engine.options().typeface);
            assert_eq!(text(&s, usize::MAX), "");
            for i in 23..=27 {
                assert!(!text(&s, i).is_empty());
            }
            let mut m = Measure {
                width: 1024,
                height: 700,
                previous_width: 0,
                previous_height: 0,
                digit_width: 8,
                main_height: 18,
                digit_height: 14,
                code: 20,
                tag: 30,
                page: 26,
                words: [14; CAPACITY],
                hints: [0; CAPACITY],
            };
            for (i, c) in s.engine.page_items().iter().enumerate() {
                assert_eq!(text(&s, 4 + 2 * i), c.text);
                let hint = s.engine.candidate_hint(c);
                assert_eq!(text(&s, 5 + 2 * i), hint);
                m.hints[i] = hint.len() as i32 * 7;
            }
            let g = md_layout(&page, &m);
            for i in 0..page.count {
                let cell = g.layout.cells[i];
                assert!(cell.left <= g.numbers[i].left && g.numbers[i].right < g.words[i].left);
                assert!(cell.right >= g.words[i].right && !g.words[i].is_empty());
                assert_eq!(g.hints[i].is_empty(), m.hints[i] == 0);
                assert_eq!(cell.top == g.layout.header, !vertical || i == 0);
            }
            assert!(md_choose(&mut s, 0));
            assert_eq!(text(&s, 0), "人");
            assert_eq!(text(&s, 1), "");
            assert_eq!(text(&s, 4), "");
        }
    }
}
