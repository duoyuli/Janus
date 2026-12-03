# 配置

本文列出 Janus 读取的环境变量、代码中的固定限制，以及 Janus 传给 Agent 子进程的变量。数据目录布局见[数据模型与存储](../architecture/20261031-data_model.md#locations)。

<a id="settings"></a>
## 编排器配置项

每一项先读环境变量；没有设置时读 `$JANUS_HOME/config.toml` 中对应的键；都没有时用默认值（`backend/src/config.rs`）。

| 环境变量 | `config.toml` 键 | 默认值 | 作用 |
| --- | --- | --- | --- |
| `JANUS_HOME` | 无 | `$HOME/.janus` | Janus home：数据、适配器、配置和日志，见[部署方案](../operations/20261031-deployment.md#layout) |
| `JANUS_ADDR` | `addr` | `127.0.0.1:7878` | HTTP 监听地址；也是写进看板 MCP URL 的地址 |
| `JANUS_NODE` | `node` | `node` | 运行 ACP 适配器的 Node 可执行文件；安装适配器前也用它检查 Node 版本 |
| `JANUS_MAX_CONCURRENT_ATTEMPTS` | `max_concurrent_attempts` | `3` | 单个 Run 同时运行的协作者尝试上限（范围 1 到 32），见 [ADR：角色并发槽位与全局并发上限](../decisions/20261118-role_slots_and_concurrency_cap.md) |
| `JANUS_MAX_RUNNING_RUNS` | `max_running_runs` | `8` | 所有工作区同时在做的目标 Run 上限（范围 1 到 32），更多的在派发队列里排队，见 [Run 生命周期：派发队列](../domains/20261031-run_lifecycle.md#dispatch_queue) |
| `JANUS_MAX_AGENT_SESSIONS` | `max_agent_sessions` | `12` | 同时开着的 Agent 进程上限（范围 1 到 64），目标 Run、对话和值班一起算；实际取它和 `max_running_runs + 1` 中较大的，见 [Agent 进程的上限与闲置回收](../domains/20261031-run_lifecycle.md#agent_seats) |
| `JANUS_MAX_OPEN_CHATS` | `max_open_chats` | `8` | 同时开着会话的对话上限（范围 1 到 64）；再打开一个时关掉最久没用过的对话的 Agent 进程，正在处理一轮的不关，见[对话](../domains/20261120-chats.md#chat_session) |
| `JANUS_HOST_HOME` | 无 | `$HOME` | 用户自己的用户目录：Agent 和 MCP 服务器的隔离 HOME 镜像它，用户填写的路径（工作区、资源库、Agent 的程序和配置来源、助理的信息源、文档链接）里的 `~` 也按它解析，见[安全边界：本机环境](../operations/20261031-security.md#host_env)；端到端测试用它指向替身目录 |
| `JANUS_LAN_HOST` | 无 | 所有接口 | 手机访问只在这一个地址上监听，代替所有接口；不是 IP 地址时服务不启动，不会退回所有接口。只给测试用：端到端测试的服务（`backend/e2e/lib.py` 的 `Server`）和后端测试都设成 `::1`，每次新构建的服务不会触发 macOS 防火墙「是否允许接受传入的网络连接」的询问，见[安全边界：网络暴露](../operations/20261031-security.md#network_exposure) |
| `JANUS_WEIXIN_URL` | `weixin_url` | `https://ilinkai.weixin.qq.com` | 个人助理连接微信时最先访问的 iLink 地址（之后用 iLink 返回的地址）。只给测试用：端到端测试设成回环地址上的替身服务；只接受 HTTPS 或回环地址上的 HTTP，见[个人助理：微信](../domains/20261202-assistant.md#weixin) |
| `JANUS_RUN_TOKEN_BUDGET` | `run_token_budget` | 无 | 新建 Run 的 Token 用量参考值（正整数，非正数忽略）。应用将它和已上报用量一起展示，达到参考值后继续执行 |

`config.toml` 示例：

```toml
addr = "127.0.0.1:7878"
node = "/opt/homebrew/bin/node"
max_concurrent_attempts = 3
max_running_runs = 8
max_agent_sessions = 12
max_open_chats = 8
```

`JANUS_ADDR` 改成非回环地址会把全部接口暴露出去，见[安全边界](../operations/20261031-security.md#network_exposure)。

安装适配器时调用的 `npm` 从 Janus 进程的 `PATH` 中查找。

<a id="compile_time"></a>
## 编译期常量

| 名称（`orchestrator.rs`） | 值 | 作用 |
| --- | --- | --- |
| `MAX_ATTEMPTS` | 2 | 每个委派任务的尝试次数 |
| `STARTUP_TIMEOUT` | 10 分钟 | Agent 启动和打开会话 |
| `IDLE_AFTER` | 10 分钟 | 会话闲置这么久、Run 里没有别的事需要它时，关掉它的 Agent 进程，见 [Agent 进程的上限与闲置回收](../domains/20261031-run_lifecycle.md#agent_seats) |
| `STEER_TIMEOUT` | 15 秒 | 发送打断、插入消息等控制指令 |
| `ACP_REQUEST_TIMEOUT`（`acp.rs`） | 30 分钟 | 单个 ACP 控制请求；`session/prompt` 不限时，见[时间限制](../domains/20261031-run_lifecycle.md#timeouts) |

<a id="agent_env"></a>
## 传给 Agent 的变量

Agent 子进程的环境由 `spec_for` 完整构造，按以下顺序叠加，后者不能覆盖前者中由 Janus 控制的变量：

1. **沙箱变量**（`sandbox_env`）：
   - 从宿主继承：`PATH`、`LANG`、`LC_ALL`、`LC_CTYPE`、`LC_MESSAGES`、`TERM`、`USER`、`LOGNAME`、`SHELL`、`TZ`、`SSH_AUTH_SOCK`。
   - 指向 Agent 自己目录的：`HOME`、`XDG_CONFIG_HOME`、`XDG_DATA_HOME`、`XDG_STATE_HOME`、`XDG_CACHE_HOME`、`TMPDIR`。
   - `JANUS_AGENT_ID`。
   - 隔离的 `HOME` 是用户目录的镜像，只挡「挡住的路径」，见[安全边界：本机环境](../operations/20261031-security.md#host_env)。
2. **运行时默认值**（`Runtime::default_env`）：Claude Code 为 `API_TIMEOUT_MS=120000`（见[模型请求的超时](20261031-acp_integration.md#request_timeout)），Codex 没有。
3. **用户配置的变量**：Agent 设置中的环境变量文本，以及「复制本机配置」带来的凭据变量。可以改写或用空值去掉第 2 步的默认值，沙箱变量不能被这里覆盖。
4. **运行时变量**：

| 运行时 | 变量 |
| --- | --- |
| Codex | `CODEX_HOME`、`CODEX_PATH`；自定义 API 时 `OPENAI_API_KEY`，填写 Base URL 时还有 `CODEX_CONFIG`、`MODEL_PROVIDER` |
| Pi | `PI_CODING_AGENT_DIR`；`PI_ACP_PI_COMMAND`（Janus 的启动器）、`JANUS_NODE` 和这个会话的 `JANUS_PI_LAUNCH`，见 [Pi 的启动](20261031-acp_integration.md#pi_launch)。「API Key」的厂商 Key（如 `ANTHROPIC_API_KEY`、`OPENAI_API_KEY`）取自第 3 步 |
| Claude Code | `CLAUDE_CONFIG_DIR`、`CLAUDE_CODE_EXECUTABLE`、`CLAUDE_CODE_DISABLE_BACKGROUND_TASKS=1`、`CLAUDE_CODE_DISABLE_AUTO_MEMORY=1`。订阅登录时设置 `CLAUDE_CODE_OAUTH_TOKEN`。选择「自定义 API」时，服务地址、模型和凭据均取自第 3 步，可使用 `ANTHROPIC_AUTH_TOKEN` 或 `ANTHROPIC_API_KEY` |

<a id="adapter_paths"></a>
## 适配器路径

适配器装在 `$JANUS_HOME/adapters/<id>/`，会话从 `current` 指向的版本目录启动，入口文件取自包的 `package.json` 的 `bin` 字段。详见 [ACP 适配器管理](../architecture/20261031-adapters.md)。
