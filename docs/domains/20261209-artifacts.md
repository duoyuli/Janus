# Artifacts

Artifact 是 Agent 交给用户的一页 HTML：报告、图表、交互原型、对比表这类要看、要点的东西，也可以是要用户填的表单。Agent 用工具发布，Mac 应用随即在用户的浏览器里打开它，对话里在发布处出现一张卡片。页面外面是 Janus 的外壳：用户在页面上点选位置写评论、填页面里的表单，攒好后一次发给 Agent，作为一条消息回到发布的会话；团队的任务里只有负责人发布，协作者做的页面也由它发布；交付时没解决的问题，由 Janus 自己列成一页。为什么这样做、页面的脚本为什么能运行，见 [ADR：Agent 发布 Artifacts](../decisions/20261209-agent_artifacts.md)、[ADR：Artifact 默认在浏览器里打开](../decisions/20261209-artifacts_in_browser.md)、[ADR：在浏览器的页面上评论 Artifact](../decisions/20261209-artifact_page_comments.md) 和 [ADR：Artifact 的工具并成两个，只由负责人发布](../decisions/20261222-two_artifact_tools.md)。

## 导航

- [谁能发布](#who_publishes)：改变哪些会话有这组工具时阅读。
- [存储与版本](#storage)：修改版本怎样存、限制和路径的规则时阅读。
- [工具](#artifact_tools)：修改 `publish_artifact`、`read_artifact` 的行为时阅读。
- [对话里的卡片](#artifact_card)：修改卡片上写什么、怎样标出新版本时阅读。
- [打开页面](#viewer)：修改页面的地址、何时在浏览器里打开时阅读。
- [版本之间切换](#versions)：修改版本列表、看旧版的提示或发现新版本的方式时阅读。
- [在别的设备上打开](#other_devices)：修改手机和别的电脑怎样打开页面、拿链接的地方或它的开关时阅读。
- [外壳和页面](#page_frame)：修改外壳的样子、评论怎样选位置、表单和 `window.janus` 时阅读。
- [发回评论](#comments)：修改评论和表单怎样回到 Agent 时阅读。
- [没解决的问题那一页](#issues_page)：修改交付时 Janus 发布什么、用户怎样逐条回复时阅读。

<a id="who_publishes"></a>
## 谁能发布

`janus` 服务器上，直接和用户打交道的会话有这组工具（`ArtifactTool`，会话的 `Tools::artifacts`）：

| 调用者 | 发布在哪个会话 |
| --- | --- |
| 对话（提议数字员工的和其余的） | 对话的主会话 |
| 目标 Run 的负责人、值班 | 负责人的会话 |

协作者和整理项目记忆的负责人没有：工具清单和服务器的说明里都不列，按名字调用返回「没有这个工具」。协作者做的页面写进工作目录（任务的所有会话共用一个），由负责人用 `files` 的 `from` 发布，用户在页面上说的也就回到负责人那里；负责人的说明里写着这一条。

工具以外只有 Janus 自己发布一种页面，见[没解决的问题那一页](#issues_page)。

所以每个对话都有 `janus` 服务器；临时对话只有这两个工具，项目里的对话还有项目记忆的 `recall` 和 `remember`，见[对话是什么](20261120-chats.md#chat_model)。工具的参数和返回见[看板 MCP 工具](../interfaces/20261031-board_mcp.md#artifact_tools)。

<a id="storage"></a>
## 存储与版本

规则在 `backend/crates/janus-library/src/artifacts/mod.rs`，存储在 Run 的数据目录（`RecordDirs::artifacts`）：

```text
data/{runs|chats|loops}/<run id>/artifacts/<artifact>/v<n>/
    index.html                页面
    css/site.css …            它用到的文件
    .version.json             Janus 记下的这一版：标题、说明、文件和大小、时间
```

- **Artifact 的 id**：第一次发布时由 Janus 生成，`a` 加 16 位十六进制随机数。请求里的 id 不是这个形状就当作不存在，不会被当成路径。
- **版本**：每次发布是下一个版本，写好后不再改。版本先写进旁边的隐藏目录，再整个改名到 `v<n>`，读的人要么看到完整的一版、要么看不到。
- **在哪一版上改**：出新版本时要写 `base_version`，它必须是现在最新的版本，新版本就是它的下一个；不是最新的（别的会话先发了一版）时整次退回，告诉 Agent 先读最新的再改。两次发布同时在同一版上改时，后改名的那次退回，不换号，所以谁都不会盖掉别人的修改。
- **没有变化的不存**：新版本的文件、标题和说明都和 `base_version` 那一版一样时退回：多半是修改没有传进来（字段名写错、`from` 的文件还没写好），存成新版本会让 Agent 以为改好了。`files`、`remove` 不是数组时同样退回。
- **文件**：随调用传进来（`text` 或 `base64`，改几处文字时用 `edits`），或用 `from` 从会话的工作目录读（`source`）：脚本生成的大页面和图片不必经过 Agent 的输出。`from` 只读工作目录里不隐藏的普通文件，解析符号链接后仍要在工作目录里，超过单个文件的上限时不读就退回，规则和接受的风险见[安全边界：Artifacts](../operations/20261206-security_network.md#artifacts)。新版本只给改了的文件：没给的从 `base_version` 那一版带过来，`remove` 列出的不带；`remove` 只能写那一版有、这次又没给的文件。最后必须有 `index.html`；路径只能是普通的相对路径（每一段不为空、不是 `.` 或 `..`、不以 `.` 开头、没有反斜杠和控制字符），不分大小写不能重复。
- **标题**：没写 `title` 时用页面的 `<title>`，页面也没有时沿用 `base_version` 那一版的；都没有时退回。
- **限制**：单个文件不超过 16 MiB，一个版本（带过来的文件算在内）不超过 64 MiB、255 个文件；标题最多 120 个字符，说明最多 600 个字符，多出的截掉。
- **删除**：删除对话或任务时随数据目录一起删除，没有单独删除的操作。

不合格的发布整次退回，不写文件、不记事件。

<a id="artifact_tools"></a>
## 工具

- `publish_artifact`：存成新版本，在发布的会话里记 `artifact.published`（`data` 是 `artifact`、`version`、`title`、`description`、`files`、`size`），返回 `<artifact> v<n>` 和文件列表，并告诉 Agent 下次改时 `base_version` 写几、评论和表单会怎样回来。工具说明写明页面在外壳里能用什么：`<form data-janus>`、`janus.submit`、`janus.save` 和 `janus.load`（见[外壳和页面](#page_frame)），以及沙箱里 `localStorage` 用不了。
  - 出新版本只改几处文字时，那个文件给 `edits`，不给整份内容：读 `base_version` 那一版的这个文件，按顺序做每一处 `old_text` → `new_text` 替换（`artifacts::edited`）。每处 `old_text` 在当时的文本里必须恰好出现一次，否则整次退回，说明是哪个文件的第几处、找不到还是出现了几次。同一次发布里可以用 `edits` 改一个文件，另一个文件给整份。
- `read_artifact`：不写 `artifact` 时列出这个 Run 里每个 Artifact 的最新版本，最近发布的在前，整个 Run 共用一份；没写 `artifact` 却写了 `version`、`path` 等参数时返回错误，免得把清单当成要读的那一版。负责人也列得到、读得到、改得了协作者以前发布的。写了 `artifact` 时先是标题、这是第几版、最新的是哪一版、每个文件的大小，再是一个文本文件（默认是最新版本的 `index.html`）从 `offset` 行起的内容，最多 `limit` 行、20 万字；没读完时写明还有几行、下次 `offset` 写几。

`initialize` 的说明里，`publish_artifact` 一行先写什么时候用（要交给用户能看、能点的东西，或者要用户填表单时），再写做什么：Agent 开局只读到这几行，触发的场景写在前面它才想得起这个工具。

<a id="artifact_card"></a>
## 对话里的卡片

`artifact.published` 在发布它的会话里是一张卡片（`janus-view` 的 `Line::Artifact`）：

| 字段 | 内容 |
| --- | --- |
| `title`、`description` | 这一版的标题和说明 |
| `meta` | `v1 · 2 个文件 · 2 KB` |
| `newest` | 这个 Artifact 现在的最新版本（视图按事件推出，`RunState::artifacts` 记着每次发布） |
| `status` | 有了更新的版本时写「最新的是 v2，打开看最新版」，否则没有 |

卡片上的「打开」在浏览器里打开最新一版的外壳，旧版的卡片也一样；以前的版本在外壳里切换。旁边的手机图标列出给别的设备用的链接，见[在别的设备上打开](#other_devices)。负责人在一轮里发布的 Artifact 也以同样的卡片列在这一轮的交付卡片上，见[目标模式中的交付](20261031-goal_mode.md#delivery_in_goal_mode)。轮次的折叠行把发布记作「发布 Artifact N 次」，不算作用看板。

<a id="viewer"></a>
## 打开页面

每个版本有一个地址 `/artifact/<owner>/<id>/<artifact>/<version>/<token>/`（`owner` 是 `run` 或 `solo`），打开的是这一版的外壳，不要令牌；换成这台 Mac 的局域网或 Tailscale 地址，别的设备也能打开，见[在别的设备上打开](#other_devices)。应用不挑版本：用 `GET /api/runs/{id}/artifacts/{artifact}/link`（对话的在 `/api/solos/{id}/…`，按全局事件流通知里的 `owner`）拿到最新一版的地址，接在自己的服务地址后面；以前的版本在外壳里切换，见[版本之间切换](#versions)。浏览器历史里旧版的地址一直能打开。地址怎样派生、为什么一把钥匙只开一版，见[安全边界：Artifacts](../operations/20261206-security_network.md#artifacts)。

- **发布后自动打开**：Agent 发布后，全局事件流的 `event` 通知带着 `artifact` 和 `version`，应用（`AppStore.openArtifact`）拿到地址就在系统浏览器里打开，每发布一版打开一次。应用没在运行时不打开，重新连上时不补开。Janus 自己发布的不带这两个字段，所以不自动打开。
- **卡片的「打开」**：同样在浏览器里打开最新一版。应用里没有内嵌的网页视图。

页面里的文件按相对路径引用：以 `/` 开头的路径会指到 Janus 的根目录，所以工具说明要求不以 `/` 开头。CDN 上的脚本和样式照常加载。拿不到地址时，原因写在主窗口右上角。

<a id="versions"></a>
## 版本之间切换

外壳上方的版本号在有两版以上时是一个按钮，点开列出全部版本，新的在上（`backend/src/api/artifacts.rs` 的 `listed`）：每一版的版本号、发布时间和说明，标出「最新」和「正在看」；各版标题不全一样时也写标题；那一版有没发出的评论时写「待发送 2」。列表长了在里面滚动，打开时停在正在看的那一版；上下方向键、Home、End 选，回车打开，Esc 关掉。只有一版时只写版本号。

- **切换就是打开那一版的地址**，浏览器的后退能回到刚才那一版。为什么外壳能给出别的版本的地址、页面拿不到，见[安全边界：Artifacts](../operations/20261206-security_network.md#artifacts)。
- **看的不是最新一版时**，上方一行写「正在看 v1，最新的是 v3」，旁边是「看最新版」。
- **页面开着时又发了新版本**：回到这个标签页（页面重新可见，或窗口得到焦点）时，外壳问一次 `…/<token>/.versions`，有新版本就出现上面那一行，列表里也有它。不自动跳走，也不定时查。
- **没发出的内容每版各自留着**，切走再回来还在；在旧版上照样能发。

<a id="other_devices"></a>
## 在别的设备上打开

手机和别的电脑连得到这台 Mac 时，用浏览器打开链接就能看 Artifact，不配对、不登录，只能看。为什么这样定、哪些东西够不到，见[安全边界：别的设备](../operations/20261206-security_network.md#other_devices)。

- **拿链接**：对话和交付里的卡片上，手机图标列出最新一版的链接；外壳上方的「在别的设备上打开」列出正在看的这一版的。每个网络一行，写着「局域网」「Tailscale」或「VPN」和地址，点「复制链接」复制。没有链接时写明原因：没连网络、端口被占、被 macOS 的防火墙拦下，或在设置里关掉了。链接只在这台 Mac 上拿得到，文字由服务端给（`backend/src/api/other_devices.rs` 的 `links`）。
- **有哪些地址**：每次打开列表时现查（`backend/crates/janus-access/src/addresses.rs`）。列 Wi-Fi 和网线（`en*`）、Tailscale 和其他 VPN（`utun*`、`feth*`）的 IPv4 地址，一个网络只有 IPv6 时列一个 IPv6 地址；Tailscale 给这台 Mac 起了名字（`….ts.net`）时，名字排在它的 IP 前面。虚拟机和网络共享的网卡（`bridge*`）连得到，但不列。
- **链接多久有效**：重启 Janus 后照样能用。这台 Mac 的局域网 IP 变了，旧链接就打不开，要重新复制；Tailscale 的名字和 IP 不变。
- **页面上**：能切换版本，页面里能点，`janus.save` 存在那台设备的浏览器里。没有「评论」和「待发送」，底部写着要评论就去装着 Janus 的 Mac 上打开；页面里的表单提交时，那一行改为说明表单没有发出去。
- **开关**：「设置 › 通用 › 在别的设备上看 Artifact」，默认打开，关掉立即生效。

<a id="page_frame"></a>
## 外壳和页面

外壳是 Janus 自己的页面（`backend/src/api/artifacts.rs` 的 `shell`，脚本和样式在 `backend/crates/janus-assets/artifact_frame/`），文字按 Run 的语言由服务端给出：

- **上方**：标题；版本，点它[切换版本](#versions)；「评论」和「待发送」两个按钮，「待发送」带着要发的条数。
- **中间**：Agent 的页面，在沙箱的 `<iframe>` 里。
- **右边**：待发送的面板，逐条列出评论和表单，每条有编号、位置和删除；下面是「整体意见」和「发给 Agent」。有没发的内容时打开外壳就展开。

服务 HTML 文件时，Janus 在 `<head>` 后面（没有时在 `<html>` 或 doctype 后面，再没有就在开头）放进一段脚本（`bridge.js`），存下的文件不变，`read_artifact` 读到的也不带它。它和外壳只用 `postMessage` 来往，外壳只认来自这个 `<iframe>` 的消息，脚本只认来自外壳的消息：

- **评论**：点「评论」进入评论模式（页面上方提示，Esc 退出）：鼠标下的元素描出边框；点一个元素，或者选中一段文字，就在那里加一条评论，报给外壳的位置是元素的 CSS 选择器（有 `id` 的祖先就从它开始）、选中的文字、元素的开头 400 字的 HTML，以及给用户看的元素文字。评论模式下点击不会触发页面自己的操作。每条评论的编号画在页面上那个元素的文字末尾，点编号打开面板里那一条；在面板里点位置，页面滚到那个元素并闪一下。
- **表单**：页面里带 `data-janus` 的 `<form>` 提交时不离开页面，填的内容（同名的多个值成为数组，文件只记文件名）加入待发送，表单名取 `data-janus` 的值；同名的表单再提交时替换上一份。
- **`window.janus`**：`submit(data, name)` 像表单一样交上一份数据；`save(value)` 和 `await load()` 存取页面自己的状态（沙箱里 `localStorage` 和 cookie 用不了），存在外壳那边，最多 1 MiB。每版各存一份：`load()` 读这一版存的，没存过就读前面最近一版的，所以新版本从前一版接着用，在旧版上的操作不会改到新版存的；发出后页面收到 `janus:sent` 事件。不在外壳里打开时，这几个函数什么也不做，`load()` 返回 `null`。

待发送的内容存在浏览器里（外壳的 `localStorage`，按版本存），刷新、关掉标签页都还在，发出后清空。

<a id="comments"></a>
## 发回评论

点「发给 Agent」时，外壳把评论（空的不发）、表单和整体意见一次 `POST` 到外壳自己的地址（`Sessions::artifact_comments`）。服务端找到这一版的 `artifact.published`，用 Run 的语言写成一条消息（这一版不是最新的时，版本后面写明最新的是哪一版，如「v1，最新的是 v3」）：

````text
用户在你发布的 Artifact「季度报告」（a0123456789abcdef v1）的页面上发来 2 条评论和 1 份表单：

评论 1 · 在 `#t` 上，选中了「季度报告 v1」
元素：`<h1 id="t">季度报告 v1</h1>`
标题再大一点

表单「确认」
```json
{
  "owner": "王五"
}
```

评论 2 · 整个页面
整体再简洁些
````

评论按发来的顺序编号，表单的内容按填写的顺序写成 JSON。一批最多 50 条，一条评论最多 4000 字，一份表单的 JSON 最多 64 KB，超过或一条也没有时退回。

消息像 `message` 操作一样发给这条记录里发布 Artifact 的会话：目标 Run 的负责人，或 Solo 唯一的会话。协作者以前发布的页面（事件带子任务），评论也发给负责人：协作者已经不能再出新版本。会话关着时先恢复，和用户在对话里发消息相同。

<a id="issues_page"></a>
## 没解决的问题那一页

团队的任务交付时还有没解决的问题，有没做成、被取消的子任务，或做的人写明了已知缺口，Janus 在 `run.delivered` 之前发布一页列出它们（`Runs::publish_issues_page`，`backend/crates/janus-runs/src/orchestrator/issues_page.rs`）；都没有就不发布，发布不成只记日志，照常交付。它和别的 Artifact 用同样的存储、版本、外壳和评论，区别只有下面几条：

- **谁写的**：`artifact.published` 的 `actor` 是 `janus`（`Event::published_work` 据此分开）。内容从交付的 `issues`、`notDone` 原样写进模板（`backend/crates/janus-assets/issues_page/index.html`，按任务的语言，跟随浅色和深色，不加载外部资源），问题里的 HTML 转义成文字。每条写明编号、原文、依据、谁发现的、负责人不改的理由；改过、还没有人再确认的写「现在：已经改过，还没有人再确认」。已知缺口列在问题后面，单独一节；没有问题、只有缺口时整页的标题就是「已知缺口」。
- **一个任务一个**：第一次发布时生成 id，之后每次交付还有问题时在最新的一版上出新版本。
- **负责人只能读**：对它调用 `publish_artifact` 时退回，说明要给用户看别的就发布一个新的；`read_artifact` 照常。
- **不算成果**：不进挑错时比较成果用的指纹，不让负责人算作做过成果，也不列给挑错的人；交付卡片不放进成果，放在「N 个问题没解决」这一行下面（视图的 `page.issuesPage`）；对话里没有它自己的卡片。
- **逐条回复**：页面是一个 `data-janus` 表单，每条可选「要改」或「可以不改」（没做成的子任务是「要做」「可以不做」，改过还没有人确认的问题是「还要改」「可以了」，已知缺口是「要补上」「知道了」），再写一句话，填几条都行。一条的选择和文字用同一个字段名，字段名就是编号和原文，所以负责人收到的 JSON 里写明了是哪一条；空着的不发。点位置写评论照样能用。消息开头写「用户在 Janus 列的「没解决的问题」（… v1）上发来……」。

回复只是一条消息：不改问题的状态，不合并，也没有别的接口。
