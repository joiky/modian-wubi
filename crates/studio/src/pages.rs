use crate::{App, theme::*};
use eframe::egui::*;

#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub enum Page {
    Main,
    Skins,
    Commit,
    Keys,
    Shortcuts,
    Panel,
    Marks,
    Symbols,
    Lexicon,
    Words,
    Quick,
    Schemes,
    Trial,
    Help,
}
use Page::*;
pub const PAGES: [Page; 14] = [
    Main, Skins, Commit, Keys, Shortcuts, Panel, Marks, Symbols, Lexicon, Words, Quick, Schemes,
    Trial, Help,
];
impl Page {
    pub fn start(code: u32) -> Self {
        match code {
            2 => Words,
            3 => Trial,
            4 => Help,
            5 => Skins,
            6 => Panel,
            _ => Main,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Main => "常用设置",
            Skins => "皮肤与外观",
            Commit => "编码与上屏",
            Keys => "按键操作",
            Shortcuts => "快捷键",
            Panel => "候选窗",
            Marks => "标点与数字",
            Symbols => "符号",
            Lexicon => "词库选项",
            Words => "个人词库",
            Quick => "快捷短语",
            Schemes => "方案与备份",
            Trial => "输入试打",
            Help => "使用与维护",
        }
    }
    pub fn tab(self) -> &'static str {
        match self {
            Main => "常用",
            Skins => "皮肤",
            Commit => "上屏",
            Keys => "按键",
            Shortcuts => "快捷键",
            Panel => "候选窗",
            Marks => "标点",
            Symbols => "符号",
            Lexicon => "词库",
            Quick => "短语",
            _ => "",
        }
    }
    pub fn intro(self) -> &'static str {
        match self {
            Main => "选择输入方案和候选排列，随时试打当前设置。",
            Skins => "点击皮肤即时预览，保存后应用到候选窗和状态栏。",
            Commit => "控制什么时候显示候选、确认编码或继续输入。",
            Keys => "自定义引导键、选重键、翻页与临时输入方式。",
            Shortcuts => "点击右侧按键框，再按下组合键。Backspace 清除，Esc 取消。",
            Panel => "调整候选文字、布局、跟随位置和状态栏。",
            Marks => "逐键设置中文标点，也可以调整数字、日期与金额转换。",
            Symbols => "Shift + Esc 循环打开符号表。按序号选取，Esc 退出。",
            Lexicon => "选择五笔码表，设置联想、造词和调序方式。",
            Words => "管理个人词条，查看五笔编码与本机学习记录。",
            Quick => "为 a 到 z 设置常用文本。输入引导键和字母即可上屏。",
            Schemes => "切换预设、导出设置或备份个人词库。",
            Trial => "直接使用当前草稿试打。这里的输入和调序不会写入个人词库。",
            Help => "查看当前按键、安装状态和许可说明。",
        }
    }
}
fn glyph(ui: &Ui, page: Page, center: Pos2, color: Color32) {
    let p = ui.painter();
    let s = Stroke::new(1.45_f32, color);
    let at = |x: f32, y: f32| center + vec2(x, y);
    let line = |x: f32, y: f32, a: f32, b: f32| {
        p.line_segment([at(x, y), at(a, b)], s);
    };
    let box_at = |x: f32, y: f32, w: f32, h: f32| {
        p.rect_stroke(
            Rect::from_center_size(at(x, y), vec2(w, h)),
            2,
            s,
            StrokeKind::Middle,
        );
    };
    let dot = |x: f32, y: f32, r: f32| {
        p.circle_filled(at(x, y), r, color);
    };
    let ring = |x: f32, y: f32, r: f32| {
        p.circle_stroke(at(x, y), r, s);
    };
    match page {
        Main => {
            for (x, y) in [(-2., -5.), (3., 0.), (-3., 5.)] {
                line(-7., y, x - 2., y);
                ring(x, y, 1.7);
                line(x + 2., y, 7., y)
            }
        }
        Skins => {
            // A half-open folding fan.
            let pivot = at(0., 6.);
            let rays: Vec<_> = (-2..=2)
                .map(|n| {
                    let a = n as f32 * 0.37;
                    let tip = pivot + vec2(a.sin(), -a.cos()) * 12.;
                    p.line_segment([pivot, tip], s);
                    tip
                })
                .collect();
            p.add(Shape::line(rays, s));
            dot(0., 6.5, 1.5);
        }
        Commit => {
            line(-7., -6., 5., -6.);
            line(-7., -1., 0., -1.);
            line(7., -2., 7., 5.);
            line(7., 5., -4., 5.);
            line(-4., 5., -1., 2.);
            line(-4., 5., -1., 8.);
        }
        Keys => {
            box_at(0., 0., 17., 12.);
            for y in [-2.5, 0.] {
                for x in [-5., -2., 1., 4.] {
                    dot(x, y, 0.78)
                }
            }
            line(-4., 3., 4., 3.);
        }
        Shortcuts => {
            for x in [-4.5, 4.5] {
                for y in [-4.5, 4.5] {
                    ring(x, y, 2.4)
                }
            }
            box_at(0., 0., 4.4, 4.4);
            for n in [-2.2, 2.2] {
                line(n, -4., n, 4.);
                line(-4., n, 4., n);
            }
        }
        Panel => {
            box_at(0., 0., 16., 14.);
            line(-8., -2., 8., -2.);
            line(-4., 2.5, 1., 2.5);
            dot(4., 2.5, 0.9)
        }
        Marks => {
            for x in [-4., 3.] {
                ring(x, -2., 2.2);
                line(x + 2., -1., x + 1., 3.);
                line(x + 1., 3., x - 1., 5.);
            }
        }
        Symbols => {
            box_at(-4.3, -4.3, 6., 6.);
            ring(4.3, -4.3, 3.);
            ring(-4.3, 4.3, 3.);
            line(1., 4.3, 7., 4.3);
            line(4., 1.3, 4., 7.3);
        }
        Lexicon => {
            for y in [-5., 0., 5.] {
                dot(-6., y, 1.4);
                line(-2., y, 7., y)
            }
        }
        Words => {
            box_at(0., 0., 14., 16.);
            line(-3., -7., -3., 7.);
            line(0., -3., 4., -3.);
            line(0., 1., 3., 1.);
        }
        Quick => {
            line(1., -8., -6., 1.);
            line(-6., 1., 0., 1.);
            line(0., 1., -1., 8.);
            line(-1., 8., 6., -1.);
            line(6., -1., 0., -1.);
            line(0., -1., 1., -8.);
        }
        Schemes => {
            box_at(0., 2., 14., 11.);
            box_at(0., -4.5, 16., 4.);
            line(-2., 1., 2., 1.);
        }
        Trial => {
            ring(0., 0., 7.5);
            p.add(Shape::convex_polygon(
                vec![at(-2., -4.), at(4., 0.), at(-2., 4.)],
                color,
                Stroke::NONE,
            ));
        }
        Help => {
            ring(0., 0., 7.5);
            dot(0., -3.5, 1.);
            line(0., 0., 0., 4.);
        }
    }
}
impl App {
    pub fn go(&mut self, page: Page) {
        self.page = page;
        self.search.clear();
        self.capture = None;
        self.message.clear();
        self.error = false;
        self.license = None;
        if page != Trial {
            self.reset_trial()
        }
    }
    pub fn sidebar(&mut self, ctx: &Context) {
        SidePanel::left("navigation")
            .exact_width(190.)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                Frame::new()
                    .fill(paper())
                    .stroke(Stroke::new(1_f32, hair())),
            )
            .show(ctx, |ui| {
                let small = ui.available_height() < 650.;
                ui.spacing_mut().item_spacing.y = if small { 1. } else { 2. };
                ui.add_space(if small { 11. } else { 18. });
                ui.horizontal(|ui| {
                    ui.add_space(16.);
                    let (r, _) = ui.allocate_exact_size(vec2(36., 36.), Sense::hover());
                    ui.painter().rect_filled(r, 10, accent());
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        "墨",
                        FontId::new(22., FontFamily::Name("Strong".into())),
                        on_accent(),
                    );
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.;
                        ui.label(title("墨点五笔", 17.));
                        ui.label(note(format!(
                            "{}  ·  {}",
                            if cfg!(windows) { "Windows" } else { "macOS" },
                            crate::host::VERSION
                        )));
                    });
                });
                ui.add_space(if small { 10. } else { 15. });
                ui.horizontal(|ui| {
                    ui.add_space(12.);
                    let edit = ui.add(
                        TextEdit::singleline(&mut self.search)
                            .desired_width(140.)
                            .margin(Margin::symmetric(10, 6))
                            .hint_text(note(if cfg!(windows) {
                                "搜索设置   Ctrl + F"
                            } else {
                                "搜索设置    ⌘ F"
                            })),
                    );
                    if ctx.input_mut(|i| {
                        i.consume_key(Modifiers::COMMAND, Key::F)
                            || i.consume_key(Modifiers::CTRL, Key::F)
                    }) {
                        edit.request_focus()
                    }
                    if edit.changed() {
                        self.license = None;
                        self.capture = None;
                    }
                    if edit.lost_focus() && ctx.input(|i| i.key_pressed(Key::Escape)) {
                        self.search.clear();
                    }
                });
                ui.add_space(if small { 8. } else { 12. });
                let gap = if small { 4. } else { 12. };
                let row_height = ((ui.available_height() - gap * 4. - 18.) / PAGES.len() as f32
                    - ui.spacing().item_spacing.y)
                    .floor()
                    .clamp(26., 36.);
                ScrollArea::vertical()
                    .id_salt("side-scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for page in PAGES {
                            if matches!(page, Lexicon | Trial) {
                                ui.add_space(gap);
                                let (rule, _) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), 1.),
                                    Sense::hover(),
                                );
                                ui.painter().hline(
                                    rule.shrink2(vec2(16., 0.)).x_range(),
                                    rule.center().y,
                                    Stroke::new(1_f32, hair()),
                                );
                                ui.add_space(gap);
                            }
                            let active = self.page == page && self.search.trim().is_empty();
                            let (r, response) = ui.allocate_exact_size(
                                vec2(ui.available_width(), row_height),
                                Sense::click(),
                            );
                            let r = r.shrink2(vec2(10., 0.));
                            let color = if active { accent() } else { ink() };
                            if active || response.hovered() || response.has_focus() {
                                ui.painter().rect_filled(
                                    r,
                                    7,
                                    if active { soft() } else { canvas() },
                                );
                            }
                            glyph(ui, page, pos2(r.left() + 22., r.center().y), color);
                            let font = if active {
                                FontId::new(14., FontFamily::Name("Strong".into()))
                            } else {
                                FontId::proportional(14.)
                            };
                            ui.painter().text(
                                pos2(r.left() + 42., r.center().y),
                                Align2::LEFT_CENTER,
                                page.label(),
                                font,
                                color,
                            );
                            response.widget_info(|| {
                                WidgetInfo::selected(
                                    WidgetType::SelectableLabel,
                                    true,
                                    active,
                                    page.label(),
                                )
                            });
                            if page == Skins {
                                ui.painter().circle_filled(
                                    pos2(r.right() - 15., r.center().y),
                                    3.4,
                                    accent(),
                                );
                            }
                            if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                self.go(page)
                            }
                        }
                        ui.add_space(if small { 4. } else { 9. });
                    });
            });
    }
}
