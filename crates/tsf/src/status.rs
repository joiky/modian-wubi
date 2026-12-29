use crate::{Command, service::State, surface::*};
use modian_core::Options;
use std::{
    cell::{Cell, RefCell},
    ptr::{null, null_mut},
    rc::{Rc, Weak},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::Threading::GetCurrentThreadId,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

const TIMEOUT: usize = 0x5307;
#[derive(Default)]
pub struct Status {
    target: Weak<State>,
    handle: Cell<HWND>,
    brief: Cell<bool>,
    dark: Cell<bool>,
    chinese: Cell<bool>,
    labels: RefCell<[&'static str; 5]>,
    size: Cell<(i32, i32)>,
    drag: Cell<Option<(i32, i32)>>,
    stored: Cell<Option<(i32, i32)>>,
}
impl Status {
    pub fn new(target: Weak<State>) -> Rc<Self> {
        Rc::new(Self {
            target,
            ..Default::default()
        })
    }
    pub fn close(&self) {
        self.drag.take();
        self.destroy()
    }
    pub fn show(self: &Rc<Self>, opt: &Options, zh: bool, alert: bool) {
        let brief = opt.status_bar == 0;
        if brief && (!alert || !opt.show_mode) {
            self.close();
            return;
        }
        unsafe {
            let owner = GetAncestor(GetFocus(), GA_ROOT);
            if owner.is_null()
                || owner != GetAncestor(GetForegroundWindow(), GA_ROOT)
                || GetWindowThreadProcessId(owner, null_mut()) != GetCurrentThreadId()
            {
                self.close();
                return;
            }
            if !self.handle.get().is_null() && GetWindow(self.handle.get(), GW_OWNER) != owner {
                self.close()
            }
            self.brief.set(brief);
            self.chinese.set(zh);
            self.dark.set(dark(opt.theme));
            self.labels.replace([
                if zh { "中" } else { "英" },
                if opt.single_only {
                    "单字"
                } else {
                    ["混输", "五笔", "拼音"][opt.mode.min(2)]
                },
                if opt.full_width { "全角" } else { "半角" },
                if opt.punctuation { "，。" } else { ", ." },
                if opt.traditional { "繁" } else { "简" },
            ]);
            if self.handle.get().is_null() {
                self.create(owner, "墨点五笔状态栏", true);
            }
            let w = self.handle.get();
            if w.is_null() {
                return;
            }
            let d = dpi(owner);
            let (cx, cy) = if brief && opt.compact {
                (scale(198, d), scale(29, d))
            } else {
                (scale(250, d), scale(36, d))
            };
            self.size.set((cx, cy));
            let mut frame = RECT::default();
            GetWindowRect(owner, &mut frame);
            let area = work_area(frame);
            let (x, y) = if brief {
                ((area.left + area.right - cx) / 2, area.bottom - 3 * cy)
            } else if opt.status_bar == 2 {
                self.stored
                    .get()
                    .unwrap_or((area.right - cx - cy, area.bottom - 2 * cy))
            } else {
                (frame.right - cx - cy / 2, frame.top + cy + cy / 2)
            };
            let x = x.clamp(area.left, area.left.max(area.right - cx));
            let y = y.clamp(area.top, area.top.max(area.bottom - cy));
            SetWindowPos(
                w,
                HWND_TOP,
                x,
                y,
                cx,
                cy,
                SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
            );
            InvalidateRect(w, null(), 0);
            if brief {
                SetTimer(w, TIMEOUT, 1150, None);
            } else {
                KillTimer(w, TIMEOUT);
            }
        }
    }
    fn send(&self, cmd: Command) {
        if let Some(s) = self.target.upgrade() {
            let _ = s.command(cmd);
        }
    }
    fn draw(&self, dc: HDC) {
        let (cx, cy) = self.size.get();
        let dark = self.dark.get();
        let font = Font::new(cy * 4 / 10, FW_SEMIBOLD, "");
        unsafe {
            SetBkMode(dc, TRANSPARENT as i32);
        }
        fill(
            dc,
            rect(0, 0, cx, cy),
            if dark {
                rgb(34, 41, 42)
            } else {
                rgb(246, 250, 249)
            },
            0,
        );
        let start = cx / 16;
        font.draw(
            dc,
            "⋮",
            rect(0, 0, start, cy),
            rgb(105, 140, 134),
            DT_CENTER,
        );
        for (i, label) in self.labels.borrow().iter().enumerate() {
            let i = i as i32;
            let area = rect(
                start + i * (cx - start) / 5,
                0,
                start + (i + 1) * (cx - start) / 5,
                cy,
            );
            let color = if i == 0 {
                fill(
                    dc,
                    area,
                    if self.chinese.get() {
                        rgb(11, 104, 91)
                    } else {
                        rgb(60, 82, 117)
                    },
                    0,
                );
                rgb(255, 255, 255)
            } else if dark {
                rgb(226, 239, 235)
            } else {
                rgb(36, 58, 57)
            };
            font.draw(dc, label, area, color, DT_CENTER)
        }
    }
}
impl Surface for Status {
    fn hwnd(&self) -> &Cell<HWND> {
        &self.handle
    }
    fn proc(&self, w: HWND, m: u32, wp: usize, lp: isize) -> Option<isize> {
        let (cx, cy) = self.size.get();
        let (x, y) = xy(lp);
        unsafe {
            match m {
                WM_TIMER if wp == TIMEOUT && self.brief.get() => self.close(),
                WM_MOUSEACTIVATE => return Some(MA_NOACTIVATE as isize),
                WM_NCHITTEST if self.brief.get() => return Some(HTTRANSPARENT as isize),
                WM_ERASEBKGND => return Some(1),
                WM_RBUTTONUP => self.send(Command::Settings),
                WM_LBUTTONDOWN if x < cx / 16 => {
                    self.drag.set(Some((x, y)));
                    SetCapture(w);
                }
                WM_CAPTURECHANGED => self.drag.set(None),
                WM_MOUSEMOVE => {
                    if let Some((dx, dy)) = self.drag.get() {
                        let mut pt = POINT::default();
                        GetCursorPos(&mut pt);
                        let pos = (pt.x - dx, pt.y - dy);
                        self.stored.set(Some(pos));
                        SetWindowPos(
                            w,
                            null_mut(),
                            pos.0,
                            pos.1,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                    }
                    SetCursor(LoadCursorW(
                        null_mut(),
                        if x < cx / 16 { IDC_SIZEALL } else { IDC_HAND },
                    ));
                }
                WM_LBUTTONUP => {
                    if self.drag.take().is_some() {
                        ReleaseCapture();
                    } else if (cx / 16..cx).contains(&x) {
                        let index = ((x - cx / 16) * 5 / (cx - cx / 16)) as usize;
                        self.send(
                            [
                                Command::Toggle,
                                Command::Scheme,
                                Command::Width,
                                Command::Marks,
                                Command::Script,
                            ][index],
                        )
                    }
                }
                WM_PAINT => paint(w, cx, cy, |dc| self.draw(dc)),
                WM_PRINTCLIENT => self.draw(wp as HDC),
                _ => return None,
            }
        }
        Some(0)
    }
}
