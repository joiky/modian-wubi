# 墨点五笔 · Modian Wubi

墨点五笔是一款离线中文输入法。默认使用极点 86 和五笔拼音混输，也可以使用五笔 98、纯五笔或纯拼音。输入、查词和个人词库管理都在本机完成。

**2.0.7** 支持 Windows 11 x64 上的 64 位和 32 位桌面应用，另提供 [macOS 原生输入法](docs/platforms.md#macos-原生输入法)。两端共用设置中心、13 套明暗皮肤、候选窗布局和输入核心。Linux 和 Windows ARM64 暂无安装包。

[设置与操作](docs/settings.md) · [皮肤预览](docs/settings.md#皮肤与外观) · [性能对比](docs/performance.md) · [架构与数据来源](docs/design.md) · [本机验证](docs/validation.md) · [开源许可](LICENSE)

## macOS 安装和设置

在仓库根目录运行 `bash tools/macos.sh install`。如果系统询问是否允许 `register` 启用「墨点五笔」，确认来源后点「允许」。`register` 是本项目编译的输入法注册工具。[安装说明](docs/platforms.md#macos-原生输入法)列出了构建环境、升级备份和菜单排查步骤。

1. 点击屏幕右上角当前的输入法图标（如「A」或「五」），选择「墨点五笔」。选中时图标变成中心带圆点的墨圈。再次点墨圈，选择「输入法设置…」。也可以在文本框按 Control + Shift + P。
2. 在「常用设置」选择输入模式、码表和候选排列。点「皮肤与外观」预览图案，点「输入试打」测试草稿。按 Command + S 保存。
3. 默认横排。输入 `wqvb` 并按空格，然后输入 `khl`。按三次退格应逐个删掉 `l`、`h`、`k`，正文「你好」保持原样。

![设置中心与横向候选预览](docs/macos-main.png)

## Windows 11 试打和安装

1. 按下方步骤生成 `dist\ModianWubi.exe`。直接运行，选择右上角「输入试打」。输入 `wqvb` 按空格，再输入 `khlg` 按空格，正文应为「你好中国」。点击示例也能试用。
2. 要在其他程序使用，点击「安装输入法」或「升级输入法」。核对安装包来源后确认 Windows 管理员提示。自行编译的程序未签名。
3. 在可编辑的窗口里按 Win + 空格，选择「墨点五笔」。升级后，在原窗口用 Win + 空格切到英语或另一个输入法，再切回墨点。轻按 Shift 只切换墨点内部的中英文。
4. **右击任务栏的「中 / A」模式图标**。如果弹出菜单，点第一项「输入法设置」。菜单也提供「皮肤与外观」和「候选窗设置」。旁边的「五」是 Windows 管理的品牌图标。也可以右击候选窗、按 Ctrl + Shift + F12，或从开始菜单打开「墨点五笔」。

![使用极点 86 输入你好中国](docs/preview.png)

## 常用按键

| 目标 | 默认操作 |
| --- | --- |
| 持续切换中英文 | 单独轻按一次 Shift 进入英文，再按一次切回中文。默认语言可在「常用设置 → 中英文切换 → 打开输入法时」选择 |
| 临时输入英文 | 中文状态输入 `;hello` 并按回车。默认只在单词之间和中英文之间补一个半角空格，句首句末不加。可在「常用设置 → 中英文切换 → 英文单词前后加空格」关闭 |
| 临时输入中文 | 英文状态按 `;`，输入 `wqvb` 并选词，随后自动回到英文 |
| 切换全角和半角 | Shift + 空格 |
| 切换中英文标点 | Ctrl + 句点 |
| 输入版本号和小数 | 在「标点与数字」中保留默认的 `.,`，可直接输入 `3.8.8` 和 `12,345.67` |
| 输出顿号 | 中文标点下按 `/` 或 `\`，可在「标点与数字」逐键更改 |
| 选择第二候选 | `wqvb2` 得到「您好」，`khlg;` 得到「跨国」 |
| 临时拼音 | 单按反引号（<kbd>&#96;</kbd>，数字 1 左边，不按 Shift），再打 `ni` 选「你」，选完回到原方案 |
| 拼音反查 | `zni` 查看「你」及当前五笔方案的编码 |
| 人民币大写 | `;12.03;` 得到「壹拾贰元零叁分」 |
| 在线造词和查询 | Ctrl + 等号造词，Ctrl + 斜杠查最近输入的编码 |
| 修正编码 | 按退格逐个删除字母，删空后关闭候选 |
| 取消 | Esc 关闭候选并取消本次未确认输入 |

### 皮肤和候选窗

打开「皮肤与外观」可以试选 13 套原创皮肤。用方向键预览竹影、梅花笺、千里江山、云锦等风格，按 Ctrl + S（Mac 上为 Command + S）保存。每套都有明暗两版，设置页、候选框和浮动状态栏使用同一套配色。可选跟随系统，也可指定浅色或深色。

![13 套皮肤和实时预览](docs/skins.png)

默认横排，每页 5 个，启用紧凑布局。Windows 使用 14 px，Mac 使用 14 点，跟随系统缩放。

![Mac 横向翻页、较大字号拼音与纵向五笔](docs/macos-layouts.png)

[查看 Mac 上的 13 套明暗候选窗](docs/macos-skins.png)。下方为 Windows 96 DPI 下的 `khlg` 排列示例。

| 横向排列 | 纵向排列 |
| --- | --- |
| ![横排的中国、跨国、跑车](docs/candidate.png) | ![纵排时每个词依然横排](docs/vertical.png) |

打开「候选窗」里的「纵向排列」，每行显示一个候选。序号和文字保持同一行，词内始终从左往右读。

候选字号、排列、字体、跟随位置都可以在「候选窗」调整。[查看全部明暗候选样式](docs/candidates.png)。宿主应用推迟授予写入权限时，服务按顺序处理短时间内输入的按键，按 Esc 或切换焦点可使未完成的请求失效。[编辑会话和恢复机制](docs/design.md#延迟编辑与恢复)说明了限制。

## 在 Windows 从源码构建

需要 Windows 11 x64、PowerShell 7、Rust 稳定版 MSVC 工具链（最低 1.89）、Visual Studio C++ 桌面生成工具和 Windows 11 SDK。C++ 工具链提供系统链接器、资源编译器和独立 ABI 测试宿主。产品中没有 C++ 或 C# 输入引擎。

```powershell
git clone https://github.com/joiky/modian-wubi.git
Set-Location modian-wubi
rustup target add i686-pc-windows-msvc
.\tools\Build.ps1
Get-FileHash -Algorithm SHA256 .\dist\ModianWubi.exe
```

首次构建需要 Cargo 获取锁定的依赖，码表已随源码提供。依赖缓存完整后可运行 `.\tools\Build.ps1 -Offline`。脚本在本地构建两套 DLL，运行核心、TSF 和设置测试，收集许可文本并生成单文件安装程序与 `SHA256SUMS.txt`。构建不会自动启用输入法。

要一并打包可执行文件、许可文本、源码和对应提交号，在干净的 Git 工作区运行 `.\tools\Bundle.ps1`。已有刚刚验证过的同版本构建时可加 `-UseCurrentBuild`，产物为 `dist\ModianWubi-2.0.7-full.zip`。

只运行跨平台输入核心时，在仓库根目录执行以下命令。

```console
cargo test --locked --release -p modian-core
cargo run --locked --release -p modian-core --example replay -- "wqvb khlg "
```

| 目录 | 用途 |
| --- | --- |
| [crates/core](crates/core) | 五笔和拼音索引、输入状态机、选词、造词、设置和学习记录 |
| [crates/profile](crates/profile) | 两端共用的个人设置、学习记录和文件锁 |
| [crates/macos](crates/macos) | InputMethodKit、菜单、候选绘制及系统服务 |
| [crates/windows](crates/windows) | 按键、系统时间、简繁转换及用户文件 |
| [crates/tsf](crates/tsf) | TSF 文本服务、组合输入、模式图标、候选窗与辅助功能 |
| [crates/studio](crates/studio) | 设置、独立试打、词库编辑、备份和安装 |
| [tests/windows](tests/windows) | 通过 Windows SDK 接口测试两种架构的独立宿主 |
| [tools](tools) | 本地构建、测试和分发工具 |

## 个人数据和卸载

- 设置、快捷短语、个人词库及学习记录的 Windows 目录是 `%LOCALAPPDATA%\ModianWubi`，Mac 目录是 `~/Library/Application Support/ModianWubi/`。个人数据和备份为明文，请勿提交到公开仓库。
- 默认关闭自动调频、自动造词和联想。词条和短语按文本插入，不执行指令。应用容器中可能仅能使用内置默认配置。
- 可在「方案与备份」创建完整备份。[Mac 卸载说明](docs/platforms.md#卸载)。Windows 卸载前切换到其他输入法，再使用「使用与维护」或 Windows「已安装的应用」中的卸载入口。个人设置和词库将保留。
- 本项目根据公开的极点五笔使用方法独立实现，与原软件无隶属关系。旧版专用的二进制词库、皮肤、插件和命令宏不直接兼容。个人词条可从原程序导出文本后导入。

## 许可与致谢

原创代码采用 [MIT 许可](LICENSE)。感谢 [KyleBing 的极点 86 方案](https://github.com/KyleBing/rime-wubi86-jidian)、[98 五笔码表](https://github.com/yanhuacuo/98wubi-tables)及 [Rime 简化字拼音](https://github.com/rime/rime-pinyin-simp)。各数据文件保留原有许可和作者声明，详见[数据声明](data/NOTICE.txt)。安装程序在「使用与维护」中提供第三方许可文本。
