//! Native services shared by the input method and the standalone Studio.
use crate::store;
use modian_core::{Clock, Options, Services};
use std::{
    ffi::{CStr, c_char},
    io,
    path::PathBuf,
};

unsafe extern "C" {
    fn md_traditional(input: *const u8, length: usize) -> *mut c_char;
    fn md_legacy() -> *const c_char;
}

pub const SETTINGS_KEY: usize = 768 + b'P' as usize; // Control + Shift + P
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub fn services() -> Services {
    Services { clock, traditional }
}

fn clock() -> Option<Clock> {
    // SAFETY: localtime_r initialises tm on success, with no shared C buffer.
    let mut t = std::mem::MaybeUninit::uninit();
    let t = unsafe {
        let now = libc::time(std::ptr::null_mut());
        if libc::localtime_r(&now, t.as_mut_ptr()).is_null() {
            return None;
        }
        t.assume_init()
    };
    Some(Clock {
        year: (t.tm_year + 1900) as u16,
        month: (t.tm_mon + 1) as u16,
        day: t.tm_mday as u16,
        hour: t.tm_hour as u16,
        minute: t.tm_min as u16,
        second: t.tm_sec as u16,
        weekday: t.tm_wday as u16,
    })
}

fn traditional(text: &str) -> String {
    // SAFETY: the bridge reads just the borrowed UTF-8 bytes and returns strdup.
    unsafe {
        let ptr = md_traditional(text.as_ptr(), text.len());
        if ptr.is_null() {
            return text.to_owned();
        }
        let result = CStr::from_ptr(ptr).to_string_lossy().into_owned();
        libc::free(ptr.cast());
        result
    }
}

pub fn user_root() -> io::Result<PathBuf> {
    let root = std::env::home_dir()
        .ok_or_else(|| io::Error::other("缺少用户目录"))?
        .join("Library/Application Support/ModianWubi");
    initialize(&root, || {
        // SAFETY: the immutable migration string is retained by the host.
        unsafe { CStr::from_ptr(md_legacy()) }
            .to_string_lossy()
            .into_owned()
    })?;
    Ok(root)
}

fn initialize(root: &std::path::Path, legacy: impl FnOnce() -> String) -> io::Result<()> {
    let path = root.join(store::PROFILE);
    if !path.try_exists()? {
        let _guard = store::try_lock(root)?;
        if !path.try_exists()? {
            let mut o = Options::parse(&legacy(), false).unwrap_or_default();
            o.key_settings = SETTINGS_KEY;
            store::atomic_write(&path, o.serialize(true).as_bytes())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migration_preserves_the_old_appearance_and_never_overwrites_existing_data() {
        let root = std::env::temp_dir().join(format!("modian-legacy-{}", std::process::id()));
        let legacy = "@skin=7\n@fontSize=14\n@pageSize=5\n@vertical=0\n@table=1\n";
        initialize(&root, || legacy.to_owned()).unwrap();
        let original = std::fs::read(root.join(store::PROFILE)).unwrap();
        let o = store::read_options(&original, true).unwrap();
        assert_eq!(
            (
                o.skin,
                o.font_size,
                o.page_size,
                o.vertical,
                o.table,
                o.key_settings
            ),
            (7, 14, 5, false, 1, SETTINGS_KEY)
        );
        initialize(&root, || panic!("legacy defaults read twice")).unwrap();
        assert_eq!(std::fs::read(root.join(store::PROFILE)).unwrap(), original);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn system_services() {
        assert!(clock().is_some_and(|c| c.year > 2020 && c.weekday < 7));
        assert_eq!(traditional("中国"), "中國");
    }
}
