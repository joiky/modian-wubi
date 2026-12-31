use std::collections::{BTreeMap, HashSet};
use std::fmt::Write;

/// Profile keys and bounds are shared by all hosts. The Windows spelling
/// remains the on-disk format, so upgrades can read existing files unchanged.
#[derive(Debug, Clone, Copy)]
pub struct Rule {
    pub key: &'static str,
    pub default: usize,
    pub min: usize,
    pub max: usize,
}

macro_rules! schema {
    (flags {$($f:ident => $fk:literal, $fd:literal;)*}
     numbers {$($n:ident => $nk:literal, $nd:literal, $min:literal,$max:literal;)*}
     strings {$($s:ident => $sk:literal, $sd:literal;)*}) => {
        #[derive(Debug, Clone, PartialEq, Eq)]
        pub struct Options {
            $(pub $f:bool,)* $(pub $n:usize,)* $(pub $s:String,)*
            pub marks:BTreeMap<char,String>,
            pub quick:BTreeMap<char,String>,
            pub user:Vec<(String,String)>,
        }
        impl Default for Options {
            fn default()->Self { Self { $($f:$fd,)*$($n:$nd,)*$($s:$sd.to_owned(),)*
                marks:BTreeMap::new(),quick:BTreeMap::new(),user:Vec::new() } }
        }
        pub const RULES:&[Rule]=&[
            $(Rule {key:$fk,default:$fd as usize,min:0,max:1},)*
            $(Rule {key:$nk,default:$nd,min:$min,max:$max},)*
        ];
        pub const TEXT_FIELDS:&[(&str,&str)]=&[$(($sk,$sd),)*];
        impl Options {
            pub fn number(&self,k:&str)->Option<usize>{
                match k { $($fk=>Some(self.$f as usize),)*$($nk=>Some(self.$n),)*_=>None }
            }
            pub fn set_number(&mut self,k:&str,v:usize)->bool{
                match k { $($fk if v<2=> self.$f=v!=0,)*$($nk if ($min..=$max).contains(&v)=>self.$n=v,)*_=>return false }
                true
            }
            pub fn field(&self,k:&str)->Option<&str>{
                match k { $($sk=>Some(self.$s.as_str()),)*_=>None }
            }
            pub fn field_mut(&mut self,k:&str)->Option<&mut String>{
                match k { $($sk=>Some(&mut self.$s),)*_=>None }
            }
        }
    };
}
schema! {
    flags {
        automatic => "automatic", true;
        complete => "complete", true;
        punctuation => "punctuation", true;
        full_width => "fullWidth", false;
        traditional => "traditional", false;
        shortcuts => "shortcuts", true;
        shift_switch => "shiftSwitch", true;
        repeat => "repeat", true;
        show_code => "showCode", true;
        vertical => "vertical", false;
        compact => "compact", true;
        start_english => "startEnglish", false;
        shift_pick => "shiftPick", false;
        shift_english => "shiftEnglish", true;
        english_word_spaces => "englishWordSpaces", true;
        temp_chinese => "tempChinese", true;
        single_only => "singleOnly", false;
        phrase_full => "phraseFull", false;
        erase_invalid => "eraseInvalid", false;
        rollover => "rollover", true;
        wide_space => "wideSpace", false;
        common_only => "commonOnly", false;
        proofread => "proofread", false;
        wildcard_z => "wildcardZ", true;
        brackets => "brackets", true;
        tab_pages => "tabPages", true;
        arrow_pages => "arrowPages", false;
        numpad => "numpad", true;
        show_number => "showNumber", true;
        follow => "follow", true;
        force_follow => "forceFollow", false;
        inline_code => "inlineCode", true;
        bold => "bold", false;
        mouse_select => "mouseSelect", true;
        wheel => "wheel", true;
        auto_rank => "autoRank", false;
        predict => "predict", false;
        phrase_hint => "phraseHint", false;
        smart_hide => "smartHide", false;
        manual_rank => "manualRank", true;
        alert_empty => "alertEmpty", false;
        alert_many => "alertMany", false;
        key_sound => "keySound", false;
        clock_words => "clockWords", true;
        number_words => "numberWords", true;
        repeat_drop => "repeatDrop", false;
        english_fallback => "englishFallback", true;
        space_invalid => "spaceInvalid", false;
        show_mode => "showMode", true;
    }
    numbers {
        mode => "mode", 0,0,2;
        theme => "theme", 0,0,2;
        skin => "skin", 0,0,12;
        font_size => "fontSize", 14,12,36;
        page_size => "pageSize", 5,3,9;
        switch_side => "switchSide", 0,0,2;
        temp_key => "tempKey", 59,0,126;
        temp_space => "tempSpace", 0,0,2;
        pinyin_key => "pinyinKey", 96,0,126;
        enter_action => "enterAction", 0,0,2;
        second_key => "secondKey", 59,0,126;
        third_key => "thirdKey", 39,0,126;
        prev_key => "prevKey", 45,0,126;
        next_key => "nextKey", 61,0,126;
        accent => "accent", 0,0,5;
        gap => "gap", 4,0,42;
        status_bar => "statusBar", 0,0,2;
        auto_phrase => "autoPhrase", 0,0,2;
        key_settings => "keySettings", 891,0,1023;
        key_dictionary => "keyDictionary", 890,0,1023;
        key_scheme => "keyScheme", 476,0,1023;
        key_script => "keyScript", 330,0,1023;
        key_punctuation => "keyPunctuation", 446,0,1023;
        key_width => "keyWidth", 544,0,1023;
        key_symbols => "keySymbols", 539,0,1023;
        key_lookup => "keyLookup", 447,0,1023;
        key_single => "keySingle", 0,0,1023;
        key_status => "keyStatus", 0,0,1023;
        key_language => "keyLanguage", 0,0,1023;
        key_rare => "keyRare", 0,0,1023;
        code_style => "codeStyle", 0,0,2;
        general_tone => "generalTone", 0,0,3;
        hide_count => "hideCount", 5,2,12;
        shift_action => "shiftAction", 0,0,2;
        key_add => "keyAdd", 443,0,1023;
        table => "table", 0,0,1;
        quick_key => "quickKey", 39,0,126;
    }
    strings {
        triggers => "triggers", "www. http: https: ftp: mailto:";
        decimal_marks => "decimalMarks", ".,";
        typeface => "typeface", "Microsoft YaHei UI";
        symbols => "symbols", "，。！？；：“”‘’（）《》【】〈〉、…—·～￥＠＃％＆＊";
        math => "math", "±×÷＝≠≈≤≥＜＞∞∑∏∫√∝∈∪∩∅⊂⊃∴∵∠⊥∥πΔ";
        units => "units", "℃℉㎜㎝㎞㎡㎥㎎㎏㎖ℓ‰°′″ΩμΔαβγδλσΦ";
        serials => "serials", "①②③④⑤⑥⑦⑧⑨⑩⑪⑫⑬⑭⑮⑯⑰⑱⑲⑳ⅠⅡⅢⅣⅤⅥⅦⅧⅨⅩ";
        custom => "custom", "★☆✓✔✗✘●○◆◇■□▲△→←↑↓↔⇒※§©®™";
        date_pattern => "datePattern", "M月d日";
        time_pattern => "timePattern", "HH时mm分";
        now_pattern => "nowPattern", "yyyy年M月d日 HH时mm分ss秒";
    }
}

pub const PROFILE_LIMIT: usize = 2 * 1024 * 1024;
pub const MAX_ENTRIES: usize = 10_000;
pub fn valid_code(code: &str) -> bool {
    (1..=4).contains(&code.len()) && code.bytes().all(|b| (b'a'..=b'y').contains(&b))
}
fn plain(text: &str, n: usize) -> bool {
    text.encode_utf16().count() <= n && !text.chars().any(char::is_control)
}
pub fn valid_entry(code: &str, word: &str) -> bool {
    valid_code(code) && !word.is_empty() && plain(word, 64)
}
pub fn encode_phrase(s: &str) -> String {
    s.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\t', "\\t")
}
fn decode_phrase(s: &str) -> Option<String> {
    let mut chars = s.chars();
    let mut out = String::new();
    while let Some(c) = chars.next() {
        if c == '\\' {
            out.push_str(match chars.next()? {
                'n' => "\r\n",
                't' => "\t",
                '\\' => "\\",
                _ => return None,
            })
        } else {
            out.push(c)
        }
    }
    Some(out)
}
pub fn valid_chord(value: usize) -> bool {
    let k = value & 255;
    if !(256..=1023).contains(&value) {
        return false;
    }
    if value < 512 && (matches!(k, 48..=57) || b"CVXAZYSFW".contains(&(k as u8))) {
        return false;
    }
    if (512..768).contains(&value) && !matches!(k, 27 | 32 | 112..=123) {
        return false;
    }
    matches!(k,48..=57|65..=90|112..=123|27|32|186..=192|219..=222)
}
pub fn one(s: &str) -> Option<char> {
    let mut c = s.chars();
    let a = c.next()?;
    c.next().is_none().then_some(a)
}
impl Options {
    fn assign(&mut self, k: &str, v: &str) -> bool {
        if !plain(v, 512) {
            return false;
        }
        if let Some(ch) = k
            .strip_prefix("mark.")
            .and_then(one)
            .filter(char::is_ascii_punctuation)
        {
            if v.is_empty() || !plain(v, 16) {
                return false;
            }
            self.marks.insert(ch, v.into());
        } else if let Some(ch) = k
            .strip_prefix("quick.")
            .and_then(one)
            .filter(char::is_ascii_lowercase)
        {
            if v.is_empty() {
                return false;
            }
            let Some(phrase) = decode_phrase(v) else {
                return false;
            };
            self.quick.insert(ch, phrase);
        } else if let Some(field) = self.field_mut(k) {
            *field = v.to_owned();
        } else if v.bytes().all(|ch| ch.is_ascii_digit())
            && let Ok(n) = v.parse::<usize>()
        {
            return self.set_number(k, n);
        } else {
            return false;
        }
        true
    }
    /// Read a v1.x or v2 profile. Strict input for the editor, tolerant input
    /// for text services so a corrupt option never prevents ordinary typing.
    pub fn parse(input: &str, strict: bool) -> Result<Self, String> {
        if input.len() > PROFILE_LIMIT {
            return Err("设置文件超过 2 MiB。".into());
        }
        let mut out = Self::default();
        let mut settings = HashSet::new();
        let mut entries = HashSet::new();
        for (line_no, line) in input.trim_start_matches('\u{feff}').lines().enumerate() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let ok = if let Some(s) = line.strip_prefix('@') {
                let start = if s.starts_with("mark.") { 6 } else { 0 };
                s.get(start..).and_then(|p| p.find('=')).is_some_and(|pos| {
                    let (k, v) = s.split_at(start + pos);
                    (!strict || settings.insert(k)) && out.assign(k, &v[1..])
                })
            } else if let Some((k, v)) = line.split_once('\t')
                && valid_entry(k, v)
                && out.user.len() < MAX_ENTRIES
            {
                if entries.insert(line) {
                    out.user.push((k.into(), v.into()));
                }
                true
            } else {
                false
            };
            if !ok && strict {
                return Err(format!(
                    "第 {} 行含有无效、重复或超出范围的设置或词条。",
                    line_no + 1
                ));
            }
        }
        if strict {
            out.validate()?;
        }
        Ok(out)
    }
    pub fn validate(&self) -> Result<(), String> {
        let mut taken = HashSet::new();
        for r in RULES {
            let v = self.number(r.key).unwrap();
            if v < r.min || v > r.max {
                return Err(format!("选项 {} 超出允许范围。", r.key));
            }
            if r.key.starts_with("key")
                && r.key != "keySound"
                && v != 0
                && (!valid_chord(v) || !taken.insert(v))
            {
                return Err("快捷键重复或无效，请在「快捷键」中调整。".into());
            }
        }
        for &(k, _) in TEXT_FIELDS {
            let v = self.field(k).unwrap();
            let short = matches!(k, "typeface" | "datePattern" | "timePattern" | "nowPattern");
            if !plain(v, if short { 48 } else { 512 })
                || (v.trim().is_empty() && !matches!(k, "triggers" | "decimalMarks"))
            {
                return Err(format!("请检查 {} 的内容和长度。", k));
            }
        }
        if self.typeface.contains([':', '/', '\\', '#']) {
            return Err("请填写已安装的字体名称。".into());
        }
        if !self.decimal_marks.bytes().all(|b| b.is_ascii_punctuation()) {
            return Err("数字后半角标点只能填半角符号。".into());
        }
        for p in self.triggers.split_whitespace() {
            if !(2..=9).contains(&p.len())
                || !p.is_ascii()
                || !p.as_bytes()[p.len() - 1].is_ascii_punctuation()
                || !p.as_bytes()[..p.len() - 1]
                    .iter()
                    .all(u8::is_ascii_lowercase)
            {
                return Err("自动英文前缀应为 1 到 8 个小写字母加一个半角符号。".into());
            }
        }
        for v in [
            self.quick_key,
            self.temp_key,
            self.pinyin_key,
            self.second_key,
            self.third_key,
            self.prev_key,
            self.next_key,
        ] {
            if v != 0 && !(v as u8).is_ascii_punctuation() {
                return Err("请使用半角标点作为引导键、选重键和翻页键。".into());
            }
        }
        if self.temp_key != 0 && self.temp_key == self.pinyin_key {
            return Err("临时英文与临时拼音不能使用同一按键。".into());
        }
        if !self.quick.is_empty()
            && self.quick_key != 0
            && [self.temp_key, self.pinyin_key].contains(&self.quick_key)
        {
            return Err("快捷短语引导键与临时输入按键重复。".into());
        }
        taken.clear();
        for v in [
            self.prev_key,
            self.next_key,
            if self.shortcuts { self.second_key } else { 0 },
            if self.shortcuts { self.third_key } else { 0 },
        ] {
            if v != 0 && !taken.insert(v) {
                return Err("选重键与翻页键不能重复。".into());
            }
        }
        if self
            .marks
            .iter()
            .any(|(k, v)| !k.is_ascii_punctuation() || v.is_empty() || !plain(v, 16))
        {
            return Err("标点映射必须在 1 至 16 个字符之间。".into());
        }
        if self
            .quick
            .iter()
            .any(|(k, v)| !k.is_ascii_lowercase() || v.is_empty() || !plain(&encode_phrase(v), 512))
        {
            return Err(
                "请检查快捷短语。每条最多 512 个字符，换行、制表符和反斜杠按两个字符计算。".into(),
            );
        }
        if self.user.len() > MAX_ENTRIES || self.user.iter().any(|(k, v)| !valid_entry(k, v)) {
            return Err("请检查个人词库的编码和内容，最多可保存一万条。".into());
        }
        Ok(())
    }
    pub fn serialize(&self, with_entries: bool) -> String {
        let mut s = "# Modian Wubi 2\n".to_string();
        for r in RULES {
            writeln!(s, "@{}={}", r.key, self.number(r.key).unwrap()).unwrap();
        }
        for &(k, _) in TEXT_FIELDS {
            writeln!(s, "@{k}={}", self.field(k).unwrap()).unwrap();
        }
        for (k, v) in &self.marks {
            writeln!(s, "@mark.{k}={v}").unwrap();
        }
        for (k, v) in &self.quick {
            writeln!(s, "@quick.{k}={}", encode_phrase(v)).unwrap();
        }
        if with_entries {
            for (k, v) in &self.user {
                writeln!(s, "{k}\t{v}").unwrap();
            }
        }
        s
    }
}
