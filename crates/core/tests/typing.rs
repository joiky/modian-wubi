use modian_core::*;
#[test]
fn display_labels_follow_the_same_preferences_in_every_host() {
    for (flags, exact, longer) in [
        ("", "", "khlg"),
        ("@codeStyle=1", "", "lg"),
        ("@codeStyle=2", "kh", "khlg"),
        ("@showCode=0", "", ""),
    ] {
        let mut engine = setup(flags);
        run(&mut engine, "kh");
        assert_eq!(engine.panel_code(), "kh");
        assert_eq!(
            engine.candidate_hint(&Candidate::new("中", "kh", Source::Wubi)),
            exact
        );
        assert_eq!(
            engine.candidate_hint(&Candidate::new("中国", "khlg", Source::Completion)),
            longer
        );
    }
    let mut e = setup("@inlineCode=1\n@mode=1\n@fullWidth=1\n@traditional=1");
    run(&mut e, ";abc");
    assert_eq!(e.panel_code(), "abc");
    assert_eq!(
        appearance::status_labels(e.options(), false),
        ["英", "五笔", "全角", "，。", "繁"]
    );
}

fn run(e: &mut Engine, s: &str) -> String {
    s.chars().filter_map(|c| e.feed(c.into())).collect()
}
fn setup(text: &str) -> Engine {
    Engine::new(
        Options::parse(text, true).unwrap(),
        Services {
            clock: || {
                Some(Clock {
                    year: 2024,
                    month: 2,
                    day: 29,
                    weekday: 4,
                    hour: 7,
                    minute: 5,
                    second: 12,
                })
            },
            traditional: |s| s.replace('国', "國"),
        },
    )
}
#[test]
fn digit_punctuation_is_configurable_and_only_applies_outside_compositions() {
    let mut e = setup("@decimalMarks=.,/;");
    for c in ['.', ',', '/', ';'] {
        assert_eq!(e.decimal_mark(Key::Char(c)), Some(c));
        assert_eq!(e.decimal_mark(Key::Wide(c)), Some(c));
    }
    assert_eq!(e.decimal_mark(Key::OnceChinese), Some(';'));
    for c in [' ', '!', '。', '2'] {
        assert_eq!(e.decimal_mark(Key::Char(c)), None);
    }
    for c in ['0', '9', '０', '９'] {
        assert!(is_input_digit(c));
    }
    for c in ['/', ':', '／', '：', '一'] {
        assert!(!is_input_digit(c));
    }
    for code in ["wqvb", ";12", ";abc"] {
        run(&mut e, code);
        assert_eq!(e.decimal_mark(Key::Char('.')), None);
        e.cancel();
    }
    let disabled = setup("@decimalMarks=");
    assert_eq!(disabled.decimal_mark(Key::Char('.')), None);
    assert!(Options::parse("@decimalMarks=。", true).is_err());
}
#[test]
fn common_input() {
    for (code, expected) in [
        ("wqvb ", "你好"),
        ("wqvb2", "您好"),
        ("wqvb;", "您好"),
        ("khlg'", "跑车"),
        ("khlg ", "中国"),
        ("ggttltif", "五笔输入法"),
        ("sehkggtt ", "极点五笔"),
        ("wqvb,khlg.", "你好，中国。"),
        ("khlx\u{8}g ", "中国"),
        ("wqvb\r", "wqvb"),
        ("wqvb\x1b", ""),
        ("khlg[", "中"),
        ("khlg]", "国"),
        ("wqvb9 ", "你好"),
        ("wqvb z ", "你好你好"),
        ("nihao ", "你好"),
        ("zhongguo ", "中国"),
        ("znihao ", "你好"),
        ("zshurufa ", "输入法"),
        ("\x60nihao ", "你好"),
        ("kkkk=1", "哈哈哈哈"),
        ("kkkk=-1", "串口"),
        ("\"wqvb \"", "“你好”"),
        ("/\\", "、、"),
        (";;", "；"),
        (";abc wqvb ", "abc 你好"),
        (";C++\u{8}#\r", "C+#"),
        ("ShiftAndType ", "ShiftAndType"),
        ("www.example.com ", "www.example.com"),
        (
            "https://example.org/post?q=123&src=cn\r",
            "https://example.org/post?q=123&src=cn",
        ),
        ("mailto:a@b.cn ", "mailto:a@b.cn"),
        (";https://abc.cn/ /", "https://abc.cn/、"),
        (";123 ", "一百二十三"),
        (";12,345.67;", "壹万贰仟叁佰肆拾伍元陆角柒分"),
        (";12.03;", "壹拾贰元零叁分"),
        (";2024.2.29 ", "2024年2月29日"),
        (";2023.2.29 ", "2023.2.29"),
        (";100000001 ", "一亿零一"),
        (";003.50\r", "003.50"),
        ("date ", "2月29日"),
        ("week ", "星期四"),
        ("time ", "07时05分"),
        ("now ", "2024年2月29日 07时05分12秒"),
    ] {
        assert_eq!(run(&mut setup(""), code), expected, "{code:?}");
    }
    let mut e = setup("");
    run(&mut e, "khlg");
    e.feed(Key::Next);
    assert_eq!(run(&mut e, " "), "跨国");
    run(&mut e, "zni");
    assert_eq!((&*e.list()[0].text, &*e.list()[0].hint), ("你", "wqiy"));
    assert_eq!(e.feed(Key::Escape), Some(String::new()));
    e.feed(Key::OnceChinese);
    assert!(e.once());
    assert_eq!(run(&mut e, "wqvb "), "你好");
    assert!(!e.once());
    e.feed(Key::OnceChinese);
    assert_eq!(run(&mut e, ";"), ";");
    e.feed(Key::Symbols);
    e.feed(Key::Symbols);
    assert_eq!(run(&mut e, "1"), "±");
}
#[test]
fn temporary_english_word_spacing_only_changes_committed_words() {
    let mut e = setup("@mode=1");
    assert_eq!(run(&mut e, "wqvb ;hellx\u{8}o"), "你好");
    assert_eq!(e.inline_text(), "hello");
    assert_eq!(e.panel_code(), "hello");
    assert_eq!(e.list()[0].text, "hello");
    assert_eq!(e.feed(Key::Choose(0)).as_deref(), Some(" hello"));
    assert_eq!(run(&mut e, "khlg "), " 中国");
    assert_eq!(run(&mut e, ";Mac"), "");
    assert_eq!(e.feed(e.finish_switch()).as_deref(), Some(" Mac"));
    for (keys, expected) in [
        ("wqvb ;hello\rkhlg ", "你好 hello 中国"),
        (";A ", "A"),
        (";don't\r", "don't"),
        (";GPT-4 ", "GPT-4"),
        (";abc\x1b", ""),
        (";abc/xyz\r", "abc/xyz"),
        (";me@example.org ", "me@example.org"),
        (";foo.txt ", "foo.txt"),
        (";123-45\r", "123-45"),
        (";123\r", "123"),
        (";hello!\r", "hello!"),
    ] {
        assert_eq!(run(&mut setup("@mode=1"), keys), expected, "{keys:?}");
    }
}

#[test]
fn temporary_english_inserts_only_word_separators() {
    for (keys, expected) in [
        (";hello\r;world\r", "hello world"),
        (";hello ;world ", "hello world"),
        (";hello\r;world.\r", "hello world."),
        (";hello ;world! ", "hello world!"),
        (";hello ;world .", "hello world。"),
        (";hello ,khlg ", "hello，中国"),
        ("Hello World ", "Hello World"),
        ("wqvb ;hello ;world\rkhlg ", "你好 hello world 中国"),
        ("wqvb .;hello\r", "你好。hello"),
        ("wqvb.;hello\r", "你好。hello"),
        (";hello\r;cancel\x1b;world ", "hello world"),
        (";hello\rkhlg.", "hello 中国。"),
        (";hello\rkhlg\x1b.", "hello。"),
    ] {
        assert_eq!(run(&mut setup("@mode=1"), keys), expected, "{keys:?}");
    }
    let mut e = setup("@mode=1");
    run(&mut e, ";one");
    assert_eq!(e.feed(Key::Choose(0)).as_deref(), Some("one"));
    run(&mut e, ";two");
    assert_eq!(e.feed(e.finish_switch()).as_deref(), Some(" two"));
    run(&mut e, "khlg ");
    e.break_sequence();
    assert_eq!(run(&mut e, ";start\r"), "start");
    e.break_sequence();
    assert_eq!(run(&mut e, "khlg "), "中国");
}

#[test]
fn temporary_english_word_spacing_respects_the_guide_and_space_key() {
    for (profile, keys, expected) in [
        ("@tempKey=47", "/hello\r", "hello"),
        ("@fullWidth=1", ";hello\r", "hello"),
        ("@tempSpace=1", ";hello ;world ", "hello world "),
        ("@tempSpace=1", ";a@b.cn ", "a@b.cn "),
        ("@tempSpace=2", ";hello \r;world\r", "hello world"),
        ("@tempSpace=2", "; hello\r", " hello"),
        ("@tempSpace=2", "; hello \r", " hello "),
        ("@englishWordSpaces=0", ";hello\rWorld ", "helloWorld"),
        ("@englishWordSpaces=0\n@tempSpace=1", ";hello ", "hello "),
        ("@quick.a=hello", "'a", "hello"),
    ] {
        assert_eq!(
            run(&mut setup(profile), keys),
            expected,
            "{profile:?} {keys:?}"
        );
    }
    let mut e = setup("@englishWordSpaces=0");
    run(&mut e, ";hello");
    assert_eq!(e.feed(Key::Choose(0)).as_deref(), Some("hello"));
}

#[test]
fn temporary_pinyin_prompt_and_return_to_wubi() {
    for (config, guide) in [("@mode=1", "`"), ("@mode=0\n@pinyinKey=58", ":")] {
        let mut e = setup(config);
        assert_eq!(run(&mut e, guide), "");
        assert!(e.awaiting_pinyin());
        assert_eq!(e.description(), "临时拼音");
        assert_eq!(run(&mut e, "ni"), "");
        assert!(!e.awaiting_pinyin());
        assert_eq!((&*e.list()[0].text, &*e.list()[0].hint), ("你", "wqiy"));
        assert_eq!(run(&mut e, " khlg "), "你中国");
        run(&mut e, guide);
        e.feed(Key::Escape);
        assert!(!e.composing() && !e.awaiting_pinyin());
    }
    let mut e = setup("@mode=1\n@pinyinKey=0");
    run(&mut e, "`");
    assert!(!e.awaiting_pinyin());
    assert_eq!(run(&mut e, "zni "), "你");
}
#[test]
fn schemes_and_width() {
    for (profile, keys, value) in [
        ("@mode=1", "znihao ", "你好"),
        ("@mode=2", "shurufa ", "输入法"),
        ("@table=1\n@automatic=0", "sbhk ", "极点"),
        ("@table=1", "znihao ", "你好"),
        ("@mode=2", "ni hao ", "你好"),
        ("@fullWidth=1\n@punctuation=0", "/5A ", "／５Ａ　"),
        ("@fullWidth=1", "/", "、"),
        ("@mark./=／", "/", "／"),
        ("@mark.==等", "=", "等"),
        ("@traditional=1", "khlg ", "中國"),
        ("@inlineCode=0", "khlg ", "中国"),
        (
            "@quick.a=第一行\\n第二行\\t末尾\\\\",
            "'a",
            "第一行\r\n第二行\t末尾\\",
        ),
        ("@quick.a=测试", "''", "‘"),
        ("@quick.a=测试", "'wqvb ", "‘你好"),
        ("@tempKey=47\n@tempSpace=2", "/one two\r", "one two"),
        ("@tempKey=47", "//", "、"),
        ("@secondKey=44\n@thirdKey=46", "khlg,khlg.", "跨国跑车"),
        ("@pinyinKey=58", ":nihao ", "你好"),
        ("@wideSpace=1\n@mark.,=、", " ,", "　、"),
        ("@autoRank=1", "wqvb2wqvb ", "您好您好"),
        ("wqvb\t测试置顶", "wqvb ", "测试置顶"),
        ("@enterAction=2", "khlg\r", "中国"),
        ("@enterAction=1", "khlg\r", ""),
    ] {
        assert_eq!(
            run(&mut setup(profile), keys),
            value,
            "{profile:?} {keys:?}"
        )
    }
    let mut e = setup("@punctuation=0");
    assert_eq!(e.feed('/'.into()), None);
    let mut e = setup("@fullWidth=1");
    assert_eq!(e.feed(Key::Wide('/')).as_deref(), Some("／"));
    assert_eq!(e.feed(Key::Wide('x')).as_deref(), Some("ｘ"));
    assert_eq!(Table::Jidian86.encode("中国人民"), "klwn");
    assert_eq!(Table::Jidian86.encode("五笔输入法"), "gtli");
    assert_eq!(Table::Wubi98.reverse("五笔"), "ggte");
}
#[test]
fn personalization() {
    let mut e = setup("");
    run(&mut e, "khlg");
    e.feed(Key::Promote(1));
    assert_eq!(e.list()[0].text, "跨国");
    assert_eq!(e.take_changes(), [Learning::new('P', "khlg", "跨国")]);
    e.feed(Key::Delete);
    run(&mut e, "1");
    assert_eq!(e.list()[0].text, "中国");
    e.feed(Key::ShowRare);
    assert_eq!(e.list().len(), 3);
    e.reset();
    assert_eq!(e.recent(), "");
    assert!(!e.composing());
    assert_eq!(run(&mut e, "k l "), "中国");
    e.feed(Key::Add);
    assert_eq!(e.list()[0].hint, "khlg");
    e.feed(Key::Enter);
    assert_eq!(e.take_changes().last().unwrap().action, 'A');
    let mut e = setup("@autoPhrase=2");
    assert_eq!(run(&mut e, "a b "), "工了");
    run(&mut e, &Table::Jidian86.encode("工了"));
    let idx = e.list().iter().position(|c| c.text == "工了").unwrap();
    assert_eq!(e.feed(Key::Choose(idx)).as_deref(), Some("工了"));
    assert_eq!(e.take_changes().len(), 1);
}
#[test]
fn profile_round_trip() {
    let profile = "@mode=1\n@fontSize=18\n@mark./=、\n@mark.==等\n@quick.a=第一行\\n第二行\\t\\n\\\\\nwqvb\t个人词条\nwqvb\t第二个\n";
    let p = Options::parse(profile, true).unwrap();
    assert_eq!(p.mode, 1);
    assert_eq!(p.font_size, 18);
    assert!(p.compact);
    assert_eq!(Options::parse(&p.serialize(true), true).unwrap(), p);
    assert_eq!(Options::default().font_size, 14);
    for bad in [
        "@fontSize=48",
        "@keyWidth=891",
        "@mode=-1",
        "@tempKey=97",
        "@mark./=",
        "@quick.a=\\q",
        "@a=1",
        "z\tx",
        "@mode=0\n@mode=0",
        "@typeface=..\\bad",
    ] {
        assert!(Options::parse(bad, true).is_err(), "{bad:?}")
    }
    assert!(Learning::parse_all("H\tabc\t原词\nP\twqvb\t你好").is_some());
    assert!(Learning::parse_all("X\tkhlg\t中国").is_none());
}
#[test]
fn repeated_input_keeps_state_consistent() {
    let keys = b"abcdefghijklmnopqrstuvwxyz123456789-=[];,./ '\x1b\x08\r";
    let mut s = 123456u32;
    let t = std::time::Instant::now();
    for table in 0..2 {
        for mode in 0..3 {
            let mut e = setup(&format!("@mode={mode}\n@table={table}"));
            for _ in 0..5000 {
                s = s.wrapping_mul(1664525).wrapping_add(1013904223);
                let c = keys[s as usize % keys.len()] as char;
                e.feed(c.into());
                assert!(e.code().len() <= 240 && e.code().is_ascii());
                assert!(e.selected() < e.list().len().max(1));
                assert!(e.page_items().len() <= e.options().page_size);
                if !e.composing() {
                    assert!(e.list().is_empty())
                }
            }
            e.reset();
            assert!(!e.composing());
        }
    }
    eprintln!("30,000 mixed keystrokes in {:?}", t.elapsed());
}
