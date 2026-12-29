//! Small, native Windows adapters for the Rust settings app.
use eframe::egui;
use modian_windows::{CURRENT, NAME, TipId, known_folder, wide};
use std::{
    ffi::OsString,
    io,
    os::windows::ffi::OsStringExt,
    path::PathBuf,
    ptr::null_mut,
    sync::{
        OnceLock,
        atomic::{AtomicU32, Ordering},
    },
};
use windows_sys::Win32::{
    Foundation::*,
    System::{LibraryLoader::*, SystemInformation::*, Threading::*},
    UI::{Controls::Dialogs::*, Shell::*, WindowsAndMessaging::*},
};

pub const TITLE: &str = "墨点五笔 · 设置";
pub type Outcome<T> = Result<T, String>;
pub fn last() -> String {
    io::Error::last_os_error().to_string()
}
pub fn windows_dir() -> Outcome<PathBuf> {
    known_folder(&FOLDERID_Windows).map_err(|e| e.to_string())
}
pub fn init() {
    // Avoid looking for optional DLLs in the working directory.
    unsafe {
        SetDefaultDllDirectories(
            LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_APPLICATION_DIR,
        );
    }
}
pub fn supported() -> bool {
    let (mut process, mut native) = (0, 0);
    cfg!(target_arch = "x86_64")
        && unsafe { IsWow64Process2(GetCurrentProcess(), &mut process, &mut native) != 0 }
        && native == IMAGE_FILE_MACHINE_AMD64
}
// input.dll exposes LAYOUTORTIPPROFILE without a public import library.
#[repr(C)]
#[derive(Clone, Copy)]
struct InputProfile {
    kind: u32,
    language: u16,
    class: windows::core::GUID,
    profile: windows::core::GUID,
    category: windows::core::GUID,
    substitute: u32,
    flags: u32,
    id: [u16; 260],
}
impl InputProfile {
    fn matches(&self, tip: TipId) -> bool {
        self.kind == 1
            && self.language == 0x0804
            && self.class == windows::core::GUID::from_u128(tip.class)
            && self.profile == windows::core::GUID::from_u128(tip.profile)
    }
}
type ListProfiles =
    unsafe extern "system" fn(*const u16, *const u16, *const u16, *mut InputProfile, u32) -> u32;
type SetProfile = unsafe extern "system" fn(*const u16, u32) -> i32;

fn list_profiles(list: ListProfiles) -> Outcome<Vec<InputProfile>> {
    // SAFETY: null paths select the current user. Bound the allocation and
    // only expose records actually written by EnumEnabledLayoutOrTip.
    unsafe {
        let n = list(
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            null_mut(),
            0,
        );
        if !(1..=1024).contains(&n) {
            return Err("无法读取当前账户的输入法列表。".into());
        }
        let mut entries = vec![std::mem::zeroed::<InputProfile>(); n as usize];
        let count = list(
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            entries.as_mut_ptr(),
            n,
        );
        if count == 0 || count > n {
            return Err("当前输入法列表已改变，请重试。".into());
        }
        entries.truncate(count as usize);
        Ok(entries)
    }
}

// UnregisterProfile can remove a TIP from the switcher but leave a stale
// per-language preference. Only remove an exact retired Modian value after
// the replacement is enabled and recorded in the same user language key.
// Never replace the language list, reorder another IME, or edit defaults.
fn remove_retired_preference(previous: TipId) -> Outcome<()> {
    use windows_sys::Win32::System::Registry::*;
    if previous == CURRENT
        || !crate::setup::previous_ids().contains(&previous)
        || [RRF_SUBKEY_WOW6464KEY, RRF_SUBKEY_WOW6432KEY]
            .into_iter()
            .any(|view| previous.server(view).is_some() || CURRENT.server(view).is_none())
    {
        return Ok(());
    }
    let path = windows_sys::w!(r"Control Panel\International\User Profile\zh-Hans-CN");
    let current = wide(CURRENT.layout().trim_start_matches("0x"));
    let old = wide(previous.layout().trim_start_matches("0x"));
    let has_position = |name: &[u16]| {
        let mut position = 0u32;
        let mut size = size_of::<u32>() as u32;
        // SAFETY: NUL-terminated key/value names and a single DWORD output.
        let rc = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                path,
                name.as_ptr(),
                RRF_RT_REG_DWORD,
                null_mut(),
                (&mut position as *mut u32).cast(),
                &mut size,
            )
        };
        rc == ERROR_SUCCESS && size == 4 && position > 0
    };
    if has_position(&current) && has_position(&old) {
        // SAFETY: delete this product's obsolete value only, never the key.
        let rc = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, path, old.as_ptr()) };
        if !matches!(rc, ERROR_SUCCESS | ERROR_FILE_NOT_FOUND) {
            return Err("语言偏好仍有旧版墨点记录，请重试「为我启用」。".into());
        }
    }
    Ok(())
}

pub fn enable(remove: bool) -> Outcome<()> {
    unsafe {
        let m = LoadLibraryExW(
            windows_sys::w!("input.dll"),
            null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        if m.is_null() {
            return Err(last());
        }
        let result = (|| {
            let action: SetProfile = std::mem::transmute(
                GetProcAddress(m, windows_sys::s!("InstallLayoutOrTip")).ok_or_else(last)?,
            );
            let list: ListProfiles = std::mem::transmute(
                GetProcAddress(m, windows_sys::s!("EnumEnabledLayoutOrTip")).ok_or_else(last)?,
            );
            if action(wide(CURRENT.layout()).as_ptr(), u32::from(remove)) == 0 {
                return Err(
                    "无法更新当前账户的输入法列表，请在 Windows 中文语言选项中检查。".into(),
                );
            }
            if remove {
                return Ok(());
            }
            let entries = list_profiles(list)?;
            if !entries.iter().any(|v| v.matches(CURRENT)) {
                return Err("新版墨点五笔尚未启用，请在「使用与维护」点「为我启用」。".into());
            }
            // Never reset the list or choose a new default. Only migrate
            // earlier, unregistered profiles belonging to this product.
            for previous in crate::setup::previous_ids() {
                if previous != CURRENT && previous.server(0).is_none() {
                    if entries.iter().any(|v| v.matches(previous)) {
                        action(wide(previous.layout()).as_ptr(), 1);
                        if list_profiles(list)?.iter().any(|v| v.matches(previous)) {
                            return Err("旧版墨点五笔仍在列表中，请重试「为我启用」。".into());
                        }
                    }
                    remove_retired_preference(previous)?;
                }
            }
            Ok(())
        })();
        FreeLibrary(m);
        result
    }
}
pub fn elevate(remove: bool) -> Outcome<()> {
    let exe = wide(std::env::current_exe().map_err(|e| e.to_string())?);
    let dir = wide(windows_dir()?);
    let args = wide(if remove {
        "--machine-uninstall"
    } else {
        "--machine-install"
    });
    unsafe {
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
            hwnd: own_window(),
            lpVerb: windows_sys::w!("runas"),
            lpFile: exe.as_ptr(),
            lpParameters: args.as_ptr(),
            lpDirectory: dir.as_ptr(),
            nShow: SW_SHOWNORMAL,
            ..Default::default()
        };
        if ShellExecuteExW(&mut info) == 0 {
            return Err(last());
        }
        if info.hProcess.is_null() {
            return Err("系统没有返回安装进程。".into());
        }
        let mut code = 1;
        WaitForSingleObject(info.hProcess, INFINITE);
        let ok = GetExitCodeProcess(info.hProcess, &mut code) != 0 && code == 0;
        CloseHandle(info.hProcess);
        if !ok {
            return Err("系统组件操作没有完成。".into());
        }
    }
    Ok(())
}
pub fn alert(msg: &str) {
    unsafe {
        MessageBoxW(
            own_window(),
            wide(msg).as_ptr(),
            wide(NAME).as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}
pub fn confirm(msg: &str) -> bool {
    unsafe {
        MessageBoxW(
            own_window(),
            wide(msg).as_ptr(),
            wide(NAME).as_ptr(),
            MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
        ) == IDYES
    }
}
pub enum Kind {
    Words,
    Scheme,
    Archive,
}
pub fn pick(kind: Kind, save: bool) -> Outcome<Option<PathBuf>> {
    let (title, ext, filters) = match kind {
        Kind::Words => (
            "个人词库",
            "tsv",
            "词库文本\0*.tsv;*.txt;*.yaml;*.mb\0所有文件\0*.*\0",
        ),
        Kind::Scheme => ("设置方案", "mdpref", "墨点设置\0*.mdpref;*.tsv;*.txt\0"),
        Kind::Archive => ("完整备份", "mdwb", "墨点备份\0*.mdwb\0"),
    };
    let mut path = vec![0u16; 32768];
    if save {
        let suggested = wide(format!("{NAME}-{title}.{ext}"));
        path[..suggested.len()].copy_from_slice(&suggested);
    }
    let filter = wide(filters);
    let extension = wide(ext);
    let caption = wide(title);
    let mut info = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: own_window(),
        lpstrFilter: filter.as_ptr(),
        nFilterIndex: 1,
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        lpstrTitle: caption.as_ptr(),
        lpstrDefExt: extension.as_ptr(),
        Flags: OFN_NOCHANGEDIR
            | OFN_EXPLORER
            | OFN_PATHMUSTEXIST
            | OFN_DONTADDTORECENT
            | if save {
                OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST
            },
        ..Default::default()
    };
    unsafe {
        let ok = if save {
            GetSaveFileNameW(&mut info)
        } else {
            GetOpenFileNameW(&mut info)
        };
        if ok == 0 {
            let err = CommDlgExtendedError();
            return if err == 0 {
                Ok(None)
            } else {
                Err(format!("文件选择失败，系统代码 {err}。"))
            };
        }
    }
    let n = path.iter().position(|&v| v == 0).ok_or("文件名过长。")?;
    Ok(Some(PathBuf::from(OsString::from_wide(&path[..n]))))
}

static MESSAGE: OnceLock<u32> = OnceLock::new();
static REQUEST: AtomicU32 = AtomicU32::new(0);
static CONTEXT: OnceLock<egui::Context> = OnceLock::new();
static WINDOW: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
fn message() -> u32 {
    *MESSAGE.get_or_init(|| unsafe {
        RegisterWindowMessageW(windows_sys::w!("ModianWubi.Settings.64DFD239.2"))
    })
}
pub fn own_window() -> HWND {
    WINDOW.load(Ordering::Acquire) as HWND
}
pub fn pending() -> u32 {
    REQUEST.swap(0, Ordering::AcqRel)
}
struct Find {
    own: bool,
    exe: PathBuf,
    found: HWND,
}
unsafe extern "system" fn locate(w: HWND, lp: isize) -> i32 {
    unsafe {
        let data = &mut *(lp as *mut Find);
        let mut id = 0;
        if GetWindowThreadProcessId(w, &mut id) == 0 || (id == GetCurrentProcessId()) != data.own {
            return 1;
        }
        let mut title = [0u16; 64];
        let n = GetWindowTextW(w, title.as_mut_ptr(), 64);
        if n <= 0 || !TITLE.encode_utf16().eq(title[..n as usize].iter().copied()) {
            return 1;
        }
        if !data.own {
            let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
            if p.is_null() {
                return 1;
            }
            let mut path = vec![0u16; 32768];
            let mut len = path.len() as u32;
            let ok = QueryFullProcessImageNameW(p, 0, path.as_mut_ptr(), &mut len);
            CloseHandle(p);
            if ok == 0
                || !OsString::from_wide(&path[..len as usize])
                    .eq_ignore_ascii_case(data.exe.as_os_str())
            {
                return 1;
            }
        }
        data.found = w;
    }
    0
}
fn find(own: bool) -> HWND {
    let Ok(exe) = std::env::current_exe() else {
        return null_mut();
    };
    let mut data = Find {
        own,
        exe,
        found: null_mut(),
    };
    unsafe {
        EnumWindows(Some(locate), (&mut data as *mut Find) as isize);
    }
    data.found
}
pub fn reopen(page: u32) -> bool {
    let w = find(false);
    if w.is_null() || message() == 0 {
        return false;
    }
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(w, &mut pid);
        AllowSetForegroundWindow(pid);
        if PostMessageW(w, message(), page as usize, 0) == 0 {
            return false;
        }
        // Keep the caller asynchronous. A minimized egui window may not draw
        // again until its own Win32 message handler restores it.
        if IsIconic(w) != 0 {
            ShowWindowAsync(w, SW_RESTORE);
        } else if IsWindowVisible(w) == 0 {
            ShowWindowAsync(w, SW_SHOW);
        }
        SetForegroundWindow(GetLastActivePopup(w));
        true
    }
}
pub fn bind(ctx: &egui::Context) {
    if !own_window().is_null() {
        return;
    }
    let w = find(true);
    if w.is_null() {
        return;
    }
    let _ = CONTEXT.set(ctx.clone());
    unsafe {
        if SetWindowSubclass(w, Some(on_message), 0x4d44, 0) != 0 {
            WINDOW.store(w as usize, Ordering::Release)
        }
    }
}
unsafe extern "system" fn on_message(
    w: HWND,
    msg: u32,
    wp: usize,
    lp: isize,
    id: usize,
    _: usize,
) -> isize {
    unsafe {
        if msg == WM_NCDESTROY {
            RemoveWindowSubclass(w, Some(on_message), id);
            WINDOW.store(0, Ordering::Release);
        } else if message() != 0 && msg == message() && (1..=4).contains(&wp) && lp == 0 {
            REQUEST.store(wp as u32, Ordering::Release);
            if IsIconic(w) != 0 {
                ShowWindow(w, SW_RESTORE);
            } else if IsWindowVisible(w) == 0 {
                ShowWindow(w, SW_SHOW);
            }
            SetForegroundWindow(GetLastActivePopup(w));
            if let Some(ctx) = CONTEXT.get() {
                ctx.request_repaint()
            }
            return 0;
        }
        DefSubclassProc(w, msg, wp, lp)
    }
}
