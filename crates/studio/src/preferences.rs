use crate::{App, pages::Page, theme::*};
use eframe::egui::*;
use modian_core::{Options, RULES, standard_mark, valid_chord};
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
        _ => modian_windows::logical(vk, false)
            .and_then(|key| key.printable())
            .map_or_else(|| "?".into(), |c| c.to_string()),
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
                let choices = if v.kind == "Character" {
                    std::iter::once((0, "禁用".to_string()))
                        .chain(PUNCTUATION.chars().map(|c| (c as usize, c.to_string())))
                        .collect::<Vec<_>>()
                } else {
                    v.items
                        .split('|')
                        .enumerate()
                        .map(|(i, s)| (i, s.to_string()))
                        .collect()
                };
                let label = choices
                    .iter()
                    .find(|(id, _)| *id == n)
                    .map_or("未设置", |(_, s)| s.as_str());
                let width = if v.kind == "Character" { 85. } else { 178. };
                let mut combo = ComboBox::from_id_salt(v.key)
                    .selected_text(label)
                    .width(width);
                if v.kind == "Character" {
                    combo = combo.height(265.);
                }
                combo.show_ui(ui, |ui| {
                    for (i, label) in choices {
                        let text = if v.key == "accent" {
                            RichText::new(format!("●   {label}")).color(ACCENTS[i])
                        } else {
                            RichText::new(label)
                        };
                        ui.selectable_value(&mut n, i, text);
                    }
                });
                opt.set_number(v.key, n);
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
                    b = b.fill(SOFT).stroke(Stroke::new(1_f32, JADE))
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
        let mut found = Vec::new();
        for &setting in all() {
            let matched = if search {
                [
                    setting.tab,
                    setting.group,
                    setting.title,
                    setting.help,
                    setting.key,
                    setting.items,
                ]
                .iter()
                .any(|part| part.to_lowercase().contains(&needle))
            } else {
                setting.tab == tab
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
        if !search && self.page == Page::Panel {
            preview(ui, &self.repo.draft.options)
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
                                ui.painter()
                                    .rect_filled(area, 5, if c == '/' { SOFT } else { BG });
                                ui.painter().text(
                                    area.center(),
                                    Align2::CENTER_CENTER,
                                    c,
                                    FontId::monospace(16.),
                                    JADE,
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
                                            .hint_text(RichText::new(default).color(MUTED))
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
fn preview(ui: &mut Ui, o: &Options) {
    let dark = o.theme == 2;
    let fg = if dark { PAPER } else { INK };
    let accent = ACCENTS[o.accent];
    card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add_space(6.);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(title("候选预览", 14.));
                ui.label(note(format!(
                    "{} px  ·  {}",
                    o.font_size,
                    if o.compact { "紧凑" } else { "标准" }
                )));
            });
            ui.add_space(16.);
            let pad = if o.compact { 4 } else { 8 };
            Frame::new()
                .fill(if dark { INK } else { PAPER })
                .stroke(Stroke::new(1_f32, HAIR))
                .corner_radius(7)
                .inner_margin(pad)
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing = vec2(2., 2.);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("khlg")
                                    .monospace()
                                    .color(if dark { SOFT } else { accent })
                                    .size(o.font_size as f32 - 1.),
                            );
                            ui.label(
                                RichText::new("   五笔")
                                    .color(if dark { SOFT } else { MUTED })
                                    .size(11.),
                            );
                        });
                        let layout = if o.vertical {
                            Layout::top_down(Align::Min)
                        } else {
                            Layout::left_to_right(Align::Center)
                        };
                        ui.allocate_ui_with_layout(vec2(0., 0.), layout, |ui| {
                            for (n, word) in ["中国", "跨国", "跑车"].iter().enumerate() {
                                Frame::new()
                                    .fill(if n == 0 { accent } else { Color32::TRANSPARENT })
                                    .corner_radius(5)
                                    .inner_margin(Margin::symmetric(pad + 1, pad / 2))
                                    .show(ui, |ui| {
                                        let color = if n == 0 { PAPER } else { fg };
                                        ui.horizontal(|ui| {
                                            if o.show_number {
                                                ui.label(
                                                    RichText::new((n + 1).to_string())
                                                        .size((o.font_size as f32 - 4.).max(11.))
                                                        .color(color),
                                                );
                                            }
                                            let text = if o.bold {
                                                title(*word, o.font_size as f32)
                                            } else {
                                                RichText::new(*word).size(o.font_size as f32)
                                            };
                                            ui.label(text.color(color));
                                        });
                                    });
                            }
                        });
                    });
                });
        });
        ui.add_space(5.);
    });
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
