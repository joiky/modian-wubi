# 跨平台接入计划

第一阶段以 Windows 11 x64 上的 64 位和 32 位应用为目标。macOS 提供实验性输入法，Linux 暂未提供可安装版本。

## 输入核心与系统分工

共用层使用 Rust UTF-8 字符串。输入事件通过 `Key` 枚举传递。字母、候选序号、翻页、撤销、临时切换、置顶和选词进入同一状态机。每个输入上下文有自己的 `Engine`。禁止跨窗口复用正在编辑的编码。

- `Engine::feed` 返回 `None` 时平台把原键交回应用。返回空字符串表示消费此键并刷新候选。非空字符串表示需要提交的正文。一次调用可同时提交上一词并开始下一词。
- 宿主先在副本上计算结果，完成系统写入后再接受新状态和持久化学习记录。异步写入获得许可时再次核对上下文。取消、失焦、只读或密码框会使旧请求失效。
- `inline_text` 属于临时组合区。撤销前只清理能确认由本输入法写入且内容未被修改的范围。正文选区应保留到用户确认。
- `page_items`、`selected` 和 `description` 提供候选界面数据。光标仅移动时只改位置。平台负责缩放、系统主题、朗读、边界避让和操作系统的候选接管。
- `panel_code` 和 `candidate_hint` 统一编码、补码和反查提示。`appearance` 提供稳定的皮肤编号、浅色和深色配色、选中样式及状态栏文本。平台负责自绘、系统高对比度和主题变化，不依赖 Win32 颜色格式。
- `Services` 注入本地时间与繁体转换。系统按键、输入法菜单、快捷键修饰符和个人文件目录由宿主解释。核心不读取磁盘、网络、剪贴板或全局键盘。
- `profile.tsv` 使用 UTF-8，设置名及个人词条格式与 1.x 兼容。学习文件按 86、98 分离。跨系统迁移时保留设置名，平台相关的快捷键需重映射，不能直接套用 Win32 虚拟键值。

## Windows 11

用 TSF 的 COM 文本服务处理按键、编辑会话和组合范围。64 位、32 位 DLL 分别注册。设置独立运行，输入服务不加载设置界面。重点覆盖同步拒绝、延迟许可、Esc 取消、跨应用焦点、光标布局变化、任务栏入口、全半角和斜杠标点。

## macOS 原生输入法

在 Mac 上安装 Xcode 命令行工具和 Rust 稳定版（至少 1.89），在仓库根目录运行：

```sh
cargo test --locked --release -p modian-core -p modian-macos
./tools/macos.sh install
```

脚本为当前架构构建并在本机临时签名，生成 `dist/ModianWubi-macOS.zip`。不带 install 时只构建。安装位置为 `~/Library/Input Methods/ModianWubi.app`，已有同名应用时停止。未使用 Developer ID 签名或公证。

安装后按系统提示确认添加。打开「系统设置 → 键盘 → 文字输入 → 输入法 → 编辑」，检查列表中是否有「墨点五笔」。若缺失，点击「添加」，搜索「墨点五笔」并添加。若仍找不到，请注销并重新登录后再检查。

在菜单栏输入法菜单选择「墨点五笔」。在空白文本框输入 `wqvb`、空格、`khlg`、空格，正文应为「你好中国」。数字键选词，方向键移动，Page Up / Page Down 翻页，Esc 取消。默认极点 86 混输，也可以在输入法菜单选择五笔 98 混输或拼音。使用系统输入源切换英文。

`crates/macos` 通过 InputMethodKit 对接 Rust 核心。每个控制器持有独立会话，客户端写入后确认新状态。预编辑使用 NSString 的 UTF-16 长度。候选窗只支持键盘选词。此版本未移植 Windows 设置中心、皮肤管理、个人词库持久化或单按 Shift 切换。已在 Intel Mac 的原生文本框验证默认方案，Apple 芯片及其他客户端仍需验证。

卸载时先切换到 ABC，在上述输入法列表中选中墨点五笔并点击「移除」。在访达按 Command + Shift + G，输入 `~/Library/Input Methods/`，将 ModianWubi.app 移到废纸篓，注销并重新登录。

## Linux 后续工作

先接入 Fcitx 5，按输入上下文实现 preedit、commit、候选列表、页码和自定义标点。另行保留 IBus 适配入口。在 Wayland 和 X11 下分别验证 GTK、Qt、浏览器的光标位置、候选选择和焦点切换。文件位置采用 XDG 约定。

## 各平台共同验收

每个平台先运行相同的核心测试。再通过系统输入框验证 `wqvb `、`khlg2`、`zni`、临时输入、连续四码、错码退格、连续翻页和补码。对比相同配置下每一步的候选内容、编码提示、选择位置与提交结果。安全输入框不展示候选、不学习，不将输入内容写入测试日志。跨平台验收须在对应系统执行，构建成功只能说明能生成产物。

[Windows TSF](https://learn.microsoft.com/en-us/windows/win32/tsf/about-text-services-framework) · [InputMethodKit](https://developer.apple.com/documentation/inputmethodkit) · [Fcitx 5](https://fcitx-im.org/wiki/Develop_an_simple_input_method)
