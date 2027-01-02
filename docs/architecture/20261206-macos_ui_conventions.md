# macOS 应用的界面约定

改界面时要守的规则：文字怎么写、用哪种弹出层、怎样跳转、样子从哪里取、出错怎样显示、设置放在哪，以及几条踩过坑的 SwiftUI 约束。组件都在 `JanusDesign`，能从源码核对的约定由 `JanusSourceTests` 检查，这里只写原则和原因。应用的结构见 [macOS 应用](20261031-frontend.md)。

<a id="ui_copy"></a>
## 界面文案

口吻像懂行的同事随口说明，不是公文，也不是说明书。

- 说明最多一句，约 30 个字以内；更多的放进悬停提示。用「还没、先、没法、要是」，不用「尚未、请、无法、若」；称用户「你」。
- 保留用户懂的技术词（Token、上下文、diff），不出现内部的词（编排器、ACP、适配器、detached HEAD）。服务叫「Janus 服务」。worktree 叫「独立副本」，也不显示它的路径，用户关心的是结果在哪个分支。
- 状态写成「标签 · 数字」，设置的位置写成「设置 › 权限」。Agent 的状态用工作口吻：干活中、摸鱼中、排队中、等队友。
- 源码里写中文，经 [`L.text`](../../frontend/macos/Sources/JanusBase/Localization.swift) 读，同时补 `en.lproj` 的译文。

名字以[词汇表](../domains/20261213-glossary.md)为准。下面这些说法只有一个意思，不混用：

| 说法 | 只用于 |
| --- | --- |
| 待处理 | 要用户动手的事，数量写「N 件待处理」 |
| 等你 + 动作 | 一件事在等用户：等你回答、等你审批、等你继续。在等协作者、等负责人，或用户自己暂停的，都不用 |
| 可能卡住了 | 看门狗告诉负责人的。告诉用户的只写事实：「负责人 10 分钟没有动静」 |
| 排队 / 等空位 | 任务等着开始 / 会话等 Agent 进程的名额 |
| 继续 / 接上 / 重试 | 任务从中断处继续 / 会话接上原会话 / 失败的动作再做一次 |
| 插话 / 排队 / 留言 / 新一轮 | 消息的四种送达：插进这一轮、这一轮之后、下次会话带上、另起一轮 |
| 停止 / 取消 | 停下整个任务 / 关掉表单和确认框，或取消一个子任务 |
| 没解决 | 挑错点名、最后没改好的；没有「验收」这一步，不写「没通过」 |
| 下个任务起生效 / 立即生效 | 改动生效的两种时机 |
| 不带给 Agent 的路径 | 不链接进 Agent 的 HOME 的路径。用完整路径仍能读到，所以不写「挡住」「看不到」 |

<a id="overlays"></a>
## 弹出层

五种，各管一件事：

| 弹出层 | 用在 |
| --- | --- |
| 表单 sheet | 新建或编辑一个对象，要保存；或内容长、要专门读 |
| 设置 | 全局偏好，铺满窗口，不另开窗口 |
| popover | 就地看一样东西、做一个小选择，不用保存 |
| 菜单 | 从几个动作里选一个。同一样东西的右键菜单和「更多操作」只写一处，项和顺序相同 |
| 确认框 | 回不来的操作、放弃没保存的修改、有两种做法要选 |

- 表单 sheet 都是 [`AppSheet`](../../frontend/macos/Sources/JanusState/Sheets.swift) 的一种，用 `AppStore.show` 打开，只由 `SheetRouter` 弹出；例外只有首次启动的系统权限检查，它开着时别的先排队。从一个打开另一个时直接换掉它。用户关上时走 `AppStore.closeSheet`，要留下或放弃的东西在那里处理。
- 按不了的按钮禁用并说明原因，不在点击后才提示。保存中的标记在点下时就立起来，不等到任务里，否则连点会发两次（`AsyncButton`、`Binding.run`）。

<a id="navigation"></a>
## 跳转

- 去一个页面只经 [`AppStore.open`](../../frontend/macos/Sources/JanusState/AppStore+Navigation.swift)，每次记成一步，返回和前进才对得上；它会先关上设置。打开设置的某一栏用 `AppStore.openSettings`，不算一步。
- 换右侧面板、展开折叠、开 popover 不算一步。面板用 Esc 关：先退出回放，再退出铺满，面板里是派出去的活时先回到它的对话，最后关面板。
- 删除了的东西从返回记录里去掉（`AppStore.leave`）。

<a id="interaction"></a>
## 交互

- 窗口里的命令在菜单栏都有对应项，不适用时禁用，不隐藏（[`JanusCommands`](../../frontend/macos/Sources/JanusShell/Commands.swift)）。
- **快捷键只写在一张表里**（[`Shortcut`](../../frontend/macos/Sources/JanusState/Shortcuts.swift)），菜单、页面和「设置 › 通用 › 全部快捷键」都读它。写在别处的能用，但用户查不到；哪些不进表写在它的注释里。
- 审批的快捷键（⌘↩ 选建议的回答，⌘⌫ 拒绝）只在审批停在输入框上方、输入框空着时有效，不抢输入框的键。单按 ↩ 不回答任何请求，Esc 不拒绝。
- 关掉最后一个窗口不退出，只收起 Dock 图标，留菜单栏图标。它的菜单只放不开窗口就想看、想做的（收件箱、几件在干活、更新、退出），别的进窗口做。
- 窗口里的提示（`Toast`）一句话说操作的结果或现在不能做的原因，几秒后消失，从右上角出，不放在窗口底部挡住人正在操作的地方。做的事能撤销时，提示带「撤销」，同时能用 ⌘Z，提示消失了也撤得回来。
- 一个窗口只有一份撤销记录，不管在哪里做的，⌘Z 都先撤最近的一件，一次一件（[`UndoManager.addStep`](../../frontend/macos/Sources/JanusBase/UndoStep.swift)）。撤了也看不到变化的不留在里面：离开那一处、收起它或者打开设置时去掉。
- 没有内容的区域不显示。次要信息放进悬停、右侧面板或折叠里，一次点按能看到全部。
- 只有图标的控件、隐藏了标签的输入框，都给 VoiceOver 留文字；状态不只靠颜色。
- 动效只有 `Motion.quick` 一种，换页面不加动效；折叠、展开和列表增减立即到位，只有箭头转动，否则淡出的行会和滑上来的行叠在一起；系统开了「减弱动态效果」时不动。

<a id="design_tokens"></a>
## 颜色与字体

- 颜色、字号、圆角只用 [`Theme.swift`](../../frontend/macos/Sources/JanusDesign/Theme.swift) 里的，深浅两种外观的值也只写在那里。图标另有一组尺寸（`IconSize`），不和文字共用。
- 最浅的一档文字（`faint`）只用在窗口、页面和卡片的底色上，对比度不低于 4.5。选中的行、标签这类更深的底上改用 `faint(on:)`。
- 要读的长文字（回复、文档、简报、交付报告）用同一套行距、段距和行宽（`Reading`），按中文定：行距比英文宽，标题靠近下文、远离上文，不加分隔线。文字有最大行宽，表格、代码和图片可以用满栏宽。正在写的回复和写完的排版必须相同，否则写完那一刻会跳。
- 界面是灰阶的，**颜色只属于人**：每位数字员工一种，由服务端给。例外只有「等你」的橙红、改动的增删、代码的高亮，和强调色：标出主要操作，以及「N 新」这种你还没看过的数量。进行中、完成、失败靠文字和形状区分，不靠颜色。
- **代码只由 [`CodeColors`](../../frontend/macos/Sources/JanusDesign/CodeColors.swift) 上色**，不用第三方库：规则是一份两个应用共用的表（[`languages.json`](../../frontend/macos/Sources/JanusDesign/CodeLanguages/languages.json)，格式写在 [`CodeLanguage`](../../frontend/macos/Sources/JanusDesign/CodeLanguage.swift)），各自逐行读，所以正在写的回复每次只算新的几行。不认识的语言、太长的行和太大的文字不上色。表改了，两边的样例 [`code_marks.txt`](../../backend/testdata/code_marks.txt) 一起改。
- 层次靠底色和细线，列表里的上下级靠字号、字重和缩进，挂在一条下面的再加一条竖线；只有浮在页面上面的东西有阴影；页面里不套卡片，一段内容是一个标题加几行。
- 一处只有一个 `.primary` 按钮。禁用的控件换颜色，不调成半透明：字和底一起变淡，两样都看不清。

<a id="errors"></a>
## 出错

错误都是一个 `Problem`：发生了什么、该做什么、去哪里做，由服务端写好。应用只排版，不解读原话，也不把错误原文放进提示里。

- 一律经 [`AppStore.fail`](../../frontend/macos/Sources/JanusState/Problems.swift) 或 `ProblemNote`。做一件事失败出卡片，不自动消失，人要时间读；表单开着时显示在表单里，窗口上的卡片这时点不到。
- 属于某个对象的失败挨着它显示。整页或一块读不出来，就在原处写问题和「重试」（[`LoadableView`](../../frontend/macos/Sources/JanusDesign/Async.swift)），不一直转圈，也不当成空的。
- 随事件流自动重读的，失败时留着读过的内容；同一个失败被关掉后，读成功之前不再出现，否则每来一个事件弹一次。和服务断开时只说一次断开。

<a id="settings"></a>
## 设置

- 设置放在它影响的地方。关于整个应用或一个对象整体的（语言、权限、名字、模型、连接、隐私）放进「设置」的某一栏，没有合适的就新开一栏，不另做设置弹窗。和某个功能连在一起的，留在那个功能的页面上，挨着它影响的东西，例如简报的时间在简报页。
- 设置页用同一组部件（[`SettingsPage`](../../frontend/macos/Sources/JanusDesign/SettingsPage.swift)）。标题、说明、行和控件从同一条左边线开始，标题靠字号和间距区分；有上下级才缩进。靠缩进分层，没有标题的页和有标题的页会对不齐。

<a id="session_window"></a>
## 会话的滚动

会话（[`SessionScroll`](../../frontend/macos/Sources/JanusSession/SessionScroll.swift)）要同时做到打开快、更新不卡、不抢用户的位置：

- **只建一段行**：只建最新一批，更早的按批往上加（`SessionWindow`）。不用惰性列表：行高差得很远，估出来的高度不准，停在底部时滚动条会跳。也不全建：几百行的会话，每次更新都要卡一下。
- **一轮很长时，服务端也只发最新的一段**（[`leave_out`](../../backend/crates/janus-view/src/older.rs)）：视图每次更新都整份重读，几千行就是几 MB，一秒好几次。更早的用同一句「显示更早的」去要。往上翻着时，要的视图从已有的那行起，正在读的不会被拿走（[`readFrom`](../../frontend/macos/Sources/JanusState/RecordModel.swift)）。Windows 一样。
- **管家的对话也只建一段**：开着就是一周的长回复，全建要卡几秒。它没有「显示更早的」，快滚到顶时自动往上加（`StewardWindow`），读的地方不动。
- **滚到哪里只由滚动视图自己记，两种对话共用 [`ThreadScroll`](../../frontend/macos/Sources/JanusDesign/ThreadScroll.swift)**：上面加进内容或某一块变高时，在内容变高的那次布局里，从当时的位置往下挪同样多。`ScrollPosition` 和 `scrollTo` 不能用：SwiftUI 把要去的绝对位置排进主队列，过一会儿才滚，手指在这之间滑的一步会被盖掉。`defaultScrollAnchor(.bottom)` 也不能用：离开末尾一点就不管了，这时上面加进的行会把读的地方整段推走。
- **跟随最新**：停在末尾时跟到底，往上翻了就不动。只有用户自己的滚动能离开末尾；新内容、窗口大小变化都不算，否则输出一多就停止跟随。发消息和点「回到最新」恢复跟随。
- **往上翻着时，正在看的内容不收**：做完的一轮、不再是最新的长回复，都等回到最新一行才收起来（[`hold`](../../frontend/macos/Sources/JanusState/RecordModel.swift)）。立刻收的话，读的地方会整段消失。Windows 一样。
- 改这里先跑 `SessionScrollTests` 和 `StewardConversationTests`，旁边有负载时多跑几遍，再在真实窗口里试：滑动碰上加内容的先后，每次都不同。

<a id="constraints"></a>
## SwiftUI 约束

- **窗口、sheet、popover 的最小尺寸由根给出**，不交给内容。SwiftUI 按零宽问最小尺寸，按内容定高的长文字会一字一行，把窗口撑得比屏幕还高。根只在 `Layout.swift`、`SheetRouter` 和 `PopoverBody` 里做，`PageLayoutTests` 逐个量。
- **会话上方和输入框上方高度会变的内容用 [`Yielding`](../../frontend/macos/Sources/JanusDesign/Layout.swift) 包起来**，放不下时在原地滚动。否则一个带长 diff 的审批会把标题和输入框挤出窗口。等用户决定的那张卡先占高度，别的让给它：要批准什么和按钮必须看得见。
- **输入法正在组合时不写回文字、不发送**（`ComposerField`）。重绘用旧草稿覆盖候选字，就会吞字。
- **持续的动画交给 Core Animation**（`PulseView`），不逐帧驱动 SwiftUI：每一帧都要走一遍整个窗口。
- **指针移上去用 [`onPointer`](../../frontend/macos/Sources/JanusDesign/Pointer.swift)，不用 `onHover`。** 窗口里只要有一个 `onHover`，滚动的每一步 SwiftUI 都会把整个窗口的视图重问一遍指针在哪。每个窗口、表单和弹出层由 `janusLook()` 统一跟踪一次指针，视图只登记自己在哪，所以不经过 `janusLook()` 的根视图里它不起作用。指针停着时，应用每次排好版再看一次。代价是它不知道谁盖着谁：盖在别的内容上面、自己又占一块地方的视图要加 `overOthers()`。
- **懒列表的行里，`NSView` 挂在 `overlay` 或 `background` 上，不直接排进去。** 只要有一行直接排了一个，SwiftUI 就不再留着滑出去的行，滑回来全部重做。
- **自己占一块地方滚动的视图加 [`fillsRoom`](../../frontend/macos/Sources/JanusDesign/Layout.swift)。** 外层的大小依赖里面的内容时，滚动的每一步 SwiftUI 都会把整个窗口核对一遍，压在设置下面的页面也算。代价是它不再随内容变高，弹窗里按内容定高的不能加。
- **懒加载列表里 `ForEach` 的每一项固定是一个视图**，要分层就先铺平，用 `switch` 分情况的外面包一层。一项有几个视图不固定时，列表为了数清楚，会把几千行全部建出来。很长的纯文字行几行合成一块直接画（[`DiffLines`](../../frontend/macos/Sources/JanusSession/DiffLines.swift)），键盘和读屏要自己补上。
- **画很多行的视图不读高频变化的状态**，每一行也不遍历整份事件。输入框是单独的视图，打字不重算对话。
- **交给每一行的大块数据按「是不是同一份」比较**（[`Served.Record`](../../frontend/macos/Sources/JanusWire/ServedRecord.swift)）。SwiftUI 会比较视图的每个字段：照内容比，每来一个事件，每一行都把整个会话的数据走一遍。
- **被盖住的页面不用 `allowsHitTesting(false)` 关掉点击。** 它一变，SwiftUI 就把下面整页走一遍。上面的视图有不透明的底色、铺满了，点击本来就到不了下面。
- **Agent 写的文字用 [`ReadingFont`](../../frontend/macos/Sources/JanusDesign/Theme.swift)**，不用系统字体加语言标记：那样每排一段都要重新找一次中文字体，比排字本身慢几倍。它的中文字体写明在回退列表里。
- 会话里的文字用 `selectable()`：可选中的文字排版慢约三倍，它等指针移上去才打开选择。
- `.task` 不挂在可能为空的 `Group` 上：空视图不会出现，任务也就不会执行。
- 数字写进界面用 `Text(verbatim:)`，否则 SwiftUI 按地区加千位分隔符，编号会变成「#1,295」。
