# 领域文档索引

> 上级索引：[工程文档](../index.md)

## 范围

本分类记录 Janus 的业务规则和状态机：Run 与子任务怎样推进，负责人与协作者怎样协作，Agent、数字员工、项目、团队和权限模式之间的规则，以及对话、值班、项目记忆和管家各自的规则。负责人、协作者和编排器的分工写在本索引的[协作三方](#collaboration)一节。接口参数和事件字段归入[接口](../interfaces/index.md)，组件和存储布局归入[架构](../architecture/index.md)。

## 文档列表

### 通用

- [词汇表](20261213-glossary.md)：Janus 领域名字的唯一来源：项目与团队、任务、收件箱和设置、管家四张表列出每个概念的中英文界面叫法和代码、存储、路由里的名字，另有容易混的名字怎样区分。阅读时机：给新概念起名、改名或删除一个概念，在代码、存储、路由、文档或界面文字里拿不准用哪个词，或检索退役的旧名（`RETIRED_NAMES`）。
- [Agent、数字员工、项目与团队](20261031-agents_and_employees.md)：Agent 类型、配置检查、会话控制项与权限模式、数字员工、项目（文件夹、默认谁来做、共享资料）、团队预设和谁来做、分组与数字员工文件（默认和导出）、提议数字员工的开关、数字员工的历史版本、成员快照。阅读时机：修改 `backend/crates/janus-agents/src/`，`backend/crates/janus-library/src/` 的 `employee/`、`project.rs`、`preset.rs`，`employee_revisions` 表，数字员工、项目或团队预设的编辑器，或新增一种 Agent。
- [资源库](20261116-resource_library.md)：Skill 和 MCP 服务器的资源模型、内容存储、凭据、Git 来源与更新、Run 的资源包，以及会话怎样只经 Skill 路由和 MCP 路由拿到全部资源。阅读时机：修改 `backend/crates/janus-library/src/`、`members_for` 中的资源、会话的 `_meta` 和 `mcpServers`，或应用的资源库页面和数字员工的资源选择。
- [Artifacts](20261209-artifacts.md)：Agent 用 `publish_artifact` 交给用户的 HTML 页面：谁能发布、版本怎样存（不可变、在哪一版上改、文件随调用传或从工作目录读）、两个工具、对话里的卡片、浏览器里的外壳（切换版本、评论、表单、`window.janus`），评论和表单怎样回到发布的会话，以及 Janus 列出没解决的问题的那一页。阅读时机：修改 `janus-library` 的 `artifacts/`、`janus-session` 的 `artifact_tool/`、`backend/src/api/artifacts.rs`、`janus-assets/artifact_frame/`、`artifact.published`，或应用的 Artifact 卡片。
- [Janus 的时区](20261202-time_zone.md)：设置 › 通用里选的时区（默认跟随系统），值班按时间表开工、管家写简报、界面上的时刻都按它；换时区时值班重排下次开工。阅读时机：修改 `prefs.rs` 的时区、`schedule.rs`、`text::Clock`，或任何按钟点算时间的地方。
- [Janus 自己做的事](20261222-on_its_own.md)：没人当场要求、会用模型或启动 Agent 的事（管家的归纳、简报、回看、收集账号，项目记忆的整理，值班到点开工）共用一个池子，一次最多 2 件；到点没做成的，下次打开 Janus 或 Mac 醒来时补一次。阅读时机：修改 `janus-kernel` 的 `auto.rs`、`when.rs`，或新增一件 Janus 自己到点就做的事。

### 任务与协作

- [Run 生命周期](20261031-run_lifecycle.md)：创建、派发队列、Agent 进程的上限、子任务调度、尝试、结构化结果、核对结果、重试、交付前的挑错和问题清单、交付条件、Run 状态、用户操作和恢复。阅读时机：修改 `enqueue`、`execute`、`attempt`、`critique`、`deliver`、`action`、`resume_run`，或涉及任何 Run / 子任务状态。
- [Run 的工作目录](20261206-run_workdir.md)：Git 仓库上的 Run 在自己的 worktree 里工作：worktree 里有什么、合并目标、交付时合并回分支、合并不下去时交给负责人、提交和推送、整个 Run 的 diff、删除，以及非 Git 目录上的 Run。阅读时机：修改 `backend/crates/janus-model/src/worktrees/mod.rs`、`backend/crates/janus-runs/src/orchestrator/merge.rs`、`run_changes` 输出，或涉及任务在哪里读写、diff 和 Git。
- [目标模式与共享看板](20261031-goal_mode.md)：负责人的职责与会话、负责人说明的内容、看板的信息流（含看板推送、同时改同一个文件、负责的文件、拆分提议、工作目录里的痕迹）、协作者接入条件、提问转交、审批归属、失败处理和交付。阅读时机：修改 `goal`、`lead_goal`、`goal_collaboration`、`board_*`、`push_board`、`record_edits`、`subtask_detail`、`escalate_open_questions`、`record_changes`、`backend/crates/janus-model/src/run/subtasks.rs`、`backend/crates/janus-model/src/run/traces.rs`，或调整负责人与协作者之间的信息流。

### 对话

- [对话](20261120-chats.md)：和一个 Agent 或一名数字员工一对一对话：对话是 `kind` 为 `chat` 的 Solo，在项目的文件夹里，或是不属于项目的临时对话，没有看板和交付，会话没了由下一条消息重新打开；临时对话放进项目，给对话拉人变成任务。阅读时机：修改 `start_chat`、`SoloKind`、`said_so_far`、`put_in_project`、`bring_in`，或应用的对话页和对话的输入框。

### 值班与项目记忆

- [值班](20261121-loops.md)：一个人按时间表（cron）醒来的会话：一次醒来一轮，看、判断，要改的交给选定的人或团队（开对话或派目标 Run，按 key 只派一次，有了结果时唤醒值班），或只告诉用户；换人和换去处，日志和时间线；提问进收件箱、回答唤醒它；下次醒来的时刻记在 `loop.scheduled`；问题不随会话撤回；值班的会话是 `kind` 为 `loop` 的 Solo。阅读时机：修改 `janus-solos` 的 `loops/`、值班的工具或系统层、`SoloKind::Loop`、`runs.origin`，或应用的值班页和表单。
- [项目记忆](20261123-project_memory.md)：项目里 Agent 记下、之后的任务、对话和值班读到的记忆：只经 `janus` 工具写、记来源和依据的文件、标出写的时候读过外部内容、不跨项目，会话按需检索、交出去的有记录；每个版本留在历史里，整理删掉的 30 天内可恢复；交付 5 个 Run 或手动时由整理的人整理（`kind` 为 `consolidation` 的 Solo），读得到 Run 里用户说的话，可以逐条查看、整次撤销；Claude Code 自带的 auto memory 关闭。阅读时机：修改 `janus-solos` 的 `memory/` 下的模块、`memories` 和 `memory_revisions` 表、记忆工具、注入会话的项目记忆一节、整理和撤销，或应用的项目记忆一节和整理页。

### 管家

- [管家](20261202-steward.md)：用户自己的 Agent，和项目里的工作分开：由哪几部分组成、设置的三步、pi SDK 的 sidecar、只有管家自己的工具和由代码判定的自主等级、前台怎样用资源库的 Skill 和 MCP 服务器和运行命令（Shell）、前台的常驻 Agent（回答消息和每日简报，新消息插进进行中的一轮）和它压缩成的摘要、按用户说到的名字附给它的 Wiki 页、后台做完就退出的 Agent（归纳、夜里回看、收集外部账号、合并冲突）、不让管家开口的团队消息和到期提醒、简报的请求和回顾；各部分的细节链接到下面几篇。阅读时机：第一次修改 `backend/crates/janus-steward/src/` 或 `backend/crates/janus-assets/sidecar/`，修改管家的设置、sidecar、工具（含 `agent/library.rs`）、前台和后台做什么、简报、回答带多少对话、上下文怎样压缩，或按名字附页。
- [管家的存储](20261206-steward_storage.md)：管家的 `steward_*` 表各存什么、读写在哪个文件，操作记录每种 `kind` 的数据和能不能撤销。阅读时机：修改 `backend/crates/janus-steward/src/store/` 或管家的其他表，新增一种操作记录。
- [管家的信息源](20261206-steward_sources.md)：本机的信息源按写死的规则读（文件夹、Agent 会话里用户说的话、勾选应用的系统通知、日历、提醒事项、备忘录），外部账号（GitHub、Gmail、Notion、用户自己的远程 MCP）由收集的 Agent 按「想收什么」去收，连接和登录、收拾文件夹和「管家认得的你」。阅读时机：修改 `sources.rs`、`notifications.rs`、`notification_items.rs`、`connectors/`、`tidy.rs`，或应用里信息源的卡片和连接表单。
- [管家的 Wiki](20261206-steward_wiki.md)：对用户的了解写在 Markdown 文件加 Git 的 Wiki 里：页的格式、管家改页的规则、用户写的只提建议、用户在别处的编辑、历史和撤销、私有页。阅读时机：修改 `backend/crates/janus-steward/src/wiki/`、`store/wiki.rs`，或应用的 Wiki 页。
- [管家接入微信](20261206-steward_wechat.md)：用户的微信 ClawBot 连到管家：iLink 协议、扫码连接、只认扫码的人、收发消息和回复期限、简报和团队消息发到微信、连接失效。阅读时机：修改 `backend/crates/janus-steward/src/wechat/`、`store/wechat.rs`，或应用里微信的设置。
- [管家的跟进与转交](20261206-steward_projects.md)：管家记下并维护的跟进、到期提醒，和把事转交给团队或对话：在哪个项目做和谁来做、起草和确认、哪些项目让管家直接开工、团队消息、管家能对派出的 Run 和开的对话做什么、用户怎样接手。阅读时机：修改 `backend/crates/janus-steward/src/` 的 `follow_ups.rs`、`projects/`、`store/projects.rs`，或应用里管家的草稿、「交出去的」和跟进列表。

<a id="collaboration"></a>
## 协作三方

一次 Run 中三方各自能做什么：负责人和协作者经看板 MCP 调用的工具，以及编排器（Janus 自己）在后台自动做的事。工具的参数和校验见[看板 MCP 工具](../interfaces/20261031-board_mcp.md)，流程细节见 [Run 生命周期](20261031-run_lifecycle.md)和[目标模式与共享看板](20261031-goal_mode.md)，用户自己的操作（暂停、停止、接管、发消息、审批）见[用户操作](20261031-run_lifecycle.md#user_actions)。

<a id="division"></a>
### 分工

三方的分工按「判断」和「执行」划分：

- **负责人**做判断：拆成哪些子任务、交给谁、结果算不算数、哪项要返工、用原会话还是新会话、什么要问用户。
- **协作者**做子任务，按验收标准自己验证，交回结构化结果；遇到超出权限的决定，问负责人。
- **编排器**只做机械的部分，以及执行负责人已经声明的结构（依赖、先挑错、负责的文件）。它不替负责人做判断：成果哪里不对由挑错的人说，Janus 只把挑错的人要求改的发回该改的执行者，说不清是谁的交给负责人。这条分工的来由见 `LESSONS.md` 的 L-25 、[ADR：交付前有人挑错](../decisions/20261222-critique_until_sound.md) 和 [ADR：只返工挑错的人点名的](../decisions/20261223-rework_only_what_is_asked.md)。

在这条分工上，还有几条规则（见 [ADR：负责人派出子任务后只做管理](../decisions/20261119-lead_manages_after_delegating.md)）：

- 目标小到一个人一轮能做完时，负责人自己做；一旦派出第一个子任务，它只做管理，不再改工作目录里的文件，也不接手做不下去的子任务。
- 团队改了成果就一定先挑错再交付，不用负责人安排，它也不能跳过；它自己核对过什么不单独记录，由它在报告里交代。
- 负责人只看到协作者的名字和职责，按职责选人。
- 协作者之间不直接沟通，一切经过负责人（星形）；看板工具 `board` 让协作者看到别人做了什么。
- 负责人不能给团队加人，缺什么能力由它告诉用户；只有用户能中途[改队伍](20261031-run_lifecycle.md#crew_change)。
- 用户可以直接介入协作者的会话，负责人会在看板上读到。

<a id="agent_tools"></a>
### 负责人和协作者的工具

- **负责人**用 `/goal` 推进目标（见[负责人会话](20261031-goal_mode.md#lead_session)），所以只有提供 `/goal` 的 Agent 能担任，见[能担任负责人的 Agent](20261031-agents_and_employees.md#lead_capable)。它有 11 个看板工具：看（`board`、`wait`）、派活（`orchestrate`）、跟进进行中的子任务（`reply`）、处理结束的子任务（`retry`、`amend`、`cancel`）、处理挑出的问题（`issues`）、照用户的话合并结果（`merge`）和找用户（`ask_user`，用户在对话里答了时用 `settle_questions` 撤回），见[负责人的工具](../interfaces/20261031-board_mcp.md#lead_tools)。看板消息还会推送进它当前这一轮（[看板推送](20261031-goal_mode.md#board_push)），交付摘要写在最后的回复里（[交付](20261031-goal_mode.md#delivery_in_goal_mode)）。向用户发布页面的 [Artifacts 的工具](../interfaces/20261031-board_mcp.md#artifact_tools)只有它有，协作者做的页面也由它发布。
- **协作者**在自己的 ACP 会话中做一个子任务，协作约定在会话的系统层中（[协作者的约定](20261031-goal_mode.md#collaborator_rules)）。它有 4 个看板工具：报告进展（`board_post`，不停下）、看别人（`board`）、交结果（`submit`）和提问（`ask`，结束这一轮等负责人回答），见[协作者的工具](../interfaces/20261031-board_mcp.md#member_tools)。
- 两者在看板工具之外还有[项目记忆的工具](../interfaces/20261031-board_mcp.md#memory_tools)，以及各自 Agent 的原生工具（读写文件、执行命令）。原生工具能做什么由 Agent 自己的权限模式决定，Janus 不另加限制，见[权限模式](20261031-agents_and_employees.md#permission_modes)。

<a id="orchestrator"></a>
### 编排器

编排器没有给 Agent 调用的工具，下面这些是它在后台自动做的事。

| 方面 | 自动做什么 | 详情 |
| --- | --- | --- |
| 调度 | 依赖都完成、执行者空闲、未超过并发上限时启动子任务，就绪的挑错先占空位；依赖失败时下游标为无法开始，处理好后自动恢复；要求先挑错的子任务，挑错结束才放行下游 | [子任务调度](20261031-run_lifecycle.md#scheduling) |
| 会话 | 每次尝试启动一个 ACP 进程，注入模型、权限模式、Skill、MCP 和协作约定；按需用 `session/load` 续接原会话（`continues`、`retry` 的 `continue`、把问题发回去改、失败后的自动重试），上下文超过 75%、Agent 不支持加载或加载失败时新开（`retry` 的 `continue` 和 `orchestrate` 的 `continues` 遇到已超过 75% 的会话当场拒绝，由负责人改用新会话）；尝试结束即关闭进程 | [一次尝试](20261031-run_lifecycle.md#attempt) |
| 提示 | 拼出子任务描述、验收标准、上游结果和交接说明、同时进行的子任务、上次失败的原因；挑错的人只拿到用户的要求、成果和命令记录；回到原会话时只发新的内容 | [一次尝试](20261031-run_lifecycle.md#attempt) |
| 核对结果 | `submit` 时当场检查格式：有那段话，写明没解决的每条有依据，不合格就退回。这一轮结束时没交结果的提醒一次，仍没交就标为失败交给负责人。不判断做得对不对，不运行验证命令 | [核对结果](20261031-run_lifecycle.md#verification) |
| 失败重试 | 进程退出、服务商报错、连接中断这类失败，还有次数时等 30 秒自动重试，回到原会话从中断处继续（每个子任务最多尝试 2 次） | [重试、返工与失败](20261031-run_lifecycle.md#retry) |
| 停滞检测 | 很久没有动静，或连续重复同一个调用（含 2 步、3 步交替）时，往看板报「[停滞]」；只报告，不打断 | [停滞检测](20261031-run_lifecycle.md#watchdog) |
| 文件痕迹 | 记录每个子任务和负责人改过的文件；两个子任务改同一个文件、改了别人负责的文件时立即报告；完成时把结果和实际改动对账；保存每个子任务的 diff；告诉下游哪些文件在上游完成后又被改过 | [工作目录里的痕迹](20261031-goal_mode.md#traces) |
| 消息流转 | 需要负责人处理的消息：负责人在 `wait` 时唤醒它，没在等时推送进它当前这一轮；协作者的提问交给负责人，负责人不在岗时转给用户 | [看板推送](20261031-goal_mode.md#board_push)、[提问的流转](20261031-goal_mode.md#question_routing) |
| 负责人的越界 | 派出子任务后负责人改了文件：每个文件第一次被改时推送「[负责人改了文件]」，交付时单独列出负责人自己改的文件；不阻止，权限由 Agent 原生模式决定 | [负责人的职责](20261031-goal_mode.md#lead_role) |
| 用户介入 | 用户直接在协作者的会话里发消息、接管、交还、打断或让它以当前结果结束时，在负责人的看板上记「[用户介入]」，随下一次 `wait` 送到 | [共享看板](20261031-goal_mode.md#board_flow) |
| 交给用户 | Agent 的审批请求和表单只交给用户，负责人不能代为批准 | [审批和表单](20261031-goal_mode.md#user_requests_in_goal_mode) |
| 执行声明过的结构 | `retry` 时恢复因它被取消的下游；返工时通知、列出已经用了旧结果的下游 | [重试、返工与失败](20261031-run_lifecycle.md#retry) |
| 挑错 | 选人、开新会话、记下问题、发回去改、数轮数、决定停在哪里；没解决的问题原样列给用户，并先不合并 | [挑错](20261031-run_lifecycle.md#critique) |
| 收尾 | 负责人的目标一直不自己结束时问它是否完成；没有子任务在跑、负责人也结束时，成果变了先挑错，再生成交付 | [目标不自己结束时](20261031-goal_mode.md#goal_settle)、[交付条件](20261031-run_lifecycle.md#delivery_conditions) |
| 记录与恢复 | 每件事写成事件；服务重启后从事件重建看板，中断的尝试和负责人都用原会话续接，负责人另外收到重启时的看板状况 | [中断与恢复](20261031-run_lifecycle.md#recovery) |

其中「没交结果提醒一次」和「失败后自动重试」是编排器自己决定再给一次机会，但只看有没有交和进程状态，不评判结果的好坏，属于机械的部分。
