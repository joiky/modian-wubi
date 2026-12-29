//! Profile I/O is local, size-limited and never waits for another input thread.
use crate::wide;
use modian_core::{Learning, Options, PROFILE_LIMIT};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use windows_sys::Win32::Storage::FileSystem::*;

pub const LEARN_LIMIT: usize = 512 * 1024;
pub const LEARN_FILES: [&str; 2] = ["learning.tsv", "learning98.tsv"];
pub const PROFILE: &str = "profile.tsv";
#[derive(Debug, Default, Clone, Copy, Eq, PartialEq)]
pub struct Stamp {
    time: u64,
    size: u64,
}
fn safe(meta: &fs::Metadata) -> bool {
    meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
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
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_file() && safe(&m) => Ok(Stamp {
            time: m.last_write_time(),
            size: m.len(),
        }),
        Ok(_) => Err(io::Error::other("拒绝读取链接或目录")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Stamp::default()),
        Err(e) => Err(e),
    }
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
    let dir = path.parent().ok_or_else(|| io::Error::other("路径无效"))?;
    if !directory(dir)? {
        return Err(io::Error::other("目标目录不是普通目录"));
    }
    if path.try_exists()? && !regular(path)? {
        return Err(io::Error::other("目标文件不是普通文件"));
    }
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let mut attempt = 0;
    let (tmp, mut f) = loop {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let tmp = dir.join(format!(".modian-{}-{id}.tmp", std::process::id()));
        match File::create_new(&tmp) {
            Ok(f) => break (tmp, f),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && attempt < 8 => attempt += 1,
            Err(e) => return Err(e),
        }
    };
    let result = (|| {
        f.write_all(bytes)?;
        f.flush()?;
        drop(f);
        if unsafe {
            MoveFileExW(
                wide(&tmp).as_ptr(),
                wide(path).as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}
pub fn try_lock(dir: &Path) -> io::Result<File> {
    if !dir.try_exists()? {
        fs::create_dir_all(dir)?;
    }
    if !directory(dir)? {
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
    let mut result = "# Modian learning 1\n".to_string();
    for r in items {
        result.push_str(&r.line());
        result.push('\n');
    }
    if result.len() > LEARN_LIMIT || items.len() > 2048 {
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
    let mut entries = read_learning(&optional(&path, LEARN_LIMIT)?)?;
    for c in changes {
        c.apply(&mut entries)
    }
    atomic_write(&path, &encode_learning(&entries)?)?;
    Ok(entries)
}

pub struct ProfileStore {
    root: PathBuf,
    config: Stamp,
    history: Option<(usize, Stamp)>,
}
impl ProfileStore {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            config: Stamp::default(),
            history: None,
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
        let path = self.root.join(LEARN_FILES[table.min(1)]);
        let now = stamp(&path)?;
        if self.history == Some((table, now)) {
            return Ok(None);
        }
        let items = read_learning(&optional(&path, LEARN_LIMIT)?)?;
        self.history = Some((table, now));
        Ok(Some(items))
    }
    pub fn apply(&mut self, table: usize, updates: &[Learning]) -> io::Result<Vec<Learning>> {
        let result = update_learning(&self.root, table, updates)?;
        self.history = None;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn simultaneous_profiles_and_separate_tables() {
        let root = std::env::temp_dir().join(format!(
            "modian-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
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
        for name in [PROFILE, LEARN_FILES[0], "learning.lock"] {
            fs::remove_file(root.join(name)).unwrap();
        }
        fs::remove_dir(root).unwrap();
    }
}
