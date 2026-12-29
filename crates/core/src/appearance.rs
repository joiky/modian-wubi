//! A shared, OS-independent visual vocabulary. Skin numbers are persisted in
//! profiles, so new entries must be appended. All colours are sRGB 0xRRGGBB.
use crate::Options;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Highlight {
    Block,
    Pill,
    Outline,
    Underline,
    Rail,
    Seal,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Motif {
    Ink,
    Bamboo,
    Waves,
    Plum,
    Lantern,
    Moon,
    Mountain,
    Cloud,
    Seal,
    Weave,
    Lotus,
    Snow,
    Ginkgo,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Palette {
    pub canvas: u32,
    pub paper: u32,
    pub ink: u32,
    pub muted: u32,
    pub edge: u32,
    pub accent: u32,
    pub on_accent: u32,
    pub soft: u32,
    pub detail: u32,
}

impl Palette {
    const fn new(
        [
            canvas,
            paper,
            ink,
            muted,
            edge,
            accent,
            on_accent,
            soft,
            detail,
        ]: [u32; 9],
    ) -> Self {
        Self {
            canvas,
            paper,
            ink,
            muted,
            edge,
            accent,
            on_accent,
            soft,
            detail,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Skin {
    pub name: &'static str,
    pub tone: &'static str,
    pub radius: u8,
    pub highlight: Highlight,
    pub motif: Motif,
    pub serif: bool,
    pub light: Palette,
    pub dark: Palette,
}

pub const SKINS: [Skin; 13] = [
    Skin {
        name: "墨点青",
        tone: "松绿",
        radius: 8,
        highlight: Highlight::Block,
        motif: Motif::Ink,
        serif: false,
        light: Palette::new([
            0xF7F9F9, 0xFFFFFF, 0x1C2E31, 0x52676B, 0xE0E7E7, 0x086557, 0xFFFFFF, 0xE2F2ED,
            0xBB7447,
        ]),
        dark: Palette::new([
            0x111D1E, 0x1A292B, 0xE5F4EF, 0xA9C2BF, 0x334A4B, 0x7BD7BC, 0x102B26, 0x253F3D,
            0xE7B68C,
        ]),
    },
    Skin {
        name: "竹影",
        tone: "新竹",
        radius: 4,
        highlight: Highlight::Rail,
        motif: Motif::Bamboo,
        serif: false,
        light: Palette::new([
            0xF5F8EF, 0xFFFFF9, 0x263821, 0x56664B, 0xD7E0CC, 0x3D642F, 0xFFFFFF, 0xE6F0D8,
            0x908131,
        ]),
        dark: Palette::new([
            0x161F17, 0x1D2A1D, 0xEBF4DE, 0xB9C9AB, 0x394F34, 0xABD184, 0x1E311B, 0x2C402A,
            0xD7CC7F,
        ]),
    },
    Skin {
        name: "青海波",
        tone: "群青",
        radius: 14,
        highlight: Highlight::Pill,
        motif: Motif::Waves,
        serif: false,
        light: Palette::new([
            0xF1F6FD, 0xFBFDFF, 0x193553, 0x4E637B, 0xD4E0EF, 0x1D5595, 0xFFFFFF, 0xDFEDFC,
            0x258A9D,
        ]),
        dark: Palette::new([
            0x101D31, 0x192943, 0xE5F1FF, 0xB0C4DF, 0x344E71, 0x96C6FF, 0x102748, 0x243D60,
            0x6BD2D7,
        ]),
    },
    Skin {
        name: "梅花笺",
        tone: "胭脂",
        radius: 6,
        highlight: Highlight::Outline,
        motif: Motif::Plum,
        serif: true,
        light: Palette::new([
            0xFCF3F5, 0xFFFBFB, 0x492333, 0x795361, 0xECD5DB, 0x9C3154, 0xFFFFFF, 0xF9E5EC,
            0x954D35,
        ]),
        dark: Palette::new([
            0x25171D, 0x35232C, 0xFFE8F0, 0xD6B2BF, 0x5C3948, 0xFFABC5, 0x42152B, 0x4B2D3B,
            0xE7B596,
        ]),
    },
    Skin {
        name: "上元灯",
        tone: "丹橘",
        radius: 9,
        highlight: Highlight::Seal,
        motif: Motif::Lantern,
        serif: false,
        light: Palette::new([
            0xFFF4E8, 0xFFFCF6, 0x4E231C, 0x7B5544, 0xEFD7BD, 0xAB3517, 0xFFFFFF, 0xFFE5CA,
            0xBF751D,
        ]),
        dark: Palette::new([
            0x291411, 0x391F1A, 0xFFEEDD, 0xDEB6A4, 0x5D3B2B, 0xFFAB77, 0x431C0F, 0x512D23,
            0xF3CE78,
        ]),
    },
    Skin {
        name: "月白",
        tone: "藤紫",
        radius: 12,
        highlight: Highlight::Underline,
        motif: Motif::Moon,
        serif: true,
        light: Palette::new([
            0xF5F4FD, 0xFDFCFF, 0x302B55, 0x615C7D, 0xDFDDF0, 0x5343A3, 0xFFFFFF, 0xECE8FC,
            0xA2783E,
        ]),
        dark: Palette::new([
            0x16152B, 0x23233F, 0xEFEDFF, 0xC3C0E4, 0x413C63, 0xC6BAFF, 0x2A2353, 0x33315A,
            0xF3D699,
        ]),
    },
    Skin {
        name: "千里江山",
        tone: "石青",
        radius: 5,
        highlight: Highlight::Rail,
        motif: Motif::Mountain,
        serif: true,
        light: Palette::new([
            0xF0F7F5, 0xF9FDFB, 0x123F48, 0x49656B, 0xCDE2DA, 0x036474, 0xFFFFFF, 0xD6EFEA,
            0x997442,
        ]),
        dark: Palette::new([
            0x0E232A, 0x13313A, 0xDDF6F2, 0xA8C8C8, 0x31515A, 0x6DD5DD, 0x0D3036, 0x1B464F,
            0xE8BD73,
        ]),
    },
    Skin {
        name: "如意云",
        tone: "天青",
        radius: 16,
        highlight: Highlight::Pill,
        motif: Motif::Cloud,
        serif: false,
        light: Palette::new([
            0xF1F9FC, 0xFAFEFF, 0x143F52, 0x476878, 0xD1E5ED, 0x116589, 0xFFFFFF, 0xDDF1F9,
            0xAD765F,
        ]),
        dark: Palette::new([
            0x10232F, 0x17313F, 0xE2F6FF, 0xABCBDB, 0x325668, 0x86D6FA, 0x0D3146, 0x204458,
            0xF0B497,
        ]),
    },
    Skin {
        name: "篆朱",
        tone: "朱砂",
        radius: 2,
        highlight: Highlight::Seal,
        motif: Motif::Seal,
        serif: true,
        light: Palette::new([
            0xF8F4EA, 0xFFFDF6, 0x302820, 0x695C4D, 0xDFD6C4, 0x9F241F, 0xFFFFFF, 0xF3E5D6,
            0x524737,
        ]),
        dark: Palette::new([
            0x201D1A, 0x2E2823, 0xFBF1DD, 0xCBBFAE, 0x4D4139, 0xFF9482, 0x40140E, 0x44352D,
            0xD7B378,
        ]),
    },
    Skin {
        name: "云锦",
        tone: "绛紫",
        radius: 3,
        highlight: Highlight::Block,
        motif: Motif::Weave,
        serif: false,
        light: Palette::new([
            0xFAF4FA, 0xFFFAFF, 0x402348, 0x765577, 0xE5D5E7, 0x7E327E, 0xFFFFFF, 0xF2E3F4,
            0xA17428,
        ]),
        dark: Palette::new([
            0x26182E, 0x36243E, 0xFBE6FA, 0xD8B6DB, 0x593963, 0xEAA7F1, 0x38163B, 0x4D3054,
            0xF2C573,
        ]),
    },
    Skin {
        name: "荷风",
        tone: "碧玉",
        radius: 10,
        highlight: Highlight::Underline,
        motif: Motif::Lotus,
        serif: false,
        light: Palette::new([
            0xF0F9F4, 0xF9FFFD, 0x133D36, 0x496861, 0xCFE7DC, 0x006751, 0xFFFFFF, 0xDAF2E6,
            0xBF5174,
        ]),
        dark: Palette::new([
            0x10241D, 0x173229, 0xE1F6E8, 0xA8CEC0, 0x315348, 0x7BE1BA, 0x0F3329, 0x20483B,
            0xF499B6,
        ]),
    },
    Skin {
        name: "霜雪",
        tone: "松烟",
        radius: 4,
        highlight: Highlight::Outline,
        motif: Motif::Snow,
        serif: false,
        light: Palette::new([
            0xF3F5F7, 0xFFFFFF, 0x242E39, 0x536173, 0xDDE3EA, 0x394E65, 0xFFFFFF, 0xE5ECF4,
            0x528CB0,
        ]),
        dark: Palette::new([
            0x14191F, 0x20262D, 0xF2F5FA, 0xB8C2CF, 0x424B58, 0xC1D7F2, 0x203248, 0x313C4A,
            0x83BDDB,
        ]),
    },
    Skin {
        name: "银杏",
        tone: "秋金",
        radius: 11,
        highlight: Highlight::Pill,
        motif: Motif::Ginkgo,
        serif: true,
        light: Palette::new([
            0xFBF6E8, 0xFFFDF4, 0x483514, 0x6F5F3F, 0xE9DEBE, 0x825103, 0xFFFFFF, 0xF9EBC6,
            0xA54D21,
        ]),
        dark: Palette::new([
            0x241D12, 0x33291B, 0xFFF2D3, 0xD7C29B, 0x51432A, 0xF5C65A, 0x352304, 0x49391D,
            0xF59765,
        ]),
    },
];

pub fn skin(index: usize) -> &'static Skin {
    SKINS.get(index).unwrap_or(&SKINS[0])
}

pub fn skin_palette(index: usize, dark: bool) -> Palette {
    let s = skin(index);
    if dark { s.dark } else { s.light }
}

/// An explicit highlight colour overrides the skin. A zero value tracks it.
pub fn palette(o: &Options, dark: bool) -> Palette {
    palette_for(o.skin, o.accent, dark)
}

pub fn palette_for(skin: usize, accent: usize, dark: bool) -> Palette {
    let mut p = skin_palette(skin, dark);
    let overrides = if dark {
        [0x96C6FF, 0xFFA89A, 0xD5BBFF, 0xFFD18B, 0xD5DEE5]
    } else {
        [0x1B56AC, 0x9B322F, 0x63409F, 0x7C4B06, 0x2D353B]
    };
    if let Some(&c) = overrides.get(accent.wrapping_sub(1)) {
        p.accent = c;
        p.on_accent = if dark { 0x14212B } else { 0xFFFFFF };
    }
    p
}

pub fn status_labels(o: &Options, chinese: bool) -> [&'static str; 5] {
    [
        if chinese { "中" } else { "英" },
        if o.single_only {
            "单字"
        } else {
            ["混输", "五笔", "拼音"][o.mode.min(2)]
        },
        if o.full_width { "全角" } else { "半角" },
        if o.punctuation { "，。" } else { ", ." },
        if o.traditional { "繁" } else { "简" },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(c: u32) -> f64 {
        let linear = |v: u32| {
            let s = f64::from(v & 0xff) / 255.;
            if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055_f64).powf(2.4)
            }
        };
        0.2126 * linear(c >> 16) + 0.7152 * linear(c >> 8) + 0.0722 * linear(c)
    }

    #[test]
    fn text_stays_legible_in_both_modes_with_every_highlight() {
        for skin in 0..SKINS.len() {
            for dark in [false, true] {
                for accent in 0..=5 {
                    let p = palette(
                        &Options {
                            skin,
                            accent,
                            ..Default::default()
                        },
                        dark,
                    );
                    for (text, bg) in [
                        (p.ink, p.paper),
                        (p.muted, p.paper),
                        (p.muted, p.canvas),
                        (p.muted, p.soft),
                        (p.accent, p.paper),
                        (p.accent, p.soft),
                        (p.accent, p.canvas),
                        (p.on_accent, p.accent),
                    ] {
                        let (a, b) = (luminance(text), luminance(bg));
                        let contrast = (a.max(b) + 0.05) / (a.min(b) + 0.05);
                        assert!(
                            contrast >= 4.5,
                            "{skin} {dark} {accent}: {text:x}/{bg:x} {contrast}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn stable_indices_and_legacy_fallback() {
        for (i, style) in SKINS.iter().enumerate() {
            assert!(
                !SKINS[..i]
                    .iter()
                    .any(|s| s.name == style.name || s.motif == style.motif)
            );
            let opts = Options {
                skin: i,
                ..Default::default()
            };
            assert_eq!(Options::parse(&opts.serialize(true), true).unwrap(), opts);
        }
        assert_eq!(Options::parse("@theme=2\n", true).unwrap().skin, 0);
        assert!(Options::parse(&format!("@skin={}", SKINS.len()), true).is_err());
        assert_eq!(skin(usize::MAX), skin(0));
    }
}
