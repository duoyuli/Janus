# ADR：Agent 发布 Artifacts，Mac 应用在隔离的网页视图里打开

- 状态：部分被取代（superseded），记录于 2026-12-09。第 3、4 条（页面文件只给本机应用、应用用 `janus-artifact://` 转发）已被 [ADR：Artifact 默认在浏览器里打开，发布后自动打开](20261209-artifacts_in_browser.md) 取代：每个版本有一个只读这一版的地址，默认在浏览器里打开。第 6 条中「在查看窗口里写的意见」已被 [ADR：在浏览器的页面上评论 Artifact](20261209-artifact_page_comments.md) 取代：评论和表单在浏览器的页面上写，一次发回。第 1 条中「Janus 不按 Agent 给的路径去读本机的文件」和取舍「文件随调用传」已被 [ADR：Artifact 的文件可以从会话的工作目录读](20261217-artifact_files_from_workdir.md) 取代：文件也可以用 `from` 从会话的工作目录读。第 1 条中有哪些工具、协作者也有这组工具已被 [ADR：Artifact 的工具并成两个，只由负责人发布](20261222-two_artifact_tools.md) 取代：只有 `publish_artifact` 和 `read_artifact`，协作者没有。其余仍然有效。
- 相关文档：[Artifacts](../domains/20261209-artifacts.md)、[看板 MCP 工具：Artifacts](../interfaces/20261031-board_mcp.md#artifact_tools)、[安全边界：Artifacts](../operations/20261206-security_network.md#artifacts)、[调研：Artifacts](../research/20261209-artifacts.md)。

## 背景

Agent 做完一件事，常常想交给用户的不是一段文字，而是一页能看、能点的东西：一份带图表的报告、一个交互原型、一张对比表。原来它只能把 HTML 写进工作目录，用户自己去找文件、用浏览器打开；改了一版也没有版本，说意见要回到对话里重新描述是哪一页。

调研了两个做法（见[调研报告](../research/20261209-artifacts.md)）：Open Artifacts 是独立的 Node 守护进程加九种类型和桥接脚本，还在 0.x、改动频繁；magpie 把发布做成一个 MCP 服务，版本不可变，页面在沙箱里渲染。用户选择第二种思路，在 Janus 里自己实现，名字叫 Artifacts。原来叫「产物」的尝试输出先改名为「输出」（数据版本 77），把名字让出来。

## 决策

1. **用工具发布**：`janus` MCP 服务给对话、负责人、协作者和值班多一组工具：`publish_artifact`、`list_artifacts`、`read_artifact`。页面的文件随调用一起传（文本，或 base64 的二进制），Janus 不按 Agent 给的路径去读本机的文件。
2. **版本不可变**：每次发布是一个新版本，存在这个 Run 的数据目录 `artifacts/<id>/v<n>/`，写好后不再改。再次发布同一个 `artifact` 得到下一个版本；删除对话或任务时一起删除。
3. **只给本机应用**：读页面文件的接口 `GET /api/runs/{id}/artifacts/{artifact}/{version}/{*path}` 和写意见的接口挂 `app_only`，配对的设备（Web 客户端、手机）读不到，也不在浏览器里以 Janus 的源打开。响应带 `Content-Security-Policy: sandbox`（不给 `allow-same-origin`）和 `X-Content-Type-Options: nosniff`。
4. **隔离的网页视图**：Mac 应用用 `WKWebView` 打开，页面的地址是自定义协议 `janus-artifact://`，经应用转发到上面的接口；网页视图用非持久的数据存储，不注册脚本消息处理，页面拿不到本机令牌，也读不到别的 Artifact。页面里点开的外部链接交给系统浏览器。
5. **页面可以联网**：页面可以从 CDN 加载脚本和样式、请求外部地址。Janus 不拦。
6. **意见回到发布它的会话**：在查看窗口里写的意见，由服务端写成一条注明 Artifact 和版本的消息，发给发布它的那个会话，和用户在对话里发消息走同一条路。

## 取舍

- **执行 Agent 写的脚本**：页面里的 JavaScript 在应用的网页视图里运行，这是新的信任边界。它和 Agent 在本机执行命令是同一来源，Agent 能做的远比一个页面多；边界要守住的是页面不能借应用的身份调用 Janus：它没有本机令牌，源是 `janus-artifact://`，Janus 的接口要么要令牌、要么要设备 cookie，`/mcp/` 的地址要令牌。
- **页面联网**：可以把页面里的数据发到外面，也可以加载外部脚本。Agent 本来就能联网，页面多出来的只是用户打开它时会发请求。明确接受，查看窗口写明页面可能联网。
- **不给 Web 客户端**：手机上看不到 Artifacts。让浏览器在 Janus 的源上打开 Agent 写的页面，等于把设备 cookie 交给页面里的脚本；新功能本来也只做在 Mac 应用里。
- **文件随调用传**：大页面会占用 Agent 的输出。换来的是 Janus 不替 Agent 读路径：本机环境挡住的目录，Agent 不能借发布绕过去。单个文件不超过 16 MiB，一个版本不超过 64 MiB、255 个文件。
- **不做运行时接口**：页面不能调用 Janus 或模型（magpie 的 `window.claude`），要交互就在页面自己的脚本里做；要 Agent 改，就写意见。

## 后果

- 新增事件 `artifact.published`，对话里在发布处显示一张卡片，写着标题、版本和文件数，点开在查看窗口里看，可以切换版本、写意见。
- 所有对话都拿到 `janus` MCP 服务：没有打开 `hires` 的对话只有 Artifacts 的工具，拿对话的令牌仍然不能访问看板。
- [安全边界：网络与设备](../operations/20261206-security_network.md#artifacts) 写明这些接口和网页视图的限制。
