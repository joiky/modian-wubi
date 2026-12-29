use crate::Options;

/// The host supplies local civil time. Keeping time zones and system clocks
/// out of the engine also makes replaying an input sequence deterministic.
#[derive(Clone, Copy, Debug, Default)]
pub struct Clock {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    /// Sunday is 0, Saturday is 6.
    pub weekday: u16,
}
const SMALL: [char; 10] = ['零', '一', '二', '三', '四', '五', '六', '七', '八', '九'];
const UPPER: [char; 10] = ['零', '壹', '贰', '叁', '肆', '伍', '陆', '柒', '捌', '玖'];
fn digits(s: &str, upper: bool) -> String {
    let alphabet = if upper { UPPER } else { SMALL };
    s.chars()
        .map(|c| c.to_digit(10).map_or(c, |d| alphabet[d as usize]))
        .collect()
}
fn integer(s: &str, financial: bool) -> String {
    let digits_set = if financial { UPPER } else { SMALL };
    let units = if financial {
        [' ', '拾', '佰', '仟']
    } else {
        [' ', '十', '百', '千']
    };
    let s = s.trim_start_matches('0');
    if s.is_empty() {
        return "零".into();
    }
    if s.len() > 16 {
        return digits(s, financial);
    }
    let (mut zero, mut group) = (false, false);
    let mut out = String::new();
    for (n, d) in s.bytes().enumerate() {
        let left = s.len() - n - 1;
        let v = (d - b'0') as usize;
        if v != 0 {
            if zero {
                out.push('零');
                zero = false
            }
            if !out.is_empty() || v != 1 || left % 4 != 1 || financial {
                out.push(digits_set[v])
            }
            if !left.is_multiple_of(4) {
                out.push(units[left % 4])
            }
            group = true;
        } else {
            zero = !out.is_empty()
        }
        if left.is_multiple_of(4) && group {
            out.push_str(["", "万", "亿", "万亿"][left / 4]);
            group = false;
        }
    }
    out
}
impl Clock {
    fn format(self, mut pattern: &str) -> String {
        let fields = [
            ("yyyy", self.year),
            ("MM", self.month),
            ("dd", self.day),
            ("HH", self.hour),
            ("mm", self.minute),
            ("ss", self.second),
            ("M", self.month),
            ("d", self.day),
            ("H", self.hour),
        ];
        let mut out = String::new();
        while !pattern.is_empty() && out.len() < 480 {
            if let Some(&(token, n)) = fields.iter().find(|(k, _)| pattern.starts_with(k)) {
                if token.len() == 2 && n < 10 {
                    out.push('0')
                }
                out.push_str(&n.to_string());
                pattern = &pattern[token.len()..];
            } else {
                let c = pattern.chars().next().unwrap();
                out.push(c);
                pattern = &pattern[c.len_utf8()..];
            }
        }
        out
    }
    fn year_text(self) -> String {
        digits(&self.year.to_string(), false).replace('零', "〇")
    }
    fn month_day(self) -> String {
        format!(
            "{}月{}日",
            integer(&self.month.to_string(), false),
            integer(&self.day.to_string(), false)
        )
    }
    pub(crate) fn suggestions(self, code: &str, o: &Options) -> Vec<String> {
        match code {
            "year" => vec![self.format("yyyy年"), format!("{}年", self.year_text())],
            "date" => vec![
                self.format(&o.date_pattern),
                self.format("yyyy年M月d日"),
                self.format("yyyy-MM-dd"),
                self.month_day(),
            ],
            "week" => {
                let ch = "日一二三四五六"
                    .chars()
                    .nth(self.weekday as usize)
                    .unwrap_or('日');
                vec![format!("星期{ch}"), format!("周{ch}")]
            }
            "time" => vec![
                self.format(&o.time_pattern),
                self.format("HH:mm:ss"),
                self.format("HH:mm"),
            ],
            "now" => vec![
                self.format(&o.now_pattern),
                self.format("yyyy-MM-dd HH:mm:ss"),
            ],
            _ => vec![],
        }
    }
    fn parse_date(text: &str) -> Option<Self> {
        let mut iter = text.split('.');
        let (y, m, d) = (iter.next()?, iter.next()?, iter.next()?);
        if y.len() != 4 || m.len() > 2 || d.len() > 2 || iter.next().is_some() {
            return None;
        }
        let (year, month, day) = (
            y.parse::<u16>().ok()?,
            m.parse::<u16>().ok()?,
            d.parse::<u16>().ok()?,
        );
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let max = match month {
            2 if leap => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            1..=12 => 31,
            _ => return None,
        };
        if year < 1601 || !(1..=max).contains(&day) {
            return None;
        }
        Some(Self {
            year,
            month,
            day,
            ..Self::default()
        })
    }
}
pub fn format_number(text: &str) -> Vec<String> {
    if text.is_empty()
        || text.len() > 35
        || !text
            .bytes()
            .all(|b| b.is_ascii_digit() || b".,-".contains(&b))
    {
        return vec![];
    }
    if text.matches('.').count() == 2 {
        let Some(t) = Clock::parse_date(text) else {
            return vec![];
        };
        return vec![
            t.format("yyyy年M月d日"),
            format!("{}年{}", t.year_text(), t.month_day()),
            t.format("yyyy-MM-dd"),
        ];
    }
    let (sign, number) = text.strip_prefix('-').map_or(("", text), |s| ("负", s));
    let (whole, part) = number.split_once('.').unwrap_or((number, ""));
    if whole.is_empty() || number.ends_with('.') || !part.bytes().all(|b| b.is_ascii_digit()) {
        return vec![];
    }
    if whole.contains(',')
        && whole
            .split(',')
            .enumerate()
            .any(|(i, s)| s.len() != 3 && (i > 0 || s.is_empty() || s.len() > 3))
    {
        return vec![];
    }
    let whole = whole.replace(',', "");
    if !whole.bytes().all(|b| b.is_ascii_digit()) {
        return vec![];
    }
    let decimal = if part.is_empty() {
        String::new()
    } else {
        format!("点{}", digits(part, false))
    };
    let first = format!("{sign}{}{decimal}", integer(&whole, false));
    let third = format!("{sign}{}{decimal}", digits(&whole, false));
    let mut second = format!("{sign}{}", integer(&whole, true));
    if part.len() <= 2 && whole.len() <= 16 {
        second.push('元');
        let digit = |i: usize| part.as_bytes().get(i).map_or(0, |n| (n - b'0') as usize);
        let (j, f) = (digit(0), digit(1));
        if j != 0 {
            second.push(UPPER[j]);
            second.push('角')
        }
        if j == 0 && f != 0 && !whole.trim_matches('0').is_empty() {
            second.push('零')
        }
        if f != 0 {
            second.push(UPPER[f]);
            second.push('分')
        }
        if j == 0 && f == 0 {
            second.push('整')
        }
    } else if !part.is_empty() {
        second.push('点');
        second.push_str(&digits(part, true))
    }
    vec![first, second, third]
}
