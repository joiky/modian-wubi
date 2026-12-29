use crate::{App, config::Data, theme::*};
use eframe::egui::*;
use modian_core::{Engine, Key as Input, Stage};

pub struct Trial {
    engine: Engine,
    text: String,
    chinese: bool,
    shift: bool,
    held: bool,
}
impl Trial {
    pub fn new(data: &Data) -> Self {
        let mut engine = Engine::new(data.options.clone(), modian_windows::services());
        engine.set_learned(data.learning[data.options.table].clone());
        Self {
            engine,
            text: String::new(),
            chinese: !data.options.start_english,
            shift: false,
            held: false,
        }
    }
    #[cfg(feature = "visual-tests")]
    pub fn demo(&mut self) {
        for c in "wqvb khlg".chars() {
            self.input(c)
        }
    }
    fn apply(&mut self, key: Input) {
        if let Some(result) = self.engine.feed(key) {
            self.text.push_str(&result);
            self.engine.take_changes();
        } else {
            self.engine.break_sequence();
            match key {
                Input::Backspace => {
                    self.text.pop();
                }
                Input::Char(c) => self.text.push(c),
                Input::Enter => self.text.push('\n'),
                _ => {}
            }
        }
        if self.text.len() > 12000 {
            let mut i = self.text.len() - 8000;
            while !self.text.is_char_boundary(i) {
                i += 1
            }
            self.text.drain(..i);
        }
    }
    fn input(&mut self, ch: char) {
        let key = Input::from(ch);
        let blank = !self.engine.composing();
        let o = self.engine.options();
        if let Some(mark) = self.engine.decimal_mark(key)
            && self.text.ends_with(modian_core::is_input_digit)
        {
            self.text.push(mark);
            self.engine.break_sequence();
            return;
        }
        if !self.chinese && blank {
            if o.temp_chinese && key.matches(o.temp_key) {
                self.apply(Input::OnceChinese)
            } else if o.full_width && key.printable().is_some() {
                self.apply(Input::Wide(ch))
            } else if key == Input::Backspace {
                self.text.pop();
            } else if ch != '\u{1b}' {
                self.text.push(ch)
            }
        } else {
            self.apply(key)
        }
    }
    fn toggle(&mut self) {
        if self.engine.composing() {
            let action = match self.engine.options().shift_action {
                2 => Input::Escape,
                _ if self.engine.stage() == Stage::English => Input::Enter,
                1 if !self.engine.list().is_empty() => Input::Choose(self.engine.selected()),
                _ => Input::Raw,
            };
            self.apply(action);
            self.engine.cancel();
        }
        self.chinese = !self.chinese;
    }
    fn examples(&self) -> Vec<(String, String, &'static str)> {
        let o = self.engine.options();
        let mut rows = vec![];
        if o.mode == 2 {
            rows.push(("ni".into(), "你".into(), "拼音选字，按数字确认候选"));
            rows.push(("zhong".into(), "中".into(), "完整拼音，按空格确认首选"));
            rows.push(("guo".into(), "国".into(), "按方向键或翻页键浏览候选"));
        } else {
            if o.single_only {
                rows.push((
                    self.engine.table().encode("你"),
                    "你".into(),
                    "输入单字编码，按空格确认首选",
                ));
                rows.push((
                    self.engine.table().encode("好"),
                    "好".into(),
                    "按方向键或翻页键浏览候选",
                ));
            } else {
                rows.push((
                    self.engine.table().encode("你好"),
                    "你好".into(),
                    "空格确认首选，按数字选词",
                ));
                rows.push((
                    self.engine.table().encode("中国"),
                    "中国".into(),
                    "输入四码，观察候选顺序",
                ));
            }
            if o.pinyin_key != 0 {
                rows.push((
                    format!("{}ni", o.pinyin_key as u8 as char),
                    "你".into(),
                    "临时拼音，选字后返回原输入方案",
                ));
            }
            rows.push(("zni".into(), "你".into(), "拼音反查五笔编码"));
        }
        if o.temp_key != 0 {
            rows.push((
                format!("{}abc/xyz", o.temp_key as u8 as char),
                "abc/xyz".into(),
                "临时英文，按回车上屏",
            ));
        }
        let slash = "/".to_string();
        let (result, label) = if o.temp_key == 47 {
            ("临时英文".into(), "斜杠是当前临时英文引导键")
        } else if o.pinyin_key == 47 {
            ("临时拼音".into(), "斜杠是当前临时拼音引导键")
        } else if o.quick_key == 47 && !o.quick.is_empty() {
            ("快捷短语".into(), "斜杠是当前快捷短语引导键")
        } else if o.punctuation {
            (
                o.marks.get(&'/').cloned().unwrap_or_else(|| "、".into()),
                "按当前中文标点设置输出斜杠对应的字符",
            )
        } else {
            (
                if o.full_width { "／" } else { "/" }.into(),
                "按当前字符宽度输出斜杠",
            )
        };
        rows.push((slash, result, label));
        rows
    }
    fn shortcut(&mut self, vk: usize, m: Modifiers) -> bool {
        if (!m.ctrl && !m.shift) || m.mac_cmd || m.alt || vk == 0 {
            return false;
        }
        let chord = vk + usize::from(m.ctrl) * 256 + usize::from(m.shift) * 512;
        let o = self.engine.options();
        if chord == o.key_language {
            self.toggle();
            return true;
        }
        let busy = self.engine.composing();
        if self.chinese {
            let action = if chord == o.key_symbols {
                Some(Input::Symbols)
            } else if chord == o.key_rare {
                Some(Input::ShowRare)
            } else if chord == o.key_lookup {
                Some(Input::Lookup)
            } else if chord == o.key_add {
                Some(Input::Add)
            } else if m.ctrl && !m.shift && (49..=57).contains(&vk) && busy {
                Some(Input::Promote(vk - 49))
            } else {
                None
            };
            if let Some(key) = action {
                self.apply(key);
                return true;
            }
        }
        let mut next = if !busy && [o.key_width, o.key_punctuation].contains(&chord)
            || self.chinese && [o.key_scheme, o.key_single, o.key_script].contains(&chord)
        {
            o.clone()
        } else {
            return false;
        };
        if chord == o.key_width {
            next.full_width = !next.full_width
        } else if chord == o.key_punctuation {
            next.punctuation = !next.punctuation
        } else if chord == o.key_scheme {
            next.mode = if next.mode == 1 { 0 } else { 1 }
        } else if chord == o.key_single {
            next.single_only = !next.single_only
        } else if chord == o.key_script {
            next.traditional = !next.traditional
        }
        self.engine.configure(next);
        true
    }
    fn handle(&mut self, ctx: &Context) {
        let (events, mods, focused) = ctx.input(|i| (i.events.clone(), i.modifiers, i.focused));
        if !focused {
            self.shift = false;
            self.held = false;
            return;
        }
        if !self.held && mods.shift {
            self.shift = !mods.ctrl && !mods.alt;
        }
        let mut skip_text = false;
        for event in events {
            match event {
                Event::Text(text) => {
                    self.shift = false;
                    if std::mem::take(&mut skip_text) {
                        continue;
                    }
                    for ch in text
                        .chars()
                        .filter(|c| c.is_ascii() && !c.is_ascii_control())
                    {
                        self.input(ch);
                    }
                }
                Event::Key {
                    key,
                    physical_key,
                    pressed: true,
                    modifiers: m,
                    ..
                } => {
                    self.shift = false;
                    skip_text = false;
                    let vk = crate::preferences::vk(physical_key.unwrap_or(key)).unwrap_or(0);
                    if self.shortcut(vk, m) {
                        skip_text = true;
                        continue;
                    }
                    if m.alt || m.ctrl {
                        continue;
                    }
                    match key {
                        Key::Backspace => self.input('\u{8}'),
                        Key::Enter => self.input('\n'),
                        Key::Escape => self.input('\u{1b}'),
                        Key::Tab if self.engine.options().tab_pages => self.apply(if m.shift {
                            Input::PagePrev
                        } else {
                            Input::PageNext
                        }),
                        Key::Delete => self.apply(Input::Delete),
                        Key::PageDown => self.apply(Input::PageNext),
                        Key::PageUp => self.apply(Input::PagePrev),
                        Key::ArrowUp | Key::ArrowLeft => self.apply(Input::Prev),
                        Key::ArrowDown | Key::ArrowRight => self.apply(Input::Next),
                        Key::Home => self.apply(Input::Home),
                        Key::End => self.apply(Input::End),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        if mods.ctrl || mods.alt {
            self.shift = false
        }
        if self.held && self.shift && !mods.shift && self.engine.options().shift_switch {
            self.toggle()
        }
        self.held = mods.shift;
        if !mods.shift {
            self.shift = false
        }
    }
}
impl App {
    pub fn reset_trial(&mut self) {
        self.trial = Trial::new(&self.repo.draft)
    }
    pub fn trial_ui(&mut self, ui: &mut Ui) {
        if !ui.ctx().wants_keyboard_input() {
            self.trial.handle(ui.ctx())
        }
        ui.add_space(6.);
        let mut clear = false;
        let t = &mut self.trial;
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add_space(8.);
            ui.horizontal(|ui| {
                let o = t.engine.options();
                ui.label(title(
                    if o.mode == 2 {
                        "纯拼音"
                    } else if o.table == 0 {
                        "极点五笔 86"
                    } else {
                        "五笔 98"
                    },
                    15.,
                ));
                ui.label(note(if o.full_width { "全角" } else { "半角" }));
                ui.label(note(if o.punctuation {
                    "中文标点"
                } else {
                    "英文标点"
                }));
                if ui
                    .button(if t.chinese {
                        "切到英文"
                    } else {
                        "切到中文"
                    })
                    .clicked()
                {
                    t.toggle()
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.link("清空试打").clicked() {
                        clear = true
                    }
                    if ui.link("复制正文").clicked() {
                        ui.ctx().copy_text(t.text.clone())
                    }
                });
            });
            hairline(ui);
            ui.add_space(7.);
            ScrollArea::vertical()
                .id_salt("text")
                .min_scrolled_height(78.)
                .max_height(138.)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    ui.set_min_height(74.);
                    ui.set_width(ui.available_width());
                    if t.text.is_empty() {
                        ui.label(
                            RichText::new("直接输入编码，或点击下方示例")
                                .size(19.)
                                .color(muted()),
                        );
                    } else {
                        ui.label(RichText::new(&t.text).size(22.).color(ink()));
                    }
                });
            let e = &t.engine;
            let mut pick = None;
            let mut change = None;
            Frame::new()
                .fill(canvas())
                .corner_radius(7)
                .inner_margin(12)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(if e.composing() {
                                e.panel_code()
                            } else {
                                "等待输入"
                            })
                            .monospace()
                            .size(16.)
                            .color(accent()),
                        );
                        if e.composing() {
                            ui.label(note(e.description()));
                        }
                        if e.page_count() > 1 {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.small_button("›").clicked() {
                                    change = Some(Input::PageNext)
                                }
                                ui.label(note(format!("{} / {}", e.page() + 1, e.page_count())));
                                if ui.small_button("‹").clicked() {
                                    change = Some(Input::PagePrev)
                                }
                            });
                        }
                    });
                    let o = e.options();
                    let layout = if o.vertical {
                        Layout::top_down(Align::Min)
                    } else {
                        Layout::left_to_right(Align::Center).with_main_wrap(true)
                    };
                    ui.with_layout(layout, |ui| {
                        ui.set_min_height(37.);
                        if !e.composing() {
                            ui.label(note("空格确认首选，按数字选词，Esc 取消。"));
                        } else if e.list().is_empty() {
                            ui.label("继续输入编码，或按退格修正。");
                        }
                        for (i, item) in e.page_items().iter().enumerate() {
                            let index = e.page() * o.page_size + i;
                            let mut text = if o.show_number {
                                format!("{}  {}", i + 1, item.text)
                            } else {
                                item.text.clone()
                            };
                            let hint = e.candidate_hint(item);
                            if !hint.is_empty() {
                                text.push_str("   ");
                                text.push_str(hint);
                            }
                            if crate::skins::candidate(
                                ui,
                                o,
                                &text,
                                index == e.selected(),
                                o.font_size as f32,
                                o.mouse_select,
                            )
                            .clicked()
                            {
                                pick = Some(index)
                            }
                        }
                    });
                });
            if let Some(i) = pick {
                t.apply(Input::Choose(i))
            }
            if let Some(key) = change {
                t.apply(key)
            }
            ui.add_space(10.);
        });
        section(ui, "试试这些按键");
        card().show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.;
            ui.set_width(ui.available_width());
            for (idx, (code, word, desc)) in t.examples().into_iter().enumerate() {
                if idx > 0 {
                    hairline(ui)
                }
                row(ui, &word, desc, 158., |ui| {
                    if ui
                        .add(
                            Button::new(RichText::new(&code).monospace().color(accent()))
                                .min_size(vec2(112., 30.)),
                        )
                        .clicked()
                    {
                        t.engine.cancel();
                        t.chinese = true;
                        for c in code.chars() {
                            t.input(c)
                        }
                    }
                });
            }
        });
        if clear {
            self.reset_trial()
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn examples_follow_scheme_and_slash() {
        let mut data = Data::default();
        for id in [0, 1] {
            data.options.table = id;
            let mut t = Trial::new(&data);
            for (code, word, _) in t.examples().iter().take(2) {
                assert!(!code.is_empty());
                for k in code.chars() {
                    t.input(k)
                }
                assert!(
                    t.engine.list().iter().any(|c| &c.text == word),
                    "{id} {code} {word}"
                );
                t.engine.cancel();
            }
        }
        data.options.temp_key = b':' as usize;
        data.options.marks.insert('/', "/".to_string());
        let mut t = Trial::new(&data);
        assert_eq!(t.examples()[2].0, "`ni");
        assert_eq!(t.examples()[3].0, "zni");
        assert_eq!(t.examples()[4].0, ":abc/xyz");
        assert_eq!(t.examples().last().unwrap().1, "/");
        assert!(t.shortcut(32, Modifiers::SHIFT));
        t.input('8');
        t.input('/');
        assert_eq!(t.text, "８/");
        assert!(t.shortcut(190, Modifiers::CTRL));
        assert_eq!(t.examples().last().unwrap().1, "／");
        data.options.mode = 2;
        data.options.temp_key = 0;
        data.options.key_width = 0;
        let mut t = Trial::new(&data);
        assert!(!t.shortcut(32, Modifiers::SHIFT));
        assert_eq!(t.examples().len(), 4);
        assert_eq!(t.examples()[0].0, "ni");
    }
    #[test]
    fn temporary_pinyin_example_uses_the_configured_key() {
        let mut data = Data::default();
        data.options.mode = 1;
        data.options.pinyin_key = b'/' as usize;
        let mut t = Trial::new(&data);
        assert_eq!(t.examples()[2].0, "/ni");
        t.input('/');
        assert_eq!(t.engine.description(), "临时拼音");
        for c in "ni khlg ".chars() {
            t.input(c);
        }
        assert_eq!(t.text, "你中国");
        data.options.pinyin_key = 0;
        assert_eq!(Trial::new(&data).examples()[2].0, "zni");
    }
    #[test]
    fn numeric_marks_follow_the_text_left_of_the_caret() {
        for (marks, wide, input, expected) in [
            (".,", false, "3.8.8", "3.8.8"),
            (".,", false, "12,345.67", "12,345.67"),
            (".,", false, "3..8/9", "3.。8、9"),
            (".,", false, "3\u{8}.", "。"),
            (".,", false, "3.\u{8}.8", "3.8"),
            (".,", false, "wqvb2.", "您好。"),
            (".,", true, "3.8.8", "３.８.８"),
            ("", false, "3.8,8", "3。8，8"),
            ("/", false, "3/8.8", "3/8。8"),
        ] {
            let mut data = Data::default();
            data.options.decimal_marks = marks.into();
            data.options.full_width = wide;
            let mut t = Trial::new(&data);
            for c in input.chars() {
                t.input(c);
            }
            assert_eq!(t.text, expected, "input={input:?}, marks={marks:?}");
        }
    }
    #[test]
    fn preview_is_local() {
        let data = Data::default();
        let mut t = Trial::new(&data);
        for c in "wqvb khlg ;abc/xyz\n/".chars() {
            t.input(c)
        }
        assert_eq!(t.text, "你好中国abc/xyz、");
        t.toggle();
        for c in "a;wqvb b".chars() {
            t.input(c)
        }
        assert_eq!(t.text, "你好中国abc/xyz、a你好b");
        assert!(!t.chinese);
        assert!(data.learning[0].is_empty());
    }
}
