//! A complete, immutable candidate layout for a single page. Measurements
//! are taken once per code change. Moving the caret only moves the window.
use crate::{Engine, Key, Options, Source, Stage, surface::*};
use std::rc::Rc;
use windows_sys::Win32::{
    Foundation::HWND,
    Graphics::Gdi::*,
    UI::{Accessibility::*, WindowsAndMessaging::*},
};

pub struct Fonts {
    main: Font,
    small: Font,
    code: Font,
    pub dpi: i32,
    size: i32,
    face: String,
    compact: bool,
    bold: bool,
}
impl Fonts {
    pub fn get(current: Option<Rc<Self>>, o: &Options, d: i32) -> Rc<Self> {
        let size = o.font_size as i32;
        if let Some(f) = current
            && (f.dpi, f.size, f.compact, f.bold) == (d, size, o.compact, o.bold)
            && f.face == o.typeface
        {
            return f;
        }
        let small = if o.compact {
            11.max(size - 4)
        } else {
            12.max(size - 5)
        };
        Rc::new(Self {
            main: Font::new(
                scale(size, d),
                if o.bold { FW_BOLD } else { FW_NORMAL },
                &o.typeface,
            ),
            small: Font::new(scale(small, d), FW_NORMAL, "Segoe UI"),
            code: Font::new(
                scale((size - 1).max(if o.compact { 12 } else { 15 }), d),
                FW_SEMIBOLD,
                "Consolas",
            ),
            dpi: d,
            size,
            face: o.typeface.clone(),
            compact: o.compact,
            bold: o.bold,
        })
    }
}
#[derive(Clone)]
pub struct Item {
    pub word: String,
    pub hint: String,
    pub index: usize,
    pub area: Bounds,
    word_width: i32,
    hint_width: i32,
}
pub struct Frame {
    pub fonts: Rc<Fonts>,
    pub items: Vec<Item>,
    pub selected: usize,
    pub generation: usize,
    pub width: i32,
    pub height: i32,
    pub follow: bool,
    pub gap: i32,
    pub wheel: bool,
    mouse: bool,
    numbers: bool,
    dark: bool,
    contrast: bool,
    accent: usize,
    pad: i32,
    header: i32,
    num_width: i32,
    right: i32,
    hint_gap: i32,
    page_width: i32,
    tag_width: i32,
    prev: Bounds,
    next: Bounds,
    tag: String,
    code: String,
    page: String,
}
impl Frame {
    pub fn new(w: HWND, fonts: Rc<Fonts>, generation: usize, anchor: Bounds, e: &Engine) -> Self {
        let o = e.options();
        let code = match e.stage() {
            Stage::English if !e.inline_text().is_empty() => e.inline_text(),
            Stage::Symbols => "Shift + Esc",
            Stage::Create => "造词",
            _ => e.code(),
        };
        let mut tag = e.description().to_owned();
        if o.traditional {
            tag.push_str(" · 繁")
        }
        if o.full_width {
            tag.push_str(" · 全")
        }
        let page = if e.page_count() > 1 {
            format!("{}/{}", e.page() + 1, e.page_count())
        } else {
            String::new()
        };
        let mut hc = HIGHCONTRASTW {
            cbSize: size_of::<HIGHCONTRASTW>() as u32,
            ..Default::default()
        };
        let contrast = unsafe {
            SystemParametersInfoW(
                SPI_GETHIGHCONTRAST,
                hc.cbSize,
                (&mut hc as *mut HIGHCONTRASTW).cast(),
                0,
            ) != 0
        } && hc.dwFlags & HCF_HIGHCONTRASTON != 0;
        let c = o.compact;
        let d = fonts.dpi;
        let s = |v| scale(v, d);
        let choose = |a, b| s(if c { a } else { b });
        let pad = choose(4, 7);
        let gap = choose(2, 3);
        let button = choose(19, 25);
        let work = work_area(anchor);
        let max_w = (work.right - work.left - 2 * pad).max(1);
        let max_h = (work.bottom - work.top - 2 * pad).max(1);
        let dc = unsafe { GetDC(w) };
        let digit = fonts.small.measure(dc, "8");
        let header = if c {
            s(fonts.size + 7).max(digit.cy + s(3))
        } else {
            s(fonts.size + 17)
        };
        let row = if c {
            s(fonts.size + 10).max(fonts.main.measure(dc, "中").cy + s(3))
        } else {
            s(fonts.size + 18)
        };
        let right = choose(6, 9);
        let hint_gap = choose(5, 7);
        let num_width = if !o.show_number {
            right
        } else if c {
            digit.cx + s(9)
        } else {
            s(24)
        };
        let page_width = if c {
            fonts.small.measure(dc, &page).cx + s(10)
        } else {
            s(53)
        };
        let extra = if c {
            4 * pad
                + s(12)
                + if page.is_empty() {
                    0
                } else {
                    2 * button + page_width
                }
        } else if page.is_empty() {
            s(50)
        } else {
            s(144)
        };
        let limit = if c { max_w.min(s(460)) } else { max_w };
        let tag_width = fonts.small.measure(dc, &tag).cx;
        let min_w =
            limit.min(choose(116, 210).max(fonts.code.measure(dc, code).cx + tag_width + extra));
        let mut horizontal = 2 * pad;
        let mut longest = 0;
        let first = e.page() * o.page_size;
        let mut items = Vec::with_capacity(o.page_size);
        for (i, item) in e.page_items().iter().enumerate() {
            let force = matches!(e.stage(), Stage::Create | Stage::Lookup);
            let hint = if force {
                item.hint.as_str()
            } else if !o.show_code {
                ""
            } else if o.code_style == 1 && item.source == Source::Completion {
                item.hint.strip_prefix(e.code()).unwrap_or(&item.hint)
            } else if item.hint != e.code() || o.code_style == 2 {
                &item.hint
            } else {
                ""
            };
            let word_width = fonts.main.measure(dc, &item.text).cx;
            let hint_width = if hint.is_empty() {
                0
            } else {
                fonts.small.measure(dc, hint).cx
            };
            let full = word_width
                + num_width
                + right
                + s(1)
                + if hint_width == 0 {
                    0
                } else {
                    hint_width + hint_gap
                };
            if i > 0 {
                horizontal += gap
            }
            items.push(Item {
                index: first + i,
                word: item.text.clone(),
                hint: hint.into(),
                word_width,
                hint_width,
                area: rect(
                    horizontal - pad,
                    header,
                    horizontal - pad + full,
                    header + row,
                ),
            });
            horizontal += full;
            longest = longest.max(full);
        }
        unsafe {
            ReleaseDC(w, dc);
        }
        let count = items.len() as i32;
        let (width, height) = if o.vertical || horizontal > max_w.min(choose(620, 850)) {
            let width = (longest + 2 * pad).clamp(min_w, limit);
            let gaps = gap * (count - 1).max(0);
            let fit = row.min(((max_h - header - pad - gaps) / count.max(1)).max(1));
            for (i, item) in items.iter_mut().enumerate() {
                let y = header + i as i32 * (fit + gap);
                item.area = rect(pad, y, width - pad, y + fit);
            }
            (width, header + count * fit + gaps + pad)
        } else {
            (
                horizontal.clamp(min_w, max_w),
                header + if count == 0 { choose(2, 4) } else { row + pad },
            )
        };
        let next = rect(width - pad - button, s(1), width - pad, header - s(1));
        let prev = rect(next.left - button, next.top, next.left, next.bottom);
        Self {
            fonts,
            items,
            selected: e.selected().saturating_sub(first),
            generation,
            width,
            height,
            follow: o.follow,
            gap: s(o.gap as i32),
            wheel: o.wheel,
            mouse: o.mouse_select,
            numbers: o.show_number,
            dark: dark(o.theme),
            contrast,
            accent: o.accent,
            pad,
            header,
            num_width,
            right,
            hint_gap,
            page_width,
            tag_width: tag_width + s(4),
            prev,
            next,
            tag,
            code: code.into(),
            page,
        }
    }
    pub fn hit(&self, x: i32, y: i32) -> Option<Key> {
        if !self.page.is_empty() {
            if inside(self.next, x, y) {
                return Some(Key::PageNext);
            }
            if inside(self.prev, x, y) {
                return Some(Key::PagePrev);
            }
        }
        if !self.mouse {
            return None;
        }
        self.items
            .iter()
            .find(|item| inside(item.area, x, y))
            .map(|it| Key::Choose(it.index))
    }

    pub fn draw(&self, dc: HDC, hover: Option<Key>) {
        let color = |index, light, dark| {
            if self.contrast {
                unsafe { GetSysColor(index) }
            } else if self.dark {
                dark
            } else {
                light
            }
        };
        let bg = color(COLOR_WINDOW, rgb(255, 255, 255), rgb(34, 37, 40));
        let text = color(COLOR_WINDOWTEXT, rgb(31, 42, 46), rgb(241, 245, 247));
        let subtle = color(COLOR_GRAYTEXT, rgb(89, 108, 112), rgb(175, 193, 195));
        let border = color(COLOR_WINDOWFRAME, rgb(203, 215, 214), rgb(69, 78, 79));
        const INK: [u32; 6] = [
            rgb(12, 102, 89),
            rgb(27, 86, 172),
            rgb(155, 50, 47),
            rgb(99, 64, 159),
            rgb(124, 75, 6),
            rgb(45, 53, 59),
        ];
        const TINT: [u32; 6] = [
            rgb(132, 223, 202),
            rgb(149, 203, 255),
            rgb(255, 180, 170),
            rgb(208, 184, 250),
            rgb(249, 200, 126),
            rgb(214, 221, 225),
        ];
        let active = color(COLOR_HIGHLIGHT, INK[self.accent], TINT[self.accent]);
        let contrast = color(COLOR_HIGHLIGHTTEXT, rgb(255, 255, 255), rgb(12, 44, 38));
        let hot = color(COLOR_BTNFACE, rgb(234, 244, 241), rgb(54, 67, 68));
        let f = &self.fonts;
        let s = |v| scale(v, f.dpi);
        let head = self.header;
        fill(dc, rect(0, 0, self.width, self.height), border, 0);
        fill(dc, rect(1, 1, self.width - 1, self.height - 1), bg, 0);
        unsafe {
            SetBkMode(dc, TRANSPARENT as i32);
        }
        let mut end = self.width - 2 * self.pad;
        if !self.page.is_empty() {
            let font = if f.compact { &f.code } else { &f.main };
            for (key, r, label) in [
                (Key::PagePrev, self.prev, "‹"),
                (Key::PageNext, self.next, "›"),
            ] {
                if hover == Some(key) {
                    fill(dc, r, hot, s(7))
                }
                font.draw(dc, label, r, text, DT_CENTER)
            }
            end = self.prev.left - self.page_width;
            f.small.draw(
                dc,
                &self.page,
                rect(end, 1, self.prev.left - s(2), head),
                subtle,
                DT_RIGHT,
            );
        }
        let tag = rect(end - self.tag_width, 1, end, head);
        f.small.draw(dc, &self.tag, tag, subtle, DT_RIGHT);
        f.code.draw(
            dc,
            &self.code,
            rect(2 * self.pad, 1, tag.left - s(6), head),
            active,
            DT_LEFT,
        );
        for (i, item) in self.items.iter().enumerate() {
            let r = item.area;
            let selected = i == self.selected;
            if selected || hover == Some(Key::Choose(item.index)) {
                fill(
                    dc,
                    r,
                    if selected { active } else { hot },
                    s(if f.compact { 8 } else { 12 }),
                )
            }
            let aux = if selected { contrast } else { subtle };
            let left = r.left + self.num_width;
            if self.numbers {
                f.small.draw(
                    dc,
                    &(i + 1).to_string(),
                    rect(r.left + s(2), r.top, left - s(1), r.bottom),
                    aux,
                    DT_CENTER,
                )
            }
            let mut right = r.right - self.right;
            let start = right - item.hint_width;
            if item.hint_width > 0 && start >= left + item.word_width.min(s(f.size)) + self.hint_gap
            {
                f.small.draw(
                    dc,
                    &item.hint,
                    rect(start, r.top, right, r.bottom),
                    aux,
                    DT_LEFT,
                );
                right = start - self.hint_gap;
            }
            f.main.draw(
                dc,
                &item.word,
                rect(left, r.top, right, r.bottom),
                if selected { contrast } else { text },
                DT_LEFT,
            );
        }
    }
}
