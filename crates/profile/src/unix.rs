//! POSIX adapters for the shared, non-blocking profile store.
use super::*;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};

pub(super) fn sharing_violation(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::ResourceBusy
}

pub fn regular(path: &Path) -> io::Result<bool> {
    Ok(fs::symlink_metadata(path)?.is_file())
}

pub fn directory(path: &Path) -> io::Result<bool> {
    Ok(fs::symlink_metadata(path)?.is_dir())
}

pub fn stamp(path: &Path) -> io::Result<Stamp> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_file() => Ok(Stamp {
            time: (m.mtime() as u64)
                .wrapping_mul(1_000_000_000)
                .wrapping_add(m.mtime_nsec() as u64),
            size: m.size(),
            index: m.ino(),
            volume: m.dev() as u32,
        }),
        Ok(_) => Err(io::Error::other("拒绝读取链接或目录")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Stamp::default()),
        Err(e) => Err(e),
    }
}

pub fn read_bytes(path: &Path, limit: usize) -> io::Result<Vec<u8>> {
    let f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let meta = f.metadata()?;
    if !meta.is_file() || meta.len() > limit as u64 {
        return Err(io::Error::other("文件超长或不是普通文件"));
    }
    let mut data = Vec::with_capacity(meta.len() as usize);
    f.take(limit as u64 + 1).read_to_end(&mut data)?;
    if data.len() > limit {
        return Err(io::Error::other("文件过大"));
    }
    Ok(data)
}

pub fn try_lock(dir: &Path) -> io::Result<File> {
    if !dir.try_exists()? {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)?;
    }
    if !directory(dir)? {
        return Err(io::Error::other("个人设置目录不能是链接"));
    }
    let f = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(dir.join("learning.lock"))?;
    if !f.metadata()?.is_file() {
        return Err(io::Error::other("无效的锁文件"));
    }
    f.try_lock().map_err(|e| match e {
        fs::TryLockError::WouldBlock => {
            io::Error::new(io::ErrorKind::ResourceBusy, "设置正在写入，请重试")
        }
        fs::TryLockError::Error(other) => other,
    })?;
    Ok(f)
}

pub fn atomic_write(path: &Path, data: &[u8]) -> io::Result<()> {
    replace_file(path, data, Writer::Editor)
}

pub(super) fn replace_file(path: &Path, data: &[u8], writer: Writer) -> io::Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::other("目标目录无效"))?;
    if !directory(dir)? {
        return Err(io::Error::other("目标目录不是普通目录"));
    }
    match regular(path) {
        Ok(true) => (),
        Ok(false) => return Err(io::Error::other("拒绝覆盖链接或目录")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => (),
        Err(e) => return Err(e),
    }
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    let (tmp, mut f) = loop {
        let n = SERIAL.fetch_add(1, Ordering::Relaxed);
        let tmp = dir.join(format!(".modian-{}-{n}.tmp", std::process::id()));
        match OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&tmp)
        {
            Ok(f) => break (tmp, f),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let result = (|| {
        f.write_all(data)?;
        if matches!(writer, Writer::Editor) {
            f.sync_data()?;
        }
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
