//! TSF-owned candidate lists and the language-bar button. Retained COM
//! objects lose their document and command target immediately on dismissal.
use super::*;
use crate::{panel::Panel, service::State, status::Status};
use modian_core::Candidate;
use std::sync::Arc;
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, HICON, IMAGE_FLAGS, IMAGE_ICON, LoadImageW, SM_CXSMICON, SM_CYSMICON,
};
use windows::core::PCWSTR;

struct Target {
    state: Weak<State>,
    valid: Cell<bool>,
}
impl Target {
    fn new(state: &Weak<State>) -> Self {
        Self {
            state: state.clone(),
            valid: Cell::new(true),
        }
    }
    fn send(&self, c: Command) -> Result<()> {
        if !self.valid.get() {
            return Err(E_UNEXPECTED.into());
        }
        guarded(|| self.state.upgrade().ok_or(E_UNEXPECTED)?.command(c))
    }
}
struct Entries {
    target: Target,
    panel: Weak<Panel>,
    show: Cell<bool>,
    draw: bool,
    doc: RefCell<Option<ITfDocumentMgr>>,
    index: Cell<u32>,
    words: RefCell<Arc<Vec<Candidate>>>,
    flags: Cell<u32>,
    pages: RefCell<Vec<u32>>,
}
impl Entries {
    fn invalidate(&self) {
        self.target.valid.set(false);
        self.doc.take();
        self.words.take();
        self.pages.take();
        self.flags.set(0);
        self.index.set(0)
    }
    fn publish(&self, e: &Engine, doc: Option<ITfDocumentMgr>) {
        self.index.set(e.selected() as u32);
        // Keep pagination set by the hosting application when only the
        // selected index changes. Avoid making a second copy of every word.
        let words = e.candidate_snapshot();
        if Arc::ptr_eq(&self.words.borrow(), &words) {
            self.flags.set(TF_CLUIE_SELECTION | TF_CLUIE_CURRENTPAGE);
            return;
        }
        self.flags.set(
            TF_CLUIE_DOCUMENTMGR
                | TF_CLUIE_COUNT
                | TF_CLUIE_SELECTION
                | TF_CLUIE_STRING
                | TF_CLUIE_PAGEINDEX
                | TF_CLUIE_CURRENTPAGE,
        );
        self.words.replace(words);
        {
            let mut pages = self.pages.borrow_mut();
            pages.clear();
            pages.extend((0..e.list().len() as u32).step_by(e.options().page_size));
        }
        self.doc.replace(doc);
    }
    fn display(&self, show: bool) {
        self.show.set(self.draw && show);
        if self.target.valid.get()
            && let Some(p) = self.panel.upgrade()
        {
            p.display(self.show.get())
        }
    }
}
#[implement(ITfCandidateListUIElementBehavior)]
struct Candidates {
    _life: Lifetime,
    list: Rc<Entries>,
}
impl ITfUIElement_Impl for Candidates_Impl {
    fn GetDescription(&self) -> Result<BSTR> {
        Ok(BSTR::from("墨点五笔候选"))
    }
    fn GetGUID(&self) -> Result<GUID> {
        Ok(CANDIDATES)
    }
    fn IsShown(&self) -> Result<BOOL> {
        Ok(BOOL::from(
            self.list.target.valid.get()
                && self.list.show.get()
                && self.list.panel.upgrade().is_some_and(|p| p.visible()),
        ))
    }
    fn Show(&self, b: BOOL) -> Result<()> {
        guarded(|| {
            self.list.display(b.as_bool());
            Ok(())
        })
    }
}
impl ITfCandidateListUIElement_Impl for Candidates_Impl {
    fn GetUpdatedFlags(&self) -> Result<u32> {
        Ok(self.list.flags.get())
    }
    fn GetDocumentMgr(&self) -> Result<ITfDocumentMgr> {
        self.list
            .doc
            .borrow()
            .clone()
            .ok_or_else(|| E_UNEXPECTED.into())
    }
    fn GetCount(&self) -> Result<u32> {
        Ok(self.list.words.borrow().len() as u32)
    }
    fn GetSelection(&self) -> Result<u32> {
        Ok(self.list.index.get())
    }
    fn GetString(&self, i: u32) -> Result<BSTR> {
        self.list
            .words
            .borrow()
            .get(i as usize)
            .map(|item| BSTR::from(item.text.as_ref()))
            .ok_or_else(|| E_INVALIDARG.into())
    }
    fn GetPageIndex(&self, p: *mut u32, n: u32, total: *mut u32) -> Result<()> {
        if total.is_null() || p.is_null() && n != 0 {
            return Err(E_POINTER.into());
        }
        let v = self.list.pages.borrow();
        unsafe {
            *total = v.len() as u32;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(v.as_ptr(), p, v.len().min(n as usize))
            }
        }
        Ok(())
    }
    fn SetPageIndex(&self, p: *const u32, n: u32) -> Result<()> {
        let count = self.GetCount()?;
        if p.is_null() || n == 0 || n > count {
            return Err(E_INVALIDARG.into());
        }
        let v = unsafe { std::slice::from_raw_parts(p, n as usize) };
        if v[0] != 0
            || v.windows(2)
                .any(|pair| pair[0] >= pair[1] || pair[1] >= count)
        {
            return Err(E_INVALIDARG.into());
        }
        self.list.pages.replace(v.to_vec());
        Ok(())
    }
    fn GetCurrentPage(&self) -> Result<u32> {
        Ok(self
            .list
            .pages
            .borrow()
            .partition_point(|&p| p <= self.list.index.get())
            .saturating_sub(1) as u32)
    }
}
impl ITfCandidateListUIElementBehavior_Impl for Candidates_Impl {
    fn SetSelection(&self, i: u32) -> Result<()> {
        if i >= self.GetCount()? {
            return Err(E_INVALIDARG.into());
        }
        self.list.index.set(i);
        self.list
            .target
            .send(Command::Input(Key::Select(i as usize)))
    }
    fn Finalize(&self) -> Result<()> {
        self.list
            .target
            .send(Command::Input(Key::Choose(self.list.index.get() as usize)))
    }
    fn Abort(&self) -> Result<()> {
        self.list.target.send(Command::Input(Key::Escape))
    }
}

struct Mode {
    target: Target,
    chinese: Cell<bool>,
    visible: Cell<bool>,
    sink: RefCell<Option<ITfLangBarItemSink>>,
}
impl Mode {
    fn notify(&self, flags: u32) {
        let sink = self.sink.borrow().clone();
        if let Some(sink) = sink {
            let _ = unsafe { sink.OnUpdate(flags) };
        }
    }
}
#[implement(ITfLangBarItemButton, ITfSource)]
struct Button {
    _life: Lifetime,
    mode: Rc<Mode>,
}
impl ITfLangBarItem_Impl for Button_Impl {
    fn GetInfo(&self, out: *mut TF_LANGBARITEMINFO) -> Result<()> {
        if out.is_null() {
            return Err(E_POINTER.into());
        }
        let mut item = TF_LANGBARITEMINFO {
            clsidService: SERVICE,
            guidItem: GUID_LBI_INPUTMODE,
            // Ask for both TSF routes. The input indicator can dispatch a button
            // click or request a menu, depending on the shell and language bar.
            dwStyle: TF_LBI_STYLE_BTN_BUTTON | TF_LBI_STYLE_BTN_MENU | TF_LBI_STYLE_SHOWNINTRAY,
            ..Default::default()
        };
        for (d, u) in item.szDescription.iter_mut().zip(host::NAME.encode_utf16()) {
            *d = u
        }
        unsafe { *out = item };
        Ok(())
    }
    fn GetStatus(&self) -> Result<u32> {
        Ok(if self.mode.visible.get() {
            0
        } else {
            TF_LBI_STATUS_HIDDEN
        })
    }
    fn Show(&self, b: BOOL) -> Result<()> {
        if self.mode.visible.replace(b.as_bool()) != b.as_bool() {
            self.mode.notify(TF_LBI_STATUS)
        }
        Ok(())
    }
    fn GetTooltipString(&self) -> Result<BSTR> {
        Ok(BSTR::from(if self.mode.chinese.get() {
            "墨点五笔 · 中文　左键切换为英文，右键进入设置"
        } else {
            "墨点五笔 · 英文　左键切换为中文，右键进入设置"
        }))
    }
}
const ITEMS: [(u32, &str); 10] = [
    (1, "输入法设置…"),
    (12, "皮肤与外观…"),
    (13, "候选窗设置…"),
    (2, "个人词库…"),
    (3, "输入试打…"),
    (0, "切换中英文"),
    (4, "切换五笔与混输"),
    (5, "切换简繁"),
    (6, "切换全半角"),
    (7, "切换中英文标点"),
];
impl ITfLangBarItemButton_Impl for Button_Impl {
    fn OnClick(&self, click: TfLBIClick, _: &POINT, _: *const RECT) -> Result<()> {
        match click {
            TF_LBI_CLK_LEFT => self.mode.target.send(Command::Toggle),
            TF_LBI_CLK_RIGHT => self.mode.target.send(Command::Settings),
            _ => Ok(()),
        }
    }
    fn InitMenu(&self, m: Ref<ITfMenu>) -> Result<()> {
        if !self.mode.target.valid.get() {
            return Err(E_UNEXPECTED.into());
        }
        let menu = m.ok()?;
        for (id, s) in ITEMS {
            unsafe {
                menu.AddMenuItem(
                    0x140000 + id,
                    0,
                    Default::default(),
                    Default::default(),
                    &s.encode_utf16().collect::<Vec<_>>(),
                    null_mut(),
                )?
            }
        }
        Ok(())
    }
    fn OnMenuSelect(&self, id: u32) -> Result<()> {
        if !ITEMS.iter().any(|(k, _)| k + 0x140000 == id) {
            return Err(E_INVALIDARG.into());
        }
        self.mode
            .target
            .send(crate::from_menu(id).ok_or(E_INVALIDARG)?)
    }
    fn GetIcon(&self) -> Result<HICON> {
        let id = if self.mode.chinese.get() { 102 } else { 103 };
        unsafe {
            LoadImageW(
                Some(HINSTANCE(module())),
                PCWSTR(id as *const u16),
                IMAGE_ICON,
                GetSystemMetrics(SM_CXSMICON),
                GetSystemMetrics(SM_CYSMICON),
                IMAGE_FLAGS(0),
            )
            .map(|h| HICON(h.0))
        }
    }
    fn GetText(&self) -> Result<BSTR> {
        Ok(BSTR::from(if self.mode.chinese.get() {
            "中"
        } else {
            "A"
        }))
    }
}
impl ITfSource_Impl for Button_Impl {
    fn AdviseSink(&self, iid: *const GUID, p: Ref<IUnknown>) -> Result<u32> {
        if iid.is_null() || p.is_null() {
            return Err(E_POINTER.into());
        }
        let unsupported = HRESULT(0x80040202u32 as i32);
        if unsafe { *iid != ITfLangBarItemSink::IID } {
            return Err(unsupported.into());
        }
        let sink = p
            .ok()?
            .cast::<ITfLangBarItemSink>()
            .map_err(|_| Error::from_hresult(unsupported))?;
        if self.mode.sink.borrow().is_some() {
            return Err(HRESULT(0x80040201u32 as i32).into());
        }
        self.mode.sink.replace(Some(sink));
        Ok(1)
    }
    fn UnadviseSink(&self, cookie: u32) -> Result<()> {
        if cookie != 1 || self.mode.sink.take().is_none() {
            return Err(HRESULT(0x80040200u32 as i32).into());
        }
        Ok(())
    }
}

struct Language {
    manager: ITfLangBarItemMgr,
    button: ITfLangBarItem,
    mode: Rc<Mode>,
}
pub struct Ui {
    target: Weak<State>,
    panel: Rc<Panel>,
    status: Rc<Status>,
    mute: Cell<bool>,
    generation: Cell<u64>,
    lang: RefCell<Option<Language>>,
    manager: RefCell<Option<ITfUIElementMgr>>,
    list: RefCell<Option<Rc<Entries>>>,
    id: Cell<Option<u32>>,
}
impl Ui {
    pub fn new(s: Weak<State>) -> Self {
        Self {
            panel: Panel::new(s.clone()),
            status: Status::new(s.clone()),
            target: s,
            mute: Cell::default(),
            generation: Cell::default(),
            lang: RefCell::default(),
            manager: RefCell::default(),
            list: RefCell::default(),
            id: Cell::default(),
        }
    }
    pub fn attach(&self, tm: &ITfThreadMgr, mute: bool) {
        self.mute.set(mute);
        self.manager.replace(tm.cast().ok());
        if let Ok(manager) = tm.cast::<ITfLangBarItemMgr>() {
            let mode = Rc::new(Mode {
                target: Target::new(&self.target),
                chinese: Cell::new(true),
                visible: Cell::new(true),
                sink: RefCell::default(),
            });
            let btn: ITfLangBarItemButton = Button {
                _life: Lifetime::new(),
                mode: mode.clone(),
            }
            .into();
            if let Ok(button) = btn.cast::<ITfLangBarItem>()
                && unsafe { manager.AddItem(&button) }.is_ok()
            {
                self.lang.replace(Some(Language {
                    manager,
                    button,
                    mode,
                }));
            }
        }
    }
    pub fn set_mode(&self, zh: bool) {
        let mode = self.lang.borrow().as_ref().map(|v| v.mode.clone());
        if let Some(mode) = mode {
            mode.chinese.set(zh);
            mode.notify(TF_LBI_STATUS | TF_LBI_ICON | TF_LBI_TEXT | TF_LBI_TOOLTIP)
        }
    }
    pub fn status(&self, e: &Engine, chinese: bool, alert: bool) {
        if !self.mute.get() {
            self.status.show(e.options(), chinese, alert)
        }
    }
    pub fn visible(&self) -> bool {
        self.panel.visible()
    }
    pub fn relocate(&self, e: &Engine, owner: HWND, caret: RECT) {
        self.panel.relocate(e, owner, caret)
    }
    pub fn show(&self, e: &Engine, ctx: &ITfContext, owner: HWND, caret: RECT) -> Result<()> {
        if !e.composing() {
            self.hide();
            return Ok(());
        }
        let epoch = self.generation.get();
        let manager = self.manager.borrow().clone();
        if let Some(manager) = manager {
            let doc = unsafe { ctx.GetDocumentMgr() }.ok();
            if self.generation.get() != epoch {
                return Ok(());
            }
            let current = self.list.borrow().clone();
            if let Some(list) = current {
                list.publish(e, doc);
                if let Some(id) = self.id.get() {
                    let _ = unsafe { manager.UpdateUIElement(id) };
                }
            } else {
                let list = Rc::new(Entries {
                    target: Target::new(&self.target),
                    panel: Rc::downgrade(&self.panel),
                    show: Cell::new(false),
                    draw: !self.mute.get(),
                    doc: RefCell::default(),
                    index: Cell::default(),
                    words: RefCell::default(),
                    flags: Cell::default(),
                    pages: RefCell::default(),
                });
                list.publish(e, doc);
                let item: ITfCandidateListUIElementBehavior = Candidates {
                    _life: Lifetime::new(),
                    list: list.clone(),
                }
                .into();
                let ui = item.cast::<ITfUIElement>()?;
                let (mut requested, mut id) = (BOOL(1), u32::MAX);
                self.list.replace(Some(list.clone()));
                let hr = unsafe { manager.BeginUIElement(&ui, &mut requested, &mut id) };
                if !list.target.valid.get() {
                    if hr.is_ok() {
                        let _ = unsafe { manager.EndUIElement(id) };
                    }
                    return Ok(());
                }
                if hr.is_ok() {
                    self.id.set(Some(id));
                    list.show.set(requested.as_bool() && list.draw)
                } else {
                    self.list.take();
                    list.invalidate()
                }
            }
        }
        if self.generation.get() != epoch {
            return Ok(());
        }
        if !self.mute.get() && self.list.borrow().as_ref().is_none_or(|l| l.show.get()) {
            self.panel.update(e, owner, caret);
            if self.generation.get() == epoch {
                self.panel.display(true)
            }
        } else {
            self.panel.display(false)
        }
        Ok(())
    }
    pub fn hide(&self) {
        self.generation.set(self.generation.get().wrapping_add(1));
        let manager = self.manager.borrow().clone();
        let id = self.id.take();
        if let Some(list) = self.list.take() {
            list.invalidate()
        }
        self.panel.dismiss();
        if let (Some(id), Some(manager)) = (id, manager) {
            let _ = unsafe { manager.EndUIElement(id) };
        }
    }
    pub fn lose_focus(&self) {
        self.status.close();
        self.panel.close()
    }
    pub fn detach(&self) {
        self.hide();
        self.lose_focus();
        if let Some(lang) = self.lang.take() {
            lang.mode.target.valid.set(false);
            let _ = unsafe { lang.manager.RemoveItem(&lang.button) };
            lang.mode.sink.take();
        }
        self.manager.take();
    }
}
