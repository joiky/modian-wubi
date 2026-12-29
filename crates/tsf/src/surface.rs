//! Shared, non-activating popup plumbing. The window owns exactly one Rc
//! until WM_NCDESTROY. A nested focus loss may destroy it in any callback.
use super::{Lifetime, module};
use modian_windows::wide;
use std::{
    cell::Cell,
    ptr::{null, null_mut},
    rc::Rc,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    System::Registry::*,
    UI::{
        HiDpi::GetDpiForWindow,
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};
pub type Bounds = RECT;
pub fn rect(left: i32, top: i32, right: i32, bottom: i32) -> Bounds {
    RECT {
        left,
        top,
        right,
        bottom,
    }
}
pub fn inside(r: Bounds, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}
pub fn xy(lp: isize) -> (i32, i32) {
    (lp as i16 as i32, (lp >> 16) as i16 as i32)
}
pub fn dpi(w: HWND) -> i32 {
    match unsafe { GetDpiForWindow(w) } {
        0 => 96,
        x => x as i32,
    }
}
pub fn scale(v: i32, dpi: i32) -> i32 {
    (v * dpi + 48) / 96
}
pub fn work_area(anchor: Bounds) -> Bounds {
    unsafe {
        let mut mon = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(MonitorFromRect(&anchor, MONITOR_DEFAULTTONEAREST), &mut mon) != 0 {
            return mon.rcWork;
        }
        rect(
            0,
            0,
            GetSystemMetrics(SM_CXSCREEN),
            GetSystemMetrics(SM_CYSCREEN),
        )
    }
}
pub fn dark(theme: usize) -> bool {
    if theme != 0 {
        return theme == 2;
    }
    let (mut light, mut bytes) = (1u32, 4u32);
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            windows_sys::w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            windows_sys::w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut light as *mut u32).cast(),
            &mut bytes,
        );
    }
    light == 0
}
struct Owner<T> {
    state: Rc<T>,
    _life: Lifetime,
}
pub trait Surface: Sized + 'static {
    fn hwnd(&self) -> &Cell<HWND>;
    fn proc(&self, w: HWND, m: u32, wp: usize, lp: isize) -> Option<isize>;
    fn create(self: &Rc<Self>, owner: HWND, title: &str, small: bool) -> HWND {
        unsafe {
            let w = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                windows_sys::w!("STATIC"),
                wide(title).as_ptr(),
                WS_POPUP | 0x0100,
                0,
                0,
                1,
                1,
                owner,
                null_mut(),
                module(),
                null(),
            );
            if w.is_null() {
                return w;
            }
            let obj = Rc::new(Owner {
                state: self.clone(),
                _life: Lifetime::new(),
            });
            let data = Rc::into_raw(obj);
            if SetWindowSubclass(w, Some(subclass::<Self>), 1, data as usize) == 0 {
                drop(Rc::from_raw(data));
                DestroyWindow(w);
                return null_mut();
            }
            self.hwnd().set(w);
            let style = if small {
                DWMWCP_ROUNDSMALL
            } else {
                DWMWCP_ROUND
            };
            DwmSetWindowAttribute(
                w,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                (&style as *const i32).cast(),
                4,
            );
            w
        }
    }
    fn destroy(&self) {
        let w = self.hwnd().take();
        if !w.is_null() {
            unsafe {
                DestroyWindow(w);
            }
        }
    }
    fn visible(&self) -> bool {
        let w = self.hwnd().get();
        !w.is_null() && unsafe { IsWindowVisible(w) != 0 }
    }
}
unsafe extern "system" fn subclass<T: Surface>(
    w: HWND,
    msg: u32,
    wp: usize,
    lp: isize,
    id: usize,
    data: usize,
) -> isize {
    // SAFETY: SetWindowSubclass and its callbacks are confined to the owning
    // thread. Hold a separate strong reference through DefSubclassProc.
    unsafe {
        let p = data as *const Owner<T>;
        Rc::increment_strong_count(p);
        let owner = Rc::from_raw(p);
        if msg == WM_NCDESTROY {
            RemoveWindowSubclass(w, Some(subclass::<T>), id);
            if owner.state.hwnd().get() == w {
                owner.state.hwnd().set(null_mut())
            }
            drop(Rc::from_raw(p));
        }
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            owner.state.proc(w, msg, wp, lp)
        }));
        result
            .ok()
            .flatten()
            .unwrap_or_else(|| DefSubclassProc(w, msg, wp, lp))
    }
}
pub const fn rgb(r: u32, g: u32, b: u32) -> u32 {
    r | (g << 8) | (b << 16)
}
pub struct Font(HFONT);
impl Drop for Font {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.0);
        }
    }
}
impl Font {
    pub fn new(size: i32, weight: u32, family: &str) -> Self {
        let family = if family.is_empty() {
            "Microsoft YaHei UI"
        } else {
            family
        };
        Self(unsafe {
            CreateFontW(
                -size,
                0,
                0,
                0,
                weight as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET.into(),
                OUT_DEFAULT_PRECIS.into(),
                CLIP_DEFAULT_PRECIS.into(),
                CLEARTYPE_QUALITY.into(),
                DEFAULT_PITCH.into(),
                wide(family).as_ptr(),
            )
        })
    }
    pub fn measure(&self, dc: HDC, s: &str) -> SIZE {
        unsafe {
            let old = SelectObject(dc, self.0);
            let mut value = SIZE::default();
            let w = wide(s);
            GetTextExtentPoint32W(dc, w.as_ptr(), (w.len() - 1) as i32, &mut value);
            SelectObject(dc, old);
            value
        }
    }
    pub fn draw(&self, dc: HDC, s: &str, mut area: Bounds, color: u32, flags: u32) {
        if area.right <= area.left || s.is_empty() {
            return;
        }
        let w = wide(s);
        unsafe {
            let old = SelectObject(dc, self.0);
            SetTextColor(dc, color);
            DrawTextW(
                dc,
                w.as_ptr(),
                (w.len() - 1) as i32,
                &mut area,
                flags | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
            );
            SelectObject(dc, old);
        }
    }
}
pub fn fill(dc: HDC, r: Bounds, color: u32, radius: i32) {
    unsafe {
        let brush = CreateSolidBrush(color);
        if radius == 0 {
            FillRect(dc, &r, brush);
        } else {
            let b = SelectObject(dc, brush);
            let p = SelectObject(dc, GetStockObject(NULL_PEN));
            RoundRect(dc, r.left, r.top, r.right, r.bottom, radius, radius);
            SelectObject(dc, p);
            SelectObject(dc, b);
        }
        DeleteObject(brush);
    }
}
pub fn paint(w: HWND, cx: i32, cy: i32, draw: impl FnOnce(HDC)) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(w, &mut ps);
        let mem = CreateCompatibleDC(dc);
        let bmp = CreateCompatibleBitmap(dc, cx, cy);
        if !mem.is_null() && !bmp.is_null() {
            let before = SelectObject(mem, bmp);
            draw(mem);
            BitBlt(dc, 0, 0, cx, cy, mem, 0, 0, SRCCOPY);
            SelectObject(mem, before);
        } else if !dc.is_null() {
            draw(dc)
        }
        if !bmp.is_null() {
            DeleteObject(bmp);
        }
        if !mem.is_null() {
            DeleteDC(mem);
        }
        EndPaint(w, &ps);
    }
}
