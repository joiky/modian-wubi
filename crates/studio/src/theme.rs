//! Visual vocabulary shared by settings, the scheme editor and trial panel.
use crate::platform;
use eframe::egui::*;
use std::{fs, sync::Arc};
pub const INK: Color32 = Color32::from_rgb(28, 46, 49);
pub const MUTED: Color32 = Color32::from_rgb(90, 109, 112);
pub const HAIR: Color32 = Color32::from_rgb(224, 231, 231);
pub const PAPER: Color32 = Color32::WHITE;
pub const BG: Color32 = Color32::from_rgb(247, 249, 249);
pub const JADE: Color32 = Color32::from_rgb(8, 101, 87);
pub const SOFT: Color32 = Color32::from_rgb(226, 242, 237);
pub const RED: Color32 = Color32::from_rgb(159, 47, 38);
pub const ACCENTS: [Color32; 6] = [
    JADE,
    Color32::from_rgb(27, 86, 172),
    Color32::from_rgb(155, 50, 47),
    Color32::from_rgb(99, 64, 159),
    Color32::from_rgb(124, 75, 6),
    Color32::from_rgb(45, 53, 59),
];
fn bold() -> FontFamily {
    FontFamily::Name("Strong".into())
}
pub fn title(label: impl Into<String>, size: f32) -> RichText {
    RichText::new(label).family(bold()).size(size).color(INK)
}
pub fn note(label: impl Into<String>) -> RichText {
    RichText::new(label).size(12.5).color(MUTED)
}
pub fn normal(label: impl Into<String>) -> RichText {
    RichText::new(label).size(14.).color(INK)
}
pub fn fonts(ctx: &Context) -> Result<(), String> {
    let mut fonts = FontDefinitions::default();
    let folder = platform::windows_dir()?.join("Fonts");
    let face = |files: &[&str]| {
        files
            .iter()
            .find_map(|p| fs::read(folder.join(p)).ok())
            .map(FontData::from_owned)
            .map(Arc::new)
    };
    let cn = face(&["msyh.ttc", "msyh.ttf", "simsun.ttc", "msjh.ttc", "Deng.ttf"])
        .ok_or("请先安装 Windows 的简体中文字体或语言包。")?;
    let strong =
        face(&["msyhbd.ttc", "msyhbd.ttf", "msjhbd.ttc", "Dengb.ttf"]).unwrap_or(cn.clone());
    fonts.font_data.insert("YaHei".into(), cn);
    fonts.font_data.insert("YaHei Strong".into(), strong);
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "YaHei".into());
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .push("YaHei".into());
    let mut group = fonts.families[&FontFamily::Proportional].clone();
    group.insert(0, "YaHei Strong".into());
    fonts.families.insert(bold(), group);
    ctx.set_fonts(fonts);
    ctx.set_theme(Theme::Light);
    ctx.all_styles_mut(|style| {
        style.visuals = Visuals::light();
        style.spacing.item_spacing = vec2(8., 6.);
        style.spacing.button_padding = vec2(10., 5.);
        style.spacing.interact_size = vec2(36., 28.);
        style.spacing.combo_width = 154.;
        style.spacing.menu_margin = Margin::same(6);
        style
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(14.));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::proportional(14.));
        style
            .text_styles
            .insert(TextStyle::Small, FontId::proportional(12.));
        style
            .text_styles
            .insert(TextStyle::Monospace, FontId::monospace(14.));
        let v = &mut style.visuals;
        v.override_text_color = None;
        v.panel_fill = BG;
        v.window_fill = PAPER;
        v.extreme_bg_color = PAPER;
        v.faint_bg_color = BG;
        v.selection.bg_fill = Color32::from_rgb(183, 226, 216);
        v.selection.stroke = Stroke::new(1_f32, JADE);
        v.hyperlink_color = JADE;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1_f32, HAIR);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1_f32, INK);
        for (item, fill, border) in [
            (
                &mut v.widgets.inactive,
                PAPER,
                Color32::from_rgb(197, 211, 210),
            ),
            (&mut v.widgets.hovered, BG, Color32::from_rgb(130, 165, 160)),
            (&mut v.widgets.active, SOFT, JADE),
            (&mut v.widgets.open, SOFT, JADE),
        ] {
            item.bg_fill = fill;
            item.weak_bg_fill = fill;
            item.bg_stroke = Stroke::new(1_f32, border);
            item.fg_stroke = Stroke::new(1.3_f32, INK);
            item.corner_radius = CornerRadius::same(6);
            item.expansion = 0.;
        }
    });
    Ok(())
}
// app.ico contains multiple PNG sizes so the taskbar and program icon agree.
pub fn icon() -> Option<IconData> {
    let bytes = include_bytes!("../../../assets/app.ico");
    let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
    for chunk in bytes[6..6 + 16 * count].as_chunks::<16>().0.iter().rev() {
        let size = u32::from_le_bytes(chunk[8..12].try_into().ok()?) as usize;
        let offset = u32::from_le_bytes(chunk[12..16].try_into().ok()?) as usize;
        if let Ok(icon) = eframe::icon_data::from_png_bytes(bytes.get(offset..offset + size)?) {
            return Some(icon);
        }
    }
    None
}
pub fn action<'a>(s: &str) -> Button<'a> {
    Button::new(RichText::new(s).color(PAPER).family(bold()).size(14.))
        .min_size(vec2(100., 34.))
        .fill(JADE)
        .stroke(Stroke::NONE)
        .corner_radius(7)
}
pub fn card() -> Frame {
    Frame::new()
        .fill(PAPER)
        .stroke(Stroke::new(1_f32, HAIR))
        .corner_radius(10)
        .inner_margin(Margin::symmetric(16, 5))
}
pub fn section(ui: &mut Ui, name: &str) {
    ui.add_space(6.);
    ui.label(title(name, 14.5));
    ui.add_space(1.);
}
pub fn hairline(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.), Sense::hover());
    ui.painter()
        .hline(r.x_range(), r.center().y, Stroke::new(1_f32, HAIR));
}
pub fn row(
    ui: &mut Ui,
    heading: &str,
    description: &str,
    space: f32,
    control: impl FnOnce(&mut Ui),
) {
    let w = ui.available_width();
    let h = if description.is_empty() { 34. } else { 43. };
    ui.allocate_ui_with_layout(vec2(w, h), Layout::left_to_right(Align::Center), |ui| {
        let left = (w - space - ui.spacing().item_spacing.x).max(105.);
        ui.allocate_ui_with_layout(
            vec2(left, if description.is_empty() { 18. } else { 37. }),
            Layout::top_down(Align::Min),
            |ui| {
                ui.spacing_mut().item_spacing.y = 1.;
                ui.set_width(left);
                ui.label(normal(heading));
                if !description.is_empty() {
                    ui.label(note(description));
                }
            },
        );
        ui.with_layout(Layout::right_to_left(Align::Center), control);
    });
}
pub fn toggle(ui: &mut Ui, value: &mut bool, label: &str) -> Response {
    let (r, mut response) = ui.allocate_exact_size(vec2(38., 22.), Sense::click());
    if response.clicked() {
        *value = !*value;
        response.mark_changed()
    }
    response
        .widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, ui.is_enabled(), *value, label));
    let t = ui.ctx().animate_bool_with_time(response.id, *value, 0.11);
    let background = if *value {
        JADE
    } else {
        Color32::from_rgb(184, 197, 198)
    };
    let hover = response.hovered() || response.has_focus();
    if hover {
        ui.painter().rect_stroke(
            r.expand(2.),
            13,
            Stroke::new(1_f32, if *value { JADE } else { MUTED }),
            StrokeKind::Outside,
        );
    }
    ui.painter().rect_filled(r, 11, background);
    ui.painter()
        .circle_filled(pos2(r.left() + 11. + t * 16., r.center().y), 8., PAPER);
    response.on_hover_cursor(CursorIcon::PointingHand)
}
