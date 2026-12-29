//! Interactive skin gallery. Render the vector artwork at the current scale
//! and use the same skin and highlight definitions as the native popup.
use crate::{App, art, pages::Page, theme::*};
use eframe::egui::*;
use modian_core::{
    Options,
    appearance::{Highlight, SKINS, skin, skin_palette},
};

fn select(o: &mut Options, index: usize) {
    if o.skin != index && index < SKINS.len() {
        o.skin = index;
        o.accent = 0;
    }
}

fn mode(ui: &mut Ui, o: &mut Options) {
    ui.horizontal(|ui| {
        let wide = ui.available_width() >= 570.;
        ui.label(title("明暗主题", 14.));
        ui.add_space(4.);
        ui.spacing_mut().item_spacing.x = 3.;
        for (index, label) in ["跟随系统", "浅色", "深色"].iter().enumerate() {
            let active = index == o.theme;
            let fg = if active { on_accent() } else { ink() };
            let response = ui.add(
                Button::new(RichText::new(*label).color(fg).size(13.))
                    .fill(if active { accent() } else { paper() })
                    .corner_radius(7)
                    .stroke(Stroke::new(1_f32, if active { accent() } else { hair() }))
                    .min_size(vec2(60., 29.)),
            );
            response.widget_info(|| {
                WidgetInfo::selected(WidgetType::RadioButton, true, active, *label)
            });
            if response.clicked() {
                o.theme = index;
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if wide && o.accent != 0 && ui.link("恢复原配色").clicked() {
                o.accent = 0;
            }
            ui.label(note(format!(
                "{}  ·  {} 套",
                skin(o.skin).name,
                SKINS.len()
            )));
        });
    });
}

/// The same affordances are used on the panel page and the clickable trial list.
pub fn candidate(
    ui: &mut Ui,
    o: &Options,
    text: &str,
    active: bool,
    size: f32,
    interactive: bool,
) -> Response {
    let style = skin(o.skin).highlight;
    let (bg, fg, radius, stroke) = if active {
        match style {
            Highlight::Block => (accent(), on_accent(), 4, Stroke::NONE),
            Highlight::Pill => (accent(), on_accent(), 24, Stroke::NONE),
            Highlight::Outline => (soft(), accent(), 4, Stroke::new(1.25_f32, accent())),
            Highlight::Underline => (paper(), accent(), 0, Stroke::NONE),
            Highlight::Rail => (soft(), accent(), 3, Stroke::NONE),
            Highlight::Seal => (accent(), on_accent(), 2, Stroke::NONE),
        }
    } else {
        (paper(), ink(), 4, Stroke::NONE)
    };
    let label = if o.bold {
        title(text, size)
    } else {
        RichText::new(text).size(size)
    };
    let pad = if interactive || !o.compact {
        vec2(8., 5.)
    } else {
        vec2(5., 2.)
    };
    // A vertical list stacks *choices*. Never wrap the number, word or
    // hint within a choice. Long words in narrow columns keep an ellipsis.
    let vertical = ui.layout().main_dir == Direction::TopDown;
    let item = Button::new(label.color(fg))
        .wrap_mode(if vertical {
            TextWrapMode::Truncate
        } else {
            TextWrapMode::Extend
        })
        .corner_radius(radius)
        .fill(bg)
        .stroke(stroke)
        .sense(if interactive {
            Sense::click()
        } else {
            Sense::hover()
        });
    let response = ui
        .scope(|ui| {
            ui.spacing_mut().button_padding = pad;
            ui.spacing_mut().interact_size = vec2(1., 1.);
            ui.add(item)
        })
        .inner;
    let r = response.rect.shrink(2.);
    let p = ui.painter();
    let s = Stroke::new(1.8_f32, accent());
    if active {
        match style {
            Highlight::Underline => {
                p.hline(r.x_range(), r.bottom(), s);
            }
            Highlight::Rail => {
                p.vline(r.left(), r.y_range(), s);
            }
            Highlight::Seal => {
                p.rect_stroke(r, 1, Stroke::new(0.7_f32, on_accent()), StrokeKind::Inside);
            }
            _ => {}
        }
    }
    if interactive && (response.hovered() || response.has_focus()) {
        p.rect_stroke(
            response.rect.expand(1.),
            radius,
            Stroke::new(1_f32, accent()),
            StrokeKind::Outside,
        );
    }
    response
}

pub fn preview(ui: &mut Ui, o: &Options) -> bool {
    let mut gallery = false;
    card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add_space(6.);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width(115.);
                ui.label(title("候选预览", 14.));
                ui.label(note(format!(
                    "{} px  ·  {}",
                    o.font_size,
                    if o.compact { "紧凑" } else { "标准" }
                )));
                gallery = ui.link(format!("{}  ›", skin(o.skin).name)).clicked();
            });
            let available = ui.available_width();
            let pad = if o.compact { 4 } else { 8 };
            Frame::new()
                .fill(paper())
                .stroke(Stroke::new(1_f32, hair()))
                .corner_radius(skin(o.skin).radius)
                .inner_margin(pad)
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing = vec2(2., 2.);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("khlg")
                                    .monospace()
                                    .size(o.font_size as f32 - 1.)
                                    .color(accent()),
                            );
                            ui.label(note("    五笔"));
                        });
                        let words = ["中国", "跨国", "跑车"];
                        let row_width = (o.font_size as f32
                            * (if o.show_number { 3.3 } else { 2.1 })
                            + 2. * (pad as f32 + 2.))
                            * words.len() as f32;
                        let layout = if o.vertical || available < row_width + 2. * pad as f32 {
                            Layout::top_down(Align::Min)
                        } else {
                            Layout::left_to_right(Align::Center)
                        };
                        ui.with_layout(layout, |ui| {
                            for (i, word) in words.iter().enumerate() {
                                let text = if o.show_number {
                                    format!("{} {word}", i + 1)
                                } else {
                                    word.to_string()
                                };
                                candidate(ui, o, &text, i == 0, o.font_size as f32, false);
                            }
                        });
                    });
                });
        });
        ui.add_space(6.);
    });
    gallery
}

fn tile(ui: &mut Ui, index: usize, o: &mut Options, size: Vec2) -> Response {
    let style = skin(index);
    let p = skin_palette(index, dark());
    let selected = index == o.skin;
    let (r, response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        select(o, index);
        response.request_focus();
        ui.ctx().request_repaint();
    }
    response
        .widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, selected, style.name));
    if ui.is_rect_visible(r) {
        let painter = ui.painter_at(r);
        let fg = rgb(p.accent);
        let pressed = response.hovered() || response.has_focus();
        let border = if selected {
            Stroke::new(2_f32, fg)
        } else if pressed {
            Stroke::new(1.4_f32, fg)
        } else {
            Stroke::new(1_f32, rgb(p.edge))
        };
        painter.rect_filled(r, 10, rgb(p.soft));
        art::paint(&painter, r.shrink(2.), style.motif, p);
        painter.rect_stroke(r, 10, border, StrokeKind::Inside);
        let x = r.left() + 14.;
        let y = r.center().y;
        let label = painter.text(
            pos2(x, y - 10.),
            Align2::LEFT_CENTER,
            style.name,
            FontId::new(16., bold()),
            rgb(p.ink),
        );
        if selected {
            let c = pos2(label.right() + 13., y - 9.);
            painter.circle_filled(c, 7., fg);
            painter.add(Shape::line(
                vec![c + vec2(-3., 0.), c + vec2(-1., 2.), c + vec2(3., -2.)],
                Stroke::new(1.6_f32, rgb(p.on_accent)),
            ));
        }
        painter.circle_filled(pos2(x + 4., y + 14.), 4., fg);
        painter.text(
            pos2(x + 14., y + 13.),
            Align2::LEFT_CENTER,
            style.tone,
            FontId::proportional(12.5),
            rgb(p.muted),
        );
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

fn next_tile(i: usize, key: Key, columns: usize) -> usize {
    let last = SKINS.len() - 1;
    match key {
        Key::ArrowRight => (i + 1) % SKINS.len(),
        Key::ArrowLeft => {
            if i == 0 {
                last
            } else {
                i - 1
            }
        }
        Key::ArrowDown if i == 0 => 1,
        Key::ArrowDown if i + columns <= last => i + columns,
        Key::ArrowUp => i.saturating_sub(columns),
        Key::Home => 0,
        Key::End => last,
        _ => i,
    }
}

fn navigate(ui: &Ui, o: &mut Options, columns: usize, items: &[Response]) {
    let Some(i) = items.iter().position(Response::has_focus) else {
        return;
    };
    ui.memory_mut(|m| {
        m.set_focus_lock_filter(
            items[i].id,
            EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                ..Default::default()
            },
        )
    });
    let movement = ui.input_mut(|input| {
        [
            Key::ArrowLeft,
            Key::ArrowRight,
            Key::ArrowUp,
            Key::ArrowDown,
            Key::Home,
            Key::End,
        ]
        .into_iter()
        .find(|&k| input.consume_key(Modifiers::NONE, k))
    });
    if let Some(key) = movement {
        let next = next_tile(i, key, columns);
        select(o, next);
        items[next].request_focus();
        items[next].scroll_to_me(None);
    }
}

fn draw_status(p: &Painter, r: Rect, o: &Options) {
    let [language, mode, width, punct, script] =
        modian_core::appearance::status_labels(o, !o.start_english);
    let x = r.right() - 141.;
    let y = r.center().y;
    p.vline(x - 16., r.shrink(13.).y_range(), Stroke::new(1_f32, hair()));
    p.text(
        pos2(x, y - 15.),
        Align2::LEFT_CENTER,
        "状态栏",
        FontId::proportional(12.),
        muted(),
    );
    let rect = Rect::from_min_size(pos2(x - 2., y + 1.), vec2(128., 25.));
    p.rect_filled(rect, 5, soft());
    let left = Rect::from_min_size(rect.min, vec2(25., 25.));
    p.rect_filled(left, 5, accent());
    p.text(
        left.center(),
        Align2::CENTER_CENTER,
        language,
        FontId::new(13., bold()),
        on_accent(),
    );
    for (x, text) in [(43., mode), (74., width), (96., punct), (117., script)] {
        p.text(
            pos2(rect.left() + x, rect.center().y),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(11.5),
            ink(),
        );
    }
}

fn sample(ui: &mut Ui, size: Vec2, o: &Options) -> Response {
    let (r, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "调整候选窗"));
    let p = ui.painter_at(r);
    let wide = size.x > 340.;
    let border = if response.hovered() || response.has_focus() {
        accent()
    } else {
        hair()
    };
    p.rect(
        r,
        10,
        paper(),
        Stroke::new(1_f32, border),
        StrokeKind::Inside,
    );
    let left = if wide {
        p.text(
            pos2(r.left() + 15., r.center().y - 10.),
            Align2::LEFT_CENTER,
            "候选预览",
            FontId::new(14., bold()),
            ink(),
        );
        p.text(
            pos2(r.left() + 15., r.center().y + 12.),
            Align2::LEFT_CENTER,
            "调整字号  ›",
            FontId::proportional(12.),
            accent(),
        );
        p.vline(
            r.left() + 102.,
            r.shrink(13.).y_range(),
            Stroke::new(1_f32, hair()),
        );
        r.left() + 125.
    } else {
        r.left() + 15.
    };
    let y = r.center().y;
    p.text(
        pos2(left, y - 14.),
        Align2::LEFT_CENTER,
        "khlg",
        FontId::monospace(13.),
        accent(),
    );
    let with_status = size.x > 456. && o.compact;
    if with_status {
        draw_status(&p, r, o);
    }
    let (area, layout) = if o.vertical {
        p.text(
            pos2(left, y + 10.),
            Align2::LEFT_CENTER,
            "五笔",
            FontId::proportional(12.),
            muted(),
        );
        let height = if o.compact { 68. } else { 86. };
        let x = left + 66.;
        let right = if with_status {
            r.right() - 162.
        } else {
            r.right() - 8.
        };
        (
            Rect::from_min_max(pos2(x, y - height / 2.), pos2(right, y + height / 2.)),
            Layout::top_down(Align::Min),
        )
    } else {
        let right = (left + 161.).min(r.right() - 13.);
        p.text(
            pos2(right, y - 14.),
            Align2::RIGHT_CENTER,
            "五笔",
            FontId::proportional(12.),
            muted(),
        );
        (
            Rect::from_min_max(
                pos2(left - 3., y + 1.),
                pos2(r.right() - 8., r.bottom() - 4.),
            ),
            Layout::left_to_right(Align::Center),
        )
    };
    let mut row = ui.new_child(UiBuilder::new().max_rect(area).layout(layout));
    row.spacing_mut().item_spacing = vec2(3., 1.);
    row.set_clip_rect(r.intersect(ui.clip_rect()));
    for (i, text) in ["中国", "跨国", "跑车"].iter().enumerate() {
        let label = if o.show_number {
            format!("{} {text}", i + 1)
        } else {
            text.to_string()
        };
        candidate(&mut row, o, &label, i == 0, 14., false);
    }
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("调整候选字号和布局")
}

impl App {
    pub fn skins(&mut self, ui: &mut Ui) {
        let o = &mut self.repo.draft.options;
        let columns = if ui.available_width() >= 616. { 3 } else { 2 };
        mode(ui, o);
        ui.add_space(6.);
        let space = 11.;
        let w = ((ui.available_width() - space * (columns - 1) as f32) / columns as f32).floor();
        let size = vec2(w, (w * 0.37).clamp(73., 91.));
        ui.spacing_mut().item_spacing = Vec2::splat(space);
        let mut tiles = Vec::with_capacity(SKINS.len());
        let mut first_size = size;
        if o.vertical {
            first_size.y = size.y.max(if o.compact { 81. } else { 99. });
        }
        let jump = ui
            .horizontal(|ui| {
                tiles.push(tile(ui, 0, o, first_size));
                let width = (columns - 1) as f32 * (w + space) - space;
                sample(ui, vec2(width, first_size.y), o).clicked()
            })
            .inner;
        for first in (1..SKINS.len()).step_by(columns) {
            ui.horizontal(|ui| {
                for index in first..(first + columns).min(SKINS.len()) {
                    tiles.push(tile(ui, index, o, size));
                }
            });
        }
        navigate(ui, o, columns, &tiles);
        ui.label(note(
            "选中皮肤后，可按方向键预览。按 Ctrl + S 保存，或点「撤销更改」还原草稿。",
        ));
        if jump {
            self.go(Page::Panel);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn navigation_across_both_grid_widths() {
        for cols in [2, 3] {
            let mut item = 0;
            for i in 0..SKINS.len() {
                assert_eq!(item, i);
                item = next_tile(item, Key::ArrowRight, cols);
                assert_eq!(next_tile(item, Key::ArrowLeft, cols), i);
                assert!(next_tile(item, Key::ArrowDown, cols) < SKINS.len());
            }
            assert_eq!(item, 0);
            assert_eq!(next_tile(0, Key::ArrowDown, cols), 1);
            assert_eq!(next_tile(1, Key::ArrowDown, cols), 1 + cols);
            assert_eq!(next_tile(cols, Key::ArrowUp, cols), 0);
        }
    }

    #[test]
    fn skin_changes_preserve_typing_preferences_and_manual_theme() {
        let mut o = Options {
            mode: 1,
            font_size: 12,
            theme: 2,
            accent: 4,
            ..Default::default()
        };
        let original = o.clone();
        select(&mut o, usize::MAX);
        select(&mut o, 0);
        assert_eq!(o, original);
        select(&mut o, 8);
        assert_eq!(
            o,
            Options {
                skin: 8,
                accent: 0,
                ..original
            }
        );
    }
}
