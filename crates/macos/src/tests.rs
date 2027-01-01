use super::*;

fn test(o: Options) -> Session {
    Session::new(Engine::new(o, services()), None)
}
fn input(s: &mut Session, keys: &str) -> String {
    let mut text = String::new();
    for c in keys.encode_utf16() {
        assert_eq!(md_key(s, c, 0, 0), READY, "key {c}");
        text.push_str(&s.text);
        md_accept(s);
    }
    text
}

#[test]
fn skins_and_mouse_selection() {
    for i in 0..appearance::SKINS.len() {
        for dark in [true, false] {
            let style = md_style(i, dark, 0);
            assert_eq!(style.colors[5], appearance::skin_palette(i, dark).accent);
            assert_eq!(style.motif as usize, i);
        }
    }
    let mut s = test(Options {
        page_size: 3,
        show_code: false,
        ..Options::default()
    });
    input(&mut s, "khlg");
    assert!(!md_choose(&mut s, usize::MAX));
    assert!(md_choose(&mut s, 1));
    assert_eq!(s.text, "跨国");
    assert!(!md_page(&s).visible);
}

#[test]
fn temporary_english_click_uses_the_word_spacing_preference() {
    for (enabled, expected) in [(true, " hello"), (false, "hello")] {
        let mut s = test(Options {
            english_word_spaces: enabled,
            ..Options::default()
        });
        assert_eq!(input(&mut s, "wqvb ;hello"), "你好");
        assert!(md_choose(&mut s, 0));
        assert_eq!(s.text, expected);
        md_accept(&mut s);
        assert!(!s.engine.composing());
        assert_eq!(
            input(&mut s, "khlg "),
            if enabled { " 中国" } else { "中国" }
        );
    }
}

#[test]
fn english_context_is_requested_once_before_marking_and_discarded_on_cancel() {
    for inline_code in [false, true] {
        let mut s = test(Options {
            inline_code,
            ..Options::default()
        });
        for (left, right, expected) in [
            ('中', '文', " hello "),
            ('中', '。', " hello"),
            ('h', '.', " hello"),
            (' ', ' ', "hello"),
            ('\t', '\n', "hello"),
            ('\n', 'a', "hello "),
            ('\u{3000}', '\u{a0}', "hello"),
            ('\u{a0}', '\t', "hello"),
            ('。', '\0', "hello"),
            ('！', '！', "hello"),
            ('？', '？', "hello"),
            ('\0', '\0', "hello"),
        ] {
            assert_eq!(md_key(&mut s, ';' as u16, 0, 0), READY);
            assert!(md_needs_english_context(&s));
            md_set_english_context(&mut s, left as u16, right as u16);
            md_accept(&mut s);
            for c in "hello".encode_utf16() {
                assert_eq!(md_key(&mut s, c, 0, 0), READY);
                assert!(!md_needs_english_context(&s));
                md_accept(&mut s);
            }
            assert!(md_choose(&mut s, 0));
            assert_eq!(s.text, expected);
            md_accept(&mut s);
        }
        assert_eq!(md_key(&mut s, 'A' as u16, 0, SHIFT), READY);
        assert!(md_needs_english_context(&s));
        md_set_english_context(&mut s, '中' as u16, '文' as u16);
        md_cancel(&mut s);
        assert_eq!(input(&mut s, ";ok\r"), "ok");
    }
    let mut s = test(Options {
        english_word_spaces: false,
        ..Options::default()
    });
    assert_eq!(md_key(&mut s, ';' as u16, 0, 0), READY);
    assert!(!md_needs_english_context(&s));
}

#[test]
fn client_transactions() {
    let mut s = test(Options::default());
    assert_eq!(md_key(&mut s, 119, 0, 0), READY);
    assert!(!s.engine.composing());
    assert!(md_decimal(&s, 46));
    assert_eq!(md_key(&mut s, 46, 0, DIGIT), PASS);
    assert_eq!(input(&mut s, "wqvx\u{7f}b khlg w\x1b"), "你好中国");
    assert!(!s.engine.composing());
}

#[test]
fn options_reach_composition_and_layout() {
    let mut s = test(Options {
        inline_code: false,
        traditional: true,
        vertical: true,
        bold: true,
        show_number: false,
        mouse_select: false,
        gap: 28,
        font_size: 24,
        ..Options::default()
    });
    input(&mut s, "khlg");
    assert!(s.engine.inline_text().is_empty());
    assert_eq!(s.engine.page_items()[0].text, "中國");
    let p = md_page(&s);
    assert!(p.visible && p.vertical && p.bold && !p.numbers && !p.mouse);
    assert_eq!((p.size, p.gap), (24, 28));
    assert!(!md_choose(&mut s, 0));
    assert_eq!(input(&mut s, " "), "中國");
    input(&mut s, "date");
    assert!(!s.engine.list().is_empty());
}

#[test]
fn shortcuts_and_switch_are_transactional() {
    let mut s = test(Options {
        switch_side: 2,
        shift_action: 1,
        key_settings: 848,
        ..Options::default()
    });
    assert_eq!(md_key(&mut s, 0, 80, CTRL | SHIFT), SETTINGS);
    assert_eq!(md_key(&mut s, 0, 122, CTRL | SHIFT), WORDS);
    assert_eq!(md_key(&mut s, 0, 74, CTRL), READY);
    assert!(md_page(&s).traditional);
    assert!(!s.engine.options().traditional);
    md_accept(&mut s);
    assert!(s.engine.options().traditional);
    input(&mut s, "khlg");
    assert!(!md_shift(&mut s, false));
    assert!(md_shift(&mut s, true));
    assert!(s.chinese);
    assert_eq!(s.text, "中國");
    md_accept(&mut s);
    assert!(!s.chinese);
    assert_eq!(md_key(&mut s, 97, 65, 0), PASS);
    assert_eq!(input(&mut s, ";wqvb "), "你好");
    assert!(!s.chinese);
}

#[test]
fn manual_promote_wheel_and_shift_pick() {
    let mut s = test(Options {
        shift_pick: true,
        ..Options::default()
    });
    input(&mut s, "khlg");
    assert!(md_shift(&mut s, false));
    assert_eq!(s.text, "跨国");
    md_accept(&mut s);
    assert!(s.chinese);
    input(&mut s, "khlg");
    assert_eq!(md_key(&mut s, 50, 50, CTRL), READY);
    md_accept(&mut s);
    assert_eq!(s.engine.page_items()[0].text, "跨国");
    input(&mut s, "\x1bw");
    assert!(md_page(&s).pages > 1);
    assert_eq!(md_key(&mut s, 0xf72d, 0, 0), READY);
    assert_eq!(md_page(&s).page, 1);
    assert_eq!(md_key(&mut s, 9, 9, SHIFT), READY);
}

#[test]
fn physical_delete_is_always_backspace_before_client_text() {
    for inline_code in [true, false] {
        for c in [0u16, 8, 0x7f, 0xf728] {
            let mut s = test(Options {
                inline_code,
                ..Options::default()
            });
            input(&mut s, "wqvb");
            for expected in ["wqv", "wq", "w", ""] {
                assert_eq!(md_key(&mut s, c, 8, 0), READY);
                assert!(s.text.is_empty());
                assert_eq!(s.pending.as_ref().unwrap().code(), expected);
                assert_eq!(md_page(&s).visible, !expected.is_empty());
                md_accept(&mut s);
            }
            assert_eq!(md_key(&mut s, c, 8, 0), PASS);
        }
    }
}

#[test]
fn deleting_last_temporary_chinese_letter_returns_to_english() {
    let mut s = test(Options {
        start_english: true,
        ..Options::default()
    });
    input(&mut s, ";k");
    assert!(md_page(&s).visible);
    assert_eq!(md_key(&mut s, 0x7f, 8, 0), READY);
    md_accept(&mut s);
    assert!(!s.engine.composing() && !s.engine.once());
    assert_eq!(md_key(&mut s, b'x' as u16, 88, 0), PASS);
}

#[test]
fn forward_delete_has_a_different_hardware_key_from_backspace() {
    for c in [0, 8, 0x7f, 0xf728] {
        let mut s = test(Options::default());
        input(&mut s, "khlg");
        assert_eq!(md_key(&mut s, c, 46, 0), READY);
        md_accept(&mut s);
        assert_eq!(s.engine.stage(), Stage::Delete);
        assert_eq!(s.engine.code(), "khlg");
        assert_eq!(input(&mut s, "\x1b"), "");
    }
}

#[test]
fn status_commands_update_only_after_acceptance() {
    let mut s = test(Options::default());
    assert!(!md_action(&mut s, usize::MAX));
    for index in 0..=6 {
        let before = s.engine.options().clone();
        let chinese = s.chinese;
        assert!(md_action(&mut s, index));
        assert_eq!(*s.engine.options(), before);
        assert_eq!(s.chinese, chinese);
        md_accept(&mut s);
        if index == 0 {
            assert_ne!(s.chinese, chinese);
        } else {
            assert_ne!(*s.engine.options(), before);
        }
        assert!(md_action(&mut s, index));
        md_accept(&mut s);
        assert_eq!(*s.engine.options(), before);
        assert_eq!(s.chinese, chinese);
    }
}

#[test]
fn cancelled_edits_and_modifier_chords_do_not_leak_to_the_client() {
    let mut s = test(Options {
        numpad: false,
        ..Default::default()
    });
    input(&mut s, "kh");
    assert_eq!(md_key(&mut s, 108, 76, 0), READY);
    assert_eq!(s.view().code(), "khl");
    md_cancel(&mut s);
    assert!(!s.engine.composing() && s.pending.is_none());
    assert_eq!(md_key(&mut s, 49, 49, PAD), PASS);
    assert_eq!(md_key(&mut s, 65, 65, CAPS), PASS);
    assert_eq!(md_key(&mut s, 0, 0, CTRL), PASS);
    assert_eq!(md_key(&mut s, 0xabcd, 0, 0), PASS);
    input(&mut s, "w");
    for k in [
        0xf700, 0xf701, 0xf702, 0xf703, 0xf729, 0xf72b, 0xf72c, 0xf72d,
    ] {
        assert_eq!(md_key(&mut s, k, 0, 0), READY);
        md_accept(&mut s);
    }
    assert_eq!(md_key(&mut s, 0xf700, 0, SHIFT), PASS);
    assert_eq!(md_key(&mut s, 0xf701, 0, SHIFT), PASS);
    assert_eq!(md_key(&mut s, 3, 0, 0), READY);
    md_accept(&mut s);
    assert!(!s.engine.composing());
}
