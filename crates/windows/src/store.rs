//! Profile I/O is local, size-limited and never waits for another input thread.
use crate::wide;
use modian_core::{Learning, Options, PROFILE_LIMIT, valid_entry};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    os::windows::io::AsRawHandle,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use windows_sys::Win32::{
    Foundation::{ERROR_ACCESS_DENIED, ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION},
    Storage::FileSystem::*,
};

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
fn safe(meta: &fs::Metadata) -> bool {
    meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
}
fn sharing_violation(error: &io::Error) -> bool {
    matches!(
        error.raw_os_error().map(|n| n as u32),
        Some(ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION)
    )
}
// Windows may report ACCESS_DENIED instead of a sharing violation during
// rapid replacements. Only defer a failed rename if the existing file is
// regular, writable and permits a normal delete-access handle (or is busy).
// Opening the handle does not modify the file or override a sharing lock.
fn busy_target(path: &Path, error: &io::Error) -> bool {
    if error.raw_os_error() != Some(ERROR_ACCESS_DENIED as i32)
        || !fs::symlink_metadata(path)
            .is_ok_and(|m| m.is_file() && safe(&m) && !m.permissions().readonly())
    {
        return false;
    }
    match OpenOptions::new()
        .access_mode(DELETE | FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
    {
        Ok(_) => true,
        Err(e) => sharing_violation(&e),
    }
}
pub fn regular(p: &Path) -> io::Result<bool> {
    let m = fs::symlink_metadata(p)?;
    Ok(safe(&m) && m.is_file())
}
pub fn directory(p: &Path) -> io::Result<bool> {
    let m = fs::symlink_metadata(p)?;
    Ok(safe(&m) && m.is_dir())
}
pub fn stamp(path: &Path) -> io::Result<Stamp> {
    // Two consecutive atomic replacements may have the same length and timestamp.
    // Include the file identity so even that case invalidates the cache.
    let file = match OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
    {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Stamp::default()),
        Err(e) => return Err(e),
    };
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the file owns this handle and info is writable for the duration of the call.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if info.dwFileAttributes & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_DIRECTORY) != 0 {
        return Err(io::Error::other("拒绝读取链接或目录"));
    }
    let pair = |hi: u32, lo: u32| (u64::from(hi) << 32) | u64::from(lo);
    Ok(Stamp {
        time: pair(
            info.ftLastWriteTime.dwHighDateTime,
            info.ftLastWriteTime.dwLowDateTime,
        ),
        size: pair(info.nFileSizeHigh, info.nFileSizeLow),
        index: pair(info.nFileIndexHigh, info.nFileIndexLow),
        volume: info.dwVolumeSerialNumber,
    })
}
pub fn read_bytes(path: &Path, limit: usize) -> io::Result<Vec<u8>> {
    let file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || !safe(&meta) || meta.len() > limit as u64 {
        return Err(io::Error::other("文件超长或不是普通文件"));
    }
    let mut buf = Vec::with_capacity(meta.len() as usize);
    file.take(limit as u64 + 1).read_to_end(&mut buf)?;
    if buf.len() > limit {
        return Err(io::Error::other("文件过大"));
    }
    Ok(buf)
}
pub fn optional(path: &Path, limit: usize) -> io::Result<Vec<u8>> {
    match read_bytes(path, limit) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        r => r,
    }
}
pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    // The editor can briefly back off on contention. The input service below
    // only yields its current timeslice and defers busy batches instead.
    replace_file(path, bytes, Writer::Editor)
}
#[derive(Clone, Copy)]
enum Writer {
    Editor,
    Input,
}
fn replace_file(path: &Path, bytes: &[u8], writer: Writer) -> io::Result<()> {
    let dir = path.parent().ok_or_else(|| io::Error::other("路径无效"))?;
    if !directory(dir)? {
        return Err(io::Error::other("目标目录不是普通目录"));
    }
    match regular(path) {
        Ok(true) => (),
        Ok(false) => return Err(io::Error::other("目标文件不是普通文件")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => (),
        Err(e) => return Err(e),
    }
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let mut attempt = 0;
    let (tmp, mut f) = loop {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let tmp = dir.join(format!(".modian-{}-{id}.tmp", std::process::id()));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .open(&tmp)
        {
            Ok(f) => break (tmp, f),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && attempt < 8 => attempt += 1,
            Err(e) => return Err(e),
        }
    };
    let result = (|| {
        f.write_all(bytes)?;
        f.flush()?;
        // The temporary handle allows renames. Keep it open through the move
        // so close notifications cannot race the replace step.
        let from = wide(&tmp);
        let to = wide(path);
        let mut retries = 0;
        loop {
            // SAFETY: both paths are NUL-terminated and remain live for the call.
            if unsafe {
                MoveFileExW(
                    from.as_ptr(),
                    to.as_ptr(),
                    MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
                )
            } != 0
            {
                return Ok(());
            }
            let err = io::Error::last_os_error();
            // A file can briefly be in use. Retry just the rename, without
            // rewriting the data or removing the target.
            if retries == 3
                || (err.kind() != io::ErrorKind::PermissionDenied && !sharing_violation(&err))
            {
                if matches!(writer, Writer::Input) && busy_target(path, &err) {
                    return Err(io::ErrorKind::WouldBlock.into());
                }
                return Err(err);
            }
            retries += 1;
            match writer {
                Writer::Editor => std::thread::sleep(std::time::Duration::from_millis(2)),
                Writer::Input => std::thread::yield_now(),
            }
        }
    })();
    drop(f);
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}
pub fn try_lock(dir: &Path) -> io::Result<File> {
    let valid = match directory(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            fs::create_dir_all(dir)?;
            directory(dir)?
        }
        result => result?,
    };
    if !valid {
        return Err(io::Error::other("个人设置目录不能是链接"));
    }
    let f = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(dir.join("learning.lock"))?;
    if !safe(&f.metadata()?) {
        return Err(io::Error::other("无效的锁文件"));
    }
    Ok(f)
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

    #[test]
    fn only_defer_rename_for_a_replaceable_file() {
        let root = test_root();
        let path = root.join(LEARN_FILES[0]);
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
