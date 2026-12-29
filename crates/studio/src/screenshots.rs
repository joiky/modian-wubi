//! Compiled only for the local graphics review. Uses an isolated, empty
//! profile and captures only the client area rendered by this process.
use crate::{
    App,
    pages::{PAGES, Page},
};
use modian_core::appearance::SKINS;
const NORMAL: usize = PAGES.len() * 2;
const VERTICAL: usize = NORMAL + SKINS.len() * 2 + 4;
const SHOTS: usize = VERTICAL + 4;
use eframe::{egui::*, icon_data::IconDataExt};
use std::{fs, path::PathBuf};
// The OpenGL driver needs the interactive display's pixel formats. Keep
// the gallery window composed for frame capture but invisible to the user.
// The runner creates it hidden and applies this before the very first paint.
#[cfg(target_os = "macos")]
pub fn hide_gallery(_: &Context) -> Result<(), String> {
    crate::platform::hide_gallery();
    Ok(())
}
#[cfg(windows)]
pub fn hide_gallery(ctx: &Context) -> Result<(), String> {
    use windows_sys::Win32::{Graphics::Dwm::*, UI::WindowsAndMessaging::*};
    crate::platform::bind(ctx);
    let window = crate::platform::own_window();
    if window.is_null() {
        return Err("Gallery window unavailable".into());
    }
    // SAFETY: the window belongs to our own display thread. Both attributes
    // use a four-byte value. Do not continue if DWM cannot hide the window.
    unsafe {
        let style = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
        let hidden = (style & !WS_EX_APPWINDOW) | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
        SetWindowLongPtrW(window, GWL_EXSTYLE, hidden as isize);
        let enabled = 1u32;
        let mut state = 0u32;
        if GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_NOACTIVATE == 0
            || DwmSetWindowAttribute(
                window,
                DWMWA_CLOAK as u32,
                (&enabled as *const u32).cast(),
                4,
            ) < 0
            || DwmGetWindowAttribute(
                window,
                DWMWA_CLOAKED as u32,
                (&mut state as *mut u32).cast(),
                4,
            ) < 0
            || state == 0
        {
            return Err("DWM gallery isolation failed".into());
        }
    }
    Ok(())
}

pub struct Screens {
    index: usize,
    ticks: usize,
    folder: PathBuf,
}
pub fn start(mut app: App) -> App {
    let folder = PathBuf::from("build/ui-test");
    fs::create_dir_all(&folder).unwrap();
    app.repo.draft.options.theme = 1;
    app.repo.saved.options.theme = 1;
    app.system = crate::setup::Status::Installed;
    app.screens = Some(Screens {
        index: 0,
        ticks: 0,
        folder,
    });
    app
}
impl Screens {
    pub fn tick(&mut self, app: &mut App, ctx: &Context) {
        if self.index >= SHOTS {
            app.repo.draft = app.repo.saved.clone();
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        let screenshot = ctx.input(|i| {
            i.events.iter().find_map(|e| {
                if let Event::Screenshot { image, .. } = e {
                    Some(image.clone())
                } else {
                    None
                }
            })
        });
        if let Some(image) = screenshot {
            let data = IconData {
                width: image.width() as u32,
                height: image.height() as u32,
                rgba: image.pixels.iter().flat_map(|c| c.to_array()).collect(),
            };
            fs::write(
                self.folder.join(if self.index < NORMAL {
                    format!(
                        "{}{:?}.png",
                        if self.index >= PAGES.len() {
                            "Min-"
                        } else {
                            ""
                        },
                        PAGES[self.index % PAGES.len()]
                    )
                } else if self.index < VERTICAL - 4 {
                    let i = self.index - NORMAL;
                    format!(
                        "Skin-{:02}-{}.png",
                        i / 2,
                        if i % 2 == 1 { "dark" } else { "light" }
                    )
                } else if self.index < VERTICAL {
                    format!("Dark-{:?}.png", app.page)
                } else if self.index == SHOTS - 1 {
                    "Vertical-Large.png".into()
                } else {
                    format!("Vertical-{:?}.png", app.page)
                }),
                data.to_png_bytes().unwrap(),
            )
            .unwrap();
            self.index += 1;
            self.ticks = 0;
            if self.index == PAGES.len() {
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(770., 540.)));
            }
            if self.index < NORMAL {
                app.go(PAGES[self.index % PAGES.len()]);
                if app.page == crate::pages::Page::Trial {
                    app.trial_mut().demo()
                }
            } else if self.index < SHOTS {
                if self.index == NORMAL {
                    ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(960., 736.)));
                }
                if self.index < VERTICAL - 4 {
                    let i = self.index - NORMAL;
                    app.repo.draft.options.skin = i / 2;
                    app.repo.draft.options.theme = 1 + i % 2;
                    app.go(Page::Skins);
                } else if self.index < VERTICAL {
                    app.repo.draft.options.skin = 5;
                    app.repo.draft.options.theme = 2;
                    app.go([Page::Main, Page::Trial, Page::Marks, Page::Panel]
                        [self.index - (VERTICAL - 4)]);
                    if app.page == Page::Trial {
                        app.trial_mut().demo()
                    }
                } else {
                    let index = self.index - VERTICAL;
                    if index == 3 {
                        ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(770., 540.)));
                    }
                    let o = &mut app.repo.draft.options;
                    o.skin = 0;
                    o.theme = 1;
                    o.vertical = true;
                    o.font_size = if index == 3 { 36 } else { 14 };
                    o.compact = index != 3;
                    app.go([Page::Panel, Page::Trial, Page::Skins, Page::Panel][index]);
                    if app.page == Page::Trial {
                        app.trial_mut().demo()
                    }
                }
            } else {
                app.repo.draft = app.repo.saved.clone();
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
        self.ticks += 1;
        if self.ticks == 7 {
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()))
        }
        if self.ticks > 300 {
            std::process::exit(3)
        }
        ctx.request_repaint()
    }
}
