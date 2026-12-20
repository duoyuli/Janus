# 架构文档索引

> 上级索引：[工程文档](../index.md)

## 范围

本分类记录 Janus 的组件、进程模型、模块边界、存储布局，以及 macOS 应用的结构。Run 与子任务的状态规则归入[领域](../domains/index.md)，对外接口和事件格式归入[接口](../interfaces/index.md)。文档列表之后是本分类的总览：[设计原则](#principles)、[组件](#components)和[一次 Run 的数据流](#run_data_flow)，第一次修改编排器时读。

## 文档列表

### 编排器

- [模块与启动顺序](20261116-modules.md)：编排器的目录划分、各部分的分层、`App` 的方法分布、由架构测试守住的规则和进程的启动顺序。阅读时机：第一次修改编排器，调整模块职责、分层或启动流程，新加一条由架构测试检查的约定。
- [源码文件：入口、基础机制与设置对象](20261213-module_files_setup.md)：`main.rs`、`start.rs`、`cli/`、`api/`、`app/`、`setup/`、`janus-base`、`janus-agents`、`janus-library`、`janus-kernel`、`janus-store` 等目录下每个文件的职责。阅读时机：需要确定入口、基础机制、Agent、设置对象、资源库或存储的某项职责在哪个文件。
- [源码文件：会话、记录与各功能](20261213-module_files_records.md)：会话层、记录、持有者、视图、`janus-runs`、`janus-solos`（Solo、对话、团队记忆、值班）、`janus-holding`（交汇处和收件箱）和 `steward/` 下每个文件的职责。阅读时机：需要确定会话、记录、视图、目标 Run 或各功能的某项职责在哪个文件。
- [数据模型与存储](20261031-data_model.md)：Janus home 中的数据、SQLite 表、Run 快照和输出。阅读时机：修改 `backend/crates/janus-store/`、`backend/crates/janus-kernel/src/records/mod.rs`、数据目录结构、表结构、输出保存或快照内容。
- [检索](20261214-search.md)：团队记忆、Wiki 和信息源条目共用的切词（NFKC、拉丁文字按词、汉字假名谚文切相邻两字）、BM25 排序，信息源条目的全文索引和评测集。阅读时机：修改 `backend/crates/janus-base/src/search.rs`、`recall`、`wiki_search` 或 `search_items` 的检索，或查某句话为什么找不到。
- [数据升级](20261213-data_migrations.md)：数据版本的升级时机、备份、迁移的写法、登记的结构和快照，以及每个数据版本的迁移做了什么。阅读时机：改了存储的数据要加迁移，修改 `backend/crates/janus-migrations/src/` 或 `backend/src/app/data_shape.rs`，查某个数据版本改了什么。
- [运行组件管理](20261031-runtimes.md)：运行组件清单、按版本存放、按需安装、安装步骤、自动升级、固定与回滚、对运行中会话的影响。阅读时机：修改 `backend/crates/janus-agents/src/runtimes/mod.rs`、新增一种 Agent，或排查运行组件安装和升级问题。

### macOS 应用

- [macOS 应用](20261031-frontend.md)：应用的形态、与 Janus 服务的关系（连接或启动包内服务、端口被占用）、源码结构、读服务端的状态、同步方式、系统权限、应用内更新、反馈和系统通知。阅读时机：第一次修改 `frontend/macos/`，排查应用连不上服务或界面状态不对，修改同步、权限检查或更新。
- [macOS 应用的页面](20261206-macos_screens.md)：侧栏和团队这一侧的页面：团队首页、团队设置与共享资料、值班、团队记忆、任务页、跨 Run 的收件箱和文档查看。阅读时机：修改这些页面，或新增、修改需要在页面上展示的事件。
- [macOS 应用的设置](20261217-macos_settings.md)：「设置」面板的各栏：通用、关于、权限，Agent，数字员工和它的权限编辑，资源库和 MCP 编辑器，服务端写好的设置页文字，本机环境和手机访问。阅读时机：修改 `JanusSettings/` 下的页面，或 `backend/crates/janus-setup/src/view/`、`backend/crates/janus-library/src/view/` 给设置页的结果。
- [macOS 应用的新手引导和演示](20261217-macos_onboarding.md)：第一次打开时的新手引导，以及「观看演示」的步骤、录像和回放。阅读时机：修改 `GuideSheet`、`JanusState/Guide.swift`、`JanusState/Tour*.swift`、`JanusShell/Tour*.swift`，或重新打开引导、开始演示的入口。
- [macOS 应用的任务页](20261206-macos_run_page.md)：一个 Run 的页面：和负责人的对话、请求卡片、diff 和交付的审阅、验收证据、用量账本和时间段用量。阅读时机：修改任务页的工作台、右栏、交付卡片或用量显示，`backend/crates/janus-view/src/` 给任务页的结果，或审批、表单和提问卡片。
- [macOS 应用的会话卡片](20261213-macos_session_card.md)：会话卡片的状态和控制项、输入框的建议和撤回、只建一段行和跟随最新内容、一轮怎样显示、实时预览、会话的资源和会话中的消息。阅读时机：修改 `JanusSession/Session*.swift`、`backend/crates/janus-view/src/` 里会话的行、轮次、建议和预览，或会话的滚动和消息显示。
- [macOS 应用的管家页](20261206-macos_steward_pages.md)：管家的对话、简报、转交、上下文（信息源、连接的账号、Wiki、操作记录）和「设置 › 管家」。阅读时机：修改 `JanusSteward/Steward*.swift` 或管家的视图（`backend/crates/janus-steward/src/view/mod.rs`）。
- [macOS 应用的界面约定](20261206-macos_ui_conventions.md)：界面文案、标题层级、五种弹出层的分工、跳转与返回、动效、控件和快捷键、发送键和 SwiftUI 的实现约束。阅读时机：写或改界面文字，加页面、表单、弹出层、菜单、控件或快捷键，改 SwiftUI 视图结构或性能相关代码。

### Web 客户端

- [Web 客户端](20261126-web.md)：`frontend/web/` 中在手机上跟进任务、回答请求的浏览器客户端：嵌进服务的方式、构建、跟进服务端、各页读什么、共用的翻译、布局和配对。阅读时机：修改 `frontend/web/`、`backend/crates/janus-assets/build.rs` 或 `backend/src/api/web.rs`。

<a id="principles"></a>
## 设计原则

`backend/crates/janus-runs/src/orchestrator/mod.rs` 的模块注释定下了分工（它的子模块各管 `Runs` 的一部分，见[模块划分](20261116-modules.md#modules)）：

- **负责人 Agent 决定做什么**：目标模式下，负责人决定是否协作、怎么拆成子任务。
- **编排器决定何时做、由谁做**：只有编排器改变子任务状态，并按依赖调度。
- **编码 Agent 决定怎么做**：每个 Agent 按自己的权限模式工作，Janus 不改写它们的行为。
- **事实先落库**：每次状态变化都先作为事件写入 SQLite，再广播给界面。界面状态完全由事件推导，重启后的内存状态也从事件重建。

这些原则的取舍见 [ADR：事件是唯一事实来源](../decisions/20261031-events_as_source_of_truth.md)。

<a id="components"></a>
## 组件

```text
macOS 应用（frontend/macos/，SwiftUI）
  │  REST + SSE（应用找到或启动编排器，见 macOS 应用）
  ▼
Rust 编排器（backend/，axum + tokio）
  ├── HTTP 服务：设置、Run、操作、事件流、输出读取
  ├── 编排器 App：Run 驱动、调度、尝试、验证、交付、恢复
  ├── 共享看板 MCP 服务：/mcp/{owner}/{id}/{token}/lead 和 /mcp/run/{id}/{token}/subtask/{subtask}
  ├── MCP 路由（janus-tools）：上面两个路径加 /tools
  ├── ACP 客户端（官方 agent-client-protocol SDK）：JSON-RPC 2.0 over stdio
  └── SQLite：配置、Run、事件、尝试、输出
  │  stdio（每个会话一个子进程）
  ▼
运行组件（~/.janus/cache/runtimes/，按需安装）
  ├── @agentclientprotocol/codex-acp         → Codex CLI
  ├── @agentclientprotocol/claude-agent-acp  → Claude Code
  ├── pi-acp（版本随 Janus 锁定）            → Pi
  ├── @opencode/cli（opencode acp）          → OpenCode
  ├── agy（Google 发布服务器，agy acp）      → Antigravity
  └── @xai-official/grok（grok agent stdio） → Grok
  │
  ▼
用户选择的工作目录（任务直接在这里读写）
```

| 组件 | 说明 |
| --- | --- |
| 编排器进程 | 一个 Rust 二进制 `janus`，默认监听 `127.0.0.1:7878`。进行中的 Run 保存在内存的 `App.runs` 中，事实写入 SQLite |
| ACP 子进程 | 每个 ACP 会话启动一个独立的运行组件子进程（负责人、子任务的尝试、对话、值班各自的会话），总数受座位上限约束、闲置时回收，见 [Agent 进程的上限与闲置回收](../domains/20261031-run_lifecycle.md#agent_seats)。环境变量由 Janus 完整构造，见[安全边界](../operations/20261031-security.md#agent_isolation) |
| 看板 MCP 服务 | 编排器自己提供的 HTTP MCP 端点，供负责人和协作者会话调用，见[看板 MCP 工具](../interfaces/20261031-board_mcp.md) |
| Web 客户端 | `frontend/web/` 中的浏览器客户端，在手机上跟进任务、回答让任务停下来的请求；编译时嵌进编排器，由编排器提供，见 [Web 客户端](20261126-web.md) |
| macOS 应用 | `frontend/macos/` 中的 SwiftUI 应用。安装包内带编排器和 Node.js；打开时连接已有的编排器，没有就启动包内的，见 [macOS 应用](20261031-frontend.md) |
| 运行组件管理 | 按需下载、升级、回滚 运行组件，见 [运行组件管理](20261031-runtimes.md) |
| 管家 sidecar | `backend/crates/janus-assets/sidecar/` 中的 Node.js 进程（pi SDK），编译进 `janus`，用到时装进 `~/.janus/cache/steward/<版本>/`；每次唤醒启动一个，和 ACP 会话无关，见[管家](../domains/20261202-steward.md#sidecar) |

<a id="run_data_flow"></a>
## 一次 Run 的数据流

以默认的目标模式为例：

1. 用户在团队提交目标（`POST /api/runs`）。Janus 把成员、数字员工、模型、权限模式、Skill 和 MCP 做成快照，写入 `runs.snapshot`。
2. Janus 启动负责人会话，接入看板 MCP 服务，先给负责人一段说明（团队名单、工作目录、协作机制；工具的用法只在工具说明里），再发送 `/goal <目标>`。
3. 负责人自行推进目标。需要协作时调用 `orchestrate` 提交编排；Janus 校验通过后把子任务写入看板。
4. 调度器按依赖启动子任务。每次尝试是一个新的 ACP 会话，协作者用 `submit` 交结构化结果，Janus 核对结果的结构（不运行验证命令）并保存输出；需要独立验证时由负责人在编排中安排。
5. 协作者的进展、提问和结果都写成事件。负责人用 `wait` 读取，用 `reply` 回答。
6. 负责人的目标结束、且没有子任务还在执行或可以启动时，Janus 生成交付结果；Git 仓库上的任务同时把结果提交并合并回任务开始时的分支，合并不下去时交给负责人处理。用户核对后验收。

整个过程中，Agent 发出的审批请求（`session/request_permission`）和表单请求（`elicitation/create`）都转给用户，在应用中统一渲染。

详细规则见 [Run 生命周期](../domains/20261031-run_lifecycle.md) 和[目标模式与共享看板](../domains/20261031-goal_mode.md)。
