//! Windows services used by both the text service and the standalone editor.
#![cfg(windows)]
use modian_core::{Clock, Key, Services};
use std::{
    ffi::{OsStr, OsString},
    io,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    Globalization::*,
    Security::*,
    System::{
        Com::CoTaskMemFree, LibraryLoader::GetModuleFileNameW, Registry::*,
        SystemInformation::GetLocalTime, Threading::*,
    },
    UI::{
        Shell::*,
        WindowsAndMessaging::{AllowSetForegroundWindow, SW_SHOWNORMAL},
    },
};
pub mod store;
pub const NAME: &str = "墨点五笔";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const CLSID_PATH: &str = r"SOFTWARE\Classes\CLSID\{64DFD239-590A-4D6E-9E1C-ED86114C3461}";
pub const UNINSTALL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\ModianWubi";
pub const TIP: &str =
    "0x0804:{64DFD239-590A-4D6E-9E1C-ED86114C3461}{DBA7C5B4-B775-4B9D-8284-99A33BE7251E}";
pub fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}
pub fn wstr(v: &[u16]) -> String {
    String::from_utf16_lossy(&v[..v.iter().position(|&n| n == 0).unwrap_or(v.len())])
}
// HMODULE is an opaque loader handle, never read as a pointer in this crate.
#[expect(
    clippy::not_unsafe_ptr_arg_deref,
    reason = "GetModuleFileNameW accepts an opaque handle"
)]
pub fn module_path(module: HMODULE) -> io::Result<PathBuf> {
    let mut w = vec![0u16; 32768];
    // SAFETY: GetModuleFileNameW writes at most w.len() UTF-16 code units.
    let n = unsafe { GetModuleFileNameW(module, w.as_mut_ptr(), w.len() as u32) } as usize;
    if n == 0 || n >= w.len() {
        Err(io::Error::last_os_error())
    } else {
        Ok(PathBuf::from(OsString::from_wide(&w[..n])))
    }
}
pub fn known_folder(id: &windows_sys::core::GUID) -> io::Result<PathBuf> {
    let mut path = null_mut();
    // SAFETY: success transfers one CoTaskMem-allocated, NUL-terminated string.
    unsafe {
        let hr = SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY as _, null_mut(), &mut path);
        if hr < 0 || path.is_null() {
            return Err(io::Error::from_raw_os_error(hr));
        }
        let mut n = 0;
        while *path.add(n) != 0 {
            n += 1
        }
        let result = OsString::from_wide(std::slice::from_raw_parts(path, n));
        CoTaskMemFree(path.cast());
        Ok(PathBuf::from(result))
    }
}
pub fn user_root() -> io::Result<PathBuf> {
    Ok(known_folder(&FOLDERID_LocalAppData)?.join("ModianWubi"))
}
pub fn registry(path: &str, name: &str, view: u32) -> Option<String> {
    let mut v = vec![0u16; 32768];
    let mut n = (v.len() * 2) as u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            wide(path).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_SZ | view,
            null_mut(),
            v.as_mut_ptr().cast(),
            &mut n,
        )
    };
    (rc == ERROR_SUCCESS).then(|| wstr(&v))
}
pub fn server(view: u32) -> Option<String> {
    registry(&format!(r"{CLSID_PATH}\InprocServer32"), "", view)
}
pub fn installed_root() -> Option<PathBuf> {
    let p = PathBuf::from(registry(
        UNINSTALL,
        "InstallLocation",
        RRF_SUBKEY_WOW6464KEY,
    )?);
    let [root, _] = installation_paths().ok()?;
    p.as_os_str()
        .eq_ignore_ascii_case(root.as_os_str())
        .then_some(root)
}
pub enum Page {
    Settings,
    Dictionary,
    Trial,
}
impl Page {
    pub fn open(&self) -> io::Result<()> {
        let root = installed_root().ok_or_else(|| io::Error::other("未找到已安装的设置程序"))?;
        let exe = root.join("ModianWubi.exe");
        if !store::regular(&exe)? || !store::directory(&root)? {
            return Err(io::Error::other("设置程序路径无效"));
        }
        let mut command = OsString::from("\"");
        command.push(&exe);
        command.push(match self {
            Self::Settings => "\" --settings",
            Self::Dictionary => "\" --dictionary",
            Self::Trial => "\" --trial",
        });
        let mut command = wide(command);
        let start = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            // A host may have been started hidden or minimized. A settings
            // request is an explicit user action and needs a visible window.
            dwFlags: STARTF_USESHOWWINDOW,
            wShowWindow: SW_SHOWNORMAL as u16,
            ..Default::default()
        };
        let mut process = PROCESS_INFORMATION::default();
        // A text service runs in the caller's process. Never inherit handles
        // from that process: a redirected pipe would stay open until the
        // settings window closes, even after the original program exits.
        unsafe {
            if CreateProcessW(
                wide(exe).as_ptr(),
                command.as_mut_ptr(),
                null(),
                null(),
                0,
                0,
                null(),
                wide(root).as_ptr(),
                &start,
                &mut process,
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            AllowSetForegroundWindow(process.dwProcessId);
            CloseHandle(process.hThread);
            CloseHandle(process.hProcess);
        }
        Ok(())
    }
}
/// An unregistered test DLL must not access the current user's dictionary.
/// Sandboxed app-container hosts keep the immutable built-in defaults.
pub fn service_root(module: HMODULE) -> Option<PathBuf> {
    let path = module_path(module).ok()?;
    if !path.to_str()?.eq_ignore_ascii_case(&server(0)?) {
        return None;
    }
    unsafe {
        let mut token = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let (mut is_container, mut n) = (1u32, 0);
        let ok = GetTokenInformation(
            token,
            TokenIsAppContainer,
            (&mut is_container as *mut u32).cast(),
            4,
            &mut n,
        );
        CloseHandle(token);
        if ok == 0 || is_container != 0 {
            return None;
        }
    }
    user_root().ok()
}
pub fn services() -> Services {
    Services {
        clock: local_time,
        traditional,
    }
}
fn local_time() -> Option<Clock> {
    let mut t = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut t) };
    Some(Clock {
        year: t.wYear,
        month: t.wMonth,
        day: t.wDay,
        weekday: t.wDayOfWeek,
        hour: t.wHour,
        minute: t.wMinute,
        second: t.wSecond,
    })
}
fn traditional(s: &str) -> String {
    let w: Vec<u16> = s.encode_utf16().collect();
    if w.is_empty() {
        return String::new();
    }
    let mut buffer = vec![0u16; w.len() * 2 + 8];
    let n = unsafe {
        LCMapStringEx(
            windows_sys::w!("zh-CN"),
            LCMAP_TRADITIONAL_CHINESE,
            w.as_ptr(),
            w.len() as i32,
            buffer.as_mut_ptr(),
            buffer.len() as i32,
            null(),
            null(),
            0,
        )
    };
    if n <= 0 {
        s.into()
    } else {
        String::from_utf16_lossy(&buffer[..n as usize])
    }
}
pub fn logical(vk: usize, shift: bool) -> Option<Key> {
    let pair = |a, b| if shift { b } else { a };
    let c = match vk {
        65..=90 => (vk as u8 + if shift { 0 } else { 32 }) as char,
        48..=57 => {
            if shift {
                b")!@#$%^&*("[vk - 48] as char
            } else {
                vk as u8 as char
            }
        }
        96..=105 => (b'0' + (vk - 96) as u8) as char,
        8 | 9 | 13 | 27 | 32 => vk as u8 as char,
        37 | 38 => return Some(Key::Prev),
        39 | 40 => return Some(Key::Next),
        33 => return Some(Key::PagePrev),
        34 => return Some(Key::PageNext),
        36 => return Some(Key::Home),
        35 => return Some(Key::End),
        189 => pair('-', '_'),
        187 => pair('=', '+'),
        186 => pair(';', ':'),
        191 => pair('/', '?'),
        192 => pair('\x60', '~'),
        219 => pair('[', '{'),
        220 => pair('\\', '|'),
        221 => pair(']', '}'),
        222 => pair('\'', '"'),
        188 => pair(',', '<'),
        190 => pair('.', '>'),
        231 => {
            use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardState, ToUnicode};
            let mut state = [0u8; 256];
            let mut unit = 0;
            if unsafe { GetKeyboardState(state.as_mut_ptr()) } == 0
                || unsafe { ToUnicode(231, 0, state.as_ptr(), &mut unit, 1, 4) } != 1
            {
                return None;
            }
            match unit {
                0xf003 => return Some(Key::PageNext),
                0xf004 => return Some(Key::PagePrev),
                32..=126 => unit as u8 as char,
                _ => return None,
            }
        }
        _ => return None,
    };
    Some(c.into())
}
pub fn installation_paths() -> io::Result<[PathBuf; 2]> {
    // WOW64 does not always expose FOLDERID_ProgramFilesX64. Query the
    // 64-bit machine registry view, never a process environment variable.
    let directory = |id, name| {
        known_folder(id)
            .or_else(|error| {
                registry(
                    r"SOFTWARE\Microsoft\Windows\CurrentVersion",
                    name,
                    RRF_SUBKEY_WOW6464KEY,
                )
                .map(PathBuf::from)
                .ok_or(error)
            })
            .map(|p| p.join("ModianWubi"))
    };
    Ok([
        directory(&FOLDERID_ProgramFilesX64, "ProgramFilesDir")?,
        directory(&FOLDERID_ProgramFilesX86, "ProgramFilesDir (x86)")?,
    ])
}
pub fn require_direct(path: &Path) -> io::Result<()> {
    if !path.is_absolute()
        || path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(io::Error::other("必须指定完整的本地路径"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn localization_and_keyboard() {
        assert_eq!(traditional("中国"), "中國");
        assert!(local_time().unwrap().year >= 2020);
        assert_eq!(logical(191, false), Some(Key::Char('/')));
        assert_eq!(logical(191, true), Some(Key::Char('?')));
        assert_eq!(logical(87, false), Some(Key::Char('w')));
        assert_eq!(logical(27, false), Some(Key::Escape));
        let paths = installation_paths().unwrap();
        assert!(paths.iter().all(|p| p.is_absolute()));
        assert_ne!(paths[0], paths[1]);
        if let Some(dir) = installed_root() {
            assert_eq!(dir, paths[0]);
        }
    }
}
