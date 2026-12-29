//! Compiled only for the local graphics review. Uses an isolated, empty
//! profile and captures only the client area rendered by this process.
use crate::{App, pages::PAGES};
use eframe::{egui::*, icon_data::IconDataExt};
use std::{fs, path::PathBuf};
pub struct Screens {
    index: usize,
    ticks: usize,
    folder: PathBuf,
}
pub fn start(mut app: App) -> App {
    let folder = PathBuf::from("build/ui-test");
    fs::create_dir_all(&folder).unwrap();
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
        if self.index >= PAGES.len() * 2 {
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
                self.folder.join(format!(
                    "{}{:?}.png",
                    if self.index >= PAGES.len() {
                        "Min-"
                    } else {
                        ""
                    },
                    PAGES[self.index % PAGES.len()]
                )),
                data.to_png_bytes().unwrap(),
            )
            .unwrap();
            self.index += 1;
            self.ticks = 0;
            if self.index == PAGES.len() {
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(770., 540.)));
            }
            if self.index < PAGES.len() * 2 {
                app.go(PAGES[self.index % PAGES.len()]);
                if app.page == crate::pages::Page::Trial {
                    app.trial.demo()
                }
            } else {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
        self.ticks += 1;
        if self.ticks == 9 {
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()))
        }
        if self.ticks > 300 {
            std::process::exit(3)
        }
        ctx.request_repaint()
    }
}
