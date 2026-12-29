#![cfg_attr(windows, windows_subsystem = "windows")]
mod art;
mod candidates;
mod config;
#[cfg(test)]
mod gui_tests;
mod library;
mod pages;
#[cfg(windows)]
mod platform;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod platform;
mod preferences;
#[cfg(feature = "visual-tests")]
mod screenshots;
#[cfg(windows)]
mod setup;
#[cfg(target_os = "macos")]
use platform::setup;
mod skins;
mod theme;
mod trial;

use config::Repository;
use eframe::egui::*;
#[cfg(target_os = "macos")]
use modian_macos as host;
#[cfg(windows)]
use modian_windows as host;
use pages::Page;
use std::path::PathBuf;
use theme::*;
use trial::Trial;

struct App {
    repo: Repository,
    page: Page,
    search: String,
    capture: Option<&'static str>,
    message: String,
    error: bool,
    expert: Option<String>,
    license: Option<String>,
    trial: Option<Trial>,
    system: setup::Status,
    words: library::Editor,
    quick: char,
    #[cfg(feature = "visual-tests")]
    screens: Option<screenshots::Screens>,
}
impl App {
    fn new(root: PathBuf, page: Page) -> Self {
        let repo = Repository::open(root);
        Self {
            trial: None,
            repo,
            page,
            search: String::new(),
            message: String::new(),
            capture: None,
            error: false,
            expert: None,
            license: None,
            system: setup::status(),
            words: library::Editor::default(),
            quick: 'a',
            #[cfg(feature = "visual-tests")]
            screens: None,
        }
    }
    fn inform(&mut self, s: impl Into<String>) {
        self.message = s.into();
        self.error = false
    }
    fn warn(&mut self, s: impl Into<String>) {
        self.message = s.into();
        self.error = true
    }
    fn save(&mut self) {
        match self.repo.save() {
            Ok(()) => {
                if self.page != Page::Trial {
                    self.reset_trial()
                }
                self.inform("设置已保存。结束当前编码后生效。");
            }
            Err(e) => self.warn(e),
        }
    }
    fn undo(&mut self) {
        self.repo.draft = self.repo.saved.clone();
        self.words = Default::default();
        self.expert = None;
        self.capture = None;
        self.reset_trial();
        self.inform("已撤销草稿改动。")
    }
    fn reload(&mut self) {
        if self.repo.dirty() && !platform::confirm("重新读取本机设置并丢弃未保存的草稿？")
        {
            return;
        }
        match self.repo.reload() {
            Ok(()) => {
                self.undo();
                self.inform("已重新读取。")
            }
            Err(e) => self.warn(e),
        }
    }
    fn bottom(&mut self, ctx: &Context) {
        let dirty = self.repo.dirty();
        if dirty
            && !self.error
            && matches!(
                self.message.as_str(),
                "设置已保存。结束当前编码后生效。" | "已撤销草稿改动。" | "已重新读取。"
            )
        {
            self.message.clear();
        }
        TopBottomPanel::bottom("bottom")
            .show_separator_line(false)
            .exact_height(60.)
            .frame(
                Frame::new()
                    .fill(paper())
                    .stroke(Stroke::new(1_f32, hair()))
                    .inner_margin(Margin::symmetric(24, 0)),
            )
            .show(ctx, |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add_enabled(
                            self.repo.blocked.is_none() && self.expert.is_none(),
                            action("保存设置"),
                        )
                        .on_hover_text(if cfg!(target_os = "macos") {
                            "⌘ S"
                        } else {
                            "Ctrl + S"
                        })
                        .clicked()
                    {
                        self.save()
                    }
                    if ui
                        .add_enabled(dirty, Button::new("撤销更改").min_size(vec2(84., 34.)))
                        .clicked()
                    {
                        self.undo()
                    }
                    ui.add_space(12.);
                    let text = self
                        .repo
                        .blocked
                        .as_ref()
                        .map(|s| format!("已暂停保存　{s}"))
                        .unwrap_or_else(|| {
                            if self.capture.is_some() && !self.error {
                                "请按组合键，Esc 取消。".to_owned()
                            } else if !self.message.is_empty() {
                                self.message.clone()
                            } else if self.expert.is_some() {
                                "请先到方案页校验或取消专家设置。".to_owned()
                            } else if dirty {
                                "有未保存的更改".to_owned()
                            } else {
                                if cfg!(windows) {
                                    "已保存到本机     Ctrl + S 保存更改"
                                } else {
                                    "已保存到本机     ⌘ S 保存更改"
                                }
                                .to_owned()
                            }
                        });
                    let color = if self.repo.blocked.is_some() || self.error {
                        danger()
                    } else if dirty {
                        accent()
                    } else {
                        muted()
                    };
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(Label::new(RichText::new(&text).size(13.).color(color)).truncate())
                            .on_hover_text(text);
                    });
                });
            });
    }
    fn content(&mut self, ui: &mut Ui) {
        let searching = !self.search.trim().is_empty();
        let heading = if searching {
            "搜索结果"
        } else {
            self.page.label()
        };
        let intro = if searching {
            "可直接在下方修改设置。点击左侧栏目退出搜索。"
        } else {
            self.page.intro()
        };
        ui.horizontal(|ui| {
            ui.label(title(heading, 24.));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.page != Page::Trial
                    && ui
                        .add(
                            Button::new(RichText::new("输入试打  ›").color(accent()))
                                .min_size(vec2(98., 32.))
                                .corner_radius(7),
                        )
                        .clicked()
                {
                    self.go(Page::Trial)
                }
                #[cfg(windows)]
                if self.system != setup::Status::Installed && setup::PACKAGED {
                    let label = match self.system {
                        setup::Status::Upgrade(_) => "升级输入法",
                        setup::Status::New => "安装输入法",
                        _ => "检查安装",
                    };
                    if ui.add(action(label)).clicked() {
                        self.change_setup(false)
                    }
                }
            });
        });
        ui.label(note(intro));
        ui.add_space(9.);
        if self.repo.blocked.is_some() {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(danger(), "无法读取完整配置，已保护原文件。");
                if ui.button("重新载入").clicked() {
                    self.reload()
                }
            });
        }
        let view = (
            self.page,
            self.search.trim(),
            self.expert.is_some(),
            self.license.is_some(),
        );
        ScrollArea::vertical()
            .id_salt(view)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width((ui.available_width() - 10.).max(100.));
                ui.add_space(2.);
                if searching {
                    self.prefs(ui)
                } else {
                    match self.page {
                        Page::Skins => self.skins(ui),
                        Page::Words => self.library(ui),
                        Page::Quick => {
                            self.prefs(ui);
                            self.phrases(ui)
                        }
                        Page::Schemes => self.schemes(ui),
                        Page::Trial => self.trial_ui(ui),
                        Page::Help => self.help(ui),
                        _ => self.prefs(ui),
                    }
                }
                ui.add_space(25.);
            });
    }
}
impl App {
    fn draw(&mut self, ctx: &Context) {
        let appearance = |o: &modian_core::Options| (o.skin, o.theme, o.accent);
        let before = appearance(&self.repo.draft.options);
        theme::apply(ctx, &self.repo.draft.options);
        if self.capture.is_some() {
            self.capture_keys(ctx)
        } else if self.expert.is_none()
            && ctx.input_mut(|i| {
                i.consume_key(Modifiers::COMMAND, Key::S) || i.consume_key(Modifiers::CTRL, Key::S)
            })
        {
            self.save()
        }
        self.sidebar(ctx);
        self.bottom(ctx);
        CentralPanel::default()
            .frame(Frame::new().fill(canvas()).inner_margin(Margin {
                left: 28,
                right: 19,
                top: 20,
                bottom: 0,
            }))
            .show(ctx, |ui| self.content(ui));
        if before != appearance(&self.repo.draft.options) {
            ctx.request_discard("Refresh the whole window with the selected skin");
        }
    }
}
impl eframe::App for App {
    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        Rgba::from(hair()).to_array()
    }
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        platform::bind(ctx);
        let requested = platform::pending();
        if requested != 0 {
            self.go(Page::start(requested));
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        if ctx.input(|i| i.viewport().close_requested())
            && (self.repo.dirty() || self.expert.is_some())
            && !platform::confirm("有未保存的设置。放弃这些更改并关闭窗口？")
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        }
        self.draw(ctx);
        #[cfg(feature = "visual-tests")]
        if let Some(mut shots) = self.screens.take() {
            shots.tick(self, ctx);
            self.screens = Some(shots);
        }
    }
}
pub fn window_options() -> eframe::NativeOptions {
    let mut viewport = ViewportBuilder::default()
        .with_title(platform::TITLE)
        .with_inner_size([960., 736.])
        .with_min_inner_size([770., 540.]);
    if let Some(icon) = theme::icon() {
        viewport = viewport.with_icon(icon)
    }
    eframe::NativeOptions {
        viewport,
        centered: true,
        persist_window: false,
        ..Default::default()
    }
}
fn show(code: u32, test: bool) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    platform::init();
    if code != 0 && platform::reopen(code) {
        return Ok(());
    }
    let root = if test {
        std::env::current_dir()
            .map_err(|e| e.to_string())?
            .join("build/ui-test")
            .join(if code == 0 { "defaults" } else { "manual" })
    } else {
        host::user_root().map_err(|e| e.to_string())?
    };
    let options = window_options();
    #[cfg(feature = "visual-tests")]
    let options = if test && code == 0 {
        eframe::NativeOptions {
            viewport: options.viewport.with_active(false).with_taskbar(false),
            ..options
        }
    } else {
        options
    };
    eframe::run_native(
        platform::TITLE,
        options,
        Box::new(move |cc| {
            #[cfg(feature = "visual-tests")]
            if test && code == 0 {
                screenshots::hide_gallery(&cc.egui_ctx)?;
            }
            theme::fonts(&cc.egui_ctx)?;
            let app = App::new(root, Page::start(code));
            theme::apply(&cc.egui_ctx, &app.repo.draft.options);
            #[cfg(feature = "visual-tests")]
            let app = if test && code == 0 {
                screenshots::start(app)
            } else {
                app
            };
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| e.to_string())
}
fn run(arg: &str) -> Result<(), String> {
    match arg {
        #[cfg(windows)]
        "--verify-package" => setup::verify(),
        #[cfg(windows)]
        "--preflight" => setup::preflight(),
        "--verify-install" => {
            if setup::status() != setup::Status::Installed {
                return Err("未完成安装。".into());
            }
            #[cfg(windows)]
            setup::preflight()?;
            let repo = Repository::open(host::user_root().map_err(|e| e.to_string())?);
            if let Some(e) = repo.blocked {
                return Err(e);
            }
            Ok(())
        }
        #[cfg(windows)]
        "--machine-install" | "--machine-uninstall" => setup::machine(arg == "--machine-uninstall"),
        #[cfg(windows)]
        "--uninstall" => setup::change(true).map(|_| ()),
        #[cfg(windows)]
        "--enable" => {
            if setup::status() == setup::Status::Installed {
                platform::enable(false)
            } else {
                Err("请先完成安装。".into())
            }
        }
        "" | "--settings" => show(1, false),
        "--dictionary" => show(2, false),
        "--trial" => show(3, false),
        "--guide" => show(4, false),
        "--skins" => show(5, false),
        "--panel" => show(6, false),
        #[cfg(feature = "visual-tests")]
        "--render-tests" => show(0, true),
        #[cfg(feature = "visual-tests")]
        "--test-settings" => show(1, true),
        #[cfg(feature = "visual-tests")]
        "--test-trial" => show(3, true),
        _ => Err("无法识别此启动选项。".into()),
    }
}
fn main() {
    #[cfg(windows)]
    platform::init();
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() > 1 {
        std::process::exit(2)
    }
    let arg = args.first().map_or("", |v| v.to_str().unwrap_or("?"));
    if let Err(e) = run(arg) {
        #[cfg(feature = "visual-tests")]
        if arg == "--render-tests" {
            eprintln!("Rendering failed: {e}");
        }
        if !matches!(
            arg,
            "--verify-package" | "--verify-install" | "--preflight" | "--render-tests"
        ) {
            platform::alert(&e)
        }
        std::process::exit(1)
    }
}
