//! Exercise the actual settings layout with egui events. No system input,
//! desktop capture, registry writes or live profile is used by these tests.
use crate::{
    App,
    config::{Repository, tests::test_dir},
    pages::Page,
    theme,
};
use eframe::egui::*;
use std::path::Path;

struct Harness {
    app: App,
    ctx: Context,
    output: FullOutput,
    size: Vec2,
}

impl Harness {
    fn new(root: &Path, size: Vec2) -> Self {
        let mut h = Self {
            app: App::new(root.to_path_buf(), Page::Main),
            ctx: Context::default(),
            output: FullOutput::default(),
            size,
        };
        h.app.system = crate::setup::Status::Installed;
        theme::fonts(&h.ctx).unwrap();
        h.paint(vec![]);
        h.paint(vec![]);
        h
    }

    fn paint(&mut self, events: Vec<Event>) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            focused: true,
            modifiers: events
                .iter()
                .find_map(|e| match e {
                    Event::Key { modifiers, .. } => Some(*modifiers),
                    _ => None,
                })
                .unwrap_or_default(),
            events,
            ..Default::default()
        };
        self.output = self.ctx.run(input, |ctx| self.app.draw(ctx));
    }

    fn position(&self, label: &str) -> Pos2 {
        self.output
            .shapes
            .iter()
            .find_map(|shape| {
                if let Shape::Text(text) = &shape.shape
                    && text.galley.text() == label
                {
                    // Right-aligned links have a negative local x origin.
                    let center = text.pos + text.galley.rect.center().to_vec2();
                    if shape.clip_rect.contains(center) {
                        return Some(center);
                    }
                }
                None
            })
            .unwrap_or_else(|| panic!("missing visible label {label} on {:?}", self.app.page))
    }

    fn click(&mut self, label: &str) {
        self.click_at(self.position(label));
    }

    fn toggle(&mut self, label: &str) {
        let line = self.position(label);
        let knob = self
            .output
            .shapes
            .iter()
            .find_map(|s| {
                if let Shape::Circle(dot) = &s.shape
                    && (dot.radius - 8.).abs() < 0.1
                    && dot.center.x > line.x
                    && (dot.center.y - line.y).abs() < 18.
                    && s.clip_rect.contains(dot.center)
                {
                    return Some(dot.center);
                }
                None
            })
            .unwrap_or_else(|| panic!("missing switch for {label}"));
        self.click_at(knob);
    }

    fn click_at(&mut self, pos: Pos2) {
        self.paint(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.paint(vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
        self.paint(vec![]);
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        for pressed in [true, false] {
            self.paint(vec![Event::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers,
            }]);
        }
        self.paint(vec![]);
    }
}

/// Stacking the choices must never stack the characters of a choice.
/// Inspect the laid-out text, not just the option or a screenshot's size.
fn candidate_rects(output: &FullOutput, labels: &[&str]) -> Vec<Rect> {
    let mut rects = Vec::new();
    for label in labels {
        let (text, clip) = output
            .shapes
            .iter()
            .find_map(|s| {
                if let Shape::Text(t) = &s.shape
                    && t.galley.text() == *label
                {
                    return Some((t, s.clip_rect));
                }
                None
            })
            .unwrap_or_else(|| panic!("missing choice {label:?}"));
        assert_eq!(text.galley.rows.len(), 1, "split choice {label:?}");
        assert!(!text.galley.elided, "truncated short choice {label:?}");
        let rect = text.galley.rect.translate(text.pos.to_vec2());
        assert!(
            clip.expand(1.).contains_rect(rect),
            "clipped choice {label:?}"
        );
        rects.push(rect);
    }
    rects
}

#[test]
fn vertical_preview_stacks_complete_words() {
    let dir = test_dir();
    for size in [vec2(960., 736.), vec2(770., 540.)] {
        let mut h = Harness::new(&dir, size);
        h.click("候选窗");
        for (font_size, compact, numbered) in
            [(14, true, true), (12, false, false), (36, false, true)]
        {
            let o = &mut h.app.repo.draft.options;
            o.font_size = font_size;
            o.compact = compact;
            o.vertical = true;
            o.show_number = numbered;
            h.paint(vec![]);
            h.paint(vec![]);
            let labels = ["中国", "跨国", "跑车"];
            if numbered {
                let num = candidate_rects(&h.output, &["1", "2", "3"]);
                let words = candidate_rects(&h.output, &labels);
                for (n, w) in num.iter().zip(words.iter()) {
                    assert!(n.right() < w.left() && (n.center().y - w.center().y).abs() < 2.);
                }
            }
            let rects = candidate_rects(&h.output, &labels);
            for pair in rects.windows(2) {
                assert!(pair[0].bottom() <= pair[1].top());
                assert!((pair[0].left() - pair[1].left()).abs() < 1.);
            }
        }
        let o = &mut h.app.repo.draft.options;
        o.font_size = 14;
        o.compact = true;
        o.vertical = false;
        h.paint(vec![]);
        let rects = candidate_rects(&h.output, &["中国", "跨国", "跑车"]);
        for pair in rects.windows(2) {
            assert!(pair[0].right() <= pair[1].left());
            assert!((pair[0].top() - pair[1].top()).abs() < 1.);
        }
    }
}

#[test]
fn vertical_trial_keeps_words_horizontal_and_clickable() {
    let dir = test_dir();
    let mut h = Harness::new(&dir, vec2(770., 540.));
    let o = &mut h.app.repo.draft.options;
    o.vertical = true;
    o.show_number = true;
    o.mouse_select = true;
    h.click("输入试打");
    h.paint(vec![Event::Text("khlg".into())]);
    h.paint(vec![]);
    let rects = candidate_rects(&h.output, &["中国", "跨国", "跑车"]);
    for pair in rects.windows(2) {
        assert!(pair[0].bottom() <= pair[1].top());
        assert!((pair[0].left() - pair[1].left()).abs() < 1.);
    }
    h.click_at(rects[1].center());
    h.position("跨国");
}

#[test]
fn vertical_skin_gallery_shows_one_choice_per_line() {
    let dir = test_dir();
    for size in [vec2(960., 736.), vec2(770., 540.)] {
        let mut h = Harness::new(&dir, size);
        h.app.repo.draft.options.vertical = true;
        h.click("皮肤与外观");
        for compact in [true, false] {
            h.app.repo.draft.options.compact = compact;
            h.paint(vec![]);
            let rects = candidate_rects(&h.output, &["1 中国", "2 跨国", "3 跑车"]);
            for pair in rects.windows(2) {
                assert!(pair[0].bottom() <= pair[1].top());
                assert!((pair[0].left() - pair[1].left()).abs() < 1.);
            }
        }
    }
}

#[test]
fn vertical_long_choice_uses_one_line_in_a_narrow_column() {
    let ctx = Context::default();
    theme::fonts(&ctx).unwrap();
    let o = modian_core::Options {
        vertical: true,
        ..Default::default()
    };
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(171., 160.))),
        ..Default::default()
    };
    let output = ctx.run(input, |ctx| {
        CentralPanel::default().show(ctx, |ui| {
            let space = ui.available_width();
            assert!(space <= 171.);
            let item = crate::skins::candidate(
                ui,
                &o,
                "1  一段很长的多字候选词和编码提示  abcdefg",
                true,
                22.,
                true,
            );
            assert!(
                item.rect.width() <= space + 1.,
                "width {} for available {space}",
                item.rect.width()
            );
        });
    });
    let text = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            Shape::Text(t) if t.galley.text().starts_with("1  一段") => Some(&t.galley),
            _ => None,
        })
        .expect("long candidate");
    assert_eq!(text.rows.len(), 1);
    assert!(text.elided);
}

#[test]
fn gallery_click_navigation_undo_save_and_reload() {
    let dir = test_dir();
    let mut h = Harness::new(&dir, vec2(960., 736.));
    h.click("皮肤与外观");
    assert_eq!(h.app.page, Page::Skins);
    for skin in modian_core::appearance::SKINS {
        h.position(skin.name);
    }
    h.click("深色");
    assert_eq!(h.app.repo.draft.options.theme, 2);
    assert!(h.ctx.style().visuals.dark_mode);
    h.click("月白");
    assert_eq!(h.app.repo.draft.options.skin, 5);
    h.key(Key::ArrowRight, Modifiers::NONE);
    assert_eq!(h.app.repo.draft.options.skin, 6);
    h.key(Key::End, Modifiers::NONE);
    assert_eq!(h.app.repo.draft.options.skin, 12);
    assert!(h.app.repo.dirty());
    assert_eq!(Repository::open(dir.clone()).draft.options.skin, 0);
    h.key(Key::S, Modifiers::CTRL);
    assert!(!h.app.repo.dirty(), "{}", h.app.message);
    let saved = Repository::open(dir.clone()).draft.options;
    assert_eq!((saved.skin, saved.theme), (12, 2));
    h.click("青海波");
    assert!(h.app.repo.dirty());
    h.click("撤销更改");
    assert_eq!(h.app.repo.draft.options, saved);
    h.click("调整字号  ›");
    assert_eq!(h.app.page, Page::Panel);
}

#[cfg(windows)]
#[test]
fn settings_request_restores_minimized_and_hidden_windows() {
    // Use a fresh UI thread with an isolated Win32 desktop. This exercises the
    // actual message handler without touching a running settings window.
    std::thread::spawn(|| unsafe {
        use crate::platform;
        use windows_sys::Win32::{
            System::{
                LibraryLoader::GetModuleHandleW, StationsAndDesktops::*,
                Threading::GetCurrentThreadId,
            },
            UI::WindowsAndMessaging::*,
        };
        let name = modian_windows::wide(format!("ModianWubi.Reopen.{}", std::process::id()));
        let previous = GetThreadDesktop(GetCurrentThreadId());
        let access = DESKTOP_CREATEWINDOW
            | DESKTOP_CREATEMENU
            | DESKTOP_READOBJECTS
            | DESKTOP_WRITEOBJECTS
            | DESKTOP_ENUMERATE;
        let desktop = CreateDesktopW(
            name.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            access,
            std::ptr::null(),
        );
        assert!(!previous.is_null() && !desktop.is_null());
        assert_ne!(SetThreadDesktop(desktop), 0);
        let hwnd = CreateWindowExW(
            0,
            windows_sys::w!("STATIC"),
            modian_windows::wide(platform::TITLE).as_ptr(),
            WS_OVERLAPPEDWINDOW,
            40,
            40,
            440,
            220,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        assert!(!hwnd.is_null());
        platform::bind(&Context::default());
        assert_eq!(platform::own_window(), hwnd);
        let message = RegisterWindowMessageW(windows_sys::w!("ModianWubi.Settings.64DFD239.2"));
        assert_ne!(message, 0);
        ShowWindow(hwnd, SW_SHOW);
        ShowWindow(hwnd, SW_MINIMIZE);
        assert_ne!(IsIconic(hwnd), 0);
        SendMessageW(hwnd, message, 0, 0);
        assert_ne!(IsIconic(hwnd), 0);
        assert_eq!(platform::pending(), 0);
        SendMessageW(hwnd, message, 7, 0);
        assert_eq!(platform::pending(), 0);
        assert_ne!(IsIconic(hwnd), 0);
        for page in 1..=6 {
            SendMessageW(hwnd, message, page, 0);
            assert_ne!(IsWindowVisible(hwnd), 0);
            assert_eq!(IsIconic(hwnd), 0);
            assert_eq!(platform::pending(), page as u32);
            assert_eq!(platform::pending(), 0);
            ShowWindow(hwnd, SW_HIDE);
            assert_eq!(IsWindowVisible(hwnd), 0);
        }
        assert_ne!(DestroyWindow(hwnd), 0);
        assert!(platform::own_window().is_null());
        assert_ne!(SetThreadDesktop(previous), 0);
        assert_ne!(CloseDesktop(desktop), 0);
    })
    .join()
    .unwrap();
}

#[test]
fn taskbar_help_fits_the_settings_pane() {
    for size in [vec2(770., 540.), vec2(960., 736.)] {
        let dir = test_dir();
        let mut h = Harness::new(&dir, size);
        h.click("使用与维护");
        let (text, clip) = h
            .output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text().contains("「输入法设置」") => {
                    Some((t, s.clip_rect))
                }
                _ => None,
            })
            .expect("taskbar settings instructions");
        let rect = text.galley.rect.translate(text.pos.to_vec2());
        assert!(!text.galley.elided);
        assert!(rect.right() <= clip.right() + 1., "{rect:?} {clip:?}");
    }
}

#[test]
fn narrow_sidebar_punctuation_and_trial() {
    let dir = test_dir();
    let mut h = Harness::new(&dir, vec2(770., 540.));
    h.position("使用与维护");
    h.click("标点与数字");
    h.click("斜杠保留 /");
    assert_eq!(
        h.app.repo.draft.options.marks.get(&'/').map(String::as_str),
        Some("/")
    );
    h.click("斜杠变顿号");
    h.click("保存设置");
    assert!(!h.app.repo.dirty(), "{}", h.app.message);
    h.click("输入试打");
    assert_eq!(h.app.page, Page::Trial);
    h.paint(vec![Event::Text("wqvb khlg/;abc/xyz".to_string())]);
    h.key(Key::Enter, Modifiers::NONE);
    h.position("你好中国、abc/xyz");
    assert!(!h.app.repo.dirty());
}

#[test]
fn english_word_spaces_follow_search_save_and_trial() {
    let dir = test_dir();
    let mut h = Harness::new(&dir, vec2(770., 540.));
    assert!(h.app.repo.draft.options.english_word_spaces);
    h.click("输入试打");
    h.paint(vec![Event::Text(";hello ;world".into())]);
    h.key(Key::Enter, Modifiers::NONE);
    h.position("hello world");
    h.app.reset_trial();
    h.paint(vec![Event::Text(";hello ;world.".into())]);
    h.key(Key::Enter, Modifiers::NONE);
    h.position("hello world.");
    h.app.reset_trial();
    h.paint(vec![Event::Text("wqvb ;hello".into())]);
    h.key(Key::Enter, Modifiers::NONE);
    h.paint(vec![Event::Text("khlg ".into())]);
    h.position("你好 hello 中国");
    h.click("常用设置");
    h.key(Key::F, Modifiers::CTRL);
    h.paint(vec![Event::Text("英文单词".into())]);
    h.paint(vec![]);
    h.toggle("英文单词前后加空格");
    assert!(!h.app.repo.draft.options.english_word_spaces);
    h.click("保存设置");
    assert!(!h.app.repo.dirty(), "{}", h.app.message);
    drop(h);
    let mut h = Harness::new(&dir, vec2(960., 736.));
    assert!(!h.app.repo.draft.options.english_word_spaces);
    h.click("输入试打");
    h.paint(vec![Event::Text("wqvb ;hello khlg ".into())]);
    h.position("你好hello中国");
}

#[test]
fn search_toggle_and_scheme_changes_survive_reopening() {
    let dir = test_dir();
    let mut h = Harness::new(&dir, vec2(960., 736.));
    h.key(Key::F, Modifiers::CTRL);
    h.paint(vec![Event::Text("全角字符".into())]);
    h.paint(vec![]);
    assert_eq!(h.app.search, "全角字符");
    h.toggle("默认使用全角字符");
    assert!(h.app.repo.draft.options.full_width);
    h.click("皮肤与外观");
    assert!(h.app.search.is_empty());
    h.click("梅花笺");
    h.click("浅色");
    h.key(Key::S, Modifiers::CTRL);
    assert!(!h.app.repo.dirty(), "{}", h.app.message);
    drop(h);
    let mut reopened = Harness::new(&dir, vec2(770., 540.));
    let o = &reopened.app.repo.draft.options;
    assert!(o.full_width);
    assert_eq!((o.skin, o.theme), (3, 1));
    assert!(!reopened.ctx.style().visuals.dark_mode);
    reopened.key(Key::F, Modifiers::CTRL);
    reopened.paint(vec![Event::Text("梅花笺".into())]);
    reopened.paint(vec![]);
    reopened.click("浏览全部皮肤  ›");
    assert_eq!(reopened.app.page, Page::Skins);
    assert!(reopened.app.search.is_empty());
}

// The two hosts render this same navigation and edit the same draft. Saving
// should work with the local Command key even when the user only uses a mouse.
#[test]
fn settings_roundtrip_across_pages() {
    let dir = test_dir();
    let mut h = Harness::new(&dir, vec2(960., 736.));
    for page in crate::pages::PAGES {
        h.click(page.label());
        assert_eq!(h.app.page, page);
    }
    h.click("常用设置");
    h.app.repo.draft.options.auto_rank = true;
    h.app.repo.draft.options.quick.insert('a', "墨点".into());
    h.app
        .repo
        .draft
        .options
        .user
        .push(("aa".into(), "试验词".into()));
    let mut modifiers = Modifiers::COMMAND;
    if cfg!(target_os = "macos") {
        modifiers.mac_cmd = true
    } else {
        modifiers.ctrl = true
    };
    h.key(Key::S, modifiers);
    assert!(!h.app.repo.dirty(), "{}", h.app.message);
    let fresh = Repository::open(dir.clone());
    assert_eq!(fresh.saved, h.app.repo.draft);
    assert!(!fresh.saved.options.vertical);
}

#[test]
fn home_controls_and_candidate_preview_track_draft() {
    for size in [vec2(960., 736.), vec2(770., 540.)] {
        let dir = test_dir();
        let mut h = Harness::new(&dir, size);
        h.position("横向");
        h.click("五笔 98");
        assert_eq!(h.app.repo.draft.options.table, 1);
        h.click("纵向");
        assert!(h.app.repo.draft.options.vertical);
        h.click("横向");
        assert!(!h.app.repo.draft.options.vertical);
        h.click("纯拼音");
        assert_eq!(h.app.repo.draft.options.mode, 2);
        h.position("nihao");
        h.click("撤销更改");
        h.position("khlg");
        assert!(!h.app.repo.dirty());
    }
}
#[test]
fn trial_keeps_the_candidate_area_blank_until_backspace_restores_matches() {
    fn frame(h: &Harness, code: &str) -> Rect {
        let pos = h.position(code);
        h.output
            .shapes
            .iter()
            .filter_map(|shape| {
                if let Shape::Rect(r) = &shape.shape
                    && r.stroke.width > 0.
                    && r.rect.contains(pos)
                {
                    Some(r.rect)
                } else {
                    None
                }
            })
            .min_by(|a, b| a.area().total_cmp(&b.area()))
            .expect("candidate border")
    }
    for vertical in [false, true] {
        let mut h = Harness::new(&test_dir(), vec2(960., 736.));
        h.app.repo.draft.options.vertical = vertical;
        h.click("输入试打");
        h.paint(vec![Event::Text("wqv".into())]);
        let full = frame(&h, "wqv");
        h.paint(vec![Event::Text("x".into())]);
        let empty = frame(&h, "wqvx");
        assert_eq!(empty.left_top(), full.left_top());
        assert_eq!(empty.height(), full.height());
        assert!(empty.width() >= full.width());
        let blank = empty.shrink(4.).with_min_y(empty.top() + 30.);
        assert!(
            !h.output
                .shapes
                .iter()
                .any(|s| { matches!(&s.shape, Shape::Text(t) if blank.contains(t.pos)) })
        );
        h.click_at(blank.center());
        h.position("wqvx");
        h.key(Key::Backspace, Modifiers::NONE);
        assert_eq!(frame(&h, "wqv"), full);
        h.key(Key::Escape, Modifiers::NONE);
        h.position("等待输入");
    }
}

#[test]
fn trial_anchors_choices_directly_below_code_and_backspace_only_edits_preedit() {
    let dir = test_dir();
    let mut h = Harness::new(&dir, vec2(960., 736.));
    h.click("输入试打");
    h.paint(vec![Event::Text("wqvb khlg".into())]);
    h.paint(vec![]);
    let code = h.position("khlg");
    let word = h
        .output
        .shapes
        .iter()
        .find_map(|s| {
            if let Shape::Text(t) = &s.shape
                && t.galley.text().ends_with("中国")
            {
                return Some(t.pos + t.galley.rect.center().to_vec2());
            }
            None
        })
        .unwrap();
    assert!((16.0..=50.0).contains(&(word.y - code.y)));
    for code in ["khl", "kh", "k"] {
        h.key(Key::Backspace, Modifiers::NONE);
        h.position("你好");
        h.position(code);
    }
    h.key(Key::Backspace, Modifiers::NONE);
    h.position("你好");
    h.key(Key::Backspace, Modifiers::NONE);
    h.position("你");
}

#[cfg(target_os = "macos")]
#[test]
fn mac_font_field_and_presets_keep_local_defaults() {
    let dir = test_dir();
    let mut h = Harness::new(&dir, vec2(770., 540.));
    assert_eq!(
        h.app.repo.draft.options.key_settings,
        crate::host::SETTINGS_KEY
    );
    h.click("快捷键");
    h.position("Ctrl + Shift + P");
    h.key(Key::F, Modifiers::CTRL);
    h.paint(vec![Event::Text("候选字体".into())]);
    h.paint(vec![]);
    h.click("系统默认（苹方）");
    assert!(!h.app.repo.dirty());
    h.paint(vec![Event::Text("Songti SC".into())]);
    assert_eq!(h.app.repo.draft.options.typeface, "Songti SC");
    for _ in 0..9 {
        h.key(Key::Backspace, Modifiers::NONE);
    }
    assert!(!h.app.repo.dirty());
    assert!(h.app.repo.draft.options.validate().is_ok());
    for expert in [true, false] {
        let options = crate::config::preset(expert);
        assert_eq!(options.key_settings, 768 + b'P' as usize);
        assert!(options.validate().is_ok());
    }
}

#[test]
fn trial_opens_on_demand_and_is_discarded_when_leaving() {
    let dir = test_dir();
    let mut h = Harness::new(&dir, vec2(960., 736.));
    assert!(h.app.trial.is_none());
    h.click("五笔 98");
    h.click("输入试打");
    assert!(h.app.trial.is_some());
    h.position("五笔 98");
    h.click("常用设置");
    assert!(h.app.trial.is_none());
    h.click("撤销更改");
    assert!(h.app.trial.is_none());
}

#[test]
fn menu_routes_do_not_override_a_settings_draft() {
    let mut h = Harness::new(&test_dir(), vec2(960., 736.));
    h.click("五笔 98");
    for (id, page) in [
        (1, Page::Main),
        (5, Page::Skins),
        (6, Page::Panel),
        (2, Page::Words),
        (3, Page::Trial),
    ] {
        assert_eq!(Page::start(id), page);
        h.app.go(Page::start(id));
        h.paint(vec![]);
        assert_eq!(h.app.page, page);
        assert_eq!(h.app.repo.draft.options.table, 1);
        assert!(h.app.repo.dirty());
    }
}
