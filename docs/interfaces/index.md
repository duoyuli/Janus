# 接口文档索引

> 上级索引：[工程文档](../index.md)

## 范围

本分类记录 Janus 对外和对 Agent 的接口：应用使用的 HTTP / SSE 接口、事件格式、看板 MCP 工具、ACP 客户端行为和配置项。这些接口背后的业务规则归入[领域](../domains/index.md)。

## 文档列表

- [HTTP API](20261031-http_api.md)：通用约定、鉴权，设置对象、资源库、运行组件、读文件、时区和设备与手机访问的接口。阅读时机：修改鉴权或错误响应，或这些对象在各包 `api.rs` 里的处理函数。
- [HTTP API：路由表](20261213-http_api_routes.md)：服务注册的全部 HTTP 路由，按对象分组，每条一行说明和去处。阅读时机：在功能包的 `api.rs` 或组合根的 `backend/src/api/` 新增、修改或删除路由（架构测试按它核对），或查有哪些接口。
- [HTTP API：Run](20261206-http_api_runs.md)：Run 和 Solo 共用的创建、列表、全局事件流、创建前的提醒、图片、详情、删除、事件流和导出，以及 Run 操作。阅读时机：修改记录页和事件流的路由（`janus-holding`、`janus-view` 的 `api.rs`，全局事件流在 `janus-kernel` 的 `stream.rs`），`Sessions::request_action`、`Holding::request_action`，或应用调用的 Run 接口。
- [HTTP API：Solo](20261216-http_api_solos.md)：对话、值班和团队记忆各自的接口：新建对话和它的会话选项、值班的增删改和开工、团队记忆的读写、历史和整理。阅读时机：修改 `janus-solos` 的 `api.rs`、组合根 `backend/src/api/chats.rs` 的对话草稿，或应用调用的对话、值班和团队记忆接口。
- [HTTP API：Run 的视图与收件箱](20261206-http_api_run_views.md)：服务端由事件推出、客户端只展示的 Run 的视图、输入框的建议、会话的资源和收件箱。阅读时机：修改 `backend/crates/janus-view/src/` 给出的字段和路由（`api.rs`），或收件箱的接口（`backend/crates/janus-holding/src/api.rs`）。
- [HTTP API：管家](20261206-http_api_steward.md)：`/api/steward` 下只回答本机应用的管家接口。阅读时机：修改 `backend/crates/janus-steward/src/api.rs` 或应用调用的管家接口。
- [事件参考](20261031-events.md)：事件结构、`data.key` 约定和全部事件类型。阅读时机：新增、修改或依赖某个事件类型或 `data` 字段。
- [用量](20261213-usage.md)：用量账本的口径（会话记录、费用、归集、完整性、时间和提醒）和读用量的接口（Run 的用量账本、时间段用量、模型价格）。阅读时机：修改 `backend/crates/janus-agents/src/usage/`、`session.usage` 的字段、Agent 会话记录的读取，或用量和价格的接口。
- [看板 MCP 工具](20261031-board_mcp.md)：MCP 端点与传输（按席位分辨负责人和子任务）、负责人和协作者的工具（含交结果的 `submit` 和提问的 `ask`）、值班和团队记忆的工具、编排校验规则、验收标准。阅读时机：修改 `Sessions::serve_janus`、`SessionServers`、`Runs::board_tool`、`LeadTool`、`MemberTool`、`hand_in`、`validate_orchestration`、`evidence::gaps_for`，或负责人调用看板出现问题。
- [ACP 集成](20261031-acp_integration.md)：stdio 传输、`initialize` 能力、使用的 ACP 方法、`_meta` 扩展、会话设置、Codex 目标状态和用户请求的回复格式。阅读时机：修改 `backend/crates/janus-session/src/acp/client.rs`、`new_session`、`configure_session`、`stream_prompt`、`user_request`，或接入新的 运行组件。
- [命令行](20261205-cli.md)：`janus` 命令，让用户自己的 Agent 配置 Janus：应用里的入口、能配的三样、命令和凭据的传法、`janus status` 的内容。阅读时机：修改 `backend/src/cli/mod.rs`、`cli/guide.*.md`、`setup_view/status.rs`，或「让 Agent 来配置」。
- [配置](20261031-configuration.md)：编排器配置项（环境变量与 `config.toml`）、尝试次数与时间限制、传给 Agent 的变量、运行组件路径。阅读时机：修改 `backend/crates/janus-base/src/config.rs`，调整超时或尝试次数，修改 `spec_for` / `sandbox_env`，或改变监听地址、Node 路径。
