//! The TSF profile and its in-process COM class must change together.
//! Windows can keep a previous class factory alive in a long-running app.
//! Each release uses its own pair, while names and user data remain stable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TipId {
    pub class: u128,
    pub profile: u128,
}

pub const CLASSIC: TipId = TipId {
    class: 0x64dfd239_590a_4d6e_9e1c_ed86114c3461,
    profile: 0xdba7c5b4_b775_4b9d_8284_99a33be7251e,
};

const fn part(s: &str) -> u16 {
    match u16::from_str_radix(s, 10) {
        Ok(n) => n,
        Err(_) => panic!("Version components must fit in 16 bits"),
    }
}

pub const CURRENT: TipId = TipId::release(
    part(env!("CARGO_PKG_VERSION_MAJOR")),
    part(env!("CARGO_PKG_VERSION_MINOR")),
    part(env!("CARGO_PKG_VERSION_PATCH")),
);

fn guid(id: u128) -> String {
    let s = format!("{id:032X}");
    format!(
        "{{{}-{}-{}-{}-{}}}",
        &s[..8],
        &s[8..12],
        &s[12..16],
        &s[16..20],
        &s[20..]
    )
}

impl TipId {
    pub const fn release(major: u16, minor: u16, patch: u16) -> Self {
        let tag = (major as u128) << 32 | (minor as u128) << 16 | patch as u128;
        Self {
            class: 0x64dfd239_590a_4d6e_9e1c_000000000000 | tag,
            profile: 0xdba7c5b4_b775_4b9d_8284_000000000000 | tag,
        }
    }
    pub fn layout(self) -> String {
        format!("0x0804:{}{}", guid(self.class), guid(self.profile))
    }
    pub fn clsid_path(self) -> String {
        format!(r"SOFTWARE\Classes\CLSID\{}", guid(self.class))
    }
    pub fn server(self, view: u32) -> Option<String> {
        super::registry(&format!(r"{}\InprocServer32", self.clsid_path()), "", view)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn release_ids_match_both_architectures_and_keep_legacy_distinct() {
        assert_eq!(
            CLASSIC.layout(),
            "0x0804:{64DFD239-590A-4D6E-9E1C-ED86114C3461}{DBA7C5B4-B775-4B9D-8284-99A33BE7251E}"
        );
        let first = TipId::release(2, 0, 5);
        assert_eq!(
            first.layout(),
            "0x0804:{64DFD239-590A-4D6E-9E1C-000200000005}{DBA7C5B4-B775-4B9D-8284-000200000005}"
        );
        for next in [
            CLASSIC,
            TipId::release(2, 0, 6),
            TipId::release(2, 1, 5),
            TipId::release(3, 0, 5),
        ] {
            assert_ne!(next.class, first.class);
            assert_ne!(next.profile, first.profile);
        }
        assert_ne!(CURRENT, CLASSIC);
        assert!(
            CURRENT
                .layout()
                .contains(CURRENT.clsid_path().rsplit('\\').next().unwrap())
        );
    }
}
