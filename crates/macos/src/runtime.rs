//! All IMK controllers run on the main thread. They share a pre-indexed,
//! composition-free snapshot. Only launch, activation and explicit Studio or
//! menu changes read the profile. Key events check a generation in memory.
use super::{Session, services, store, user_root};
use modian_core::{Engine, Learning, Options, PROFILE_LIMIT};
use std::{
    cell::RefCell,
    io,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc::{self, SyncSender},
    },
    thread,
    time::Duration,
};
thread_local! {
    static LIVE:RefCell<Runtime>=RefCell::new(Runtime::new(user_root().ok()));
}
type Batch = (usize, Vec<Learning>);

struct Writer {
    output: SyncSender<Batch>,
    queued: Arc<AtomicUsize>,
}
impl Writer {
    fn spawn(root: PathBuf) -> io::Result<Self> {
        let (output, input) = mpsc::sync_channel::<Batch>(128);
        let queued = Arc::new(AtomicUsize::new(0));
        let waiting = queued.clone();
        thread::Builder::new()
            .name("modian-profile".into())
            .spawn(move || {
                while let Ok((table, changes)) = input.recv() {
                    for attempt in 0..9 {
                        match store::update_learning(&root, table, &changes) {
                            Ok(_) => break,
                            Err(e)
                                if matches!(
                                    e.kind(),
                                    io::ErrorKind::WouldBlock | io::ErrorKind::ResourceBusy
                                ) && attempt < 8 =>
                            {
                                thread::sleep(Duration::from_millis(8 << attempt.min(4)))
                            }
                            Err(_) => {
                                eprintln!("墨点五笔：无法保存学习记录。");
                                break;
                            }
                        }
                    }
                    waiting.fetch_sub(1, Ordering::Release);
                }
            })?;
        Ok(Self { output, queued })
    }
    fn send(&self, batch: Batch) -> bool {
        self.queued.fetch_add(1, Ordering::Relaxed);
        if self.output.try_send(batch).is_err() {
            self.queued.fetch_sub(1, Ordering::Release);
            return false;
        }
        true
    }
    fn busy(&self) -> bool {
        self.queued.load(Ordering::Acquire) != 0
    }
}

struct Runtime {
    root: Option<PathBuf>,
    store: Option<store::ProfileStore>,
    template: Engine,
    revision: u64,
    writer: Option<Writer>,
}
impl Runtime {
    fn new(root: Option<PathBuf>) -> Self {
        let store = root.clone().map(store::ProfileStore::new);
        Self {
            root,
            store,
            template: Engine::new(Options::default(), services()),
            revision: 0,
            writer: None,
        }
    }
    fn reload(&mut self) -> io::Result<()> {
        // The first settings window can own the migration lock while IMK
        // starts. A transient failure must not disable storage until logout.
        if self.root.is_none() {
            let root = user_root()?;
            self.store = Some(store::ProfileStore::new(root.clone()));
            self.root = Some(root);
        }
        let Some(store) = self.store.as_mut() else {
            return Ok(());
        };
        if let Some(o) = store.config()? {
            self.template.configure(o);
            self.revision = self.revision.wrapping_add(1);
        }
        if !self.writer.as_ref().is_some_and(Writer::busy)
            && let Some(entries) = store.learned(self.template.options().table)?
        {
            self.template.set_learned(entries);
        }
        Ok(())
    }
    fn open(&mut self) -> Session {
        if self.reload().is_err() {
            eprintln!("墨点五笔：设置文件读取失败，保留上次配置。");
        }
        Session::new(self.template.clone(), Some(self.revision))
    }
    fn sync(&self, s: &mut Session) {
        if s.engine.composing() || s.pending.is_some() {
            return;
        }
        if s.revision == Some(self.revision) {
            // A history update must not reset recent text, session toggles,
            // or the selected item in a different client's active composition.
            s.engine.share_learning(&self.template);
        } else {
            let previous = s.chinese;
            let changed = s.engine.options().start_english != self.template.options().start_english;
            *s = Session::new(self.template.clone(), Some(self.revision));
            if !changed {
                s.chinese = previous;
                s.next_chinese = previous;
            }
        }
    }
    fn scheme(&mut self, mode: usize, table: usize) -> io::Result<()> {
        let root = self
            .root
            .as_ref()
            .ok_or_else(|| io::Error::other("设置目录不可用"))?;
        let _lock = store::try_lock(root)?;
        let path = root.join(store::PROFILE);
        // Change just these two fields in the latest disk version.
        let mut o = store::read_options(&store::optional(&path, PROFILE_LIMIT)?, true)?;
        o.mode = mode;
        if mode != 2 {
            o.table = table;
        }
        store::atomic_write(&path, o.serialize(true).as_bytes())?;
        self.reload()
    }
    fn publish(&mut self, e: &Engine, changes: Vec<Learning>) -> bool {
        self.template.share_learning(e);
        if self.writer.is_none() {
            self.writer = self.root.clone().and_then(|p| Writer::spawn(p).ok());
        }
        self.writer
            .as_ref()
            .is_some_and(|w| w.send((e.options().table, changes)))
    }
}
pub fn open() -> Session {
    LIVE.with_borrow_mut(Runtime::open)
}
pub fn sync(s: &mut Session) {
    if s.revision.is_some() && !s.engine.composing() {
        LIVE.with_borrow(|r| r.sync(s));
    }
}
pub fn publish(e: &Engine, changes: Vec<Learning>) {
    if !LIVE.with_borrow_mut(|r| r.publish(e, changes)) {
        eprintln!("墨点五笔：学习记录队列不可用。");
    }
}
#[unsafe(no_mangle)]
extern "C" fn md_reload() -> bool {
    LIVE.with_borrow_mut(|r| r.reload().is_ok())
}
#[unsafe(no_mangle)]
extern "C" fn md_scheme(mode: usize, table: usize) -> bool {
    mode <= 2 && table <= 1 && LIVE.with_borrow_mut(|r| r.scheme(mode, table).is_ok())
}
#[unsafe(no_mangle)]
extern "C" fn md_flush() {
    LIVE.with_borrow(|r| {
        if let Some(w) = &r.writer {
            for _ in 0..100 {
                if !w.busy() {
                    break;
                }
                thread::sleep(Duration::from_millis(10));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn learning_reaches_open_clients_at_the_next_composition() {
        let root = std::env::temp_dir().join(format!("modian-sync-{}", std::process::id()));
        let mut app = Runtime::new(Some(root.clone()));
        app.scheme(0, 0).unwrap();
        let mut a = app.open();
        let mut b = app.open();
        let word = Learning::new('P', "khlg", "跨国");
        let type_code = |s: &mut Session| {
            for ch in "khlg".chars() {
                s.engine.feed(ch.into());
            }
        };
        type_code(&mut b);
        a.engine.set_learned(vec![word.clone()]);
        assert!(app.publish(&a.engine, vec![word]));
        app.sync(&mut b);
        assert_eq!(b.engine.list()[0].text, "中国");
        b.engine.cancel();
        app.sync(&mut b);
        type_code(&mut b);
        assert_eq!(b.engine.list()[0].text, "跨国");
        for _ in 0..200 {
            if !app.writer.as_ref().unwrap().busy() {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(!app.writer.as_ref().unwrap().busy());
        app.reload().unwrap();
        store::atomic_write(&root.join(store::LEARN_FILES[0]), b"").unwrap();
        app.reload().unwrap();
        b.engine.cancel();
        app.sync(&mut b);
        type_code(&mut b);
        assert_eq!(b.engine.list()[0].text, "中国");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn live_save_waits_for_current_composition_and_learning_survives_reopen() {
        let root = std::env::temp_dir().join(format!("modian-live-{}", std::process::id()));
        let mut app = Runtime::new(Some(root.clone()));
        app.scheme(0, 0).unwrap();
        let mut s = app.open();
        s.engine.feed('w'.into());
        app.scheme(1, 1).unwrap();
        app.sync(&mut s);
        assert_eq!(s.engine.options().table, 0);
        assert_eq!(s.engine.code(), "w");
        s.engine.cancel();
        app.sync(&mut s);
        assert_eq!((s.engine.options().table, s.engine.options().mode), (1, 1));
        let lock = store::try_lock(&root).unwrap();
        assert!(app.publish(&s.engine, vec![Learning::new('A', "khlg", "自定义")]));
        assert!(app.writer.as_ref().unwrap().busy());
        drop(lock);
        for _ in 0..200 {
            if !app.writer.as_ref().unwrap().busy() {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let mut s = app.open();
        for ch in "khlg".chars() {
            s.engine.feed(ch.into());
        }
        assert!(s.engine.list().iter().any(|v| v.text == "自定义"));
        app.scheme(0, 0).unwrap();
        let mut s = app.open();
        for ch in "khlg".chars() {
            s.engine.feed(ch.into());
        }
        assert!(!s.engine.list().iter().any(|v| v.text == "自定义"));
        std::fs::remove_dir_all(root).unwrap();
    }
}
