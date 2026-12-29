//! Visual vocabulary shared by settings, the scheme editor and trial panel.
use crate::platform;
use eframe::egui::*;
use modian_core::{
    Options,
    appearance::{self, Palette, SKINS},
};
use std::cell::Cell;
#[cfg(windows)]
use std::fs;
#[cfg(windows)]
use std::sync::Arc;

// Studio owns a single viewport on the UI thread. Drawing helpers access just
// the resolved palette, never the profile or Windows registry.
thread_local! {
    static CURRENT: Cell<Option<(Palette, bool)>> = const { Cell::new(None) };
}

pub fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

fn current() -> (Palette, bool) {
    CURRENT.get().unwrap_or((SKINS[0].light, false))
}

pub fn ink() -> Color32 {
    rgb(current().0.ink)
}
pub fn muted() -> Color32 {
    rgb(current().0.muted)
}
pub fn hair() -> Color32 {
    rgb(current().0.edge)
}
pub fn paper() -> Color32 {
    rgb(current().0.paper)
}
pub fn canvas() -> Color32 {
    rgb(current().0.canvas)
}
pub fn accent() -> Color32 {
    rgb(current().0.accent)
}
pub fn on_accent() -> Color32 {
    rgb(current().0.on_accent)
}
pub fn soft() -> Color32 {
    rgb(current().0.soft)
}
pub fn dark() -> bool {
    current().1
}
pub fn danger() -> Color32 {
    if dark() { rgb(0xFFB1A6) } else { rgb(0x9F2F26) }
}

pub fn bold() -> FontFamily {
    FontFamily::Name("Strong".into())
}
pub fn title(label: impl Into<String>, size: f32) -> RichText {
    RichText::new(label).family(bold()).size(size).color(ink())
}
pub fn note(label: impl Into<String>) -> RichText {
    RichText::new(label).size(13.).color(muted())
}
pub fn normal(label: impl Into<String>) -> RichText {
    RichText::new(label).size(14.).color(ink())
}
pub fn fonts(ctx: &Context) -> Result<(), String> {
    let mut fonts = FontDefinitions::default();
    #[cfg(windows)]
    let (cn, strong) = {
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
        (cn, strong)
    };
    #[cfg(target_os = "macos")]
    let (cn, strong) = platform::chinese_fonts()?;
    fonts.font_data.insert("Chinese".into(), cn);
    fonts.font_data.insert("Chinese Strong".into(), strong);
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "Chinese".into());
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .push("Chinese".into());
    let mut group = fonts.families[&FontFamily::Proportional].clone();
    group.insert(0, "Chinese Strong".into());
    fonts.families.insert(bold(), group);
    ctx.set_fonts(fonts);
    // A new egui Context needs its own visuals, even if this thread last
    // rendered an identical palette in a previously closed window.
    CURRENT.set(None);
    Ok(())
}

pub fn apply(ctx: &Context, o: &Options) {
    let is_dark = match o.theme {
        1 => false,
        2 => true,
        _ => ctx.system_theme() == Some(Theme::Dark),
    };
    let next = Some((appearance::palette(o, is_dark), is_dark));
    if CURRENT.replace(next) == next {
        return;
    }
    ctx.set_theme(if is_dark { Theme::Dark } else { Theme::Light });
    ctx.all_styles_mut(|style| {
        style.visuals = if is_dark {
            Visuals::dark()
        } else {
            Visuals::light()
        };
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
        v.panel_fill = canvas();
        v.window_fill = paper();
        v.extreme_bg_color = paper();
        v.faint_bg_color = canvas();
        v.selection.bg_fill = soft().lerp_to_gamma(accent(), 0.13);
        v.selection.stroke = Stroke::new(1_f32, accent());
        v.hyperlink_color = accent();
        v.widgets.noninteractive.bg_stroke = Stroke::new(1_f32, hair());
        v.widgets.noninteractive.fg_stroke = Stroke::new(1_f32, ink());
        for (item, fill, border) in [
            (
                &mut v.widgets.inactive,
                paper(),
                hair().lerp_to_gamma(muted(), 0.21),
            ),
            (&mut v.widgets.hovered, canvas(), muted()),
            (&mut v.widgets.active, soft(), accent()),
            (&mut v.widgets.open, soft(), accent()),
        ] {
            item.bg_fill = fill;
            item.weak_bg_fill = fill;
            item.bg_stroke = Stroke::new(1_f32, border);
            item.fg_stroke = Stroke::new(1.3_f32, ink());
            item.corner_radius = CornerRadius::same(6);
            item.expansion = 0.;
        }
    });
    ctx.request_repaint();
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
    Button::new(RichText::new(s).color(on_accent()).family(bold()).size(14.))
        .min_size(vec2(100., 34.))
        .fill(accent())
        .stroke(Stroke::NONE)
        .corner_radius(7)
}
pub fn card() -> Frame {
    Frame::new()
        .fill(paper())
        .stroke(Stroke::new(1_f32, hair()))
        .corner_radius(12)
        .inner_margin(Margin::symmetric(17, 7))
}
pub fn section(ui: &mut Ui, name: &str) {
    ui.add_space(6.);
    ui.label(title(name, 15.));
    ui.add_space(1.);
}
pub fn hairline(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.), Sense::hover());
    ui.painter()
        .hline(r.x_range(), r.center().y, Stroke::new(1_f32, hair()));
}
pub fn row(
    ui: &mut Ui,
    heading: &str,
    description: &str,
    space: f32,
    control: impl FnOnce(&mut Ui),
) {
    let w = ui.available_width();
    let h = if description.is_empty() { 36. } else { 48. };
    ui.allocate_ui_with_layout(vec2(w, h), Layout::left_to_right(Align::Center), |ui| {
        let left = (w - space - ui.spacing().item_spacing.x).max(105.);
        ui.allocate_ui_with_layout(
            vec2(left, if description.is_empty() { 18. } else { 37. }),
            Layout::top_down(Align::Min),
            |ui| {
                ui.spacing_mut().item_spacing.y = 2.;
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
        accent()
    } else {
        hair().lerp_to_gamma(muted(), 0.33)
    };
    let hover = response.hovered() || response.has_focus();
    if hover {
        ui.painter().rect_stroke(
            r.expand(2.),
            13,
            Stroke::new(1_f32, if *value { accent() } else { muted() }),
            StrokeKind::Outside,
        );
    }
    ui.painter().rect_filled(r, 11, background);
    ui.painter().circle_filled(
        pos2(r.left() + 11. + t * 16., r.center().y),
        8.,
        if *value { on_accent() } else { paper() },
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}
