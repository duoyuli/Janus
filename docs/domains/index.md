# 领域文档索引

> 上级索引：[工程文档](../index.md)

## 范围

本分类记录 Janus 的业务规则和状态机：Run 与子任务怎样推进，负责人与协作者怎样协作，Agent、数字员工、团队和权限模式之间的规则，以及对话、团队值班、团队记忆和管家各自的规则。接口参数和事件字段归入[接口](../interfaces/index.md)，组件和存储布局归入[架构](../architecture/index.md)。

## 文档列表

### 通用

- [词汇表](20261213-glossary.md)：Janus 领域名字的唯一来源：Agent 与团队、任务、收件箱和设置、管家四张表列出每个概念的中英文界面叫法和代码、存储、路由里的名字，另有容易混的名字怎样区分。阅读时机：给新概念起名、改名或删除一个概念，在代码、存储、路由、文档或界面文字里拿不准用哪个词，或检索退役的旧名（`RETIRED_NAMES`）。
- [Agent、数字员工与团队](20261031-agents_and_employees.md)：Agent 类型、配置检查、会话控制项与权限模式、数字员工和团队规则、分组与数字员工文件（默认和导出）、提议数字员工的开关、成员快照。阅读时机：修改 `backend/src/agents/` 或 `backend/src/employee/`、数字员工编辑器或团队设置，或新增一种 Agent。
- [资源库](20261116-resource_library.md)：Skill 和 MCP 服务器的资源模型、内容存储、凭据、Git 来源与更新、Run 的资源包，以及会话怎样只经 Skill 路由和 MCP 路由拿到全部资源。阅读时机：修改 `backend/src/library/mod.rs` 或 `backend/src/library/`、`members_for` 中的资源、会话的 `_meta` 和 `mcpServers`，或应用的资源库页面和数字员工的资源选择。
- [Artifacts](20261209-artifacts.md)：Agent 用 `publish_artifact` 交给用户的 HTML 页面：谁能发布、版本怎样存（不可变、在哪一版上改、随调用传文件）、四个工具、对话里的卡片、浏览器里的外壳（评论、表单、`window.janus`），以及评论和表单怎样回到发布它的会话。阅读时机：修改 `artifacts.rs`、`orchestrator/artifacts.rs`、`http/artifacts.rs`、`http/artifact_frame/`、`artifact.published`，或应用的 Artifact 卡片。
- [Janus 的时区](20261202-time_zone.md)：设置 › 通用里选的时区（默认跟随系统），值班按时间表开工、管家写简报、界面上的时刻都按它；换时区时值班重排下次开工。阅读时机：修改 `prefs.rs` 的时区、`schedule.rs`、`text::Clock`，或任何按钟点算时间的地方。

### 任务与协作

- [协作三方：负责人、协作者和编排器](20261119-collaboration_roles.md)：三方的分工（负责人判断、协作者执行、编排器只做机械的部分），负责人和协作者的全部看板工具，以及编排器在后台自动做的事，每项链接到细节。阅读时机：想知道一个 Run 中谁能做什么、增删看板工具、或想让编排器自动做一件事之前。
- [Run 生命周期](20261031-run_lifecycle.md)：创建、派发队列、Agent 进程的上限、子任务调度、尝试、结构化结果、验证、重试、交付条件、Run 状态、用户操作和恢复。阅读时机：修改 `create_run`、`execute`、`attempt`、`verify_result`、`deliver`、`action`、`resume_run`，或涉及任何 Run / 子任务状态。
- [Run 的工作目录](20261206-run_workdir.md)：Git 仓库上的 Run 在自己的 worktree 里工作：worktree 里有什么、合并目标、交付时合并回分支、合并不下去时交给负责人、提交和推送、整个 Run 的 diff、删除，以及非 Git 目录上的 Run。阅读时机：修改 `backend/src/worktrees/mod.rs`、`backend/src/team/run/orchestrator/merge.rs`、`run_changes` 输出，或涉及任务在哪里读写、diff 和 Git。
- [目标模式与共享看板](20261031-goal_mode.md)：负责人的职责与会话、负责人说明的内容、看板的信息流（含看板推送、同时改同一个文件、负责的文件、拆分提议和独立验证、工作目录里的痕迹）、协作者接入条件、提问转交、审批归属、失败处理和交付。阅读时机：修改 `goal`、`lead_goal`、`goal_collaboration`、`board_*`、`push_board`、`record_edits`、`subtask_detail`、`escalate_open_questions`、`record_changes`、`backend/src/team/run/model/subtasks.rs`、`backend/src/team/run/model/traces.rs`，或调整负责人与协作者之间的信息流。

### 对话

- [对话](20261120-chats.md)：和一个 Agent 或一名数字员工一对一对话：对话是 `kind` 为 `chat` 的 Solo，在新建的工作目录或用户的项目文件夹里，没有看板和交付，会话没了由下一条消息重新打开；应用的对话页。阅读时机：修改 `create_chat`、`SoloKind`、`said_so_far`，或应用的对话页和对话的输入框。

### 团队值班与记忆

- [团队值班](20261121-loops.md)：按时间表（cron）醒来的负责人会话：一次醒来一轮，看、判断，要改的派成独立的目标 Run（按 key 只派一次，Run 结束前自己闭环、结束时唤醒值班），提问进收件箱、回答唤醒它；下次醒来的时刻记在 `loop.scheduled`；问题不随会话撤回；值班的会话是 `kind` 为 `loop` 的 Solo。阅读时机：修改 `team/loops/`、值班的工具或系统层、`SoloKind::Loop`、`runs.origin`，或应用的值班页和表单。
- [团队记忆](20261123-team_memory.md)：团队里 Agent 记下、之后的 Run 读到的记忆：只经 `janus` 工具写、记来源和依据的文件、标出写的时候读过外部内容、不跨团队，会话按需检索、交出去的有记录；每个版本留在历史里，整理删掉的 30 天内可恢复；交付 5 个 Run 或手动时由负责人整理（`kind` 为 `consolidation` 的 Solo），读得到 Run 里用户说的话，可以逐条查看、整次撤销；Claude Code 自带的 auto memory 关闭。阅读时机：修改 `team/memory/` 下的模块、`memories` 和 `memory_revisions` 表、记忆工具、注入会话的团队记忆一节、整理和撤销，或应用的团队记忆一节和整理页。

### 管家

- [管家](20261202-steward.md)：用户自己的 Agent，和团队、对话分开：由哪几部分组成、设置的三步、pi SDK 的 sidecar、只有管家自己的工具和由代码判定的自主等级、前台怎样用资源库的 Skill 和 MCP 服务器和运行命令（Shell）、前台的常驻 Agent（回答消息和每日简报，新消息插进进行中的一轮）和它压缩成的摘要、按用户说到的名字附给它的 Wiki 页、后台做完就退出的 Agent（归纳、夜里回看、收集外部账号、合并冲突）、不让管家开口的团队消息和到期提醒、简报的请求和回顾；各部分的细节链接到下面几篇。阅读时机：第一次修改 `backend/src/steward/` 或 `backend/src/steward/sidecar/`，修改管家的设置、sidecar、工具（含 `agent/library.rs`）、前台和后台做什么、简报，、回答带多少对话、上下文怎样压缩，或按名字附页。
- [管家的存储](20261206-steward_storage.md)：管家的 `steward_*` 表各存什么、读写在哪个文件，操作记录每种 `kind` 的数据和能不能撤销。阅读时机：修改 `backend/src/steward/store/` 或管家的其他表，新增一种操作记录。
- [管家的信息源](20261206-steward_sources.md)：本机的信息源按写死的规则读（文件夹、Agent 会话里用户说的话、勾选应用的系统通知、日历、提醒事项、备忘录），外部账号（GitHub、Gmail、Notion、用户自己的远程 MCP）由收集的 Agent 按「想收什么」去收，连接和登录、收拾文件夹和「管家认得的你」。阅读时机：修改 `sources.rs`、`notifications.rs`、`notification_items.rs`、`connectors/`、`tidy.rs`，或应用里信息源的卡片和连接表单。
- [管家的 Wiki](20261206-steward_wiki.md)：对用户的了解写在 Markdown 文件加 Git 的 Wiki 里：页的格式、管家改页的规则、用户写的只提建议、用户在别处的编辑、历史和撤销、私有页。阅读时机：修改 `backend/src/steward/wiki/`、`db/wiki.rs`，或应用的 Wiki 页。
- [管家接入微信](20261206-steward_wechat.md)：用户的微信 ClawBot 连到管家：iLink 协议、扫码连接、只认扫码的人、收发消息和回复期限、简报和团队消息发到微信、连接失效。阅读时机：修改 `backend/src/steward/wechat/`、`db/wechat.rs`，或应用里微信的设置。
- [管家的跟进与团队](20261206-steward_teams.md)：管家记下并维护的跟进、到期提醒，和把事转交给团队或对话：每个团队的两档、只起草由用户确认、团队消息、管家能对派出的 Run 做什么，对话在哪里开、和谁、写回什么、用户怎样接手。阅读时机：修改 `follow_ups.rs`、`steward/teams/`、`steward/store/teams.rs`，或应用的「转交」页和跟进列表。
