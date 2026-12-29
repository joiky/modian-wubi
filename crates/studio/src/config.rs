//! The editor keeps a draft. Only a validated save or an explicitly confirmed
//! restore can change the profile. An unrelated frequency update survives a save.
use crate::host::store::{self, LEARN_FILES, LEARN_LIMIT, PROFILE};
use modian_core::{Learning, MAX_ENTRIES, Options, PROFILE_LIMIT, valid_code, valid_entry};
use std::{
    borrow::Cow,
    collections::HashSet,
    fmt::Write,
    fs, io,
    path::{Path, PathBuf},
};
#[cfg(windows)]
use windows_sys::Win32::Globalization::{MB_ERR_INVALID_CHARS, MultiByteToWideChar};
const FILES: [&str; 3] = [PROFILE, LEARN_FILES[0], LEARN_FILES[1]];
const LIMITS: [usize; 3] = [PROFILE_LIMIT, LEARN_LIMIT, LEARN_LIMIT];
const ARCHIVE: &str = "# Modian archive 1\n";
const SECTION: &str = "# Modian learning 1\n";
const ALTERNATE: &str = "# Modian learning 98\n";
type Bytes = [Vec<u8>; 3];
type Result<T> = std::result::Result<T, String>;

fn error(e: io::Error) -> String {
    if cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33))
        || e.kind() == io::ErrorKind::ResourceBusy
    {
        "词库正在由其他窗口更新，请稍后重试。".to_string()
    } else {
        e.to_string()
    }
}
fn read(dir: &Path) -> Result<Bytes> {
    let mut data = Bytes::default();
    for i in 0..3 {
        data[i] = store::optional(&dir.join(FILES[i]), LIMITS[i]).map_err(error)?;
    }
    Ok(data)
}
fn snapshot(dir: &Path) -> Result<Bytes> {
    if !dir.try_exists().map_err(error)? {
        return Ok(Bytes::default());
    }
    // Keep all three files from one save, but never parse or export under the lock.
    let _guard = store::try_lock(dir).map_err(error)?;
    read(dir)
}

fn section<'a>(text: &'a str, marker: &str) -> Option<(&'a str, &'a str)> {
    // A shortcut or a user word can itself end with the literal marker text.
    let (pos, _) = text
        .match_indices(marker)
        .find(|&(pos, _)| pos == 0 || text.as_bytes()[pos - 1] == b'\n')?;
    Some((&text[..pos], &text[pos + marker.len()..]))
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(windows, derive(Default))]
pub struct Data {
    pub options: Options,
    pub learning: [Vec<Learning>; 2],
}
#[cfg(target_os = "macos")]
impl Default for Data {
    fn default() -> Self {
        Self {
            options: Options {
                key_settings: crate::host::SETTINGS_KEY,
                ..Default::default()
            },
            learning: Default::default(),
        }
    }
}
impl Data {
    fn decode(data: [&[u8]; 3]) -> Result<Self> {
        if data.iter().zip(LIMITS).any(|(b, n)| b.len() > n) {
            return Err("设置或词库超过容量上限。".into());
        }
        let options = if data[0].is_empty() {
            Self::default().options
        } else {
            store::read_options(data[0], true).map_err(error)?
        };
        let learning = [
            store::read_learning(data[1]).map_err(error)?,
            store::read_learning(data[2]).map_err(error)?,
        ];
        Ok(Self { options, learning })
    }
    fn archive(&self) -> Result<String> {
        let mut text = String::from(ARCHIVE);
        text.push_str(&self.options.serialize(true));
        for (header, group) in [SECTION, ALTERNATE].into_iter().zip(&self.learning) {
            text.push_str(header);
            for row in group {
                writeln!(text, "{}\t{}\t{}", row.action, row.code, row.word).unwrap();
            }
        }
        if Self::unpack(text.as_bytes())? != *self {
            return Err("备份校验失败。".into());
        }
        Ok(text)
    }
    pub fn unpack(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > 4 * 1024 * 1024 {
            return Err("备份文件过大。".into());
        }
        let text = std::str::from_utf8(bytes)
            .map_err(|_| "备份应为 UTF-8 文本。")?
            .trim_start_matches('\u{feff}');
        let normalized;
        let text = if text.contains('\r') {
            normalized = text.replace("\r\n", "\n");
            &normalized
        } else {
            text
        };
        let text = text
            .strip_prefix(ARCHIVE)
            .ok_or("请使用墨点五笔的完整备份文件。")?;
        let (prefs, tables) = section(text, SECTION).ok_or("缺少调序记录区。")?;
        if !prefs.starts_with("# Modian Wubi ") || !prefs.contains("\n@mode=") {
            return Err("缺少输入方案。".into());
        }
        let (first, second) = section(tables, ALTERNATE).unwrap_or((tables, ""));
        if section(tables, SECTION).is_some()
            || section(second, ALTERNATE).is_some()
            || section(prefs, ALTERNATE).is_some()
        {
            return Err("备份含有重复的词库。".into());
        }
        Self::decode([prefs.as_bytes(), first.as_bytes(), second.as_bytes()])
    }
    pub fn use_options(&mut self, mut options: Options) {
        options.user = std::mem::take(&mut self.options.user);
        self.options = options;
    }
}
pub struct Repository {
    pub root: PathBuf,
    raw: Bytes,
    pub saved: Data,
    pub draft: Data,
    pub blocked: Option<String>,
}
impl Repository {
    pub fn open(root: PathBuf) -> Self {
        let mut repo = Self {
            root,
            raw: Bytes::default(),
            saved: Data::default(),
            draft: Data::default(),
            blocked: None,
        };
        if let Err(e) = repo.reload() {
            repo.blocked = Some(e)
        }
        repo
    }
    pub fn reload(&mut self) -> Result<()> {
        let raw = snapshot(&self.root)?;
        if raw != self.raw {
            self.saved = Data::decode(raw.each_ref().map(Vec::as_slice))?;
            self.raw = raw;
        }
        if self.dirty() {
            self.draft.clone_from(&self.saved);
        }
        self.blocked = None;
        Ok(())
    }
    pub fn dirty(&self) -> bool {
        self.saved != self.draft
    }
    pub fn backup(&self) -> Result<String> {
        let raw = snapshot(&self.root)?;
        if raw == self.raw {
            return self.saved.archive();
        }
        Data::decode(raw.each_ref().map(Vec::as_slice))?.archive()
    }
    pub fn save(&mut self) -> Result<()> {
        self.apply(None)
    }
    pub fn restore(&mut self, data: Data) -> Result<()> {
        self.apply(Some(data))
    }
    fn apply(&mut self, restore: Option<Data>) -> Result<()> {
        if self.blocked.is_some() {
            return Err("当前文件无法完整读取，已停止写入。请先检查设置目录。".into());
        }
        let full = restore.is_some();
        let data = restore.as_ref().unwrap_or(&self.draft);
        let changed = [
            full || self.saved.options != data.options,
            full || self.saved.learning[0] != data.learning[0],
            full || self.saved.learning[1] != data.learning[1],
        ];
        // Prepare only the modified sections before taking the writer lock.
        let mut encoded = Bytes::default();
        let mut options = None;
        if changed[0] {
            data.options.validate()?;
            encoded[0] = data.options.serialize(true).into_bytes();
            let checked = store::read_options(&encoded[0], true).map_err(error)?;
            if checked != data.options {
                return Err("词库中有重复项，或快捷短语格式有误。".into());
            }
            options = Some(checked);
        }
        for (i, group) in data.learning.iter().enumerate() {
            if changed[i + 1] {
                encoded[i + 1] = store::encode_learning(group).map_err(error)?;
            }
        }
        let guard = store::try_lock(&self.root).map_err(error)?;
        let mut raw = read(&self.root)?;
        let mut external = [None, None];
        let mut present = [false; 3];
        for i in 0..3 {
            if self.raw[i] != raw[i] {
                if changed[i] {
                    return Err(format!(
                        "{} 已被其他窗口修改。请先导出草稿或重新载入，再保存。",
                        FILES[i]
                    ));
                }
                if i == 0 {
                    options = Some(store::read_options(&raw[i], true).map_err(error)?);
                } else {
                    external[i - 1] = Some(store::read_learning(&raw[i]).map_err(error)?);
                }
            }
            if changed[i] {
                present[i] =
                    !raw[i].is_empty() || self.root.join(FILES[i]).try_exists().map_err(error)?;
            }
        }
        let mut done: Vec<usize> = Vec::new();
        for i in [1, 2, 0] {
            if !changed[i] || encoded[i] == raw[i] {
                continue;
            }
            let path = self.root.join(FILES[i]);
            let result = store::atomic_write(&path, &encoded[i]);
            if let Err(e) = result {
                let mut failed = false;
                for j in done.into_iter().rev() {
                    let file = self.root.join(FILES[j]);
                    let result = if !present[j] {
                        fs::remove_file(file)
                    } else {
                        store::atomic_write(&file, &raw[j])
                    };
                    if result.is_err() {
                        failed = true
                    }
                }
                if failed {
                    self.blocked = Some("还原旧文件失败，请检查设置文件夹。".into());
                }
                return Err(format!("保存 {} 失败。{}", FILES[i], error(e)));
            }
            done.push(i);
        }
        drop(guard);
        #[cfg(all(target_os = "macos", not(test)))]
        if changed.iter().any(|v| *v) {
            crate::platform::saved();
        }
        for i in done {
            raw[i] = std::mem::take(&mut encoded[i]);
        }
        self.raw = raw;
        if let Some(data) = restore {
            self.draft = data;
        }
        if let Some(options) = options {
            if !changed[0] {
                self.draft.options = options.clone();
            }
            self.saved.options = options;
        }
        for (i, rows) in external.into_iter().enumerate() {
            if let Some(rows) = rows {
                self.draft.learning[i] = rows.clone();
                self.saved.learning[i] = rows;
            } else if changed[i + 1] {
                self.saved.learning[i].clone_from(&self.draft.learning[i]);
            }
        }
        Ok(())
    }
    pub fn export(&self, path: &Path, data: &str) -> Result<()> {
        let target = path
            .parent()
            .ok_or("目标目录无效。")?
            .canonicalize()
            .map_err(error)?;
        if let Ok(root) = self.root.canonicalize()
            && target.as_os_str().eq_ignore_ascii_case(root.as_os_str())
        {
            return Err("请保存到墨点五笔配置文件夹以外的位置。".into());
        }
        store::atomic_write(path, data.as_bytes()).map_err(error)
    }
}
pub fn scheme(text: &str) -> Result<Options> {
    let text = text.trim_start_matches('\u{feff}');
    if !text.starts_with("# Modian Wubi ") || !text.contains("\n@mode=") {
        return Err("无法识别方案文件，请保留文件头和输入方案。".into());
    }
    let next = Options::parse(text, true)?;
    if !next.user.is_empty() {
        return Err("方案中含个人词条，请使用个人词库导入。".into());
    }
    Ok(next)
}
pub fn preset(expert: bool) -> Options {
    Options {
        mode: usize::from(expert),
        automatic: expert,
        complete: !expert,
        phrase_hint: !expert,
        switch_side: if expert { 2 } else { 0 },
        ..Data::default().options
    }
}
fn decode_text(bytes: &[u8]) -> Result<Cow<'_, str>> {
    if bytes.len() > 8 * 1024 * 1024 {
        return Err("词库超过 8 MiB，请只导入个人词条。".into());
    }
    if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
        if !bytes.len().is_multiple_of(2) {
            return Err("UTF-16 文件不完整。".into());
        }
        let native = if bytes[0] == 0xff {
            u16::from_le_bytes
        } else {
            u16::from_be_bytes
        };
        let text: Vec<_> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(native)
            .collect();
        return String::from_utf16(&text)
            .map(Cow::Owned)
            .map_err(|e| e.to_string());
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return Ok(Cow::Borrowed(s));
    }
    #[cfg(target_os = "macos")]
    return encoding_rs::GB18030
        .decode_without_bom_handling_and_without_replacement(bytes)
        .ok_or_else(|| "无法识别文本编码，请使用 UTF-8、UTF-16 或 GB18030。".into());
    #[cfg(windows)]
    {
        let mut out = vec![0u16; bytes.len()];
        let n = unsafe {
            MultiByteToWideChar(
                54936,
                MB_ERR_INVALID_CHARS,
                bytes.as_ptr(),
                bytes.len() as i32,
                out.as_mut_ptr(),
                out.len() as i32,
            )
        };
        if n == 0 {
            return Err("无法识别文本编码，请使用 UTF-8、UTF-16 或 GB18030。".into());
        }
        String::from_utf16(&out[..n as usize])
            .map(Cow::Owned)
            .map_err(|e| e.to_string())
    }
}
pub type Words = Vec<(String, String)>;
fn split_line(line: &str) -> Option<(String, String)> {
    let valid = |code: &str, word: &str| {
        let code = code.trim().to_ascii_lowercase();
        let word = word.trim();
        valid_entry(&code, word).then(|| (code, word.to_owned()))
    };
    if line.contains('\t') {
        let mut parts = line.split('\t');
        let (a, b) = (parts.next()?, parts.next()?);
        return valid(a, b).or_else(|| valid(b, a));
    }
    if let Some((a, b)) = line.split_once('=')
        && let Some(row) = valid(a, b)
    {
        return Some(row);
    }
    if let Some((a, b)) = line.split_once(char::is_whitespace)
        && valid_code(&a.to_ascii_lowercase())
    {
        return valid(a, b);
    }
    let (word, mut code) = line.rsplit_once(char::is_whitespace)?;
    let mut rest = word;
    if code.bytes().all(|b| b.is_ascii_digit()) {
        (rest, code) = word.trim_end().rsplit_once(char::is_whitespace)?;
    }
    valid(code, rest)
}
pub fn import(bytes: &[u8], existing: &Words) -> Result<(Words, usize)> {
    let text = decode_text(bytes)?;
    let lines = text.trim_start_matches('\u{feff}').lines();
    let mut header = lines.clone().any(|l| l.trim() == "...");
    let known: HashSet<_> = existing.iter().collect();
    let mut seen = HashSet::new();
    let mut rows = Vec::new();
    let mut skipped = 0;
    for s in lines {
        let line = s.trim();
        if header {
            header = line != "...";
            continue;
        }
        if line.is_empty() || line.starts_with(['#', ';', '@']) {
            continue;
        }
        if line.len() <= 1024
            && let Some(row) = split_line(line)
            && !known.contains(&row)
            && seen.insert(row.clone())
        {
            if known.len() + seen.len() > MAX_ENTRIES {
                return Err("合并后将超过一万条，请只导入个人词库。".into());
            }
            rows.push(row)
        } else {
            skipped += 1
        }
    }
    Ok((rows, skipped))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    // cargo test -p modian-studio --release --locked --offline synthetic_storage_cost -- --ignored --nocapture
    // Each operation has one warmup and 31 samples. No timing threshold on shared hosts.
    #[test]
    #[ignore = "manual release timings using isolated synthetic data"]
    fn synthetic_storage_cost() {
        use std::{hint::black_box, time::Instant};
        fn median(mut f: impl FnMut()) -> u128 {
            f();
            let mut times = Vec::new();
            for _ in 0..31 {
                let t = Instant::now();
                f();
                times.push(t.elapsed().as_nanos());
            }
            times.sort_unstable();
            times[times.len() / 2]
        }
        for (users, rows) in [(10, 5), (10000, 2048)] {
            let root = test_dir();
            let mut repo = Repository::open(root.clone());
            repo.draft.options.user = (0..users)
                .map(|i| ("aaaa".to_string(), format!("模拟词库{i}")))
                .collect();
            for group in &mut repo.draft.learning {
                *group = (0..rows)
                    .map(|i| Learning::new('A', "khlg", &format!("模拟词条{i}")))
                    .collect();
            }
            repo.save().unwrap();
            let mut service = store::ProfileStore::new(root.clone());
            let mut toggle = false;
            let learning = median(|| {
                toggle = !toggle;
                black_box(
                    service
                        .apply(
                            0,
                            &[Learning::new(
                                'P',
                                "aaaa",
                                if toggle { "甲词" } else { "乙词" },
                            )],
                        )
                        .unwrap(),
                );
                black_box(service.learned(0).unwrap());
            });
            let cached = median(|| {
                black_box(service.learned(0).unwrap());
            });
            let empty = median(|| {
                repo.save().unwrap();
            });
            let dirty = median(|| {
                for _ in 0..32 {
                    black_box(black_box(&repo).dirty());
                }
            }) / 32;
            let save = median(|| {
                repo.draft.options.bold ^= true;
                repo.save().unwrap();
            });
            let autosave = median(|| {
                repo.draft.learning[0].rotate_left(1);
                repo.save().unwrap();
            });
            let read = median(|| {
                repo.reload().unwrap();
            });
            let open = median(|| {
                let fresh = Repository::open(root.clone());
                assert!(fresh.blocked.is_none());
                black_box(fresh);
            });
            let backup = median(|| {
                black_box(repo.backup().unwrap());
            });
            let bytes = repo.backup().unwrap();
            let unpack = median(|| {
                black_box(Data::unpack(bytes.as_bytes()).unwrap());
            });
            assert_eq!(Data::unpack(bytes.as_bytes()).unwrap(), repo.saved);
            eprintln!(
                "users={users} rows/table={rows} median_ns learning_and_poll={learning} cached_poll={cached} dirty={dirty} unchanged_save={empty} options_save={save} learning_save={autosave} reload={read} open={open} backup={backup} unpack={unpack}"
            );
        }
    }
    #[test]
    fn schemes_and_legacy_archive() {
        let mut d = Data {
            options: preset(true),
            ..Default::default()
        };
        d.options.marks.insert('=', "≡".to_string());
        d.options.quick.insert('q', "第一行\r\n第二行\t\\".into());
        d.options.user.push(("wqvb".into(), "你好".into()));
        d.learning[0].push(Learning::new('P', "khlg", "中国"));
        d.learning[1].push(Learning::new('H', "khlg", "中国"));
        let txt = d.archive().unwrap();
        assert_eq!(
            Data::unpack(txt.replace('\n', "\r\n").as_bytes()).unwrap(),
            d
        );
        let first = txt.split_once(ALTERNATE).unwrap().0;
        assert!(Data::unpack(first.as_bytes()).unwrap().learning[1].is_empty());
        assert!(Data::unpack(format!("{txt}{ALTERNATE}").as_bytes()).is_err());
        assert!(scheme(&d.options.serialize(true)).is_err());
        let settings = scheme(&d.options.serialize(false)).unwrap();
        assert!(
            settings.user.is_empty() && settings.mode == 1 && settings.quick == d.options.quick
        );
    }
    #[test]
    fn archive_markers_inside_words_are_plain_text() {
        let mut data = Data::default();
        data.options.quick.insert('q', ALTERNATE.trim_end().into());
        for header in [SECTION, ALTERNATE] {
            data.options
                .user
                .push(("aaa".into(), header.trim_end().into()));
            for group in &mut data.learning {
                group.push(Learning::new('A', "khlg", header.trim_end()));
            }
        }
        let text = data.archive().unwrap();
        assert_eq!(Data::unpack(text.as_bytes()).unwrap(), data);
        assert!(Data::unpack(format!("{text}{SECTION}").as_bytes()).is_err());
    }
    #[test]
    fn personal_import_and_encodings() {
        let s = "---\nname: demo\n...\n你好\tWQVB\t3\nwqvb=你好\nkhlg = 中国\n您好 wqvb 182\nxz0x\t无效";
        let (words, bad) = import(s.as_bytes(), &vec![]).unwrap();
        assert_eq!(bad, 2);
        assert_eq!(words.len(), 3);
        assert_eq!(words[1].1, "中国");
        let mut bytes = vec![0xff, 0xfe];
        bytes.extend(s.encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(import(&bytes, &vec![]).unwrap().0, words);
        let (extra, skipped) = import(s.as_bytes(), &words).unwrap();
        assert!(extra.is_empty());
        assert_eq!(skipped, 5);
        assert_eq!(
            import(b"khlg\t\xd6\xd0\xb9\xfa", &vec![]).unwrap().0[0].1,
            "中国"
        );
    }
    pub(crate) struct TestDir(PathBuf);
    impl std::ops::Deref for TestDir {
        type Target = PathBuf;
        fn deref(&self) -> &PathBuf {
            &self.0
        }
    }
    impl Drop for TestDir {
        fn drop(&mut self) {
            for name in [PROFILE, LEARN_FILES[0], LEARN_FILES[1], "learning.lock"] {
                let _ = fs::remove_file(self.0.join(name));
            }
            let result = fs::remove_dir(&self.0);
            if !std::thread::panicking() {
                result.unwrap();
            }
        }
    }
    pub(crate) fn test_dir() -> TestDir {
        let dir = std::env::temp_dir().join(format!(
            "modian-studio-test-{}-{:?}-{}",
            std::process::id(),
            std::thread::current().id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        TestDir(dir)
    }
    #[test]
    fn protect_concurrent_changes() {
        let dir = test_dir();
        let mut a = Repository::open(dir.clone());
        let mut b = Repository::open(dir.clone());
        a.draft.options = preset(true);
        a.save().unwrap();
        let archive = a.backup().unwrap();
        b.draft.options = preset(false);
        assert!(b.save().is_err());
        b.reload().unwrap();
        store::update_learning(&dir, 0, &[Learning::new('P', "khlg", "中国")]).unwrap();
        b.draft.options.mode = 0;
        b.save().unwrap();
        assert_eq!(b.draft.learning[0].len(), 1);
        assert!(
            a.restore(Data::unpack(archive.as_bytes()).unwrap())
                .is_err()
        );
        b.restore(Data::unpack(archive.as_bytes()).unwrap())
            .unwrap();
        assert_eq!(archive, b.backup().unwrap());
        assert!(!b.dirty());
        assert!(b.export(&dir.join("profile.tsv"), "").is_err());
        b.draft.options.mode = 2;
        assert!(b.dirty());
        b.reload().unwrap();
        assert!(!b.dirty());
        assert_eq!(archive, b.backup().unwrap());
    }

    #[cfg(windows)]
    #[test]
    fn failed_save_rolls_back_both_existing_and_missing_sections() {
        use std::os::windows::fs::OpenOptionsExt;
        #[cfg(windows)]
        use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
        let dir = test_dir();
        let mut repo = Repository::open(dir.clone());
        repo.draft.options.mode = 1;
        repo.draft.learning[0].push(Learning::new('A', "aa", "旧"));
        repo.save().unwrap();
        let before = repo.backup().unwrap();
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(dir.join(PROFILE))
            .unwrap();
        repo.draft.options.mode = 2;
        repo.draft.learning[0].clear();
        repo.draft.learning[1].push(Learning::new('H', "aa", "新"));
        assert!(repo.save().is_err());
        drop(held);
        assert!(repo.dirty());
        assert!(!dir.join(LEARN_FILES[1]).exists());
        assert_eq!(repo.backup().unwrap(), before);
        repo.save().unwrap();
        assert_eq!(Repository::open(dir.clone()).saved, repo.draft);
    }

    #[test]
    fn busy_or_invalid_external_files_never_partially_replace_a_draft() {
        let dir = test_dir();
        let mut repo = Repository::open(dir.clone());
        repo.draft.options.user.push(("aa".into(), "初始".into()));
        repo.save().unwrap();
        repo.draft.options.bold = true;
        let lock = store::try_lock(&dir).unwrap();
        assert!(repo.reload().is_err());
        assert!(repo.backup().is_err());
        assert!(repo.dirty());
        drop(lock);

        let external = dir.join(LEARN_FILES[1]);
        store::atomic_write(&external, b"bad").unwrap();
        assert!(repo.save().is_err());
        assert_eq!(fs::read(dir.join(PROFILE)).unwrap(), repo.raw[0]);
        assert_eq!(fs::read(&external).unwrap(), b"bad");
        assert!(repo.dirty());
        fs::remove_file(external).unwrap();
        repo.save().unwrap();
        assert!(repo.saved.options.bold);

        let mut second = Repository::open(dir.clone());
        second.draft.options.mode = 2;
        second.save().unwrap();
        repo.draft.learning[1].push(Learning::new('P', "aa", "并发"));
        repo.save().unwrap();
        assert_eq!(repo.saved.options.mode, 2);
        assert_eq!(repo.draft, Repository::open(dir.clone()).saved);
    }
}
