# Artifacts

Artifact 是 Agent 交给用户的一页 HTML：报告、图表、交互原型，或要用户填的表单。Agent 用工具发布，应用在用户的浏览器里打开；用户在页面上写评论、填表单，发回去成为会话里的一条消息，Agent 在评论下面回答。为什么放在浏览器里、为什么这样评论，见[决策：Artifact](../decisions/20261223-artifacts.md)；页面的脚本和地址能碰到什么，见[安全边界](../operations/20261031-security.md)。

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

地址打开的是 Janus 的外壳（[`shell`](../../backend/src/api/artifacts/mod.rs)），Agent 的页面在它里面的沙箱 `<iframe>`，占满整个窗口。外壳只在右下角浮着一条工具条，能收起来，不挡住下面的内容。外壳的界面照 magpie 做，它的许可声明在 [`LICENSE-magpie`](../../backend/crates/janus-assets/artifact_frame/LICENSE-magpie)。

- 页面读不到外壳，也碰不到 Janus。服务 HTML 时放进去的一段脚本（[`bridge.js`](../../backend/crates/janus-assets/artifact_frame/bridge.js)）和外壳（[`shell.js`](../../backend/crates/janus-assets/artifact_frame/shell.js)）只用 `postMessage` 来往，存下的文件不变。
- 页面能用的只有三样：交表单、交一份数据、存自己的状态。用法写在 `publish_artifact` 的工具说明和指南里（[`ArtifactTool::definition`](../../backend/crates/janus-session/src/artifact_tool/mod.rs)），改了外壳要一起改这两处。
- 每一版一个地址、一把钥匙，由本机令牌派生，重启后不变。页面只知道自己这一版的，别的版本的地址只有外壳知道。
- 应用只拿最新一版的地址，看以前的版本在外壳里切换。
- 外壳开着时听一条流（[`live`](../../backend/src/api/artifacts/frame.rs)）：评论、处理的进展和版本一变就收到，不定时查。正在看最新一版的，有新版就原地换过去，滚动位置、正在写的评论和页面里填了一半的字段都留着；看着旧版的不跳走，只写明最新的是哪一版。标签页切到后台时断开，回来再连。
- Agent 每发布一版，应用就在浏览器里打开一次（Mac 的 [`AppStore.openPublished`](../../frontend/macos/Sources/JanusState/Artifacts.swift)，Windows 的 [`Artifacts.cs`](../../frontend/windows/src/Janus.State/Artifacts.cs)）。最新一版正开在用户面前时不再打开，它自己会换成新版。应用没开着时错过的不补开；Janus 自己发布的不自动打开。
- 页面存的状态在浏览器里，每版各一份：在旧版上的操作不会盖掉新版的，新版从前一版存下的接着用。

<a id="page_kit"></a>
## 写页面用的库、模板和检查

Agent 从空白写一页又慢又容易难看，从网上加载的库断网就空着。这些都在 `janus-artifact-kit` 包（[`lib.rs`](../../backend/crates/janus-artifact-kit/src/lib.rs)），它不认识会话、记录和设置，以后可以给别的工具用。

- **库**：页面写相对地址 `_lib/<名字>`，不联网、在别的设备上也能加载（[`libs`](../../backend/crates/janus-artifact-kit/src/libs.rs)）。页面自己的文件里有同名的，用页面自己的。
- **名字是约定**：存下的页面一直用它，所以名字不改、不删；新版本不兼容时用新名字放在旧的旁边。`page.css` 只加不改。
- **页面离开 Janus 时**，一起带走的库由 [`libs::used`](../../backend/crates/janus-artifact-kit/src/libs.rs) 从页面的文字里找出来：导出 ZIP 时放进页面旁边的 `_lib/`，地址不用改；导出 HTML 时放进页面里（[`one_html`](../../backend/crates/janus-library/src/artifacts/looks.rs)）。许可证一起带着，断网直接打开也能画。
- **指南按需读**：`read_artifact` 的 `guide` 给指南、模板和每个库的例子，工具说明里只提一句。加一个库或模板，要同时写进两种语言的指南，测试会查。
- **自检在发布之后**：看的是存下的整整一版，发现的问题写在发布的回答里（[`check`](../../backend/crates/janus-artifact-kit/src/check.rs)），由 Agent 改好再发一版。有问题也照常发布，因为检查读的是文字，可能看错，不该挡住用户。
- 模板只做展示和收回答，不放页面做不到的事。

<a id="comments"></a>
## 评论和表单

一条评论是一串话，有自己的编号，就是图钉上的数字。它写在页面的一处、框出的一块，或者整个页面上，用户和 Agent 都能接着写。

- 评论存在服务端，和这个 Artifact 的版本放在一起（[`Desk`](../../backend/crates/janus-library/src/artifacts/comments.rs)），换个浏览器也在，删除任务或对话时一起删。没写完的字和表单先留在浏览器里，表单发出时才存。
- 写好的可以立刻发，也可以攒着，再一次发出全部没发的。页面自己发不了：表单先列在评论里等用户发，请求要来自外壳。
- 发给这条记录的主会话，不看是谁发布的（[`Sessions::artifact_message`](../../backend/crates/janus-session/src/artifact_tool/mod.rs)）。之后和用户在对话里打字一样，会话关着时先恢复。消息写明是哪一版，不是最新一版时同时写明最新的是哪一版。
- Agent 按编号回答，用 `publish_artifact` 的 `replies`：可以和新版本一起，也可以只回答；回答时能标为已解决。只有它读到的才算回答了：用户写了还没发的仍然等着发，发了还在排队的仍然等着处理，标为已解决也不会收起。回答排在它还没收到的话前面，读起来就不会像在答那几句（[`Thread::answer_goes`](../../backend/crates/janus-library/src/artifacts/comments.rs)）。用户再写一句或改了字，已解决的就重新打开。
- 等着、正在处理、没处理成、处理完了没有回答，都从会话的事件推出，不另存（[`Sessions::comments_heard`](../../backend/crates/janus-session/src/artifact_tool/mod.rs)）。后两种可以再发一次。
- 评论的规则不知道发给谁：怎样送到、进展如何，都经 [`Reader`](../../backend/crates/janus-library/src/artifacts/comments.rs) 这个接口问，Janus 的实现是 [`PageReader`](../../backend/crates/janus-holding/src/page_reader.rs)。

<a id="comments_by_version"></a>
### 在哪一版上显示

页面改了以后，旧评论指的地方可能已经不在，所以每一版只显示和它有关的（[`Thread::shown_on`](../../backend/crates/janus-library/src/artifacts/comments.rs)）：

- 写下它的那一版，一直显示。
- 还等着回答的，在最新一版上也显示；回答过的，在回答时最新的那一版上显示，用户在那里核对改得对不对。
- 其余的收在「其他版本」里，点开时换到有它的那一版。

<a id="other_devices"></a>
## 在别的设备上打开

手机和别的电脑连得到这台 Mac 时，打开链接就能看，不配对也不登录。

- 这些设备连的是另一个监听，上面只有 Artifact 的页面（[`other_devices.rs`](../../backend/src/api/other_devices.rs)），Janus 的其他接口在那里没有路由。
- 只能看，不能评论，也看不到已有的评论。写评论、读评论、看源代码、对比和导出的路由只在这台 Mac 的监听上（[`this_mac`](../../backend/src/api/artifacts/frame.rs)），外壳也不给它们钥匙。
- 链接就是权限：拿到一版的链接，就能看这个 Artifact 的每一版。链接只在这台 Mac 上拿得到。
- 在 Mac 上一直能用，没有开关。这台 Mac 没连上网络、端口被占或被防火墙拦下时，拿链接的地方写着原因（[`OtherDevices::reach`](../../backend/crates/janus-access/src/other_devices.rs)）。Windows 上还没有这项，见[网络边界](../operations/20261206-security_network.md#other_devices)。

<a id="issues_page"></a>
## 没解决的问题那一页

团队的任务交付时，还有没解决的问题、没做成的子任务或已知缺口，Janus 就在交付前把它们列成一页，让用户逐条回复（[`Runs::publish_issues_page`](../../backend/crates/janus-runs/src/orchestrator/issues_page.rs)）。它走同样的存储、外壳和评论，不同的是：

- 内容照原文写进模板，不经 Agent 改写；负责人只能读，不能给它发新版本。
- 一个任务只有一个，之后的交付还有问题时出新版本。发布不成也照常交付。
- 它不是成果：不拿去挑错，也不算负责人做过事（[`Event::published_work`](../../backend/crates/janus-model/src/record/log.rs)）。
- 用户的回复只是给负责人的一条消息，不改问题的状态，也不触发合并。
