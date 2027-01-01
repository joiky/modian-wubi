# 输入方案与平台接入

## 需求和取舍

本项目的目标是让习惯极点五笔的用户在 Windows 11 和 macOS 上直接使用五笔、辅助拼音和反查。[极点五笔资料](https://zh.wikipedia.org/wiki/极点五笔)介绍了 86 / 98 编码、五笔拼音和自定义词组等功能。社区的[极点 86 极爽版方案](https://github.com/KyleBing/rime-wubi86-jidian/blob/master/wubi86_jidian.schema.yaml)提供了适合离线使用的 86 码表和四码、Z 键等操作参考。

2.0.7 默认使用极点 86，可在设置里切换 [五笔 98 单义含词表](https://github.com/yanhuacuo/98wubi-tables)。导入来源、版本和转换说明保存在 [NOTICE](../data/NOTICE.txt)。86 和拼音数据来自 [KyleBing/rime-wubi86-jidian](https://github.com/KyleBing/rime-wubi86-jidian) 的两份文本文件。拼音词库还保留了 [Rime 简化字拼音](https://github.com/rime/rime-pinyin-simp) 与 Android 拼音数据的许可和作者说明。安装包内附原始许可证。没有打包原版软件、插件、图标或闭源二进制词库，也没有要求先安装 Rime。

- 构建工具检查原始文件的 SHA-256 后提取制表符字段。86 表编译为 89,256 条唯一编码与文本对，98 表为 112,584 条，拼音表为 100,695 条。86 表有一条超出四键范围的 `ttfhh` 被跳过。详情见 [data/NOTICE.txt](../data/NOTICE.txt)。
- 同码按上游权重降序，同权重保留原有顺序。手工指定的词条优先。短码补全排在精确命中之后。四键唯一五笔精确命中可自动提交，重码待选。纯五笔可不显示拼音候选，临时反查仍然可用。
- 使用有序行表、共享字串池和按文本排序的反查索引。在构建时预计算短前缀补全列表，按首字缩小反查范围，通过编码前缀索引定位学习记录。详见[性能对比](performance.md)。无需在各应用启动时完整解析 YAML。静态索引作为 DLL 的只读资源，进程间可以共享映像页。
- 中文输出保留 Unicode，繁体选项调用 Windows 简繁映射或 macOS 的 Hans-Hant 转换，无法保证所有人名或语境转换准确。拼音按规范化整词查询，未实现语义断句。老版二进制词库、原版外挂和原版全部命令不在本构建范围内。

## 跨平台设置和候选窗

- `crates/studio` 的 14 个页面、搜索、皮肤图案、个人词库、方案与备份、试打和草稿逻辑由 Windows 和 Mac 共用。系统对话框、字体和安装状态由各自的适配层提供。设置程序独立运行，首次打开试打页时才创建试打引擎。
- `modian_core::panel` 收到实际的字宽、行高和可用区域，在定长数组里计算页头、候选、序号、提示和翻页键的位置。原生窗口和设置里的试打面板使用同一布局。默认横排，空间受限时优先保留短词的完整宽度。序号、候选和提示用同一行高，布局不拆开一个候选。
- `modian_core::Command` 解释组合键、Shift 单击、选重、模式和提示音。系统适配层把按键翻译成逻辑键值。Mac 优先按物理键区分退格与向前删除，兼容传入 0x08、0x7f 或空字符的客户端。编码清空时明确写入空标记文字，避免正文被删除或残留最后一个字母。
- `crates/profile` 共用文件格式、读写限额、变动检测和学习记录合并逻辑。文件锁和原子替换按平台实现。Mac 的输入会话共享只读模板和有界词典缓存，输入中的文字、选中项和临时状态各自独立。学习记录由后台线程写入，输入线程不等磁盘锁。未结束的组合在下一次编码开始前才会刷新设置或词序。
- Mac 的 `IMKInputController` 使用原生非激活窗口。它按需启动内嵌设置程序，已打开时通过页面编号切换到目标页。AppKit 文字使用 Core Text 测量和绘制。鼠标悬停只使新旧区域失效，辅助功能按需创建候选和按钮。已经换页的按钮不能提交新页面的词。

## 文本服务

微软的[自定义输入法要求](https://learn.microsoft.com/zh-cn/windows/apps/develop/input/input-method-editor-requirements)规定了 TSF、系统托盘、候选窗口归属与缩放、受限应用和输入法注册。工程用 Rust 实现进程内 COM 文本服务，使用 `windows` 和 `windows-sys` 绑定，静态链接 C 运行时。按[微软的 64 位平台说明](https://learn.microsoft.com/en-us/windows/win32/tsf/64-bit-platform-considerations)使用相同 CLSID 和语言配置标识分别注册 64 位和 32 位组件，显示为一个简体中文输入法。

| 部分 | 实现 |
| --- | --- |
| 按键 | ITfTextInputProcessorEx、ITfKeyEventSink、开关和转换模式 compartment、系统模式按钮 |
| 编辑 | 在 ITfContext::RequestEditSession 取得的写锁中操作。无法获取同步锁时延迟处理，切换上下文使未完成事件失效 |
| 组合输入 | 空选区优先使用 ITfContextComposition。拒绝行内组合时继续在浮窗中选词。原有选区在确认前保持原状 |
| 候选 | ITfCandidateListUIElementBehavior 向可接管候选的宿主提供选择、提交和取消接口。自绘窗使用应用作为所属窗口，不抢焦点 |
| 定位 | ITfContextView::GetTextExt 优先，回退到当前线程插入点或输入区域，按显示器工作区、触摸键盘位置和目标窗口 DPI 调整 |
| 辅助功能 | UI Automation 候选列表、选中项、帮助文本与选择操作，候选窗口显示、隐藏和改变事件 |
| 隐私 | 禁用、只读、显式密码与 PIN 输入范围不进行转换。使用内置码表和当前用户配置。手动调序、隐藏、造词和可选学习仅保存涉及的词条，不保存文档或键盘流水 |
| 配置 | 当前用户 LocalAppData 下的 profile.tsv。临时文件替换，保存前比较版本，防止覆盖另一窗口的修改 |
| 设置入口 | GUID_LBI_INPUTMODE 模式按钮、候选窗口、浮动状态栏的右键，ITfFnConfigure 和快捷键共用设置程序 |
| 全半角 | 键盘宽度和标点各自切换。与 Windows 的 GUID_COMPARTMENT_KEYBOARD_INPUTMODE_CONVERSION 中 FULLSHAPE 标志双向同步 |

接入细节参照微软对[编辑会话](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfcontext-requesteditsession)和[组合输入](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfcontextcomposition-startcomposition)的说明。测试中观察到，当前 Windows 在宿主拒绝组合时会返回空组合，并保留传入接收器的引用。项目采用模块生命周期的转发接收器，只为实际接受的组合在当前 STA 绑定回调。测试会验证结束后 DLL 能卸载。

## 数字后的半角标点

[按键预询问](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfkeyeventsink-ontestkeydown)只判断是否接收标点。重复询问同一个标点不会消耗数字状态。核心按当前组合和 `decimalMarks` 筛选标点，试打页和 Windows 服务共用这条规则。

只有上一次输入产生数字且没有未完成的组合时，才启用数字后的半角规则。退格或取消编码不会恢复先前的数字状态。Windows 服务在已有的编辑锁内检查输入范围。只为符合规则的标点复制选区范围，折叠至起点后[向左扩展一个字符](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfrange-shiftstart)。向 [GetText](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfrange-gettext) 提供一个 UTF-16 码元的缓冲区，判断它是否是半角或全角数字，不移动真实选区。文档开头和已知的非数字保留常规标点。宿主拒绝提供前文时，退回本次焦点下的数字标记。标记不包含字符，失焦时清除。

## 延迟编辑与恢复

[按键路由](../crates/tsf/src/keys.rs)、[编辑会话](../crates/tsf/src/service.rs)和[预编辑区](../crates/tsf/src/edit.rs)分开维护。输入服务不占用键盘钩子，也不模拟全局按键。

1. 优先申请同步写入。宿主返回 `TF_E_SYNCHRONOUS` 时只保留一个待授权会话，后续按键按顺序排队。获准写入后逐键重算状态，在最后一次变化时显示候选。
2. 有待授权写入时按 Esc 会立即收起面板，清空请求并使旧回调失效。切换焦点、文档或退出服务时执行同类清理。组合区以当前内容和选区为准，避免误改应用已经替换的文字。
3. 队列达到 32 键或首个待授权请求已等候 1200 毫秒，下一键会尝试同步恢复。若仍无法取得写锁，清空这次未提交的输入，把按键交还给宿主，短时间内避免再次堆积。长时间停下来挑选候选不会触发这个限制。
4. 光标位置变化只申请读会话。合并密集布局通知，复用同一个候选窗，失焦时销毁窗口。宿主接管候选显示时跳过本地插入点查询。默认字号 14，按 Windows 显示缩放调整。
5. 在同一线程打开其他未聚焦的 TSF 文档不会清空当前编码。原文已有选区、编辑器拒绝行内组合或延迟写入时，通过跟踪范围复核插入点。若光标已移动则取消旧候选并保留新选区。候选点击与该次显示绑定，旧点击不能确认新词。明确失焦后到达的按键不能激活旧上下文。
6. 候选窗和状态栏使用同一份[皮肤定义](../crates/core/src/appearance.rs)，保留用户设置的字体。按需重建 DPI 相关字体与画布。主题和高对比度状态按系统消息刷新。触摸键盘位置在原窗口线程合并查询，首次显示时可能根据查询结果再调整一次位置。
7. 这套机制针对仍在处理消息、却推迟授予编辑锁的宿主。应用主线程完全不响应时，进程内输入法也不能独立继续提交文字。

## 输入状态与设置

- 按键先经过快捷键与敏感输入判断，再提交编辑会话。只有正文更新成功后才接受下一引擎状态及持久学习变更。独立的 Shift 按下和抬起触发切换，组合键会撤销这次切换。临时中文确认一个词后回英文。
- 临时英文的组合区和候选保留原文。开启 `englishWordSpaces` 时，输入法在开始临时英文或紧随其后的组字时，在行内编码写入前读取选区两侧各至多一个 UTF-16 码元。引擎只保留相邻位置是否为文字和上次是否为英文单词的判断。编辑器不提供上下文时沿用上次上屏的判断。
- 键盘确认和点选候选共用上屏规则。右侧已有文字时直接补分隔空格。行尾则等到下一个词上屏时再补，避免在句首、句末和标点前插入空格。引擎不会回删正文。显式追加空格的 `tempSpace` 选项、手动空格、持续英文、网址、路径和数字转换沿用原有规则。
- 引擎本地保存选重页码、临时英文、反查、符号表、联想、造词、临时中文和快捷短语状态。清除状态不会将符号表编号或功能提示写入正文。快捷短语中可以换行，候选窗只展示截取的摘要，选中才插入完整内容。
- 设置与文本服务共用 Rust 核心的[选项定义](../crates/core/src/profile.rs)。[控件覆盖测试](../crates/studio/src/preferences.rs)逐项对照[设置清单](../crates/studio/src/settings.tsv)，检查选项、数量和枚举。试打程序直接使用同一核心，维护单独的输入状态。设置与词条超过限制会报错，配置和学习数据都按 UTF-8 存储。自动学习默认关闭。
- 86 与 98 切换时复用同一个拼音索引，反查使用当前方案。额外的手工个人词条始终可用，调序记录按码表隔离。备份采用明文格式，包括设置、个人词库和两套调序记录。导入配置不执行脚本或命令。
- 两套码表的学习增量分开合并。其他进程占用写锁时，每张表最多暂存 64 个增量，在下一次更新、刷新或停用服务时重试。异常终止、持续占锁或磁盘故障仍可能导致尚未落盘的学习增量丢失。输入服务遇到存储问题时不拦住用户继续输入。
- 在候选窗的 `WM_DESTROY` 里解除[窗口与辅助功能提供程序的关联](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationcoreapi/nf-uiautomationcoreapi-uiareturnrawelementprovider)，也覆盖宿主直接销毁窗口的路径。只要仍有 COM 引用，[DllCanUnloadNow](https://learn.microsoft.com/en-us/windows/win32/api/combaseapi/nf-combaseapi-dllcanunloadnow) 就返回 `S_FALSE`，不在按键回调里等候。
- Windows 引导设置使用 [ITfFunctionProvider](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nn-msctf-itffunctionprovider) 和 [ITfFnConfigure](https://learn.microsoft.com/en-us/windows/win32/api/ctffunc/nn-ctffunc-itffnconfigure)。[任务栏模式图标](https://learn.microsoft.com/zh-cn/windows/apps/develop/input/input-method-editor-requirements)通过 [ITfLangBarItemButton::OnClick](https://learn.microsoft.com/en-us/windows/win32/api/ctfutb/nf-ctfutb-itflangbaritembutton-onclick) 区分左右键。模式按钮同时声明 [按钮与菜单样式](https://learn.microsoft.com/en-us/windows/win32/tsf/tf-lbi-style--constants)，以支持只向输入法请求菜单的宿主。直接右键进入设置。若收到 [InitMenu](https://learn.microsoft.com/en-us/windows/win32/api/ctfutb/nf-ctfutb-itflangbaritembutton-initmenu)，「输入法设置」排在第一项，选中后走同一入口。已有的设置窗口由自身消息处理函数恢复。Windows 管理品牌图标和语言选择界面，不额外创建托盘图标或驻留进程。
- 设置启动器只使用本机安装记录指向的绝对路径和固定的页面参数。新进程不继承宿主进程的句柄，打开设置不会让重定向的标准输出和错误管道保持占用。已有设置窗口可接收切页请求并置前，保留未保存设置。开始菜单和试打程序亦可独立打开设置。

## 安装边界

机器级安装写入本项目的 COM 类、卸载记录、开始菜单快捷方式和程序文件。语言配置与能力类别通过 [RegisterProfile](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfinputprocessorprofilemgr-registerprofile) 和 ITfCategoryMgr 建立，用户启用调用 [InstallLayoutOrTip](https://learn.microsoft.com/en-us/windows/win32/tsf/installlayoutortip)，不请求设置默认项。卸载仅按当前产品的固定路径移除文件。Windows 安全桌面、设备安全策略、企业应用白名单与签名要求不能由本软件解除或替代。

### 已打开的应用如何切到新版

已经打开的应用可能保留旧 DLL 和 COM 类工厂。在旧版上仅更换 DLL 路径并沿用原 CLSID，切回墨点后仍可能调用旧实现。自 2.0.5 起，服务 CLSID 和简体中文（`0x0804`）配置标识一起更新。[标识生成代码](../crates/windows/src/identity.rs)将主、次、修订版本各用 16 位写入末 6 字节，同一版本的 x64 与 x86 使用同一对标识。

- 2.0.7 使用 `{64DFD239-590A-4D6E-9E1C-000200000007}` 和 `{DBA7C5B4-B775-4B9D-8284-000200000007}`。切换系统输入法再切回墨点，应用即可请求新的 COM 类。安装器不结束应用进程，也不强制卸载旧 DLL。
- 升级前，按[已知版本清单](../crates/studio/src/setup.rs)核对 0.9.0、1.0.0 和 2.0.0 至 2.0.6 的程序文件、摘要及注册路径。先注册新版双架构组件并写入安装记录，再注销对应旧版。中途失败时尝试回滚。自行编译的同版本包可能与清单的摘要不同，遇到不匹配时请使用原安装的卸载入口，保留个人数据后重新安装。
- 当前用户启用新版后，程序只处理已知的旧墨点标识。若旧版已注销、两个注册视图均有新版服务，且同一简体中文语言偏好下同时有新旧墨点的有效序号，才移除残留的旧墨点值。不重建语言列表、不指定默认输入法，保留其他输入法、个人设置及词库。
- 设置程序使用 eframe / egui 和系统中文字体。可直接在未安装时试打。只有安装、修复和卸载系统组件需要提权，普通试打、查码和个人词库使用当前用户权限。
