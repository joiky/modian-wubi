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
fn search_toggle_and_scheme_changes_survive_reopening() {
    let dir = test_dir();
    let mut h = Harness::new(&dir, vec2(960., 736.));
    h.key(Key::F, Modifiers::CTRL);
    h.paint(vec![Event::Text("全角字符".into())]);
    h.paint(vec![]);
    assert_eq!(h.app.search, "全角字符");
    let line = h.position("默认使用全角字符");
    let knob = h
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
        .expect("full width switch");
    h.click_at(knob);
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
