# macOS 应用的新手引导和演示

本文记录 macOS 应用帮新用户上手的两样东西：第一次打开时的新手引导，以及「观看演示」的回放。引导里交给 Agent 的那句话由服务端写好，见 [HTTP API：设置对象](../interfaces/20261031-http_api.md#setup)；演示的录像怎样录见[端到端测试](../operations/20261206-e2e_tests.md#tour)；其他页面见 [macOS 应用的页面](20261206-macos_screens.md)和 [macOS 应用的设置](20261217-macos_settings.md)。

<a id="guide"></a>
## 新手引导

新装的 Janus 第一次打开时，弹出一个表单 sheet（`GuideSheet`，`JanusShell/GuideSheet.swift`；状态在 `JanusState/Guide.swift` 的 `Guide`，由 `AppStore.guide` 持有），只有一页。最上面是「先看看 Janus 怎么干活」和「观看演示」，点了关上引导、开始[演示](#tour)；下面是配置：找一个这台 Mac 上的 Agent（终端里的 Claude Code 或 Codex），把服务端写好的一句话发给它，照它说的做。这句话是 [`GET /api/setup`](../interfaces/20261031-http_api.md#setup) 的 `byAgent.prompt`（「帮我配置 Janus。先运行 `<这个 Janus 的完整路径> guide` 看说明，照说明做。」，见[命令行：入口](../interfaces/20261205-cli.md#entry)），引导用等宽字照写、能选中。下面一行小字说配置时保持 Janus 开着、自己配去「设置 › 数字员工」、再看这一页去「设置 › 通用 › 新手引导」。底栏左边「自己来配」关上引导，右边「复制这句话」（↩）复制并关上，提示「已复制，粘贴给你的 Agent」；Esc 等于「自己来配」。

- **在引导里换语言**：新装的 Janus 第一次打开就是引导，这时用户还没找到设置，所以标题右边是「中文 / English」两段的切换（`GuideLanguage`），和「设置 › 通用 › 语言」是同一个选择（`AppStore.chooseLanguage`），选了立即生效：界面换语言，应用告诉服务端并重读设置，那句话也换成这种语言。「跟随系统」时显示它实际用的那种语言。
- **什么时候自己弹出**：连上服务、读到设置后（`AppStore.openGuideIfNew`），本机没看过引导、而且服务端说还有没做完的步骤时才弹出；已经配好的 Janus（从没有引导的版本升级上来）不弹，并直接记成看过。同一次启动弹出了 [macOS 权限](20261031-frontend.md#macos_permissions)检查时，引导等它关上再弹。关上就记成看过（本机的 `janus.guideSeen`），之后不再自己弹出。
- **让 Agent 来配置**：引导关上以后，团队页顶上的「开始使用 Janus」进度条（`GetStartedBar`，读 `GET /api/setup` 的 `getStarted`，文字和完成与否都是服务端的）和「设置 › Agent」各有一个「让 Agent 来配置」（`JanusSettings/AgentSetupButton.swift`），弹出同一句话（`AgentSetupLine`）和「复制」（`AppStore.copySetupLine`，和引导共用）。两处共用 `AgentsStore.agentSetupOpen`，记的是哪一处开着。
- **重新看一遍**：「设置 › 关于」的「新手引导 · 重新看一遍」和「帮助 › 新手引导」关掉设置，打开引导（`AppStore.replayGuide`）。

<a id="tour"></a>
## 演示

「观看演示」用一份录好的演示数据，在应用自己的页面上走一遍 Janus 的主流程：管家记下的一条跟进派给团队，负责人拆解、数字员工干活和独立验证，负责人问用户一个问题，交付进收件箱，用户验收。演示不连服务端、不连模型，也不改用户自己的任何东西。实现在 `JanusState/TourSteps.swift`（步骤）、`JanusShell/Tour.swift`（流程：在录像上组装一套自己的 store）、`JanusState/TourTape.swift`（录像和回放）、`JanusShell/TourOverlay.swift`（遮罩和卡片）、`JanusState/TourSpot.swift`（页面元素标出自己，各功能模块都用）。

- **入口**：引导页上的「观看演示」、「帮助 › 观看演示」、还没有团队时团队页和收件箱空状态里的「先看一次演示」「看一次演示」（`AppStores.startTour`）。演示不自己开始。开始时关掉设置和引导。
- **步骤**：开头一步，三章各三步（管家记下你说的事、团队把它做完、你在收件箱里拍板），结尾一步（`TourStep.all`）。每章有一步要用户亲手点：「派给 <团队>」再「派出」、在负责人的提问里选一项再「提交」、点收件箱里交付的那一项和「验收」。这几步只让点亮的地方接受点按，卡片上不给「下一步」；其他步骤点「下一步」。卡片的标题写第几章和本章第几步，右上角一直标着「演示数据」，「退出演示」随时回到原来的页面。结尾「再看一遍」从头开始，「开始配置」关上演示并打开引导。
- **录像**：`frontend/macos/Sources/JanusState/Tour/tour-<zh|en>.json`，由 [`just tour`](../operations/20261206-e2e_tests.md#tour) 录。录像按时刻分帧（开始、拆解后、干活中、提问时、交付后、验收后），每帧记下应用在那个时刻读过的每个 GET 接口和服务端的回答，同样的回答只存一份。用户界面的语言有对应的录像就放它，没有就放另一种语言的。
- **回放**：演示用自己的 `AppStore`，它的 `API(replay:)` 不发请求：GET 从当前帧回答，这一帧没读过的路径用之前最近一帧的回答，再没有就用之后第一次读到的，从没读过的回 `{}`；写操作不发出，只告诉 `Tour` 用户点了什么，由它进入下一步；事件流在换帧时收到 `lagged`，页面照常重读。回答里的时间（落在毫秒时间戳范围内的数）按「现在减去这一帧录下的时刻」平移，所以「3 分钟前」、会话已工作多久这类应用自己算的时间读起来和录的时候一样。演示期间不发系统通知，不同步头像。
- **指着什么**：步骤指着的界面元素用 `tourSpot` 标出自己（侧栏、跟进那一行和它的「派给」按钮、右栏的子任务、会话、提问卡片、收件箱里这个任务的那一项、「验收」按钮），把自己在窗口里看得见的那部分报给 `TourStage`；滚出视野的部分不算。侧栏和主栏各盖一层遮罩（`TourLayer`），挖出目标所在的位置并描边，卡片放在目标旁边放得下的一侧，放不下就居中。目标一时没有出现时，等点按的步骤也给出「下一步」，不会卡住。
- **端到端场景**：`tour`（`frontend/macos/e2e/scenarios/tour.py`）逐步核对每一步指着的东西在屏幕上、卡片的文字、点按推进到下一步，以及演示结束后用户自己的任务和团队没变。
