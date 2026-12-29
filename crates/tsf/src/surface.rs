//! Shared, non-activating popup plumbing. The window owns exactly one Rc
//! until WM_NCDESTROY. A nested focus loss may destroy it in any callback.
use super::{Lifetime, module};
use modian_core::{
    Options,
    appearance::{Highlight, Motif, Palette, palette, skin},
};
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
        Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
        HiDpi::GetDpiForWindow,
        Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent},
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
pub fn track_leave(w: HWND) -> bool {
    let mut track = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: w,
        dwHoverTime: 0,
    };
    unsafe { TrackMouseEvent(&mut track) != 0 }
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
// The two popup windows run on the TSF apartment. Broadcasts invalidate
// these thread-local values, including when the panel is hidden between words.
thread_local! {
    static SYSTEM_DARK: Cell<Option<bool>> = const { Cell::new(None) };
    static CONTRAST: Cell<Option<bool>> = const { Cell::new(None) };
}
fn reset_theme() {
    SYSTEM_DARK.set(None);
    CONTRAST.set(None);
}
pub fn high_contrast() -> bool {
    if let Some(v) = CONTRAST.get() {
        return v;
    }
    let mut hc = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    let v = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cbSize,
            (&mut hc as *mut HIGHCONTRASTW).cast(),
            0,
        ) != 0
    } && hc.dwFlags & HCF_HIGHCONTRASTON != 0;
    CONTRAST.set(Some(v));
    v
}
fn dark(theme: usize) -> bool {
    if theme != 0 {
        return theme == 2;
    }
    if let Some(v) = SYSTEM_DARK.get() {
        return v;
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
    SYSTEM_DARK.set(Some(light == 0));
    light == 0
}

// The core uses 0xRRGGBB. GDI COLORREF stores red in the low byte.
fn native(p: Palette) -> Palette {
    let bgr = |rgb: u32| rgb.swap_bytes() >> 8;
    Palette {
        canvas: bgr(p.canvas),
        paper: bgr(p.paper),
        ink: bgr(p.ink),
        muted: bgr(p.muted),
        edge: bgr(p.edge),
        accent: bgr(p.accent),
        on_accent: bgr(p.on_accent),
        soft: bgr(p.soft),
        detail: bgr(p.detail),
    }
}

#[derive(Clone, Copy)]
pub struct Theme {
    mode: usize,
    skin: usize,
    palettes: [Palette; 2],
}
impl Theme {
    pub fn new(o: &Options) -> Self {
        Self {
            mode: o.theme,
            skin: o.skin,
            palettes: [native(palette(o, false)), native(palette(o, true))],
        }
    }
    pub fn resolve(self, dpi: i32, contrast: bool) -> Style {
        if contrast {
            let sys = |id| unsafe { GetSysColor(id) };
            let paper = sys(COLOR_WINDOW);
            let ink = sys(COLOR_WINDOWTEXT);
            return Style {
                colors: Palette {
                    canvas: paper,
                    paper,
                    ink,
                    muted: ink,
                    edge: ink,
                    accent: sys(COLOR_HIGHLIGHT),
                    on_accent: sys(COLOR_HIGHLIGHTTEXT),
                    soft: paper,
                    detail: ink,
                },
                motif: None,
                highlight: Highlight::Block,
                radius: 0,
                dpi,
            };
        }
        let spec = skin(self.skin);
        Style {
            colors: self.palettes[usize::from(dark(self.mode))],
            motif: Some(spec.motif),
            highlight: spec.highlight,
            radius: scale(i32::from(spec.radius), dpi),
            dpi,
        }
    }
}

pub struct Style {
    pub colors: Palette,
    motif: Option<Motif>,
    highlight: Highlight,
    radius: i32,
    dpi: i32,
}
impl Style {
    /// A margin ornament, drawn in a 24-unit square with stock GDI objects.
    /// It never changes layout or competes with a clipped code for space.
    pub fn mark(&self, dc: HDC, r: Bounds) {
        let Some(motif) = self.motif else { return };
        let size = (r.right - r.left).min(r.bottom - r.top);
        if size < 10 {
            return;
        }
        let left = r.left + (r.right - r.left - size) / 2;
        let top = r.top + (r.bottom - r.top - size) / 2;
        let unit = |v| (v * size + 12) / 24;
        let dot = |x, y, rx, ry| unsafe {
            Ellipse(
                dc,
                left + unit(x - rx),
                top + unit(y - ry),
                left + unit(x + rx),
                top + unit(y + ry),
            );
        };
        let shape = |points: &[(i32, i32)]| {
            let mut path = [POINT::default(); 16];
            for (p, (x, y)) in path.iter_mut().zip(points) {
                p.x = left + unit(*x);
                p.y = top + unit(*y);
            }
            unsafe {
                Polygon(dc, path.as_ptr(), points.len().min(path.len()) as i32);
            }
        };
        let c = &self.colors;
        unsafe {
            let b = SelectObject(dc, GetStockObject(DC_BRUSH));
            let p = SelectObject(dc, GetStockObject(NULL_PEN));
            SetDCBrushColor(dc, c.detail);
            match motif {
                Motif::Ink => {
                    dot(10, 14, 8, 8);
                    dot(20, 5, 3, 3);
                    SetDCBrushColor(dc, c.canvas);
                    dot(7, 11, 2, 2);
                }
                Motif::Bamboo => {
                    shape(&[(6, 23), (10, 2), (13, 1), (9, 23)]);
                    shape(&[(10, 12), (16, 5), (23, 4), (19, 10)]);
                    shape(&[(10, 13), (18, 15), (21, 22), (14, 19)]);
                    shape(&[(9, 14), (2, 10), (1, 4), (7, 8)]);
                }
                Motif::Waves => {
                    for y in [5, 13] {
                        shape(&[
                            (0, y + 4),
                            (6, y),
                            (10, y),
                            (16, y + 4),
                            (23, y + 1),
                            (20, y + 6),
                            (15, y + 8),
                            (8, y + 4),
                            (0, y + 8),
                        ]);
                    }
                }
                Motif::Plum => {
                    for (x, y) in [(12, 6), (19, 11), (16, 18), (8, 18), (5, 11)] {
                        dot(x, y, 5, 5);
                    }
                    SetDCBrushColor(dc, c.canvas);
                    dot(12, 13, 3, 3);
                }
                Motif::Lantern => {
                    dot(12, 10, 10, 8);
                    shape(&[(7, 0), (17, 0), (17, 3), (7, 3)]);
                    shape(&[
                        (7, 17),
                        (17, 17),
                        (17, 20),
                        (14, 20),
                        (14, 24),
                        (10, 24),
                        (10, 20),
                        (7, 20),
                    ]);
                    SetDCBrushColor(dc, c.canvas);
                    dot(8, 10, 2, 5);
                }
                Motif::Moon => {
                    dot(11, 12, 10, 10);
                    SetDCBrushColor(dc, c.canvas);
                    dot(16, 8, 9, 9);
                    SetDCBrushColor(dc, c.detail);
                    shape(&[
                        (17, 3),
                        (20, 7),
                        (23, 8),
                        (19, 10),
                        (17, 14),
                        (15, 10),
                        (11, 8),
                        (15, 7),
                    ]);
                }
                Motif::Mountain => {
                    dot(18, 5, 4, 4);
                    SetDCBrushColor(dc, c.accent);
                    shape(&[(0, 21), (9, 4), (14, 14), (17, 10), (24, 21)]);
                }
                Motif::Cloud => {
                    dot(6, 14, 6, 5);
                    dot(12, 10, 7, 7);
                    dot(18, 14, 6, 5);
                    SetDCBrushColor(dc, c.canvas);
                    dot(11, 11, 4, 3);
                    shape(&[(4, 13), (11, 11), (12, 15), (4, 15)]);
                }
                Motif::Seal => {
                    shape(&[(1, 1), (23, 1), (23, 23), (1, 23)]);
                    SetDCBrushColor(dc, c.canvas);
                    shape(&[
                        (5, 5),
                        (12, 5),
                        (12, 8),
                        (8, 8),
                        (8, 12),
                        (12, 12),
                        (12, 19),
                        (9, 19),
                        (9, 15),
                        (5, 15),
                    ]);
                    shape(&[(15, 5), (19, 5), (19, 19), (15, 19)]);
                }
                Motif::Weave => {
                    shape(&[(0, 12), (12, 0), (24, 12), (12, 24)]);
                    SetDCBrushColor(dc, c.canvas);
                    shape(&[(5, 12), (12, 5), (19, 12), (12, 19)]);
                    SetDCBrushColor(dc, c.accent);
                    shape(&[(9, 12), (12, 9), (15, 12), (12, 15)]);
                }
                Motif::Lotus => {
                    shape(&[(12, 1), (16, 9), (12, 19), (8, 9)]);
                    shape(&[(0, 8), (7, 13), (11, 22), (4, 19)]);
                    shape(&[(24, 8), (17, 13), (13, 22), (20, 19)]);
                }
                Motif::Snow => {
                    for (x, y, dx, dy) in [(0, 10, 2, 0), (9, 6, 1, -1), (9, -6, 1, 1)] {
                        shape(&[
                            (12 - x - dx, 12 - y - dy),
                            (12 - x + dx, 12 - y + dy),
                            (12 + x + dx, 12 + y + dy),
                            (12 + x - dx, 12 + y - dy),
                        ]);
                        dot(12 + x, 12 + y, 2, 2);
                        dot(12 - x, 12 - y, 2, 2);
                    }
                }
                Motif::Ginkgo => {
                    shape(&[
                        (0, 10),
                        (3, 5),
                        (9, 2),
                        (12, 9),
                        (14, 2),
                        (20, 5),
                        (24, 10),
                        (14, 16),
                        (14, 20),
                        (17, 23),
                        (13, 23),
                        (11, 16),
                    ]);
                }
            }
            SelectObject(dc, p);
            SelectObject(dc, b);
        }
    }

    pub fn hover(&self, dc: HDC, r: Bounds) {
        let c = &self.colors;
        if self.motif.is_none() {
            outline(dc, r, c.ink, c.paper, 0, scale(1, self.dpi));
        } else {
            fill(dc, r, c.soft, self.radius);
        }
    }
    /// Paint a selected cell. The returned foreground is used for its
    /// word, sequence number and hint, including user accent overrides.
    pub fn select(&self, dc: HDC, r: Bounds) -> u32 {
        let c = &self.colors;
        let h = r.bottom - r.top;
        let s = |v| scale(v, self.dpi);
        match self.highlight {
            Highlight::Block | Highlight::Pill => {
                let radius = if self.highlight == Highlight::Pill {
                    h / 2
                } else {
                    self.radius
                };
                fill(dc, r, c.accent, radius);
                c.on_accent
            }
            Highlight::Outline => {
                outline(dc, r, c.accent, c.soft, self.radius, s(1));
                c.ink
            }
            Highlight::Rail => {
                fill(dc, r, c.soft, self.radius);
                let inset = (h / 6).min(s(5));
                fill(
                    dc,
                    rect(r.left, r.top + inset, r.left + s(3), r.bottom - inset),
                    c.accent,
                    s(1),
                );
                c.ink
            }
            Highlight::Underline => {
                fill(dc, r, c.soft, self.radius);
                fill(
                    dc,
                    rect(r.left + s(4), r.bottom - s(2), r.right - s(4), r.bottom),
                    c.accent,
                    s(1),
                );
                c.ink
            }
            Highlight::Seal => {
                // A narrow ink border and a paper keyline recall a seal.
                let line = s(1);
                outline(dc, r, c.accent, c.paper, self.radius, line);
                fill(
                    dc,
                    inset(r, 2 * line),
                    c.accent,
                    (self.radius - 2 * line).max(0),
                );
                c.on_accent
            }
        }
    }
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
            // A preceding popup may have been destroyed while Windows
            // changed theme, leaving no window to receive its broadcast.
            reset_theme();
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
        if matches!(msg, WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE) {
            reset_theme();
            InvalidateRect(w, null(), 0);
        }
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
pub struct Font(HFONT);
impl Drop for Font {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.0);
        }
    }
}
// The input engine stores UTF-8 strings. Most runs fit on the stack,
// avoiding one heap allocation per label during both layout and paint.
fn with_utf16<T>(s: &str, f: impl FnOnce(&[u16]) -> T) -> T {
    let mut buf = [0u16; 96];
    if s.len() > buf.len() {
        let w = wide(s);
        return f(&w[..w.len() - 1]);
    }
    let mut len = 0;
    for unit in s.encode_utf16() {
        buf[len] = unit;
        len += 1;
    }
    f(&buf[..len])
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
        if s.is_empty() {
            return SIZE::default();
        }
        with_utf16(s, |w| unsafe {
            let old = SelectObject(dc, self.0);
            let mut value = SIZE::default();
            GetTextExtentPoint32W(dc, w.as_ptr(), w.len() as i32, &mut value);
            SelectObject(dc, old);
            value
        })
    }
    pub fn draw(&self, dc: HDC, s: &str, mut area: Bounds, color: u32, flags: u32) {
        if area.right <= area.left || area.bottom <= area.top || s.is_empty() {
            return;
        }
        with_utf16(s, |w| unsafe {
            let old = SelectObject(dc, self.0);
            SetTextColor(dc, color);
            DrawTextW(
                dc,
                w.as_ptr(),
                w.len() as i32,
                &mut area,
                flags | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
            );
            SelectObject(dc, old);
        });
    }
}
pub fn inset(r: Bounds, n: i32) -> Bounds {
    rect(r.left + n, r.top + n, r.right - n, r.bottom - n)
}
fn outline(dc: HDC, r: Bounds, edge: u32, base: u32, radius: i32, line: i32) {
    fill(dc, r, edge, radius);
    fill(dc, inset(r, line), base, (radius - line).max(0));
}
pub fn fill(dc: HDC, r: Bounds, color: u32, radius: i32) {
    if r.right <= r.left || r.bottom <= r.top {
        return;
    }
    unsafe {
        let brush = GetStockObject(DC_BRUSH);
        SetDCBrushColor(dc, color);
        if radius <= 0 {
            FillRect(dc, &r, brush);
        } else {
            let b = SelectObject(dc, brush);
            let p = SelectObject(dc, GetStockObject(NULL_PEN));
            // A null pen leaves the final column and row unpainted.
            // Match FillRect's exclusive edges for concentric seal outlines.
            RoundRect(
                dc,
                r.left,
                r.top,
                r.right + 1,
                r.bottom + 1,
                2 * radius,
                2 * radius,
            );
            SelectObject(dc, p);
            SelectObject(dc, b);
        }
    }
}

// WM_PRINTCLIENT receives a DC owned by the caller. Preserve its text,
// background and stock brush colors even though our own back buffer is reused.
pub fn print(dc: HDC, draw: impl FnOnce(HDC)) {
    if dc.is_null() {
        return;
    }
    unsafe {
        let saved = SaveDC(dc);
        draw(dc);
        if saved != 0 {
            RestoreDC(dc, saved);
        }
    }
}

struct Bitmap {
    dc: HDC,
    bmp: HBITMAP,
    before: HGDIOBJ,
    width: i32,
    height: i32,
}
impl Bitmap {
    fn new(dc: HDC, cx: i32, cy: i32) -> Option<Self> {
        // Round up to accommodate small changes when the next key changes
        // the word lengths. Do not multiply the two historic peak dimensions.
        let width = (cx + 63) & !63;
        let height = (cy + 31) & !31;
        unsafe {
            let mem = CreateCompatibleDC(dc);
            if mem.is_null() {
                return None;
            }
            let bmp = CreateCompatibleBitmap(dc, width, height);
            let before = if bmp.is_null() {
                null_mut()
            } else {
                SelectObject(mem, bmp)
            };
            if before.is_null() {
                if !bmp.is_null() {
                    DeleteObject(bmp);
                }
                DeleteDC(mem);
                return None;
            }
            Some(Self {
                dc: mem,
                bmp,
                before,
                width,
                height,
            })
        }
    }
}
impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.before);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}
struct PaintSession(HWND, PAINTSTRUCT);
impl Drop for PaintSession {
    fn drop(&mut self) {
        unsafe {
            EndPaint(self.0, &self.1);
        }
    }
}
#[derive(Default)]
pub struct BackBuffer(Cell<Option<Bitmap>>);
impl BackBuffer {
    pub fn clear(&self) {
        self.0.take();
    }
    pub fn paint(&self, w: HWND, cx: i32, cy: i32, draw: impl FnOnce(HDC)) {
        let mut paint = PaintSession(w, PAINTSTRUCT::default());
        let dc = unsafe { BeginPaint(w, &mut paint.1) };
        if dc.is_null() || cx <= 0 || cy <= 0 {
            return;
        }
        // Taking ownership avoids holding a RefCell borrow across callbacks.
        let buffer = self
            .0
            .take()
            .filter(|b| b.width >= cx && b.height >= cy)
            .or_else(|| Bitmap::new(dc, cx, cy));
        if let Some(buffer) = buffer {
            draw(buffer.dc);
            unsafe {
                BitBlt(dc, 0, 0, cx, cy, buffer.dc, 0, 0, SRCCOPY);
            }
            self.0.set(Some(buffer));
        } else {
            draw(dc);
        }
    }
}
