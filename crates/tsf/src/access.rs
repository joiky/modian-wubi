//! Read-only UI Automation snapshots. Invoking an item posts its position and
//! generation to the owning popup. A stale provider cannot select a new word.
#![allow(non_upper_case_globals)]
use super::*;
use crate::{
    frame::{Frame, Item},
    panel::ACTION,
    surface::{Bounds, inside},
};
use std::sync::Arc;
use windows::Win32::{
    System::{
        Ole::*,
        Variant::{VARIANT, VT_I4, VT_UNKNOWN},
    },
    UI::Accessibility::*,
};
use windows_sys::Win32::{System::Threading::GetCurrentProcessId, UI::WindowsAndMessaging::*};
pub const ROOT: i32 = UiaRootObjectId;
struct Snapshot {
    window: usize,
    generation: usize,
    bounds: Bounds,
    selected: usize,
    items: Vec<Item>,
}
impl Snapshot {
    fn new(w: *mut c_void, f: &Frame) -> Arc<Self> {
        let mut bounds = Bounds::default();
        unsafe {
            GetWindowRect(w, &mut bounds);
        }
        let mut items = f.items.clone();
        for i in &mut items {
            i.area.left += bounds.left;
            i.area.right += bounds.left;
            i.area.top += bounds.top;
            i.area.bottom += bounds.top;
        }
        Arc::new(Self {
            window: w as usize,
            generation: f.generation,
            bounds,
            items,
            selected: f.selected,
        })
    }
    fn element(self: &Arc<Self>, index: Option<usize>) -> IRawElementProviderSimple {
        Node {
            _life: Lifetime::new(),
            snapshot: self.clone(),
            index,
        }
        .into()
    }
}
#[implement(
    IRawElementProviderSimple,
    IRawElementProviderFragment,
    IRawElementProviderFragmentRoot,
    ISelectionProvider,
    ISelectionItemProvider,
    IInvokeProvider
)]
struct Node {
    _life: Lifetime,
    snapshot: Arc<Snapshot>,
    index: Option<usize>,
}
impl Node {
    fn item(&self) -> Option<&Item> {
        self.index.and_then(|n| self.snapshot.items.get(n))
    }
    fn selected(&self) -> bool {
        self.index == Some(self.snapshot.selected)
    }
    fn post(&self, invoke: bool) -> Result<()> {
        let Some(i) = self.index else {
            return Err(E_INVALIDARG.into());
        };
        let w = self.snapshot.window as *mut c_void;
        let mut pid = 0;
        unsafe {
            if GetWindowThreadProcessId(w, &mut pid) == 0
                || pid != GetCurrentProcessId()
                || PostMessageW(
                    w,
                    ACTION,
                    self.snapshot.generation,
                    (2 * i + usize::from(invoke)) as isize,
                ) == 0
            {
                return Err(HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32).into());
            }
        }
        Ok(())
    }
    fn fragment(&self, i: Option<usize>) -> Result<IRawElementProviderFragment> {
        if i.is_some_and(|n| n >= self.snapshot.items.len()) {
            return Err(Error::empty());
        }
        self.snapshot.element(i).cast()
    }
}
impl IRawElementProviderSimple_Impl for Node_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }
    fn GetPatternProvider(&self, id: UIA_PATTERN_ID) -> Result<IUnknown> {
        let ptr = match (self.index, id) {
            (None, UIA_SelectionPatternId) => self.to_interface::<ISelectionProvider>().into_raw(),
            (Some(_), UIA_SelectionItemPatternId) => {
                self.to_interface::<ISelectionItemProvider>().into_raw()
            }
            (Some(_), UIA_InvokePatternId) => self.to_interface::<IInvokeProvider>().into_raw(),
            _ => return Err(Error::empty()),
        };
        Ok(unsafe { IUnknown::from_raw(ptr) })
    }
    fn GetPropertyValue(&self, id: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let item = self.item();
        Ok(match id {
            UIA_ControlTypePropertyId => VARIANT::from(if item.is_none() {
                UIA_ListControlTypeId.0
            } else {
                UIA_ListItemControlTypeId.0
            }),
            UIA_IsControlElementPropertyId
            | UIA_IsContentElementPropertyId
            | UIA_IsEnabledPropertyId => VARIANT::from(true),
            UIA_SelectionItemIsSelectedPropertyId => VARIANT::from(self.selected()),
            UIA_NamePropertyId => VARIANT::from(item.map_or("墨点五笔候选", |i| i.word.as_str())),
            UIA_AutomationIdPropertyId if item.is_none() => VARIANT::from("IME_Candidate_Window"),
            UIA_HelpTextPropertyId => VARIANT::from(item.map_or("", |i| i.hint.as_str())),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        if self.index.is_some() {
            return Err(Error::empty());
        }
        unsafe { UiaHostProviderFromHwnd(HWND(self.snapshot.window as _)) }
    }
}
impl IRawElementProviderFragment_Impl for Node_Impl {
    fn Navigate(&self, d: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let next = match (self.index, d) {
            (None, NavigateDirection_FirstChild) => Some(0),
            (None, NavigateDirection_LastChild) => {
                Some(self.snapshot.items.len().saturating_sub(1))
            }
            (Some(_), NavigateDirection_Parent) => None,
            (Some(n), NavigateDirection_NextSibling) => Some(n + 1),
            (Some(n), NavigateDirection_PreviousSibling) if n > 0 => Some(n - 1),
            _ => return Err(Error::empty()),
        };
        self.fragment(next)
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        let Some(item) = self.item() else {
            return Ok(null_mut());
        };
        unsafe {
            let a = SafeArrayCreateVector(VT_I4, 0, 2);
            if a.is_null() {
                return Err(E_OUTOFMEMORY.into());
            }
            for (offset, x) in [UiaAppendRuntimeId as i32, item.index as i32 + 1]
                .into_iter()
                .enumerate()
            {
                if let Err(e) = SafeArrayPutElement(a, &(offset as i32), (&x as *const i32).cast())
                {
                    let _ = SafeArrayDestroy(a);
                    return Err(e);
                }
            }
            Ok(a)
        }
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let r = self.item().map_or(self.snapshot.bounds, |item| item.area);
        Ok(UiaRect {
            left: r.left as f64,
            top: r.top as f64,
            width: (r.right - r.left) as f64,
            height: (r.bottom - r.top) as f64,
        })
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(null_mut())
    }
    fn SetFocus(&self) -> Result<()> {
        if self.index.is_some() {
            self.post(false)
        } else {
            Ok(())
        }
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        self.snapshot.element(None).cast()
    }
}
impl IRawElementProviderFragmentRoot_Impl for Node_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        self.fragment(
            self.snapshot
                .items
                .iter()
                .position(|item| inside(item.area, x as i32, y as i32)),
        )
    }
    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        self.fragment(Some(self.snapshot.selected))
    }
}
impl ISelectionProvider_Impl for Node_Impl {
    fn GetSelection(&self) -> Result<*mut SAFEARRAY> {
        let valid = self.snapshot.selected < self.snapshot.items.len();
        unsafe {
            let a = SafeArrayCreateVector(VT_UNKNOWN, 0, u32::from(valid));
            if a.is_null() {
                return Err(E_OUTOFMEMORY.into());
            }
            if valid {
                let child = self.snapshot.element(Some(self.snapshot.selected));
                if let Err(e) = SafeArrayPutElement(a, &0, child.as_raw()) {
                    let _ = SafeArrayDestroy(a);
                    return Err(e);
                }
            }
            Ok(a)
        }
    }
    fn CanSelectMultiple(&self) -> Result<BOOL> {
        Ok(BOOL(0))
    }
    fn IsSelectionRequired(&self) -> Result<BOOL> {
        Ok(BOOL(1))
    }
}
impl ISelectionItemProvider_Impl for Node_Impl {
    fn Select(&self) -> Result<()> {
        self.post(false)
    }
    fn AddToSelection(&self) -> Result<()> {
        self.post(false)
    }
    fn RemoveFromSelection(&self) -> Result<()> {
        Err(HRESULT(UIA_E_INVALIDOPERATION as i32).into())
    }
    fn IsSelected(&self) -> Result<BOOL> {
        Ok(BOOL::from(self.selected()))
    }
    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
        Ok(self.snapshot.element(None))
    }
}
impl IInvokeProvider_Impl for Node_Impl {
    fn Invoke(&self) -> Result<()> {
        self.post(true)
    }
}
pub fn provider(w: *mut c_void, f: &Frame, wp: usize, lp: isize) -> isize {
    let root = Snapshot::new(w, f).element(None);
    unsafe { UiaReturnRawElementProvider(HWND(w), WPARAM(wp), LPARAM(lp), &root).0 }
}
pub fn disconnect(w: *mut c_void) {
    unsafe {
        UiaReturnRawElementProvider(HWND(w), WPARAM(0), LPARAM(0), None);
    }
}
pub fn notify(w: *mut c_void, f: &Frame, opening: bool, closing: bool) {
    unsafe {
        if !UiaClientsAreListening().as_bool() {
            return;
        }
        let snap = Snapshot::new(w, f);
        if opening || closing {
            let _ = UiaRaiseAutomationEvent(
                &snap.element(None),
                if opening {
                    UIA_MenuOpenedEventId
                } else {
                    UIA_MenuClosedEventId
                },
            );
        }
        if !closing && snap.selected < snap.items.len() {
            let _ = UiaRaiseAutomationEvent(
                &snap.element(Some(snap.selected)),
                UIA_SelectionItem_ElementSelectedEventId,
            );
        }
    }
}
