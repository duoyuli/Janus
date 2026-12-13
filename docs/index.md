# Janus 工程文档

> Project Doc 根索引。按「阅读时机」进入相关分类，只读任务用得上的章节。

## 项目

Janus 是本地优先的多 Agent 协作工作空间。它通过 ACP（Agent Client Protocol）连接 Codex、Claude Code、Pi、OpenCode、Antigravity 和 Grok，让一个负责人 Agent 带着一组协作者完成用户给出的目标，并把每一次会话、编排、审批、输出和交付都记录成可回放的事件。

Janus 是单机、单用户的工具：编排器只在本机运行。Git 仓库上的每个任务在自己的 worktree 中修改文件，每次交付时由 Janus 提交并合并回任务开始时的分支；非 Git 目录中任务直接修改用户选择的目录。

<a id="glossary"></a>
## 核心术语

这几张表是 Janus 领域名字的唯一来源：新的代码、存储、路由、文档和界面文字都用这里的名字，界面上叫什么，代码和存储里就叫什么。一个概念只有一个名字；要改名时先改这里，再全仓库跟着改。退役的旧名登记在架构测试的 `RETIRED_NAMES`（`backend/tests/architecture.rs`），服务端和两个客户端的源码里不能再出现。

### Agent、数字员工和团队

| 中文界面 | 英文界面 | 代码、存储、路由 | 含义 |
| --- | --- | --- | --- |
| Agent | Agent | `agent`、`Agent`（`configs.kind` 为 `agent`），增改删经 `/api/setup/agent`，其余接口在 `/api/agents/…`，命令行 `janus agent`，Janus home 的 `data/agents/<id>/`；数字员工和成员的 `agent` 字段指向它 | 一个可启动的编码 Agent，带独立配置目录和凭据 |
| Agent 类型 | Agent Type | Agent 的 `kind`、`AgentKind`，Run 快照成员的 `kind`，`/api/meta` 的 `kinds` | Agent 的底层类型：`codex`、`claude`、`pi`、`opencode`、`antigravity` 或 `grok`（Pi 和 Antigravity 只做协作者和对话） |
| — | — | `Profile`、`AgentKind::profile()`，`Driver`（驱动），`backend/src/agents/kinds/` | 一种 Agent 类型在 Janus 里的全部做法：`Profile` 写事实（启动、登录、会话、`/goal`、Skill 包、会话记录），`Driver` 写它自己的代码（登录带来的变量、会话的 `_meta`、复制本机配置）；只在代码里，界面不出现 |
| 命令路径 | Command Path | Agent 的 `commandPath` | Agent 自己的命令行程序（`codex`、`claude`）的路径，空着时用运行组件自带的 |
| 检查 | Check | `/api/agents/{id}/check`，Agent 的 `status`（`unchecked`、`checking`、`ok`、`error`）、`checkStartedAt`，Janus home 的 `logs/agents/<id>/check.log` | 保存 Agent 后自动做的配置检查 |
| 运行组件 | Runtime | `runtime`：`agents/runtimes/`、接口 `/api/runtimes`，Janus home 的 `cache/runtimes/`、`logs/runtimes/`，仓库的 `backend/src/agents/kinds/pi/` | 启动 Agent 用的组件（ACP 适配器，或 Agent 自己带 ACP 模式的程序）及其版本；界面和代码都不说「适配器」 |
| 数字员工 | Digital Employee | `employee`、`Employee`（`configs.kind` 为 `employee`），增改删经 `/api/setup/employee`，其余接口在 `/api/employees/…`、`/api/employee-groups/…`，命令行 `janus employee`，Janus home 的 `data/employees/` | 绑定一个 Agent，指定名字、职责、模型、推理强度、会话控制项和指令；资源库的 Skill 和 MCP 给所有数字员工，不按数字员工选择 |
| 职责 | Duty | 数字员工和成员的 `duty`，默认数字员工文件的 `duty:` | 数字员工负责什么，负责人按它派子任务 |
| 头像 | Avatar | 数字员工的 `color`、`initials` 和图片 `avatar`，`EmployeeField::Avatar` | 数字员工的头像 |
| 可以在对话里提议数字员工 | — | 数字员工和成员的 `proposeEmployees`，工具 `propose_employees` | 打开后，这名数字员工能在对话里提议新建或修改数字员工 |
| 指令 | Instructions | 数字员工的 `prompt`，成员的 `employeePrompt`，注入时由 `standing_instructions` 拼出 | 数字员工自己的做事方法 |
| 会话控制项 | — | `controls`、数字员工的 `session` | Agent 在 ACP 会话中声明的可选项，例如 Codex 的沙箱预设、Claude Code 的权限模式 |
| 权限 | Permissions | `permission: true` 的控制项 | 会话控制项中决定 Agent 能做什么的那些，数字员工编辑器的「权限」只显示它们；「设置 › 权限」是 macOS 授权，另一回事 |
| 团队 | Team | `team`、`Team`、`TeamMember`（`configs.kind` 为 `team`），增改删经 `/api/setup/team`，其余接口在 `/api/teams/…`，Run 快照的 `runs.snapshot["team"]` | 一个本机目录加一组数字员工，其中一名是负责人 |
| 共享资料 | Shared Context | `Team.shared_context`（存储和接口里的键是 `sharedContext`），接口 `/api/teams/{id}/shared-context/draft` | 团队里用户写给每个任务的背景，创建 Run 时写进快照 |
| 分身 | Clones | 团队成员的 `clones`（`TeamMember.clones`，上限 `MAX_CLONES`） | 一名协作者在一个团队里能同时开的会话数 |

### 任务

| 中文界面 | 英文界面 | 代码、存储、路由 | 含义 |
| --- | --- | --- | --- |
| 任务 | Run | `run`、`Run`、`runs` 表，接口 `/api/runs`，Web 地址 `/runs`（新建是 `/runs/new`） | `runs` 表中的一条记录：在团队中提交的一个目标，从创建到验收的全过程，界面上的「任务」就是它。目标 Run 在 Janus home 的 `data/`、`work/`、`logs/` 下各有一个 `goals/` 目录 |
| — | Solo | `Solo`、`SoloKind`、`solos` 表（`engine/solo`），接口 `/api/solos`，Web 地址 `/solos` | 一名 Agent 单独做的事，没有看板和交付，分三种：[对话](domains/20261120-chats.md)（`chat`）、[团队值班](domains/20261121-loops.md)的会话（`loop`）、[团队记忆](domains/20261123-team_memory.md)的整理（`consolidation`）。界面上不出现这个词，分别叫对话、值班、整理。一条记录是目标 Run 还是哪种 Solo 由 `RecordKind` 表示，见 [ADR](decisions/20261210-solos_and_session_layer.md) |
| — | Record | `engine/record`：`RecordKind`、`LogOwner`、状态 `RecordStatus`、失败原因 `RecordFailure`、整条记录的操作 `RecordOp`、目录 `RecordDirs`（`RecordKind::dirs`）、视图 `RecordView`（`App::record_view`）；`events`、`commands`、`memories`、`memory_revisions` 的 `record_id` 列，事件的 `recordId` | 一个目标 Run 或一个 Solo，两者共用的部分都按「记录」命名；界面上不出现这个词，只属于目标 Run 的仍叫 `run` |
| 快照 | — | `runs.snapshot`（接口里 Run 的 `snapshot`） | 创建 Run 时冻结的团队、成员、语言（`language`）、Token 用量参考值等，之后改设置不影响它 |
| 对话 | Chat | `SoloKind::Chat`，接口 `/api/chats`，快照的 `chat`（`{with, dir}`），Mac 的新对话页 `NewChatView` | 和一个 Agent 或一名数字员工的一对一对话，没有团队和验收 |
| 项目 | Project | `project`（`NewChat.project`、`/api/chats/projects`、快照的 `chat.dir` 为 `project`，即 `ChatDir::Project`） | 对话选的用户自己的文件夹：对话直接在里面改，不建副本，删除对话不影响它；不选时对话在自己的目录里 |
| 值班 | Loop | `SoloKind::Loop`、`LoopDef`（`configs.kind` 为 `loop`），接口 `/api/loops` | 团队里按时间表开工的负责人会话 |
| 团队记忆 / 记忆 | Team Memory / Memory | `memories` 表、`Memory`，接口 `/api/memories`，事件 `memory.remembered`、`memory.recalled`、`memory.forgotten` | 负责人和协作者写下、之后的 Run 读到的知识；其中一条也叫「记忆」，不叫笔记 |
| 整理 | Consolidate | `consolidation`（`SoloKind::Consolidation`、`/api/memories/consolidations`、`memory.consolidated`，Janus home 的 `consolidations/` 目录） | 负责人合并、改正、删掉团队记忆的一次 Solo |
| 正在开始 | Starting | Run 的状态 `starting`（`RecordStatus::Starting`），事件 `run.starting` | Run 已创建，负责人还没开始做；状态胶囊写「负责人上岗中」 |
| 成员 | Members | `member`、`Member`、`Hub::members`、快照里的 `runs.snapshot["members"]`（键用驼峰）、`attempts.member` 列，事件 `member.status`（`MemberStatus`，如 `waiting_for_approval`）、`member.message`、`member.thought`、`member.plan` | Run 创建时数字员工的快照；负责人的 id 固定为 `lead` |
| 负责人 | Lead | 成员的 `lead` | 用 `/goal` 推进目标的 Agent（Claude Code 或 Codex） |
| 协作者 | Collaborator | 负责人以外的成员 | 做子任务的成员 |
| 说明 | Team Collaboration | `*_collaboration` 函数（`goal_collaboration`、`subtask_collaboration`、`loop_collaboration` …）、`SystemPart::Collaboration`，`session.prompt` 的 `channel` 为 `collaboration` | Janus 在会话开始时注入的协作机制（团队名单、看板、工作目录），会话里显示为「团队协作说明」 |
| 编排 | — | `orchestrate` 工具、`orchestration.*` 事件 | 负责人提交的一组子任务 |
| 看板 | Board | `board_*` 函数、看板 MCP 工具，底层是事件日志 | 负责人和协作者交换子任务、进展、阻塞、提问的通道 |
| 子任务 | Subtask | `subtask`（`SubtaskDef`、`subtask.*` 事件、各表的 `subtask` 列），模块 `subtasks.rs` | 看板上的一项工作 |
| 描述 | Description | `SubtaskDef.description`，`orchestrate`、`retry` 的 `description` | 负责人写给做子任务的成员的内容 |
| 尝试 | Attempts | `attempts` 表（`agent` 列是所用 Agent 的 id）、`attempt.*` 事件（`attempt.started` 的 `agentName`、`kind`、`workdir`） | 子任务的一次执行，对应一个新的 ACP 会话 |
| 工作目录 | Working Directory | `workdir`（`runs.workdir`、`attempts.workdir` 列，`run.created` 和 `attempt.started` 的 `workdir`） | Run 或尝试实际修改文件的目录，见 [Run 的工作目录](domains/20261206-run_workdir.md) |
| 工作台 | Workbench | Mac 的 `RunPage.workbench`、`WorkbenchView`，右侧栏 `InspectorPanel`（服务端的 `page.inspector`） | 目标 Run 的主页面：和负责人的对话、会话标签和右侧栏 |
| 会话 | Session | session：`SessionKey`，Mac 的 `SessionCard`、`SessionScroll`、`RunModel.sessionTab` | 和 Agent 的一次 ACP 连接，任何 Run 都有会话；工作台上每名协作者的会话一个标签 |
| 审计日志 | Audit Log | Mac 的 `RunPage.audit`、`AuditView` | 一个 Run 的事件列表和回放 |
| 接管 / 交还 | Take Over / Hand Back | 动作 `takeOver`、`handBack`，事件 `session.taken_over`、`session.handed_back` | 用户接过一个会话自己说，再交还给 Agent |
| 摘要 | Summary | 会话行的 `summary`、`inSummary` | 折叠时显示的回复或结果的短版本 |
| 输出 | Output | `outputs` 表；改动的种类是 `subtask_changes`（子任务）和 `run_changes`（整个任务），放在 `changes/` 目录 | 尝试结束时保存的回复和改动（diff） |
| 交付物 | Delivery | `run.delivered` 事件（在用户自己的目录里直接改的，`merge.state` 为 `in_place`），Mac 的 `DeliveryCard` | 负责人最后交给用户的结果 |
| 验收 | Accept | 动作 `accept`，事件 `run.accepted` | 用户接受一次交付，结果合并回开始时的分支 |
| Artifact | Artifact | `publish_artifact` 工具、`artifact.published` 事件、`RecordDirs::artifacts` | Agent 交给用户看的 HTML 页面，每次发布一个不可变的版本 |
| 评论 | Comment | `PageComment`、`App::artifact_comments`，发回会话时的 `{comments}` | 用户在 Artifact 页面上写的评论和交上来的表单，一次发回会话 |
| Token 用量参考值 | Token Usage Reference | 快照的 `tokenReference`，新建 Run 的 `tokenReference`，`config.toml` 的 `run_token_reference` | 只用于显示的参考值，用到了也照常运行 |
| 排队 | Queued | 派发队列：`max_running_runs`，状态 `queued`，`orchestrator/queue.rs` | 目标 Run 等派发队列的名额（同时在做的目标数） |
| 等空位 | Waiting for a Seat | 座位：`max_agent_sessions`，`member.status` 的 `waiting_for_seat` | 会话等 Agent 进程的座位 |

### 收件箱和设置

| 中文界面 | 英文界面 | 代码、存储、路由 | 含义 |
| --- | --- | --- | --- |
| 收件箱 | Inbox | `inbox`，接口 `/api/inbox`，`inbox_marks` 表，Mac 的 `InboxView` | 所有团队里等用户处理的事 |
| 待处理 | Pending | `pending`（`PendingKind`、`PendingFact`、`board.pending`、收件箱的 `pending`），Mac 的 `PendingSection` | 让工作停下来、等用户处理的事：提问、审批、输入 |
| 等你审批 | Waiting for your approval | `PendingKind::Approval`、`approval.*` 事件 | 一条等用户批准的命令或操作 |
| 等你输入 | Waiting for your input | `PendingKind::Input`、`input.requested` | 一份等用户填写的输入请求 |
| 推迟 | Snooze | `snooze`、`snoozed_until` | 把收件箱里的一条推到以后再处理；推迟的放在「已推迟」下 |
| 资源库 | Library | `library`，接口 `/api/library/…` | 所有数字员工共用的 Skill 和 MCP 服务器 |
| 资源 | Resource | `resource`、`library::Resource`（`configs.kind` 为 `resource`），接口 `/api/library/resources/…`，成员的 `resources` | 资源库里的一项：一个 Skill 或一个 MCP 服务器 |
| 来源 | Sources | `library_source`，接口 `/api/library/sources` | 资源库导入 Skill 和 MCP 的 Git 仓库 |
| 推荐 | Recommended | `recommended`：`/api/library/recommended`、`setup_view::recommended`、Mac 的 `RecommendedSection` | 资源库里随版本发布、可以一键添加的社区 Skill 和 MCP 服务器 |
| 代码模式 | Code Mode | `code_mode`（`configs.kind` 为 `code_mode`、`PUT /api/library/code-mode`、`janus code-mode-helper`） | MCP 工具是否经 `run_code` 用代码调用 |
| 用量 | Usage | `usage`、`period_usage`（`PeriodUsage`），接口 `/api/usage`，Mac 的 `UsageSettingsView`、`UsageSummary` | 所选时间段里各 Agent 和模型的 Token 用量和估算金额，仅供参考 |
| 手机访问 | Phone Access | `phone_access`（`configs.kind`），接口 `/api/phone-access`；配对的设备是 `/api/devices` | 让局域网和 tailnet 里的手机配对后用 Web 客户端 |
| 开始使用 Janus | Get Started | `get_started`、`GetStartedStep`、`GetStartedProgress`，`/api/setup` 的 `getStarted` | 开始第一个任务前要做完的几步 |

### 管家

| 中文界面 | 英文界面 | 代码、存储、路由 | 含义 |
| --- | --- | --- | --- |
| 管家 | Steward | `steward`，接口 `/api/steward/*` | 用户自己的 Agent，和团队、对话分开，在 pi SDK 的 sidecar 中运行，见[管家](domains/20261202-steward.md) |
| 对话（管家） | Conversation | `StewardPage.conversation`、`steward_messages`、`steward_conversation` 表 | 用户和管家之间一直在的那一段对话 |
| 上下文 | Context | `StewardPage.backstage`、`StewardBackstage` | 管家的信息源、连接的账号、Wiki 和操作记录所在的页面 |
| 简报 | Briefs | 管家的 `brief`（`steward/briefs.rs`、`/api/steward/brief`、`/api/steward/briefs`） | 管家每天写给用户的简报 |
| 信息源 | Sources | `steward_source`，接口 `/api/steward/sources` | 管家从哪里收内容：文件夹、应用、账号、Janus 的对话和任务 |
| 连接 | — | `connector`（`SourceKind::Connector`、`/api/steward/connect`）；界面上按种类分为「账号」「服务」「Apple 应用」 | 管家连上的外部账号和服务，默认只读 |
| 系统通知 | Notifications | 管家信息源的 `notifications`（`steward_notification_cursors` 表） | 管家的一种信息源：从 macOS 通知中心读到的通知，见[系统通知](domains/20261206-steward_sources.md#notifications) |
| Janus 任务 | Janus runs | 信息源的 `JanusRecords::Runs`（`runs`） | 把用户在 Janus 里提交的目标当信息源 |
| 收 / 现在收一遍 | Collect / Collect Now | `collect`（`/api/steward/collect`、`steward_items`） | 管家从信息源收进新内容 |
| 只查不收 | Look up only | 连接的 `Use::Lookup` | 一个连接只在对话里按需查询，不定时收 |
| 归纳 | Organize | `organize`（`/api/steward/organize`、`organizeMinutes`、操作记录的 `organized`） | 管家把新收进来的内容写进 Wiki |
| 回看 | Revisit | `Job::Revisit`、操作记录的 `revisited` | 管家每天凌晨把整个 Wiki 再看一遍 |
| 出处 | Citation | `steward_citations` | Wiki 里一条信息来自哪里 |
| 采纳 | Adopt | `/api/steward/suggestions/{id}/adopt`、建议的状态 `adopted` | 用户接受管家对 Wiki 的修改建议 |
| 跟进 | Follow-ups | `steward_follow_ups` 表，接口 `/api/steward/follow-ups` | 管家记下的、用户要跟进的事 |
| 派活 / 派出 | Dispatch / Dispatched | `dispatch`：`steward_dispatches` 表、`Dispatch`、管家工具 `dispatch`，接口 `/api/steward/dispatches/…`，操作记录的 `dispatched` | 管家把用户交代的事写成目标草稿，用户确认后派给团队 |
| 团队消息 | Team Messages | `steward_team_messages` 表、`steward/teams/messages.rs` | 管家派出的任务里，团队的提问、审批、输入请求和交付写进管家对话的那些消息 |
| 操作记录 | Activity | `steward_activity` 表、`ActivityKind`，接口 `/api/steward/activity/{id}/undo` | 管家做过的事，每条可以撤销 |
| 收拾 / 收拾方案 | Tidy / Tidy Plan | `tidy`（`steward_tidy_plans` 表、`/api/steward/tidy-plans/…`、`/api/steward/sources/{id}/tidy`） | 管家按周期看一遍下载等文件夹，提出方案，用户确认后执行 |
| 微信 | WeChat | `wechat`（`steward_wechat*` 表、`/api/steward/wechat/…`、管家设置的 `briefWechat`、`JANUS_WECHAT_URL`） | 用户在微信里和管家说话的通道 |

<a id="homonyms"></a>
### 容易混的名字

下面这些名字字面相近，指的是不同的东西，写的时候按左边的意思选词：

- **任务 / 子任务**：「任务」只指 Run（英文 Run，代码 `run`）；看板上的一项工作是「子任务」（Subtask，`subtask`）。代码里还有别人的 task：Swift 的 `Task` 和 `.task`、tokio 的 task、MCP 的 task 方式调用，它们不是 Janus 的概念。
- **说明 / 指令 / 描述 / 简报 / 共享资料**：说明是 Janus 注入的协作机制（`*_collaboration`）；指令是数字员工自己的做事方法（`Employee.prompt`）；描述是负责人写给子任务的内容（`SubtaskDef.description`），MCP 编辑器里服务器的介绍也叫描述；简报是管家写给用户的（`brief`）；共享资料是用户写给团队每个任务的背景（`sharedContext`）。Agent 级的「自定义提示词」（`Agent.prompt`）又是另一样。
- **工作目录 / 团队**：工作目录（`workdir`）是 Run 或尝试实际修改文件的目录；团队（`team`）是一个本机目录加一组数字员工，团队的目录是 `Team.path`。
- **名额 / 座位 / 分身**：名额是派发队列同时在做的目标数（英文 slot，`max_running_runs`），目标 Run 等名额叫「排队」；座位是同时开着的 Agent 进程数（英文 Seat，`max_agent_sessions`），会话等座位叫「等空位」；分身是一名协作者在一个团队里能同时开的会话数（`clones`）。代码里的 `slot` 只指派发队列的名额，别的「同时几个」不叫 slot。
- **Agent / Agent 类型 / 成员 / 运行组件**：Agent 是用户配置的编码 Agent（`agent`）；Agent 类型是它的底层类型（`kind`）；成员是 Run 里数字员工的快照（`member`），成员的 `agent` 字段指向它用的 Agent；运行组件是启动 Agent 用的 ACP 适配器（`runtime`）。代码里的 `Connection` 只指数据库、网络和 ACP 连接。
- **对话 / 会话 / 管家的对话**：对话是一种 Run（`chat`，英文 Chat）；会话是和 Agent 的一次 ACP 连接（session），任何 Run 都有会话；管家的对话是用户和管家之间一直在的那一段（`conversation`，英文 Conversation）。
- **整理 / 归纳 / 收拾**：整理只指团队记忆的整理（`consolidation`，Consolidate）；管家把新内容写进 Wiki 是归纳（`organize`，Organize）；管家收拾下载等文件夹是收拾（`tidy`，Tidy）。
- **记忆 / 评论 / 团队消息**：团队记忆的一条是「记忆」（`memory`）；Artifact 页面上用户写的是「评论」（`comment`）；管家对话里团队写来的是「团队消息」（`team_messages`）。`notes` 只指 Apple 的备忘录。
- **待处理 / 收件箱**：待处理是一件等用户处理的事（`pending`）；收件箱是所有团队的待处理汇在一起的页面（`inbox`）。
- **来源 / 信息源**：来源是资源库导入 Skill 和 MCP 的 Git 仓库（`library_source`）；信息源是管家收内容的地方（`steward_source`）。英文都叫 Sources，各在自己的页面上。
- **验收 / 采纳**：验收是用户接受一次交付（`accept`，Accept）；采纳是用户接受管家对 Wiki 的修改建议（`adopt`，Adopt）。
- **审阅 / 回看**：审阅是用户在合并前看改动（Review）；回看是管家每天把 Wiki 再看一遍（`revisit`，Revisit）。
- **输出 / 交付物 / Artifact**：输出是每次尝试留下的回复和改动；交付物是负责人最后交给用户的；Artifact 是 Agent 发布给用户看的 HTML 页面。
- **项目 / 团队目录 / Wiki 的项目**：项目是对话选的文件夹（`project`）；团队目录是团队的 `path`；管家 Wiki 里「项目」一类页面写的是用户在做的事，和这两个都无关。
- **上下文 / 共享资料**：「上下文」有两处：会话的上下文窗口（Token），和管家放信息源、Wiki 和操作记录的那一页（代码里是 `backstage`），写的时候说清是哪个；共享资料是团队的背景（Shared Context）。

## 仓库结构

- `backend/`：Rust 编排器（Cargo 包名 `janus`），各模块的职责见[模块与启动顺序](architecture/20261116-modules.md#modules)。`src/assets/employees/` 是默认数字员工，一人一个 Markdown 文件，格式见[默认数字员工](domains/20261031-agents_and_employees.md#product_launch_employees)；编译进 `janus` 的 Node.js 脚本放在用它的模块旁边：`src/agents/kinds/pi/` 是 Pi 运行组件的启动器和扩展，安装 Pi 时写进它的版本目录，`src/steward/sidecar/` 是管家的 sidecar（pi SDK），用到时安装；`tests/` 是 Cargo 的集成测试（顶层每个 `.rs` 编成一个测试程序），只放从程序外面看的两个：`architecture.rs` 把源码当文本核对约定，`code_mode.rs` 启动编好的 `janus`；单元测试和流程测试都在 `src/` 里。`testdata/` 放单元测试、流程测试和端到端测试共用的替身 MCP 服务器和连接器、替身 ACP Agent、用量用例、数据结构快照和旧版本的样本数据；`e2e/` 是各端共用的端到端测试工具，`all.py` 是 `just e2e` 的入口。
- `frontend/`：所有客户端，一个客户端一个目录，各自的端到端测试在自己的 `e2e/` 里，总体见[端到端验证](operations/20261031-testing.md#e2e)。
  - `frontend/macos/`：macOS 应用（SwiftUI），源码结构见 [macOS 应用](architecture/20261031-frontend.md#source_layout)。
  - `frontend/web/`：Web 客户端（TypeScript、Vite、Preact），在手机上跟进任务、回答让任务停下来的请求，构建后嵌进编排器，见 [Web 客户端](architecture/20261126-web.md)。
- `docs/`：本文档库。`docs/assets/` 放 README 和文档引用的图片：应用图标、界面截图（[怎样重拍](operations/20261206-e2e_tests.md#screenshots)），以及 `wechat/` 里 README 在微信中派活的示意图（仿微信的页面，不是应用截图，由同目录的 HTML 渲染，命令写在 `wechat.css` 开头）。`docs/blog/` 放对外推广文章（如招募种子用户的公众号稿，文章自己用的图在 `docs/blog/assets/`）。`docs/assets/`、`docs/blog/`、`docs/changelog/`（按月归档的更新记录），以及根目录的 `README.md`、`CHANGELOG.md`、`LESSONS.md`（`AGENTS.md` 各条规则的来由）都不是文档库的成员。
- `justfile`：开发、构建、安装和服务命令，见[部署方案](operations/20261031-deployment.md)。`.github/workflows/`：测试和发布工作流，见 [CI 与发布](operations/20261101-ci_release.md)。
- `examples/calc/`：最小示例项目，用作团队目录前先复制到仓库之外。

仓库只放代码，数据库、运行组件、输出、配置和日志都在 Janus home（默认 `~/.janus`），见[部署方案](operations/20261031-deployment.md#layout)。

## 文档范围

本库记录需要跨多个代码位置才能理解的 Janus 工程知识，只写当前的工程事实。怎样读章节、什么时候跟进锚点、文档怎样命名和维护，见 `project-doc` skill。

## 分类

- [架构](architecture/index.md)：设计原则、组件与一次 Run 的数据流（写在分类索引中），模块与启动顺序、存储布局、运行组件管理、macOS 应用、Web 客户端。阅读时机：修改模块边界、启动流程、SQLite 表、数据目录、运行组件的安装与升级，新增一种 Agent，或改动 `frontend/` 下客户端的页面结构。
- [领域](domains/index.md)：协作三方（负责人、协作者和编排器各能做什么）、Run 生命周期与工作目录、目标模式与共享看板、Agent / 数字员工 / 团队与权限模式、对话、团队值班、团队记忆、资源库、时区，以及管家（总览、存储、信息源、Wiki、微信、跟进与团队六篇）。阅读时机：涉及 Run 或子任务状态、调度、重试、验证、交付、恢复、负责人行为、协作者提问、权限模式、数字员工配置、数字员工的 Skill 和 MCP 资源，或对话、值班、团队记忆、管家的规则。
- [接口](interfaces/index.md)：HTTP API（通用、Run、Run 的视图与用量、管家四篇）、事件、看板 MCP 工具、ACP 集成、`janus` 命令行和配置项。阅读时机：改动路由、Run 操作、事件类型或字段、MCP 工具、ACP 请求与 `_meta`、`janus` 命令、环境变量或 `config.toml`。
- [运维](operations/index.md)：部署方案（目录规范、安装、服务、升级）、CI 与发布、运行手册、测试、安全边界。阅读时机：安装、启动、升级或卸载 Janus，修改 `justfile`、CI 工作流或打包脚本，发布版本，排查失败的 Run，运行或编写测试，评估隔离与凭据风险。
- [决策](decisions/index.md)：架构决策记录（ADR）。阅读时机：想改变负责人模式、工作目录模型、权限设计、看板通道、事件存储、Agent 隔离方式、数据存放位置或运行组件的安装方式之前。
- [研究](research/index.md)：外部多 Agent 协作与 Agent Team 的定期观察报告，以及给本项目的借鉴建议。阅读时机：评估是否引入外部产品设计，或查找某次研究结论和来源。报告是判断，不是当前实现的说明。
- [审查](review/index.md)：代码审查和审计报告，记录审查当天的问题清单、证据和修复建议。阅读时机：查某个审查问题（如 J 编号）的来由，或安排新的审查。报告是时点快照，不代表当前实现。
