use super::*;
use std::os::windows::{
    ffi::OsStrExt,
    fs::{MetadataExt, OpenOptionsExt},
    io::AsRawHandle,
};
fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain(Some(0)).collect()
}
use windows_sys::Win32::{
    Foundation::{ERROR_ACCESS_DENIED, ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION},
    Storage::FileSystem::*,
};

fn safe(meta: &fs::Metadata) -> bool {
    meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
}
pub(super) fn sharing_violation(error: &io::Error) -> bool {
    matches!(
        error.raw_os_error().map(|n| n as u32),
        Some(ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION)
    )
}
// Windows may report ACCESS_DENIED instead of a sharing violation during
// rapid replacements. Only defer a failed rename if the existing file is
// regular, writable and permits a normal delete-access handle (or is busy).
// Opening the handle does not modify the file or override a sharing lock.
pub(super) fn busy_target(path: &Path, error: &io::Error) -> bool {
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
pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    // The editor can briefly back off on contention. The input service below
    // only yields its current timeslice and defers busy batches instead.
    replace_file(path, bytes, Writer::Editor)
}
pub(super) fn replace_file(path: &Path, bytes: &[u8], writer: Writer) -> io::Result<()> {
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
