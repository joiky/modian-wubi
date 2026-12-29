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
use modian_core::{Command, Engine, Key, Options, Stage};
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

const SERVICE: GUID = GUID::from_u128(host::CURRENT.class);
const PROFILE: GUID = GUID::from_u128(host::CURRENT.profile);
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
fn from_menu(id: u32) -> Option<Command> {
    // Stable IDs from the original language bar, also used by TSF hosts.
    Some(match id.checked_sub(0x140000)? {
        0 => Command::Toggle,
        1 => Command::Settings,
        2 => Command::Dictionary,
        3 => Command::Trial,
        4 => Command::Scheme,
        5 => Command::Script,
        6 => Command::Width,
        7 => Command::Marks,
        8 => Command::Input(Key::Symbols),
        9 => Command::Input(Key::Lookup),
        10 => Command::Single,
        11 => Command::Floating,
        12 => Command::Skins,
        13 => Command::PanelSettings,
        _ => return None,
    })
}
