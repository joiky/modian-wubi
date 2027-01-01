//! A complete, immutable candidate layout for a single page. Measurements
//! are taken once per code change. Moving the caret only moves the window.
use crate::{Engine, Key, Options, surface::*};
use modian_core::{
    appearance::skin,
    panel::{CAPACITY, Layout, Metrics, Rect},
};
fn bounds(area: Rect) -> Bounds {
    rect(area.left, area.top, area.right, area.bottom)
}
fn geometry(r: Bounds) -> Rect {
    Rect {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}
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
    layout: Layout,
    metrics: Metrics,
    tag: String,
    code: String,
    page: String,
}
impl Frame {
    pub fn new(
        w: HWND,
        fonts: Rc<Fonts>,
        generation: usize,
        anchor: Bounds,
        e: &Engine,
        previous: (i32, i32),
    ) -> Self {
        let dc = unsafe { GetDC(w) };
        let frame = Self::layout(
            dc,
            fonts,
            generation,
            work_area(anchor),
            e,
            high_contrast(),
            previous,
        );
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
        previous: (i32, i32),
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
        let d = fonts.dpi;
        let s = |v| scale(v, d);
        let (digit, main_height) = fonts.metrics(dc);
        let metrics = Metrics::new(
            fonts.size,
            o.compact,
            o.show_number,
            d,
            digit.cx,
            main_height,
            digit.cy,
        );
        let max_w = (work.right - work.left - 2 * metrics.pad).max(1);
        let max_h = (work.bottom - work.top - 2 * metrics.pad).max(1);
        let mut widths = [0; CAPACITY];
        let first = e.page() * o.page_size;
        let mut items = Vec::with_capacity(o.page_size);
        for (i, item) in e.page_items().iter().enumerate() {
            let hint = e.candidate_hint(item);
            let word_width = fonts.main.measure(dc, &item.text).cx;
            let hint_width = fonts.small.measure(dc, hint).cx;
            widths[i] = metrics.item_width(word_width, hint_width);
            items.push(Item {
                index: first + i,
                word: item.text.to_string(),
                hint: hint.into(),
                word_width,
                hint_width,
                area: Bounds::default(),
            });
        }
        let layout = metrics.with_previous_size(previous.0, previous.1).layout(
            max_w,
            max_h,
            o.vertical,
            fonts.code.measure(dc, code).cx,
            fonts.tag(contrast).measure(dc, &tag).cx,
            fonts.small.measure(dc, &page).cx,
            &widths[..items.len()],
        );
        for (item, cell) in items.iter_mut().zip(layout.cells) {
            item.area = bounds(cell);
        }
        Self {
            fonts,
            items,
            selected: e.selected().saturating_sub(first),
            generation,
            width: layout.width,
            height: layout.height,
            follow: o.follow,
            gap: s(o.gap as i32),
            wheel: o.wheel,
            mouse: o.mouse_select,
            numbers: o.show_number,
            work,
            theme: Theme::new(o),
            contrast: Cell::new(contrast),
            layout,
            metrics,
            tag,
            code: code.into(),
            page,
        }
    }
    pub fn hit(&self, x: i32, y: i32) -> Option<Key> {
        if !self.page.is_empty() {
            if inside(bounds(self.layout.next), x, y) {
                return Some(Key::PageNext);
            }
            if inside(bounds(self.layout.prev), x, y) {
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
        let (word, hint) =
            self.metrics
                .text_bounds(geometry(item.area), item.word_width, item.hint_width);
        (bounds(word), hint.map(bounds))
    }

    pub fn draw(&self, dc: HDC, hover: Option<Key>) {
        const LABELS: [&str; 9] = ["1", "2", "3", "4", "5", "6", "7", "8", "9"];
        let f = &self.fonts;
        let s = |v| scale(v, f.dpi);
        let contrast = self.contrast.get();
        let style = self.theme.resolve(f.dpi, contrast);
        let c = &style.colors;
        let panel = rect(0, 0, self.width, self.height);
        let head = self.layout.header;
        fill(dc, panel, c.edge, 0);
        fill(dc, inset(panel, 1), c.paper, 0);
        if c.canvas != c.paper {
            fill(dc, rect(1, 1, self.width - 1, head - s(1)), c.canvas, 0);
        }
        unsafe {
            SetBkMode(dc, TRANSPARENT as i32);
        }
        let layout = &self.layout;
        if !self.page.is_empty() {
            let font = if f.compact { &f.code } else { &f.main };
            for (key, r, label) in [
                (Key::PagePrev, bounds(self.layout.prev), "‹"),
                (Key::PageNext, bounds(self.layout.next), "›"),
            ] {
                if hover == Some(key) {
                    style.hover(dc, r);
                }
                font.draw(dc, label, r, c.ink, DT_CENTER);
            }
            if !layout.page.is_empty() {
                f.small
                    .draw(dc, &self.page, bounds(layout.page), c.muted, DT_RIGHT);
            }
        }
        if !layout.tag.is_empty() {
            f.tag(contrast)
                .draw(dc, &self.tag, bounds(layout.tag), c.muted, DT_RIGHT);
        }
        if !layout.mark.is_empty() {
            style.mark(dc, bounds(layout.mark));
        }
        f.code.draw(
            dc,
            &self.code,
            bounds(layout.code),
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
