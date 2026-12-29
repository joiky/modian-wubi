//! Only the OS boundary lives here. Both platforms render the same Studio.
use eframe::egui::{Context, FontData};
use std::{
    ffi::{CStr, CString, OsStr, c_char},
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicU32, Ordering},
    },
};

pub const TITLE: &str = "墨点五笔 · 设置";
pub type Outcome<T> = Result<T, String>;
pub enum Kind {
    Words,
    Scheme,
    Archive,
}

unsafe extern "C" {
    fn md_studio_listen(show: extern "C" fn(u32));
    fn md_reopen(page: u32) -> bool;
    #[cfg(not(test))]
    fn md_notify_saved();
    fn md_alert(message: *const c_char, confirm: bool) -> bool;
    fn md_pick(extension: *const c_char, save: bool) -> *mut c_char;
    fn md_system_font(len: *mut usize) -> *const u8;
    fn md_source_state() -> i32;
    fn md_open_keyboard();
    #[cfg(feature = "visual-tests")]
    fn md_hide_gallery();
}

static CONTEXT: OnceLock<Context> = OnceLock::new();
static PAGE: AtomicU32 = AtomicU32::new(0);

extern "C" fn show(page: u32) {
    PAGE.store(page, Ordering::Release);
    if let Some(ctx) = CONTEXT.get() {
        ctx.request_repaint();
    }
}
pub fn bind(ctx: &Context) {
    CONTEXT.get_or_init(|| ctx.clone());
}
pub fn pending() -> u32 {
    PAGE.swap(0, Ordering::AcqRel)
}
pub fn init() {
    unsafe { md_studio_listen(show) }
}
pub fn reopen(page: u32) -> bool {
    unsafe { md_reopen(page) }
}
pub fn keyboard() {
    unsafe { md_open_keyboard() }
}
#[cfg(not(test))]
pub fn saved() {
    unsafe { md_notify_saved() }
}
#[cfg(feature = "visual-tests")]
pub fn hide_gallery() {
    unsafe { md_hide_gallery() }
}
pub fn reveal(path: &Path) -> Outcome<()> {
    std::process::Command::new("/usr/bin/open")
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn dialog(text: &str, confirm: bool) -> bool {
    let msg = CString::new(text.replace('\0', "�")).unwrap();
    // SAFETY: all modal AppKit calls run on the event thread and copy the string.
    unsafe { md_alert(msg.as_ptr(), confirm) }
}
pub fn confirm(text: &str) -> bool {
    dialog(text, true)
}
pub fn alert(text: &str) {
    dialog(text, false);
}

pub fn pick(kind: Kind, save: bool) -> Outcome<Option<PathBuf>> {
    let ext = match kind {
        Kind::Words => c"tsv",
        Kind::Scheme => c"mdpref",
        Kind::Archive => c"mdwb",
    };
    // SAFETY: NULL is cancellation. The caller owns and frees the strdup result.
    unsafe {
        let ptr = md_pick(ext.as_ptr(), save);
        if ptr.is_null() {
            return Ok(None);
        }
        let path = PathBuf::from(OsStr::from_bytes(CStr::from_ptr(ptr).to_bytes()));
        libc::free(ptr.cast());
        Ok(Some(path))
    }
}

// Avoid cloning a large TTC separately for each weight and each egui context.
pub fn chinese_fonts() -> Outcome<(Arc<FontData>, Arc<FontData>)> {
    static FACES: OnceLock<(Arc<FontData>, Arc<FontData>)> = OnceLock::new();
    if let Some(pair) = FACES.get() {
        return Ok(pair.clone());
    }
    let mut len = 0;
    // SAFETY: the immutable CoreText font mapping lives until process exit.
    let ptr = unsafe { md_system_font(&mut len) };
    if ptr.is_null() || len == 0 {
        return Err("无法加载 macOS 简体中文字体。".into());
    }
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    let mut regular = None;
    let mut bold = None;
    for index in 0..ttf_parser::fonts_in_collection(bytes).unwrap_or(1) {
        let Ok(face) = ttf_parser::Face::parse(bytes, index) else {
            continue;
        };
        if face.glyph_index('墨').is_none() {
            continue;
        }
        let name = face
            .names()
            .into_iter()
            .filter(|n| n.name_id == ttf_parser::name_id::POST_SCRIPT_NAME)
            .find_map(|n| n.to_string())
            .unwrap_or_default();
        let mut font = FontData::from_static(bytes);
        font.index = index;
        if name == "PingFangSC-Semibold"
            || name == "STHeitiSC-Medium"
            || name == "HiraginoSansGB-W6"
        {
            bold = Some(Arc::new(font));
        } else if regular.is_none()
            || matches!(
                name.as_str(),
                "PingFangSC-Regular" | "STHeitiSC-Light" | "HiraginoSansGB-W3"
            )
        {
            regular = Some(Arc::new(font));
        }
    }
    let cn = regular.ok_or("系统字体缺少简体中文字符。")?;
    let strong = bold.unwrap_or_else(|| cn.clone());
    Ok(FACES.get_or_init(|| (cn, strong)).clone())
}

pub mod setup {
    use super::*;
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum Status {
        New,
        Disabled,
        Installed,
    }
    pub fn status() -> Status {
        if cfg!(test) {
            return Status::Installed;
        }
        match unsafe { md_source_state() } {
            2 => Status::Installed,
            1 => Status::Disabled,
            _ => Status::New,
        }
    }
    pub fn notices() -> Outcome<String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let dir = exe
            .parent()
            .and_then(Path::parent)
            .ok_or("找不到应用资源")?
            .join("Resources");
        let mut all = String::new();
        for name in [
            "LICENSE",
            "NOTICE.txt",
            "LICENSE.jidian.txt",
            "LICENSE.wubi98.txt",
            "LICENSE.pinyin.txt",
            "AUTHORS.pinyin.txt",
        ] {
            all.push_str(name);
            all.push('\n');
            all.push_str(&std::fs::read_to_string(dir.join(name)).map_err(|e| e.to_string())?);
            all.push_str("\n\n");
        }
        Ok(all)
    }
}
