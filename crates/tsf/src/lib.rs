//! In-process TSF service. Nothing runs on a background keyboard hook.
//! A service instance and its compositions are bound to the owning COM STA.
#![cfg(windows)]
#![allow(non_snake_case)]
mod access;
mod edit;
mod frame;
mod keys;
mod panel;
#[cfg(test)]
mod preview_tests;
mod server;
mod service;
mod status;
mod surface;
mod ui;
use modian_core::{Engine, Key, Options, Source, Stage};
use modian_windows as host;
use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    ptr::{null, null_mut},
    rc::{Rc, Weak},
    sync::atomic::{AtomicUsize, Ordering},
};
use windows::{
    Win32::{Foundation::*, System::Com::*, UI::TextServices::*},
    core::{
        BOOL, BSTR, Error, GUID, HRESULT, IUnknown, IUnknownImpl, Interface, Ref, Result, implement,
    },
};

const SERVICE: GUID = GUID::from_u128(0x64dfd239_590a_4d6e_9e1c_ed86114c3461);
const PROFILE: GUID = GUID::from_u128(0xdba7c5b4_b775_4b9d_8284_99a33be7251e);
const CANDIDATES: GUID = GUID::from_u128(0xb41131e4_8e82_412e_96af_5bda6c757ec5);
const LANG: u16 = 0x0804;
static OBJECTS: AtomicUsize = AtomicUsize::new(0);
struct Lifetime;
impl Lifetime {
    fn new() -> Self {
        OBJECTS.fetch_add(1, Ordering::Relaxed);
        Self
    }
}
impl Drop for Lifetime {
    fn drop(&mut self) {
        OBJECTS.fetch_sub(1, Ordering::Release);
    }
}
fn module() -> windows_sys::Win32::Foundation::HMODULE {
    use windows_sys::Win32::System::LibraryLoader::*;
    let mut m = null_mut();
    // The function resides in this module and outlives the returned handle.
    unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            module as *const () as *const u16,
            &mut m,
        );
    }
    m
}
fn guarded<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
        .unwrap_or_else(|_| Err(E_UNEXPECTED.into()))
}
fn launch(page: host::Page) -> Result<()> {
    page.open().map_err(|_| Error::from_hresult(E_FAIL))
}
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum Command {
    Input(Key),
    FinishSwitch,
    Toggle,
    Settings,
    Dictionary,
    Trial,
    Scheme,
    Script,
    Width,
    Marks,
    Single,
    Floating,
}
impl Command {
    fn from_menu(id: u32) -> Option<Self> {
        // Stable IDs from the original language bar, also used by TSF hosts.
        Some(match id.checked_sub(0x140000)? {
            0 => Self::Toggle,
            1 => Self::Settings,
            2 => Self::Dictionary,
            3 => Self::Trial,
            4 => Self::Scheme,
            5 => Self::Script,
            6 => Self::Width,
            7 => Self::Marks,
            8 => Self::Input(Key::Symbols),
            9 => Self::Input(Key::Lookup),
            10 => Self::Single,
            11 => Self::Floating,
            _ => return None,
        })
    }
}
