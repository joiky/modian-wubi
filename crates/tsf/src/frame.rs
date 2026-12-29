//! A complete, immutable candidate layout for a single page. Measurements
//! are taken once per code change. Moving the caret only moves the window.
use crate::{Engine, Key, Options, surface::*};
use modian_core::appearance::skin;
use std::{cell::Cell, rc::Rc};
use windows_sys::Win32::{
    Foundation::{HWND, SIZE},
    Graphics::Gdi::*,
};

pub struct Fonts {
    main: Font,
    small: Font,
    code: Font,
    tag: Option<Font>,
    metrics: Cell<Option<(SIZE, i32)>>,
    pub dpi: i32,
    size: i32,
    face: String,
    compact: bool,
    bold: bool,
}
impl Fonts {
    pub fn get(current: Option<Rc<Self>>, o: &Options, d: i32) -> Rc<Self> {
        let size = o.font_size as i32;
        let serif = skin(o.skin).serif
            && (o.typeface.is_empty() || o.typeface.eq_ignore_ascii_case("Microsoft YaHei UI"));
        if let Some(f) = current
            && (f.dpi, f.size, f.compact, f.bold) == (d, size, o.compact, o.bold)
            && f.face == o.typeface
            && f.tag.is_some() == serif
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
            tag: serif.then(|| Font::new(scale(small.max(12), d), FW_NORMAL, "SimSun")),
            metrics: Cell::new(None),
            dpi: d,
            size,
            face: o.typeface.clone(),
            compact: o.compact,
            bold: o.bold,
        })
    }
    fn tag(&self, contrast: bool) -> &Font {
        if contrast {
            &self.small
        } else {
            self.tag.as_ref().unwrap_or(&self.small)
        }
    }
    fn metrics(&self, dc: HDC) -> (SIZE, i32) {
        if let Some(metrics) = self.metrics.get() {
            return metrics;
        }
        let metrics = (self.small.measure(dc, "8"), self.main.measure(dc, "中").cy);
        if metrics.0.cx > 0 && metrics.1 > 0 {
            self.metrics.set(Some(metrics));
        }
        metrics
    }
}
#[derive(Clone)]
pub struct Item {
    pub word: String,
    pub hint: String,
    pub index: usize,
    pub area: Bounds,
    pub(crate) word_width: i32,
    pub(crate) hint_width: i32,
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
    pub work: Bounds,
    theme: Theme,
    pub contrast: Cell<bool>,
    code_width: i32,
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
        let dc = unsafe { GetDC(w) };
        let frame = Self::layout(dc, fonts, generation, work_area(anchor), e, high_contrast());
        unsafe {
            ReleaseDC(w, dc);
        }
        frame
    }

    pub(crate) fn layout(
        dc: HDC,
        fonts: Rc<Fonts>,
        generation: usize,
        work: Bounds,
        e: &Engine,
        contrast: bool,
    ) -> Self {
        let o = e.options();
        let code = e.panel_code();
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
        let c = o.compact;
        let d = fonts.dpi;
        let s = |v| scale(v, d);
        let choose = |a, b| s(if c { a } else { b });
        let pad = choose(4, 7);
        let gap = choose(2, 3);
        let button = choose(19, 25);
        let max_w = (work.right - work.left - 2 * pad).max(1);
        let max_h = (work.bottom - work.top - 2 * pad).max(1);
        let (digit, main_height) = fonts.metrics(dc);
        let header = if c {
            s(fonts.size + 7).max(digit.cy + s(3))
        } else {
            s(fonts.size + 17)
        };
        let row = if c {
            s(fonts.size + 10).max(main_height + s(3))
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
        let page_width = (fonts.small.measure(dc, &page).cx + s(10)).max(if c { 0 } else { s(53) });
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
            s(91) + page_width
        };
        let limit = if c { max_w.min(s(460)) } else { max_w };
        let tag_width = fonts.tag(contrast).measure(dc, &tag).cx;
        let code_width = fonts.code.measure(dc, code).cx;
        let min_w = limit.min(choose(116, 210).max(code_width + tag_width + extra));
        let mut horizontal = 2 * pad;
        let mut longest = 0;
        let first = e.page() * o.page_size;
        let mut items = Vec::with_capacity(o.page_size);
        for (i, item) in e.page_items().iter().enumerate() {
            let hint = e.candidate_hint(item);
            let word_width = fonts.main.measure(dc, &item.text).cx;
            let hint_width = fonts.small.measure(dc, hint).cx;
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
        let button = button.min(((width - 2 * pad) / 3).max(1));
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
            work,
            theme: Theme::new(o),
            contrast: Cell::new(contrast),
            code_width,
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

    pub(crate) fn text_bounds(&self, item: &Item) -> (Bounds, Option<Bounds>) {
        let r = item.area;
        let left = r.left + self.num_width;
        let right = r.right - self.right;
        let start = right - item.hint_width;
        // On a small monitor preserve room for a complete word or a
        // meaningful prefix and ellipsis before spending space on the hint.
        let min_word = item
            .word_width
            .min(scale(3 * self.fonts.size, self.fonts.dpi));
        if item.hint_width > 0 && start >= left + min_word + self.hint_gap {
            (
                rect(left, r.top, start - self.hint_gap, r.bottom),
                Some(rect(start, r.top, right, r.bottom)),
            )
        } else {
            (rect(left, r.top, right, r.bottom), None)
        }
    }

    pub fn draw(&self, dc: HDC, hover: Option<Key>) {
        const LABELS: [&str; 9] = ["1", "2", "3", "4", "5", "6", "7", "8", "9"];
        let f = &self.fonts;
        let s = |v| scale(v, f.dpi);
        let contrast = self.contrast.get();
        let style = self.theme.resolve(f.dpi, contrast);
        let c = &style.colors;
        let bounds = rect(0, 0, self.width, self.height);
        let head = self.header;
        fill(dc, bounds, c.edge, 0);
        fill(dc, inset(bounds, 1), c.paper, 0);
        if c.canvas != c.paper {
            fill(dc, rect(1, 1, self.width - 1, head - s(1)), c.canvas, 0);
        }
        unsafe {
            SetBkMode(dc, TRANSPARENT as i32);
        }
        let left = 2 * self.pad;
        let mut end = self.width - left;
        if !self.page.is_empty() {
            let font = if f.compact { &f.code } else { &f.main };
            for (key, r, label) in [
                (Key::PagePrev, self.prev, "‹"),
                (Key::PageNext, self.next, "›"),
            ] {
                if hover == Some(key) {
                    style.hover(dc, r);
                }
                font.draw(dc, label, r, c.ink, DT_CENTER);
            }
            end = self.prev.left;
            if end - left >= self.page_width + self.code_width.min(s(36)) {
                end -= self.page_width;
                f.small.draw(
                    dc,
                    &self.page,
                    rect(end, 1, self.prev.left - s(2), head),
                    c.muted,
                    DT_RIGHT,
                );
            }
        }
        // Keep the code anchored to the left. The tiny motif only consumes
        // spare room between the code and its right-aligned mode label.
        let tag = rect(end - self.tag_width, 1, end, head);
        if tag.left - s(6) >= left + self.code_width.min(s(64)) {
            f.tag(contrast).draw(dc, &self.tag, tag, c.muted, DT_RIGHT);
            end = tag.left - s(6);
            if end - left >= self.code_width + s(16) {
                style.mark(dc, rect(end - s(11), 1, end + s(1), head));
            }
        }
        f.code.draw(
            dc,
            &self.code,
            rect(left, 1, end, head),
            if contrast { c.ink } else { c.accent },
            DT_LEFT,
        );
        for (i, item) in self.items.iter().enumerate() {
            let r = item.area;
            let (ink, aux) = if i == self.selected {
                let active = style.select(dc, r);
                (active, active)
            } else if hover == Some(Key::Choose(item.index)) {
                style.hover(dc, r);
                (c.ink, c.ink)
            } else {
                (c.ink, c.muted)
            };
            let (word, hint) = self.text_bounds(item);
            if self.numbers {
                f.small.draw(
                    dc,
                    LABELS[i],
                    rect(r.left + s(2), r.top, word.left - s(1), r.bottom),
                    aux,
                    DT_CENTER,
                );
            }
            if let Some(area) = hint {
                f.small.draw(dc, &item.hint, area, aux, DT_LEFT);
            }
            f.main.draw(dc, &item.word, word, ink, DT_LEFT);
        }
    }
}
