# 配置

本文列出 Janus 读取的环境变量、代码中的固定限制，以及 Janus 传给 Agent 子进程的变量。数据目录布局见[数据模型与存储](../architecture/20261031-data_model.md#locations)。

<a id="settings"></a>
## 编排器配置项

每一项先读环境变量（空值当作没有设置）；没有设置时读 `$JANUS_HOME/config.toml` 中对应的键；都没有时用默认值（`backend/crates/janus-base/src/config.rs`）。数量类的项超出范围时取最近的边界值，不报错。

| 环境变量 | `config.toml` 键 | 默认值 | 作用 |
| --- | --- | --- | --- |
| `JANUS_HOME` | 无 | `$HOME/.janus` | Janus home：数据、运行组件、配置和日志，见[部署方案](../operations/20261031-deployment.md#layout) |
| `JANUS_ADDR` | `addr` | `127.0.0.1:7878` | HTTP 监听地址；也是写进看板 MCP URL 的地址 |
| `JANUS_OTHER_DEVICES_HOST` | `other_devices_host` | 空 | 别的设备看 Artifact 的那个监听绑定的 IP，空时是所有网卡，写的不是 IP 时 Janus 不启动；端口和 `JANUS_ADDR` 相同。只给测试用：端到端测试设成 `::1`，不对网络监听，macOS 防火墙也不会为每次构建弹一次询问，见[安全边界：别的设备](../operations/20261206-security_network.md#other_devices) |
| `JANUS_NODE` | `node` | `node` | 运行组件运行用的 Node 可执行文件；安装运行组件前也用它检查 Node 版本 |
| `JANUS_MAX_CONCURRENT_ATTEMPTS` | `max_concurrent_attempts` | `3` | 单个 Run 同时运行的协作者尝试上限（范围 1 到 32），见 [ADR：角色并发槽位与全局并发上限](../decisions/20261118-role_slots_and_concurrency_cap.md) |
| `JANUS_MAX_RUNNING_RUNS` | `max_running_runs` | `8` | 所有项目同时在做的目标 Run 上限（范围 1 到 32），更多的在派发队列里排队，见 [Run 生命周期：派发队列](../domains/20261031-run_lifecycle.md#dispatch_queue) |
| `JANUS_MAX_AGENT_SESSIONS` | `max_agent_sessions` | `12` | 同时开着的 Agent 进程上限（范围 1 到 64），目标 Run、对话和值班一起算；实际取它和 `max_running_runs + 1` 中较大的，见 [Agent 进程的上限与闲置回收](../domains/20261031-run_lifecycle.md#agent_seats) |
| `JANUS_MAX_OPEN_CHATS` | `max_open_chats` | `8` | 同时开着会话的对话上限（范围 1 到 64）；再打开一个时关掉最久没用过的对话的 Agent 进程，正在处理一轮的不关，见[对话](../domains/20261120-chats.md#chat_session) |
| `JANUS_HOST_HOME` | 无 | `$HOME` | 用户自己的用户目录：Agent 和 MCP 服务器的隔离 HOME 链接到它，用户填写的路径（项目、资源库、Agent 的程序和配置来源、管家的信息源、文档链接）里的 `~` 也按它解析，见[安全边界：本机环境](../operations/20261031-security.md#host_env)；端到端测试用它指向替身目录 |
| `JANUS_WECHAT_URL` | `wechat_url` | `https://ilinkai.weixin.qq.com` | 管家连接微信时最先访问的 iLink 地址（之后用 iLink 返回的地址）。只给测试用：端到端测试设成回环地址上的替身服务；只接受 HTTPS 或回环地址上的 HTTP，见[管家：微信](../domains/20261206-steward_wechat.md#wechat) |
| `JANUS_CONNECTORS_URL` | `connectors_url` | 空 | 管家的 MCP 连接器预设（GitHub、Notion）连到的地址前缀，设了之后各预设连 `<前缀>/<预设>`。只给测试用：端到端测试设成回环地址上的替身服务，见[管家：连接器](../domains/20261206-steward_sources.md#connectors) |
| `JANUS_MAIL_URL` | `mail_url` | 空 | 管家的 Gmail 预设连的 IMAP 服务器，空时是 `imaps://imap.gmail.com:993`；回环地址上可以是明文的 `imap://`。只给测试用：端到端测试设成替身服务 |
| `JANUS_COMPUTER_USE_URL` | `computer_use_url` | 空 | 操作电脑的程序从哪里下载，空时是 OpenAI 的更新源；下载的程序一样要通过签名和公证的核对。只给测试用：端到端测试设成不存在的文件，测试不下载它 |
| `JANUS_APPLE_HELPER` | `apple_helper` | 空 | 管家读日历、提醒事项和备忘录用的程序，空时是服务旁边的 `janus-apple`（Janus.app 的 `Contents/MacOS/`）。端到端测试设成替身；源码运行的服务设成 `swift build` 构建出的 `janus-apple` |
| `JANUS_TRASH_DIR` | `trash_dir` | 空 | 管家整理文件夹时「移到废纸篓」改为移进这个目录，空时是系统的废纸篓。只给测试用：后端测试和端到端测试设成临时目录，不碰用户的废纸篓，见[整理文件夹](../domains/20261206-steward_sources.md#tidy) |
| `JANUS_LOCAL_REMOTES` | `local_remotes` | 空 | 设成 `1` 时，本机文件夹里的 Git 仓库（`file://` 或绝对路径）也能当远端：管家的 Wiki 能同步到那里，新建项目能从那里克隆；平时只接受 https 和 SSH。只给测试用：后端测试和端到端测试用本地的裸仓库代替远端，见[同步到 Git 仓库](../domains/20261206-steward_wiki.md#remote) |
| `JANUS_RUN_TOKEN_REFERENCE` | `run_token_reference` | 无 | 新建 Run 的 Token 用量参考值（正整数，非正数忽略）。应用将它和已上报用量一起展示，达到参考值后继续执行。数据版本 95 起叫这个名字，升级时把 `config.toml` 里的 `run_token_budget` 改成它 |

`config.toml` 示例：

```toml
addr = "127.0.0.1:7878"
node = "/opt/homebrew/bin/node"
max_concurrent_attempts = 3
max_running_runs = 8
max_agent_sessions = 12
max_open_chats = 8
```

不要把 `JANUS_ADDR` 改成非回环地址：接口仍只回答这台 Mac 上的本机应用，看板 MCP 端点却会暴露到网络上，见[安全边界](../operations/20261206-security_network.md#network_exposure)。

安装运行组件时调用的 `npm` 从 Janus 进程的 `PATH` 中查找。

<a id="test_timers"></a>
### 测试缩短的等待

下面几个等待时长只给测试用：端到端测试启动服务时用环境变量把它们调短，场景就不用实时等上几分钟。值是毫秒，必须是正整数，其他写法按没有设置处理；没有 `config.toml` 键。不设置时是默认值，后端的单元测试（`settings_shorten_only_the_waits_they_name`）断言这些默认值没有变。启动时它们写进所属部分的配置（`Configs::shorten`：`RunsConfig`、`AgentsConfig`、`StewardConfig`、`SessionsConfig`），代码只读这些配置。

| 环境变量 | 默认值 | 等的是什么 |
| --- | --- | --- |
| `JANUS_RETRY_AFTER_MS` | 30 秒（`RETRY_AFTER`） | 尝试失败后到再试一次，负责人会话断开后到重开，见 [Run 生命周期：重试](../domains/20261031-run_lifecycle.md#retry) |
| `JANUS_RUNTIME_CHECK_AFTER_MS` | 45 秒（`runtimes::FIRST_CHECK_AFTER`） | 服务启动后到第一次检查运行组件的新版本，见 [运行组件管理：检查更新](../architecture/20261031-runtimes.md#update_check) |
| `JANUS_STEWARD_TICK_MS` | 60 秒（`janus_steward::agent::work::TICK`） | 管家每隔多久检查一次简报、整理、回看和合并冲突到没到时间，读一次系统通知，看一次连接器到没到间隔；它们启动后依次在 1.5、1 和 1.1 个周期开始 |
| `JANUS_WAIT_NOTICE_AFTER_MS` | 30 分钟（`janus_session::watch::WAIT_NOTICE_AFTER`） | 目标 Run 排队多久、它的会话等空位多久后告诉用户；排队每隔这么久（最多 1 分钟）看一遍 |
| `JANUS_STALL_AFTER_MS` | 10 分钟（`STALL_AFTER`） | 会话多久没有动静算停滞，见 [Run 生命周期：停滞检测](../domains/20261031-run_lifecycle.md#watchdog) |

哪些测试的服务用了多短的值见[测试：端到端验证](../operations/20261031-testing.md#e2e)。

<a id="compile_time"></a>
## 编译期常量

| 名称（`orchestrator/run_state.rs`） | 值 | 作用 |
| --- | --- | --- |
| `MAX_ATTEMPTS` | 2 | 每个委派子任务的尝试次数 |
| `STARTUP_TIMEOUT` | 10 分钟 | Agent 启动和打开会话 |
| `IDLE_AFTER` | 10 分钟 | 会话闲置这么久、Run 里没有别的事需要它时，关掉它的 Agent 进程，见 [Agent 进程的上限与闲置回收](../domains/20261031-run_lifecycle.md#agent_seats) |
| `STEER_TIMEOUT` | 15 秒 | 发送打断、插入消息等控制指令 |
| `ACP_REQUEST_TIMEOUT`（`acp.rs`） | 30 分钟 | 单个 ACP 控制请求；`session/prompt` 不限时，见[时间限制](../domains/20261031-run_lifecycle.md#timeouts) |

构建时的环境变量 `JANUS_VERSION` 是服务报告的发布版本（`janus_base::config::VERSION`，`GET /api/meta` 的 `version`），没有设置时用 crate 版本。

<a id="agent_env"></a>
## 传给 Agent 的变量

Agent 子进程的环境由 `spec_for` 完整构造，按以下顺序叠加，后者不能覆盖前者中由 Janus 控制的变量：

1. **沙箱变量**（`sandbox_env`）：
   - 从宿主继承：`PATH`、`LANG`、`LC_ALL`、`LC_CTYPE`、`LC_MESSAGES`、`TERM`、`USER`、`LOGNAME`、`SHELL`、`TZ`、`SSH_AUTH_SOCK`。
   - 指向 Agent 自己目录的：`HOME`、`XDG_CONFIG_HOME`、`XDG_DATA_HOME`、`XDG_STATE_HOME`、`XDG_CACHE_HOME`、`TMPDIR`。
   - `JANUS_AGENT_ID`。
   - 隔离的 `HOME` 里，用户目录的每一项都链接到原位置，只有「不带给 Agent 的路径」不放进去，见[安全边界：本机环境](../operations/20261031-security.md#host_env)。
2. **这种 Agent 的默认值**（`Profile::default_env`）：Claude Code 为 `API_TIMEOUT_MS=120000`（见[模型请求的超时](20261031-acp_integration.md#request_timeout)），Codex 没有。
3. **用户配置的变量**：Agent 设置中的环境变量文本，以及「复制本机配置」带来的凭据变量。可以改写或用空值去掉第 2 步的默认值；`HOME`、`XDG_*`、`TMPDIR`、`PATH`、各种 Agent 的配置目录变量、`CLAUDE_SECURESTORAGE_CONFIG_DIR` 和 `JANUS_` 开头的变量在这里设置无效（`is_sandbox_var`）。
4. **这种 Agent 的变量**：

| Agent 类型 | 变量 |
| --- | --- |
| Codex | `CODEX_HOME`；在 Agent 上填了命令路径（`commandPath`）时 `CODEX_PATH`；自定义 API 时 `OPENAI_API_KEY`，填写 Base URL 时还有 `CODEX_CONFIG`、`MODEL_PROVIDER` |
| Pi | `PI_CODING_AGENT_DIR`；`PI_ACP_PI_COMMAND`（Janus 的启动器）、`JANUS_NODE` 和这个会话的 `JANUS_PI_LAUNCH`，见 [Pi 的启动](20261031-acp_integration.md#pi_launch)。「自定义 API」的接口格式、地址、Key 和默认模型在 `JANUS_PI_PROVIDER` 里交给启动器，见 [Pi 的自定义 API](20261031-acp_integration.md#pi_gateway)；写在环境变量里的厂商 Key（如 `DEEPSEEK_API_KEY`）取自第 3 步 |
| Claude Code | `CLAUDE_CONFIG_DIR`、`CLAUDE_CODE_DISABLE_BACKGROUND_TASKS=1`、`CLAUDE_CODE_DISABLE_AUTO_MEMORY=1`。在 Agent 上填了命令路径（`commandPath`）时设置 `CLAUDE_CODE_EXECUTABLE`，订阅登录时设置 `CLAUDE_CODE_OAUTH_TOKEN`。选择「自定义 API」时，服务地址、模型和凭据均取自第 3 步，可使用 `ANTHROPIC_AUTH_TOKEN` 或 `ANTHROPIC_API_KEY` |
| OpenCode | `OPENCODE_CONFIG_DIR`、`OPENCODE_DISABLE_AUTOUPDATE=1`，以及这个会话的 `OPENCODE_CONFIG_CONTENT`（Skill 目录、系统层文件，以及只放行 Janus 自己的工具的 `permission` 规则），见 [OpenCode 的启动](20261031-acp_integration.md#opencode_launch)和[放行 Janus 自己的工具](20261031-acp_integration.md#opencode_own_tools)。「自定义 API」的厂商 Key（如 `DEEPSEEK_API_KEY`）取自第 3 步 |
| Antigravity | `AGY_CLI_DISABLE_AUTO_UPDATE=1`；选 Gemini API Key 时 `GEMINI_API_KEY`。配置目录不是变量，是启动参数 `--gemini-dir`；没有选权限模式时另加 `--dangerously-skip-permissions`，见[权限参数](20261031-acp_integration.md#antigravity_permissions) |
| Grok | `GROK_HOME`、`GROK_DISABLE_AUTOUPDATER=1`、`GROK_FOLDER_TRUST=0`；选 xAI API Key 时 `XAI_API_KEY`，见 [Grok 的启动方式](../operations/20261213-security_sources.md#grok)。复制本机配置时自定义模型的 Key 在隔离目录的 `config.toml` 里，`env_key` 引用的变量取自第 3 步 |

<a id="adapter_paths"></a>
## 运行组件路径

运行组件装在 `$JANUS_HOME/cache/runtimes/<id>/`，会话从 `current` 指向的版本目录启动，入口文件取自包的 `package.json` 的 `bin` 字段。详见 [运行组件管理](../architecture/20261031-runtimes.md)。
