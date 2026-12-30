//! Versioned, dual-architecture installer. Never execute a DLL selected by
//! registry contents, a command argument, a user profile or the search path.
use crate::platform::{self, Outcome as Result, last};
use flate2::read::ZlibDecoder;
use modian_windows::{self as host, NAME, UNINSTALL, VERSION, store, wide};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    ptr::{null, null_mut},
};
use windows::{
    Win32::{
        System::Com::*,
        UI::Shell::{IShellLinkW, ShellLink},
    },
    core::{Interface, PCWSTR},
};
use windows_sys::Win32::{
    Foundation::*,
    Storage::FileSystem::*,
    System::{Registry::*, Threading::*},
    UI::Shell::{FOLDERID_CommonPrograms, IsUserAnAdmin},
};
const VIEWS: [u32; 2] = [RRF_SUBKEY_WOW6464KEY, RRF_SUBKEY_WOW6432KEY];
const LIMIT: usize = 96 * 1024 * 1024;

struct Blob {
    packed: &'static [u8],
    size: usize,
    digest: &'static str,
}
include!(concat!(env!("OUT_DIR"), "/payload.rs"));
fn sha(bytes: &[u8]) -> String {
    format!("{:X}", Sha256::digest(bytes))
}
impl Blob {
    fn unpack(&self) -> Result<Vec<u8>> {
        if self.size == 0 || self.size > LIMIT {
            return Err("开发构建未嵌入安装包。请用 tools/Build.ps1 打包。".into());
        }
        let mut data = Vec::with_capacity(self.size);
        ZlibDecoder::new(self.packed)
            .take(self.size as u64 + 1)
            .read_to_end(&mut data)
            .map_err(ioerr)?;
        if data.len() != self.size || sha(&data) != self.digest {
            return Err("内嵌文件完整性校验失败。".into());
        }
        Ok(data)
    }
}
fn ioerr(e: io::Error) -> String {
    e.to_string()
}
fn at(path: &Path, e: io::Error) -> String {
    format!("{}　{}", path.display(), e)
}
fn matches(path: &Path, digest: &str) -> bool {
    store::read_bytes(path, LIMIT).is_ok_and(|b| sha(&b) == digest)
}
fn check(path: &Path, digest: &str) -> Result<()> {
    if matches(path, digest) {
        Ok(())
    } else {
        Err(format!(
            "文件校验不通过，已保留原文件。\n{}",
            path.display()
        ))
    }
}
pub fn notices() -> Result<String> {
    if !PACKAGED {
        return Ok(include_str!("../../../data/NOTICE.txt").to_string());
    }
    String::from_utf8(NOTICE.unpack()?).map_err(|e| e.to_string())
}
pub fn verify() -> Result<()> {
    for (dll, machine) in [(&X64, 0x8664), (&X86, 0x14c)] {
        let bytes = dll.unpack()?;
        if bytes.len() < 64 || &bytes[..2] != b"MZ" {
            return Err("文本服务文件损坏。".into());
        }
        let pos = u32::from_le_bytes(bytes[60..64].try_into().unwrap()) as usize;
        if pos > bytes.len() - 6
            || &bytes[pos..pos + 4] != b"PE\0\0"
            || u16::from_le_bytes([bytes[pos + 4], bytes[pos + 5]]) != machine
        {
            return Err("文本服务架构不匹配。".into());
        }
        for symbol in [
            "DllGetClassObject",
            "DllCanUnloadNow",
            "DllRegisterServer",
            "DllUnregisterServer",
        ] {
            if !bytes.windows(symbol.len()).any(|s| s == symbol.as_bytes()) {
                return Err(format!("缺少导出符号 {symbol}"));
            }
        }
    }
    if !notices()?.contains("Modian Wubi") {
        return Err("安装包未包含许可说明。".into());
    }
    Ok(())
}
struct Legacy {
    id: host::TipId,
    version: &'static str,
    file: &'static str,
    exe: &'static str,
    hashes: [&'static str; 2],
    notice: &'static str,
}
const PREVIOUS: &[Legacy] = &[
    Legacy {
        id: host::TipId::release(2, 0, 6),
        version: "2.0.6",
        file: "ModianWubi.2.0.6.dll",
        exe: "BE49F6CB2346845EBA7EB3DA6E1857833A79A9AC4BB4B9AF1BE73D284827E416",
        hashes: [
            "452B1A538103501CA4EF987C0E503004A22616EA0FB1FC9BB57CF5CAA2B5D18D",
            "D6FE029389DB3241D151EADD4A0F32BF3F5CEF66A775C3730DF1C759B1A272EE",
        ],
        notice: "26B799E4C8F3FF47816C5FF8B65FE40B6B54632FDDEEFE21DA80C2049512A56E",
    },
    Legacy {
        id: host::TipId::release(2, 0, 5),
        version: "2.0.5",
        file: "ModianWubi.2.0.5.dll",
        exe: "1D38F79B2BF1AFE0918B9199EE9EB7C61A51411E4FD15AA1C27E29FA0F098A67",
        hashes: [
            "EDA689510308CD0114AC852E977BBECEC87AECF8F4357496EC83BA1A6E99C649",
            "86009110FB4D7759B57D17D268E9FEB83AE749D94C65811033E176C5DF43F799",
        ],
        notice: "26B799E4C8F3FF47816C5FF8B65FE40B6B54632FDDEEFE21DA80C2049512A56E",
    },
    Legacy {
        id: host::CLASSIC,
        version: "2.0.4",
        file: "ModianWubi.2.0.4.dll",
        exe: "57A007C7B04B0B8022376D922B40F1FAE6BFB3E3B8CEE7A842F992B389A5BDAE",
        hashes: [
            "550DF4F2B46D24E4ECD95A72112DD854F42189393D8D4B2424B182ED12775F16",
            "9015187E6803CD30F19C37CF8EAF93C0EA5DBB0407166BEBFE7609A15CCE981D",
        ],
        notice: "26B799E4C8F3FF47816C5FF8B65FE40B6B54632FDDEEFE21DA80C2049512A56E",
    },
    Legacy {
        id: host::CLASSIC,
        version: "2.0.3",
        file: "ModianWubi.2.0.3.dll",
        exe: "8F1E1AC4EB686088B2058F37062F450412C88E04430DDF009E556513B917EBFE",
        hashes: [
            "6436597EB14B9A80DED3D70CFCDB9F9DB5C5AE131B05C8B261DBEB5E3D0C48C7",
            "BA2E7C95A97EC35BADEDE74D5065C2574592CC63D3DF5A63AD0DC363F0DAF5F9",
        ],
        notice: "26B799E4C8F3FF47816C5FF8B65FE40B6B54632FDDEEFE21DA80C2049512A56E",
    },
    Legacy {
        id: host::CLASSIC,
        version: "2.0.2",
        file: "ModianWubi.2.0.2.dll",
        exe: "61072B36CD49A382530132E1BB7D74CF9D2A714D7F5A484FF0C1848265C73E73",
        hashes: [
            "21B9B12F875065299B5BDD237B18ED88911E5A1C6116614982A65E37998680AE",
            "0AEAB459712B07B7F0B19FCC27824C6601D578B96D40F7A03B63F4F83E5E7801",
        ],
        notice: "26B799E4C8F3FF47816C5FF8B65FE40B6B54632FDDEEFE21DA80C2049512A56E",
    },
    Legacy {
        id: host::CLASSIC,
        version: "2.0.1",
        file: "ModianWubi.2.0.1.dll",
        exe: "DBC180A355F928E465C727B0A028263847FB02C1E0F8CBE0E3EF50825606D67D",
        hashes: [
            "933838FEBD8C2CFAB15378547A0BE3E4439120D5383CDEA4B39D2C3C0F6E82CB",
            "D51A21460857585DFD26AF0842308F79963CACC6EE90A7A6E567F21846CCF480",
        ],
        notice: "26B799E4C8F3FF47816C5FF8B65FE40B6B54632FDDEEFE21DA80C2049512A56E",
    },
    Legacy {
        id: host::CLASSIC,
        version: "2.0.0",
        file: "ModianWubi.2.0.0.dll",
        exe: "FFD1FABC898BDE5B8930E1BF512058A57E4D87E4B080435573213FF3B00363B6",
        hashes: [
            "71BF07A02E0C9331BC500F132E6EEBA90C8D62CABF3C61DC4865E7AE5354B54D",
            "F0C2270B1B47687E4395A18CC5C745F11DC04A6BC4F8C99C59CED4E04EAA2297",
        ],
        notice: "26B799E4C8F3FF47816C5FF8B65FE40B6B54632FDDEEFE21DA80C2049512A56E",
    },
    Legacy {
        id: host::CLASSIC,
        version: "0.9.0",
        file: "ModianWubi.dll",
        exe: "C2E70B134072290165D983158A8DD5C8CA1A724D1E58D5F7D78FD2B49140F023",
        hashes: [
            "58DA8972CD8F3FC1729181A33B89F3CB3125B12D8E3AB77DB9FEBAFB196F4433",
            "1A6DBA8069E05915318A90B7E184515672524CF09AC6B827926850AC170FCA92",
        ],
        notice: "DFF4873979AEDBE3A4A33B7138C5E35AC6CF34EAA7D3B3331048BEF44E01EAB8",
    },
    Legacy {
        id: host::CLASSIC,
        version: "1.0.0",
        file: "ModianWubi.1.0.0.dll",
        exe: "B76CCE631654A418D4638BBFF382409E1B96E0552A7A8C99F4A4F72647C7E824",
        hashes: [
            "62B3EA91572A787343E3FCD63CAEAE4E99756685BFA3C1F7598A0B6CDC796EDD",
            "21E45933FB350898428749337C37F9F77CF6FB29D90E233437B3870A348D923A",
        ],
        notice: "2C2CFF3473F6EFAC36586B658F2C8324B3BA41A7FED9A3D5F459DD95335D26B9",
    },
];
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Status {
    New,
    Upgrade(&'static str),
    Installed,
    Incomplete,
    Conflict,
}
pub fn status() -> Status {
    Layout::new().map_or(Status::Conflict, |p| p.status())
}
struct Layout {
    dirs: [PathBuf; 2],
    dlls: [PathBuf; 2],
    exe: PathBuf,
    notice: PathBuf,
    link: PathBuf,
}
fn same(a: &Path, b: &Path) -> bool {
    a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
}
fn server(id: host::TipId, index: usize, path: &Path) -> bool {
    id.server(VIEWS[index])
        .is_some_and(|p| same(Path::new(&p), path))
        && store::regular(path).unwrap_or(false)
}
pub fn previous_ids() -> Vec<host::TipId> {
    let mut ids = Vec::new();
    for release in PREVIOUS {
        if !ids.contains(&release.id) {
            ids.push(release.id);
        }
    }
    ids
}
fn known_version() -> Option<String> {
    host::registry(UNINSTALL, "DisplayVersion", VIEWS[0])
}
fn legacy(ver: &str) -> Option<&'static Legacy> {
    PREVIOUS.iter().find(|p| p.version == ver)
}
impl Layout {
    fn new() -> Result<Self> {
        let dirs = host::installation_paths().map_err(ioerr)?;
        if same(&dirs[0], &dirs[1]) {
            return Err("系统程序目录无效。".into());
        }
        for dir in &dirs {
            host::require_direct(dir).map_err(ioerr)?;
            if dir.try_exists().map_err(ioerr)? && !store::directory(dir).map_err(ioerr)? {
                return Err("安装目录不能是链接或重解析点。".into());
            }
        }
        let dlls = dirs
            .each_ref()
            .map(|d| d.join(format!("ModianWubi.{VERSION}.dll")));
        let exe = dirs[0].join("ModianWubi.exe");
        let notice = dirs[0].join("NOTICE.txt");
        let link = host::known_folder(&FOLDERID_CommonPrograms)
            .map_err(ioerr)?
            .join("墨点五笔.lnk");
        if !store::directory(link.parent().ok_or("开始菜单路径无效。")?).map_err(ioerr)? {
            return Err("开始菜单路径无效。".into());
        }
        Ok(Self {
            dirs,
            dlls,
            exe,
            notice,
            link,
        })
    }
    fn status(&self) -> Status {
        if host::installed_root().is_none() {
            return if known_version().is_some()
                || VIEWS.into_iter().any(|v| host::CURRENT.server(v).is_some())
                || previous_ids()
                    .iter()
                    .any(|id| VIEWS.iter().any(|v| id.server(*v).is_some()))
                || [
                    &self.exe,
                    &self.link,
                    &self.notice,
                    &self.dlls[0],
                    &self.dlls[1],
                ]
                .iter()
                .any(|p| p.try_exists().unwrap_or(true))
            {
                Status::Conflict
            } else {
                Status::New
            };
        }
        let Some(v) = known_version() else {
            return Status::Conflict;
        };
        if let Some(old) = legacy(&v) {
            return Status::Upgrade(old.version);
        }
        if v != VERSION {
            return Status::Conflict;
        }
        if self.registered()
            && store::regular(&self.exe).unwrap_or(false)
            && store::regular(&self.notice).unwrap_or(false)
        {
            Status::Installed
        } else {
            Status::Incomplete
        }
    }
    fn registered(&self) -> bool {
        (0..2).all(|i| server(host::CURRENT, i, &self.dlls[i]))
    }
    fn intact(&self, old: &Legacy) -> Result<()> {
        if self.status() != Status::Upgrade(old.version) {
            return Err("安装记录已经改变。".into());
        }
        // A separate class avoids reuse of a cached factory in a running app.
        // Refuse to overwrite another installation or an unexpected owner.
        if old.id == host::CURRENT || VIEWS.iter().any(|v| host::CURRENT.server(*v).is_some()) {
            return Err("新版输入服务已存在，请检查系统注册信息。".into());
        }
        check(&self.exe, old.exe)?;
        check(&self.notice, old.notice)?;
        for i in 0..2 {
            let p = self.dirs[i].join(old.file);
            if !server(old.id, i, &p) {
                return Err("旧版注册路径不匹配，已保留原安装。".into());
            }
            check(&p, old.hashes[i])?;
        }
        Ok(())
    }
    fn register(&self, index: usize, old: Option<&Legacy>, remove: bool) -> Result<()> {
        let (p, hash) = match old {
            Some(o) => (self.dirs[index].join(o.file), o.hashes[index]),
            None => (self.dlls[index].clone(), [X64.digest, X86.digest][index]),
        };
        let id = old.map_or(host::CURRENT, |v| v.id);
        check(&p, hash)?;
        if id
            .server(VIEWS[index])
            .is_some_and(|registered| !same(Path::new(&registered), &p))
        {
            return Err("服务路径已更改，停止更新注册。".into());
        }
        let system = platform::windows_dir()?.join(["System32", "SysWOW64"][index]);
        let mut cmd = Command::new(system.join("regsvr32.exe"));
        cmd.current_dir(&system)
            .creation_flags(CREATE_NO_WINDOW)
            .arg("/s");
        if remove {
            cmd.arg("/u");
        }
        let result = cmd.arg(&p).status().map_err(ioerr)?;
        let valid = if remove {
            id.server(VIEWS[index]).is_none()
        } else {
            server(id, index, &p)
        };
        if !result.success() || !valid {
            return Err(format!(
                "{} 位文本服务{}失败，退出码 {}。",
                [64, 32][index],
                if remove { "注销" } else { "注册" },
                result.code().unwrap_or(-1)
            ));
        }
        Ok(())
    }
    fn shortcut(&self) -> Result<()> {
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if hr.is_err() {
            return Err("无法初始化开始菜单服务。".into());
        }
        let result: windows::core::Result<()> = (|| unsafe {
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            l.SetPath(PCWSTR(wide(&self.exe).as_ptr()))?;
            l.SetWorkingDirectory(PCWSTR(wide(&self.dirs[0]).as_ptr()))?;
            l.SetIconLocation(PCWSTR(wide(&self.exe).as_ptr()), 0)?;
            l.SetDescription(PCWSTR(wide("输入法设置、试打与个人词库").as_ptr()))?;
            l.cast::<IPersistFile>()?
                .Save(PCWSTR(wide(&self.link).as_ptr()), true)
        })();
        unsafe { CoUninitialize() }
        result.map_err(|e| e.to_string())
    }
}

fn check_win(rc: u32) -> Result<()> {
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(rc as i32).to_string())
    }
}
struct Record(HKEY);
impl Drop for Record {
    fn drop(&mut self) {
        unsafe {
            RegCloseKey(self.0);
        }
    }
}
impl Record {
    fn open(new: bool) -> Result<Self> {
        let mut key = null_mut();
        let mut disposition = 0;
        unsafe {
            if new {
                check_win(RegCreateKeyExW(
                    HKEY_LOCAL_MACHINE,
                    wide(UNINSTALL).as_ptr(),
                    0,
                    null(),
                    REG_OPTION_NON_VOLATILE,
                    KEY_READ | KEY_WRITE | KEY_WOW64_64KEY,
                    null(),
                    &mut key,
                    &mut disposition,
                ))?;
                if disposition != REG_CREATED_NEW_KEY {
                    RegCloseKey(key);
                    return Err("已有其他安装记录。".into());
                }
            } else {
                check_win(RegOpenKeyExW(
                    HKEY_LOCAL_MACHINE,
                    wide(UNINSTALL).as_ptr(),
                    0,
                    KEY_READ | KEY_WRITE | KEY_WOW64_64KEY,
                    &mut key,
                ))?;
            }
        }
        Ok(Self(key))
    }
    fn string(&self, name: &str, value: &str) -> Result<()> {
        let v = wide(value);
        check_win(unsafe {
            RegSetValueExW(
                self.0,
                wide(name).as_ptr(),
                0,
                REG_SZ,
                v.as_ptr().cast(),
                (v.len() * 2) as u32,
            )
        })
    }
    fn dword(&self, name: &str, n: u32) -> Result<()> {
        check_win(unsafe {
            RegSetValueExW(
                self.0,
                wide(name).as_ptr(),
                0,
                REG_DWORD,
                n.to_le_bytes().as_ptr(),
                4,
            )
        })
    }
    fn old_size(&self) -> Option<u32> {
        let mut count = 4;
        let mut value = 0u32;
        let rc = unsafe {
            RegGetValueW(
                self.0,
                null(),
                windows_sys::w!("EstimatedSize"),
                RRF_RT_REG_DWORD,
                null_mut(),
                (&mut value as *mut u32).cast(),
                &mut count,
            )
        };
        (rc == 0).then_some(value)
    }
    fn write(&self, p: &Layout, new: bool, sz: u32) -> Result<()> {
        if new {
            self.string("DisplayName", NAME)?;
            self.string("Publisher", "Modian Wubi")?;
            self.string(
                "InstallLocation",
                p.dirs[0].to_str().ok_or("无法读取程序目录。")?,
            )?;
            self.string(
                "UninstallString",
                &format!("\"{}\" --uninstall", p.exe.display()),
            )?;
            self.string("DisplayIcon", &format!("\"{}\",0", p.exe.display()))?;
            self.dword("NoModify", 1)?;
            self.dword("NoRepair", 1)?;
        }
        self.dword("EstimatedSize", sz)?;
        self.string("DisplayVersion", VERSION)
    }
    fn remove() -> Result<()> {
        check_win(unsafe {
            RegDeleteKeyExW(
                HKEY_LOCAL_MACHINE,
                wide(UNINSTALL).as_ptr(),
                KEY_WOW64_64KEY,
                0,
            )
        })
    }
}
fn retire(path: &Path) -> Result<()> {
    if !path.try_exists().map_err(ioerr)? {
        return Ok(());
    }
    if !store::regular(path).map_err(ioerr)? {
        return Err("拒绝移除重解析点。".into());
    }
    if fs::remove_file(path).is_ok() {
        return Ok(());
    }
    // Prefer a unique scheduled name to avoid deleting a future reinstall.
    let renamed = path.with_extension(format!("{}.pending", std::process::id()));
    let pending = if !renamed.exists() && fs::rename(path, &renamed).is_ok() {
        &renamed
    } else {
        path
    };
    if unsafe { MoveFileExW(wide(pending).as_ptr(), null(), MOVEFILE_DELAY_UNTIL_REBOOT) } == 0 {
        return Err(format!("无法安排清理 {}。{}", pending.display(), last()));
    }
    Ok(())
}
fn replace(target: &Path, source: &Path, backup: Option<&Path>) -> Result<()> {
    let bak = backup.map(wide);
    if unsafe {
        ReplaceFileW(
            wide(target).as_ptr(),
            wide(source).as_ptr(),
            bak.as_ref().map_or(null(), |b| b.as_ptr()),
            0,
            null(),
            null(),
        )
    } == 0
    {
        Err(last())
    } else {
        Ok(())
    }
}
#[derive(Default)]
struct Files {
    created: Vec<PathBuf>,
    replaced: Vec<(PathBuf, PathBuf)>,
}
impl Files {
    fn put(&mut self, path: &Path, bytes: &[u8], upgrade: bool) -> Result<()> {
        let digest = sha(bytes);
        if !path.try_exists().map_err(ioerr)? {
            self.write(path, bytes)?;
        } else if !matches(path, &digest) {
            if !upgrade || !store::regular(path).map_err(ioerr)? {
                return Err(format!("已有不同内容的文件，已停止。\n{}", path.display()));
            }
            let suffix = std::process::id();
            let tmp = path.with_extension(format!("{suffix}.new"));
            let bak = path.with_extension(format!("{suffix}.old"));
            if bak.try_exists().map_err(ioerr)? {
                return Err("备份文件已经存在。".into());
            }
            self.write(&tmp, bytes)?;
            check(&tmp, &digest)?;
            let result = replace(path, &tmp, Some(&bak));
            if bak.is_file() {
                self.replaced.push((path.into(), bak))
            }
            result?;
        }
        check(path, &digest)
    }
    fn write(&mut self, p: &Path, bytes: &[u8]) -> Result<()> {
        let mut f = File::create_new(p).map_err(|e| at(p, e))?;
        self.created.push(p.to_owned());
        f.write_all(bytes)
            .and_then(|_| f.sync_all())
            .map_err(|e| at(p, e))
    }
    fn undo(&mut self) -> Result<()> {
        for (dst, bak) in self.replaced.iter().rev() {
            if dst.exists() {
                replace(dst, bak, None)?
            } else {
                fs::rename(bak, dst).map_err(ioerr)?;
            }
        }
        for path in self.created.iter().rev() {
            retire(path)?
        }
        Ok(())
    }
    fn commit(&self) {
        for (_, backup) in &self.replaced {
            let _ = retire(backup);
        }
    }
}
impl Layout {
    fn preflight(&self) -> Result<()> {
        verify()?;
        if !platform::supported() {
            return Err("当前安装包需要 Windows 11 x64。".into());
        }
        match self.status() {
            Status::New => Ok(()),
            Status::Conflict => Err("目录或注册信息与预期不一致。请检查系统现有安装。".into()),
            Status::Upgrade(v) => self.intact(legacy(v).ok_or("不支持此版本。")?),
            Status::Installed | Status::Incomplete => {
                let app = std::env::current_exe().map_err(ioerr)?;
                if self.exe.exists() && !same(&self.exe, &app) {
                    check(
                        &self.exe,
                        &sha(&store::read_bytes(&app, LIMIT).map_err(ioerr)?),
                    )?;
                }
                for (i, path) in self.dlls.iter().enumerate() {
                    if host::CURRENT
                        .server(VIEWS[i])
                        .is_some_and(|p| !same(Path::new(&p), path))
                    {
                        return Err("现有注册指向了其他版本，请使用原版本卸载。".into());
                    }
                    if path.exists() {
                        check(path, [X64.digest, X86.digest][i])?;
                    }
                }
                if self.notice.exists() {
                    check(&self.notice, NOTICE.digest)?;
                }
                Ok(())
            }
        }
    }
    fn install(&self) -> Result<()> {
        self.preflight()?;
        let state = self.status();
        let new = state == Status::New;
        let old = if let Status::Upgrade(v) = state {
            legacy(v)
        } else {
            None
        };
        let mut files = Files::default();
        let exe =
            store::read_bytes(&std::env::current_exe().map_err(ioerr)?, LIMIT).map_err(ioerr)?;
        let bin = [X64.unpack()?, X86.unpack()?];
        let notice = NOTICE.unpack()?;
        let size = (exe.len() + bin[0].len() + bin[1].len() + notice.len()).div_ceil(1024) as u32;
        let mut made_dirs = Vec::new();
        let mut registering = false;
        let mut retiring = false;
        let mut touched_record = false;
        let mut prior_size = None;
        let transaction = (|| -> Result<()> {
            for dir in &self.dirs {
                if !dir.try_exists().map_err(ioerr)? {
                    fs::create_dir(dir).map_err(ioerr)?;
                    made_dirs.push(dir);
                }
                if !store::directory(dir).map_err(ioerr)? {
                    return Err("安装路径不是普通目录。".into());
                }
            }
            for (path, bytes) in self.dlls.iter().zip(&bin) {
                files.put(path, bytes, false)?;
            }
            if let Some(p) = old {
                self.intact(p)?
            }
            files.put(&self.exe, &exe, old.is_some())?;
            files.put(&self.notice, &notice, old.is_some())?;
            registering = true;
            for i in [1, 0] {
                self.register(i, None, false)?;
            }
            if !self.registered() {
                return Err("双架构注册验证失败。".into());
            }
            if !self.link.try_exists().map_err(ioerr)? {
                self.shortcut()?;
                files.created.push(self.link.clone());
            }
            let record = Record::open(new)?;
            prior_size = record.old_size();
            touched_record = true;
            record.write(self, new, size)?;
            if self.status() != Status::Installed {
                return Err("安装结果验证失败。".into());
            }
            // Keep the old class usable until the new profile, both COM
            // views, the shortcut and the uninstall record have succeeded.
            if let Some(prior) = old {
                retiring = true;
                for i in [1, 0] {
                    self.register(i, Some(prior), true)?;
                }
                if !self.registered() {
                    return Err("旧版注销后新版注册验证失败。".into());
                }
            }
            Ok(())
        })();
        if let Err(e) = transaction {
            let rollback = (|| -> Result<()> {
                if registering {
                    if retiring && let Some(p) = old {
                        for i in [1, 0] {
                            self.register(i, Some(p), false)?;
                        }
                    }
                    if new || old.is_some() {
                        for i in [1, 0] {
                            if server(host::CURRENT, i, &self.dlls[i]) {
                                self.register(i, None, true)?;
                            }
                        }
                    }
                }
                if touched_record {
                    if new {
                        Record::remove()?;
                    } else {
                        let k = Record::open(false)?;
                        if let Some(n) = prior_size {
                            k.dword("EstimatedSize", n)?;
                        }
                        if let Some(p) = old {
                            k.string("DisplayVersion", p.version)?;
                        }
                    }
                }
                if new || old.is_some() {
                    files.undo()?;
                }
                for p in made_dirs.iter().rev() {
                    let _ = fs::remove_dir(p);
                }
                if let Some(p) = old {
                    self.intact(p)?;
                }
                Ok(())
            })();
            if let Err(r) = rollback {
                return Err(format!(
                    "安装中止，无法完整回退。已保留可用组件。\n{e}\n{r}"
                ));
            }
            return Err(format!("安装未完成。\n{e}"));
        }
        files.commit();
        if let Some(p) = old {
            for i in 0..2 {
                let path = self.dirs[i].join(p.file);
                if matches(&path, p.hashes[i]) {
                    let _ = retire(&path);
                }
            }
        }
        Ok(())
    }
    fn uninstall(&self) -> Result<()> {
        if !matches!(self.status(), Status::Installed | Status::Incomplete) {
            return Err("请使用当前已安装版本的卸载入口。".into());
        }
        self.preflight()?;
        let mut removed = Vec::new();
        for i in [1, 0] {
            if !server(host::CURRENT, i, &self.dlls[i]) {
                continue;
            }
            if let Err(e) = self.register(i, None, true) {
                for &j in &removed {
                    let _ = self.register(j, None, false);
                }
                return Err(e);
            }
            removed.push(i);
        }
        if VIEWS.into_iter().any(|v| host::CURRENT.server(v).is_some()) {
            return Err("仍有系统注册存在，请修复安装后重试。".into());
        }
        if self.link.exists() && self.owns_shortcut() {
            retire(&self.link)?;
        }
        for p in &self.dlls {
            retire(p)?;
        }
        retire(&self.notice)?;
        for old in PREVIOUS {
            for i in 0..2 {
                let path = self.dirs[i].join(old.file);
                if matches(&path, old.hashes[i]) {
                    retire(&path)?
                }
            }
        }
        retire(&self.exe)?;
        Record::remove()?;
        for dir in &self.dirs {
            let _ = fs::remove_dir(dir);
        }
        Ok(())
    }
    fn owns_shortcut(&self) -> bool {
        if !store::regular(&self.link).unwrap_or(false) {
            return false;
        }
        unsafe {
            if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() {
                return false;
            }
            let ok: windows::core::Result<bool> = (|| {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                link.cast::<IPersistFile>()?
                    .Load(PCWSTR(wide(&self.link).as_ptr()), STGM_READ)?;
                let mut buf = vec![0u16; 32768];
                link.GetPath(&mut buf, null_mut(), 4)?;
                Ok(same(Path::new(&host::wstr(&buf)), &self.exe))
            })();
            CoUninitialize();
            ok.unwrap_or(false)
        }
    }
}

pub fn preflight() -> Result<()> {
    Layout::new()?.preflight()
}
pub fn machine(remove: bool) -> Result<()> {
    if !PACKAGED || !platform::supported() {
        return Err("请使用完整的 Windows 11 x64 安装包。".into());
    }
    unsafe {
        if IsUserAnAdmin() == 0 {
            return Err("请从设置程序发起安装或卸载，并允许管理员操作。".into());
        }
        let guard = CreateMutexW(
            null(),
            1,
            windows_sys::w!(r"Global\ModianWubi-Setup-64DFD239"),
        );
        if guard.is_null() {
            return Err(last());
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            CloseHandle(guard);
            return Err("已有安装程序在运行。".into());
        }
        let result = Layout::new().and_then(|p| if remove { p.uninstall() } else { p.install() });
        ReleaseMutex(guard);
        CloseHandle(guard);
        result
    }
}
pub fn change(remove: bool) -> Result<bool> {
    let state = status();
    if !PACKAGED {
        return Err("当前是开发构建，未嵌入安装组件。".into());
    }
    let question = if remove {
        "卸载墨点五笔的系统组件？\n\n请先用 Win + 空格切换到其他输入法。个人设置和词库会保留。"
    } else if matches!(state, Status::Upgrade(_)) {
        "升级墨点五笔？\n\n更新 32 位和 64 位文本服务，保留个人设置和词库。升级后用 Win + 空格切到其他输入法，再切回墨点五笔。"
    } else if matches!(state, Status::Installed | Status::Incomplete) {
        "重新注册 32 位和 64 位文本服务？\n\n保留个人设置和词库。"
    } else {
        "安装墨点五笔？\n\n将在 Program Files 安装文本服务，为当前用户启用中文输入选项。需要管理员权限，不会修改默认输入法。"
    };
    if !platform::confirm(question) {
        return Ok(false);
    }
    preflight()?;
    let disabled = remove && platform::enable(true).is_ok();
    if let Err(e) = platform::elevate(remove) {
        if disabled && status() == Status::Installed {
            let _ = platform::enable(false);
        }
        return Err(e);
    }
    if !remove {
        if status() != Status::Installed {
            return Err("注册不完整，请检查系统组件。".into());
        }
        platform::enable(false)?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn upgrade_uses_a_new_class_and_only_known_predecessors() {
        let prior = previous_ids();
        assert!(prior.contains(&host::CLASSIC));
        assert!(!prior.contains(&host::CURRENT));
        assert_eq!(legacy("2.0.4").unwrap().id, host::CLASSIC);
        let prior_versioned = host::TipId::release(2, 0, 6);
        assert_eq!(legacy("2.0.6").unwrap().id, prior_versioned);
        assert_eq!(prior.iter().filter(|&&id| id == prior_versioned).count(), 1);
        assert_eq!(prior.iter().filter(|&&id| id == host::CLASSIC).count(), 1);
        assert!(legacy(VERSION).is_none());
        for (i, item) in PREVIOUS.iter().enumerate() {
            assert_ne!(item.id.class, host::CURRENT.class);
            assert_ne!(item.id.profile, host::CURRENT.profile);
            assert!(PREVIOUS[..i].iter().all(|v| v.version != item.version));
        }
    }
    #[test]
    fn staging_preserves_existing_data_and_rolls_back() {
        let root = std::env::temp_dir().join(format!("modian-setup-test-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let file = root.join("old.exe");
        let new = root.join("new.dll");
        fs::write(&file, b"known").unwrap();
        let mut ops = Files::default();
        assert!(ops.put(&file, b"other", false).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"known");
        ops.put(&file, b"other", true).unwrap();
        ops.put(&new, b"service", false).unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"other");
        ops.undo().unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"known");
        assert!(!new.exists());
        fs::remove_file(file).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn rejects_incomplete_packages() {
        assert_eq!(verify().is_ok(), PACKAGED);
        let bad = Blob {
            packed: b"not compressed",
            size: 120,
            digest: "invalid",
        };
        assert!(bad.unpack().is_err());
    }
}
