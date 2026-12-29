use crate::{App, pages::Page, theme::*};
use eframe::egui::*;
use modian_core::{RULES, standard_mark, valid_chord};
use std::sync::OnceLock;

#[derive(Clone, Copy)]
struct Setting {
    tab: &'static str,
    group: &'static str,
    key: &'static str,
    kind: &'static str,
    title: &'static str,
    help: &'static str,
    items: &'static str,
}
fn all() -> &'static [Setting] {
    static SETTINGS: OnceLock<Vec<Setting>> = OnceLock::new();
    SETTINGS.get_or_init(|| {
        include_str!("settings.tsv")
            .lines()
            .map(|line| {
                let [tab, group, key, kind, title, help, items] = line
                    .split('\t')
                    .collect::<Vec<_>>()
                    .try_into()
                    .expect("setting columns");
                #[cfg(target_os = "macos")]
                let (title, help, items) = match key {
                    "traditional" => (title, "使用 macOS 的简繁转换，候选与正文同步。", items),
                    "fontSize" => (title, "默认 14 点，随屏幕缩放。", "点"),
                    "gap" => (title, help, "点"),
                    "typeface" => (title, "输入已安装的字体名称，留空使用系统字体。", items),
                    "keySettings" => (title, "也可在输入法菜单或右击候选窗打开。", items),
                    "statusBar" => (
                        title,
                        "浮动状态栏可拖动，右击可打开设置。",
                        "仅菜单栏|跟随光标|浮动，记住本次位置",
                    ),
                    "showMode" => (title, "切换中英、全半角或标点时短暂提示。", items),
                    "forceFollow" => (
                        title,
                        "部分应用报告的光标位置不准确时，可改用选区末尾。",
                        items,
                    ),
                    "generalTone" => (title, "使用 Mac 系统提示音。", "默认提示|Glass|Basso|Tink"),
                    "manualRank" => (
                        title,
                        "Ctrl + 数字置顶。向前删除键（Fn + Delete）再按数字隐藏。",
                        items,
                    ),
                    _ => (title, help, items),
                };
                Setting {
                    tab,
                    group,
                    key,
                    kind,
                    title,
                    help,
                    items,
                }
            })
            .collect()
    })
}
fn search_index() -> &'static [String] {
    static INDEX: OnceLock<Vec<String>> = OnceLock::new();
    INDEX.get_or_init(|| {
        all()
            .iter()
            .map(|s| {
                [s.tab, s.group, s.title, s.help, s.key, s.items]
                    .join("\n")
                    .to_lowercase()
            })
            .collect()
    })
}

fn segments(ui: &mut Ui, labels: &[&str], selected: &mut usize) {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 2.;
        Frame::new()
            .fill(canvas())
            .corner_radius(9)
            .inner_margin(3)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (index, &label) in labels.iter().enumerate().rev() {
                        let active = index == *selected;
                        let button =
                            Button::new(RichText::new(label).size(13.5).color(if active {
                                on_accent()
                            } else {
                                ink()
                            }))
                            .corner_radius(7)
                            .min_size(vec2(68., 29.))
                            .fill(if active {
                                accent()
                            } else {
                                Color32::TRANSPARENT
                            })
                            .stroke(Stroke::NONE);
                        let response = ui.add(button).on_hover_cursor(CursorIcon::PointingHand);
                        response.widget_info(|| {
                            WidgetInfo::selected(WidgetType::RadioButton, true, active, label)
                        });
                        if response.clicked() {
                            *selected = index;
                        }
                    }
                });
            });
    });
}

fn favorites(ui: &mut Ui, o: &mut modian_core::Options) {
    section(ui, "输入方案");
    card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 5.;
        for (i, name) in ["输入模式", "五笔码表", "候选排列"].into_iter().enumerate() {
            if i > 0 {
                hairline(ui);
            }
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    ui.label(normal(name));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| match i {
                        0 => segments(ui, &["五笔拼音混输", "纯五笔", "纯拼音"], &mut o.mode),
                        1 => {
                            ui.add_enabled_ui(o.mode != 2, |ui| {
                                segments(ui, &["极点五笔 86", "五笔 98"], &mut o.table);
                            })
                            .response
                            .on_disabled_hover_text("切换到混输或纯五笔后可选码表");
                        }
                        _ => {
                            let mut index = usize::from(o.vertical);
                            segments(ui, &["横向", "纵向"], &mut index);
                            o.vertical = index == 1;
                        }
                    });
                });
            });
        }
    });
}

pub const PUNCTUATION: &str = "/\\,.!?:;\"'()[]<>~^_{}$+-=|@#%&*\x60";
pub fn chord(value: usize) -> String {
    if value == 0 {
        return "未设置".into();
    }
    let vk = value & 255;
    let name = match vk {
        112..=123 => format!("F{}", vk - 111),
        27 => "Esc".into(),
        32 => "空格".into(),
        65..=90 | 48..=57 => (vk as u8 as char).to_string(),
        _ => [
            Key::Semicolon,
            Key::Equals,
            Key::Comma,
            Key::Minus,
            Key::Period,
            Key::Slash,
            Key::Backtick,
            Key::OpenBracket,
            Key::Backslash,
            Key::CloseBracket,
            Key::Quote,
        ]
        .into_iter()
        .zip(r";=,-./`[\]'".chars())
        .find(|(key, _)| self::vk(*key) == Some(vk))
        .map_or_else(|| "?".into(), |(_, c)| c.to_string()),
    };
    format!(
        "{}{}{}",
        if value & 256 > 0 { "Ctrl + " } else { "" },
        if value & 512 > 0 { "Shift + " } else { "" },
        name
    )
}
pub(crate) fn vk(key: Key) -> Option<usize> {
    let value = match key {
        Key::Escape => 27,
        Key::Space => 32,
        Key::Semicolon | Key::Colon => 186,
        Key::Equals | Key::Plus => 187,
        Key::Comma => 188,
        Key::Minus => 189,
        Key::Period => 190,
        Key::Slash | Key::Questionmark => 191,
        Key::Backtick => 192,
        Key::OpenBracket | Key::OpenCurlyBracket => 219,
        Key::Backslash | Key::Pipe => 220,
        Key::CloseBracket | Key::CloseCurlyBracket => 221,
        Key::Quote => 222,
        _ => {
            let n = key.name();
            if n.len() == 1 && n.as_bytes()[0].is_ascii_alphanumeric() {
                n.as_bytes()[0].to_ascii_uppercase() as usize
            } else {
                111 + n.strip_prefix('F')?.parse::<usize>().ok()?
            }
        }
    };
    Some(value)
}
impl App {
    pub fn capture_keys(&mut self, ctx: &Context) {
        let Some(name) = self.capture else { return };
        let event = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                Event::Key {
                    pressed: true,
                    repeat: false,
                    key,
                    physical_key,
                    modifiers,
                    ..
                } => Some((physical_key.unwrap_or(*key), *modifiers)),
                _ => None,
            })
        });
        let Some((k, m)) = event else { return };
        ctx.input_mut(|i| {
            i.events
                .retain(|e| !matches!(e, Event::Key { .. } | Event::Text(_)))
        });
        if k == Key::Escape && m.is_none() {
            self.capture = None;
            self.message.clear();
            return;
        }
        let value = if k == Key::Backspace && m.is_none() {
            0
        } else {
            let value = vk(k).unwrap_or(0) + usize::from(m.ctrl) * 256 + usize::from(m.shift) * 512;
            if m.mac_cmd || m.alt || !valid_chord(value) {
                self.warn("请选择可用的 Ctrl 或 Shift 组合，避免常用编辑快捷键。");
                return;
            }
            value
        };
        if value != 0
            && let Some(other) = all().iter().find(|v| {
                v.kind == "Shortcut"
                    && v.key != name
                    && self.repo.draft.options.number(v.key) == Some(value)
            })
        {
            self.warn(format!("该快捷键已用于「{}」。", other.title));
            return;
        }
        self.repo.draft.options.set_number(name, value);
        self.message.clear();
        self.capture = None;
    }
    fn control(&mut self, ui: &mut Ui, v: Setting) {
        let opt = &mut self.repo.draft.options;
        let mut n = opt.number(v.key).unwrap_or(0);
        match v.kind {
            "Flag" => {
                let mut enabled = n != 0;
                if toggle(ui, &mut enabled, v.title).changed() {
                    opt.set_number(v.key, usize::from(enabled));
                }
            }
            "Character" | "Choice" => {
                let character = v.kind == "Character";
                let displayed = if character {
                    if n == 0 {
                        "禁用"
                    } else {
                        PUNCTUATION
                            .find(n as u8 as char)
                            .map_or("未设置", |i| &PUNCTUATION[i..i + 1])
                    }
                } else {
                    v.items.split('|').nth(n).unwrap_or("未设置")
                };
                let mut combo = ComboBox::from_id_salt(v.key)
                    .selected_text(displayed)
                    .width(if character { 85. } else { 178. });
                if character {
                    combo = combo.height(265.);
                }
                combo.show_ui(ui, |ui| {
                    if character {
                        ui.selectable_value(&mut n, 0, "禁用");
                        for (i, ch) in PUNCTUATION.bytes().enumerate() {
                            ui.selectable_value(&mut n, usize::from(ch), &PUNCTUATION[i..i + 1]);
                        }
                    } else {
                        for (i, label) in v.items.split('|').enumerate() {
                            let text = if v.key == "accent" {
                                let o = modian_core::Options {
                                    skin: opt.skin,
                                    accent: i,
                                    ..Default::default()
                                };
                                let p = modian_core::appearance::palette(&o, dark());
                                RichText::new(format!("●   {label}")).color(rgb(p.accent))
                            } else {
                                RichText::new(label)
                            };
                            ui.selectable_value(&mut n, i, text);
                        }
                    }
                });
                if opt.number(v.key) != Some(n) {
                    if v.key == "skin" {
                        opt.accent = 0;
                    }
                    opt.set_number(v.key, n);
                }
            }
            "Range" => {
                let rule = RULES.iter().find(|r| r.key == v.key).unwrap();
                ui.label(note(v.items));
                if ui.small_button("＋").clicked() {
                    n = (n + 1).min(rule.max)
                }
                ui.add(DragValue::new(&mut n).range(rule.min..=rule.max).speed(0.2));
                if ui.small_button("−").clicked() {
                    n = n.saturating_sub(1).max(rule.min)
                }
                opt.set_number(v.key, n);
            }
            #[cfg(target_os = "macos")]
            "Field" if v.key == "typeface" => {
                // Keep the shared default in profiles, including when a user
                // clears the field after trying a custom font.
                const DEFAULT: &str = "Microsoft YaHei UI";
                let mut value = if opt.typeface.eq_ignore_ascii_case(DEFAULT) {
                    String::new()
                } else {
                    opt.typeface.clone()
                };
                if ui
                    .add(
                        TextEdit::singleline(&mut value)
                            .hint_text("系统默认（苹方）")
                            .desired_width(213.)
                            .margin(Margin::symmetric(8, 5)),
                    )
                    .changed()
                {
                    opt.typeface = if value.is_empty() {
                        DEFAULT.to_owned()
                    } else {
                        value
                    };
                }
            }
            "Field" => {
                if let Some(s) = opt.field_mut(v.key) {
                    ui.add(
                        TextEdit::singleline(s)
                            .desired_width(213.)
                            .margin(Margin::symmetric(8, 5)),
                    );
                }
            }
            "Shortcut" => {
                let listening = self.capture == Some(v.key);
                let val = if listening {
                    "请按组合键…".to_string()
                } else {
                    chord(n)
                };
                let mut b = Button::new(val).min_size(vec2(174., 29.));
                if listening {
                    b = b.fill(soft()).stroke(Stroke::new(1_f32, accent()))
                }
                if ui.add(b).clicked() {
                    self.capture = if listening { None } else { Some(v.key) };
                    self.message.clear();
                }
            }
            _ => unreachable!(),
        }
    }
    pub fn prefs(&mut self, ui: &mut Ui) {
        let tab = self.page.tab();
        let needle = self.search.trim().to_lowercase();
        let search = !needle.is_empty();
        let mut found = Vec::with_capacity(20);
        for (index, &setting) in all().iter().enumerate() {
            let matched = if search {
                search_index()[index].contains(&needle)
            } else {
                setting.tab == tab && !(self.page == Page::Main && setting.key == "mode")
                    || tab == "标点" && matches!(setting.key, "fullWidth" | "punctuation")
            };
            if matched {
                found.push(setting)
            }
        }
        let marks = if search {
            [
                "标点",
                "顿号",
                "斜杠",
                "符号映射",
                "/",
                "、",
                "\\",
                "自定义标点",
            ]
            .iter()
            .any(|t| t.contains(&needle))
        } else {
            tab == "标点"
        };
        if found.is_empty() && !marks {
            ui.add_space(20.);
            ui.label("未找到匹配设置。可以搜索「字号」「顿号」「临时英文」或「快捷键」。");
            return;
        }
        if !search
            && matches!(self.page, Page::Main | Page::Panel)
            && crate::skins::preview(ui, &self.repo.draft.options)
        {
            self.go(Page::Skins);
            return;
        }
        if !search && self.page == Page::Main {
            favorites(ui, &mut self.repo.draft.options);
        }
        if search
            && found.iter().any(|setting| setting.key == "skin")
            && ui.link("浏览全部皮肤  ›").clicked()
        {
            self.go(Page::Skins);
            return;
        }
        let mut drawn = false;
        for group in found.chunk_by(|a, b| a.group == b.group) {
            if marks && !drawn && group[0].group == "日期、时间和数字" {
                self.marks(ui);
                drawn = true;
            }
            let name = if search {
                format!("{}  /  {}", group[0].tab, group[0].group)
            } else {
                group[0].group.into()
            };
            section(ui, &name);
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 4.;
                for (idx, &s) in group.iter().enumerate() {
                    if idx > 0 {
                        hairline(ui)
                    }
                    ui.push_id(s.key, |ui| {
                        let width = match s.kind {
                            "Flag" => 67.,
                            "Character" => 100.,
                            "Field" => 255.,
                            "Range" => 156.,
                            _ => 193.,
                        };
                        if s.kind == "Field" && s.tab == "符号" {
                            ui.add_space(4.);
                            ui.label(normal(s.title));
                            if let Some(value) = self.repo.draft.options.field_mut(s.key) {
                                ui.add(
                                    TextEdit::singleline(value)
                                        .desired_width(f32::INFINITY)
                                        .font(FontId::proportional(16.))
                                        .margin(Margin::same(7)),
                                );
                            }
                            ui.add_space(5.);
                        } else {
                            row(ui, s.title, s.help, width, |ui| self.control(ui, s))
                        }
                    });
                }
            });
        }
        if marks && !drawn {
            self.marks(ui)
        }
        if !search && self.page == Page::Main {
            ui.add_space(5.);
            ui.horizontal(|ui| {
                if ui.link("设置斜杠与顿号").clicked() {
                    self.go(Page::Marks)
                }
                ui.separator();
                if ui.link("调整候选字号").clicked() {
                    self.go(Page::Panel)
                }
                ui.separator();
                if ui.link("选择皮肤").clicked() {
                    self.go(Page::Skins)
                }
            });
        }
    }
    fn marks(&mut self, ui: &mut Ui) {
        let opt = &mut self.repo.draft.options;
        ui.horizontal(|ui| {
            ui.label(title("自定义中文标点", 14.5));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.link("重置所有标点").clicked() {
                    opt.marks.clear()
                }
                if ui.link("斜杠保留 /").clicked() {
                    opt.marks.insert('/', "/".into());
                }
                if ui.link("斜杠变顿号").clicked() {
                    opt.marks.remove(&'/');
                    opt.punctuation = true;
                }
            });
        });
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add_space(3.);
            ui.label(note(
                "左边是键盘按键，右边填输出内容。清空后使用浅色显示的默认值。",
            ));
            let n = if ui.available_width() < 500. { 3 } else { 4 };
            let width = (ui.available_width() - (n - 1) as f32 * 10.) / n as f32;
            for chunk in PUNCTUATION.as_bytes().chunks(n) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.;
                    for &key in chunk {
                        let c = key as char;
                        ui.allocate_ui_with_layout(
                            vec2(width, 32.),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 5.;
                                let (area, _) =
                                    ui.allocate_exact_size(vec2(28., 27.), Sense::hover());
                                ui.painter().rect_filled(
                                    area,
                                    5,
                                    if c == '/' { soft() } else { canvas() },
                                );
                                ui.painter().text(
                                    area.center(),
                                    Align2::CENTER_CENTER,
                                    c,
                                    FontId::monospace(16.),
                                    accent(),
                                );
                                let default = match c {
                                    '"' => "“ ”".into(),
                                    '\'' => "‘ ’".into(),
                                    _ => standard_mark(c)
                                        .map(str::to_string)
                                        .unwrap_or_else(|| c.to_string()),
                                };
                                let mut value = opt.marks.get(&c).cloned().unwrap_or_default();
                                if ui
                                    .add(
                                        TextEdit::singleline(&mut value)
                                            .id_salt(("mark", c))
                                            .hint_text(RichText::new(default).color(muted()))
                                            .margin(Margin::symmetric(7, 4))
                                            .desired_width(width - 50.)
                                            .char_limit(16),
                                    )
                                    .changed()
                                {
                                    if value.is_empty() {
                                        opt.marks.remove(&c);
                                    } else {
                                        opt.marks.insert(c, value);
                                    }
                                }
                            },
                        );
                    }
                });
            }
            ui.add_space(4.);
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_setting_has_a_control() {
        use std::collections::HashSet;
        let expected: HashSet<_> = RULES
            .iter()
            .map(|s| s.key)
            .chain(modian_core::TEXT_FIELDS.iter().map(|e| e.0))
            .collect();
        let got: HashSet<_> = all().iter().map(|s| s.key).collect();
        assert_eq!(got, expected);
        assert_eq!(got.len(), all().len());
        let names = all().iter().find(|row| row.key == "skin").unwrap().items;
        assert!(
            names
                .split('|')
                .eq(modian_core::appearance::SKINS.iter().map(|s| s.name))
        );
        for row in all() {
            if row.kind == "Choice" {
                assert_eq!(
                    row.items.split('|').count(),
                    1 + RULES.iter().find(|r| r.key == row.key).unwrap().max
                )
            }
        }
        assert_eq!(PUNCTUATION.chars().collect::<HashSet<_>>().len(), 32);
        assert_eq!(chord(891), "Ctrl + Shift + F12");
        assert_eq!(chord(544), "Shift + 空格");
    }
}
