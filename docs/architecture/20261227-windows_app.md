# Windows 应用

`frontend/windows/` 是 Windows 上的客户端：C#、.NET 10 和 WinUI 3。它和 Mac 应用用同一个服务、同一套信息结构和用词，窗口、菜单、快捷键和弹出层按 Windows 的习惯。

[由服务端写好的内容](20261031-frontend.md#event_derivation)、[和服务同步](20261031-frontend.md#server_sync)、[store](20261031-frontend.md#stores) 的规则两个应用都要守，本文只写 Windows 上不同的。为什么界面各写一份，见[决策](../decisions/20261223-mac_app.md#native)；怎样检查和驱动它，见[测试](../operations/20261227-windows.md#app)。

<a id="layers"></a>
## 分层

一层一个或几个项目，只能用下面各层的，不能用同一层的：

| 层 | 项目 | 放什么 |
| --- | --- | --- |
| 0 | `Janus.Base` | 各处都用的值：JSON、文字、`Problem`、应用自己的设置 |
| 1 | `Janus.Wire`、`Janus.Platform`、`Janus.Markdown` | 接口和服务端发来的东西；服务进程和系统；把 Markdown 读成块，认出代码里的关键字、字符串 |
| 2 | `Janus.State`、`Janus.Design` | 全部 store，按功能分文件；颜色、字体和组件 |
| 3 到 5 | `Janus.People`，`Janus.Review`，`Janus.Session` | 几个页面都用的：头像、选人和组队；答复请求、看改动、交付和文档的部件；会话 |
| 6 起 | 其余功能页面，`Janus.Shell`，`Janus.Driver`，`Janus` | 页面；窗口和组装；端到端测试的驱动；组合根 |

- **`Base`、`Wire`、`Platform`、`Markdown`、`State` 不碰 WinUI**，所以在 Mac 上也能编译和测试。要判断的事都放在这几层，画界面的项目只剩怎样画。Mac 应用把功能的 store 放在功能自己的模块里，这里合在 `Janus.State`，为的就是这一点。
- 依赖表在 [`LayerTests`](../../frontend/windows/tests/Janus.SourceTests/LayerTests.cs)，加项目时在表里给它一个位置，再加进 `Janus.slnx`。
- **英文译文只有一份**，是 Mac 应用的 `Localizable.strings`，编进程序。句子都经 [`L`](../../frontend/windows/src/Janus.Base/Localization.cs) 的 `Text`，带值的生成和 Swift 相同的键。新的句子要在那个文件里补英文。

<a id="service"></a>
## 和服务的关系

找哪个服务、什么时候启动和停下，规则和 [Mac 应用](20261031-frontend.md#server_process)一样，由 [`Backend`](../../frontend/windows/src/Janus.Platform/Backend.cs) 决定，要问系统的都经 [`IServices`](../../frontend/windows/src/Janus.Platform/IServices.cs)。

- Windows 没有 SIGTERM，停服务就是结束进程。Mac 上的服务收到 SIGTERM 也是直接结束，数据靠数据库的事务保住，所以两边一样安全。服务启动的 Agent 在服务自己的作业对象里，跟着结束；应用不把服务放进作业对象，因为操作电脑时替用户打开的程序要在 Janus 退出后继续开着。
- **一个 Janus home 只开一个应用**（[`OnlyOne`](../../frontend/windows/src/Janus.Platform/OnlyOne.cs)）：再次打开只把已有的窗口提到最前。两个应用共用一个服务，先退出的会把它停掉。
- 关掉窗口后应用留在任务栏右边（[`TrayIcon`](../../frontend/windows/src/Janus.Shell/TrayIcon.cs)），和 Mac 的菜单栏一样，菜单写在 [`Tray`](../../frontend/windows/src/Janus.State/Tray.cs)。第一次关之前先说明；图标加不上时（没有资源管理器）关窗口就是退出，否则没有办法再打开它；任务栏只是忙，过一会儿再确认，关窗口时也再试一次。自动更新换好后，窗口和更新前一样：收着的不会自己弹出来；更新没把应用打开、用户过后自己打开的，窗口照常出来。
- 有事等着时发系统通知，什么时候发和收回由 [`Notifier`](../../frontend/windows/src/Janus.State/Notifier.cs) 决定，写进系统的登记见[决策](../decisions/20261223-mac_app.md#windows_notifications)。
- 注销和关机时不问，当场停下服务：Windows 只等几秒，数据已经在数据库里，没做完的任务下次接着做。
- 安装包自带 Node.js（应用旁边的 `node`），服务和 Agent 用它；用户在 `config.toml` 或 `JANUS_NODE` 里指定了别的，就用指定的。

<a id="updates"></a>
## 更新自己

渠道、多久检查一次、什么时候装，规则和 [Mac 应用](20261031-frontend.md#updates)一样，由 [`Updater`](../../frontend/windows/src/Janus.Platform/Updater.cs) 决定；换文件交给 Velopack（[`VelopackInstaller`](../../frontend/windows/src/Janus.Platform/VelopackInstaller.cs)）。校验什么、挡不住什么，见[安全边界](../operations/20261213-security_sources.md#windows_updates)。

- **渠道是 Janus 自己分的，不用 Velopack 的。** 有哪些新版本由 [`Releases`](../../frontend/windows/src/Janus.Platform/Releases.cs) 问 GitHub，Velopack 只拿到选中的那一个。没有 Windows 文件的发布当作没有：Mac 版可以先发。
- **先停服务，应用再退出，然后才换。** 更新程序等应用结束，把 `current` 文件夹整个换掉，再打开它。
- **换不上就用旧版。** 有程序占着文件夹里的文件时，更新程序试十秒，然后打开旧版。旧版说明没换上，在下次打开之前不再自己试，否则会反复重启。
- 装着的正好是上一个版本时只下载差别，跳过了版本就下载整个包。
- 只有带版本号打出来的安装包才更新自己。端到端测试用 `JANUS_E2E_UPDATES` 换成自己的发布，只有被测试驱动的应用认它；安装包里的公钥它换不掉。

<a id="windows_ui"></a>
## 界面

- **页面用 C# 写，XAML 只有 `App.xaml`。** XAML 的编译器只能在 Windows 上运行，写成 C# 就能在 Mac 上查出编译错误。代价是没有设计器和热重载。
- **颜色和字体只从 [`Theme`](../../frontend/windows/src/Janus.Design/Theme.cs) 取**，深浅色切换时由它换掉画刷的颜色，页面不用重画。高对比主题用系统的颜色。
- **跟着变的部分继承 [`View`](../../frontend/windows/src/Janus.Design/View.cs)，用它的 `Watch`**，写明看哪几个属性；会增减的列表用 [`KeyedPanel`](../../frontend/windows/src/Janus.Design/KeyedPanel.cs)，内容没变的行保留原来的控件，正在用的那行不移动，不丢焦点和滚动位置。有几十上百行时设 `First`：先建一屏，其余的逐帧补上，打开不卡，滑动也不变慢。行数没有上限、每行又轻的（逐行的差异）才用 `ListView`，写法见 [`DiffPane`](../../frontend/windows/src/Janus.Review/DiffPane.cs)：它只造看得见的行，行里东西多时，造行的时间就花在滑动上，Tab 走出一行还会离开整个列表。
- **自己排进界面队列的重画经过 [`Drawing`](../../frontend/windows/src/Janus.Design/Drawing.cs)**，`View` 已经这样做。那里抛出的异常不经过 `Application.UnhandledException`，应用会直接退出、什么也不留下；经过它就只有那一处不显示，原因写进日志，窗口里也有说明。
- **按钮都要有名字**，用 [`Parts`](../../frontend/windows/src/Janus.Design/Parts.cs) 造：读屏软件念的、端到端测试点的都是它。
- **给人看的路径写完整。** 应用里用 `Format.Path`（[`Format.cs`](../../frontend/windows/src/Janus.Base/Format.cs)），服务端用 [`said_on`](../../backend/crates/janus-base/src/paths.rs)，不写 `~`；一行放不下时用 [`PathLine`](../../frontend/windows/src/Janus.Design/PathLine.cs) 从中间省略。
- **点 Agent 写的链接不会运行程序。** 对话和文档里的链接能去网址、同一份文档的标题、别的 Markdown 和旁边的文件。PDF 和常见的图片用默认应用打开，别的文件只在文件资源管理器中显示，因为 Windows 打开程序和脚本就是运行它；文档窗口的菜单里能打开的类型多一些，也都只供查看。两份名单在 [`OwnApp`](../../frontend/windows/src/Janus.Platform/OwnApp.cs)，理由见[决策](../decisions/20261223-mac_app.md#windows_links)。没打开时告诉用户。指向别的机器的路径（`\\server`）连看都不看：Windows 一去找就把登录凭据发过去了。判断在 [`DocLink`](../../frontend/windows/src/Janus.State/Document.cs)。
- **编辑一样东西的面板继承 [`SheetFrame`](../../frontend/windows/src/Janus.Design/SheetFrame.cs)**，盖在窗口上，同一时刻只有一个。功能派生一条 [`Sheet`](../../frontend/windows/src/Janus.State/Sheet.cs) 记录，用 `AppStore.Show` 打开，`Pages.Sheet` 里写它由谁画。不用 WinUI 的 `ContentDialog`：它同一时刻只能开一个，面板里就没法再问「放弃未保存的更改？」。面板开着时出的错在面板里说。
- **出错都用 [`ProblemView`](../../frontend/windows/src/Janus.Design/ProblemView.cs) 显示**，只写服务端给的原因、办法和按钮。Windows 上没有的去处（例如 macOS 的授权，Windows 的「权限」页没有这一段）不出按钮，判断在 `AppStore.Can`。
- **会话旁边的面板**开着什么只由 [`SidePanel`](../../frontend/windows/src/Janus.State/SidePanel.cs) 决定，旁边那个会话跟着它读，不另外打开。一页在会话周围放什么（时间线、按钮、面板的标签）写成 `Around` 交给 [`SessionPage`](../../frontend/windows/src/Janus.Session/SessionPage.cs)，任务页和对话页用同一个。项目主控派出的活在面板里是另一条记录（[`RecordModel.Dispatched.cs`](../../frontend/windows/src/Janus.State/RecordModel.Dispatched.cs)），有自己的 `SidePanel`，它的标签代替这一页的，铺满和关闭仍由这一页的管；只跟开着的那一件。
- **哪个位置显示哪一页只写在 [`Pages`](../../frontend/windows/src/Janus.Shell/Pages.cs)**，做好一页换掉一行。
- **回放时整页都是那一刻**：[`RecordModel.Replay.cs`](../../frontend/windows/src/Janus.State/RecordModel.Replay.cs) 只换读视图的位置，页面照常画服务端给的内容，`Live` 为假，动作不发。事件流照常跟着，回到实时不用重新打开。
- **窗口菜单和全局快捷键是同一张表**，在 [`WindowCommand.cs`](../../frontend/windows/src/Janus.State/WindowCommand.cs)，加一项就加一行。页面自己的键在 [`KeyList.cs`](../../frontend/windows/src/Janus.State/KeyList.cs)，「设置 › 通用 › 全部快捷键」读这两张表，别处不另写。不用 Ctrl+Alt 加字母，在德语、波兰语等键盘上那是打字；不用 Ctrl+句点，微软拼音用它切换标点。撤销也只有窗口这一份（[`UndoStack`](../../frontend/windows/src/Janus.State/UndoStack.cs)），规则[和 Mac 一样](20261206-macos_ui_conventions.md#interaction)；键盘在输入框里时，Ctrl+Z 归输入框。
- **加一页的顺序**：`Janus.Wire` 读服务端给的内容；`Janus.State` 加 store，在 `AppStores` 里构造，要跟全局事件流的实现 `IStreamListener`；功能自己的项目画页面；驱动补命令和状态，端到端场景走一遍。

查明过的坑，都有测试守住：

- 清单要声明支持 Windows 10（`supportedOS`）。漏掉时，微软拼音打不进中文。
- 会话（[`Transcript`](../../frontend/windows/src/Janus.Session/Transcript.cs)）和管家的对话只建最新的一段（[`Stretch`](../../frontend/windows/src/Janus.State/Stretch.cs)），往上翻再补，几百条一次建完界面会停住几秒。不用 `ItemsRepeater`：各行的高度相差几百倍，它估不准，滚动时会跳。
- 输入法组合时不把草稿写回输入框，也不把 Enter 当作发送。输入框都用 [`Composer`](../../frontend/windows/src/Janus.Design/Composer.cs) 或 [`TextField`](../../frontend/windows/src/Janus.Design/Fields.cs)，判断在 [`Typing`](../../frontend/windows/src/Janus.Base/Typing.cs)。
- 请求在别处了结时卡片跟着消失，用户没发出的字移到输入框（[`Asks`](../../frontend/windows/src/Janus.State/Asks.cs)）。卡片消失时先收走键盘焦点，否则 Windows 把它交给下一张，正在打的字也跟过去。
- 代码块和表格不用横向的 `ScrollViewer`：它会吃掉滚轮，指针停在上面就翻不动页面。
