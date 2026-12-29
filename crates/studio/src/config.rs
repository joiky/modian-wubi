//! The editor keeps a draft. Only a validated save or an explicitly confirmed
//! restore can change the profile. An unrelated frequency update survives a save.
use modian_core::{Learning, MAX_ENTRIES, Options, PROFILE_LIMIT, valid_code, valid_entry};
use modian_windows::store::{self, LEARN_FILES, LEARN_LIMIT, PROFILE};
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
};
use windows_sys::Win32::Globalization::{MB_ERR_INVALID_CHARS, MultiByteToWideChar};
const FILES: [&str; 3] = [PROFILE, LEARN_FILES[0], LEARN_FILES[1]];
const LIMITS: [usize; 3] = [PROFILE_LIMIT, LEARN_LIMIT, LEARN_LIMIT];
const ARCHIVE: &str = "# Modian archive 1\n";
const SECTION: &str = "# Modian learning 1\n";
const ALTERNATE: &str = "# Modian learning 98\n";
type Bytes = [Vec<u8>; 3];
type Result<T> = std::result::Result<T, String>;

fn error(e: io::Error) -> String {
    if e.raw_os_error() == Some(32) {
        "词库正在由其他窗口更新，请稍后重试。".to_string()
    } else {
        e.to_string()
    }
}
fn read(dir: &Path) -> Result<Bytes> {
    if dir.try_exists().map_err(error)? && !store::directory(dir).map_err(error)? {
        return Err("设置目录不是普通文件夹。".into());
    }
    let mut data = Bytes::default();
    for i in 0..3 {
        data[i] = store::optional(&dir.join(FILES[i]), LIMITS[i]).map_err(error)?;
    }
    Ok(data)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Data {
    pub options: Options,
    pub learning: [Vec<Learning>; 2],
}
impl Data {
    fn decode(data: &Bytes) -> Result<Self> {
        let options = store::read_options(&data[0], true).map_err(error)?;
        let learning = [
            store::read_learning(&data[1]).map_err(error)?,
            store::read_learning(&data[2]).map_err(error)?,
        ];
        Ok(Self { options, learning })
    }
    fn encode(&self) -> Result<Bytes> {
        self.options.validate()?;
        let profile = self.options.serialize(true).into_bytes();
        let data = [
            profile,
            store::encode_learning(&self.learning[0]).map_err(error)?,
            store::encode_learning(&self.learning[1]).map_err(error)?,
        ];
        if data.iter().zip(LIMITS).any(|(b, n)| b.len() > n) {
            return Err("设置或词库超过容量上限。".into());
        }
        if Self::decode(&data)? != *self {
            return Err("词库中有重复项，或快捷短语格式有误。".into());
        }
        Ok(data)
    }
    fn archive(&self) -> Result<String> {
        let mut text = String::from(ARCHIVE);
        text.push_str(&self.options.serialize(true));
        for (header, group) in [SECTION, ALTERNATE].into_iter().zip(&self.learning) {
            text.push_str(header);
            for row in group {
                text.push_str(&row.line());
                text.push('\n')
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
            .trim_start_matches('\u{feff}')
            .replace("\r\n", "\n");
        let text = text
            .strip_prefix(ARCHIVE)
            .ok_or("请使用墨点五笔的完整备份文件。")?;
        let (prefs, tables) = text
            .split_once("\n# Modian learning 1\n")
            .ok_or("缺少调序记录区。")?;
        if !prefs.starts_with("# Modian Wubi ") || !prefs.contains("\n@mode=") {
            return Err("缺少输入方案。".into());
        }
        let (first, second) = tables.split_once(ALTERNATE).unwrap_or((tables, ""));
        if tables.contains(SECTION) || second.contains(ALTERNATE) || prefs.contains(ALTERNATE) {
            return Err("备份含有重复的词库。".into());
        }
        let data = [
            prefs.as_bytes().to_vec(),
            first.as_bytes().to_vec(),
            second.as_bytes().to_vec(),
        ];
        let decoded = Self::decode(&data)?;
        decoded.encode()?;
        Ok(decoded)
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
        let raw = read(&self.root)?;
        let saved = Data::decode(&raw)?;
        self.draft = saved.clone();
        self.raw = raw;
        self.saved = saved;
        self.blocked = None;
        Ok(())
    }
    pub fn dirty(&self) -> bool {
        self.saved != self.draft
    }
    pub fn backup(&self) -> Result<String> {
        let _guard = store::try_lock(&self.root).map_err(error)?;
        Data::decode(&read(&self.root)?)?.archive()
    }
    pub fn save(&mut self) -> Result<()> {
        self.apply(self.draft.clone(), false)
    }
    pub fn restore(&mut self, data: Data) -> Result<()> {
        self.apply(data, true)
    }
    fn apply(&mut self, data: Data, full: bool) -> Result<()> {
        if self.blocked.is_some() {
            return Err("当前文件无法完整读取，已停止写入。请先检查设置目录。".into());
        }
        let encoded = data.encode()?;
        let _guard = store::try_lock(&self.root).map_err(error)?;
        let old = read(&self.root)?;
        let mut new = old.clone();
        for i in 0..3 {
            let changed = full
                || if i == 0 {
                    self.saved.options != data.options
                } else {
                    self.saved.learning[i - 1] != data.learning[i - 1]
                };
            if changed {
                if self.raw[i] != old[i] {
                    return Err(format!(
                        "{} 已被其他窗口修改。请先导出草稿或重新载入，再保存。",
                        FILES[i]
                    ));
                }
                new[i].clone_from(&encoded[i]);
            }
        }
        let verified = Data::decode(&new)?;
        let mut present = [false; 3];
        for (i, file) in FILES.iter().enumerate() {
            present[i] = self.root.join(file).try_exists().map_err(error)?;
        }
        let mut done: Vec<usize> = Vec::new();
        for i in [1, 2, 0] {
            if new[i] == old[i] {
                continue;
            }
            let path = self.root.join(FILES[i]);
            let result = store::atomic_write(&path, &new[i]);
            if let Err(e) = result {
                let mut failed = false;
                for j in done.into_iter().rev() {
                    let file = self.root.join(FILES[j]);
                    let result = if !present[j] {
                        fs::remove_file(file)
                    } else {
                        store::atomic_write(&file, &old[j])
                    };
                    if result.is_err() {
                        failed = true
                    }
                }
                if failed {
                    self.blocked = Some("还原旧文件失败，请检查设置文件夹。".into());
                }
                return Err(error(e));
            }
            done.push(i);
        }
        self.raw = new;
        self.saved = verified.clone();
        self.draft = verified;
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
        ..Default::default()
    }
}
fn decode_text(bytes: &[u8]) -> Result<String> {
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
        return String::from_utf16(&text).map_err(|e| e.to_string());
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return Ok(s.to_string());
    }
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
    String::from_utf16(&out[..n as usize]).map_err(|e| e.to_string())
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
    let mut seen: HashSet<_> = existing.iter().cloned().collect();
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
            && seen.insert(row.clone())
        {
            if seen.len() > MAX_ENTRIES {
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
mod tests {
    use super::*;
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
    fn personal_import_and_encodings() {
        let s = "---\nname: demo\n...\n你好\tWQVB\t3\nwqvb=你好\nkhlg = 中国\n您好 wqvb 182\nxz0x\t无效";
        let (words, bad) = import(s.as_bytes(), &vec![]).unwrap();
        assert_eq!(bad, 2);
        assert_eq!(words.len(), 3);
        assert_eq!(words[1].1, "中国");
        let mut bytes = vec![0xff, 0xfe];
        bytes.extend(s.encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(import(&bytes, &vec![]).unwrap().0, words);
        assert_eq!(
            import(b"khlg\t\xd6\xd0\xb9\xfa", &vec![]).unwrap().0[0].1,
            "中国"
        );
    }
    #[test]
    fn protect_concurrent_changes() {
        let dir = std::env::temp_dir().join(format!(
            "modian-studio-test-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir(&dir).unwrap();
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
        fs::remove_dir_all(dir).unwrap();
    }
}
