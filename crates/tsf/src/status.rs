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
    UI::{Controls::WM_MOUSELEAVE, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

const TIMEOUT: usize = 0x5307;
struct BarFont {
    family: String,
    size: i32,
    font: Font,
}
fn button(cx: i32, cy: i32, i: i32) -> Bounds {
    let grip = cx / 16;
    let edge = |n| grip + n * (cx - grip) / 5;
    rect(edge(i), 0, edge(i + 1), cy)
}
fn hit(cx: i32, cy: i32, x: i32, y: i32) -> Option<usize> {
    (0..5)
        .find(|&i| inside(button(cx, cy, i), x, y))
        .map(|i| i as usize)
}
#[derive(Default)]
pub struct Status {
    target: Weak<State>,
    handle: Cell<HWND>,
    brief: Cell<bool>,
    theme: Cell<Option<Theme>>,
    dpi: Cell<i32>,
    font: RefCell<Option<BarFont>>,
    buffer: BackBuffer,
    hover: Cell<Option<usize>>,
    tracking: Cell<bool>,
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
        self.hover.take();
        self.tracking.set(false);
        self.buffer.clear();
        self.font.take();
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
            self.theme.set(Some(Theme::new(opt)));
            self.labels
                .replace(modian_core::appearance::status_labels(opt, zh));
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
            let size = scale(if brief && opt.compact { 12 } else { 14 }, d);
            if self
                .font
                .borrow()
                .as_ref()
                .is_none_or(|f| f.size != size || f.family != opt.typeface)
            {
                self.font.replace(Some(BarFont {
                    family: opt.typeface.clone(),
                    size,
                    font: Font::new(size, FW_SEMIBOLD, &opt.typeface),
                }));
            }
            self.dpi.set(d);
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
        let font = self.font.borrow();
        let (Some(font), Some(theme)) = (font.as_ref(), self.theme.get()) else {
            return;
        };
        let d = self.dpi.get();
        let contrast = high_contrast();
        let style = theme.resolve(d, contrast);
        let c = &style.colors;
        unsafe {
            SetBkMode(dc, TRANSPARENT as i32);
        }
        let bounds = rect(0, 0, cx, cy);
        fill(dc, bounds, c.edge, 0);
        fill(dc, inset(bounds, 1), c.canvas, 0);
        let grip = rect(0, 0, cx / 16, cy);
        if contrast {
            font.font.draw(dc, "⋮", grip, c.ink, DT_CENTER);
        } else {
            style.mark(dc, inset(grip, scale(1, d)));
        }
        for (i, label) in self.labels.borrow().iter().enumerate() {
            let area = button(cx, cy, i as i32);
            let inside = inset(area, scale(3, d));
            let color = if i == 0 && self.chinese.get() {
                style.select(dc, inside)
            } else {
                if self.hover.get() == Some(i) || i == 0 {
                    style.hover(dc, inside);
                } else if i > 1 {
                    let gap = cy / 3;
                    fill(dc, rect(area.left, gap, area.left + 1, cy - gap), c.edge, 0);
                }
                c.ink
            };
            font.font.draw(dc, label, area, color, DT_CENTER)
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
                WM_NCDESTROY | WM_DISPLAYCHANGE => {
                    self.buffer.clear();
                    return None;
                }
                WM_RBUTTONUP => self.send(Command::Settings),
                WM_LBUTTONDOWN if inside(rect(0, 0, cx / 16, cy), x, y) => {
                    self.drag.set(Some((x, y)));
                    SetCapture(w);
                }
                WM_CAPTURECHANGED => self.drag.set(None),
                WM_MOUSEMOVE => {
                    if !self.tracking.get() {
                        self.tracking.set(track_leave(w));
                    }
                    if let Some((dx, dy)) = self.drag.get() {
                        let mut pt = POINT::default();
                        GetCursorPos(&mut pt);
                        let work = work_area(rect(pt.x, pt.y, pt.x + 1, pt.y + 1));
                        let pos = (
                            (pt.x - dx).clamp(work.left, (work.right - cx).max(work.left)),
                            (pt.y - dy).clamp(work.top, (work.bottom - cy).max(work.top)),
                        );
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
                    } else {
                        let item = hit(cx, cy, x, y);
                        if self.hover.replace(item) != item {
                            InvalidateRect(w, null(), 0);
                        }
                    }
                    SetCursor(LoadCursorW(
                        null_mut(),
                        if self.drag.get().is_some() || x < cx / 16 {
                            IDC_SIZEALL
                        } else {
                            IDC_HAND
                        },
                    ));
                }
                WM_MOUSELEAVE => {
                    self.tracking.set(false);
                    if self.hover.take().is_some() {
                        InvalidateRect(w, null(), 0);
                    }
                }
                WM_LBUTTONUP => {
                    if self.drag.take().is_some() {
                        ReleaseCapture();
                    } else if let Some(index) = hit(cx, cy, x, y) {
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
                WM_PAINT => self.buffer.paint(w, cx, cy, |dc| self.draw(dc)),
                WM_PRINTCLIENT => print(wp as HDC, |dc| self.draw(dc)),
                _ => return None,
            }
        }
        Some(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fractional_dpi_buttons_share_their_drawn_edges() {
        for dpi in [96, 120, 144, 168, 192, 240, 288] {
            let (cx, cy) = (scale(250, dpi), scale(36, dpi));
            assert_eq!(hit(cx, cy, cx / 16 - 1, 0), None);
            for i in 0..5 {
                let r = button(cx, cy, i);
                assert_eq!(hit(cx, cy, r.left, r.top), Some(i as usize));
                assert_eq!(hit(cx, cy, r.right - 1, r.bottom - 1), Some(i as usize));
                assert_eq!(hit(cx, cy, r.left, r.bottom), None);
                assert_eq!(hit(cx, cy, r.left, -1), None);
            }
            assert_eq!(hit(cx, cy, cx, cy / 2), None);
        }
    }
}
