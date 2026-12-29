use super::*;
use host::{CURRENT, NAME, wide};
use windows_sys::Win32::System::Registry::*;

static LOCKS: AtomicUsize = AtomicUsize::new(0);
#[implement(IClassFactory)]
struct Factory {
    _life: Lifetime,
}
impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<IUnknown>,
        iid: *const GUID,
        out: *mut *mut c_void,
    ) -> Result<()> {
        if out.is_null() || iid.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe { *out = null_mut() }
        if !outer.is_null() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        guarded(|| {
            let instance: ITfTextInputProcessorEx = service::Service::new().into();
            unsafe { instance.query(iid, out).ok() }
        })
    }
    #[allow(
        deprecated,
        reason = "AtomicUsize::try_update is unavailable on Rust 1.89"
    )]
    fn LockServer(&self, lock: BOOL) -> Result<()> {
        if lock.as_bool() {
            LOCKS.fetch_add(1, Ordering::Release);
        } else if LOCKS
            .fetch_update(Ordering::AcqRel, Ordering::Relaxed, |n| n.checked_sub(1))
            .is_err()
        {
            return Err(E_UNEXPECTED.into());
        }
        Ok(())
    }
}
#[unsafe(no_mangle)]
extern "system" fn DllCanUnloadNow() -> HRESULT {
    if OBJECTS.load(Ordering::Acquire) == 0 && LOCKS.load(Ordering::Acquire) == 0 {
        S_OK
    } else {
        S_FALSE
    }
}
#[unsafe(no_mangle)]
extern "system" fn DllGetClassObject(
    cls: *const GUID,
    iid: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    if cls.is_null() || iid.is_null() || out.is_null() {
        return E_POINTER;
    }
    unsafe {
        *out = null_mut();
        if *cls != SERVICE {
            return CLASS_E_CLASSNOTAVAILABLE;
        }
    }
    guarded(|| {
        let obj: IClassFactory = Factory {
            _life: Lifetime::new(),
        }
        .into();
        unsafe { obj.query(iid, out).ok() }
    })
    .into()
}

fn code(result: u32) -> Result<()> {
    HRESULT::from_win32(result).ok()
}
fn key_string(path: &str, name: &str, s: &str) -> Result<()> {
    let mut k = null_mut();
    let txt = wide(s);
    unsafe {
        code(RegCreateKeyExW(
            HKEY_LOCAL_MACHINE,
            wide(path).as_ptr(),
            0,
            null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            null(),
            &mut k,
            null_mut(),
        ))?;
        let result = RegSetValueExW(
            k,
            wide(name).as_ptr(),
            0,
            REG_SZ,
            txt.as_ptr().cast(),
            (2 * txt.len()) as u32,
        );
        RegCloseKey(k);
        code(result)
    }
}
fn unregister_com() -> Result<()> {
    let class = CURRENT.clsid_path();
    for key in [format!(r"{class}\InprocServer32"), class] {
        let e = unsafe { RegDeleteKeyW(HKEY_LOCAL_MACHINE, wide(key).as_ptr()) };
        if e != 2 {
            code(e)?
        }
    }
    Ok(())
}
fn configure(install: bool) -> Result<()> {
    let path = host::module_path(module()).map_err(|_| Error::from_hresult(E_FAIL))?;
    let path = path.to_str().ok_or(E_INVALIDARG)?;
    let classes = [
        GUID_TFCAT_TIP_KEYBOARD,
        GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT,
        GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
        GUID_TFCAT_TIPCAP_INPUTMODECOMPARTMENT,
        GUID_TFCAT_TIPCAP_UIELEMENTENABLED,
    ];
    unsafe {
        let profiles: ITfInputProcessorProfileMgr =
            CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?;
        let manager: ITfCategoryMgr =
            CoCreateInstance(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)?;
        if !install {
            if let Some(registered) = CURRENT.server(0)
                && !registered.eq_ignore_ascii_case(path)
            {
                return Err(E_ACCESSDENIED.into());
            }
            let mut record = TF_INPUTPROCESSORPROFILE::default();
            if profiles
                .GetProfile(
                    TF_PROFILETYPE_INPUTPROCESSOR,
                    LANG,
                    &SERVICE,
                    &PROFILE,
                    Default::default(),
                    &mut record,
                )
                .is_ok()
                && record.clsid == SERVICE
            {
                profiles.UnregisterProfile(&SERVICE, LANG, &PROFILE, 0)?;
            }
            for id in classes {
                if let Err(e) = manager.UnregisterCategory(&SERVICE, &id, &SERVICE)
                    && e.code() == E_ACCESSDENIED
                {
                    return Err(e);
                }
            }
            return unregister_com();
        }
        let class = CURRENT.clsid_path();
        let server = format!(r"{class}\InprocServer32");
        let res = (|| {
            key_string(&class, "", NAME)?;
            key_string(&server, "", path)?;
            key_string(&server, "ThreadingModel", "Apartment")?;
            for id in classes {
                manager.RegisterCategory(&SERVICE, &id, &SERVICE)?;
            }
            profiles.RegisterProfile(
                &SERVICE,
                LANG,
                &PROFILE,
                &NAME.encode_utf16().collect::<Vec<_>>(),
                &path.encode_utf16().collect::<Vec<_>>(),
                (-101i32) as u32,
                Default::default(),
                0,
                true,
                0,
            )
        })();
        if res.is_err() {
            for id in classes {
                let _ = manager.UnregisterCategory(&SERVICE, &id, &SERVICE);
            }
            let _ = unregister_com();
        }
        res
    }
}
fn register(install: bool) -> HRESULT {
    let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    if hr.is_err() && hr != RPC_E_CHANGED_MODE {
        return hr;
    }
    let result = guarded(|| configure(install));
    if hr.is_ok() {
        unsafe { CoUninitialize() }
    }
    result.into()
}
#[unsafe(no_mangle)]
extern "system" fn DllRegisterServer() -> HRESULT {
    register(true)
}
#[unsafe(no_mangle)]
extern "system" fn DllUnregisterServer() -> HRESULT {
    register(false)
}
