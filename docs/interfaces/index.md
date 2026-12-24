# 接口文档索引

> 上级索引：[工程文档](../index.md)

## 范围

本分类记录 Janus 对外和对 Agent 的接口：应用使用的 HTTP / SSE 接口、事件格式、ACP 客户端行为和配置项。这些接口背后的业务规则归入[领域](../domains/index.md)。

## 文档列表

- [HTTP API](20261031-http_api.md)：所有接口共同的约定：路由放哪、谁能用、错误怎样写、操作怎样安全地重发、客户端怎样跟进变化、视图由服务端推出。阅读时机：加改接口，改鉴权或错误，或让应用跟进一种新的变化。
- [事件参考](20261031-events.md)：事件结构、`data.key` 约定和全部事件类型。阅读时机：新增、修改或依赖某个事件类型或 `data` 字段。
- [用量](20261213-usage.md)：用量账本的口径（会话记录、费用、归集、完整性、时间和提醒）和读用量的接口（Run 的用量账本、时间段用量、模型价格）。阅读时机：修改 `backend/crates/janus-agents/src/usage/`、`session.usage` 的字段、Agent 会话记录的读取，或用量和价格的接口。
- [ACP 集成](20261031-acp_integration.md)：stdio 传输、`initialize` 能力、使用的 ACP 方法、`_meta` 扩展、会话设置、Codex 目标状态和用户请求的回复格式。阅读时机：修改 `backend/crates/janus-session/src/acp/client.rs`、`new_session`、`configure_session`、`stream_prompt`、`user_request`，或接入新的 运行组件。
- [命令行](20261205-cli.md)：`janus` 命令，让用户自己的 Agent 配置 Janus：应用里的入口、能配的三样、命令和凭据的传法、`janus status` 的内容。阅读时机：修改 `backend/src/cli/mod.rs`、`janus-assets` 的 `cli/guide.*.md`、`janus-setup` 的 `view/status.rs`，或「让 Agent 来配置」。
- [配置](20261031-configuration.md)：编排器配置项（环境变量与 `config.toml`）、尝试次数与时间限制、传给 Agent 的变量、运行组件路径。阅读时机：修改 `backend/crates/janus-base/src/config.rs`，调整超时或尝试次数，修改 `spec_for` / `sandbox_env`，或改变监听地址、Node 路径。
