# ADR：在浏览器的页面上评论 Artifact，一次发回 Agent

- 状态：部分被取代（superseded），记录于 2026-12-09。页面的状态按 Artifact 存、外壳不知道别的版本这两处，已被 [ADR：在 Artifact 的外壳里切换版本](20261223-artifact_versions_in_the_frame.md) 取代；其余仍然有效。本 ADR 取代 [ADR：Artifact 默认在浏览器里打开，发布后自动打开](20261209-artifacts_in_browser.md) 第 5 条中「写意见」打开应用窗口的部分，以及 [ADR：Agent 发布 Artifacts](20261209-agent_artifacts.md) 第 6 条中「在查看窗口里写的意见」：意见改为在浏览器的页面上写。
- 相关文档：[Artifacts](../domains/20261209-artifacts.md)、[安全边界：Artifacts](../operations/20261206-security_network.md#artifacts)、[HTTP API：Artifacts](../interfaces/20261031-http_api.md#artifacts)。

## 背景

页面默认在浏览器里打开，意见却要回到 Mac 应用，点卡片上的「写意见」，在另一个窗口下方的输入框里写。用户要先用文字描述「是哪一块」，Agent 再去 `index.html` 里猜。用户试用后要求：在浏览器的页面上直接点要改的地方写评论，写完一键发回 Agent 接着改；要用户填的内容做成页面上的表单，和评论攒成一批一起发；应用里的查看窗口不再需要。

另外，页面在沙箱里是不透明的源，`localStorage` 和 cookie 用不了，Agent 做的页面记不住用户的操作。

浏览器里的页面没有本机令牌，现有的意见接口挂 `app_only`，浏览器调不了。要在浏览器里发评论，就要有一个不靠本机令牌、只靠页面地址认人的写入接口。这扩大了信任边界。

## 决策

1. **外壳页面**：版本的地址改为 `/artifact/<run>/<artifact>/<version>/<token>/`，返回 Janus 自己的外壳页面：标题、版本、评论工具条和评论列表。Agent 的页面放在外壳里的 `<iframe>`，地址仍是 `…/<token>/index.html`，沿用现在的沙箱 CSP（不给 `allow-same-origin`），读不到外壳的 DOM、存储和 cookie，也不能让外壳跳转。
2. **放进页面的脚本**：服务版本里的 HTML 文件时，Janus 在返回的内容里注入一小段脚本，存下的文件不变。它只在被外壳嵌着时工作，只用 `postMessage` 和外壳来往，外壳只接受来自这个 `<iframe>` 的消息：
   - 评论模式下高亮鼠标下的元素，用户点一个元素或选中一段文字时，把位置（CSS 选择器、选中的原文、一小段元素 HTML）报给外壳，并在页面上画出评论的编号。评论的文字只在外壳里写。
   - 带 `data-janus` 的 `<form>` 提交时不离开页面，填的内容交给外壳；`window.janus.submit(data, name)` 同样交上一份数据。
   - `window.janus.save(value)` 和 `load()` 把页面的状态存在外壳那边，代替沙箱里用不了的 `localStorage`。
3. **先攒后发**：评论、表单和不针对位置的整体意见先列在外壳的待发送里，可以改、删。点「发给 Agent」时一次发出，服务端写成一条消息，列出每条评论的位置和文字、每份表单的 JSON，发给发布这一版的会话；待发送的内容由外壳存在浏览器里，发出后清空。页面交上来的东西不会自己发出，要用户点。
4. **写入接口**：`POST /artifact/<run>/<artifact>/<version>/<token>/` 发送这一批评论。它和读页面一样只在本机的回环监听上、只接受本机地址，地址里的 `token` 就是钥匙；另外要求请求的 `Origin` 是 Janus 自己的源，所以页面（不透明的源，`Origin: null`）和别的网站都发不了。一批最多 50 条，每条最多 4000 字。
5. **外壳的响应**：带 CSP `default-src 'none'`，脚本和样式只认这次响应的 nonce，`frame-src 'self'`、`connect-src 'self'`、`frame-ancestors 'none'`、`base-uri 'none'`、`form-action 'none'`，以及 `nosniff`、`Referrer-Policy: no-referrer`、`Cache-Control: no-store`。
6. **去掉应用的查看窗口**：删除 Mac 应用的 `ArtifactWindow` 和卡片上的「写意见」，卡片只留「打开」（在浏览器里打开外壳）；删除 `POST /api/runs/{id}/artifacts/{artifact}/feedback`。发布后仍自动在浏览器里打开新版本。

## 取舍

- **有地址就能发评论**：拿到地址的人可以往发布它的会话里发一条消息，和让 Agent 改页面是同一件事。地址只在本机的浏览器里打得开，只在浏览器历史里；`Origin` 检查让页面自己的脚本和别的网站都发不了。消息开头写明来自页面评论，Agent 按用户的消息处理。明确接受。
- **外壳在 Janus 的源上**：外壳的代码是 Janus 自己的，不加载外部资源；Agent 的页面在沙箱的 `<iframe>` 里，碰不到外壳。外壳不调用 `/api/`，也不用设备 cookie。
- **注入的脚本和页面在同一个环境**：页面的脚本可以改它、伪造位置或表单，最坏是评论的位置写错、待发送里多出一份表单，用户发出前看得到、能删；评论的文字由用户在外壳里写，页面改不了。页面自己用 `<meta>` 写了严格的 CSP 时，注入的脚本可能不运行，这时只能写整体意见。
- **页面的状态存在外壳那边**：按 Artifact 存，最多 1 MiB，换了版本还在；它在 Janus 源的 `localStorage` 里，和外壳的草稿放在一起，页面读不到别的 Artifact 的。不做服务端的存储：数据只在这个浏览器里，不进 Janus home。
- **不是运行时**：外壳不替页面调用模型、连接或本机文件（magpie 的 `claude.use`），页面能做的只是交东西给用户发、存自己的状态。
- **不自动换到新版本**：外壳不订阅事件。Agent 发布新版本后应用在浏览器里打开新的一页，旧的标签页留着。要外壳自己换版本，就要给只开一版的地址加上别的版本的地址和一条推送，这次不做。
- **只在浏览器里**：Mac 应用不再有内嵌的网页视图，Agent 的脚本不在应用进程里运行。

## 后果

- `GET /api/runs/{id}/artifacts/{artifact}/{version}/link` 返回外壳的地址，`/artifact/` 多一个 `GET`（外壳）和一个 `POST`（评论）。
- 服务端的 `App::artifact_feedback` 改为 `App::artifact_comments`，接收一批带位置的评论和表单（`PageComment`）；不另建表，发出的消息就是记录。
- `publish_artifact` 的说明写明页面在外壳里能用的 `data-janus` 表单和 `window.janus`。
- 应用删除 `ArtifactWindow`、`ArtifactView`、`ArtifactPage`、`ArtifactViewer` 和意见接口的调用。
- [安全边界：Artifacts](../operations/20261206-security_network.md#artifacts) 写明外壳、注入的脚本和写入接口的限制。
