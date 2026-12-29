//! Shared profile and learning cache. Filesystem primitives are platform-specific.
use modian_core::{Learning, Options, PROFILE_LIMIT, valid_entry};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

#[cfg(windows)]
#[path = "windows.rs"]
mod platform;
#[cfg(unix)]
#[path = "unix.rs"]
mod platform;

pub use platform::{atomic_write, directory, read_bytes, regular, stamp, try_lock};
use platform::{replace_file, sharing_violation};

#[derive(Clone, Copy)]
enum Writer {
    Editor,
    Input,
}

pub const LEARN_LIMIT: usize = 512 * 1024;
pub const LEARN_FILES: [&str; 2] = ["learning.tsv", "learning98.tsv"];
pub const PROFILE: &str = "profile.tsv";
const MAX_PENDING: usize = 64;
#[derive(Debug, Default, Clone, Copy, Eq, PartialEq)]
pub struct Stamp {
    time: u64,
    size: u64,
    index: u64,
    volume: u32,
}
pub fn optional(path: &Path, limit: usize) -> io::Result<Vec<u8>> {
    match read_bytes(path, limit) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        r => r,
    }
}
pub fn read_options(bytes: &[u8], strict: bool) -> io::Result<Options> {
    let s = std::str::from_utf8(bytes).map_err(io::Error::other)?;
    Options::parse(s, strict).map_err(io::Error::other)
}
pub fn read_learning(bytes: &[u8]) -> io::Result<Vec<Learning>> {
    let text = std::str::from_utf8(bytes).map_err(io::Error::other)?;
    Learning::parse_all(text).ok_or_else(|| io::Error::other("学习记录格式无效"))
}
pub fn encode_learning(items: &[Learning]) -> io::Result<Vec<u8>> {
    if items.len() > 2048 {
        return Err(io::Error::other("学习记录超过容量上限"));
    }
    let mut result = String::with_capacity(20 + items.len() * 20);
    result.push_str("# Modian learning 1\n");
    for r in items {
        if !matches!(r.action, 'P' | 'A' | 'H') || !valid_entry(&r.code, &r.word) {
            return Err(io::Error::other("学习记录格式无效"));
        }
        result.push(r.action);
        result.push('\t');
        result.push_str(&r.code);
        result.push('\t');
        result.push_str(&r.word);
        result.push('\n');
    }
    if result.len() > LEARN_LIMIT {
        return Err(io::Error::other("学习记录超过容量上限"));
    }
    Ok(result.into_bytes())
}
pub fn update_learning(
    root: &Path,
    table: usize,
    changes: &[Learning],
) -> io::Result<Vec<Learning>> {
    let _lock = try_lock(root)?;
    let path = root.join(LEARN_FILES[table.min(1)]);
    merge_learning(&path, changes.iter())
}

fn merge_learning<'a>(
    path: &Path,
    changes: impl Iterator<Item = &'a Learning>,
) -> io::Result<Vec<Learning>> {
    let raw = optional(path, LEARN_LIMIT)?;
    let mut entries = read_learning(&raw)?;
    let mut changed = false;
    for c in changes {
        changed = true;
        c.apply(&mut entries)
    }
    if changed && !(raw.is_empty() && entries.is_empty()) {
        let encoded = encode_learning(&entries)?;
        if encoded != raw {
            replace_file(path, &encoded, Writer::Input)?;
        }
    }
    Ok(entries)
}

pub struct ProfileStore {
    root: PathBuf,
    config: Stamp,
    history: Option<(usize, Stamp)>,
    pending: [Vec<Learning>; 2],
}
impl ProfileStore {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            config: Stamp::default(),
            history: None,
            pending: Default::default(),
        }
    }
    pub fn config(&mut self) -> io::Result<Option<Options>> {
        let path = self.root.join(PROFILE);
        let now = stamp(&path)?;
        if self.config == now {
            return Ok(None);
        }
        let opt = read_options(&optional(&path, PROFILE_LIMIT)?, false)?;
        self.config = now;
        Ok(Some(opt))
    }
    pub fn learned(&mut self, table: usize) -> io::Result<Option<Vec<Learning>>> {
        let table = table.min(1);
        if self.history.is_some_and(|(previous, _)| previous != table) {
            // The engine clears learned rows on a table switch, even if reading
            // the new table fails. Going back must then reload the old table.
            self.history = None;
        }
        // A settings change can switch tables while a previous write is pending.
        let _ = self.flush_table(1 - table);
        if !self.pending[table].is_empty() {
            return self.apply(table, &[]).map(Some);
        }
        let path = self.root.join(LEARN_FILES[table]);
        let now = stamp(&path)?;
        if self.history == Some((table, now)) {
            return Ok(None);
        }
        let items = read_learning(&optional(&path, LEARN_LIMIT)?)?;
        self.history = Some((table, now));
        Ok(Some(items))
    }
    pub fn apply(&mut self, table: usize, updates: &[Learning]) -> io::Result<Vec<Learning>> {
        let table = table.min(1);
        let pending = &mut self.pending[table];
        let attempt = (|| -> io::Result<_> {
            let _lock = try_lock(&self.root)?;
            let path = self.root.join(LEARN_FILES[table]);
            let rows = merge_learning(&path, pending.iter().chain(updates))?;
            // The caller installs these rows immediately. Capture the stamp before
            // releasing the writer lock, or the next writer's change could be missed.
            self.history = stamp(&path).ok().map(|now| (table, now));
            Ok(rows)
        })();
        match attempt {
            Ok(rows) => {
                pending.clear();
                Ok(rows)
            }
            Err(e)
                if (sharing_violation(&e) || e.kind() == io::ErrorKind::WouldBlock)
                    && pending.len() + updates.len() <= MAX_PENDING
                    && updates.iter().all(|c| {
                        matches!(c.action, 'P' | 'A' | 'H' | 'R') && valid_entry(&c.code, &c.word)
                    }) =>
            {
                // Retry only busy file operations. Never wait in the input
                // thread or replay a successful batch after a later failed refresh.
                pending.extend_from_slice(updates);
                Err(io::ErrorKind::WouldBlock.into())
            }
            Err(e) => Err(e),
        }
    }
    fn flush_table(&mut self, table: usize) -> io::Result<()> {
        if !self.pending[table].is_empty() {
            update_learning(&self.root, table, &self.pending[table])?;
            self.pending[table].clear();
            if self.history.is_some_and(|(cached, _)| cached == table) {
                self.history = None;
            }
        }
        Ok(())
    }
    pub fn flush_pending(&mut self) -> io::Result<()> {
        let first = self.flush_table(0);
        let second = self.flush_table(1);
        first.and(second)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_root() -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "modian-test-{}-{:?}-{}",
            std::process::id(),
            std::thread::current().id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        root
    }
    fn cleanup(root: &Path) {
        for name in [PROFILE, LEARN_FILES[0], LEARN_FILES[1], "learning.lock"] {
            let file = root.join(name);
            if file.exists() {
                fs::remove_file(file).unwrap();
            }
        }
        fs::remove_dir(root).unwrap();
    }

    #[test]
    #[ignore = "manual stress test of 1250 atomic replacements in temporary folders"]
    fn sustained_learning_writes() {
        for _ in 0..5 {
            let root = test_root();
            let mut store = ProfileStore::new(root.clone());
            let result = (0..250).try_for_each(|i| -> io::Result<()> {
                let word = if i % 2 == 0 { "alpha" } else { "beta" };
                let rows = [Learning::new('P', "ab", word)];
                match store.apply(0, &rows) {
                    Ok(saved) => assert_eq!(saved, rows),
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        // Exercise the same pending queue as the service. Do
                        // not resubmit the change or skip a failed write.
                        let start = std::time::Instant::now();
                        loop {
                            match store.learned(0) {
                                Err(e)
                                    if e.kind() == io::ErrorKind::WouldBlock
                                        && start.elapsed()
                                            < std::time::Duration::from_millis(500) =>
                                {
                                    std::thread::sleep(std::time::Duration::from_millis(2));
                                }
                                r => {
                                    assert_eq!(r?, Some(rows.to_vec()));
                                    break;
                                }
                            }
                        }
                    }
                    Err(e) => return Err(e),
                }
                assert_eq!(store.learned(0)?, None);
                Ok(())
            });
            let fresh = ProfileStore::new(root.clone()).learned(0);
            cleanup(&root);
            result.unwrap();
            assert_eq!(fresh.unwrap(), Some(vec![Learning::new('P', "ab", "beta")]));
        }
    }

    #[cfg(windows)]
    #[test]
    fn only_defer_rename_for_a_replaceable_file() {
        let root = test_root();
        let path = root.join(LEARN_FILES[0]);
        use platform::busy_target;
        use windows_sys::Win32::Foundation::ERROR_ACCESS_DENIED;
        let denied = io::Error::from_raw_os_error(ERROR_ACCESS_DENIED as i32);
        assert!(!busy_target(&root, &denied));
        assert!(!busy_target(&path, &denied));
        let original = b"# Modian learning 1\n";
        fs::write(&path, original).unwrap();
        assert!(busy_target(&path, &denied));
        assert!(!busy_target(&path, &io::ErrorKind::InvalidInput.into()));
        let permissions = fs::metadata(&path).unwrap().permissions();
        let mut read_only = permissions.clone();
        read_only.set_readonly(true);
        fs::set_permissions(&path, read_only).unwrap();
        assert!(!busy_target(&path, &denied));
        let mut store = ProfileStore::new(root.clone());
        let err = store
            .apply(0, &[Learning::new('A', "ab", "test")])
            .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(fs::read(&path).unwrap(), original);
        fs::set_permissions(&path, permissions).unwrap();
        store.flush_pending().unwrap();
        assert_eq!(fs::read(&path).unwrap(), original);
        cleanup(&root);
    }

    #[test]
    fn simultaneous_profiles_and_separate_tables() {
        let root = test_root();
        let lock = try_lock(&root).unwrap();
        assert!(try_lock(&root).is_err());
        drop(lock);
        let mut a = ProfileStore::new(root.clone());
        let mut b = ProfileStore::new(root.clone());
        assert!(a.config().unwrap().is_none());
        atomic_write(&root.join(PROFILE), b"@mode=1\n").unwrap();
        assert_eq!(a.config().unwrap().unwrap().mode, 1);
        assert!(a.config().unwrap().is_none());
        let word = Learning::new('P', "khlg", "跨国");
        a.apply(0, std::slice::from_ref(&word)).unwrap();
        assert_eq!(b.learned(0).unwrap(), Some(vec![word]));
        assert_eq!(b.learned(1).unwrap(), Some(vec![]));
        b.apply(0, &[Learning::new('R', "khlg", "跨国")]).unwrap();
        assert_eq!(a.learned(0).unwrap(), Some(vec![]));
        cleanup(&root);
    }

    #[test]
    fn fresh_stamps_and_failed_table_switches() {
        let root = test_root();
        let mut store = ProfileStore::new(root.clone());
        let file = root.join(PROFILE);
        atomic_write(&file, b"@mode=1\n").unwrap();
        let time = fs::metadata(&file).unwrap().modified().unwrap();
        assert_eq!(store.config().unwrap().unwrap().mode, 1);
        atomic_write(&file, b"@mode=2\n").unwrap();
        OpenOptions::new()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(time)
            .unwrap();
        assert_eq!(store.config().unwrap().unwrap().mode, 2);

        let word = Learning::new('A', "khlg", "示例");
        let rows = store.apply(0, std::slice::from_ref(&word)).unwrap();
        assert_eq!(store.learned(0).unwrap(), None);
        let path = root.join(LEARN_FILES[0]);
        let written = stamp(&path).unwrap();
        store.apply(0, &[word]).unwrap();
        assert_eq!(stamp(&path).unwrap(), written);
        atomic_write(&root.join(LEARN_FILES[1]), b"bad").unwrap();
        assert!(store.learned(1).is_err());
        assert_eq!(store.learned(0).unwrap(), Some(rows));
        assert!(
            store
                .apply(0, &[Learning::new('A', "bad", "x\ny")])
                .is_err()
        );
        assert_eq!(stamp(&path).unwrap(), written);
        cleanup(&root);
    }

    #[test]
    fn busy_writes_retry_in_order_and_do_not_cross_tables_or_replay() {
        let root = test_root();
        let mut store = ProfileStore::new(root.clone());
        let first = Learning::new('A', "khlg", "第一");
        let second = Learning::new('H', "khlg", "第二");
        let other = Learning::new('A', "wqvb", "另一表");
        let outside = Learning::new('P', "ab", "其他");
        let lock = try_lock(&root).unwrap();
        for (table, change) in [(0, &first), (1, &other), (0, &second)] {
            assert_eq!(
                store
                    .apply(table, std::slice::from_ref(change))
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::WouldBlock
            );
        }
        assert!(store.flush_pending().is_err());
        drop(lock);

        update_learning(&root, 0, std::slice::from_ref(&outside)).unwrap();
        assert_eq!(
            store.learned(0).unwrap(),
            Some(vec![second, first, outside])
        );
        assert_eq!(store.learned(0).unwrap(), None);
        assert_eq!(store.learned(1).unwrap(), Some(vec![other]));
        let removed = update_learning(&root, 0, &[Learning::new('R', "khlg", "第一")]).unwrap();
        store.flush_pending().unwrap();
        assert_eq!(store.learned(0).unwrap(), Some(removed));

        let lock = try_lock(&root).unwrap();
        let last = Learning::new('A', "aa", "结束");
        assert!(store.apply(1, std::slice::from_ref(&last)).is_err());
        drop(lock);
        store.flush_pending().unwrap();
        assert_eq!(store.learned(1).unwrap().unwrap()[0], last);
        cleanup(&root);
    }

    #[test]
    fn pending_capacity_never_evicts_earlier_user_changes() {
        let root = test_root();
        let mut store = ProfileStore::new(root.clone());
        let lock = try_lock(&root).unwrap();
        let batch: Vec<_> = (0..MAX_PENDING)
            .map(|i| Learning::new('A', "ab", &format!("word{i}")))
            .collect();
        assert_eq!(
            store.apply(0, &batch).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        let extra = Learning::new('A', "ab", "extra");
        assert_ne!(
            store
                .apply(0, std::slice::from_ref(&extra))
                .unwrap_err()
                .kind(),
            io::ErrorKind::WouldBlock
        );
        drop(lock);
        let rows = store.apply(0, std::slice::from_ref(&extra)).unwrap();
        assert_eq!(rows[0], extra);
        assert!(rows[1..].iter().eq(batch.iter().rev()));
        assert_eq!(store.learned(0).unwrap(), None);
        cleanup(&root);
    }
}

#[cfg(all(test, unix))]
mod unix_tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn private_regular_files_only() {
        let root = std::env::temp_dir().join(format!("md-file-{}", std::process::id()));
        let guard = try_lock(&root).unwrap();
        let file = root.join(PROFILE);
        atomic_write(&file, b"1234").unwrap();
        assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o077, 0);
        assert!(read_bytes(&file, 3).is_err());
        let link = root.join("ptr");
        symlink(&file, &link).unwrap();
        assert!(read_bytes(&link, 4).is_err());
        assert!(atomic_write(&link, b"x").is_err());
        assert_eq!(read_bytes(&file, 4).unwrap(), b"1234");
        assert!(!regular(&link).unwrap());
        assert!(!directory(&file).unwrap());
        drop(guard);
        for p in [file, link, root.join("learning.lock")] {
            fs::remove_file(p).unwrap();
        }
        fs::remove_dir(root).unwrap();
    }
}
