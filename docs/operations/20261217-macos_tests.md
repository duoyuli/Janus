<a id="macos_app"></a>
# macOS 应用的测试

本文记录 macOS 应用的测试：Swift 测试、查看界面用的快照命令，以及测试时怎样不打扰人。怎样运行（`just test-mac`）和按改动大小选哪些验证见[测试](20261031-testing.md)，应用的端到端场景见[端到端测试](20261206-e2e_tests.md)，编排器的测试见[编排器的测试分布](20261206-test_layout.md)。

<a id="mac_swift_tests"></a>
## Swift 测试

- `just test-mac`（`cd frontend/macos && swift test`，除了[在虚拟机里跑的](#mac_window_tests)，只装了命令行工具时加上 `scripts/swift-test-flags.sh` 给出的宏插件路径）运行 `frontend/macos/Tests/` 下两个目标的 Swift Testing 测试，括号里是测试文件或测试名。`JanusTests` 测应用的行为，依赖应用的各个库模块（可执行目标 `Janus` 只是组合根，测试不依赖它，见[源码结构](../architecture/20261031-frontend.md#source_layout)），按用到的模块 `@testable import`，带测试的构建只编一遍应用；store 用和应用一样的组装建出来（`AppStores.forTests`）：
  - 读服务端给的数据：Run 视图按 Run 页的用法读回（子任务按看板顺序、每个会话的一轮、请求按归属、交付、对话的事件和输入框），子任务的问题和交付时没解决的那一页、Run 行的标签、值班的时间表和阶段、服务端发来的每个状态都有对应的值、JSON 的布尔和数字分得开、只存共享资料时团队不变、值班表单把时间表写成 cron，打开的行带回的事件和行只并进对应的视图，别的版本的服务不用（`ServedRecordTests`）；收件箱条目、等待的行、记忆的作者和来处，系统通知只发新事项、不发窗口正显示的 Run 的、撤下已经没了的（`InboxTests`）；交付审阅（`ReviewTests`）；用量账本的每个范围、缺失保持缺失，Run 卡片的耗时只在运行时按秒推进、回放时冻结（`UsageLedgerTests`）；资源库的 Skill 按来源分组、使用情况和提示（`LibraryTests`）；首页的问题和数字员工的原因照服务端写的显示（`FormatTests`）；Run 列表滚动能读到每个 Run、刷新后保留读过 500 条以后的（`RecordPagerTests`）；本机环境里不带给 Agent 的路径的清单和分组（`AgentEnvTests`）；没有提议时不显示横幅（`ChatTests`）。
  - 和服务端对照：同值的枚举逐项对照 `backend/src` 里的定义（Run 和 Agent 的状态、消息的去向、用户操作），请求卡片的回答按服务端的 `reply` 填（`WireTests`）；每个请求都带应用的语言（`APITests`）；两种语言的资源都保留插值，切换语言并记住，预编译的正则和字符串方法的结果一致（`FormatTests`）。
  - 会话和输入：服务端排好的会话行加上用户的展开收起，会话旁边的计划、控制项、用量、待发送和请求，输入框建议的按键，diff、文档清单和实时预览，打开的会话先建最新的行、填满视图就停（`ServedSessionTests`）；输入法组字时状态更新不吞字、↩ 先确认组字，发送键决定哪种按法发送并被记住（`ComposerTests`）；图片类型按内容判断、大图缩小、粘贴只取图片、只有图片的剪贴板仍能 ⌘V（`AttachTests`）；Markdown 文档和表格的解析与排版（`MarkdownDocTests`、`MarkdownTableTests`）；现在按不了的按钮和开关在两种外观下画出来，字和底的对比度不低于 3:1（`DisabledControlTests`）；窗口、详情栏、设置面板、每种 sheet 和弹出层在零宽下的最小尺寸由根给出、不被按内容定高的文字撑高，页面在给它的栏里换行（`PageLayoutTests`）。
  - 界面：用量卡片在浅色与深色下的绘制，会话只在停在底部时跟随新内容（`SessionFollow`，`SessionViewTests`）；会话页的时间线、说话的人怎样署名、面板的开关和它读哪个会话、拉人后页面变成任务（`SessionPageTests`）；窗口最矮时，输入框上方放不下的卡片仍露出整个主按钮（`RequestCardTests`）；在真实窗口中用触控板手势往上翻后新回复不移动视图、回到底部后继续跟随、打开时停在最新处（`SessionScrollTests`）；交付卡片的收起和展开、交付行读服务端的数字和标记（`DeliveryTests`）；返回和前进（`NavigationTests`）。
  - 应用更新（`UpdaterTests`）：版本号比较、测试版排在同一个版本号之前、哪个版本属于哪个渠道，只下载变化的部分，新版本必须是签名有效的同版本代码（用 `codesign` 现场签一个最小应用包），替换脚本移入新版本失败时旧应用完整放回原处，新的下载前清掉之前更新留下的版本（留着手动退回用的那份不动），自动更新默认开着，下载好的版本要连续几次检查都没有在做的事才换上（中间有一次忙就重新数）。从检查到换上的整个过程（`UpdateFlowTests`）：替身的 GitHub 在进程内应答，下载和校验是真的，换上只记下来；核对每种状态说什么、能做什么，坏了的下载不装、能重试，有事在做时先确认，更新内容取哪种语言、旧格式的发布说明怎样显示；两个渠道各自只看到自己的版本，没有 RC 不算出错，从测试版换回稳定版不降级，换渠道时下载好的和正在下载的都丢掉，之前留在磁盘上的包不会被装上。

  只装命令行工具时，`@Test` 宏插件在 `usr/lib/swift/host/plugins/testing` 下、不会自动加载，`just test-mac` 检测到这种情况会加上 `-plugin-path`；CI 的 macOS 运行环境自带 Xcode，直接运行 `swift test`。
- `JanusSourceTests` 把 `frontend/macos/Sources` 当文本读，核对编译器管不到的约定。它不依赖应用的任何模块，改应用的代码不用重链它：
  - 界面：卡片、标签、圆角、分隔线、动效、复制和尺寸都经各自的公共组件，没有逐帧驱动的动画，页面不自己发请求，忙碌标记在任务开始前设上，sheet 都经 `AppSheet`，`Task.sleep` 之后检查取消（`UITests`）。
  - 模块只依赖分层表允许的下层：`Package.swift` 的依赖和每个文件的 `import` 都对照这张表，端到端驱动只由可执行目标链接（`ModuleTests`）。SwiftPM 只拒绝环，也不拦一个文件 `import` 目标没有声明的模块，所以这张表要由文本检查守住。
  - 只有 `API.url` 写请求的语言参数（`RequestTests`）；应用不按这台 Mac 自己的时区写时间（`TimeZoneTests`）；英文翻译的每个中文键仍写在应用或服务端的源码里（`LocalizationTests`）。
  - 提到 `just` 命令或 `JANUS_` 变量的文字只在源码运行时显示，错误以问题显示，窗口、sheet、弹出层和分栏只在给出自己最小尺寸的几处做出来（`ConventionTests`，见 [macOS 界面约定](../architecture/20261206-macos_ui_conventions.md#constraints)）。
  - 跨端的源码规则（文件大小、退役的名字、英文表的键只写一次）仍在架构测试里，见[由测试守住的规则](../architecture/20261116-modules.md#enforced_rules)。
- `MacPermissionsTests` 使用注入的系统接口，覆盖首次启动、同版重启、签名身份或 bundle ID 变化、全部已授权时不弹引导、逐项引导只在检测到授权后前进、拒绝和跳过、实时撤权、系统不给答案时的「测不出来」、系统设置打开失败、引导记录保存失败，以及源码运行不申请权限。测试不访问 TCC 数据库、不触发系统授权弹窗。界面验收使用隔离的应用包和 Janus home，通过快照命令检查权限页与首次引导，不与滚动交互测试并行渲染。

<a id="mac_window_tests"></a>
## 在虚拟机里跑的测试

要窗口真的显示在屏幕上、滚动和动画真的在走的测试，写在 `extension RealWindow` 里（`Tests/JanusTests/RealWindow.swift`）：会话滚动的 `SessionScrollTests`，和输入框组字时提示文字的显示（`ComposerTests` 的 `aFormsBoxHidesItsGreyTextWhileComposing`），以及留在可视区底部的卡片按钮点得到（`RequestCardTests` 的 `aLongCardsButtonsAreClickedWhereTheyShow`）。`just test-mac` 用 `--skip` 去掉它们，`just test-mac-window`（`frontend/macos/e2e/window_tests.py`）只跑它们，在[虚拟机](20261223-e2e_vm.md)里：

- 测试在本机构建，把 `JanusTests.xctest`、`swift test` 自己用的助手 `swiftpm-testing-helper` 和 Testing 框架传进去运行，虚拟机里不用装 Swift 工具链。
- **跳过算不通过**：有测试被跳过，或一个测试也没跑到，都判为失败（`verdict`）。虚拟机的屏幕一直亮着，没有理由跳过。
- 新测试把窗口显示出来（`orderFront` 等）时要放进 `RealWindow`，由约定测试 `testsThatShowAWindowAreInRealWindow` 守住；只建窗口、不显示的不用。
- CI 直接运行 `swift test`，包含它们。CI 用的本机可能锁着屏，所以 `SessionScrollTests` 仍带着锁屏时停用的条件，见[本机运行器](20261101-ci_release.md#local_runner)。

<a id="snapshot_commands"></a>
## 查看界面

设置 `JANUS_SNAPSHOT_DIR` 后，应用每 0.1 秒读一次 `<目录>/cmd`，逐行执行里面的命令：打开页面、点按钮、填表单、截图、写出状态。端到端场景、README 截图、演示录像和 GIF 都靠它驱动应用。配合 `JANUS_HOME` 和 `JANUS_ADDR` 指向一份数据副本使用，不影响正在运行的 Janus。

**命令写在源码里，这里不抄。** `JanusDriver/Snapshots.swift` 开头的注释列出常用命令，其余写在各自的 `case` 旁边；管家的一组在 `Snapshots+Steward.swift`，演示的在 `Snapshots+Tour.swift`，`state` 写出哪些字段在 `Snapshots+State.swift`。加命令时遵守这几条：

- **走和点击相同的代码。** 命令调用按钮的动作，不另写一条路，一般也不合成鼠标事件：SwiftUI 没有辅助应用时不在自己进程里建无障碍元素，测试的窗口也从不成为关键窗口。要点屏幕上的按钮，用 `click <无障碍标签>`，能点的标签列在 `state` 的 `clickable` 里（`DriverProbes`）。要核对的正是鼠标点不点得到（按钮的点按范围、被 sheet 或拖动区挡住、右键菜单）时，用 `click-at` 和 `right-click`：它们按主窗口里的位置把鼠标事件交给那里的窗口（`Snapshots+Mouse.swift`）。`right-click` 取出那里的右键菜单、列出各项，不真的弹出来：弹出的菜单会占住应用和用户的鼠标。列表里某一行的菜单用 `row-menu employee:<id>` 或 `row-menu preset:<id>`，后面写上一项的名字就执行它；会弹确认框的，先用 `answer yes` 或 `answer no` 说好怎么答。
- **按 key 或 id 找对象，不按位置。** 并行的场景共用一个服务，收件箱和列表的顺序会变。
- **等到生效才算执行完。** 例如 `close-sheet` 等到窗口上没有表单：一个窗口同时只显示一个表单，上一个还没关完就打开下一个，下一个不会出现。
- **页面的写法只有一种。** `open` 的参数、`state` 的 `screen` 和 `history` 用同一种写法（`inbox`、`start:loose`、`project:<id>`、`run:<id>`、`solo:<id>`、`steward`……）；会话页右栏的 `page` 参数和 `state` 的 `panel` 也是同一种。
- **不改用户的东西。** 剪贴板用私有的，外观只在应用内切换；打开浏览器、在 Finder 中显示、确认框（命令 `answer` 定好怎么答）、发通知、登录项和更新都经[驱动的接缝](#seams)换成能核对的做法。应用不访问 GitHub，默认没有更新；场景经 `JANUS_E2E_UPDATES` 给出替身的应用和发布源（`frontend/macos/e2e/releases.py`）时，检查、下载和校验照真的做，换上那一步只记进 `state` 的 `update.installed`。设置 `JANUS_DEFAULTS_SUITE` 时，本地设置（收件箱的推迟、外观、语言、显示档位）写进以它命名的独立存储。

执行的节奏：下一行是 `shot` 时先等 0.9 秒让页面画完，其余各行之间等 0.2 秒，`state` 写完不再等。

截图和状态：

- `shot <名字>` 截最前面的窗口（表单、打开着的弹出面板，否则主窗口），存成 `<目录>/<名字>.png`；`shot-frame` 连标题栏一起截主窗口。截的是应用自己的窗口，不需要屏幕录制权限。
- 窗口服务器返回纯色图片时（没有权限、窗口不在当前桌面，或屏幕锁着），改用视图自己渲染，铺在窗口底色上：弹出面板和侧栏的材质由窗口服务器合成，视图自己渲染时那里是透明的。
- `state <名字>` 把应用此刻显示的内容写成 `<名字>.json`，场景据此核对应用和服务一致。`conversation` 是打开的会话里已经建出的行和它们的位置；惰性列表留着的、已经滚出视野的行可能还是上次的位置。读 `state` 不更新菜单，更新会打断正在进行的缩放动画。

应用启动时忽略 AppKit 保存的窗口状态（`$TMPDIR/<bundle id>.savedState`，与同一 bundle ID 的其他进程共用），测试实例退出时写下的状态不会让主窗口在下次启动时不出现。窗口怎样不打扰人见[测试时不打扰人](#quiet_app)。

<a id="seams"></a>
## 驱动的接缝

端到端驱动（模块 `JanusDriver`，`Snapshots`）只在设置了 `JANUS_SNAPSHOT_DIR` 时由组合根（可执行目标 `Janus` 的 `AppDelegate`）建出来。只有组合根链接这个模块，产品模块都不依赖它，所以产品代码提不到驱动，也不按「是不是在测试」分支；`ModuleTests` 的 `onlyTheCompositionRootLinksTheDriver` 守住这一点。驱动经三个接缝接进应用，组合根把它们和应用的服务（更新、通知、开机时打开、发送键、头像）一起装进 `AppServices`，交给每个 store，演示的 store 也用同一份。文档窗口和审阅窗口（`SideWindows`）也由 `AppServices` 持有，驱动从这里读最新的审阅窗口（`review`）。三个接缝是：

- `SystemEffects`（`JanusPlatform/SystemEffects.swift`）：应用窗口以外的事，包括在浏览器打开链接、用别的应用打开文件、在 Finder 中显示、跟着登录页走、写剪贴板、读屏播报、问用户一句（删除项目前的确认框）、把应用提到前面、发系统通知、注册登录项、检查和安装更新。视图经环境值 `\.copy`、`\.openURL`、`\.openWithApp` 和 `\.reveal` 做这些事，`appEnvironment` 把它们接到 `SystemEffects`；store 直接用 `services.effects`。除了 `SystemEffects` 和系统权限自己打开系统设置的那几处，应用里不直接调用 `NSWorkspace` 打开或显示文件，`UITests` 的 `openingGoesThroughTheEffects` 守住这一点。安装版用 `LiveEffects`。驱动用 `DriverEffects`：链接和文件记下不打开（`state` 的 `opened`，从应用启动起的全部链接），在 Finder 中显示的记下不显示（`revealed`），反馈放不下链接的部分记下不写剪贴板（`feedback.clipboard`），连接账号的登录地址由应用自己请求、像浏览器那样回到服务，不播报，不发通知（否则每条新事项都会发并请求授权），登录项记在内存里（`MemoryLoginItem`），没有更新源（`UpdatingApp.releases` 为空，不访问 GitHub），场景给了 `JANUS_E2E_UPDATES` 时用它写的替身，换上新版本只记下来（`update.installed`），窗口不打扰人时也不把应用提到前面。
- `Probes`（`JanusDesign/Probes.swift`）：视图量出来、store 里读不到的东西，包括会话行和滚动位置、主窗口侧栏和页面的位置、屏幕上能点的按钮和点它执行的动作。它放在每个窗口的环境里（`appEnvironment`，主窗口、文档窗口和审阅窗口各设一次）。安装版没有，视图不多做任何事；驱动的 `DriverProbes` 记下来给 `state`（`conversation`、`mainLayout`、`clickable`）和 `click` 用。
- 右上角的通知几秒后自己消失，`state` 不读它此刻还在不在：`NoticeLog` 跟着 `AppStore.toast` 记下来，`toast` 是这一批命令开始以来说的最后一句（开始时还显示着的也算），`toasts` 是最近说过的 50 句，用来等命令执行完之后才说的。
- `ResponseTap`（`JanusWire/API.swift`）：服务端每个 GET 的回答多交给一处。安装版没有；驱动的 `TourRecorder` 在 `just tour` 录演示时记下回答（`tour-mark`、`tour-seal`、`tour-save`）。

演示的回放（`TourReplay`）不属于驱动：它是「观看演示」这个产品功能，经 `ServedReplay` 代替服务端回答。

<a id="quiet_app"></a>
## 测试时不打扰人

端到端测试平时在[虚拟机](20261223-e2e_vm.md)里跑，碰不到你的桌面。仍会在你的登录会话里打开应用的是 `--real` 的场景、`--this-mac` 和 CI 的应用测试。设置了 `JANUS_SNAPSHOT_DIR` 的应用不抢你的注意力（`QuietWindows`，`frontend/macos/Sources/JanusDriver/QuietWindows.swift`）：

- 不激活、不出 Dock 图标和菜单（`.accessory`，自己从不激活；用 `.prohibited` 的话，打包的 `Janus.app` 根本不显示主窗口），不放菜单栏图标，也不发系统通知。
- 每个窗口在显示之前就设成全透明、不接收鼠标（在测试模式下替换 `NSWindow` 的 `order(_:relativeTo:)`、`orderFrontRegardless` 和 `makeKeyAndOrderFront`，先隐藏再调用原来的方法），照常排版、绘制和响应快照命令；挪到屏幕外不行，系统会把带标题栏的窗口挪回来。
- `shot` 只用应用自己画的 `cacheDisplay`，不向窗口服务器要截图，不会触发屏幕录制的授权。毛玻璃等材质画不出来，图片铺上窗口外观（浅色或深色）的窗口底色，弹出面板的截图也看得清文字和控件，只是少了半透明效果。
- 想看着测试跑，或者要窗口服务器的真实截图时，加 `--this-mac` 并设置 `JANUS_E2E_VISIBLE=1`，应用照常显示。`just screenshots`（README 的截图）总是这样运行。
- 应用测试自己开的窗口同样是透明、不接收鼠标的（`SessionScrollTests`）。
