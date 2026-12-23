# 源码文件：会话、记录与各功能

本文按文件列出编排器（`backend/`）中 ACP 与会话层、记录与持有者、Solo 与视图、目标 Run，以及对话、收件箱、项目记忆、值班和管家的职责。入口、基础机制、Agent、设置对象、资源库、用量和存储的文件见[源码文件：入口、基础机制与设置对象](20261213-module_files_setup.md)。目录的划分、编排器各部分的分层和基础模块见[模块与启动顺序](20261116-modules.md#modules)，由架构测试守住的规则见[由测试守住的规则](20261116-modules.md#enforced_rules)。

## 导航

- [ACP 与会话层](#files_session)：找 `janus-session` 的 `acp/` 和会话层的文件里某项职责在哪个文件时阅读。子章节是 [ACP](#files_acp) 和[会话层](#files_session_layer)。
- [记录、操作与持有者](#files_records)：找 `janus-model` 的 `record/`、`tools.rs`、`janus-session` 的 `action/` 和 `janus-holding` 包下某项职责在哪个文件时阅读。
- [Solo 与视图](#files_solo_view)：找 `janus-solos` 包的 `solo/` 和 `janus-view` 包里某项职责在哪个文件时阅读。
- [目标 Run](#files_goal_run)：找 `janus-runs` 包里某项职责在哪个文件时阅读。
- [对话、收件箱、项目记忆、值班与管家](#files_features)：找 `janus-solos` 包的 `chat/`、`memory/`、`loops/`，`janus-holding` 包的 `inbox/`，以及 `janus-steward` 包下某项职责在哪个文件时阅读。

<a id="files_session"></a>
## ACP 与会话层

ACP 客户端和会话层的文件分成两张表。

<a id="files_acp"></a>
### ACP

| 文件 | 职责 |
| --- | --- |
| `backend/crates/janus-model/src/seats.rs` | 同时开着的 Agent 进程数（座位）：每个 ACP 会话启动前拿一个座位，进程退出时还回；座位满时按用户在等的、时间表启动的、团队协作者的顺序分配 |
| `backend/crates/janus-session/src/acp/client.rs` | 基于官方 `agent-client-protocol` SDK 的 ACP 客户端：启动子进程、`initialize`、请求与通知收发、超时 |
| `backend/crates/janus-session/src/acp/updates.rs` | ACP 会话中人能看到的部分：一轮为什么提前停下（`StopReason`），把思考、计划、斜杠命令、模式和选项变化、用量、工具调用的 diff 转成事件；会话打开时的选项；消息里 `@路径` 的文件引用；`@` 菜单的文件列表 |

<a id="files_session_layer"></a>
### 会话层

| 文件 | 职责 |
| --- | --- |
| `backend/crates/janus-model/src/session/delivery.rs` | 说的话怎样进到会话：Janus 记下的提示是系统层的哪一部分或为什么发（`PromptChannel`），用户的消息怎样进的会话（`Delivery`） |
| `backend/crates/janus-model/src/session/message.rs` | 会话里的一条消息在视图里的样子（`MsgView`）、它能不能撤回（`Retraction`），以及撤回前经 `SaidSource` 读到的最后一条（`LastSaid`） |
| `backend/crates/janus-session/src/lib.rs` | 会话层：一名 Agent 的一个 ACP 会话，不认识 Run 和 Solo，见 [ADR](../decisions/20261210-solos_and_session_layer.md)；服务对象 `Sessions`（kernel、`Agents`、`Library`、时限、座位、文件清单、检查，以及 `AboutYouSource`、`SaidSource` 的实现）；子模块如下 |
| `backend/crates/janus-session/src/config.rs` | 会话层的时限和上限（`SessionsConfig`：停滞多久报告、等多久告诉用户、目标静下来多久再问、插话等确认多久、闲置多久关进程、同时开着的 Agent 进程和对话数），由组合根从设置构造 |
| `backend/crates/janus-session/src/about_you.rs` | 会话开始时给不给「关于你」（`Sessions::about_you`）：项目关了就不给，否则经 `AboutYouSource` 问管家，见[关于你](../domains/20261206-steward_wiki.md#about_you)；记录属于哪个项目（`run_project`） |
| `backend/crates/janus-session/src/above.rs` | 会话层往持有者以外的上层问的两件事：会话开始时的「关于你」（`AboutYouSource`，管家的 Wiki 回答）、撤回前用户在会话里最后说的话（`SaidSource`，视图回答），见[端口](../decisions/20261219-ports_between_packages.md) |
| `backend/crates/janus-session/src/ask_user.rs` | 持有者交给用户的提问，负责人和值班共用：交出（`escalate`，工具 `ask_user`）和撤回用户在对话里答了的（`settle_questions`） |
| `backend/crates/janus-session/src/testkit/mod.rs` | 上层测试共用的会话层：测试的 `SessionsConfig`、建在测试资源库上的 `Sessions`（端口给空实现）、取出登记表里全部持有者的 `drain`；`flow.rs` 是各包流程测试共用的夹具（`Serving`、`Stage`、场景、替身 Agent、等待、经 HTTP 调用 `janus` 工具的 `mcp_router`），`router.rs` 是资源库路由的流程测试用的替身服务器 |
| `backend/crates/janus-ports/src/lib.rs` | 功能之间的端口（[ADR](../decisions/20261219-ports_between_packages.md)）：签名只用功能之下各包的类型，由另一个功能实现、组合根装配 |
| `backend/crates/janus-session/src/log.rs` | 持有者的事件记录（`Log`：序号，删除后不再写）和写入（`Sessions::write`、`Sessions::store`：给 `Ev` 加上记录 id、时间和序号），成员状态的事件（`status_ev`） |
| `backend/crates/janus-session/src/history.rs` | 持有者的日志里会话的过去，给重新打开的会话用：最近说过的话（`recent_exchanges`）、没送到 Agent 的消息（`restore_notes`）、交给用户还没回答的提问（`open_lead_questions`）、Janus 停下时用户是否接管着会话（`held_when_stopped`）；目标 Run 和 Solo 共用 |
| `backend/crates/janus-session/src/hub.rs` | 一个持有者的会话共用的东西（`Hub`）：id 和记录、语言、工作目录、成员、座位顺序、资源库的 MCP 路由，以及会话状态的锁 |
| `backend/crates/janus-session/src/state.rs` | 锁里的会话状态（`HubState`）：等人决定的请求、开着的会话（`OpenSession`）、等会话的消息、MCP 令牌和主会话（`MainSession`）；持有者自己的状态在同一把锁里 |
| `backend/crates/janus-session/src/ask.rs` | 会话属于谁（`SessionKey`、`Owner`）和它在等的决定（`Pending`、`Decision`） |
| `backend/crates/janus-session/src/steer.rs` | 从外面到达会话的消息（`Msg`、`Note`）和操作（`Steer`、`SessionControl`、`Hold`、`Parked`） |
| `backend/crates/janus-model/src/session/status.rs` | 会话报告的自己的状态：Agent 在做什么（`MemberStatus`）、Janus 写的状态说明（`StatusNote`） |
| `backend/crates/janus-session/src/holder.rs` | 会话层往上问持有者的小接口（`Holder`：它的 `Hub`、是否已停止、写入事件之后、文件目录、能否接管、一次工具调用结束之后、一个席位是哪名成员的、经资源库路由的调用结束之后、状态变了之后）和它在锁里的状态（`Own`：是否已停止、现在的状态、接受一个已存下的状态），只有目标 Run 和 Solo 两个实现；持有者停止时的 `Cancelled` |
| `backend/crates/janus-session/src/status_move.rs` | 持有者状态的唯一改法（`Sessions::set_status`、`move_status`、`status_moved`），目标 Run 和 Solo 共用：按 `can_transition_to` 检查，先写库再改内存，写库失败什么都不改；结果是 `Moved` |
| `backend/crates/janus-session/src/snapshot.rs` | 记录开始时的快照（`runs.snapshot`、`solos.snapshot`）读成的类型 `RecordSnapshot`：项目、交给谁、团队的名字、成员、Git 和 worktree、目标图片、语言、Token 参考值；只在这里按字段名读一次。列表怎样称呼一条记录（`row_title`）、它属于哪个项目（`project_of`）也按它读 |
| `backend/crates/janus-session/src/label.rs` | 一条记录的状态胶囊，列表、运行卡片和收件箱说的是同一句：列表的一行（`row_label`：对话在会话中或已结束、排队的第几位、暂停的目标）、交付了但有没完成的（`delivered_unfinished`）、几件待处理（`pending`） |
| `backend/crates/janus-session/src/registry.rs` | 内存里的持有者（`Registry`，`App.runs` 和 `App.solos` 各一个）：开始、恢复或打开后登记，删除或会话结束后移走；对同一个不在内存里的持有者，恢复和删除依次进行（`revival`）；消息等正在关闭以让出席位的持有者离开内存（`parked_gone`） |
| `backend/crates/janus-session/src/crew.rs` | 任务改队伍时谁留下、谁新来、谁离开（`Sessions::recrew`），见[进行中改队伍](../domains/20261031-run_lifecycle.md#crew_change) |
| `backend/crates/janus-session/src/member.rs` | 会话的 Agent 是谁（`Member`）：持有者创建时数字员工的快照，由数字员工和它的 Agent 做成（`employee_member`），Skill 复制进它的资源包（`bundle_members`）；目标 Run 的团队和 Solo 的唯一成员都这样做 |
| `backend/crates/janus-session/src/ctx.rs` | 会话代表谁说话（`Ctx`：成员、子任务和尝试，以及是否跟随 Agent 的 `/goal`）和一轮所在的会话（`PromptSession`） |
| `backend/crates/janus-session/src/watch.rs` | 看门狗对每个开着的会话知道的事（`Watch`）、等人时的守卫（`Held`），判断工具调用在原地打转的指纹和记录（`call_fingerprint`、`CallLoop`），以及报告会话停滞（`Sessions::watchdog`、`Sessions::watch_call`，原因 `StallReason`） |
| `backend/crates/janus-session/src/calls.rs` | 一次工具调用的记录（`tool.call` 的 `data`）：完整的输入、输出的结尾、退出码、文件位置和 MCP 工具 |
| `backend/crates/janus-session/src/mcp.rs` | 会话怎样连到 Janus 的 MCP 服务（`janus` 工具和资源库路由）：会话令牌（`session_token`，由持有者的密钥和会话的席位 `SessionKey` 派生）、持有者的密钥（`random_token`）和会话拿到的服务地址（`session_server`、`tools_server`），按令牌放进会话（`let_in`），以及 `janus` 服务本身（`serve_janus`：`initialize`、`tools/list`、`tools/call`，每次调用在会话里记下开始和结束），工具由持有者的上层给出（`JanusTools`） |
| `backend/crates/janus-session/src/converse.rs` | 主会话作为对话：打开时能加载旧会话就加载，否则新开并带上系统层（`open_conversation`，含持有者给的「关于你」`AboutYou`，由 `record_about_you` 记下），打开后的准备（`main_session_ready`）、系统层各部分的记录（`record_system`），一轮一轮的循环（`converse`：新目标、排队的消息、人接管时等人，再等下一条消息）和收尾（`end_main_session`），整段由 `hold_conversation` 驱动；持有者经 `Conversant` 说系统层带什么、打开和离开时做什么、每一轮结束对它意味着什么。系统层和启动参数（`standing_instructions`、`system_layer`、`member_spec`）也在这里 |
| `backend/crates/janus-session/src/live.rs` | 实时预览（`Live`）：Agent 正在写、正在想、正在跑的内容，在成为事件之前随 Run 的事件流（`event: live`）送给应用；不存储，事件仍是记录 |
| `backend/crates/janus-session/src/messages.rs` | 用户和负责人发给会话的消息：记录、插入正在进行的一轮或排队 |
| `backend/crates/janus-session/src/turn.rs` | ACP 会话中的一轮提示：把更新转成事件，工具调用、斜杠命令和读过的 Skill 的记录 |
| `backend/crates/janus-session/src/steering.rs` | 用户对进行中的一轮做的事：插话、打断、接管和交还、以当前结果完成，以及切换会话控制项 |
| `backend/crates/janus-session/src/requests.rs` | Agent 在一轮中向客户端发的请求（权限请求、填写信息）：交给用户，按请求自己的格式回答，没人能处理时撤回 |
| `backend/crates/janus-session/src/serve.rs` | 一种持有者怎样服务自己会话的 MCP 服务（`SessionServers`）：目标 Run 和 Solo 各自在 `/mcp/run/…`、`/mcp/solo/…` 下服务，路由的处理函数在这里（`janus`、`routed`）；各种持有者的会话都有的工具：项目记忆的经上层的 `Caller` 调用（`Calling` 把一个持有者交给它），Artifact 的在 `artifact_tool`；`tool_list`、`tool_instructions` 把自己的、记忆的和 Artifact 的工具排成一个顺序 |
| `backend/crates/janus-session/src/artifact_tool/mod.rs` | `janus` 服务上的 Artifact 工具（`ArtifactTool`：发布和改版、列出和读），目标 Run 的负责人和 Solo 的会话有（`Sessions::artifact_call`）；用户在页面上留下的评论和表单合成一条消息交给负责人或 Solo 的会话（`Sessions::artifact_comments`）。存储在 `janus-library` 的 `artifacts/`，页面的外壳在服务的 `api/artifacts.rs` |
| `backend/crates/janus-session/src/recover.rs` | 重启后所有记录共有的恢复（`Sessions::recover`）：没做完的命令记为中断，撤回没人再等的请求；在目标 Run 和 Solo 各自恢复之后 |
| `backend/crates/janus-session/src/records.rs` | 一轮提示进行时每 20 秒、结束时再一次读这个会话的会话记录（`agent_records`），记为 `session.usage`；读取位置在会话的多轮之间保留在 Run 的内存里 |
| `backend/crates/janus-session/src/open.rs` | 为成员打开 ACP 会话：启动 Agent 并登记会话（`open_session`），会话结束时撤销登记、撤回它等待的决定并停止 Agent（`close_session`），以及会话打开时的参数（`opening`：成员的资源、看板和系统层）和数字员工要求的控制项。负责人和每个子任务的会话用 `SessionKey` 区分，子任务 id 可以取任何看板允许的值 |
| `backend/crates/janus-model/src/session/goal_settle.rs` | 负责人的 `/goal` 一直不自己结束时：会话安静一段时间后问负责人，确认完成后通过 `_session/goal` 清除目标 |
| `backend/crates/janus-session/src/router/mod.rs` | 资源库的 MCP 路由（`janus-tools`），属于会话层：每个 Run 一个端点，按成员快照提供资源库的 MCP 服务器，只给 Agent `find_tools`、`call_tool`、`run_code`；第一次调用时启动或连接，同一个 Run 共用一个进程。路由经 `Reach` 问使用者有哪些资源、服务器在哪里运行、调用怎样记录：会话是 `Seat`，管家（`janus-steward` 的 `agent/library.rs`）是另一个使用者。`say.rs` 写 `instructions`，`find.rs` 找工具，`code.rs` 是代码模式 |
| `backend/crates/janus-session/src/delete.rs` | 删除记录时各种类共用的两步：停掉在内存里的持有者还在跑的一切（`stop_for_delete`），再去掉它的会话记录、目录和行（`remove_record`），说一声 `Happened::Gone`，由各监听者告诉其他客户端；删除留给用户的东西（`Deleted`：worktree 里还没合并回分支的改动存成的补丁）和告诉用户的话（`Deleted::note`） |

<a id="files_records"></a>
## 记录、操作与持有者

| 文件 | 职责 |
| --- | --- |
| `backend/crates/janus-model/src/record/events.rs` | 记录的事件日志里的事件类型（`EventKind`）和审计日志的筛选类别（`AuditCategory`）：Janus 写的每种事件都是一个值，代码按种类找事件；日志按文字保存，早先版本写下、这个版本不再写的类型读成 `Unknown`，见[事件](../interfaces/20261031-events.md#event_types) |
| `backend/crates/janus-model/src/record/actor.rs` | 事件里是谁做的、写给谁（`Actor`：用户、Janus、管家、负责人或某名成员），按文字保存；这几个词保留给它们，成员的 id 不会取到（`Actor::RESERVED`） |
| `backend/crates/janus-model/src/record/log.rs` | 写进记录日志之前的事件（`Ev`、`ev`）：类型、谁做的、说了什么，以及子任务、尝试和数据；序号、时间和记录 id 由会话层写入时加上 |
| `backend/crates/janus-session/src/action/mod.rs` | 用户对一条记录（目标 Run 或 Solo）的操作请求：`RecordAction`（整条记录的操作，加上会话上的 `SessionAction`）、请求的结果 `ActionReply` 和拒绝的原因 `Refused` |
| `backend/crates/janus-session/src/action/request.rs` | 用户的操作请求进来后先统一检查一次（已经在别处回答、`commandId` 重复、`expectedSequence` 不符），再交给调用方给的持有者去做（`Sessions::request_action`） |
| `backend/crates/janus-session/src/action/store.rs` | 带 id 的命令（`CommandsDb`，`commands` 表）：同一个 id 只生效一次，失败后交还可以重试，重启时进行中的记为中断 |
| `backend/crates/janus-session/src/action/session.rs` | 用户对一个会话的操作，目标 Run 和 Solo 走同一套：发消息、回答、审批和表单、切换控制项、打断、接管和交还；交给开着的会话（`Steer`），没有开着的会话时留给下一个 |
| `backend/crates/janus-session/src/action/retract.rs` | 用户撤回自己发给会话的消息：经开着的会话撤回，或对服务没有持有的记录只记在事件里 |
| `backend/crates/janus-session/src/action/rename.rs` | 用户给目标 Run 或对话改名（`Sessions::rename`）：按 `given_title` 的规则存下标题、记 `run.renamed`、通知列表；Run 在不在服务里都一样 |
| `backend/crates/janus-model/src/record/mod.rs` | 一条记录是什么（`RecordKind`：目标 Run，或某种 Solo `SoloKind`）和它的事件记在谁名下（`LogOwner`，`events.owner`），以及存储和目录布局只看种类的差异：目录（`RecordKind::dirs`）、能否贴图，哪些文件是 Run 的输出和附件（`is_output`、`is_attachment`，客户端经 Run 的接口读、作为附件发出）；存储、目录布局和视图读这里。能否继续、能否停止这类规则在各种类自己的规则里（`janus-model` 的 `run/ops.rs`、`solo/ops.rs`） |
| `backend/crates/janus-model/src/record/status.rs` | 记录的状态 `RecordStatus`（合法转移集中在 `can_transition_to`）、失败的原因 `RecordFailure`（连同失败的事件 `RecordFailure::event`）和用户操作的去重状态 `CommandState`，目标 Run 和 Solo 共用；以及 `store` 存的两列的类型：谁派的目标 Run（`RunOrigin`，`runs.origin`）和一次尝试的状态（`AttemptStatus`，`attempts.status`） |
| `backend/crates/janus-model/src/record/facts.rs`、`solo/ops.rs` | 操作规则读到的一条记录的事实，按种类给出（`OpFacts`：目标 Run 的 `GoalFacts` 或 Solo 的 `SoloFacts`）；Solo 能做的操作和原因（`SoloFacts::allowed`、`SoloWhy`：只有目标 Run 能暂停，值班的会话在值班页停止，停止的对话不能继续，整理只有一轮） |
| `backend/crates/janus-model/src/record/ops.rs` | 用户对整条记录（目标 Run 或 Solo）能做的操作（`RecordOp`：暂停、继续、停止、立即开始、从中断处继续、删除）、拒绝的原因（`Why`，各种类的原因实现 `Reason`，两种都有的是 `Common`）和给客户端的回答（`answers`）。现在能不能做由各种类自己的规则判断：目标 Run 在 `janus-model` 的 `run/ops.rs`（`GoalFacts::allowed`），Solo 在 `janus-model` 的 `solo/ops.rs`（`SoloFacts::allowed`），持有记录的一方按种类给出 `OpFacts`（`record/facts.rs`），交汇处按记录的属主问。执行操作时和给客户端的视图（`RecordView::actions`）用同一条规则，见 [Run 操作](../interfaces/20261206-http_api_runs.md#run_actions) |
| `backend/crates/janus-holding/src/lib.rs` | 交汇处的服务对象 `Holding`：把目标 Run 和 Solo 一起交给用户，两边彼此不引用，交汇处也不点它们和视图的名，按记录的属主选一个经 `Holds` 问（在不在内存里、操作规则读到的事实、在干活的记录）；状态胶囊（`row_label`）；听总线：全局事件流、有人等座位时关掉 Run 和 Solo 里最闲的会话（`park_idlest`，关掉时记下的话 `parked_ev` 在会话层的 `steer.rs`）。会话的 MCP 服务各自由目标 Run 和 Solo 服务 |
| `backend/crates/janus-holding/src/dispatch.rs` | 用户的操作请求经会话层检查后，按属主交给目标 Run（`act_on_run`）或 Solo（`act_on_solo`） |
| `backend/crates/janus-model/src/tools.rs` | 一个会话在 `janus` 服务上有哪些工具（`Tools`）：自己的一组工具 `Toolset`（负责人、协作者、值班、提议数字员工）、对项目记忆的权限 `MemoryAccess`、能否发布 Artifact；由目标的席位（`janus_runs::tools`）或 Solo 的种类（`SoloKind::tools`）给出。还有各组工具共用的提示（`read_hints`、`act_hints`、`remove_hints`）和负责人与值班共用的 `ask_user` 参数；视图读的调用记录是哪个 `janus` 工具的（`CalledTool`、`JanusTool`，记录名是 `janus.<工具名>`） |
| `backend/crates/janus-holding/src/lists.rs` | 任务和对话合在一起的列表（`Holding::records`）和它的一行（`ListedRecord`：标题、谁在做、状态、等用户的几条、行尾的字、能不能删），以及什么算在干活（`Holding::working`） |
| `backend/crates/janus-holding/src/sidebar.rs` | 侧栏（`Holding::sidebar`）：按项目、临时对话和状态分组，值班合成的一行，以前移除的项目留下的单独一组 |
| `backend/crates/janus-holding/src/projects.rs` | 删除项目（`Holding::delete_all_of`）和它的确认框（`Holding::deletion`），没删完的接着删（`finish_deletions`），见[删除项目](../domains/20261031-agents_and_employees.md#project_delete) |
| `backend/crates/janus-holding/src/api.rs` | 这部分的路由：列表、侧栏、收件箱和它的标记、删除 Agent 和项目（`routes()`），以及记录页的读取、操作、删除和导出（`record_pages()`，由服务挂在 `/api/runs`、`/api/solos` 两个前缀下）；操作在自己的任务里跑完，客户端中途断开也不丢（`detached`） |
| `backend/crates/janus-holding/src/delete.rs` | 删除一条记录（`Holding::delete_record`）：按属主经 `Holds::delete` 交给目标 Run（`delete_goal`：先离开队列、做事时拒绝、去掉 worktree）或 Solo（`delete_solo`，值班的会话随值班一起删）；删除 Agent（`delete_agent`）：有 Run 或 Solo 还占着它时拒绝（`Holds::holds_agent`），否则交给 Agent 自己删（`remove_agent`） |

<a id="files_solo_view"></a>
## Solo 与视图

| 文件 | 职责 |
| --- | --- |
| `backend/crates/janus-solos/src/lib.rs` | Solo 的服务对象 `Solos`（叶子包 `janus-solos`）：持有内存里的 Solo、按种类的 `KindHooks`、值班的时钟、整理的先后、提议的锁和它往外问的端口（`GoalRuns`、`RecordViews`），自己听总线（值班、项目记忆、整理，资源库条目改了时停掉各 Solo 的服务器）；`ports.rs` 是它实现的 `SoloStarts` 和 `Memories` 实现的 `ProjectMemory`，`api.rs` 是这部分的 HTTP 路由（含 Solo 会话的 MCP 服务），`tools.rs` 是 Solo 会话的 `janus` 工具（按种类给出、给项目里的对话加上 `recall` 和 `remember`，以及按种类调用）和 `SessionServers for Solos`，`testkit/` 是上层测试用的测试数据库、建在它上面的 `Solos`、看值班时钟的函数和流程测试的辅助函数 |
| `backend/crates/janus-solos/src/solo/mod.rs` | Solo：一名 Agent 单独做的事（`Solo`、`SoloRecord`），持有一个 `Hub`，是会话层的另一个持有者 |
| `backend/crates/janus-solos/src/solo/kind.rs` | Solo 的种类（`SoloKind`：对话、值班的会话、整理项目记忆）和按种类不同的地方：只看种类的规则是列出三种的 `match`（`janus` 工具、会话日志、打开时的状态说明、闲置时是否关掉）；只有种类自己的模块知道的事是 `KindHooks`（系统层里的协作说明、一轮结束和会话出错后的收尾、用户回答提问之后），由 `Solos::kinds` 交给各种类，对话的在 `chat`（`ChatHooks`：项目的共享资料和记忆，回复后说一声），值班的在 `loops`（`LoopHooks`），整理的在 `memory::consolidation`（`ConsolidationHooks`） |
| `backend/crates/janus-solos/src/solo/create.rs` | 建一个 Solo：自己的工作目录（`own_workdir`）、唯一的成员（`single_member`）、记录（`new_solo`）和 `run.created` 的数据（`created_data`）；对话、值班和整理都这样建 |
| `backend/crates/janus-solos/src/solo/conversation.rs` | Solo 的会话：新开的会话带上的最近对话（`said_so_far`），打开（`open_solo`）、服务重启或闲置关掉后重新打开（`resume_solo`）、状态，和 Solo 对每一轮的处理（`Conversant for Solo`：对话的上限、关掉闲置的会话） |
| `backend/crates/janus-solos/src/solo/crew.rs` | 给对话拉人：查团队、关掉会话、交给目标 Run（`bring_in`），见[对话中途拉人](../domains/20261120-chats.md#bring_in) |
| `backend/crates/janus-solos/src/solo/in_project.rs` | 临时对话放进项目：关掉会话、搬文件、改到项目名下（`put_in_project`），以及加载原会话后要告诉它的话（`moved_note`），见[临时对话放进项目](../domains/20261120-chats.md#into_project) |
| `backend/crates/janus-solos/src/solo/actions.rs` | 用户对 Solo 的操作（`solo_action`）和停止（`cancel_solo`）；不在内存里的 Solo 先重新打开再处理（`dispatch_stored_solo`）；应用打开对话页时重新打开会话（`open_chat`）；重启后把没结束的 Solo 记为中断（`Solos::recover`） |
| `backend/crates/janus-view/src/lib.rs` | 客户端看到的一条记录（目标 Run 或 Solo，叶子包 `janus-view`）：从事件日志逐条折叠出子任务、尝试、Agent、等人处理的请求、消息和交付（`state.rs` 的 `RunState`），`board.rs` 是看板事实，`rest.rs` 是负责人一轮结束以后在等谁、什么时候要提醒用户，`review.rs` 是交付的审阅阶段、还有几个没解决，`sessions.rs` 是每个会话的事件、轮次和输入框模式，`turns.rs` 把会话排成按轮显示的行，`lines.rs` 是每个事件在会话里的一行字，`aside.rs` 是会话旁边的计划、控制项、命令、用量、Git 信息和待发送的消息，`feed.rs` 是任务页上团队的动态，`card.rs` 是 Run 卡片和团队面板的状态，`cards.rs` 是等人处理的请求卡片（含表单的字段和回答的骨架），`issues.rs` 是问题给人看的样子，`page.rs` 是任务页看板以外的内容（交付、改动、文件、输出），`audit.rs` 是审计页的系统规则检查，`suggest.rs` 是输入框的建议，`preview.rs` 是事件流发出的实时预览，`docs.rs` 是 Run 的 Markdown 文档清单，`words.rs` 按中文或英文写出这些条目的文字，`testkit.rs`（一直编译、只有测试用）把 `janus_model::testkit` 造的事件日志折叠回视图，视图和收件箱的测试共用，`api.rs` 是包自己的记录页路由（用量），由服务挂在 `/api/runs`、`/api/solos` 下；`Views` 为每个被问到的 Run 留一个折叠，只折叠新事件。只读，不改调度，见 [ADR：由事件推导的状态只在服务端算](../decisions/20261126-backend_owns_derived_state.md) |
| `backend/crates/janus-view/src/issues.rs` | 问题在视图里的样子（`IssueView`）：原话、依据、谁发现的、现在怎样、负责人为什么不改 |
| `backend/crates/janus-view/src/folds.rs` | 视图的服务对象 `Views`：为被问到的每条记录留一个折叠，下次只折叠新事件（`current`），或从日志读出回放到某个位置的（`with_fold`、`fold_until`），以及它的用量账本（`usage_ledger`）；记录页、撤回消息（`SaidSource`）和别的部分经端口 `RecordViews` 问的（目标 Run 的概况、谁暂停了一条记录、用量、一条记录现在要你处理什么和它在收件箱里的那一份）都从这里读，目标 Run 和 Solo 一样；记录删了（`Happened::Gone`）就放掉它的折叠 |
| `backend/crates/janus-view/src/pages.rs` | 一条记录的页面（服务对象 `Pages`）：某个位置的视图（`record_view`，回放时按事件前缀重算）、新打开的行带来的内容（`drawn`）、输入框的建议（`suggest`）、会话从资源库拿到了什么（`session_resources`）。记录在不在内存里、能做哪些操作经端口 `Records` 问交汇处，值班的名字经 `SoloStarts` 问 Solo；`api.rs` 是这几页和用量账本的路由 |
| `backend/crates/janus-view/src/store.rs` | 跨记录的查询（`ViewsDb`）：一个 Agent 的会话最近给出的命令列表（`last_commands`），对话的输入框在自己的会话说话之前用它 |
| `backend/crates/janus-view/src/inbox.rs` | 一条记录在收件箱里的那一份（`Views::record_entries`，交汇处经端口 `RecordViews::inbox_entries` 问）：条目由它的视图的事实（`Asks`）写出，和 Run 页的「待处理」逐项一致；记录本身要你看的（停了的 Run 及其原因、待看的整理）；对话里等你接话的回复（`reply`）；读没读它的事件（读过的折叠留着） |

<a id="files_goal_run"></a>
## 目标 Run

| 文件 | 职责 |
| --- | --- |
| `backend/crates/janus-model/src/run/event_data.rs` | 目标 Run 的事件里除类型之外带的东西：输出是什么（`OutputKind`）、子任务为什么重做（`ReopenReason`）或失败（`FailReason`）、尝试失败后接着做什么（`AfterAttempt`）、接回的会话因为什么断的（`BrokeOffKind`）、协作者在看板上写的是什么（`BoardPostKind`） |
| `backend/crates/janus-model/src/run/origin.rs` | 谁要的目标 Run（`Origin`：用户、值班的 `dispatch`、管家），排队时由要的一方给出 |
| `backend/crates/janus-model/src/loops.rs` | 别的部分看到的值班（`LoopGlance`：id、项目、它的会话、名字、是否暂停、是否醒着） |
| `backend/crates/janus-model/src/memory/mod.rs` | 各部分共用的项目记忆的数据：一条记忆（`Memory`）、它的类型和一个词的叫法（`MemoryKind`、`kind_label`）、依据（`MemoryBasis`、`MemoryRef`），以及一次整理留下的用户的纠正（`Corrections`，管家记跟进时经端口 `ProjectMemory` 读）；`said.rs` 是 Run 里说过的话、谁说的、对谁说的（`Said`、`Speaker`、`SaidTo`）。从哪些事件读出来归项目记忆 |
| `backend/crates/janus-model/src/run/merge.rs` | 目标 Run 带回分支的东西：每次合并回分支的记录（`MergeBack`）、替 Run 没提交的改动做的提交的说明（`commit_message`）和说明里写着的 Run（`runs_named`），交付的文字（`delivery_text`），以及合并依据的用户的话（`Asked`）和交付之后的合并怎样改写它（`follow_up`） |
| `backend/crates/janus-model/src/pending.rs` | 让工作停下来、等人处理的事（`PendingFact`、`PendingKind`）和一键回答（`QuickAction`），Agent 原样给的审批（`Approval`），Janus 暂停 Run 时断掉的会话（`PauseCause`），一条记录现在要用户处理什么（`RecordAsks`）。视图从事件算出它们，收件箱和管家读 |
| `backend/crates/janus-model/src/inbox.rs` | 收件箱的一条（`InboxEntry`）和它是关于什么的（`InboxKind`），管家读的收件箱两组（`InboxLists`），系统通知的内容（`Alert`），一条记录在收件箱里的那一份（`RecordEntries`，视图经端口交给交汇处） |
| `backend/crates/janus-model/src/record/glance.rs` | 列表怎样称呼一条记录（`RecordGlance`：id、标题、状态胶囊、项目），给只读列表的一方（管家的概况） |
| `backend/crates/janus-model/src/record/crew.rs` | 队伍改了的事件（`CrewChanged`：谁来了、谁走了、换了谁当负责人）和它的文字 |
| `backend/crates/janus-model/src/record/said.rs` | 日志里没存文字的事件怎样说（`said`：审批和表单请求、失败的尝试和 Run、Janus 自己的暂停、重启打断、撤回的问题、改名、改队伍）；列表、收件箱、负责人的看板和管家的消息都这样读 |
| `backend/crates/janus-model/src/record/title.rs` | 用户给记录起的标题的规则（`given_title`：只有目标 Run 和对话能改，去掉首尾空白、并成一行，不能为空、最多 100 个字）和拒绝的原因（`TitleWhy`） |
| `backend/crates/janus-model/src/run/glance.rs` | 目标 Run 的概况（`GoalGlance`：现在的目标、看板上每个子任务的状态、负责人最后说的话） |
| `backend/crates/janus-model/src/run/unfinished.rs` | 交付没做完的事（`Unfinished`：失败、没执行的子任务和没解决的问题），从交付的 `notDone` 和问题读出，和它的说法；交付变琥珀色（`left_unfinished`）、收件箱计数和带回结果时告诉负责人都按它 |
| `backend/crates/janus-model/src/json.rs` | 按事件的写法读 JSON 字段：缺的字段读成空（`text`、`texts`、`list`、`truthy`） |
| `backend/crates/janus-model/src/session/permission.rs` | 审批选项做什么（`PermissionKind`，ACP 的名字），以及不管 Agent 怎么写都用的统一说法 |
| `backend/crates/janus-model/src/session/withdrawal.rs` | 负责人交给用户的问题为什么被撤回（`Withdrawal`：用户在对话里回复了），它的说法和 `decision.withdrawn` 事件 |
| `backend/crates/janus-runs/src/lib.rs` | 目标 Run（叶子包 `janus-runs`）：服务对象 `Runs`（持有 kernel、`Sessions`、`Library`、Run 的登记表、派发队列、worktree 的写锁和它往外问的端口 `RecordViews`、`ProjectMemory`），一个会话在 `janus` 服务上有哪些看板工具（`tools`），负责人说明里的协作者名单（`collaboration`）和项目记忆那一节（`memory_note`） |
| `backend/crates/janus-runs/src/orchestrator/mod.rs` | 编排器的核心：事件的写入与广播，等待者和状态转移；子模块如下 |
| `backend/crates/janus-runs/src/orchestrator/run_state.rs` | Run、子任务和尝试的内存状态（`Run`、`Subtask`、`RunState`、成员快照 `Member`）和它们用到的时间常量 |
| `backend/crates/janus-runs/src/orchestrator/merge.rs` | 把 worktree 里的结果带回用户的分支：每次交付时（`run.merged`；上次合并之后还有没完成的子任务时先不带回，`held`），以及用户在对话里要求时；记下这次留下的提交，下一次从它开始 |
| `backend/crates/janus-runs/src/orchestrator/merge_asked.rs` | 用户在对话里要求的合并：核对依据的那句话是不是用户在最近一次交付之后说的，当场合并或记下要求等下一次交付（`run.merge_asked`），`merge` 工具的实现（`Runs::board_merge`） |
| `backend/crates/janus-runs/src/store/mod.rs` | 目标 Run 自己的表和列的查询（`RunsDb`）：派发队列、负责人读到的位置、worktree 里的 Run，子任务的尝试、输出和验证；`merge_backs.rs` 是每次合并回分支的记录（`MergeBacksDb`，记录的类型 `MergeBack` 在 `janus-model` 的 `run/merge.rs`） |
| `backend/crates/janus-runs/src/orchestrator/crew.rs` | 目标 Run 改队伍（`change_crew`）：排队中整支换，开始后加人减人；离开的人手上的子任务回到待派，并告诉负责人（`tell_lead`），见[进行中改队伍](../domains/20261031-run_lifecycle.md#crew_change) |
| `backend/crates/janus-runs/src/orchestrator/parking.rs` | 目标 Run 负责人的会话什么时候可以关（`parkable`），可以关的里面最闲的一个（`idlest`），以及记下它关了（`session.parked`） |
| `backend/crates/janus-runs/src/config.rs` | 目标 Run 的时限和上限（`RunsConfig`：失败后重试的等待、同时进行的尝试和 Run 的上限、用量的参考值），由组合根从设置构造 |
| `backend/crates/janus-runs/src/crew.rs` | 拉了人的对话变成目标 Run：搬目录、换表、排队（`take_chat`），负责人接上对话的规则和要告诉它的话（`FromChat`），见[对话中途拉人](../domains/20261120-chats.md#bring_in) |
| `backend/crates/janus-runs/src/queue.rs` | 派发队列：创建目标 Run、按名额补位、开始时准备 worktree 和快照；内存里的部分是 `DispatchQueue`（发名额的锁、还没轮到自己请求的 Run、重启后自动继续的 Run），见[派发队列](../domains/20261031-run_lifecycle.md#dispatch_queue) |
| `backend/crates/janus-runs/src/api.rs` | 目标 Run 自己的 HTTP 路由：会话的 MCP 服务（`/mcp/run/…`），由服务合并；列表、记录页和操作在交汇处 |
| `backend/crates/janus-runs/src/serve.rs` | 目标 Run 会话的 `janus` 工具（`SessionServers for Runs`）：按席位给出说明和工具列表，调用依次交给项目记忆（经 `ProjectMemory` 端口）、Artifact 和看板（`board_tool`） |
| `backend/crates/janus-runs/src/ports.rs` | 别的部分经端口 `GoalRuns` 问的目标 Run（`Runs` 实现）：排进派发队列、接手一个拉了人的对话、最后一次交付的文字、是否暂停、合并回分支的记录；由组合根交给用的一方（值班和整理的 `Solos`、管家的 `StewardPorts`），见[端口](../decisions/20261219-ports_between_packages.md) |
| `backend/crates/janus-runs/src/orchestrator/lifecycle.rs` | 驱动 Run：开始前的提醒、调度循环、交付，删除时去掉它的 worktree |
| `backend/crates/janus-runs/src/lead/mod.rs` | 负责人：目标会话（`lead_goal`）、负责人说明（`goal_collaboration`）、推送进会话的看板消息，交付之后的一轮怎样收尾，以及记下系统层和发出的提示（`record_system`、`record_session_prompt`） |
| `backend/crates/janus-runs/src/orchestrator/conversation.rs` | 交付后和负责人的对话（`spawn_conversation`），以及目标 Run 对主会话每一轮的处理（`Conversant for Run`：目标是否还在推进、交付、对话结束后离开内存） |
| `backend/crates/janus-runs/src/lead/resume.rs` | 负责人在重启或会话中断后回到目标：子任务各在哪里（`board_on_resume`）、什么打断了它，新会话写进说明，加载回原会话时写进下一条提示 |
| `backend/crates/janus-runs/src/lead/report.rs` | 负责人一轮的报告：按说明要求的标题从最后一条回复拆出结论（`LeadReport`），这一轮负责人建议写进共享资料的行（`shared_context_suggestions`），以及之后的会话读到的交付文字 |
| `backend/crates/janus-runs/src/board/lead.rs` | 负责人的看板工具：编排、`wait`、回答、返工（`retry`）、修订结果（`amend`）、取消、交给用户决定（`ask_user`，经会话层的 `Sessions::escalate`） |
| `backend/crates/janus-runs/src/board/critic.rs` | 问题清单上的工具：挑错的人交结论（`report_issues`），负责人看清单、记下问题、写明不改（`issues`），以及给问题编号（`raise_issue`） |
| `backend/crates/janus-runs/src/board/views.rs` | 看板给会话看的内容：一个子任务的全部信息（`board` 带 `subtask`）和协作者眼里的其他子任务（`board`） |
| `backend/crates/janus-runs/src/board/member.rs` | 协作者的看板工具：交结果（`janus.submit`，交来时就核对，不合格的同一轮退回）、给负责人的提问（`janus.ask`，`Question`，可附拆分提议）、写进展（`board_post`）；交的东西在这一轮结束时由尝试取走 |
| `backend/crates/janus-runs/src/board/mod.rs` | `janus` 服务上的看板工具：负责人和协作者那一组的定义和说明（`definitions`、`lines`），一次调用交给哪个看板方法（`Runs::board_tool`） |
| `backend/crates/janus-runs/src/board/tools.rs` | 看板提供的工具：负责人和协作者的工具（`LeadTool`、`MemberTool`，名字和定义在同一个枚举上）、编排校验 |
| `backend/crates/janus-runs/src/board/entries.rs` | 负责人读到的看板消息：哪些事件叫醒或结束 `wait`、推进负责人会话，每个事件写成一条看板消息（`board_entry`） |
| `backend/crates/janus-runs/src/attempts/mod.rs` | 子任务的一次尝试：提示、一轮轮做到交结果、结果核对，以及尝试结束后子任务的去向（重试、失败、完成） |
| `backend/crates/janus-runs/src/attempts/critique.rs` | 一轮挑错的尝试：它的约定（`critic_rules`）和提示（`critique_prompt`），结束时把发现的问题记下来 |
| `backend/crates/janus-runs/src/attempts/session.rs` | 尝试在哪个会话里做：回到重启或失败打断的会话、接着上游或自己之前的会话，或新开一个，并记下要求接续却没接上的原因 |
| `backend/crates/janus-runs/src/orchestrator/critique.rs` | 交付前：告诉负责人没处理的失败，再安排挑错、选人、把问题发回去、请负责人决定或重写结论，都做完才交付（`deliver_once_sound`） |
| `backend/crates/janus-runs/src/orchestrator/issues_page.rs` | 交付时没解决的问题和没做成的子任务，写成用户逐条回复的那一页（`publish_issues_page`），见[没解决的问题那一页](../domains/20261209-artifacts.md#issues_page) |
| `backend/crates/janus-runs/src/orchestrator/changes.rs` | Run 的改动存成输出：每个子任务的 diff、下次交付要合并回去的整个 Run 的 diff，以及保存输出本身 |
| `backend/crates/janus-runs/src/orchestrator/edits.rs` | 会话的工具调用改过的文件：记成痕迹，和其他子任务的冲突报给负责人，并提醒正在进行的一轮 |
| `backend/crates/janus-runs/src/orchestrator/prompts.rs` | 发给会话的说明和子任务提示，以及结构化结果的解析 |
| `backend/crates/janus-runs/src/orchestrator/actions.rs` | 用户对目标 Run 的操作 |
| `backend/crates/janus-runs/src/orchestrator/recovery.rs` | 重新打开 Run（`resume_run`）、重启后的恢复（`recover`）与继续：从事件日志重建子任务和痕迹 |
| `backend/crates/janus-runs/src/orchestrator/tests.rs`、`backend/crates/janus-runs/src/testkit/mod.rs` | 编排器的单元测试；`testkit/`（一直编译、只有测试用）是建在测试数据库上的 `Runs`（端口给空实现，有人等座位时停掉最闲的 Run）、测试用的 Run（`test_run`）和成员（`member_with`），`flow.rs` 是目标 Run 的流程测试夹具（`GoalServing`：开 Run、等交付、子任务），通用的在会话层的 `testkit/flow.rs` |
| `backend/crates/janus-runs/src/flow_tests/`、`backend/crates/janus-solos/src/flow_tests/`、`backend/src/tests/flow/`、`backend/src/app/testkit.rs` | 端到端流程测试：只靠目标 Run 的在 `janus-runs` 包里，只靠 Solo 的在 `janus-solos` 包里，要用到整个服务的在 `backend/src/tests/flow/`，三处各自的夹具在所在目录的 `harness.rs`，见[测试夹具](../operations/20261031-testing.md#harness)；`app/testkit.rs` 是各模块测试共用的 `test_app`（新的 Janus home 加上替身运行组件） |
| `backend/crates/janus-model/src/run/subtasks.rs` | 编排中的团队结构：看板上的子任务（`SubtaskDef`）和每个子任务的尝试次数上限（`MAX_ATTEMPTS`）、子任务负责的文件（`owns`）和续接会话（`continues`）的校验、谁负责某个文件、协作者提示中的对应段落、负责人说明中「团队怎么组织」一节 |
| `backend/crates/janus-model/src/run/critique.rs` | 挑错进行到哪里（`Critiques`，从事件推出）和下一步做什么（`Critiques::next`），一次交付最多几轮，交付写明的挑错情况（`Summary`、`Missing`） |
| `backend/crates/janus-model/src/run/issues.rs` | 问题和问题清单（`Issue`、`Issues`），一条问题现在怎样（`Standing`），工具交来的一条怎样读和核对（`Found`） |
| `backend/crates/janus-model/src/run/diff/mod.rs` | 改动怎样给人看：保存的 diff 输出按文件、代码块和行解析（两边的行号），一次编辑的改动行加前后各 3 行，增删行数（最短编辑），以及把对 diff 的审阅意见写成一条消息 |
| `backend/crates/janus-model/src/run/traces.rs` | 子任务在工作目录里留下的痕迹：每个子任务改过的文件和每个文件最后的修改者、diff 输出的范围、结果与痕迹的对账、完成后又被改过的文件 |
| `backend/crates/janus-model/src/run/status.rs` | 目标 Run 各部分的状态枚举：子任务（合法转移集中在 `SubtaskStatus::can_transition_to`）、结果怎样带回分支（`MergeState`） |

<a id="files_features"></a>
## 对话、收件箱、项目记忆、值班与管家

| 文件 | 职责 |
| --- | --- |
| `backend/crates/janus-steward/src/lib.rs` | 管家（叶子包 `janus-steward`，服务对象 `Steward`，经 `StewardPorts` 里的端口问目标 Run、Solo、记录、视图和项目记忆）：设置（`Settings`，密钥单独存）、同意、信息源（`Source`）、内存里的状态（`StewardState`），删除全部数据；子模块按功能分：`sources/`（信息源插件和收集；`notifications` 和 `bplist` 读通知中心的数据库，`notification_items` 每分钟收集通知，存成条目）、`connectors/`（连接的账号和本机的 Apple 应用：`flow` 连接和登录，`collect` 收集外部账号的 Agent，`mail` 是 Gmail 的只读 IMAP 工具，`apple` 读日历、提醒事项和备忘录，`lookup` 回答时查，`view` 卡片）、`wiki/`（用户能改的 Wiki：`page` 读写一页，`store` 管文件和 Git，`edit` 是管家改页的规则，`about_you` 从「我」页做出给对话和任务的「关于你」）、`follow_ups`（跟进和把它交给团队、数字员工或 Agent）、`corrections`（项目记忆整理按用户的纠正写了偏好、做法时，Janus 记的那条跟进）、`sidecar/`（pi SDK 的 sidecar：安装、起进程和一轮的协议）、`agent/`（管家自己的 Agent：`conversation` 是前台的常驻 Agent，用户的消息和写简报的请求排成一条队列、插进进行中的一轮、存回答和简报；`work` 是前台和后台两条线、每分钟的检查、归纳和夜里的回看、用户对操作记录的操作，随消息发的图片；`tools` 是管家的工具和自主等级；`library` 是前台用资源库的 Skill 和 MCP 服务器的工具；`shell` 是前台以用户的账号运行命令的工具；`prompts` 是系统提示和简报的提示；`model_error` 把调用模型的错误说成用户知道去哪改的话）、`projects/`（转交：看得到哪些项目、转交的工具和提示；`who` 按 id 或名字找出项目和谁来做；`overview` 是各项目和对话的概况；`drafts` 起草、等用户的话再派出目标 Run 或开对话；`chats` 是开对话和每一轮说了什么；`runs` 是派出的 Run 和开的对话怎样了、转话、回答和停下；`view` 是视图的 `projects`；`messages` 把派出的 Run 和开的对话的动静写进管家的对话）、`briefs`（每日简报的请求、存下和回顾）、`tidy/`（收拾文件夹的方案；`ops` 检查、执行和撤销改动，`trash` 移到废纸篓）、`wechat/`（接微信 ClawBot：`ilink` 是腾讯 iLink Bot 接口，`receive` 收消息和发回回答，`brief` 把每日简报、团队消息和到期提醒发到微信）、`view/`（给应用的视图；`activity` 是操作记录，`wechat` 是发到微信的那些的说法）；存储在 `backend/crates/janus-steward/src/store/` 的 `mod.rs`、`activity.rs`（操作记录）、`notifications.rs`（读通知的游标）、`projects.rs`（转交出去的任务和对话）、`tidy.rs`（收拾方案）、`wiki.rs`（Wiki 的引用、建议和跟进）和 `wechat.rs`（微信连接），接口在 `backend/crates/janus-steward/src/api.rs`（只回答本机应用），sidecar 的脚本（`sidecar.mjs`，让上下文不超过模型窗口的 `context.mjs` 和它的测试）和 lockfile 在 `backend/crates/janus-assets/sidecar/`。见[管家](../domains/20261202-steward.md) |
| `backend/crates/janus-steward/src/config.rs` | 管家的节拍和它连到的外部地址（`StewardConfig`：多久看一次、微信、连接器、Gmail、读日历的程序、废纸篓、Wiki 能否用本机仓库；后几项只有测试改），由组合根从设置构造 |
| `backend/crates/janus-model/src/schedule.rs` | 值班的时间表：五段 cron，按 Janus 的时区的墙上时间算下一次 |
| `backend/crates/janus-solos/src/memory/mod.rs` | 项目记忆（服务对象 `Memories`）：记忆的读写规则和 `recall`、`remember`、`forget` 工具、注入会话系统层的那一节、交付后自动开始和手动开始的整理（`kind` 为 `consolidation` 的 Solo）；子模块 `tools` 是这三个工具（按会话的持有者 `Holder` 和权限 `MemoryAccess` 调用，不区分目标 Run 和 Solo），`refs` 是记忆依据的文件和它们变了没有，`history` 是用户的改动和每条记忆的历史版本，`consolidation` 是整理的开始、说明、收尾和撤销，`said` 从交付的 Run 的事件读出说过的话和对谁说的（类型在 `janus-model` 的 `memory`），见[项目记忆](../domains/20261123-project_memory.md) |
| `backend/crates/janus-solos/src/loops/mod.rs` | 值班：增删改和时钟（开工与摸鱼）；`input.rs` 核对用户填的内容，`prompt.rs` 是系统层和开工的提示，`tools.rs` 是 MCP 工具，`dispatch.rs` 派目标任务，`chats.rs` 交给一个人的对话，`handover.rs` 换人，`log.rs` 是日志和时间线；存的 `LoopDef` 在 `janus-library` 的 `loops.rs`；`loops/words.rs` 是客户端读到的值班文字（时间表、状态、下次醒来，按 Janus 的时区），见[值班](../domains/20261121-loops.md) |
| `backend/crates/janus-holding/src/inbox/mod.rs` | 跨记录的收件箱（`Holding::inbox`：挑出需要关注的记录，经端口 `RecordViews` 问每条的那一份，按用户的推迟和忽略分好，再按项目和 Run 归拢，侧栏和项目页的数字由它来），以及推迟、忽略的记录（`Holding::mark_inbox`） |
| `backend/crates/janus-holding/src/inbox/marks.rs` | 收件箱条目的推迟和忽略（`InboxMark`、`InboxMarksDb`，`inbox_marks` 表） |
| `backend/crates/janus-holding/src/inbox/ports.rs` | 管家和记录页经端口 `Records` 问的记录（`Holding` 实现）：在不在内存里、操作规则读到的事实、现在要用户处理什么、状态胶囊、列表的一行、收件箱，以及像页面上的按钮一样做操作；由组合根交给管家的 `StewardPorts` 和记录页的 `Pages` |
| `backend/crates/janus-model/src/chat.rs` | 要开始的一个对话（`NewChat`，用户和管家都用它），和文件夹没起名时怎样称呼（`project_name`） |
| `backend/crates/janus-solos/src/chat/mod.rs` | 和一个 Agent 或一名数字员工的对话：开始对话（`start_chat`，用 `solo/create.rs` 建 Solo）、它的工作目录（项目的文件夹，临时对话是自己的目录）、开始时的会话选项（`chat_options`）；`propose.rs` 是对话里提议数字员工的工具和提议，`tidy.rs` 是建议整理名单的工具和请招聘顾问来看的对话（`ask_tidy`），见[对话](../domains/20261120-chats.md) |
