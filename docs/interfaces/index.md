# 接口文档索引

> 上级索引：[工程文档](../index.md)

## 范围

本分类记录 Janus 对外和对 Agent 的接口：应用使用的 HTTP / SSE 接口、事件格式、看板 MCP 工具、ACP 客户端行为和配置项。这些接口背后的业务规则归入[领域](../domains/index.md)。

## 文档列表

- [HTTP API](20261031-http_api.md)：通用约定、鉴权、全部路由，设置对象、资源库、运行组件、读文件、时区和设备与手机访问的接口。阅读时机：修改 `backend/src/api/mod.rs` 的路由或鉴权，`backend/src/api/` 中这些对象的处理函数，或查有哪些接口。
- [HTTP API：Run](20261206-http_api_runs.md)：Run 的创建、列表、全局事件流、创建前的提醒、图片、详情、删除、对话、值班、团队记忆、事件流和导出，以及 Run 操作。阅读时机：修改 `backend/src/api/` 的 `runs.rs`、`streams.rs`、`loops.rs`、`memory.rs`，`App::action`，或应用调用的 Run 接口。
- [HTTP API：Run 的视图与用量](20261206-http_api_run_views.md)：服务端由事件推出、客户端只展示的 Run 的视图、输入框的建议、收件箱和用量账本，以及时间段用量和模型价格。阅读时机：修改 `backend/src/api/views.rs`、`backend/src/agent/run/view/mod.rs` 和 `backend/src/run_view/` 给出的字段、收件箱、用量或价格的接口。
- [HTTP API：管家](20261206-http_api_steward.md)：`/api/steward` 下只回答本机应用的管家接口。阅读时机：修改 `backend/src/api/steward.rs` 或应用调用的管家接口。
- [事件参考](20261031-events.md)：事件结构、`data.key` 约定和全部事件类型。阅读时机：新增、修改或依赖某个事件类型或 `data` 字段。
- [看板 MCP 工具](20261031-board_mcp.md)：MCP 端点与传输（按席位分辨负责人和子任务）、负责人和协作者的工具（含交结果的 `submit` 和提问的 `ask`）、值班和团队记忆的工具、编排校验规则、验收标准。阅读时机：修改 `App::mcp`、`LeadTool`、`MemberTool`、`hand_in`、`validate_orchestration`、`evidence::gaps_for`，或负责人调用看板出现问题。
- [ACP 集成](20261031-acp_integration.md)：stdio 传输、`initialize` 能力、使用的 ACP 方法、`_meta` 扩展、会话设置、Codex 目标状态和用户请求的回复格式。阅读时机：修改 `backend/src/agent/acp/client.rs`、`new_session`、`configure_session`、`stream_prompt`、`user_request`，或接入新的 运行组件。
- [命令行](20261205-cli.md)：`janus` 命令，让用户自己的 Agent 配置 Janus：应用里的入口、能配的三样、命令和凭据的传法、`janus status` 的内容。阅读时机：修改 `backend/src/cli/mod.rs`、`cli/guide.*.md`、`setup_view/status.rs`，或「让 Agent 来配置」。
- [配置](20261031-configuration.md)：编排器配置项（环境变量与 `config.toml`）、尝试次数与时间限制、传给 Agent 的变量、运行组件路径。阅读时机：修改 `backend/src/base/config.rs`，调整超时或尝试次数，修改 `spec_for` / `sandbox_env`，或改变监听地址、Node 路径。
