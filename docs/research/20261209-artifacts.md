# Artifacts：Open Artifacts 与 magpie 的做法，以及 Janus 怎样引入

- 日期：2026-12-09。
- 对象：两种让 Agent 把页面交给用户看的做法：Open Artifacts（`openartifactsai/open-artifacts`，读的是 `README.zh-CN.md` 和仓库源码，版本 0.26.2）和 magpie（`yetone/magpie`）的 Artifacts。对照的是 Janus 当天的 `main`（`a70e5f8c`）。
- 信息来源：两个仓库的 README 和源码，当天读取。
- 范围限制：只读源码和文档，没有运行任何一个；标「未确认」的内容没有核实。

<a id="conclusion"></a>
## 结论

Janus 采用 magpie 的思路，自己实现：发布是 `janus` MCP 服务上的一个工具，版本不可变，页面在 Mac 应用里隔离的网页视图中打开，意见作为消息回到发布它的会话。不引入 Open Artifacts 的守护进程，也不做页面调用模型的运行时接口。落地见 [Artifacts](../domains/20261209-artifacts.md) 和 [ADR：Agent 发布 Artifacts](../decisions/20261209-agent_artifacts.md)。

<a id="open_artifacts"></a>
## Open Artifacts

- **形态**：独立的 Node 守护进程，自带九种 Artifact 类型，经桥接脚本（harness-kit、stdio）接到各个 Agent。
- **成熟度**：0.x，版本之间改动频繁。
- **对 Janus 的代价**：多一个要安装、升级和监听端口的进程，执行第三方脚本，并要往 Agent 的配置里接桥。每一项都扩大信任边界，也和「不动用户环境、资源只在会话启动时注入」的约定冲突。

不引入。

<a id="magpie"></a>
## magpie 的 Artifacts

- **工具**：一个 MCP 服务，工具有 `publish_artifact`、`artifact_guide`、`artifact_data`、`read_artifact`、`list_artifacts`、`open_artifact`、`share_artifact`、`delete_artifact`。
- **版本**：每次发布是不可变的新版本。
- **隔离**：页面在沙箱里渲染，CSP 不给 `allow-same-origin`；页面的令牌用 HMAC 签发，只在导航时注入。
- **运行时**：给页面一套仿 claude.ai 的接口（`window.claude.use`），页面能调用模型和存数据。
- **意见回到 Agent**：按启发式规则猜是哪个会话发布的。
- **经验**：
  - 不要自动写进用户的 Agent 配置或加拒绝规则，用户的环境由用户管。
  - 工具要让 Agent 想得起来用：开局总是加载（`_meta`），说明的第一句写触发的场景。

<a id="adoption"></a>
## Janus 的取舍

| magpie 的做法 | Janus | 原因 |
| --- | --- | --- |
| 独立的 MCP 服务 | `janus` 服务上的一组工具（`ArtifactTool`） | 会话本来就连着 `janus`，令牌和席位已经认出是谁发布的 |
| 不可变的版本 | 采纳，存在 Run 的数据目录 | 删除对话或任务时一起删除 |
| 沙箱和令牌 | 只有本机应用能读文件；应用用自定义协议在非持久的 `WKWebView` 里打开 | 页面拿不到本机令牌，不在 Janus 的源上运行，不需要另签页面令牌 |
| `window.claude` 运行时 | 不做 | 页面调用模型要另开一条带凭据的通道；要 Agent 改，就写意见 |
| 按启发式找会话 | 不需要 | 事件记着发布它的席位，意见发给那个会话 |
| `share_artifact`、`delete_artifact` | 不做 | 分享要外部托管；删除随对话或任务 |
| 第一句写触发场景 | 采纳 | `initialize` 说明里 `publish_artifact` 一行先写什么时候用 |
| 不写用户的 Agent 配置 | Janus 本来就这样 | 见仓库约定「不动用户的环境」 |
