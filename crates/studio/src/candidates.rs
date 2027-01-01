//! Studio uses the popup's DPI-independent geometry for both the draft
//! preview and the interactive trial. The host only supplies glyph metrics.
use crate::{art, theme::*};
use eframe::egui::*;
use modian_core::{
    Engine, Key as Input, Options,
    appearance::{self, Highlight, skin},
    panel::{CAPACITY, Metrics, Rect as Bounds},
};

struct Content<'a> {
    options: &'a Options,
    code: &'a str,
    mode: &'a str,
    words: [(&'a str, &'a str); CAPACITY],
    count: usize,
    selected: usize,
    page: usize,
    pages: usize,
    previous: Option<&'a mut (i32, i32)>,
}

pub fn example(ui: &mut Ui, o: &Options) {
    let mut words = [("", ""); CAPACITY];
    let (code, mode, items) = if o.mode == 2 {
        (
            "nihao",
            "拼音",
            [("你好", "wqvb"), ("你好啊", ""), ("你好吗", "")],
        )
    } else if o.traditional {
        (
            "khlg",
            "五笔",
            [("中國", "khlg"), ("跨國", "khlg"), ("跑車", "khlg")],
        )
    } else {
        (
            "khlg",
            "五笔",
            [("中国", "khlg"), ("跨国", "khlg"), ("跑车", "khlg")],
        )
    };
    for (i, (word, hint)) in items.into_iter().enumerate() {
        words[i] = (
            word,
            if o.show_code && (hint != code || o.code_style == 2) {
                hint
            } else {
                ""
            },
        );
    }
    Content {
        options: o,
        code,
        mode,
        words,
        count: 3,
        selected: 0,
        page: 0,
        pages: 1,
        previous: None,
    }
    .show(ui);
}
pub fn trial(ui: &mut Ui, e: &Engine, previous: &mut (i32, i32)) -> Option<Input> {
    let mut words = [("", ""); CAPACITY];
    for (slot, c) in words.iter_mut().zip(e.page_items()) {
        *slot = (&c.text, e.candidate_hint(c));
    }
    Content {
        options: e.options(),
        code: e.panel_code(),
        mode: e.description(),
        words,
        count: e.page_items().len(),
        selected: e.selected() % e.options().page_size,
        page: e.page(),
        pages: e.page_count(),
        previous: Some(previous),
    }
    .show(ui)
}

fn highlight(p: &Painter, r: Rect, o: &Options) -> Color32 {
    let style = skin(o.skin);
    let radius = style.radius.saturating_sub(2).max(4);
    let edge = Stroke::new(1_f32, accent());
    match style.highlight {
        Highlight::Block | Highlight::Pill => {
            p.rect_filled(
                r,
                if style.highlight == Highlight::Pill {
                    30
                } else {
                    radius
                },
                accent(),
            );
            return on_accent();
        }
        Highlight::Outline => {
            p.rect(r, radius, soft(), edge, StrokeKind::Inside);
        }
        Highlight::Rail => {
            p.rect_filled(r, radius, soft());
            p.rect_filled(
                Rect::from_min_size(r.min + vec2(0., 5.), vec2(3., r.height() - 10.)),
                2,
                accent(),
            );
        }
        Highlight::Underline => {
            p.rect_filled(r, radius, soft());
            p.rect_filled(
                Rect::from_min_size(r.left_bottom() + vec2(5., -2.), vec2(r.width() - 10., 2.)),
                1,
                accent(),
            );
        }
        Highlight::Seal => {
            p.rect(r, radius, paper(), edge, StrokeKind::Inside);
            p.rect_filled(r.shrink(2.), radius - 2, accent());
            return on_accent();
        }
    }
    ink()
}

fn line(p: &Painter, r: Rect, s: &str, font: &FontId, color: Color32, align: Align2) {
    if s.is_empty() || !r.is_positive() {
        return;
    }
    let mut job = text::LayoutJob::simple_singleline(s.to_owned(), font.clone(), color);
    job.wrap = text::TextWrapping::truncate_at_width(r.width());
    let galley = p.layout_job(job);
    let pos = align.align_size_within_rect(galley.size(), r).min;
    p.galley(pos, galley, color);
}
impl Content<'_> {
    fn show(self, ui: &mut Ui) -> Option<Input> {
        let o = self.options;
        let size = o.font_size as i32;
        let small = FontId::proportional(if o.compact {
            (size - 4).max(11)
        } else {
            (size - 5).max(12)
        } as f32);
        let code = FontId::monospace((size - 1).max(if o.compact { 12 } else { 15 }) as f32);
        let main = FontId::new(
            size as f32,
            if o.bold {
                bold()
            } else {
                FontFamily::Proportional
            },
        );
        let measure = |s: &str, font: &FontId| {
            ui.painter()
                .layout_no_wrap(s.to_string(), font.clone(), ink())
                .size()
                .ceil()
        };
        let digit = measure("8", &small);
        let metrics = Metrics::new(
            size,
            o.compact,
            o.show_number,
            96,
            digit.x as i32,
            measure("中", &main).y as i32,
            digit.y as i32,
        );
        let mut widths = [0; CAPACITY];
        let mut sizes = [(0, 0); CAPACITY];
        for (i, &(word, hint)) in self.words[..self.count].iter().enumerate() {
            let word = measure(word, &main).x as i32;
            let hint = if hint.is_empty() {
                0
            } else {
                measure(hint, &small).x as i32
            };
            sizes[i] = (word, hint);
            widths[i] = metrics.item_width(word, hint);
        }
        let mut mode = self.mode.to_owned();
        if o.traditional {
            mode.push_str(" · 繁");
        }
        if o.full_width {
            mode.push_str(" · 全");
        }
        let page = if self.pages > 1 {
            format!("{}/{}", self.page + 1, self.pages)
        } else {
            String::new()
        };
        let live = self.previous.is_some();
        let (width, height) = self.previous.as_deref().copied().unwrap_or_default();
        let layout = metrics.with_previous_size(width, height).layout(
            ui.available_width().floor() as i32,
            1000,
            o.vertical,
            measure(self.code, &code).x as i32,
            measure(&mode, &small).x as i32,
            if page.is_empty() {
                0
            } else {
                measure(&page, &small).x as i32
            },
            &widths[..self.count],
        );
        if let Some(previous) = self.previous {
            *previous = (layout.width, layout.height);
        }
        let (frame, response) = ui.allocate_exact_size(
            vec2(layout.width as f32, layout.height as f32),
            Sense::hover(),
        );
        let rect = |r: Bounds| {
            Rect::from_min_max(
                frame.min + vec2(r.left as f32, r.top as f32),
                frame.min + vec2(r.right as f32, r.bottom as f32),
            )
        };
        let p = ui.painter_at(frame);
        let style = skin(o.skin);
        let radius = style.radius.max(6);
        p.rect_filled(frame, radius, paper());
        let mut header = frame;
        header.max.y = header.top() + layout.header as f32 - 1.;
        p.rect_filled(
            header,
            CornerRadius {
                nw: radius,
                ne: radius,
                sw: 0,
                se: 0,
            },
            canvas(),
        );
        p.rect_stroke(
            frame,
            radius,
            Stroke::new(1_f32, hair()),
            StrokeKind::Inside,
        );
        line(
            &p,
            rect(layout.code),
            self.code,
            &code,
            accent(),
            Align2::LEFT_CENTER,
        );
        line(
            &p,
            rect(layout.tag),
            &mode,
            &small,
            muted(),
            Align2::RIGHT_CENTER,
        );
        if !layout.mark.is_empty() {
            let mark = rect(layout.mark);
            art::paint(
                &p,
                Rect::from_center_size(mark.center() - vec2(3., 0.), vec2(23., 16.)),
                style.motif,
                appearance::palette(o, dark()),
            );
        }
        let mut picked = None;
        if self.pages > 1 {
            line(
                &p,
                rect(layout.page),
                &page,
                &small,
                muted(),
                Align2::RIGHT_CENTER,
            );
            for (r, label, key, enabled) in [
                (layout.prev, "‹", Input::PagePrev, self.page > 0),
                (
                    layout.next,
                    "›",
                    Input::PageNext,
                    self.page + 1 < self.pages,
                ),
            ] {
                let r = rect(r);
                if enabled {
                    let arrow = ui
                        .interact(r, response.id.with(label), Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand);
                    if arrow.hovered() {
                        p.rect_filled(r.shrink(1.), 5, soft());
                    }
                    if arrow.clicked() {
                        picked = Some(key);
                    }
                }
                line(
                    &p,
                    r,
                    label,
                    &FontId::proportional(20.),
                    if enabled { accent() } else { muted() },
                    Align2::CENTER_CENTER,
                );
            }
            if live && o.wheel && response.contains_pointer() {
                let delta = ui.input(|i| i.raw_scroll_delta.y);
                if delta != 0. {
                    ui.input_mut(|i| i.smooth_scroll_delta.y = 0.);
                    picked = Some(if delta > 0. {
                        Input::PagePrev
                    } else {
                        Input::PageNext
                    });
                }
            }
        }
        for (i, &(word, hint)) in self.words[..self.count].iter().enumerate() {
            let cell = layout.cells[i];
            let r = rect(cell);
            let active = i == self.selected;
            let mut fg = ink();
            if active {
                fg = highlight(&p, r, o);
            }
            if live && o.mouse_select {
                let index = self.page * o.page_size + i;
                let button = ui
                    .interact(r, response.id.with(index), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                button.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, active, word));
                if !active && (button.hovered() || button.has_focus()) {
                    p.rect_filled(r, radius, soft());
                }
                if button.clicked() {
                    picked = Some(Input::Choose(index));
                }
            }
            let aux = if active {
                if fg == on_accent() { fg } else { accent() }
            } else {
                muted()
            };
            let (text, extra) = metrics.text_bounds(cell, sizes[i].0, sizes[i].1);
            if o.show_number {
                let number = Bounds {
                    left: cell.left + 2,
                    right: text.left - 1,
                    ..cell
                };
                line(
                    &p,
                    rect(number),
                    &(i + 1).to_string(),
                    &small,
                    aux,
                    Align2::CENTER_CENTER,
                );
            }
            line(&p, rect(text), word, &main, fg, Align2::LEFT_CENTER);
            if let Some(extra) = extra {
                line(&p, rect(extra), hint, &small, aux, Align2::LEFT_CENTER);
            }
        }
        picked
    }
}
