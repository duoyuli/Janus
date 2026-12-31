# Artifacts

Artifact 是 Agent 交给用户的一页 HTML：报告、图表、交互原型，或要用户填的表单。Agent 用工具发布，应用在用户的浏览器里打开；用户在页面上写评论、填表单，攒好后一次发回，成为会话里的一条消息。为什么放在浏览器里、为什么这样评论，见[决策：Artifact](../decisions/20261223-artifacts.md)；页面的脚本和地址能碰到什么，见[安全边界](../operations/20261031-security.md)。

<a id="who_publishes"></a>
## 谁能发布

- 只有直接和用户打交道的会话：任务的负责人（[`tools`](../../backend/crates/janus-runs/src/lib.rs)），对话和值班（[`SoloKind::tools`](../../backend/crates/janus-model/src/record/mod.rs)）。
- 协作者把页面写进工作目录，由负责人发布。这样用户在页面上说的话只有一个去处：对整个目标负责的那一位。
- 除了 Agent，只有 Janus 自己发布一种页面，见[没解决的问题那一页](#issues_page)。

<a id="storage"></a>
## 版本

- 每次发布是一个新版本，写好后不再改，读的人要么看到完整的一版，要么看不到（[`artifacts::publish`](../../backend/crates/janus-library/src/artifacts/mod.rs)）。
- 出新版本要写明是在哪一版上改的（`base_version`）。它不是最新的，或同时有人先发了一版，就整次退回，谁都不会盖掉别人的修改。
- 新版本只给改了的文件，或只给几处文字替换，其余从上一版带过来。和上一版完全一样也退回：多半是修改没有传进来，存下来会让 Agent 以为改好了。
- 退回时不写文件、不记事件，理由写成 Agent 能照着改的话。
- 文件随调用传，或用 `from` 从会话的工作目录读。`from` 只读工作目录里不隐藏的普通文件，解析链接后仍要在里面（[`artifacts::source`](../../backend/crates/janus-library/src/artifacts/mod.rs)）。
- 版本存在这条记录自己的数据目录里，删除任务或对话时一起删，没有单独的删除。

<a id="page_frame"></a>
## 外壳和页面

地址打开的是 Janus 的外壳（[`shell`](../../backend/src/api/artifacts.rs)），Agent 的页面在它里面的沙箱 `<iframe>`。

- 页面读不到外壳，也碰不到 Janus。服务 HTML 时放进去的一段脚本（[`bridge.js`](../../backend/crates/janus-assets/artifact_frame/bridge.js)）和外壳（[`shell.js`](../../backend/crates/janus-assets/artifact_frame/shell.js)）只用 `postMessage` 来往，存下的文件不变。
- 页面能用的只有三样：交表单、交一份数据、存自己的状态。用法写在 `publish_artifact` 的工具说明里（[`ArtifactTool::definition`](../../backend/crates/janus-session/src/artifact_tool/mod.rs)），改了外壳要一起改那里。
- 每一版一个地址、一把钥匙，由本机令牌派生，重启后不变。页面只知道自己这一版的，别的版本的地址只有外壳知道。
- 应用只拿最新一版的地址，看以前的版本在外壳里切换。外壳在用户回到标签页时才问一次有没有新版本，不定时查，也不自动跳走。
- 没发出的评论和页面存的状态都在浏览器里，每版各一份：在旧版上的操作不会盖掉新版的，新版从前一版存下的接着用。
- Agent 每发布一版，应用就在浏览器里打开一次（[`AppStore.openArtifact`](../../frontend/macos/Sources/JanusState/Artifacts.swift)）。应用没开着时错过的不补开；Janus 自己发布的不自动打开。

<a id="page_kit"></a>
## 写页面用的库、模板和检查

Agent 从空白写一页又慢又容易难看，从网上加载的库断网就空着。这些都在 `janus-artifact-kit` 包（[`lib.rs`](../../backend/crates/janus-artifact-kit/src/lib.rs)），它不认识会话、记录和设置，以后可以给别的工具用。

- **库**：页面写相对地址 `_lib/<名字>`，不联网、在别的设备上也能加载（[`libs`](../../backend/crates/janus-artifact-kit/src/libs.rs)）。页面自己的文件里有同名的，用页面自己的。
- **名字是约定**：存下的页面一直用它，所以名字不改、不删；新版本不兼容时用新名字放在旧的旁边。`page.css` 只加不改。
- **页面离开 Janus 时**，一起带走的库由 [`libs::used`](../../backend/crates/janus-artifact-kit/src/libs.rs) 从页面的文字里找出来，放进页面旁边的 `_lib/`，地址不用改；脚本也可以直接放进 HTML。
- **指南按需读**：`read_artifact` 的 `guide` 给指南、模板和每个库的例子，工具说明里只提一句。加一个库或模板，要同时写进两种语言的指南，测试会查。
- **自检在发布之后**：看的是存下的整整一版，发现的问题写在发布的回答里（[`check`](../../backend/crates/janus-artifact-kit/src/check.rs)），由 Agent 改好再发一版。有问题也照常发布，因为检查读的是文字，可能看错，不该挡住用户。
- 模板只做展示和收回答，不放页面做不到的事。

<a id="comments"></a>
## 评论和表单

- 先列在外壳的「待发送」里，用户点「发给 Agent」才一起发出。页面自己发不了：请求要来自外壳。
- 发给这条记录的主会话，不看是谁发布的（[`Sessions::artifact_comments`](../../backend/crates/janus-session/src/artifact_tool/mod.rs)）。之后和用户在对话里打字一样，会话关着时先恢复。
- 消息写明是哪一版。用户看的不是最新一版时，同时写明最新的是哪一版。

<a id="other_devices"></a>
## 在别的设备上打开

手机和别的电脑连得到这台 Mac 时，打开链接就能看，不配对也不登录。

- 这些设备连的是另一个监听，上面只有 Artifact 的页面（[`other_devices.rs`](../../backend/src/api/other_devices.rs)），Janus 的其他接口在那里没有路由。
- 只能看，不能评论。能不能评论只在 [`CameFrom::may_comment`](../../backend/crates/janus-access/src/other_devices.rs) 判断一次，外壳显示什么、服务端收不收都按它。
- 链接就是权限：拿到一版的链接，就能看这个 Artifact 的每一版。链接只在这台 Mac 上拿得到。
- 默认打开，在「设置 › 通用」关掉后立即生效。Windows 上还没有这项，见[网络边界](../operations/20261206-security_network.md#other_devices)。

<a id="issues_page"></a>
## 没解决的问题那一页

团队的任务交付时，还有没解决的问题、没做成的子任务或已知缺口，Janus 就在交付前把它们列成一页，让用户逐条回复（[`Runs::publish_issues_page`](../../backend/crates/janus-runs/src/orchestrator/issues_page.rs)）。它走同样的存储、外壳和评论，不同的是：

- 内容照原文写进模板，不经 Agent 改写；负责人只能读，不能给它发新版本。
- 一个任务只有一个，之后的交付还有问题时出新版本。发布不成也照常交付。
- 它不是成果：不拿去挑错，也不算负责人做过事（[`Event::published_work`](../../backend/crates/janus-model/src/record/log.rs)）。
- 用户的回复只是给负责人的一条消息，不改问题的状态，也不触发合并。
