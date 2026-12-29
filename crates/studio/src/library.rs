use crate::host::{VERSION, store};
use crate::{
    App,
    config::{self, Data},
    pages::Page,
    platform::{self, Kind, Outcome},
    preferences::chord,
    setup::{self, Status},
    theme::*,
};
use eframe::egui::*;
use modian_core::{MAX_ENTRIES, Options, PROFILE_LIMIT, Table, valid_entry};
use std::fmt::Write;

#[derive(Default)]
pub struct Editor {
    word: String,
    code: String,
    query: String,
    edit: Option<usize>,
    learned: bool,
}
enum Edit {
    Prioritize(usize),
    Delete(usize),
    Modify(usize),
}
fn read(kind: Kind, limit: usize) -> Outcome<Option<Vec<u8>>> {
    let Some(path) = platform::pick(kind, false)? else {
        return Ok(None);
    };
    store::read_bytes(&path, limit)
        .map(Some)
        .map_err(|e| e.to_string())
}
fn run_row(ui: &mut Ui, label: &str, hint: &str, button: &str) -> bool {
    let mut hit = false;
    row(ui, label, hint, 142., |ui| {
        hit = ui
            .add(Button::new(button).min_size(vec2(109., 30.)))
            .clicked()
    });
    hit
}
impl App {
    fn add_entry(&mut self) {
        let word = self.words.word.trim().to_string();
        let code = self.words.code.trim().to_ascii_lowercase();
        if !valid_entry(&code, &word) {
            self.warn("编码使用一至四个 a 至 y 的字母，词条最多 64 个字符。");
            return;
        }
        let entries = &mut self.repo.draft.options.user;
        if entries.len() >= MAX_ENTRIES
            && self.words.edit.is_none()
            && !entries.iter().any(|(k, w)| k == &code && w == &word)
        {
            self.warn("个人词库最多一万条。");
            return;
        }
        if let Some(i) = self.words.edit
            && i < entries.len()
        {
            entries.remove(i);
        }
        entries.retain(|(k, w)| k != &code || w != &word);
        entries.insert(0, (code, word));
        self.words = Editor::default();
        self.inform("词条已放入草稿首位。保存后可在其他应用中使用。")
    }
    fn change_entry(&mut self, edit: Edit) {
        let o = &mut self.repo.draft.options;
        self.words.edit = None;
        if self.words.learned {
            if let Edit::Delete(i) = edit {
                self.repo.draft.learning[o.table].remove(i);
            }
            return;
        }
        match edit {
            Edit::Prioritize(i) => {
                let item = o.user.remove(i);
                o.user.insert(0, item);
            }
            Edit::Delete(i) => {
                o.user.remove(i);
            }
            Edit::Modify(i) => {
                self.words.code.clone_from(&o.user[i].0);
                self.words.word.clone_from(&o.user[i].1);
                self.words.edit = Some(i);
            }
        }
    }
    fn read_words(&mut self) -> Outcome<()> {
        let Some(bytes) = read(Kind::Words, 8 * 1024 * 1024)? else {
            return Ok(());
        };
        let (rows, n) = config::import(&bytes, &self.repo.draft.options.user)?;
        if rows.is_empty() {
            return Err(format!("没有新增词条。已跳过 {n} 条重复或无效记录。"));
        }
        let preview = rows
            .iter()
            .take(5)
            .map(|(code, word)| format!("{code}    {word}"))
            .collect::<Vec<_>>()
            .join("\n");
        if platform::confirm(&format!(
            "将 {} 条新词加入草稿？已跳过 {n} 条重复或无效记录。\n\n{preview}\n\n保存设置后生效。",
            rows.len()
        )) {
            self.words = Editor::default();
            self.inform(format!("已向草稿加入 {} 条词条。", rows.len()));
            self.repo.draft.options.user.extend(rows);
        }
        Ok(())
    }
    fn write_words(&mut self) -> Outcome<()> {
        let Some(path) = platform::pick(Kind::Words, true)? else {
            return Ok(());
        };
        let mut text = String::from("\u{feff}");
        for (code, word) in &self.repo.draft.options.user {
            writeln!(&mut text, "{code}\t{word}").unwrap();
        }
        self.repo.export(&path, &text)?;
        self.inform("已导出个人词库。请妥善保管明文文件。");
        Ok(())
    }
    pub fn library(&mut self, ui: &mut Ui) {
        ui.add_space(8.);
        ui.horizontal(|ui| {
            if ui
                .selectable_label(!self.words.learned, "个人词条")
                .clicked()
            {
                self.words.learned = false;
            }
            if ui
                .selectable_label(self.words.learned, "调序与隐藏")
                .clicked()
            {
                self.words.learned = true;
                self.words.edit = None;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.words.learned {
                    if ui.button("清空本表记录").clicked()
                        && platform::confirm("从草稿中清空当前五笔码表的调序、学习和隐藏记录？")
                    {
                        self.repo.draft.learning[self.repo.draft.options.table].clear();
                    }
                    if ui.button("重新读取").clicked() {
                        self.reload()
                    }
                } else {
                    if ui
                        .add_enabled(
                            !self.repo.draft.options.user.is_empty(),
                            Button::new("导出词库"),
                        )
                        .clicked()
                        && let Err(e) = self.write_words()
                    {
                        self.warn(e)
                    }
                    if ui.button("导入词库").clicked()
                        && let Err(e) = self.read_words()
                    {
                        self.warn(e)
                    }
                }
            });
        });
        ui.add_space(5.);
        if !self.words.learned {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_space(6.);
                let editing = self.words.edit.is_some();
                ui.label(title(
                    if editing {
                        "修改词条"
                    } else {
                        "添加词条或反查编码"
                    },
                    15.,
                ));
                ui.horizontal(|ui| {
                    let width =
                        (ui.available_width() - if editing { 328. } else { 262. }).max(100.);
                    if ui
                        .add(
                            TextEdit::singleline(&mut self.words.word)
                                .hint_text("输入或粘贴词语")
                                .desired_width(width)
                                .margin(Margin::symmetric(8, 7))
                                .char_limit(64),
                        )
                        .changed()
                    {
                        let table = Table::new(self.repo.draft.options.table);
                        let text = self.words.word.trim();
                        let known = table.reverse(text);
                        self.words.code = if known.is_empty() {
                            table.encode(text)
                        } else {
                            known.to_string()
                        };
                    }
                    ui.add(
                        TextEdit::singleline(&mut self.words.code)
                            .hint_text("编码")
                            .font(TextStyle::Monospace)
                            .desired_width(88.)
                            .margin(Margin::symmetric(8, 7))
                            .char_limit(4),
                    );
                    if ui
                        .add(action(if editing {
                            "确认修改"
                        } else {
                            "添加词条"
                        }))
                        .clicked()
                    {
                        self.add_entry()
                    }
                    if editing && ui.button("取消").clicked() {
                        self.words = Editor::default()
                    }
                });
                ui.label(note(
                    "输入中文自动查码，也可填写一至四个小写字母。Z 键保留。",
                ));
                ui.add_space(6.);
            });
        } else {
            ui.label(note(
                "当前码表的学习记录独立保存。移除隐藏记录后，原词将重新参与候选。",
            ));
        }
        ui.add_space(5.);
        let mut change = None;
        let options = &self.repo.draft.options;
        let history = &self.repo.draft.learning[options.table];
        let user = &options.user;
        let learned = self.words.learned;
        let total = if learned { history.len() } else { user.len() };
        let get = |i: usize| {
            if learned {
                let item = &history[i];
                (
                    item.code.as_str(),
                    item.word.as_str(),
                    match item.action {
                        'H' => "隐藏",
                        'P' => "置顶",
                        _ => "学习",
                    },
                )
            } else {
                (user[i].0.as_str(), user[i].1.as_str(), "")
            }
        };
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add_space(4.);
            ui.horizontal(|ui| {
                ui.add(
                    TextEdit::singleline(&mut self.words.query)
                        .hint_text("按编码或词语查找")
                        .desired_width(222.)
                        .margin(Margin::symmetric(8, 5)),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(note(format!("共 {total} 条")))
                });
            });
            let q = self.words.query.trim().to_ascii_lowercase();
            let rows = (0..total)
                .filter(|&i| {
                    let (k, w, _) = get(i);
                    k.starts_with(&q) || w.contains(&q)
                })
                .collect::<Vec<_>>();
            hairline(ui);
            if rows.is_empty() {
                ui.add_space(30.);
                ui.vertical_centered(|ui| {
                    ui.label(note(if total != 0 {
                        "没有匹配的词条"
                    } else if learned {
                        "当前码表没有学习记录"
                    } else {
                        "还没有个人词条，可以先添加一个常用名称。"
                    }));
                });
                ui.add_space(32.);
            }
            ScrollArea::vertical()
                .max_height(292.)
                .id_salt(("entries", learned))
                .show_rows(ui, 34., rows.len(), |ui, r| {
                    for index in r {
                        let i = rows[index];
                        let (code, word, kind) = get(i);
                        ui.push_id(i, |ui| {
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    [66., 32.],
                                    Label::new(RichText::new(code).monospace().color(accent())),
                                );
                                let width = (ui.available_width() - 192.).max(95.);
                                ui.add_sized([width, 32.], Label::new(word).truncate())
                                    .on_hover_text(word);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.link(if learned { "移除" } else { "删除" }).clicked()
                                    {
                                        change = Some(Edit::Delete(i))
                                    }
                                    if learned {
                                        ui.label(note(kind));
                                    } else {
                                        if ui.link("修改").clicked() {
                                            change = Some(Edit::Modify(i))
                                        }
                                        if ui.link("置顶").clicked() {
                                            change = Some(Edit::Prioritize(i))
                                        }
                                    }
                                });
                            });
                        });
                    }
                });
            ui.add_space(4.);
        });
        if let Some(change) = change {
            self.change_entry(change)
        }
    }
    pub fn phrases(&mut self, ui: &mut Ui) {
        section(ui, "短语内容");
        let o = &mut self.repo.draft.options;
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add_space(8.);
            let width = ((ui.available_width() - 12. * 6.) / 13.).floor();
            for start in *b"an" {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.;
                    for k in start..start + 13 {
                        let c = k as char;
                        let active = c == self.quick;
                        let bg = if active {
                            accent()
                        } else if o.quick.contains_key(&c) {
                            soft()
                        } else {
                            paper()
                        };
                        let btn = Button::new(
                            RichText::new(c.to_string()).monospace().color(if active {
                                on_accent()
                            } else {
                                accent()
                            }),
                        )
                        .fill(bg)
                        .min_size(vec2(width, 30.));
                        if ui.add(btn).clicked() {
                            self.quick = c
                        }
                    }
                });
            }
            ui.add_space(8.);
            let trigger = if o.quick_key == 0 {
                "已禁用".to_string()
            } else {
                format!("{}{}", o.quick_key as u8 as char, self.quick)
            };
            ui.label(title(format!("按键   {trigger}"), 15.));
            let mut value = o
                .quick
                .get(&self.quick)
                .map(|s| s.replace("\r\n", "\n"))
                .unwrap_or_default();
            if ui
                .add(
                    TextEdit::multiline(&mut value)
                        .id_salt(("quick", self.quick))
                        .desired_rows(5)
                        .desired_width(f32::INFINITY)
                        .char_limit(512)
                        .margin(Margin::same(10))
                        .hint_text("输入文字，可换行或粘贴制表符。不会执行脚本。"),
                )
                .changed()
            {
                if value.is_empty() {
                    o.quick.remove(&self.quick);
                } else {
                    o.quick.insert(self.quick, value.replace('\n', "\r\n"));
                }
            }
            ui.horizontal(|ui| {
                ui.label(note(format!(
                    "已使用 {} / 26 个按键。每条转义后最多 512 个 UTF-16 单元。",
                    o.quick.len()
                )));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.link("清空这条短语").clicked() {
                        o.quick.remove(&self.quick);
                    }
                });
            });
            ui.add_space(7.);
        });
    }
    fn use_options(&mut self, o: Options) {
        self.repo.draft.use_options(o);
        self.expert = None;
        self.inform("已载入草稿，保存设置后生效。")
    }
    fn export_config(&mut self, full: bool) -> Outcome<()> {
        let text = if full {
            self.repo.backup()?
        } else {
            self.repo.draft.options.validate()?;
            self.repo.draft.options.serialize(false)
        };
        let Some(path) = platform::pick(if full { Kind::Archive } else { Kind::Scheme }, true)?
        else {
            return Ok(());
        };
        self.repo.export(&path, &text)?;
        self.inform(if full {
            "完整备份已创建。请妥善保管明文文件。"
        } else {
            "设置方案已导出。"
        });
        Ok(())
    }
    fn import_config(&mut self, full: bool) -> Outcome<()> {
        if full {
            let Some(bytes) = read(Kind::Archive, 4 * 1024 * 1024)? else {
                return Ok(());
            };
            let data = Data::unpack(&bytes)?;
            let prompt = format!(
                "备份含 {} 条个人词条、{} 条快捷短语和 {} 项调序记录。\n\n恢复会立即替换已保存的设置、词库和学习记录，并丢弃当前草稿。确认恢复？",
                data.options.user.len(),
                data.options.quick.len(),
                data.learning.iter().map(Vec::len).sum::<usize>()
            );
            if platform::confirm(&prompt) {
                self.repo.restore(data)?;
                self.words = Editor::default();
                self.reset_trial();
                self.inform("已恢复设置、个人词库和两套学习记录。")
            }
        } else {
            let Some(bytes) = read(Kind::Scheme, PROFILE_LIMIT)? else {
                return Ok(());
            };
            let text = std::str::from_utf8(&bytes).map_err(|_| "方案应使用 UTF-8 编码。")?;
            self.use_options(config::scheme(text)?);
        }
        Ok(())
    }
    pub fn schemes(&mut self, ui: &mut Ui) {
        if let Some(text) = &mut self.expert {
            section(ui, "专家设置");
            ui.label(note(
                "保留文件头。每行一个 @名称=值，开关用 1 或 0。只编辑选项，不含个人词条。",
            ));
            ScrollArea::both()
                .id_salt("raw")
                .max_height(390.)
                .show(ui, |ui| {
                    ui.add(
                        TextEdit::multiline(text)
                            .code_editor()
                            .desired_width(ui.available_width())
                            .desired_rows(16)
                            .margin(Margin::same(10)),
                    );
                });
            ui.horizontal(|ui| {
                if ui.add(action("校验并应用")).clicked() {
                    match config::scheme(self.expert.as_deref().unwrap_or("")) {
                        Ok(o) => self.use_options(o),
                        Err(e) => self.warn(e),
                    }
                }
                if ui.button("取消").clicked() {
                    self.expert = None;
                }
            });
            return;
        }
        section(ui, "预设方案");
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            if run_row(
                ui,
                "五笔新手",
                "混输，开启编码补全和词组提示，手动确认上屏。",
                "载入新手方案",
            ) {
                self.use_options(config::preset(false))
            }
            hairline(ui);
            if run_row(
                ui,
                "五笔高手",
                "纯五笔，四码唯一自动上屏，右 Shift 切换中英文。",
                "载入高手方案",
            ) {
                self.use_options(config::preset(true))
            }
            hairline(ui);
            if run_row(
                ui,
                "恢复默认",
                "重置设置和快捷短语草稿。保留个人词条和学习记录。",
                "恢复默认",
            ) {
                self.use_options(Options::default())
            }
        });
        section(ui, "编辑与迁移");
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            if run_row(
                ui,
                "专家设置",
                "直接编辑配置文本，校验通过后放入草稿。",
                "打开编辑器",
            ) {
                self.expert = Some(self.repo.draft.options.serialize(false))
            }
            hairline(ui);
            if run_row(
                ui,
                "导出当前草稿",
                "包含所有选项、标点和快捷短语，不含个人词库。",
                "导出方案",
            ) && let Err(e) = self.export_config(false)
            {
                self.warn(e)
            }
            hairline(ui);
            if run_row(
                ui,
                "载入设置方案",
                "读取 .mdpref 文件。保存设置后生效。",
                "导入方案",
            ) && let Err(e) = self.import_config(false)
            {
                self.warn(e)
            }
            hairline(ui);
            if run_row(
                ui,
                "完整备份",
                "明文保存已生效的设置、个人词条和两套调序记录。",
                "创建备份",
            ) && let Err(e) = self.export_config(true)
            {
                self.warn(e)
            }
            hairline(ui);
            if run_row(
                ui,
                "从备份恢复",
                "支持墨点五笔 1.x 和 2.x 的 .mdwb 备份。确认后立即恢复。",
                "恢复备份",
            ) && let Err(e) = self.import_config(true)
            {
                self.warn(e)
            }
        });
        section(ui, "本机设置");
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            if run_row(
                ui,
                "重新载入",
                &self.repo.root.to_string_lossy(),
                "重新载入",
            ) {
                self.reload()
            }
        });
    }
    #[cfg(windows)]
    pub fn change_setup(&mut self, remove: bool) {
        match setup::change(remove) {
            Ok(true) => {
                self.system = setup::status();
                self.inform(if remove {
                    "系统组件已卸载，个人设置和词库已保留。"
                } else {
                    "安装成功。用 Win + 空格切到其他输入法，再切回墨点五笔。"
                });
            }
            Ok(false) => {}
            Err(e) => {
                self.system = setup::status();
                self.warn(e)
            }
        }
    }
    pub fn help(&mut self, ui: &mut Ui) {
        if let Some(text) = &self.license {
            ui.horizontal(|ui| {
                ui.label(title("开源许可与数据来源", 16.));
                if ui.button("返回").clicked() {
                    ui.data_mut(|m| m.insert_temp(Id::new("leave-notice"), true))
                }
            });
            let lines: Vec<_> = text.lines().collect();
            ScrollArea::both()
                .id_salt("notice")
                .max_height(450.)
                .show_rows(ui, 19., lines.len(), |ui, r| {
                    for &line in &lines[r] {
                        ui.add(Label::new(RichText::new(line).monospace()).extend());
                    }
                });
            if ui
                .data_mut(|m| m.remove_temp::<bool>(Id::new("leave-notice")))
                .unwrap_or(false)
            {
                self.license = None;
            }
            return;
        }
        section(ui, "系统组件");
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            #[cfg(target_os = "macos")]
            let state = match self.system {
                Status::Installed => "macOS 输入源已启用",
                Status::Disabled => "已安装，请在系统设置的键盘页面添加墨点五笔",
                Status::New => "尚未注册输入源",
            };
            #[cfg(windows)]
            let state = match self.system {
                Status::New => "未安装".into(),
                Status::Upgrade(v) => format!("已安装 {v}，可升级"),
                Status::Installed => format!("已安装 {VERSION}，64 位和 32 位注册正常"),
                Status::Incomplete => "注册不完整，请尝试修复".into(),
                Status::Conflict => "安装路径或版本不匹配".into(),
            };
            ui.add_space(5.);
            ui.label(title(format!("墨点五笔   {VERSION}"), 16.));
            ui.label(note(state));
            ui.horizontal_wrapped(|ui| {
                #[cfg(target_os = "macos")]
                {
                    if ui.button("键盘设置").clicked() {
                        platform::keyboard();
                    }
                    if ui.button("打开设置目录").clicked()
                        && let Err(e) = platform::reveal(&self.repo.root)
                    {
                        self.warn(e);
                    }
                    if ui.button("刷新状态").clicked() {
                        self.system = setup::status();
                    }
                }
                #[cfg(windows)]
                if setup::PACKAGED {
                    let installed = matches!(self.system, Status::Installed | Status::Incomplete);
                    let label = if installed {
                        "修复安装"
                    } else if self.system == Status::New {
                        "安装输入法"
                    } else {
                        "升级输入法"
                    };
                    if ui
                        .add_enabled(self.system != Status::Conflict, action(label))
                        .clicked()
                    {
                        self.change_setup(false)
                    }
                    if installed && ui.button("为我启用").clicked() {
                        match platform::enable(false) {
                            Ok(()) => self.inform("已启用。按 Win + 空格选择墨点五笔。"),
                            Err(e) => self.warn(e),
                        }
                    }
                    if installed && ui.button("卸载").clicked() {
                        self.change_setup(true)
                    }
                }
                if ui.button("许可说明").clicked() {
                    match setup::notices() {
                        Ok(text) => self.license = Some(text),
                        Err(e) => self.warn(e),
                    }
                }
            });
            ui.add_space(6.);
        });
        #[cfg(target_os="macos")]
        ui.label(note("卸载时先切换到 ABC，在系统设置 → 键盘 → 输入法 → 编辑中移除墨点五笔，再将 ~/Library/Input Methods/ModianWubi.app 移到废纸篓。"));
        section(ui, "当前快捷键");
        let o = &self.repo.draft.options;
        let temp = if o.temp_key == 0 {
            "已关闭".to_owned()
        } else {
            (o.temp_key as u8 as char).to_string()
        };
        let rows = [
            (
                if cfg!(windows) {
                    "Win + 空格"
                } else {
                    "菜单栏输入法"
                }
                .to_string(),
                "升级后切到其他输入法，再切回墨点五笔即可使用新版。",
            ),
            (
                chord(o.key_settings),
                if cfg!(windows) {
                    "右击任务栏「中 / A」进入设置。若显示菜单，选择「输入法设置」。"
                } else {
                    "从菜单栏选择「输入法设置」，也可右击候选窗打开。"
                },
            ),
            (
                if o.shift_switch {
                    "Shift"
                } else {
                    if cfg!(windows) {
                        "左键中 / A"
                    } else {
                        "菜单栏输入法"
                    }
                }
                .into(),
                "切换中英文。按住 Shift 输入其他按键时不会切换。",
            ),
            (temp.clone(), "中文时按引导键，再输入英文，回车确认后返回。"),
            (
                if o.temp_chinese {
                    temp
                } else {
                    "已关闭".into()
                },
                "英文时输入一个中文词，确认后自动返回英文。",
            ),
            (chord(o.key_width), "切换全角和半角字符。"),
            (
                chord(o.key_punctuation),
                "切换中英文标点。中文标点默认把 / 和 \\ 转为顿号。",
            ),
            (chord(o.key_symbols), "循环打开符号表，按 Esc 退出。"),
            (chord(o.key_dictionary), "打开个人词库。"),
            (
                chord(o.key_lookup),
                "反查当前会话内刚输入的汉字，不读取剪贴板。",
            ),
            (chord(o.key_add), "在线造词，至少需要两个字。"),
            ("Esc".into(), "取消当前编码和仍在等待的输入。"),
        ];
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            for (i, (k, text)) in rows.iter().enumerate() {
                if i != 0 {
                    hairline(ui)
                }
                ui.horizontal(|ui| {
                    ui.add_sized([158., 32.], Label::new(RichText::new(k).color(accent())));
                    ui.add(Label::new(normal(*text)).wrap());
                });
            }
        });
        ui.add_space(8.);
        ui.label(note(
            "输入、候选和学习均在本机处理。卸载系统组件后个人词库仍保留。",
        ));
        if ui.link("查看方案与备份").clicked() {
            self.go(Page::Schemes)
        }
    }
}
