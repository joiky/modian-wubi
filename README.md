# 墨点五笔 · Modian Wubi

墨点五笔是为 Windows 11 开发的开源中文输入法，默认使用极点 86 码表，支持五笔 98、五笔拼音混输和纯拼音。输入核心、Windows 文本服务、候选窗、设置和安装程序使用 Rust 编写。输入和词库查询都在本机完成。

**2.0.6** 面向 Windows 11 x64，同时支持 64 位和 32 位桌面应用。macOS 与 Linux 的接口设计和验证计划见[跨平台计划](docs/platforms.md)。macOS 已提供[实验性原生输入法](docs/platforms.md#macos-原生输入法)，可从源码构建。Linux 和 Windows ARM64 暂无安装包。

[设置与操作](docs/settings.md) · [皮肤预览](docs/settings.md#皮肤与外观) · [性能对比](docs/performance.md) · [架构与数据来源](docs/design.md) · [本机验证](docs/validation.md) · [开源许可](LICENSE)

## 先试打，再安装

1. 按下方步骤生成 `dist\ModianWubi.exe`。直接运行，选择右上角「输入试打」。输入 `wqvb` 按空格，再输入 `khlg` 按空格，正文应为「你好中国」。点击示例也能试用。
2. 要在其他程序使用，点击「安装输入法」或「升级输入法」。核对安装包来源后确认 Windows 管理员提示。自行编译的程序未签名。
3. 在可编辑的窗口里按 Win + 空格，选择「墨点五笔」。升级后，在原窗口用 Win + 空格切到英语或另一个输入法，再切回墨点。轻按 Shift 只切换墨点内部的中英文。
4. **右击任务栏的「中 / A」模式图标**。如果弹出菜单，点第一项「输入法设置」。旁边的「五」是 Windows 管理的品牌图标。也可以右击候选窗、按 Ctrl + Shift + F12，或从开始菜单打开「墨点五笔」。

![使用极点 86 输入你好中国](docs/preview.png)

## 常用按键

| 目标 | 默认操作 |
| --- | --- |
| 持续切换中英文 | 轻按 Shift，或左击任务栏「中 / A」 |
| 临时输入英文 | 中文状态按 `;`，再输入 `abc/xyz`，回车后回到中文 |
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
| 取消 | Esc 关闭候选并取消本次未确认输入 |

### 皮肤和候选窗

打开「皮肤与外观」可以试选 13 套原创皮肤。用方向键预览竹影、梅花笺、千里江山、云锦等风格，按 Ctrl + S 保存。每套都有明暗两版，设置页、候选框和浮动状态栏使用同一套配色。可选跟随 Windows，也可指定浅色或深色。

![13 套皮肤和实时预览](docs/skins.png)

默认使用 14 px 紧凑布局，跟随系统缩放。下图由 Windows 原生候选窗绘制代码在 96 DPI 下生成，输入编码为 `khlg`。

| 横向排列 | 纵向排列 |
| --- | --- |
| ![横排的中国、跨国、跑车](docs/candidate.png) | ![纵排时每个词依然横排](docs/vertical.png) |

打开「候选窗」里的「纵向排列」，每行显示一个候选。序号和文字保持同一行，词内始终从左往右读。

候选字号、排列、字体、跟随位置都可以在「候选窗」调整。[查看全部明暗候选样式](docs/candidates.png)。宿主应用推迟授予写入权限时，服务按顺序处理短时间内输入的按键，按 Esc 或切换焦点可使未完成的请求失效。[编辑会话和恢复机制](docs/design.md#延迟编辑与恢复)说明了限制。

## 从源码构建

需要 Windows 11 x64、PowerShell 7、Rust 稳定版 MSVC 工具链（最低 1.89）、Visual Studio C++ 桌面生成工具和 Windows 11 SDK。C++ 工具链提供系统链接器、资源编译器和独立 ABI 测试宿主。产品中没有 C++ 或 C# 输入引擎。

```powershell
git clone https://github.com/joiky/modian-wubi.git
Set-Location modian-wubi
rustup target add i686-pc-windows-msvc
.\tools\Build.ps1
Get-FileHash -Algorithm SHA256 .\dist\ModianWubi.exe
```

首次构建需要 Cargo 获取锁定的依赖，码表已随源码提供。依赖缓存完整后可运行 `.\tools\Build.ps1 -Offline`。脚本在本地构建两套 DLL，运行核心、TSF 和设置测试，收集许可文本并生成单文件安装程序与 `SHA256SUMS.txt`。构建不会自动启用输入法。

要一并打包可执行文件、许可文本、源码和对应提交号，在干净的 Git 工作区运行 `.\tools\Bundle.ps1`。已有刚刚验证过的同版本构建时可加 `-UseCurrentBuild`，产物为 `dist\ModianWubi-2.0.6-full.zip`。

只运行跨平台输入核心时，在仓库根目录执行以下命令。

```console
cargo test --locked --release -p modian-core
cargo run --locked --release -p modian-core --example replay -- "wqvb khlg "
```

| 目录 | 用途 |
| --- | --- |
| [crates/core](crates/core) | 五笔和拼音索引、输入状态机、选词、造词、设置和学习记录 |
| [crates/windows](crates/windows) | 按键、系统时间、简繁转换及用户文件 |
| [crates/tsf](crates/tsf) | TSF 文本服务、组合输入、模式图标、候选窗与辅助功能 |
| [crates/studio](crates/studio) | 设置、独立试打、词库编辑、备份和安装 |
| [tests/windows](tests/windows) | 通过 Windows SDK 接口测试两种架构的独立宿主 |
| [tools](tools) | 本地构建、测试和分发工具 |

## 个人数据和卸载

- 设置、快捷短语、个人词库及学习记录保存在 `%LOCALAPPDATA%\ModianWubi`。个人数据和备份为明文，请勿提交到公开仓库。
- 默认关闭自动调频、自动造词和联想。词条和短语按文本插入，不执行指令。应用容器中可能仅能使用内置默认配置。
- 可在「方案与备份」创建完整备份。卸载前切换到其他输入法，再使用「使用与维护」或 Windows「已安装的应用」中的卸载入口。个人设置和词库将保留。
- 本项目根据公开的极点五笔使用方法独立实现，与原软件无隶属关系。旧版专用的二进制词库、皮肤、插件和命令宏不直接兼容。个人词条可从原程序导出文本后导入。

## 许可与致谢

原创代码采用 [MIT 许可](LICENSE)。感谢 [KyleBing 的极点 86 方案](https://github.com/KyleBing/rime-wubi86-jidian)、[98 五笔码表](https://github.com/yanhuacuo/98wubi-tables)及 [Rime 简化字拼音](https://github.com/rime/rime-pinyin-simp)。各数据文件保留原有许可和作者声明，详见[数据声明](data/NOTICE.txt)。安装程序在「使用与维护」中提供第三方许可文本。
