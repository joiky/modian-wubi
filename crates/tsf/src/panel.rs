use crate::{
    Command, Engine, Key, access,
    frame::{Fonts, Frame},
    service::State,
    surface::*,
};
use std::{
    cell::{Cell, RefCell},
    ptr::{null, null_mut},
    rc::{Rc, Weak},
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{HWND as Window, RECT as Caret},
    System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
    UI::Shell::{FrameworkInputPane, IFrameworkInputPane},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{
        Accessibility::NotifyWinEvent, Controls::WM_MOUSELEAVE, Input::KeyboardAndMouse::*,
        WindowsAndMessaging::*,
    },
};

static SERIAL: AtomicUsize = AtomicUsize::new(1);
pub const ACTION: u32 = WM_APP + 0x4d5;
#[derive(Default)]
struct Touch {
    pane: RefCell<Option<IFrameworkInputPane>>,
    check: Cell<Option<Instant>>,
    bounds: Cell<Caret>,
}
impl Touch {
    fn area(&self) -> Caret {
        let now = Instant::now();
        if self.check.get().is_some_and(|t| t > now) {
            return self.bounds.get();
        }
        self.check.set(Some(now + Duration::from_millis(400)));
        let old = self.pane.borrow().clone();
        let pane = old.or_else(|| {
            unsafe { CoCreateInstance(&FrameworkInputPane, None, CLSCTX_INPROC_SERVER) }.ok()
        });
        let area = pane.as_ref().and_then(|p| unsafe { p.Location() }.ok());
        if area.is_some() {
            self.pane.replace(pane);
        } else {
            self.pane.take();
            self.check.set(Some(now + Duration::from_secs(4)))
        }
        self.bounds.set(area.unwrap_or_default());
        self.bounds.get()
    }
    fn reset(&self) {
        self.check.set(None);
        self.bounds.take();
        self.pane.take();
    }
}
#[derive(Default)]
pub struct Panel {
    target: Weak<State>,
    handle: Cell<HWND>,
    owner: Cell<HWND>,
    anchor: Cell<Bounds>,
    touch: Touch,
    fonts: RefCell<Option<Rc<Fonts>>>,
    frame: RefCell<Option<Rc<Frame>>>,
    hover: Cell<Option<Key>>,
}
impl Panel {
    pub fn new(target: Weak<State>) -> Rc<Self> {
        Rc::new(Self {
            target,
            ..Default::default()
        })
    }
    pub fn visible(&self) -> bool {
        Surface::visible(self)
    }
    pub fn dismiss(&self) {
        self.display(false);
        self.frame.take();
        self.hover.take();
    }
    pub fn close(&self) {
        self.dismiss();
        let w = self.handle.get();
        if !w.is_null() {
            access::disconnect(w);
            self.destroy()
        }
        self.owner.take();
        self.fonts.take();
        self.touch.reset();
    }
    pub fn update(self: &Rc<Self>, e: &Engine, owner: Window, caret: Caret) {
        let owner = owner.0;
        if owner.is_null() || unsafe { IsWindow(owner) == 0 } {
            self.close();
            return;
        }
        if self.owner.get() != owner {
            self.close()
        }
        if self.handle.get().is_null() {
            self.owner.set(owner);
            self.create(owner, "墨点五笔候选", false);
        }
        let w = self.handle.get();
        if w.is_null() {
            return;
        }
        let anchor = rect(caret.left, caret.top, caret.right, caret.bottom);
        self.anchor.set(anchor);
        let fonts = Fonts::get(self.fonts.take(), e.options(), dpi(owner));
        self.fonts.replace(Some(fonts.clone()));
        let frame = Frame::new(w, fonts, SERIAL.fetch_add(1, Ordering::Relaxed), anchor, e);
        self.hover.set(None);
        self.frame.replace(Some(Rc::new(frame)));
    }
    pub fn relocate(self: &Rc<Self>, e: &Engine, owner: Window, caret: Caret) {
        if !self.visible() {
            return;
        }
        let dpi_changed = self
            .fonts
            .borrow()
            .as_ref()
            .is_none_or(|f| f.dpi != dpi(owner.0));
        if owner.0 != self.owner.get() || dpi_changed {
            self.update(e, owner, caret);
            self.display(true);
            return;
        }
        self.anchor
            .set(rect(caret.left, caret.top, caret.right, caret.bottom));
        self.place(false)
    }
    pub fn display(&self, show: bool) {
        let w = self.handle.get();
        if w.is_null() {
            return;
        }
        if show {
            self.place(true)
        } else if self.visible() {
            let frame = self.frame.borrow().clone();
            unsafe {
                ShowWindow(w, SW_HIDE);
                NotifyWinEvent(EVENT_OBJECT_IME_HIDE, w, OBJID_CLIENT, 0);
            }
            if let Some(f) = frame {
                access::notify(w, &f, false, true)
            }
        }
    }
    fn place(&self, changed: bool) {
        let Some(f) = self.frame.borrow().clone() else {
            return;
        };
        let was = self.visible();
        let anchor = self.anchor.get();
        let mut work = work_area(anchor);
        let mut x = anchor
            .left
            .clamp(work.left, work.left.max(work.right - f.width));
        let mut y = anchor.bottom + f.gap;
        if !f.follow {
            x = work.left + ((work.right - work.left - f.width) / 2).max(0)
        }
        let kb = self.touch.area();
        let w = self.handle.get();
        if w.is_null()
            || (!changed && !self.visible())
            || self
                .frame
                .borrow()
                .as_ref()
                .is_none_or(|actual| !Rc::ptr_eq(actual, &f))
        {
            return;
        }
        if kb.left < kb.right
            && kb.top < kb.bottom
            && kb.left < x + f.width
            && kb.right > x
            && kb.top > work.top
            && kb.top < work.bottom
            && (kb.bottom > y || !f.follow)
        {
            work.bottom = kb.top
        }
        if !f.follow {
            y = work.bottom - f.height - f.gap
        } else if y + f.height > work.bottom {
            y = anchor.top - f.gap - f.height
        }
        y = y.clamp(work.top, work.top.max(work.bottom - f.height));
        unsafe {
            let mut r = RECT::default();
            if !was
                || GetWindowRect(w, &mut r) == 0
                || (r.left, r.top, r.right, r.bottom) != (x, y, x + f.width, y + f.height)
            {
                let flags = SWP_NOACTIVATE
                    | SWP_NOOWNERZORDER
                    | if was { SWP_NOZORDER } else { SWP_SHOWWINDOW };
                SetWindowPos(w, HWND_TOP, x, y, f.width, f.height, flags);
            }
            if !changed || self.handle.get() != w {
                return;
            }
            InvalidateRect(w, null(), 0);
            access::notify(w, &f, !was, false);
            NotifyWinEvent(
                if was {
                    EVENT_OBJECT_IME_CHANGE
                } else {
                    EVENT_OBJECT_IME_SHOW
                },
                w,
                OBJID_CLIENT,
                0,
            );
        }
    }
    fn send(&self, command: Command) {
        if let Some(target) = self.target.upgrade() {
            let _ = target.command(command);
        }
    }
}
impl Surface for Panel {
    fn hwnd(&self) -> &Cell<HWND> {
        &self.handle
    }
    fn proc(&self, w: HWND, msg: u32, wp: usize, lp: isize) -> Option<isize> {
        if msg == WM_NCDESTROY {
            return None;
        }
        let f = self.frame.borrow().clone()?;
        let (x, y) = xy(lp);
        unsafe {
            match msg {
                WM_GETOBJECT if lp as i32 == access::ROOT => {
                    return Some(access::provider(w, &f, wp, lp));
                }
                ACTION => {
                    if wp == f.generation
                        && self.visible()
                        && let Some(item) = f.items.get((lp as usize) >> 1)
                    {
                        self.send(Command::Input(if lp & 1 == 0 {
                            Key::Select(item.index)
                        } else {
                            Key::Choose(item.index)
                        }))
                    }
                }
                WM_MOUSEACTIVATE => return Some(MA_NOACTIVATE as isize),
                WM_ERASEBKGND => return Some(1),
                WM_PRINTCLIENT => f.draw(wp as HDC, self.hover.get()),
                WM_PAINT => paint(w, f.width, f.height, |dc| f.draw(dc, self.hover.get())),
                WM_MOUSEMOVE => {
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: w,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut track);
                    let hit = f.hit(x, y);
                    if self.hover.replace(hit) != hit {
                        InvalidateRect(w, null(), 0);
                    }
                    if hit.is_some() {
                        SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                    }
                }
                WM_MOUSELEAVE => {
                    self.hover.take();
                    InvalidateRect(w, null(), 0);
                }
                WM_RBUTTONUP => self.send(Command::Settings),
                WM_LBUTTONUP => {
                    if let Some(key) = f.hit(x, y) {
                        self.send(Command::Input(key))
                    }
                }
                WM_MOUSEWHEEL if f.wheel => self.send(Command::Input(if (wp >> 16) as i16 > 0 {
                    Key::PagePrev
                } else {
                    Key::PageNext
                })),
                _ => return None,
            }
        }
        Some(0)
    }
}
