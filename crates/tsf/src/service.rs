use super::*;
use crate::{edit::Preedit, keys::Keys, ui::Ui};
use host::store::ProfileStore;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

struct Subscription {
    source: ITfSource,
    cookie: u32,
}
impl Subscription {
    fn bind<T: Interface, S: Interface>(obj: &T, sink: &S) -> Result<Self> {
        let source = obj.cast::<ITfSource>()?;
        let cookie = unsafe { source.AdviseSink(&S::IID, &sink.cast::<IUnknown>()?) }?;
        Ok(Self { source, cookie })
    }
}
impl Drop for Subscription {
    fn drop(&mut self) {
        let _ = unsafe { self.source.UnadviseSink(self.cookie) };
    }
}
struct Session {
    keys: ITfKeystrokeMgr,
    funcs: Option<ITfSourceSingle>,
    open: Option<ITfCompartment>,
    conversion: Option<ITfCompartment>,
    edit: ITfTextEditSink,
    layout: ITfTextLayoutSink,
    _subscriptions: Vec<Subscription>,
}
#[derive(Default)]
struct Pending {
    queue: VecDeque<Command>,
    since: Option<Instant>,
    retry_after: Option<Instant>,
    ticket: u64,
    layout: Option<(u64, Instant)>,
}
impl Pending {
    fn clear(&mut self) {
        self.ticket = self.ticket.wrapping_add(1);
        self.queue.clear();
        self.since = None;
    }
    fn stalled(&self) -> bool {
        self.queue.len() >= 32
            || self
                .since
                .is_some_and(|t| t.elapsed() >= Duration::from_millis(1200))
    }
}
struct Busy<'a>(&'a Cell<bool>);
impl<'a> Busy<'a> {
    fn enter(b: &'a Cell<bool>) -> Option<Self> {
        if b.replace(true) { None } else { Some(Self(b)) }
    }
}
impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.set(false)
    }
}

pub struct State {
    this: Weak<State>,
    id: Cell<u32>,
    flags: Cell<u32>,
    active: Cell<bool>,
    key_focus: Cell<bool>,
    thread_focus: Cell<bool>,
    session: RefCell<Option<Session>>,
    context: RefCell<Option<ITfContext>>,
    sinks: RefCell<Vec<Subscription>>,
    // A COM callback can re-enter while we publish a list or move a window.
    // Keep its immutable view alive without cloning every candidate string.
    pub engine: RefCell<Rc<Engine>>,
    pub chinese: Cell<bool>,
    pub key_state: Keys,
    pub preedit: Preedit,
    ui: Ui,
    writing: Cell<bool>,
    setting: Cell<bool>,
    epoch: Cell<u64>,
    layout_id: Cell<u64>,
    requests: RefCell<Pending>,
    store: RefCell<Option<ProfileStore>>,
    checked: Cell<Option<Instant>>,
}
impl State {
    fn new(this: &Weak<Self>) -> Self {
        Self {
            this: this.clone(),
            id: Cell::default(),
            flags: Cell::default(),
            active: Cell::default(),
            key_focus: Cell::default(),
            thread_focus: Cell::default(),
            session: RefCell::default(),
            context: RefCell::default(),
            sinks: RefCell::default(),
            engine: RefCell::new(Rc::new(Engine::new(Options::default(), host::services()))),
            chinese: Cell::new(true),
            key_state: Keys::default(),
            preedit: Preedit::default(),
            ui: Ui::new(this.clone()),
            writing: Cell::default(),
            setting: Cell::default(),
            epoch: Cell::default(),
            layout_id: Cell::default(),
            requests: RefCell::default(),
            store: RefCell::default(),
            checked: Cell::default(),
        }
    }
    pub fn usable(&self) -> bool {
        self.active.get() && self.flags.get() & TF_TMF_SECUREMODE == 0
    }
    pub fn can_input(&self) -> bool {
        self.usable() && self.key_focus.get() && self.thread_focus.get()
    }
    pub fn engine_mut(&self) -> std::cell::RefMut<'_, Engine> {
        std::cell::RefMut::map(self.engine.borrow_mut(), Rc::make_mut)
    }
    pub fn has_context(&self) -> bool {
        self.context.borrow().is_some()
    }
    pub fn same(&self, ctx: &ITfContext) -> bool {
        self.context
            .borrow()
            .as_ref()
            .is_some_and(|c| ctx.as_raw() == c.as_raw())
    }
    pub fn pending(&self) -> bool {
        self.requests.borrow().since.is_some()
    }
    pub fn abandon(&self, drop_context: bool) {
        self.epoch.set(self.epoch.get().wrapping_add(1));
        {
            let mut req = self.requests.borrow_mut();
            req.clear();
            req.layout = None;
            if drop_context {
                req.retry_after = None;
            }
        }
        self.key_state.clear();
        let temporary = {
            let mut e = self.engine_mut();
            let was = e.once() || e.stage() == Stage::English;
            e.reset();
            was
        };
        let ctx = if drop_context {
            self.context.take()
        } else {
            self.context.borrow().clone()
        };
        let old = self.sinks.take();
        if temporary {
            self.ui.set_mode(self.chinese.get())
        }
        self.ui.hide();
        drop(old);
        self.preedit.abandon(ctx.as_ref(), self.id.get());
    }
    pub fn key_focus(&self, active: bool) {
        self.key_focus.set(active);
        self.focus(active)
    }
    fn focus(&self, active: bool) {
        if !active {
            self.abandon(true);
            self.key_state.focus_lost();
            self.ui.lose_focus()
        } else if self.can_input() {
            self.status(false)
        }
    }
    pub fn reload(&self) {
        if !self.usable()
            || self.writing.get()
            || self.pending()
            || self.engine.borrow().composing()
        {
            return;
        }
        if self
            .checked
            .get()
            .is_some_and(|t| t.elapsed() < Duration::from_millis(500))
        {
            return;
        }
        self.checked.set(Some(Instant::now()));
        let changed = {
            let mut store = self.store.borrow_mut();
            let Some(store) = store.as_mut() else { return };
            let mut e = self.engine_mut();
            let mut changed = false;
            if let Ok(Some(o)) = store.config() {
                if o.start_english != e.options().start_english {
                    self.chinese.set(!o.start_english)
                }
                e.configure(o);
                changed = true;
            }
            if let Ok(Some(rows)) = store.learned(e.options().table) {
                e.set_learned(rows)
            }
            changed
        };
        if changed {
            self.write_mode(false)
        }
    }
    fn status(&self, alert: bool) {
        let e = self.engine.borrow().clone();
        self.ui.status(&e, self.chinese.get(), alert)
    }
    fn write_mode(&self, alert: bool) {
        let Some(_guard) = Busy::enter(&self.setting) else {
            return;
        };
        let (open, conversion) = {
            let session = self.session.borrow();
            let Some(s) = session.as_ref() else { return };
            (s.open.clone(), s.conversion.clone())
        };
        let mut mode = if self.chinese.get() {
            TF_CONVERSIONMODE_NATIVE
        } else {
            0
        };
        if self.engine.borrow().options().full_width {
            mode |= TF_CONVERSIONMODE_FULLSHAPE
        }
        if let Some(c) = open {
            edit::set_value(&c, self.id.get(), 1);
        }
        if let Some(c) = conversion {
            edit::set_value(&c, self.id.get(), mode as i32);
        }
        self.ui.set_mode(self.chinese.get());
        self.status(alert)
    }
    pub fn command(&self, c: Command) -> Result<()> {
        if !self.usable() {
            return Err(E_ACCESSDENIED.into());
        }
        // Settings are also available while the shell owns focus. Opening
        // them must not depend on the editor or borrow its active context.
        match c {
            Command::Settings => launch(host::Page::Settings),
            Command::Dictionary => launch(host::Page::Dictionary),
            Command::Trial => launch(host::Page::Trial),
            Command::Toggle => {
                let context = self.context.borrow().clone();
                let composing = self.engine.borrow().composing() || self.pending();
                if let Some(ctx) = context
                    && composing
                {
                    self.request(&ctx, Command::FinishSwitch)?;
                } else {
                    self.abandon(true);
                    self.chinese.set(!self.chinese.get());
                    self.write_mode(true)
                }
                Ok(())
            }
            Command::Input(_) | Command::FinishSwitch => {
                let ctx = self.context.borrow().clone().ok_or(E_UNEXPECTED)?;
                if !self.engine.borrow().composing() && !self.pending() {
                    return Err(E_UNEXPECTED.into());
                }
                // The displayed list predates any queued text. A click on
                // that list must never select the same index in a new word.
                // Consecutive Select and Finalize on one list are valid.
                if matches!(c, Command::Input(Key::Select(_) | Key::Choose(_)))
                    && self
                        .requests
                        .borrow()
                        .queue
                        .iter()
                        .any(|cmd| !matches!(cmd, Command::Input(Key::Select(_))))
                {
                    return Err(E_UNEXPECTED.into());
                }
                if !self.request(&ctx, c)? {
                    return Err(E_UNEXPECTED.into());
                }
                Ok(())
            }
            _ => {
                let mut o = self.engine.borrow().options().clone();
                match c {
                    Command::Scheme => o.mode = if o.mode == 1 { 0 } else { 1 },
                    Command::Script => o.traditional = !o.traditional,
                    Command::Width => o.full_width = !o.full_width,
                    Command::Marks => o.punctuation = !o.punctuation,
                    Command::Single => o.single_only = !o.single_only,
                    Command::Floating => o.status_bar = usize::from(o.status_bar == 0),
                    _ => return Err(E_INVALIDARG.into()),
                }
                self.abandon(true);
                self.engine_mut().configure(o);
                self.write_mode(true);
                Ok(())
            }
        }
    }

    // One outstanding edit per context. A short delay preserves the complete
    // burst. Escape, focus loss and a failed recovery invalidate its ticket.
    // Reading a selection while deciding between candidates never expires.
    pub fn request(&self, ctx: &ITfContext, command: Command) -> Result<bool> {
        if !self.can_input() {
            return Ok(false);
        }
        if !self.same(ctx) {
            // A pass-through digit can precede the first edit in this field.
            // Never inherit a fallback hint from a different document.
            let hint = !self.has_context() && self.key_state.digit_hint.get();
            self.abandon(true);
            if !self.can_input() || self.has_context() {
                return Ok(false);
            }
            self.key_state.digit_hint.set(hint);
            self.context.replace(Some(ctx.clone()));
        }
        let cancel = command == Command::Input(Key::Escape);
        if cancel && self.pending() {
            self.abandon(true);
            return Ok(true);
        }
        let retry = !self.writing.get() && self.requests.borrow().stalled();
        if self.pending() && !retry {
            let mut req = self.requests.borrow_mut();
            if req.queue.len() >= 33 {
                return Ok(false);
            }
            req.queue.push_back(command);
            return Ok(true);
        }
        self.reload();
        if !self.same(ctx) {
            return Ok(false);
        }
        let epoch = self.epoch.get();
        let ticket = {
            let mut req = self.requests.borrow_mut();
            req.ticket = req.ticket.wrapping_add(1);
            req.since.get_or_insert_with(Instant::now);
            req.queue.push_back(command);
            req.ticket
        };
        let result = Rc::new(Cell::new(None));
        let session: ITfEditSession = Edit {
            _life: Lifetime::new(),
            state: self.this.clone(),
            ctx: ctx.clone(),
            epoch,
            ticket,
            layout: false,
            result: result.clone(),
        }
        .into();
        let mut hr = unsafe {
            ctx.RequestEditSession(self.id.get(), &session, TF_ES_READWRITE | TF_ES_SYNC)
        }
        .unwrap_or_else(|e| e.code());
        if let Some(taken) = result.get() {
            return Ok(taken);
        }
        if self.epoch.get() != epoch {
            return Ok(false);
        }
        if hr == TF_E_SYNCHRONOUS {
            if cancel
                || retry
                || self
                    .requests
                    .borrow()
                    .retry_after
                    .is_some_and(|t| Instant::now() < t)
            {
                self.abandon(false);
                if retry {
                    self.requests.borrow_mut().retry_after =
                        Some(Instant::now() + Duration::from_secs(1))
                }
                return Ok(cancel);
            }
            hr = unsafe {
                ctx.RequestEditSession(self.id.get(), &session, TF_ES_READWRITE | TF_ES_ASYNC)
            }
            .unwrap_or_else(|e| e.code());
        }
        if let Some(taken) = result.get() {
            return Ok(taken);
        }
        if hr == TF_S_ASYNC {
            return Ok(true);
        }
        if self.epoch.get() == epoch {
            self.abandon(true)
        }
        Ok(cancel)
    }
    fn layout(&self, ctx: &ITfContext) {
        if self.writing.get() || self.pending() || !self.ui.visible() || !self.same(ctx) {
            return;
        }
        if self
            .requests
            .borrow()
            .layout
            .is_some_and(|(_, since)| since.elapsed() < Duration::from_secs(1))
        {
            return;
        }
        let ticket = self.layout_id.get().wrapping_add(1);
        self.layout_id.set(ticket);
        self.requests.borrow_mut().layout = Some((ticket, Instant::now()));
        let session: ITfEditSession = Edit {
            _life: Lifetime::new(),
            state: self.this.clone(),
            ctx: ctx.clone(),
            epoch: self.epoch.get(),
            ticket,
            layout: true,
            result: Rc::new(Cell::new(None)),
        }
        .into();
        let hr =
            unsafe { ctx.RequestEditSession(self.id.get(), &session, TF_ES_READ | TF_ES_ASYNC) };
        if !hr.is_ok_and(|v| v == TF_S_ASYNC) {
            self.finish_layout(ticket)
        }
    }
    fn finish_layout(&self, ticket: u64) {
        let mut r = self.requests.borrow_mut();
        if r.layout.is_some_and(|(n, _)| n == ticket) {
            r.layout = None
        }
    }
    fn actual_edit(&self, ctx: &ITfContext, ec: u32, c: Command, queued: bool) -> Result<bool> {
        let Some(_guard) = Busy::enter(&self.writing) else {
            return Ok(false);
        };
        let epoch = self.epoch.get();
        let current = || self.same(ctx) && self.epoch.get() == epoch;
        let Some(selection) = self
            .preedit
            .writable_selection(ctx, ec)
            .filter(|_| current())
        else {
            if current() {
                self.abandon(true)
            }
            return Ok(false);
        };
        let mut next = self.engine.borrow().as_ref().clone();
        let prior_mode = next.once() || self.chinese.get() && next.stage() != Stage::English;
        let flip = c == Command::FinishSwitch;
        let mut key = match c {
            Command::Input(k) => k,
            Command::FinishSwitch if next.options().shift_action == 2 => Key::Escape,
            Command::FinishSwitch if next.stage() == Stage::English => Key::Enter,
            Command::FinishSwitch
                if next.options().shift_action == 1 && !next.list().is_empty() =>
            {
                Key::Choose(next.selected())
            }
            Command::FinishSwitch => Key::Raw,
            _ => return Ok(false),
        };
        // OnTestKeyDown may be repeated or skipped. Resolve the mark only
        // when writing, after any earlier queued characters have landed.
        let mut literal = next.decimal_mark(key).filter(|_| {
            edit::after_digit(ctx, ec, &selection).unwrap_or(self.key_state.digit_hint.get())
        });
        if !current() {
            return Ok(false);
        }
        // The preceding key can finish a word, enter one-shot mode, or
        // change language before we get the lock. TSF already consumed
        // queued characters, so a literal must now be inserted in order.
        if literal.is_none()
            && queued
            && !next.composing()
            && let Some(ch) = key.printable()
        {
            let o = next.options();
            if !self.chinese.get() {
                if o.temp_chinese && key.matches(o.temp_key) {
                    key = Key::OnceChinese;
                } else if o.full_width {
                    key = Key::Wide(ch);
                } else {
                    literal = Some(ch);
                }
            } else if !next.accepts(key) {
                literal = Some(ch);
            }
        }
        let commit = if let Some(ch) = literal {
            next.break_sequence();
            ch.to_string()
        } else {
            if !self.chinese.get()
                && !next.once()
                && !flip
                && !matches!(key, Key::OnceChinese | Key::Wide(_))
            {
                self.abandon(true);
                return Ok(false);
            }
            let Some(commit) = next.feed(key) else {
                return Ok(false);
            };
            commit
        };
        if flip {
            next.cancel()
        }
        self.preedit.render(ctx, ec, &commit, &next, current)?;
        if !current() {
            return Ok(true);
        }
        let changes = next.take_changes();
        let mut warn = false;
        if !changes.is_empty() {
            if let Some(store) = self.store.borrow_mut().as_mut() {
                match store.apply(next.options().table, &changes) {
                    Ok(rows) => next.set_learned(rows),
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {}
                    Err(_) => warn = true,
                }
            } else {
                warn = true
            }
        }
        self.key_state
            .digit_hint
            .set(!next.composing() && commit.ends_with(modian_core::is_input_digit));
        let next = Rc::new(next);
        self.engine.replace(next.clone());
        if flip {
            self.chinese.set(!self.chinese.get());
            self.write_mode(true)
        } else {
            let mode = next.once() || self.chinese.get() && next.stage() != Stage::English;
            if mode != prior_mode {
                self.ui.set_mode(mode)
            }
        }
        let o = next.options();
        if key.printable().is_some() && next.stage() == Stage::Normal {
            let invalid = next.list().is_empty()
                && next.composing()
                && next.code() != "z"
                && !next.awaiting_pinyin();
            let many = next
                .list()
                .get(1)
                .is_some_and(|item| item.source != Source::Completion);
            warn |= o.alert_empty && invalid || o.alert_many && many || o.key_sound;
        }
        if warn {
            unsafe {
                windows_sys::Win32::System::Diagnostics::Debug::MessageBeep(
                    [0, 64, 48, 32][o.general_tone.min(3)],
                );
            }
        }
        if !current() {
            return Ok(true);
        }
        if !next.composing() {
            drop(self.sinks.take());
            self.ui.hide();
        } else {
            if self.sinks.borrow().is_empty() {
                let watch = self
                    .session
                    .borrow()
                    .as_ref()
                    .map(|s| (s.edit.clone(), s.layout.clone()));
                if let Some((edit, layout)) = watch {
                    let subs = [
                        Subscription::bind(ctx, &edit),
                        Subscription::bind(ctx, &layout),
                    ]
                    .into_iter()
                    .flatten()
                    .collect();
                    if current() {
                        self.sinks.replace(subs);
                    }
                }
            }
            // During a burst the editor only needs the final candidate paint.
            if self.requests.borrow().queue.is_empty() {
                // A host-owned list never draws our popup. Asking the text
                // store for screen bounds can force a synchronous layout.
                let (owner, bounds) = if self.flags.get() & TF_TMF_UIELEMENTENABLEDONLY == 0 {
                    edit::caret(ctx, ec, o.force_follow && o.follow)
                } else {
                    (HWND::default(), RECT::default())
                };
                if current() {
                    self.ui.show(&next, ctx, owner, bounds)?
                }
            }
        }
        Ok(true)
    }
}

#[implement(ITfEditSession)]
struct Edit {
    _life: Lifetime,
    state: Weak<State>,
    ctx: ITfContext,
    epoch: u64,
    ticket: u64,
    layout: bool,
    result: Rc<Cell<Option<bool>>>,
}
impl ITfEditSession_Impl for Edit_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        if self.result.get().is_some() {
            return Ok(());
        }
        self.result.set(Some(false));
        let Some(state) = self.state.upgrade() else {
            return Ok(());
        };
        if !state.usable() || self.epoch != state.epoch.get() || !state.same(&self.ctx) {
            return Ok(());
        }
        if self.layout {
            let r = guarded(|| {
                if state
                    .requests
                    .borrow()
                    .layout
                    .is_some_and(|(n, _)| n == self.ticket)
                    && !state.writing.get()
                    && !state.pending()
                    && state.ui.visible()
                {
                    let e = state.engine.borrow().clone();
                    let (owner, bounds) = edit::caret(
                        &self.ctx,
                        ec,
                        e.options().force_follow && e.options().follow,
                    );
                    if self.epoch == state.epoch.get() {
                        state.ui.relocate(&e, owner, bounds)
                    }
                }
                Ok(())
            });
            state.finish_layout(self.ticket);
            return r;
        }
        let r = guarded(|| {
            let mut queued = false;
            while state.requests.borrow().ticket == self.ticket {
                let cmd = state.requests.borrow_mut().queue.pop_front();
                let Some(cmd) = cmd else { break };
                self.result
                    .set(Some(state.actual_edit(&self.ctx, ec, cmd, queued)?));
                queued = true;
            }
            Ok(())
        });
        if state.requests.borrow().ticket == self.ticket {
            if r.is_err() {
                state.abandon(true)
            } else {
                let mut requests = state.requests.borrow_mut();
                requests.clear();
                requests.retry_after = None;
            }
        }
        r
    }
}

#[implement(
    ITfTextInputProcessorEx,
    ITfKeyEventSink,
    ITfThreadMgrEventSink,
    ITfThreadFocusSink,
    ITfCompositionSink,
    ITfTextEditSink,
    ITfTextLayoutSink,
    ITfCompartmentEventSink,
    ITfFnConfigure,
    ITfFunctionProvider
)]
pub struct Service {
    pub(super) state: Rc<State>,
    _life: Lifetime,
}
impl Service {
    pub fn new() -> Self {
        Self {
            state: Rc::new_cyclic(State::new),
            _life: Lifetime::new(),
        }
    }
}
impl ITfTextInputProcessor_Impl for Service_Impl {
    fn Activate(&self, tm: Ref<ITfThreadMgr>, id: u32) -> Result<()> {
        let flags = tm
            .ok()?
            .cast::<ITfThreadMgrEx>()
            .and_then(|ex| unsafe { ex.GetActiveFlags() })
            .unwrap_or(0);
        self.ActivateEx(tm, id, flags)
    }
    fn Deactivate(&self) -> Result<()> {
        guarded(|| {
            let s = &self.state;
            if !s.active.replace(false) {
                return Ok(());
            }
            s.abandon(true);
            s.ui.detach();
            edit::watch(s, false);
            let session = s.session.take();
            if let Some(session) = session {
                unsafe {
                    if let Some(single) = session.funcs {
                        let _ = single.UnadviseSingleSink(s.id.get(), &ITfFunctionProvider::IID);
                    }
                    let _ = session.keys.UnadviseKeyEventSink(s.id.get());
                }
            }
            s.key_state.focus_lost();
            if let Some(mut store) = s.store.take() {
                let _ = store.flush_pending();
            }
            s.id.set(0);
            s.flags.set(0);
            s.engine
                .replace(Rc::new(Engine::new(Options::default(), host::services())));
            Ok(())
        })
    }
}
impl ITfTextInputProcessorEx_Impl for Service_Impl {
    fn ActivateEx(&self, tm: Ref<ITfThreadMgr>, id: u32, flags: u32) -> Result<()> {
        let tm = tm.ok()?;
        let s = &self.state;
        if s.active.replace(true) {
            return Err(E_UNEXPECTED.into());
        }
        let hr = guarded(|| {
            s.id.set(id);
            s.flags.set(flags);
            // Some hosts deliver no initial focus notification. Once a sink
            // reports a loss, wait for that same sink to restore focus.
            s.key_focus.set(true);
            s.thread_focus.set(true);
            if !s.usable() {
                return Ok(());
            }
            s.checked.set(None);
            s.store
                .replace(host::service_root(module()).map(ProfileStore::new));
            s.reload();
            s.chinese.set(!s.engine.borrow().options().start_english);
            let keys = tm.cast::<ITfKeystrokeMgr>()?;
            let key = self.to_interface::<ITfKeyEventSink>();
            unsafe {
                keys.AdviseKeyEventSink(id, &key, true)?;
            }
            let provider = self.to_interface::<ITfFunctionProvider>();
            let funcs = tm.cast::<ITfSourceSingle>().ok().filter(|single| unsafe {
                single
                    .AdviseSingleSink(id, &ITfFunctionProvider::IID, &provider)
                    .is_ok()
            });
            let mut subs = Vec::new();
            subs.extend(Subscription::bind(
                tm,
                &self.to_interface::<ITfThreadMgrEventSink>(),
            ));
            subs.extend(Subscription::bind(
                tm,
                &self.to_interface::<ITfThreadFocusSink>(),
            ));
            let cm = tm.cast::<ITfCompartmentMgr>().ok();
            let mut compartment = |k: &GUID| {
                let c = unsafe { cm.as_ref()?.GetCompartment(k) }.ok()?;
                subs.extend(Subscription::bind(
                    &c,
                    &self.to_interface::<ITfCompartmentEventSink>(),
                ));
                Some(c)
            };
            let open = compartment(&GUID_COMPARTMENT_KEYBOARD_OPENCLOSE);
            let conversion = compartment(&GUID_COMPARTMENT_KEYBOARD_INPUTMODE_CONVERSION);
            s.session.replace(Some(Session {
                keys,
                funcs,
                open,
                conversion,
                edit: self.to_interface(),
                layout: self.to_interface(),
                _subscriptions: subs,
            }));
            edit::watch(s, true);
            s.ui.attach(tm, flags & TF_TMF_UIELEMENTENABLEDONLY != 0);
            s.write_mode(false);
            Ok(())
        });
        if hr.is_err() {
            let _ = self.Deactivate();
        }
        hr
    }
}
impl ITfFunction_Impl for Service_Impl {
    fn GetDisplayName(&self) -> Result<BSTR> {
        Ok(BSTR::from("墨点五笔设置"))
    }
}
impl ITfFnConfigure_Impl for Service_Impl {
    fn Show(&self, _: HWND, lang: u16, id: *const GUID) -> Result<()> {
        if lang != 0 && lang != LANG
            || !id.is_null() && unsafe { *id != GUID::zeroed() && *id != PROFILE }
        {
            return Err(E_INVALIDARG.into());
        }
        if self.state.flags.get() & TF_TMF_SECUREMODE != 0 {
            return Err(E_ACCESSDENIED.into());
        }
        guarded(|| launch(host::Page::Settings))
    }
}
impl ITfFunctionProvider_Impl for Service_Impl {
    fn GetType(&self) -> Result<GUID> {
        Ok(SERVICE)
    }
    fn GetDescription(&self) -> Result<BSTR> {
        Ok(BSTR::from(host::NAME))
    }
    fn GetFunction(&self, id: *const GUID, iid: *const GUID) -> Result<IUnknown> {
        if id.is_null() || iid.is_null() {
            return Err(E_POINTER.into());
        }
        if unsafe { *id != GUID::zeroed() || *iid != ITfFnConfigure::IID } {
            return Err(E_NOINTERFACE.into());
        }
        // Preserve the exact requested interface pointer, not the controlling IUnknown.
        let config = self.to_interface::<ITfFnConfigure>();
        Ok(unsafe { IUnknown::from_raw(config.into_raw()) })
    }
}
impl ITfThreadMgrEventSink_Impl for Service_Impl {
    fn OnInitDocumentMgr(&self, _: Ref<ITfDocumentMgr>) -> Result<()> {
        Ok(())
    }
    fn OnUninitDocumentMgr(&self, doc: Ref<ITfDocumentMgr>) -> Result<()> {
        guarded(|| {
            let ctx = self.state.context.borrow().clone();
            if let (Some(ctx), Some(doc)) = (ctx, doc.as_ref())
                && unsafe { ctx.GetDocumentMgr() }.is_ok_and(|v| v.as_raw() == doc.as_raw())
            {
                self.state.abandon(true)
            }
            Ok(())
        })
    }
    fn OnSetFocus(&self, cur: Ref<ITfDocumentMgr>, old: Ref<ITfDocumentMgr>) -> Result<()> {
        guarded(|| {
            if cur.as_ref().map(Interface::as_raw) != old.as_ref().map(Interface::as_raw) {
                self.state.abandon(true);
                self.state.key_state.focus_lost()
            }
            Ok(())
        })
    }
    fn OnPushContext(&self, ctx: Ref<ITfContext>) -> Result<()> {
        guarded(|| {
            // Thread-manager sinks also receive pushes for background
            // documents. Only a new top on our own stack displaces us.
            let active = self.state.context.borrow().clone();
            let Some(active) = active else { return Ok(()) };
            let unrelated = ctx.as_ref().is_some_and(|pushed| {
                self.state.same(pushed)
                    || unsafe {
                        active
                            .GetDocumentMgr()
                            .and_then(|a| pushed.GetDocumentMgr().map(|b| a.as_raw() != b.as_raw()))
                    }
                    .unwrap_or(false)
            });
            if !unrelated && self.state.same(&active) {
                self.state.abandon(true)
            }
            Ok(())
        })
    }
    fn OnPopContext(&self, ctx: Ref<ITfContext>) -> Result<()> {
        guarded(|| {
            if ctx.as_ref().is_some_and(|c| self.state.same(c)) {
                self.state.abandon(true)
            }
            Ok(())
        })
    }
}
impl ITfThreadFocusSink_Impl for Service_Impl {
    fn OnSetThreadFocus(&self) -> Result<()> {
        guarded(|| {
            self.state.thread_focus.set(true);
            self.state.focus(true);
            Ok(())
        })
    }
    fn OnKillThreadFocus(&self) -> Result<()> {
        guarded(|| {
            self.state.thread_focus.set(false);
            self.state.focus(false);
            Ok(())
        })
    }
}
impl ITfCompositionSink_Impl for Service_Impl {
    fn OnCompositionTerminated(&self, ec: u32, comp: Ref<ITfComposition>) -> Result<()> {
        guarded(|| {
            if comp
                .as_ref()
                .is_some_and(|c| self.state.preedit.terminated(ec, c))
            {
                self.state.abandon(true)
            }
            Ok(())
        })
    }
}
impl ITfTextEditSink_Impl for Service_Impl {
    fn OnEndEdit(&self, ctx: Ref<ITfContext>, ec: u32, record: Ref<ITfEditRecord>) -> Result<()> {
        guarded(|| {
            let s = &self.state;
            let composing = s.engine.borrow().composing();
            if let (Some(ctx), Some(record)) = (ctx.as_ref(), record.as_ref())
                && !s.writing.get()
                && s.same(ctx)
                && composing
                && unsafe { record.GetSelectionStatus() }.is_ok_and(|v| v.as_bool())
                && s.preedit.moved(ctx, ec)
            {
                s.abandon(true)
            }
            Ok(())
        })
    }
}
impl ITfTextLayoutSink_Impl for Service_Impl {
    fn OnLayoutChange(
        &self,
        c: Ref<ITfContext>,
        code: TfLayoutCode,
        _: Ref<ITfContextView>,
    ) -> Result<()> {
        guarded(|| {
            if let Some(ctx) = c.as_ref()
                && self.state.same(ctx)
            {
                if code == TF_LC_DESTROY {
                    self.state.abandon(true)
                } else if code == TF_LC_CHANGE {
                    self.state.layout(ctx)
                }
            }
            Ok(())
        })
    }
}
impl ITfCompartmentEventSink_Impl for Service_Impl {
    fn OnChange(&self, id: *const GUID) -> Result<()> {
        guarded(|| {
            let s = &self.state;
            if !s.usable() || s.setting.get() || id.is_null() {
                return Ok(());
            }
            let open = unsafe { *id == GUID_COMPARTMENT_KEYBOARD_OPENCLOSE };
            let c = s.session.borrow().as_ref().and_then(|session| {
                if open {
                    session.open.clone()
                } else {
                    session.conversion.clone()
                }
            });
            let Some(n) = c.as_ref().and_then(edit::compartment_value) else {
                return Ok(());
            };
            let native = if open {
                n != 0
            } else {
                n as u32 & TF_CONVERSIONMODE_NATIVE != 0
            };
            let wide = n as u32 & TF_CONVERSIONMODE_FULLSHAPE != 0;
            let change_width = !open && wide != s.engine.borrow().options().full_width;
            if native != s.chinese.get() || change_width {
                s.abandon(true);
                if change_width {
                    let mut o = s.engine.borrow().options().clone();
                    o.full_width = wide;
                    s.engine_mut().configure(o);
                }
                s.chinese.set(native);
                if open && native {
                    s.write_mode(false)
                } else {
                    s.ui.set_mode(native);
                    s.status(true)
                }
            }
            Ok(())
        })
    }
}
