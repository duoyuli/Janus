# ADR：管家读本机的日历、提醒事项和备忘录，只走 macOS 的授权

- 状态：已采纳（accepted），记录于 2026-12-06。第 1 条里的「永远不读」已随 [ADR：管家去掉「永远不读」](20261207-steward_no_never_read.md) 删掉。
- 相关文档：[管家：日历、提醒事项和备忘录](../domains/20261206-steward_sources.md#apple_apps)、[管家：连接器](../domains/20261206-steward_sources.md#connectors)、[安全边界：管家读本机的应用](../operations/20261206-security_steward.md#steward_apple_apps)、[ADR：管家的连接器走远程 MCP](20261206-steward_connectors.md)。

## 背景

用户想让管家读本机苹果自带应用里记下的东西。第一轮调研列了三条路：直接读应用的数据库、走 macOS 的授权接口、让用户导出。用户的反馈（2026-12-06）：

> 不要出现直接读数据库这么野的路子，这样会容易让用户失去信任的。尽可能还是要走苹果授权这一套，就是弹出权限让用户去确认。

> 读系统通知，这个保留有几个红线要划一下：第一，不要读用户的通讯录。第二，不要读短信。第三，不要读照片。

> 先去做一下读日历提醒事项。备忘录这三个事情就是也都做成功能按钮，让用户可以自己去添加

苹果给第三方应用的接口是这样的：

- 日历和提醒事项有 EventKit。第一次请求时 macOS 弹框，文案取发起请求的应用 `Info.plist` 里的说明。
- 备忘录没有读取的框架，只能发 Apple Events 给「备忘录」应用。第一次发送时 macOS 弹出「自动化」的授权框。加了密码的备忘录读不到正文。
- Janus 的服务（`janus-server`）是 Janus.app 启动的子进程，macOS 把它和它启动的程序发出的请求都算在 Janus.app 头上（responsible process）。

## 决策

1. **三个都是管家的连接器预设。** 预设名是 `calendar`、`reminders`、`notes`，在「添加」菜单里和系统通知放在一起，由用户自己加。传输是 `apple`，登录方式是 `system`。卡片、读什么、跳过的、永远不读、预览和收集的节奏都和别的连接器一样。
2. **只走 macOS 的授权。**
   - 日历和提醒事项用 EventKit 的完全访问（`requestFullAccessToEvents`、`requestFullAccessToReminders`）。
   - 备忘录用 Apple Events，先用 `AEDeterminePermissionToAutomateTarget` 问能不能发；读的时候用 Scripting Bridge 取标题、文件夹、修改时间和纯文本。
   - 不读任何应用的数据库或文件，不要求完全磁盘访问。
3. **macOS 只在用户点按钮时问。** 「允许访问」一步先说明，用户点「允许 Janus 读…」，服务才让 macOS 问。被拒绝后 macOS 不会再弹框：表单说去系统设置的哪一栏打开，给出打开系统设置的按钮和「再检查一次」。
4. **读取由随应用打包的 `janus-apple` 做。**
   - 它是 Swift 写的命令行程序，放在 `Janus.app/Contents/MacOS/`，和应用用同一个签名。服务按需运行它，它在标准输出回一个 JSON 对象。
   - 它的主 bundle 就是 Janus.app，所以弹框写的是 Janus 和 `Info.plist` 里的说明（`NSCalendarsFullAccessUsageDescription`、`NSRemindersFullAccessUsageDescription`、`NSAppleEventsUsageDescription`）。
   - 它只读：不建、不改、不删日程、提醒和备忘录，也不回复邀请。
   - 测试用 `JANUS_APPLE_HELPER` 指向替身 `backend/tests/fixtures/fake_apple.py`。
5. **不存登录。** 授权留在 macOS 里，信息源没有登录文件，卡片上没有「退出登录」。用户在系统设置里收回授权后，下一次收集报「需要允许」，收进的条目留着。
6. **读得窄。**
   - 日历：过去一天到之后两周的日程，重复的日程每次发生各算一条。默认跳过拒绝了的邀请、订阅的日历、生日和节假日。参加的人只记人数和组织者的名字（取自日程本身）。
   - 提醒事项：没完成的，加上最近 7 天完成的。
   - 备忘录：上次收集以来改过的，第一次往前 7 天，每次最多 50 条。加了密码的和「最近删除」里的不读，空的默认跳过。
7. **红线。** 管家不读通讯录、短信（信息）和照片，用任何方式都不读。日历的参加人不经过通讯录去查，`janus-apple` 不调用通讯录和照片的接口。系统通知里这三个应用的通知同样不读，见 [ADR：管家不读通讯录、短信和照片](20261206-steward_red_lines.md)。

## 取舍

- **不在 Rust 里直接调 EventKit。** 用 `objc2` 系列的绑定也能做，但服务端会第一次出现 `unsafe` 代码，备忘录的 Apple Events 也要另写。Swift 调这些框架是苹果的正路，程序只有一个文件。
- **不用 `osascript` 读日历和提醒事项。** AppleScript 也能读，但重复的日程不会展开，提醒事项很慢。弹框写的还是「控制“日历”」，比 EventKit 的「访问你的日历」更让人不安。
- **备忘录的弹框说「控制」。** 这是 macOS 对所有 Apple Events 的统一说法，Janus 改不了。表单和说明文案写明 Janus 只读。
- **读备忘录时打开「备忘录」应用。** Apple Events 要求它在运行。`janus-apple` 在后台把它打开、不切到前台，用完不退出。所以备忘录每 15 分钟收一次，日历和提醒事项每 5 分钟。
- **`NSAppleEventsUsageDescription` 是整个应用一份。** Janus 启动的 Agent 控制别的应用时，macOS 也显示这句话，所以说明写成通用的：管家读备忘录，Agent 可能按任务控制别的应用。
- **源码运行的服务读不到。** 它不在 Janus.app 里，macOS 找不到说明文案。开发时用 `swift build` 构建 `janus-apple`，再把 `JANUS_APPLE_HELPER` 设成它；弹框会算在终端头上。

## 后果

- 扩大了信任边界：Janus 能读用户的日程、提醒和备忘录，内容按管家的规则发给用户配置的模型。每个都要用户在 Janus 里点一次、在 macOS 的弹框里再点一次。
- 安装包多一个程序 `janus-apple`。打包脚本复制并签名，发布流程检查它是 arm64。
- `Info.plist` 多三条用途说明，中英文都有。
