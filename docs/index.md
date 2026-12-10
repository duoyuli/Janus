# Janus 工程文档

> Project Doc 根索引。按「阅读时机」进入相关分类，只读任务用得上的章节。

## 项目

Janus 是本地优先的多 Agent 协作工作空间。它通过 ACP（Agent Client Protocol）连接 Codex、Claude Code 和 Pi，让一个负责人 Agent 带着一组协作者完成用户给出的目标，并把每一次会话、编排、审批、输出和交付都记录成可回放的事件。

Janus 是单机、单用户的工具：编排器只在本机运行。Git 仓库上的每个任务在自己的 worktree 中修改文件，每次交付时由 Janus 提交并合并回任务开始时的分支；非 Git 目录中任务直接修改用户选择的目录。

<a id="glossary"></a>
## 核心术语

这张表是 Janus 领域名字的唯一来源：新的代码、存储、路由、文档和界面文字都用这里的名字，界面上叫什么，代码和存储里就叫什么。一个概念只有一个名字；要改名时先改这张表，再全仓库跟着改。

| 中文界面 | 英文界面 | 代码、存储、路由 | 含义 |
| --- | --- | --- | --- |
| Agent | Agent | `agent`、`Agent`（`configs.kind` 为 `agent`），接口 `/api/agents`，命令行 `janus agent`，Janus home 的 `data/agents/<id>/`；数字员工和成员的 `agent` 字段指向它 | 一个可启动的编码 Agent，带独立配置目录和凭据 |
| — | — | Agent 的 `base` 字段、`Runtime` | 基础运行时：Agent 的底层类型 `codex`、`claude` 或 `pi`（Pi 只做协作者和对话） |
| 运行组件 | Runtime | ACP 适配器：`adapters.rs`、接口 `/api/adapters`、Janus home 的 `cache/adapters/` | Agent 启动用的组件及其版本；界面不说「适配器」 |
| 数字员工 | Digital Employee | `employee`、`Employee`（`configs.kind` 为 `employee`），接口 `/api/employees`、`/api/employee-groups`、`/api/setup/employees`，命令行 `janus employee`，Janus home 的 `data/employees/` | 绑定一个 Agent，指定名字、职责、模型、推理强度、会话控制项和指令；资源库的 Skill 和 MCP 给所有数字员工，不按数字员工选择 |
| 指令 | Instructions | 数字员工的 `prompt`，成员的 `employee_prompt`，注入时由 `standing_instructions` 拼出 | 数字员工自己的做事方法 |
| 会话控制项 | — | `controls`、数字员工的 `session` | Agent 在 ACP 会话中声明的可选项，例如 Codex 的沙箱预设、Claude Code 的权限模式 |
| 权限 | Permissions | `permission: true` 的控制项 | 会话控制项中决定 Agent 能做什么的那些，数字员工编辑器的「权限」只显示它们 |
| 团队 | Team | `team`、`Team`、`TeamMember`（`configs.kind` 为 `team`），接口 `/api/teams`，Run 快照的 `runs.config["team"]` | 一个本机目录加一组数字员工，其中一名是负责人 |
| 共享资料 | Shared Context | `Team.shared_context`（存储和接口里的键是 `sharedContext`），接口 `/api/teams/{id}/shared-context/draft` | 团队里用户写给每个任务的背景，创建 Run 时写进快照 |
| 分身 | Clones | 团队成员的 `clones`（`TeamMember.clones`，上限 `MAX_CLONES`） | 一名协作者在一个团队里能同时开的会话数 |
| 任务 | Run | `run`、`Run`、`runs` 表、`RunKind`，接口 `/api/runs`，Web 地址 `/runs` | `runs` 表中的一条记录，按类型（`kind`）分四种：在团队中提交的一个目标（`goal`），从创建到验收的全过程，界面上的「任务」就是它；[对话](domains/20261120-chats.md)（`chat`）；[团队值班](domains/20261121-loops.md)的会话（`loop`）；[团队记忆](domains/20261123-team_memory.md)的整理（`consolidation`）。各类型的差异集中在 `RunKind` |
| 对话 | Chat | `RunKind::Chat`，接口 `/api/chats`，快照的 `chat`（`{with, dir}`） | 和一个 Agent 或一名数字员工的一对一对话，没有团队和验收 |
| 项目 | Project | `project`（`NewChat.project`、`/api/chats/projects`、快照的 `chat.dir` 为 `project`，即 `ChatDir::Project`） | 对话选的用户自己的文件夹：对话直接在里面改，不建副本，删除对话不影响它；不选时对话在自己的目录里 |
| 值班 | Loop | `RunKind::Loop`、`LoopDef`（`configs.kind` 为 `loop`），接口 `/api/loops` | 团队里按时间表开工的负责人会话 |
| 团队记忆 | Team Memory | `memories` 表、`Memory`，接口 `/api/memories` | 负责人和协作者写下、之后的 Run 读到的笔记 |
| 整理 | Consolidate | `consolidation`（`RunKind::Consolidation`、`/api/memories/consolidations`、`memory.consolidated`，Janus home 的 `consolidations/` 目录） | 负责人合并、改正、删掉团队记忆的一次 Run |
| 成员 | — | `member`、`Member`、`Run.members`、快照里的 `runs.config["members"]`、`member.status` 事件、`attempts.member` 列 | Run 创建时数字员工的快照；负责人的 id 固定为 `lead` |
| 负责人 | Lead | 成员的 `lead` | 用 `/goal` 推进目标的 Agent（Claude Code 或 Codex） |
| 协作者 | Collaborator | 负责人以外的成员 | 做子任务的成员 |
| 说明 | — | `*_collaboration` 函数（`goal_collaboration`、`subtask_collaboration`、`loop_collaboration` …）、`SystemPart::Collaboration` | Janus 在会话开始时注入的协作机制（团队名单、看板、工作目录） |
| 编排 | — | `orchestrate` 工具、`orchestration.*` 事件 | 负责人提交的一组子任务 |
| 看板 | Board | `board_*` 函数、看板 MCP 工具，底层是事件日志 | 负责人和协作者交换子任务、进展、阻塞、提问的通道 |
| 子任务 | Subtask | `subtask`（`SubtaskDef`、`subtask.*` 事件、各表的 `subtask` 列） | 看板上的一项工作 |
| 尝试 | Attempts | `attempts` 表、`attempt.*` 事件 | 子任务的一次执行，对应一个新的 ACP 会话 |
| 工作目录 | Working Directory | `workdir`（`attempts.workdir` 列） | Run 或尝试实际修改文件的目录，见 [Run 的工作目录](domains/20261206-run_workdir.md) |
| 输出 | Output | `outputs` 表 | 尝试结束时保存的回复和 diff |
| 交付物 | Delivery | `run.delivered` 事件 | 负责人最后交给用户的结果 |
| Artifact | Artifact | `publish_artifact` 工具、`artifact.published` 事件、`RunDirs::artifacts` | Agent 交给用户看的 HTML 页面，每次发布一个不可变的版本 |
| 排队 | Queued | 派发队列：`max_running_runs`，状态 `queued`，`orchestrator/queue.rs` | 目标 Run 等派发队列的名额（同时在做的目标数） |
| 等空位 | Waiting for a Seat | 座位：`max_agent_sessions`，`member.status` 的 `waiting_for_seat` | 会话等 Agent 进程的座位 |
| 管家 | Steward | `steward`，接口 `/api/steward/*` | 用户自己的 Agent，和团队、对话分开，在 pi SDK 的 sidecar 中运行，见[管家](domains/20261202-steward.md) |
| 简报 | Briefs | 管家的 `brief`（`steward/briefs.rs`、`/api/steward/brief`、`/api/steward/briefs`） | 管家每天写给用户的简报 |
| 系统通知 | — | 管家信息源的 `notifications`（`steward_notification_cursors` 表） | 管家的一种信息源：从 macOS 通知中心读到的通知，见[系统通知](domains/20261206-steward_sources.md#notifications) |

<a id="homonyms"></a>
### 容易混的名字

下面这些名字字面相近，指的是不同的东西，写的时候按左边的意思选词：

- **任务 / 子任务**：「任务」只指 Run（英文 Run，代码 `run`）；看板上的一项工作是「子任务」（Subtask，`subtask`）。代码里还有别人的 task：Swift 的 `Task` 和 `.task`、tokio 的 task、MCP 的 task 方式调用，它们不是 Janus 的概念。
- **说明 / 指令 / 简报 / 共享资料**：说明是 Janus 注入的协作机制（`*_collaboration`）；指令是数字员工自己的做事方法（`Employee.prompt`）；简报是管家写给用户的（`brief`）；共享资料是用户写给团队每个任务的背景（`sharedContext`）。Agent 级的「自定义提示词」（`Agent.prompt`）又是另一样。
- **工作目录 / 团队**：工作目录（`workdir`）是 Run 或尝试实际修改文件的目录；团队（`team`）是一个本机目录加一组数字员工，团队的目录是 `Team.path`。
- **名额 / 座位 / 分身**：名额是派发队列同时在做的目标数（英文 slot，`max_running_runs`），目标 Run 等名额叫「排队」；座位是同时开着的 Agent 进程数（英文 Seat，`max_agent_sessions`），会话等座位叫「等空位」；分身是一名协作者在一个团队里能同时开的会话数（`clones`）。代码里的 `slot` 只指派发队列的名额，不把分身叫 slot。
- **Agent / 成员 / 运行组件**：Agent 是用户配置的编码 Agent（`agent`）；成员是 Run 里数字员工的快照（`member`），成员的 `agent` 字段指向它用的 Agent；运行组件是启动 Agent 用的 ACP 适配器（adapter）。代码里的 `Connection` 只指数据库、网络和 ACP 连接。
- **对话 / 会话**：对话是一种 Run（`chat`）；会话是和 Agent 的一次 ACP 连接（session），任何 Run 都有会话。
- **整理（团队记忆）/ 整理（管家）**：团队记忆的整理是 `consolidation`；管家整理下载等文件夹是 `tidy`。
- **输出 / 交付物 / Artifact**：输出是每次尝试留下的回复和 diff；交付物是负责人最后交给用户的；Artifact 是 Agent 发布给用户看的 HTML 页面。
- **项目 / 团队目录**：项目是对话选的文件夹（`project`）；团队目录是团队的 `path`。

## 仓库结构

- `backend/`：Rust 编排器（Cargo 包名 `janus`），各模块的职责见[模块与启动顺序](architecture/20261116-modules.md#modules)。`employees/` 是默认数字员工，一人一个 Markdown 文件，格式见[默认数字员工](domains/20261031-agents_and_employees.md#product_launch_employees)；`pi/` 放和 Pi 有关、编译进 `janus` 的 Node.js 脚本：`pi/adapters/` 是 Pi 运行组件的启动器和扩展，安装 Pi 时写进它的版本目录；`pi/steward/` 是管家的 sidecar（pi SDK），用到时安装；`tests/` 是 Cargo 的集成测试（顶层每个 `.rs` 编成一个测试程序），`tests/fixtures/` 放各端测试共用的替身 ACP Agent、用量用例、数据结构快照和旧版本的样本数据；`e2e/` 是各端共用的端到端测试工具，`all.py` 是 `just e2e` 的入口。
- `frontend/`：所有客户端，一个客户端一个目录，各自的端到端测试在自己的 `e2e/` 里，总体见[端到端验证](operations/20261031-testing.md#e2e)。
  - `frontend/macos/`：macOS 应用（SwiftUI），源码结构见 [macOS 应用](architecture/20261031-frontend.md#source_layout)。
  - `frontend/web/`：Web 客户端（TypeScript、Vite、Preact），在手机上跟进任务、回答让任务停下来的请求，构建后嵌进编排器，见 [Web 客户端](architecture/20261126-web.md)。
- `docs/`：本文档库。`docs/assets/` 放 README 和文档引用的图片：应用图标、界面截图（[怎样重拍](operations/20261206-e2e_tests.md#screenshots)），以及 `wechat/` 里 README 在微信中派活的示意图（仿微信的页面，不是应用截图，由同目录的 HTML 渲染，命令写在 `wechat.css` 开头）。`docs/assets/`、`docs/changelog/`（按月归档的更新记录），以及根目录的 `README.md`、`CHANGELOG.md`、`LESSONS.md`（`AGENTS.md` 各条规则的来由）都不是文档库的成员。
- `justfile`：开发、构建、安装和服务命令，见[部署方案](operations/20261031-deployment.md)。`.github/workflows/`：测试和发布工作流，见 [CI 与发布](operations/20261101-ci_release.md)。
- `examples/calc/`：最小示例项目，用作团队目录前先复制到仓库之外。

仓库只放代码，数据库、ACP 适配器、输出、配置和日志都在 Janus home（默认 `~/.janus`），见[部署方案](operations/20261031-deployment.md#layout)。

## 文档范围

本库记录需要跨多个代码位置才能理解的 Janus 工程知识，只写当前的工程事实。怎样读章节、什么时候跟进锚点、文档怎样命名和维护，见 `project-doc` skill。

## 分类

- [架构](architecture/index.md)：设计原则、组件与一次 Run 的数据流（写在分类索引中），模块与启动顺序、存储布局、ACP 适配器管理、macOS 应用、Web 客户端。阅读时机：修改模块边界、启动流程、SQLite 表、数据目录、适配器安装与升级，新增内置运行时，或改动 `frontend/` 下客户端的页面结构。
- [领域](domains/index.md)：协作三方（负责人、协作者和编排器各能做什么）、Run 生命周期与工作目录、目标模式与共享看板、Agent / 数字员工 / 团队与权限模式、对话、团队值班、团队记忆、资源库、时区，以及管家（总览、存储、信息源、Wiki、微信、跟进与团队六篇）。阅读时机：涉及 Run 或子任务状态、调度、重试、验证、交付、恢复、负责人行为、协作者提问、权限模式、数字员工配置、数字员工的 Skill 和 MCP 资源，或对话、值班、团队记忆、管家的规则。
- [接口](interfaces/index.md)：HTTP API（通用、Run、Run 的视图与用量、管家四篇）、事件、看板 MCP 工具、ACP 集成、`janus` 命令行和配置项。阅读时机：改动路由、Run 操作、事件类型或字段、MCP 工具、ACP 请求与 `_meta`、`janus` 命令、环境变量或 `config.toml`。
- [运维](operations/index.md)：部署方案（目录规范、安装、服务、升级）、CI 与发布、运行手册、测试、安全边界。阅读时机：安装、启动、升级或卸载 Janus，修改 `justfile`、CI 工作流或打包脚本，发布版本，排查失败的 Run，运行或编写测试，评估隔离与凭据风险。
- [决策](decisions/index.md)：架构决策记录（ADR）。阅读时机：想改变负责人模式、工作目录模型、权限设计、看板通道、事件存储、Agent 隔离方式、数据存放位置或适配器安装方式之前。
- [研究](research/index.md)：外部多 Agent 协作与 Agent Team 的定期观察报告，以及给本项目的借鉴建议。阅读时机：评估是否引入外部产品设计，或查找某次研究结论和来源。报告是判断，不是当前实现的说明。
- [审查](review/index.md)：代码审查和审计报告，记录审查当天的问题清单、证据和修复建议。阅读时机：查某个审查问题（如 J 编号）的来由，或安排新的审查。报告是时点快照，不代表当前实现。
