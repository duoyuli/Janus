# Artifacts

Artifact 是 Agent 交给用户看的一页 HTML：报告、图表、交互原型、对比表这类要看、要点的东西。Agent 用工具发布，Mac 应用随即在用户的浏览器里打开它，对话里在发布处出现一张卡片；用户也可以在应用的窗口里切换版本、写意见，意见作为消息回到发布它的会话。为什么这样做、页面的脚本为什么能运行，见 [ADR：Agent 发布 Artifacts](../decisions/20261209-agent_artifacts.md) 和 [ADR：Artifact 默认在浏览器里打开](../decisions/20261209-artifacts_in_browser.md)。

## 导航

- [谁能发布](#who_publishes)：改变哪些会话有这组工具时阅读。
- [存储与版本](#storage)：修改版本怎样存、限制和路径的规则时阅读。
- [工具](#artifact_tools)：修改 `publish_artifact`、`list_artifacts`、`read_artifact` 的行为时阅读。
- [对话里的卡片](#artifact_card)：修改卡片上写什么、怎样标出新版本时阅读。
- [打开页面](#viewer)：修改页面在浏览器和应用里怎样打开、何时自动打开时阅读。
- [意见](#feedback)：修改用户的意见怎样回到 Agent 时阅读。

<a id="who_publishes"></a>
## 谁能发布

`janus` 服务器上的每个调用者都有这组工具（`ArtifactTool`），只有整理团队记忆的负责人没有：

| 调用者 | 发布在哪个会话 |
| --- | --- |
| 对话（`Caller::Chat`、`Caller::Hiring`） | 对话的主会话 |
| 目标 Run 的负责人、值班 | 负责人的会话 |
| 协作者 | 它的子任务的会话（事件带任务） |

所以每个对话都有 `janus` 服务器；没有看板的对话只有这三个工具，见[对话是什么](20261120-chats.md#chat_model)。工具的参数和返回见[看板 MCP 工具](../interfaces/20261031-board_mcp.md#artifact_tools)。

<a id="storage"></a>
## 存储与版本

规则在 `backend/src/artifacts.rs`，存储在 Run 的数据目录（`RunDirs::artifacts`）：

```text
data/{runs|chats|loops}/<run id>/artifacts/<artifact>/v<n>/
    index.html                页面
    css/site.css …            它用到的文件
    .version.json             Janus 记下的这一版：标题、说明、文件和大小、时间
```

- **Artifact 的 id**：第一次发布时由 Janus 生成，`a` 加 16 位十六进制随机数。请求里的 id 不是这个形状就当作不存在，不会被当成路径。
- **版本**：每次发布是下一个版本，写好后不再改。版本先写进旁边的隐藏目录，再整个改名到 `v<n>`，读的人要么看到完整的一版、要么看不到；两次发布同时进行时，后改名的那次换下一个号。
- **文件**：随调用传进来（文本或 base64），Janus 不按 Agent 给的路径读本机文件。必须有 `index.html`；路径只能是普通的相对路径（每一段不为空、不是 `.` 或 `..`、不以 `.` 开头、没有反斜杠和控制字符），不分大小写不能重复。
- **限制**：单个文件不超过 16 MiB，一个版本不超过 64 MiB、255 个文件；标题最多 120 个字符，说明最多 600 个字符，多出的截掉。
- **删除**：删除对话或任务时随数据目录一起删除，没有单独删除的操作。

不合格的发布整次退回，不写文件、不记事件。

<a id="artifact_tools"></a>
## 工具

- `publish_artifact`：存成新版本，在发布的会话里记 `artifact.published`（`data` 是 `artifact`、`version`、`title`、`description`、`files`、`size`），返回 `<artifact> v<n>` 和文件列表，并告诉 Agent 怎样出新版本、意见会怎样回来。
- `list_artifacts`：这个 Run 里每个 Artifact 的最新版本，最近发布的在前。整个 Run 共用一份：协作者发布的，负责人也列得到。
- `read_artifact`：一个版本的一个文本文件，默认是最新版本的 `index.html`，用来在已发布的基础上修改。

`initialize` 的说明里，`publish_artifact` 一行先写什么时候用，再写做什么：Agent 开局只读到这几行，触发的场景写在前面它才想得起这个工具。

<a id="artifact_card"></a>
## 对话里的卡片

`artifact.published` 在发布它的会话里是一张卡片（`run_view` 的 `Line::Artifact`）：

| 字段 | 内容 |
| --- | --- |
| `title`、`description` | 这一版的标题和说明 |
| `meta` | `v1 · 2 个文件 · 2 KB` |
| `newest` | 这个 Artifact 现在的最新版本（视图按事件推出，`RunState::artifacts` 记着每次发布） |
| `status` | 有了更新的版本时写「已有新版本 v2」，否则没有 |

卡片上的「打开」在浏览器里打开这一版，「写意见」在应用的窗口里打开它。负责人在一轮里发布的 Artifact 在这一轮的交付卡片上代替结论，见[目标模式中的交付](20261031-goal_mode.md#delivery_in_goal_mode)。轮次的折叠行把发布记作「发布 Artifact N 次」，不算作用看板。

<a id="viewer"></a>
## 打开页面

每个版本有一个地址 `/artifact/<run>/<artifact>/<version>/<token>/index.html`，不要令牌就能打开，只开这一版，只在本机的浏览器里打得开。应用用 `GET /api/runs/{id}/artifacts/{artifact}/{version}/link` 拿到它，接在自己的服务地址后面。地址怎样派生、为什么只开这一版，见[安全边界：Artifacts](../operations/20261206-security_network.md#artifacts)。

- **发布后自动打开**：Agent 发布后，全局事件流的 `event` 通知带着 `artifact` 和 `version`，应用（`AppStore.openArtifact`）拿到地址就在系统浏览器里打开，每发布一版打开一次。应用没在运行时不打开，重新连上时不补开。
- **卡片的「打开」**：同样在浏览器里打开那一版。
- **「写意见」**：应用的 `ArtifactWindow`（`frontend/macos/Sources/Janus/UI/ArtifactViewer.swift`）一个 Artifact 一个窗口，再次打开时换到要看的版本。上方是版本选择（到 `newest` 为止）和「页面里的脚本会运行，也可能访问网络」，中间用 `WKWebView` 加载同一个地址，下方是写意见的输入框。网页视图用非持久的数据存储，不注册脚本消息处理；离开这一版的链接和新窗口交给系统浏览器；关上窗口时页面一起释放。

页面里的文件按相对路径引用：以 `/` 开头的路径会指到 Janus 的根目录，所以工具说明要求不以 `/` 开头。CDN 上的脚本和样式照常加载。打不开时写明原因和该怎么办：窗口里的写在页面的位置，浏览器那边的写在主窗口右上角。

Web 客户端不显示 Artifacts。

<a id="feedback"></a>
## 意见

窗口下方写的意见经 `POST /api/runs/{id}/artifacts/{artifact}/feedback` 交给服务端（`App::artifact_feedback`）。服务端找到这一版的 `artifact.published`，用 Run 的语言写成一条消息：

```text
关于你发布的 Artifact「季度报告」（a0123456789abcdef v1），用户的意见：
标题再大一点
```

再像 `message` 操作一样发给发布它的会话：事件带任务的发给那个子任务，否则发给发布它的席位。会话关着时先恢复，和用户在对话里发消息相同。
