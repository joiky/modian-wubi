//! TSF text-store operations. Only enter these mutating functions from
//! DoEditSession on the owning STA. Do not keep a RefCell borrow across COM.
use super::*;
use std::mem::ManuallyDrop;
use windows::Win32::Graphics::Gdi::MapWindowPoints;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::{Input::KeyboardAndMouse::GetFocus, WindowsAndMessaging::*};

pub fn compartment_value(c: &ITfCompartment) -> Option<i32> {
    let v = unsafe { c.GetValue() }.ok()?;
    i32::try_from(&v).ok()
}
pub fn set_value(c: &ITfCompartment, id: u32, n: i32) {
    let _ = unsafe { c.SetValue(id, &VARIANT::from(n)) };
}
fn flag(m: &ITfCompartmentMgr, id: &GUID) -> bool {
    unsafe { m.GetCompartment(id) }
        .ok()
        .as_ref()
        .and_then(compartment_value)
        .unwrap_or(0)
        != 0
}
fn password(hwnd: HWND) -> bool {
    if hwnd.is_invalid() {
        return false;
    }
    let mut class = [0u16; 64];
    unsafe {
        if GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & 0x20 == 0 {
            return false;
        }
        let len = GetClassNameW(hwnd, &mut class);
        let name = String::from_utf16_lossy(&class[..len.max(0) as usize]).to_ascii_lowercase();
        name == "edit" || name.starts_with("richedit")
    }
}
pub fn accepts(ctx: &ITfContext) -> bool {
    unsafe {
        if password(GetFocus())
            || ctx.cast::<ITfCompartmentMgr>().is_ok_and(|manager| {
                flag(&manager, &GUID_COMPARTMENT_KEYBOARD_DISABLED)
                    || flag(&manager, &GUID_COMPARTMENT_EMPTYCONTEXT)
            })
        {
            return false;
        }
        if ctx
            .GetStatus()
            .is_ok_and(|s| s.dwDynamicFlags & TS_SD_READONLY != 0)
        {
            return false;
        }
        !ctx.GetActiveView()
            .and_then(|v| v.GetWnd())
            .is_ok_and(password)
    }
}
fn selection(ctx: &ITfContext, ec: u32) -> Option<ITfRange> {
    selection_with_style(ctx, ec).map(|(range, _)| range)
}
fn selection_with_style(ctx: &ITfContext, ec: u32) -> Option<(ITfRange, TF_SELECTIONSTYLE)> {
    let mut sel = [TF_SELECTION::default()];
    let mut n = 0;
    let hr = unsafe { ctx.GetSelection(ec, TF_DEFAULT_SELECTION, &mut sel, &mut n) };
    // The successful out parameter owns a reference. The generated binding
    // models it as ManuallyDrop so it has to be transferred exactly once.
    let range = unsafe { ManuallyDrop::take(&mut sel[0].range) };
    if n == 1 && hr.is_ok() {
        range.map(|r| (r, sel[0].style))
    } else {
        None
    }
}
fn sensitive(ctx: &ITfContext, ec: u32, range: &ITfRange) -> bool {
    unsafe {
        let Ok(prop) = ctx.GetAppProperty(&GUID_PROP_INPUTSCOPE) else {
            return false;
        };
        let Ok(value) = prop.GetValue(ec, range) else {
            return false;
        };
        let Ok(scope) = IUnknown::try_from(&value).and_then(|v| v.cast::<ITfInputScope>()) else {
            return false;
        };
        let mut items = null_mut();
        let mut count = 0;
        let hr = scope.GetInputScopes(&mut items, &mut count);
        if items.is_null() {
            return false;
        }
        let block = hr.is_err()
            || count > 4096
            || std::slice::from_raw_parts(items, count as usize)
                .iter()
                .any(|s| {
                    matches!(
                        *s,
                        IS_PASSWORD | IS_NUMERIC_PASSWORD | IS_NUMERIC_PIN | IS_PRIVATE
                    )
                });
        CoTaskMemFree(Some(items.cast()));
        block
    }
}
// Read one UTF-16 unit outside the replacement under the edit lock.
// Never move the real selection or read a sensitive range.
pub fn adjacent_char(
    ctx: &ITfContext,
    ec: u32,
    selection: &ITfRange,
    side: TfAnchor,
) -> Result<Option<char>> {
    unsafe {
        let range = selection.Clone()?;
        range.Collapse(ec, side)?;
        let mut shifted = 0;
        if side == TF_ANCHOR_START {
            range.ShiftStart(ec, -1, &mut shifted, null())?;
        } else {
            range.ShiftEnd(ec, 1, &mut shifted, null())?;
        }
        if shifted == 0 || sensitive(ctx, ec, &range) {
            return Ok(None);
        }
        let mut buf = [0u16; 1];
        let mut count = 0;
        range.GetText(ec, 0, &mut buf, &mut count)?;
        if count != 1 {
            return Err(E_FAIL.into());
        }
        Ok(char::from_u32(u32::from(buf[0])))
    }
}
fn collapse(ctx: &ITfContext, ec: u32, r: &ITfRange) {
    if unsafe { r.Collapse(ec, TF_ANCHOR_END) }.is_ok() {
        set_selection(
            ctx,
            ec,
            r.clone(),
            TF_SELECTIONSTYLE {
                ase: TF_AE_NONE,
                fInterimChar: BOOL(0),
            },
        );
    }
}
fn set_selection(ctx: &ITfContext, ec: u32, range: ITfRange, style: TF_SELECTIONSTYLE) {
    let mut sel = [TF_SELECTION {
        range: ManuallyDrop::new(Some(range)),
        style,
    }];
    unsafe {
        let _ = ctx.SetSelection(ec, &sel);
        ManuallyDrop::drop(&mut sel[0].range);
    }
}
fn at_end(current: &ITfRange, target: &ITfRange, ec: u32) -> bool {
    unsafe {
        current.CompareStart(ec, target, TF_ANCHOR_END).ok() == Some(0)
            && current.CompareEnd(ec, target, TF_ANCHOR_END).ok() == Some(0)
    }
}
fn owned(range: &ITfRange, ec: u32, text: &[u16]) -> bool {
    if text.is_empty() || text.len() > 241 {
        return false;
    }
    let mut buf = [0u16; 244];
    let mut n = 0;
    unsafe { range.GetText(ec, 0, &mut buf[..text.len() + 1], &mut n) }.is_ok()
        && n as usize == text.len()
        && &buf[..text.len()] == text
}
#[derive(Clone)]
struct Composition {
    range: ITfComposition,
    text: Vec<u16>,
}
impl Composition {
    fn erase(&self, ec: u32) {
        unsafe {
            let Ok(r) = self.range.GetRange() else { return };
            // Some stores move the caret to the erased span even after a
            // click elsewhere. TSF ranges track shifts across the deletion.
            let restore = r.GetContext().ok().and_then(|ctx| {
                let (selection, style) = selection_with_style(&ctx, ec)?;
                (!at_end(&selection, &r, ec)).then_some((ctx, selection, style))
            });
            if owned(&r, ec, &self.text)
                && r.SetText(ec, 0, &[]).is_ok()
                && let Some((ctx, selection, style)) = restore
            {
                set_selection(&ctx, ec, selection, style);
            }
        }
    }
}
#[implement(ITfEditSession)]
struct Cancel {
    _life: Lifetime,
    old: Composition,
}
impl ITfEditSession_Impl for Cancel_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        guarded(|| {
            self.old.erase(ec);
            unsafe { self.old.range.EndComposition(ec) }
        })
    }
}
#[derive(Default)]
pub struct Preedit {
    active: RefCell<Option<Composition>>,
    // Hosts may reject inline composition. A selected range also remains
    // untouched until confirmation. Keep its position, never its contents.
    anchor: RefCell<Option<ITfRange>>,
    rejected: Cell<bool>,
}
impl Preedit {
    fn matches(&self, current: &ITfRange, ec: u32) -> bool {
        let anchor = self.anchor.borrow().clone();
        if let Some(r) = anchor {
            return unsafe {
                current.CompareStart(ec, &r, TF_ANCHOR_START).ok() == Some(0)
                    && current.CompareEnd(ec, &r, TF_ANCHOR_END).ok() == Some(0)
            };
        }
        let Some(active) = self.active.borrow().as_ref().map(|a| a.range.clone()) else {
            return true;
        };
        unsafe {
            let Ok(r) = active.GetRange() else {
                return false;
            };
            at_end(current, &r, ec)
        }
    }
    pub fn moved(&self, ctx: &ITfContext, ec: u32) -> bool {
        selection(ctx, ec).is_none_or(|r| !self.matches(&r, ec))
    }
    pub fn writable_selection(&self, ctx: &ITfContext, ec: u32) -> Option<ITfRange> {
        if !accepts(ctx) {
            return None;
        }
        selection(ctx, ec).filter(|r| self.matches(r, ec) && !sensitive(ctx, ec, r))
    }
    pub fn abandon(&self, context: Option<&ITfContext>, id: u32) {
        self.rejected.set(false);
        self.anchor.take();
        let old = self.active.take();
        if let (Some(ctx), Some(old)) = (context, old) {
            let cancel: ITfEditSession = Cancel {
                _life: Lifetime::new(),
                old,
            }
            .into();
            let _ = unsafe {
                ctx.RequestEditSession(id, &cancel, TF_ES_ASYNCDONTCARE | TF_ES_READWRITE)
            };
        }
    }
    pub fn terminated(&self, ec: u32, c: &ITfComposition) -> bool {
        if !self
            .active
            .borrow()
            .as_ref()
            .is_some_and(|a| a.range.as_raw() == c.as_raw())
        {
            return false;
        }
        self.rejected.set(false);
        let prev = self.active.take();
        if let Some(prev) = prev {
            prev.erase(ec)
        }
        true
    }
    pub fn render(
        &self,
        ctx: &ITfContext,
        ec: u32,
        commit: &str,
        engine: &Engine,
        current: impl Fn() -> bool,
    ) -> Result<()> {
        self.render_inline(ctx, ec, commit, engine.inline_text(), &current)?;
        if current() {
            if !engine.composing() || self.active.borrow().is_some() {
                self.anchor.take();
            } else if !commit.is_empty() || self.anchor.borrow().is_none() {
                let anchor = selection(ctx, ec).ok_or(TF_E_DISCONNECTED)?;
                if current() {
                    self.anchor.replace(Some(anchor));
                }
            }
        }
        Ok(())
    }
    fn render_inline(
        &self,
        ctx: &ITfContext,
        ec: u32,
        commit: &str,
        code: &str,
        current: impl Fn() -> bool,
    ) -> Result<()> {
        let next: Vec<u16> = code.encode_utf16().collect();
        let value: Vec<u16> = commit.encode_utf16().collect();
        let active = self.active.borrow().clone();
        unsafe {
            if let Some(a) = active {
                if commit.is_empty() && next == a.text {
                    return Ok(());
                }
                let r = a.range.GetRange()?;
                if !owned(&r, ec, &a.text) {
                    if current() {
                        self.active.take();
                        let _ = a.range.EndComposition(ec);
                    }
                    return Err(TF_E_DISCONNECTED.into());
                }
                if !current() {
                    return Ok(());
                }
                r.SetText(ec, 0, if commit.is_empty() { &next } else { &value })?;
                if !current() {
                    return Ok(());
                }
                if commit.is_empty() && !next.is_empty() {
                    self.active.replace(Some(Composition {
                        range: a.range,
                        text: next,
                    }));
                    collapse(ctx, ec, &r);
                    return Ok(());
                }
                self.active.take();
                collapse(ctx, ec, &r);
                let _ = a.range.EndComposition(ec);
            } else if !commit.is_empty() {
                let insert = ctx.cast::<ITfInsertAtSelection>()?;
                let written =
                    insert.InsertTextAtSelection(ec, INSERT_TEXT_AT_SELECTION_FLAGS(0), &value)?;
                if current() {
                    collapse(ctx, ec, &written)
                }
            }
            if next.is_empty() || !commit.is_empty() {
                self.rejected.set(false)
            }
            if next.is_empty() || self.rejected.get() || !current() {
                return Ok(());
            }
            let Some(r) = selection(ctx, ec) else {
                return Ok(());
            };
            if !r.IsEmpty(ec).is_ok_and(|v| v.as_bool()) {
                return Ok(());
            }
            let Ok(mgr) = ctx.cast::<ITfContextComposition>() else {
                return Ok(());
            };
            let Ok(comp) = mgr.StartComposition(ec, &r, &relay()) else {
                self.rejected.set(true);
                return Ok(());
            };
            let Ok(range) = comp.GetRange() else {
                let _ = comp.EndComposition(ec);
                return Ok(());
            };
            if !current() || range.SetText(ec, 0, &next).is_err() {
                let _ = comp.EndComposition(ec);
                return Ok(());
            }
            if !current() {
                let old = Composition {
                    range: comp,
                    text: next,
                };
                old.erase(ec);
                let _ = old.range.EndComposition(ec);
                return Ok(());
            }
            self.active.replace(Some(Composition {
                range: comp,
                text: next,
            }));
            collapse(ctx, ec, &range)
        }
        Ok(())
    }
}
pub fn caret(ctx: &ITfContext, ec: u32, force: bool) -> (HWND, RECT) {
    unsafe {
        let view = ctx.GetActiveView().ok();
        let owner = view
            .as_ref()
            .and_then(|v| v.GetWnd().ok())
            .filter(|w| !w.is_invalid())
            .unwrap_or_else(|| GetFocus());
        let mut rect = RECT::default();
        let mut clipped = BOOL(0);
        let text_rect = |rect: &mut RECT, clipped: &mut BOOL| {
            if let (Some(v), Some(r)) = (&view, selection(ctx, ec)) {
                return v.GetTextExt(ec, &r, rect, clipped).is_ok()
                    && rect.bottom > rect.top
                    && !clipped.as_bool();
            }
            false
        };
        if !force && text_rect(&mut rect, &mut clipped) {
            return (owner, rect);
        }
        let mut info = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if GetGUIThreadInfo(
            windows_sys::Win32::System::Threading::GetCurrentThreadId(),
            &mut info,
        )
        .is_ok()
            && !info.hwndCaret.is_invalid()
            && info.rcCaret.bottom > info.rcCaret.top
        {
            let r = info.rcCaret;
            let mut p = [
                POINT {
                    x: r.left,
                    y: r.top,
                },
                POINT {
                    x: r.right,
                    y: r.bottom,
                },
            ];
            MapWindowPoints(Some(info.hwndCaret), None, &mut p);
            return (
                owner,
                RECT {
                    left: p[0].x,
                    top: p[0].y,
                    right: p[1].x,
                    bottom: p[1].y,
                },
            );
        }
        if force && text_rect(&mut rect, &mut clipped) {
            return (owner, rect);
        }
        let mut bounds = view.and_then(|v| v.GetScreenExt().ok()).unwrap_or_default();
        if bounds.bottom <= bounds.top && !owner.is_invalid() {
            let _ = GetWindowRect(owner, &mut bounds);
        }
        let mut pos = POINT::default();
        if GetCursorPos(&mut pos).is_err()
            || pos.x < bounds.left
            || pos.x >= bounds.right
            || pos.y < bounds.top
            || pos.y >= bounds.bottom
        {
            pos.x = bounds.left + 12;
            pos.y = bounds.top + 12;
        }
        (
            owner,
            RECT {
                left: pos.x,
                top: pos.y,
                right: pos.x + 1,
                bottom: pos.y + 18,
            },
        )
    }
}

// Some TSF hosts keep the sink reference when declining StartComposition.
// Use an immutable module-lifetime relay rather than leaking each service.
// Targets are weak and belong to the owning apartment. Cancellation sessions
// retain only their own old composition and keep the DLL alive while queued.
thread_local! {static TARGETS:RefCell<Vec<Weak<service::State>>>=const {RefCell::new(Vec::new())};}
pub fn watch(target: &Rc<service::State>, enable: bool) {
    TARGETS.with(|list| {
        let mut list = list.borrow_mut();
        list.retain(|w| w.strong_count() != 0 && w.as_ptr() != Rc::as_ptr(target));
        if enable {
            list.push(Rc::downgrade(target))
        }
    })
}
fn relay() -> ITfCompositionSink {
    unsafe extern "system" fn query(
        this: *mut c_void,
        iid: *const GUID,
        out: *mut *mut c_void,
    ) -> HRESULT {
        if iid.is_null() || out.is_null() {
            return E_POINTER;
        }
        unsafe {
            *out = null_mut();
            if *iid != IUnknown::IID && *iid != ITfCompositionSink::IID {
                return E_NOINTERFACE;
            }
            *out = this;
        }
        S_OK
    }
    unsafe extern "system" fn add(_: *mut c_void) -> u32 {
        2
    }
    unsafe extern "system" fn release(_: *mut c_void) -> u32 {
        1
    }
    unsafe extern "system" fn terminated(_: *mut c_void, ec: u32, ptr: *mut c_void) -> HRESULT {
        guarded(|| {
            let c = unsafe { ITfComposition::from_raw_borrowed(&ptr) }.ok_or(E_POINTER)?;
            let targets = TARGETS.with(|v| v.borrow().clone());
            for w in targets {
                if let Some(s) = w.upgrade()
                    && s.preedit.terminated(ec, c)
                {
                    s.abandon(true);
                    break;
                }
            }
            Ok(())
        })
        .into()
    }
    static VTABLE: ITfCompositionSink_Vtbl = ITfCompositionSink_Vtbl {
        base__: windows::core::IUnknown_Vtbl {
            QueryInterface: query,
            AddRef: add,
            Release: release,
        },
        OnCompositionTerminated: terminated,
    };
    static THIS: &ITfCompositionSink_Vtbl = &VTABLE;
    // SAFETY: a single-vtable COM object with a permanent address. All
    // QueryInterface/AddRef/Release paths preserve the static lifetime.
    unsafe { ITfCompositionSink::from_raw(std::ptr::addr_of!(THIS).cast_mut().cast()) }
}
