# Run 生命周期

本文说明 Run 和子任务的状态机：创建、调度、尝试、核对结果、重试、挑错、交付、用户操作和恢复。Run 在哪里改文件、怎样合并回分支见 [Run 的工作目录](20261206-run_workdir.md)。负责人与协作者之间的协作规则见[目标模式与共享看板](20261031-goal_mode.md)，事件字段见[事件参考](../interfaces/20261031-events.md)。

## 导航

- [创建 Run](#create_run)、[派发队列](#dispatch_queue)：修改 `enqueue`、快照内容，或同时在做的 Run 数和排队规则时阅读。
- [图片附件](#attachments)：修改 `backend/crates/janus-model/src/attachments/`、目标或消息的图片、提示中的图片块时阅读。
- [工作目录](20261206-run_workdir.md#workdir_model)：涉及任务在哪里读写、diff 和 Git 时阅读。
- [子任务调度](#scheduling)、[一次尝试](#attempt)、[核对结果](#verification)、[重试、返工与失败](#retry)：修改调度循环、尝试流程或 `retry` 时阅读。
- [挑错](#critique)、[问题](#issues)：修改交付前谁来挑错、挑错的人看到什么、几轮之后停、问题发回给谁，或哪些问题挡住合并时阅读。
- [额度用完](#quota)：修改一个 Agent 额度用完时谁停下、换成谁、怎样接着做，或备用 Agent 时阅读。
- [停滞检测](#watchdog)：修改 `watchdog`、`watch_call`，或调整什么算「没有进展」时阅读。
- [交付条件](#delivery_conditions)：修改 `execute` 的结果判断时阅读。
- [Run 状态](#run_statuses)、[用户操作](#user_actions)、[中断与恢复](#recovery)：修改 Run 状态的含义、停止和暂停等操作，或服务重启后的恢复时阅读。
- [进行中改队伍](#crew_change)：修改任务开始前后怎样加人、减人、改分身数，或离开的人手上的子任务怎么办时阅读。
- [改名](#record_title)、[撤回消息](#retract)：修改目标 Run 或对话的标题，或撤回消息时阅读。

每个目标 Run 都以负责人用 `/goal` 推进目标开始，子任务全部来自负责人的编排，见[目标模式与共享看板](20261031-goal_mode.md)。和一个 Agent 或一名数字员工的对话不是 Run，而是 Solo（`kind` 为 `chat`），没有看板、调度和交付，规则见[对话](20261120-chats.md)；值班的会话也是 Solo（`kind` 为 `loop`），见[值班](20261121-loops.md)；本文其余部分说的都是目标 Run。目标 Run 由用户在项目里交给团队，或由值班派发，或由[管家](20261206-steward_projects.md#teams)替用户派出（`origin`），三者走同一个[派发队列](#dispatch_queue)。调度循环（`execute`）只负责执行看板上的子任务并判断何时交付。

<a id="create_run"></a>
## 创建 Run

每个目标 Run 都先进[派发队列](#dispatch_queue)，有名额时立即开始。`Runs::enqueue`（`queue.rs`）依次执行：

1. 目标不能为空（只附了图片时目标记为「按附图完成」），项目和它的文件夹必须存在，团队要合规则（[谁来做](20261031-agents_and_employees.md#teams)），每个成员都能构建运行环境（`spec_for`）；缺少 CLI 或运行组件没有安装时直接报错，不排队。
2. 保存随目标粘贴的图片，写入状态为 `queued` 的 Run（快照只有项目 `project`、交给谁 `who`、`goalImages` 和可选的 Token 展示参考值 `tokenReference`），记一条 `run.queued`。
3. 有名额时这个 Run 立即离开队列并开始，开始完才返回，和不排队时一样；否则留在队列里，返回 id。

开始（`start_run`）时按项目和团队当时的设置准备：

1. 重新读取项目和成员，检查目录和每个成员的运行环境；项目已被移除或 Agent 不能用时，Run 记为 `failed`（`run.failed`，「任务没能开始」）。
2. 判断工作目录是不是 Git 仓库；是则记录当前 `HEAD` 作为基线和当前检出的分支（交付时合并回这里），并为这个 Run 创建 worktree（`worktrees::create`），见[工作目录](20261206-run_workdir.md#workdir_worktree)。
3. 复制 Skill，写入完整的 Run 快照（项目、团队、成员、是否 Git、基线、worktree），见[数据模型与存储](../architecture/20261031-data_model.md#snapshots)和[图片附件](#attachments)。
4. 启动驱动它的后台任务，记 `run.created`，进入负责人的目标会话（`goal`）。

Run id 是 `r` 加当前毫秒时间戳的 base36 编码（`util::new_id`）；同一毫秒内创建的 Run 依次加一，id 不会重复。

快照中的项目带着开始时的[共享资料](20261031-agents_and_employees.md#shared_context)，之后修改项目的共享资料不影响这个 Run，从中断处继续时也使用快照中的版本。

<a id="dispatch_queue"></a>
## 派发队列

一个 Janus 服务只有一个派发队列，跨所有项目，先进先出（`backend/crates/janus-runs/src/queue.rs`）。它限制的是同时在做的目标 Run 数，和 Run 内部的[并发上限](#scheduling) `max_concurrent_attempts` 是两层。

- **名额**：`max_running_runs`（`JANUS_MAX_RUNNING_RUNS`，默认 8，范围 1 到 32，见[配置](../interfaces/20261031-configuration.md#settings)）。只有状态是 `starting` 或 `running`、且没有暂停的目标 Run 占名额，服务重启后正在[自动继续](#recovery)的 Run 在重新开始之前也算；已交付、已验收、等用户继续的已中断 Run，对话，暂停中的 Run 都不占（它们开着的 Agent 进程算在[座位](#agent_seats)里）。
- **排队的 Run** 只有记录和 `run.queued` 事件：没有 worktree、成员快照和会话，项目的设置、成员、资源库和基线都在开始时才确定。队列就是状态为 `queued` 的 Run 按创建时间排序，不另存，服务重启后原样保留。
- **进队**：Run 的记录和第一条事件 `run.queued`（序号 1）在同一个数据库事务里写入，进队之前没有任何人能把它领走。
- **补位**（`pump`）：有 Run 状态变化（`set_status`）、暂停或继续时，把空出的名额按顺序交给排队最久的 Run。数不清名额（读数据库出错）时这一次不派。领走是带条件的更新（只改仍是 `queued` 的行）加一条 `run.starting`，在同一个事务里；没领到就不开始，所以同一个 Run 不会被开始两次。服务在开始监听之后才补位，启动失败不会消耗队首。
- **有名额时准备好才返回**：创建请求自己的 Run 在这个请求轮到补位之前不会被别的补位领走（`App.fresh`），所以有名额时请求返回时 Run 已经准备好、在运行；没轮上就立即再补位一次，不会空等。管家派的 Run 例外（`enqueue_now`）：进队就返回，补位在后台，管家的一轮不等 worktree。
- **准备没完成的 Run**：领走后、写入快照前服务停了的 Run，重启时回到队列原来的位置（`run.requeued`），不记为中断；准备失败（项目移除了、Agent 不能运行）的记为 `failed`，用户「从中断处继续」时重新排队。这类 Run 没有快照，不能直接恢复，也不能发消息。开始准备时如果发现上次留下的同名 worktree，先移走再重建。
- **用户操作**：排队的 Run 只接受 `start`（立即开始，不等名额）和 `cancel`（取消，`run.cancelled` 和状态在同一个事务里），其余操作返回 409；已经被领走时这两个操作也返回 409。也可以删除。「从中断处继续」和给中断的任务发消息同「马上开工」一样，是用户直接要求开始，不等名额。暂停一个 Run 会让出名额，继续后它照常进行，这时同时在做的 Run 可能超过名额数，新的 Run 继续排队直到有名额。
- **排队太久**：派发队列每分钟看一遍排队的 Run（`watch_queue`，`start.rs` 的周期任务），这一次进队（最后一条 `run.queued` 或 `run.requeued`）之后等满 `WAIT_NOTICE_AFTER`（30 分钟）、还没写过 `run.queue_waited` 的，写一条 `run.queue_waited`（`to` 为 `user`，`data` 带等了多久、在做的和最多同时做几个、排在它前面几个）。计时按事件的时间戳，不靠内存：服务重启不会重新计时，也不会再告诉一次；重新排队算新的一次。事件只在 Run 仍是 `queued` 时写，和读状态在同一个事务里（`Db::note_queued`）。开始准备（`run.starting`）后收件箱的条目自然消失，不另写 `resolved`。
- **排位**：`GET /api/records` 和 `GET /api/runs/{id}` 中排队的 Run 带 `queuePosition`（1 是下一个），和状态在同一条查询里算出，见 [HTTP API](../interfaces/20261206-http_api_runs.md#run_list)。删除 Run 也发全局事件流通知，排在后面的 Run 的排位随之更新。

<a id="agent_seats"></a>
## Agent 进程的上限与闲置回收

每个 ACP 会话是一对常驻进程（运行组件和 Agent，闲着时一对 Codex 约 250 MB 内存）。派发队列和 `max_concurrent_attempts` 管「同时做多少事」，这里管「同时开多少进程」，对目标 Run、对话和值班一起算（`seats.rs`，交汇处的 `Holding::park_idlest`），见 [ADR](../decisions/20261122-agent_seats.md)。

- **座位**：`max_agent_sessions`（`JANUS_MAX_AGENT_SESSIONS`，默认 12，范围 1 到 64，见[配置](../interfaces/20261031-configuration.md#settings)），实际取它和 `max_running_runs + 1` 中较大的：在做的目标 Run 的负责人一直占着座位，至少留一个给它们的协作者。每个会话在启动进程前拿一个座位（`open_session` 的 `take_seat`），进程被关掉或释放时还回。配置检查和登录这类一次性的进程不占座位。
- **满了的时候**：先请闲得最久的、可以关掉的会话让出座位（`Steer::Park`），新会话等空位，它的 Agent 状态是「等空位」（`member.status`，`status` 为 `waiting_for_seat`）；空出的座位按谁在等分先后：你在等的（对话或交付后的消息、「现在开工」、回答值班的问题、手动继续任务）最先，按时间表来的（排到的目标、值班按时开工）其次，协作者的尝试最后，同一类按先后。等的时候 Run 被取消或删除就不再等；每 10 秒再找一次可以关掉的会话。目标 Run 和值班的会话从「等空位」那一刻起等满 `WAIT_NOTICE_AFTER`（30 分钟）还没拿到座位，写一条 `member.seat_waited`（`to` 为 `user`，带成员、子任务和座位数），一段等待只写一次；拿到座位时再写一条 `data.resolved: true` 的。等待本身只在内存里（`take_seat`），服务重启就结束了，重新打开会话时从新的「等空位」重新计时；重启时没写 `resolved` 的那条由 `run.interrupted` 撤下。用户自己的对话和整理的会话不写。
- **闲置回收**：会话一轮结束后闲着超过 `IDLE_AFTER`（10 分钟），且 Run 里没有别的事需要它时，关掉它的 Agent 进程（`park`）：两次开工之间的值班，以及目标已经完成、没有子任务在跑的目标 Run 的负责人。目标还在做（负责人在等协作者）、这一轮还没结束、人工接管中的会话都不关。对话不按闲置回收（`RunKind::closes_when_idle`），用户停在一个对话上时它的控件一直在。
- **对话池**：同时开着的对话最多 `max_open_chats`（`JANUS_MAX_OPEN_CHATS`，默认 8，范围 1 到 64）。一个对话的会话打开或一轮结束时（`trim_chats`），超出的部分关掉最久没用过的对话（按会话最后一次用过的时刻 `MainSession::idle_since`，在应用里打开对话也算用过），不关刚用过的这个和正在处理一轮的；都忙时暂时超出，下一个闲下来的对话会再检查一次。对话同时也占座位，座位满了照上面的规则关。见[对话](20261120-chats.md#chat_session)。
- **关掉以后**：记一条 `session.parked`（`data.reason` 为 `idle`、`full` 或 `chats`）；对话和值班的会话记为 `interrupted`，和服务重启后一样，界面上显示已关闭，退出 Janus 时不算在进行中；目标 Run 的状态不变。这条事件和状态通知发出时它还在内存里，Agent 进程退出后才离开（目标 Run 还有调度在跑时等调度结束，`forget_once_idle`），离开时全局事件流再发一次 `run`（`Happened::Relisted`），各端重读视图，这时读到的才是关闭后的样子（例如对话的「继续」这之前被拒）。下一条消息、下一次开工，或在应用里打开对话（`open` 操作）照常打开它（`resume_run_by`），能加载原会话就加载，否则带上之前的对话新开；关闭过程中发来的消息等它离开内存后进入新会话（`Registry::parked_gone`：离开内存时被唤醒，不轮询；30 秒还没离开就报错请用户稍后再试，不会交给正在关闭的会话），没送达的消息在重新打开时补上，斜杠命令（如 `/goal`）单独作为一轮，不和别的消息拼在一起。负责人和值班交给用户的提问不受影响。

<a id="attachments"></a>
## 图片附件

用户可以在目标和发给会话的消息里粘贴图片。实现在 `backend/crates/janus-model/src/attachments/`，接口见 [HTTP API](../interfaces/20261206-http_api_runs.md#images)。

- **保存**：图片随请求以 base64 上传，按文件头识别类型（PNG、JPEG、GIF、WebP，声明的类型不作数），每张最多 10 MB，一次最多 10 张；任何一张不合格时整条请求拒绝，不保存任何文件。文件写入 `~/.janus/data/goals/<run>/attachments/`（对话在 `data/chats/<run>/attachments/`），和这个 Run 的 Skill 快照放在一起。
- **点名**：Agent 收到的文字中，每张图片单独占一行 `[Image N] <路径>`。只有图片的消息会带英文查看提示。目标的图片写进负责人说明，并提示负责人把路径写进子任务描述，方便协作者参考。
- **发送**：每次 `session/prompt` 和 `_session/steering` 发出前，`prompt_blocks` 找出文字点名的附件，在 Agent 声明了 `promptCapabilities.image` 时作为 ACP 图片块附在文字后面。只读取 `runs/*/attachments/` 下的文件，所以文字里看起来像附图行的内容不能让 Janus 发出任意文件。官方 Claude 和 Codex 运行组件都声明了这项能力；没有声明的 Agent 只收到路径，由 Agent 自己打开文件。
- **跟随消息流转**：图片行就是消息文字的一部分，所以插话、排队、留言、交还托管和中断后恢复的消息都带着它们，不需要另外处理。
- **事件**：`run.created` 和 `user.message` 的 `data.images` 列出保存的图片（`path`、`mimeType`、`name`、`size`），事件只记录路径，不包含图片数据。

<a id="scheduling"></a>
## 子任务调度

<a id="task_states"></a>
### 子任务状态

| 状态 | 含义 | 终态 |
| --- | --- | --- |
| `pending` | 等待依赖完成，或依赖已完成、等待执行者空闲或并发上限空出 | 否 |
| `running` | 有一次尝试在进行 | 否 |
| `blocked` | 依赖失败，无法开始；所有依赖都不再是失败状态（被重试或接受）后自动回到 `pending`，写 `subtask.unblocked` | 否 |
| `succeeded` | 成功；负责人用 `retry` 让它返工时回到 `pending` | 是 |
| `failed` | 用完尝试次数 | 是 |
| `cancelled` | Run 被取消时正在执行 | 是 |
| `skipped_by_decision` | 被负责人取消（`cancel`）；连带取消的子任务随上游的 `retry` 回到 `pending` | 是 |

这 7 个是调度器写出的状态（`SubtaskStatus`，`backend/crates/janus-model/src/run/status.rs`），合法转移集中在 `SubtaskStatus::can_transition_to`。调度器内部用 `SubtaskPhase` 记录子任务状态，只在某个状态下才有的数据放在这个状态里：`running` 带它当前的尝试，`blocked` 带它在等的失败依赖，`succeeded` 带这次完成的 `subtask.succeeded` 的序号（从定下完成到事件写入之间为空），`skipped_by_decision` 带连带取消它的上游子任务。离开一个状态时这些数据随之消失，不会残留到别的状态。子任务最近一次完成的位置（`last_success_seq`）是历史，返工后仍保留，用来判断下游拿到的是不是旧结果；「现在是否已完成、在哪里完成」只看状态。服务端的视图另外从事件推出几个只用于显示的状态（`SubtaskShown`，`backend/crates/janus-view/src/state.rs`），它们不参与调度：`ready`（`subtask.ready`）、`assigned`（`subtask.assigned`）、`waiting_for_input`（`question.asked` / `input.requested`）、`waiting_for_approval`（`approval.requested`）；每个子任务连同写好的字和色调（`pill`）发给客户端。等着开工、没有什么挡着它的子任务（依赖都已 `succeeded` 的 `pending`，或等下一次尝试的 `ready`）写它在等什么（`Words::subtask_pill_on`）：任务在做、没暂停时，`pending` 的只在等并发上限或执行者空闲，写「排队中」；任务暂停时写「已暂停」；任务中断或失败时写「等你继续」。依赖没完成、或依赖的成果还在挑错的 `pending` 写「等上游」，做它的人离开了队伍的写「等人接手」，结束的任务里照调度器的状态写。改变调度器状态的事件（`subtask.succeeded`、`subtask.failed`、`subtask.blocked`、`subtask.unblocked`、`subtask.skipped_by_decision`、`subtask.reopened`）由 `SubtaskStatus::after` 一处换算，重启恢复和视图都用它，所以回放到任一事件时视图和当时调度器的状态一致，只在这之上叠加显示用的状态。应用只读这 11 个值（`SubtaskStatus`，`frontend/macos/Sources/JanusWire/Status.swift`），Run 的状态是 `RecordStatus`；一个状态下能做什么、Run 是否在做都由服务端给出（视图的 `actions`、`active`），应用不自己判断。

### 启动条件

一个子任务可以启动，需要同时满足：

- 状态为 `pending`。
- 所有依赖（`deps`）都已 `succeeded`；其中负责人要求先挑错的（`critique: true`），那次挑错已经结束（见下文）。
- 执行者当前没有别的子任务在执行。每个成员实例同一时间只做一个子任务，派给同一实例的子任务排队；团队里分身数大于 1 的席位会展开为多个成员实例，可并行执行不同子任务，见[谁来做](20261031-agents_and_employees.md#teams)。
- 当前正在运行的协作者尝试总数低于 `max_concurrent_attempts`（默认 3，见 [ADR：角色并发槽位与全局并发上限](../decisions/20261118-role_slots_and_concurrency_cap.md)）。超出上限时，已就绪的子任务保持 `pending`，等正在运行的尝试结束后自动启动。负责人从 `orchestrate` 的工具说明里知道上限是几个（说明里写的是这台 Janus 的设置），`wait` 超时时的实时进展把等着开始的子任务分成依赖已满足、在排队的，等上游的，和等自动重试的，分别计数。空出的位置先给就绪的挑错（`critique`），其余按上看板的顺序；先后每一轮现算，不存进数据。挑错让问题尽早暴露，也不会把别的子任务一直挡住：一个范围同时只有一轮挑错，前一轮结束才会有下一轮。
- 执行者还在队伍里。离开了的，子任务一直等到负责人另派，见[进行中改队伍](#crew_change)。
- Run 没有暂停、没有取消。

依赖失败（失败、取消、阻塞或被跳过）时，下游子任务变为 `blocked`（`subtask.blocked`）。有多个依赖失败时，处理好一个后子任务仍保持 `blocked`，并再写一条 `subtask.blocked` 指向还没处理的依赖。

负责人用 `orchestrate` 的 `critique: true` 要求先挑错的子任务，完成后不会马上放行下游（`Subtask::ready_for_others`、`Critiques::over`）：Janus 先安排[挑错](#critique)，问题发回它自己去改，直到没有还要改的问题、剩下的负责人都写明了不改，或满了 5 轮。它这时仍是 `succeeded`（返工时回到 `pending`），下游保持 `pending`，不会变成 `blocked`。

尝试结束、负责人 `cancel` / `retry` / `amend`（接受没通过验收核对的结果）都会改子任务状态。尝试结束时，确认这次尝试仍是子任务当前的尝试（`running` 状态带的尝试 id）和写入结果在同一把锁内完成；负责人已经取消或重试了这个子任务时，这次尝试的结果按过期处理（`attempt.late_result`），尝试记录标为 `cancelled`，不会覆盖负责人的决定。

<a id="attempt"></a>
## 一次尝试

每次尝试是一个新的 ACP 子进程和会话（`Runs::attempt`）：

1. 打开会话（或续接原会话），默认调用 `session/new`，有两种续接：
   - 回到断掉的会话（`SessionResume::BrokeOff`）：服务重启时正在执行的尝试，Agent 支持 `loadSession` 时直接 `session/load` 加载被中断的会话，不看上下文占用；上一次尝试失败的，原会话上下文不超过 75% 时加载它（见[重试、返工与失败](#retry)）。加载失败或不支持时新建会话。要回到的会话记在子任务上（`Subtask.reload`），属于断掉的那次尝试：子任务进入终态（成功、失败、取消）被负责人 `retry`，或带着问题发回时一并丢掉，所以负责人重新派这个子任务时，按它选的 `session` 开会话，说明也照样送到。
   - 续接已经结束的会话：子任务声明了 `continues`（只在首次尝试，加载前置子任务的会话）；负责人 `retry` 选了 `session: "continue"`（加载这个子任务自己上一次的会话）；挑错留下的问题发回它（加载它自己上一次的会话）。目标会话最新上下文占用严格大于 75%（`CONTINUE_CONTEXT_LIMIT`）、Agent 不支持 `loadSession`、加载失败，或要接着的子任务从来没开过会话（例如开始前就被取消）时新建会话，否则 `session/load` 复用原会话；新建还是复用、新建的原因都记在 `attempt.started` 的 `data.continuation`（原因是 `Fallback`，见 [ADR：热会话续接](../decisions/20261118-session_continuation.md)）。负责人的 `retry` 选了 `continue` 而原会话已超过 75% 时，`retry` 当场拒绝，不会走到这里，见[重试、返工与失败](#retry)；`continues` 指向的会话在提交编排时已超过 75% 的，`orchestrate` 也当场拒绝，只有提交时还没开过会话、开始时才超过的走到这里。其余原因新建会话时，看板上这次尝试的「开始」写明没能回到原会话和原因，负责人需要时用 `reply` 补上下文。这次尝试为什么开始（负责人的重试，或挑错留下的问题）记在 `data.reopen`。

   接入数字员工配置的 MCP 服务器；Agent 声明支持 HTTP MCP 时，还接入共享看板。
2. 按数字员工设置模型、推理强度和权限模式等会话控制项，见 [ACP 集成](../interfaces/20261031-acp_integration.md#session_setup)。
3. 发送子任务提示（`subtask_prompt`）。回到这个子任务自己的会话时（`retry` 的 `continue`，或发回问题），会话里已经有子任务描述，只发新的内容（`continued_prompt`）：要改的问题原文、负责人的说明、改过的描述、上次失败的原因和验收标准，见[重试、返工与失败](#retry)。其他情况发完整的子任务提示：总目标、项目的共享资料（有时，与子任务描述冲突时以子任务描述为准）、子任务描述、验收标准、工作目录、上游结果（含一句话摘要、专门给下游的 `handoff` 交接说明、前 5 条上游风险、负责人的修订、改过的文件及后续被他人或负责人修改的提醒）、同时进行的子任务和上次失败原因。挑错的子任务用另一份提示，见[挑错的人看到什么](#critique_sees)。怎样提问和交结果的约定，以及数字员工的指令和 Provider 的自定义提示词，都在会话的[系统层](../interfaces/20261031-acp_integration.md#standing_instructions)中，见[协作者的约定](20261031-goal_mode.md#collaborator_rules)；只有没有系统层入口的 Agent 才附在子任务提示末尾。
4. 收集流式输出、工具调用、审批请求和表单请求。这一轮进行时每 20 秒、结束时（包括出错、超时、Agent 进程退出和被取消）再一次，从 Agent 自己的会话记录读这个会话到目前为止的 token，记为 `session.usage`，崩溃的一轮也照样计入，见[会话记录](../interfaces/20261213-usage.md#usage_records)。
5. 这一轮结束时，取协作者这一轮用工具交上来的东西（`hand_in`）：结果（`janus.submit`）、给负责人的问题（`janus.ask`），或者什么也没交。Janus 不从回复正文里读结果。

<a id="structured_result"></a>
### 交结果和提问

协作者用看板的两个工具把子任务交回来，见 [ADR：协作者用工具交结果和提问](../decisions/20261125-hand_in_with_tools.md)：

- **`janus.submit`**：交结果，参数的结构由工具的 `inputSchema` 约束：

  ```json
  {
    "summary": "一句话结果",
    "checks": [{ "passed": true, "method": "test", "evidence": "怎么验证的、看到了什么" }],
    "handoff": "给下游子任务的接口约定、关键决策与注意事项",
    "evidence": ["其他可核对的证据"],
    "risks": ["已知风险"]
  }
  ```

  - `handoff` 可选（最长 1200 个字符，超过时不收下），供上游执行者写给下游的接口签名、边界约定和注意事项，与给负责人扫读的一句话 `summary` 分离。
  - `checks` 按验收标准的顺序逐条给出，验证方式由 Agent 自己决定；每项对应哪条标准按位置定，收下时 Janus 把标准原文写进它的 `criterion`，Agent 不复述。`evidence` 是不属于某条标准的其他证据，不填就是没有，Janus 不拿最终回复的文件名替它补。`method` 可选，说明这条依据的类型：`test`、`command`、`inspection`、`reasoning`、`unverified`，含义见[证据方法](../interfaces/20261031-events.md#evidence_methods)；省略时按「未说明」处理，不当作 `reasoning`，也不因此判失败。证据方法由 `backend/crates/janus-model/src/run/evidence.rs` 解析和汇总，工具参数和事件里记录的结果用同一个读取函数（`result_from_json`）。
  - **当场核对格式**：`summary` 为空、漏了某条标准、某条没有证据、`method` 不是允许值、`handoff` 超长时，工具不收下，返回全部问题（`evidence::gaps_for`），Agent 在同一轮里改好再交。
  - **没达到的标准多给一次机会**：收下的结果里有标准写了 `passed: false` 时，第一次交会提醒它可以修好后再交一次，做不到就结束这一轮；同一次尝试里再交就照收。
  - 收下后，这一轮结束时这份结果才算交上；同一轮里再交会替换上一份。
  - **收下后这一轮出错也照样交上**：收下之后这一轮没能正常结束（模型 API 拒了收尾的请求，如 HTTP 429，网络断开，Agent 进程退出），这份结果照样算交上，照常核对，这次尝试不算失败、不重试。收下时格式已经核对过，剩下的只是收尾的那几句话。只限这一轮里收下、收下时没让它再交一次的结果：写了标准没达到、被提醒可以修好再交的，和这一轮开始之前（比如排队的消息开始新一轮之前）收下的，Agent 出错时可能还在改，按出错处理。会话里记一条 `actor` 为 `janus`、`severity` 为 `warning` 的 `session.notice`，写明出了什么错。没有收下过结果的一轮出错，照[重试、返工与失败](#retry)处理；Run 被取消时不交（`Cancelled`）。
  - **Janus 自己记账失败不改变结局**：结果交上之后，Janus 保存这次尝试的 diff（`record_changes`）出错（例如磁盘写满）时只记日志，这次尝试照常按交上的结果结束，不算失败、不占重试次数；事件仍是记录。
- **`janus.ask`**：向负责人提问，参数是 `text`、`options`、`recommend`。问题在这一轮结束时转给负责人（`question.asked`），回答作为下一轮提示发回同一个会话。可以附上拆分提议 `split`，提议当场送到负责人那里，见 [`ask`](../interfaces/20261031-board_mcp.md#ask)。同一次尝试最多普通提问 4 次，多了子任务失败，交给负责人（`reason: "no_result"`，不再自动重试；伴有拆分提议的暂停不计入这 4 次，总暂停硬上限为 8 次）。提问由谁回答见[提问的流转](20261031-goal_mode.md#question_routing)。
- **什么也没交**：这一轮结束时既没交结果也没提问，提醒一次（`session.prompt`，`channel: "fix"`，「还没有交结果」）；下一轮仍然没交，子任务失败（`subtask.failed`，`reason: "no_result"`），交给负责人。会话本身没坏，再开一次尝试也是回到这个会话、请它接着做，多半同样结束，所以不自动重试（`NoResult`）。
- 用户在会话中直接以当前结果结束时，有交上来的结果就用它，照常核对（`Ending::by_person`）。没有交结果时不读回复正文，也不逐条核对验收标准：记一份只写明「你在会话中直接结束了这个子任务，Agent 没有交结果」的结果，以这一条原因作为没通过验收核对交给负责人（`subtask.failed`，`reason` 为 `verification`），由负责人用 `amend`（带 `accept: true`）接受或 `retry` 返工，不自动重试。

工具属于协作者：负责人调用会得到「没有这个工具」。看板服务器按 URL 里的席位（`SessionKey`）分辨负责人和子任务，见[看板 MCP 工具](../interfaces/20261031-board_mcp.md#transport)。

<a id="verification"></a>
## 核对结果

这一轮交上的结果，Janus 在结束时再核对一次（`evidence::gaps_for`）。Janus 不运行任何验证命令，检查由协作者按验收标准自己完成，见[验收标准](../interfaces/20261031-board_mcp.md#acceptance_criteria)；成果到底对不对由[挑错](#critique)判断，不在这里判断。

- `summary` 不能为空。
- 每条验收标准都有对应的 check（按顺序），check 有证据，且没有 `passed: false`。
- `reasoning`、`unverified` 和没有 `method` 只记提醒，不阻断：提醒随结果记录在 `subtask.succeeded` 的 `data.acceptance` 中，看板的完成消息、`board` 的子任务详情和交付都显示。

格式问题在 `janus.submit` 时已经当场退回，所以这里没通过的只会是自认没达到的标准，而交的时候已经提醒过一次可以修好再交。没通过时子任务失败（`subtask.failed`，`reason: "verification"`；没达到的几条记在 `attempt.failed` 和 `subtask.failed` 的 `data.failures`），不再另开一轮修复，也不自动开新会话重试，由负责人决定接受结果（`amend`）、修改后重试（可以选回到这个会话）还是取消，见[看板 MCP 工具](../interfaces/20261031-board_mcp.md#amend_tool)。

<a id="retry"></a>
## 重试、返工与失败

- 每个子任务最多尝试 2 次（`MAX_ATTEMPTS`）。尝试中断（Agent 进程退出、服务商报错、连接中断、自行取消等，不含验证没通过和没交结果）后还有剩余次数时，失败当场记下（`attempt.failed`、`subtask.retry_scheduled`），子任务立即回到 `pending`，看板和负责人马上就能看到；下一次尝试要等 30 秒（`RETRY_AFTER`，即 `Config.retry_after`）才开始，让启动失败、连接中断、服务商短暂故障这类原因过去。这个时刻只在内存里（子任务的 `retry_at`），调度循环跳过还没到时刻的子任务，并按它缩短下一次唤醒；等待中的子任务仍算还有活，Run 不会提前交付，这个成员的其他子任务可以先开始。下一次尝试回到这个子任务最近打开的会话（`Reload`，`BrokeOff::Failure` 带失败原因，和子任务回到 `pending` 在同一把锁里记下）：`session/load` 后只告诉它上一次因为什么中断、之前做过和读过的都还在、从中断的地方继续，不重发子任务说明。用户接管或打断着这个会话、还没交还时（`held_when_stopped`，和重启时的判断相同），回到原会话后仍由用户接管：不发继续的提示，记一条 `actor` 为 `janus` 的 `session.taken_over`（「m1 的会话断开前你接管着它」），等用户发消息或交还；等待重试期间留给它的消息也等着，交还时一起发出。原会话上下文已超过 75%、Agent 不支持加载、加载失败，或这个子任务从来没打开过会话时，新开会话，发完整的子任务提示并带上上次失败的原因（这时不再由用户接管，新会话里还没有子任务）。等待期间子任务是 `pending`，负责人的 `cancel` 照常生效，用户停止 Run 时调度循环直接退出。服务在等待期间重启时，恢复看到最后一条是 `next` 为 `retry` 的 `attempt.failed`、之后还没有新的尝试开始，就重建 `BrokeOff::Failure` 的 `Reload`，继续后仍回到原会话（重启本身就是间隔，不再等）。见 [ADR：断掉的会话回到原处继续](../decisions/20261125-resume_after_failure.md)。
- **额度用完不算失败**：错误认得出是 Agent 的额度用完时不重试，也不计入尝试次数，这个 Agent 的成员停下等用户，见[额度用完](#quota)。
- **重开一次仍没有进展就暂停**：自动重试的那次尝试（上一次尝试中断后 Janus 自己开的；负责人的 `retry`、服务重启后的继续都不算）里 Agent 没有任何进展（`EventKind::is_agent_progress`：没说话、没思考、没写计划、没调用工具、没交结果）就又断了，问题不会自己消失（凭据失效、网关坏了、持续限流，或文字认不出来的额度用完）。这时子任务不判失败，这次尝试也不计入次数（`retry_base` 加一），子任务留在 `pending`、带着回原会话的 `Reload`（`attempt.failed` 的 `next` 为 `paused`），Janus 暂停 Run（`run.paused`，`actor` 为 `janus`，`to` 为 `user`）。暂停和它的事件在同一把锁里改和写（用户的暂停、继续也一样），事件的先后和内存一致。Run 已经被 Janus 暂停时，又一个会话这样断掉不再写 `run.paused`，只留它的 `attempt.failed`（或 `lead.failed`）；任务页和收件箱的同一条 `run_paused` 列出每个断掉的会话和各自的原因（`board::JanusPause`），用户点一次「继续」它们都回到原会话。判断从事件日志读（`retried_without_progress`），不看错误文本或状态码；一轮出错结束时，Agent 已经发来的更新、还没显示的话和思考、还开着的工具调用先记下再结束（`stream_turn`），说了话、想了一阵、写了计划或调用了工具再断掉的那次不会被当成没有进展；错误文本只用来写给人看的说明（`problem::agent::failed`，例如「登录过期了」），分类不出时写原始错误。正在执行的其他尝试照常跑完。用户处理好后点「继续」（`resume`），子任务回到原会话；它再次没有进展就断掉，Run 再暂停一次。负责人重开后没有进展又断掉时也一样，见[目标模式：失败处理](20261031-goal_mode.md#failures_in_goal_mode)。等待中服务重启时，Run 中断（`data.after` 为 `janus_paused`，`data.causes` 是每个断掉的会话），任务页仍显示 Janus 暂停的原因，收件箱的「已中断」也写明原因，用户处理好后从中断处继续；恢复把 `next` 为 `paused` 的尝试重建为不计次数（`retry_base`）、回原会话。只用在团队的任务上，不做退避，也不自动到点继续。见 [ADR：重开一次仍没有进展就暂停任务](../decisions/20261217-pause_when_retry_makes_no_progress.md)。
- 用完次数或验证没通过后子任务变为 `failed`（`subtask.failed`），Run 不停下，由负责人在看板上读到后用 `retry`、`amend`（接受没通过验收核对的结果）、`cancel` 处理。负责人已经派出了子任务，不自己接手（见[负责人的职责](20261031-goal_mode.md#lead_role)）。被它阻塞的子任务不需要重新编排。
- 只有负责人能让结束的子任务再做一次（看板的 [`retry`](../interfaces/20261031-board_mcp.md#retry_tool)）：失败、已取消、被负责人取消的子任务，以及已完成但需要返工的子任务。重试重新给满尝试次数（`subtask.reopened`，`reason: "lead.retry"`），依赖它的 `blocked` 子任务在它成功后自动恢复。用户想重做某个子任务时，给负责人发消息。
- **换人做**：`retry` 带 `member` 把子任务交给另一个协作者（`reason: "lead.reassign"`），没开始的也可以换。正在执行的要先取消；换了人只能新开会话，提示写明这是从别人手里接过来的，工作目录里可能已有改动。做它的人离开了队伍时必须带 `member`。
- **会话由负责人每次选择**：`session` 必填，`continue` 回到这个子任务自己上一次的会话，`new` 新开会话（`SessionChoice`）。不设默认值，让负责人每次判断原来的上下文还有没有用。原会话上下文已超过 75% 时，`continue` 当场返回错误，说明占用多少、新会话不记得之前做过什么，让负责人改用 `new` 并在 `note` 里写清这一轮要知道的：做到哪一步、改过哪些文件、还差什么。这样负责人不会误以为执行者还记得之前的工作。一个协作者可以同时有多个会话，每个子任务一个；返工回到的是被返工子任务自己的会话。
- **返工**：挑错发现的问题由 Janus 发回原来的执行者，不用负责人转交，见[问题发回给谁](#critique_rounds)。负责人自己看出问题时也能让已完成的子任务返工：用 `retry`，在 `note` 里写清要改什么，不新建子任务。挑错的子任务（`C1`、`C2`……）由 Janus 安排，负责人不能对它 `retry`、`cancel`、`amend` 或 `reply`。
- **用了旧结果的下游**：依赖被返工子任务的其他子任务不会被重做或停下。还没开始的自动等返工完成；正在执行的收到一条 Janus 的通知（「[Janus] 上游子任务 … 正在返工」），说明上游在返工、文件可能会变（编排时 `owns` 按上下游先后执行校验，返工让两者可能同时改同一批文件）；已经完成的列给负责人。是否让它们返工或取消，由负责人决定，和 `amend` 修订结论时的处理相同。
- 重开的原因、会话选择和要改的问题是子任务上的 `Reopen`（`Retry`、`Given` 或 `Issues`），在下一次尝试的会话打开、写下 `attempt.started` 时取走（`reopen_taken`）。会话没开起来就失败的尝试（启动 Agent、`session/new` 出错，凭据过期、断网）不取走它，也不挂回原会话的 `Reload`：自动重试仍按负责人的选择开会话，带上 `note` 和要改的问题，不回到返工前的旧会话。服务重启时从最后一条 `subtask.reopened` 重建，之后已经有尝试开始的不再重建；重建出 `Reopen` 的子任务同样不挂 `Reload`。设计取舍见 [ADR：返工由负责人用 `retry` 发回原任务](../decisions/20261119-rework_in_original_session.md) 和取代它一部分的 [ADR：交付前有人挑错](../decisions/20261222-critique_until_sound.md)。
- 被打断而没有任何输出的一轮不保存回复输出。
- 尝试结束后，它名下未处理的提问、审批和表单被撤回（`decision.withdrawn`）。过期尝试返回的结果被忽略（`attempt.late_result`）。

<a id="quota"></a>
### 额度用完

`problem::agent::out_of_quota` 从错误文字认出一个 Agent 的额度用完了（说明是额度、余额或用量上限；只说「太多请求」的限流不算）。认不出的照[重试](#retry)的规则处理。回复正文里提到额度的不算失败。

发现额度用完时，Janus 给这个 Agent 记下时刻（`Agent.outOfQuotaAt`），并在这条记录里停下用它的成员（`Sessions::stop_for_quota`）：

- 记一条 `quota.ran_out`（`to` 为 `user`），带请求的 `key`、是哪个 Agent、停了谁和原来的错误。一条记录里同一个 Agent 同时只有一条，几个会话先后碰到也只问一次。
- **目标 Run**：这个 Agent 的成员不再开始新的子任务，断掉的子任务回到 `pending`（`attempt.failed` 的 `next` 为 `quota`，不计入次数），排好的子任务显示「等额度」。其他成员照常做。负责人在看板上读到这个人暂时停下，不用重派。
- **负责人也在其中**：没有负责人就没人派活和验收，整个任务停下：正在做的尝试做完，不再开始新的，也不占派发队列的名额（`Run::lead_out_of_quota`）。
- **对话**：会话结束（状态为 `failed`），等用户说怎样接着做。
- **值班和整理**：没有人在等，不问用户。这个 Agent 没有备用时，照「值班没能开工」「没整理完」处理，原因就是这个错误。

用户在待处理里回答（操作 `quota`），或这个 Agent 有备用时由 Janus 直接处理（`Sessions::settle_quota`），记一条 `quota.settled`：

- **换一个 Agent**（`to`）：停下的成员从现在起用它。只改这条记录的快照，数字员工的设置不变。可以换成谁由 `janus_agents::quota::choices` 给出：通过了配置检查、自己没有用完额度的，负责人在其中时还要能担任负责人；同类的另一个账号排在最前。同类时模型、强度和控制项不变，那个账号没有这个模型时用它的默认模型；不同类时这几项都用新 Agent 的默认值。
- **还用它**（没有 `to`）：清掉 `outOfQuotaAt`，从停下的地方接着做。
- **以后都这样换**（`always`）：把 `to` 记成这个 Agent 的备用（`Agent.standIn`）。以后它的额度用完时，备用能接手就直接换，`quota.settled` 的 `automatic` 为真；备用接不了手（没通过检查、自己也用完了、不能担任负责人）时照旧问用户。

`outOfQuotaAt` 只说明上次用到时用完了，不拦着新的任务和对话用这个 Agent：可能已经恢复了。在它之后开始的一轮得到了回复、在它之后开始的配置检查通过了，或用户在设置里点「已经好了」（`POST /api/agents/{id}/quota/clear`），就清掉。那一轮就在停着的记录里时，记录里等着的请求也随之了结；在设置里清掉不影响各条记录里等着的请求。Janus 不显示什么时候恢复，因为各家 Agent 给的时间不可靠。

等着的请求从事件日志读回（`quota::open`），服务重启后还在：任务自动继续，没停的成员接着做，停下的继续等。交付、验收、停止和失败使它不再等。

开始之前，`Library::out_of_quota` 按这次由谁来做列出上次用完了额度的 Agent 和建议换成谁，开始页默认就换（[`/api/start/draft`](../interfaces/20261206-http_api_runs.md#start_draft) 的 `swap`），用户可以改回原来的。团队的选择记在排队的快照里（`snapshot.swap`），开始时 `Sessions::swap_agents` 在成员进入快照之前换掉；排队期间换成的 Agent 也接不了手了，就用回各人自己的，还没恢复时照上面的规则问用户。对话在做成员快照时就换掉（`employee_on`）；和 Agent 本身的对话换成和另一个 Agent 的对话。

决定见 [ADR：项目](../decisions/20261222-projects.md) 第 12 条。

<a id="quota_session"></a>
#### 换了 Agent 以后的会话

换到同类的另一个账号时，尽量接着原来的会话（`Sessions::bring_session`）：把这个会话的记录文件从原来那个 Agent 的配置目录复制到新 Agent 的配置目录（`agent_records::carry`），再用 `session/load` 打开。

- 只在 Janus home 的 `data/agents/<id>/config` 之间复制，只复制这个会话自己的 `.jsonl` 记录和它的子 Agent 的记录。凭据、设置、别的会话都不复制，链接不跟随。
- 只有试过能接上的类型才复制（`Records.carries`：Codex 和 Claude Code）。别的类型、没有记录文件、加载失败的，新开会话。
- 新会话带上接着做需要的：子任务的完整说明、上一次做到哪里和工作目录里已有的改动；负责人的是目标和看板的状况；对话的是最近的消息；值班和整理的是这一次的提示原文。
- 打开以后记一条 `session.moved`，写明是接着原来的会话（`carried` 为真），还是新开的。
- Codex 刚关掉的会话几秒内再加载会报 `thread_active_writer`，Janus 在 15 秒内重试，超过才算加载失败。

<a id="timeouts"></a>
### 时间限制

工作本身没有时间和费用上限：一轮提示、一次尝试、一个 Run 做多久都可以，用量和费用只观测、不触发暂停。卡住的会话由[停滞检测](#watchdog)报告给负责人（负责人自己卡住时报告给用户），由负责人或用户决定继续等、打断还是取消。下面几项只限制进程和控制请求有没有挂死：

| 限制 | 值 |
| --- | --- |
| Agent 启动和打开会话 | 10 分钟 |
| 单个 ACP 控制请求（打开会话、切换模式等；`session/prompt` 不限时） | 30 分钟 |
| 发送打断等控制指令 | 15 秒 |

<a id="watchdog"></a>
### 停滞检测

时间限制只在超时后才生效。为了更早发现卡住的协作者，调度循环每次唤醒（最多间隔 2 秒）都检查正在进行的尝试，发现以下两种情况时写入 `subtask.stalled` 事件：

| 情况 | 判断 | `data.reason` |
| --- | --- | --- |
| 没有动静 | 尝试的会话 10 分钟（`STALL_AFTER`，即 `Config.stall_after`）没有发出任何更新：文本、思考、工具调用和工具进度都算 | `idle` |
| 原地打转 | 连续 5 次（`LOOP_REPEAT`）完成同一个调用（`period: 1`，连续次数不受滑窗限制），或在最近 12 次工具调用的滑窗内连续 4 轮重复 2 步交替序列（`ABABABAB`，`period: 2`）、连续 3 轮重复 3 步循环序列（`ABCABCABC`，`period: 3`）。「同一个调用」指工具类型、标题、完整参数（`rawInput`）和调用结果（`rawOutput`、`content` 中的输出和 diff、完成状态）都相同（`call_fingerprint`）。比较输出时，耗时（`0.23s`）和时刻（`12:34:56`）不算区别；冒号后面的数字是文件位置（`parser.rs:42:15`），保留原样，所以修的是不同位置的编译错误时不算原地打转 | `loop` |

规则：

- 等人的时间不算：尝试在等提问的回答、审批或表单（`Run::held` 返回的守卫存在期间），或会话被用户接管或打断（`Run::set_human`）时，计时从头开始。负责人等看板的时间也不算：在 `wait` 里，或照 `wait` 的说明在 Agent 自带的机制里等、之后没再做别的（`Watch::told_to_wait`）时，或 Claude Code 负责人的 Monitor 还在盯事件文件、它又没有调用在执行（`Watch::monitor_until_ms`、`Watch::in_call`）时：Monitor 挂着时负责人在干活，一个调用卡住照常报告。Codex 的 `sleep` 不上报，被叫去睡之后它真的卡住，Janus 分不出来，要等它再调用别的工具或收到推送才重新计时。这些状态由尝试自己在内存中标记，停滞检测不读事件日志。
- 同一段没有动静的时间只报告一次。会话再发出任何更新后重新计时，并写入一条 `data.resolved` 为 `true` 的 `subtask.stalled`，应用据此撤下「可能卡住了」，负责人不会读到它。同一个调用每连续满 5 次报告一次（5、10、15……），换了调用后重新计数。
- 负责人会话按同样的规则检查（看门狗按会话记录，负责人的会话是 `SessionKey::Lead`），结果写 `lead.stalled`，`to` 为 `user`：负责人之上没有别人会发现它卡住。负责人每一轮开始时进入检查、结束时移出（`watch_lead_turn`、`lead_off_turn`），交付后的各轮也一样；没有调度循环在跑时，这一轮自己每 2 秒检查一次。空闲等用户消息时不检查。应用在「待处理」和收件箱中只写事实：「负责人 10 分钟没有动静」，原地打转时写「负责人在重复同样的调用」和调用、次数（`Words::pending_fact`），再有动静时撤下；管家也把它写进对话（`lead.stalled` 中 `resolved` 的那条不写），见[管家：项目和团队](20261206-steward_projects.md#teams)。负责人调用 Janus 自己的工具（看板工具，和资源库路由里只列工具的 `find_tools`）不计入原地打转，反复 `wait` 是正常的；对话、值班和整理的会话也一样。是不是 Janus 自己的工具按调用的 MCP 服务器和工具判断（`calls::janus_own`），不看标题：标题里只是提到 janus 的命令照常检查，经路由调用的资源库工具也照常检查。
- 只有操作和结果都没变才算重复：同一个文件连续编辑但每次改的内容不同，或「编辑 → 跑测试」交替而测试输出在变，都是在推进，不报告。比较结果前去掉其中每次运行都会变的耗时（数字加时间单位，如 `0.23s`、`120 ms`）和时刻（如 `12:34:56`），反复跑同一个失败的测试仍算重复；失败数量之类的其他数字照常比较。参数按原样比较。结果里还有别的每次都变的内容（例如进程号、临时路径）时，这样的循环不会被认出：协作者一直在调用工具，「没有动静」的检测也不会触发；工作没有时间上限，这时由负责人或用户看到后打断或取消。内存中只保存每次调用的哈希，不保存参数和输出。
- 停滞检测只报告，不打断、不重试也不取消。负责人在 `wait` 中读到 `[停滞]`，自己判断继续等、`reply`、`retry` 还是 `cancel`，见[目标模式与共享看板](20261031-goal_mode.md#failures_in_goal_mode)。
- 计时状态只在内存中（`Hub::watch`），重启后从头开始；`subtask.stalled` 不影响恢复。
- 会话标题旁的「没有新输出」不是停滞检测：它由视图从会话最新一个事件的时刻推出（`Quiet`，`QUIET_AFTER_MS`，20 秒），只告诉看着会话的人 Agent 仍在想或在写，不写事件，也不告诉负责人；等人时同样不算，见[会话中的消息](../architecture/20261213-macos_session_card.md#session_messages)。两者的阈值和用途不同，不合用一个判断：停滞检测按内存里的计时，要在 10 分钟后报告一次，视图只能从事件推出，没有事件就不重算。
- 另有两种等待告诉用户（`to` 为 `user`），等的时长都是 `WAIT_NOTICE_AFTER`（30 分钟，`Config.wait_notice_after`，测试可用 `JANUS_WAIT_NOTICE_AFTER_MS` 缩短）：目标 Run 在[派发队列](#dispatch_queue)里排队太久（`run.queue_waited`），目标 Run 和值班的会话[等空位](#agent_seats)太久（`member.seat_waited`）。用户自己开的对话和整理的会话等空位不告诉（`Holder::tells_waits`）。两种都只告诉一次，进收件箱，文案只写事实（「排队 40 分钟还没开始」「负责人等 Agent 空位 30 分钟」）。

<a id="critique"></a>
## 挑错

团队交付之前，由没做过这份成果的人找出它哪里不对，做的人改，再换一个新会话来找，直到没有还要改的问题（`backend/crates/janus-runs/src/orchestrator/critique.rs`、`attempts/critique.rs`）。取舍见 [ADR：交付前有人挑错，改到挑不出新问题](../decisions/20261222-critique_until_sound.md)。

- **什么时候挑**：负责人结束了一轮、留下了要交付的报告，也没有子任务在做时（`deliver_once_sound`），成果从上次交付（第一次是任务开始）以来变了，就先挑错。成果是工作目录里的文件和发布过的 Artifact，用一个指纹比较（`janus_base::files::print` 加最后一次 `artifact.published`）：Git 仓库里是 Git 会提交的那些文件，忽略的文件不算；不在 Git 里的目录看路径、大小和修改时间，跳过依赖和缓存目录。
- **不挑的时候**：成果没变的一轮（回答问题、只是推送）；用户接管了负责人的这一轮，或停下它、按现在的样子交付；负责人的会话已经不在。后两种改过成果的，交付里写明「这次交付没有人挑错」。对话不挑错。
- **一轮挑错是一个子任务**：Janus 把它放上看板（`critique.opened`，`SubtaskDef.critique` 带第几轮和范围），id 是 `C1`、`C2`……，由前面几节说的调度、尝试、额度、暂停和恢复照常承担。它没有验收标准，不计入交付的验收记录。
- **两种范围**（`Scope`）：整个任务的成果，和负责人用 `orchestrate` 的 `critique: true` 指定的一个子任务的成果。后者在那个子任务完成后就开始，不等交付，它的下游等它结束，见[启动条件](#scheduling)。两种分开数轮数。
- **每一轮都是新会话，只检查不改**：注入的只有挑错的协作说明（`critic_rules`）和一个工具 [`report_issues`](../interfaces/20261031-board_mcp.md#critic_tools)，没有看板。挑错的人改了文件时，Janus 记一条问题，写出变了的文件。范围是整个任务时比较挑错前后的文件；是一个子任务时别的子任务可能同时在改，只看这个会话自己改过哪些。

<a id="critique_sees"></a>
### 挑错的人看到什么

提示由 `critique_prompt` 写，只给要求、成果和记录：

| 给 | 不给 |
| --- | --- |
| 目标，和用户在这个任务里后来说过的每句话、对提问的回答（撤回的不算） | 执行者交的摘要、交接说明、证据和风险 |
| 项目的共享资料 | 负责人的计划、总结和交付报告 |
| 各子任务的标题、状态、验收标准和改过的文件 | 看板和看板工具 |
| 工作目录、改动的 diff、负责人自己改过的文件、Artifact 的页面 | 负责人写明某条不改的理由：只说「这一条没有改」 |
| 之前每一轮的问题，没解决的要逐条回答 | |
| Janus 记下的最近 20 条命令和输出，写明是运行记录、不是结论 | |

不给做的人和负责人的说法，是免得它们替挑错的人先下了结论；不给不改的理由也是这个原因，理由给用户看。给命令和输出，是免得很重的检查在成果没变时又跑一遍。范围是一个子任务时，只给那个子任务的。

<a id="critic_choice"></a>
### 选谁来挑错

`pick_critic` 只从这个任务的队伍里选，不用队伍以外的 Agent。按下面的顺序比较，前面的先定：

1. 额度没有用完的。
2. 这次交付里没有做失败过一轮挑错的。
3. 这一轮没做过成果的。做过指有过尝试（挑错的不算）；负责人自己改过文件、发布过 Artifact，或这一轮没有派过子任务时，算做过。
4. 和做的人不同种 Agent 的。
5. 不是负责人的席位。
6. 手上没有活的，再是这次交付里挑错次数少的。

所以队伍里只有一种 Agent、只有负责人空着，甚至人人都做过时也选得出人，仍然开新会话。负责人的席位来挑错时用的是另一个会话，不带负责人的指令、数字员工的指令和看板工具。选中的和做的人是同一种 Agent 时，`critique.opened` 和 `run.delivered` 记 `sameKind`，交付里写明。

<a id="critique_rounds"></a>
### 一轮之后做什么

`Critiques::next`（`backend/crates/janus-model/src/run/critique.rs`）由事件和成果现在的指纹算出下一步，调度循环照着做。状态都从事件推出，不另存，所以重启后接着走：

| 情况 | 下一步 |
| --- | --- |
| 没有还要改的问题，成果和这一轮看的一样 | 结束 |
| 没有还要改的问题，但成果又变了 | 再挑一轮 |
| 有还要改的问题 | 发回去改（`issue.sent_back`），改完再挑一轮 |
| 连续两轮，要改的问题都没有比前一轮少 | 交给负责人决定换做法还是问用户（`critique.stalled`）；它这一轮结束时成果变了就再挑，没变就结束 |
| 这次交付已经挑了 5 轮（`MAX_ROUNDS`） | 结束，没解决的列给用户 |
| 用户在挑错的会话里点「完成」 | 结束，没解决的列给用户 |
| 挑错的人没有交（提醒过一次仍没交，或会话断了、重试后还是断） | 换人再来一轮；连续两轮都这样就结束，交付写明没有挑成 |

- **发回给谁**（`send_back`）：写明是哪个子任务的问题，由 Janus 让那个子任务带着问题原文返工（`subtask.reopened`，`reason: "issues"`），回到它自己的会话；上下文超过 75% 或打不开时开新会话。说不清是谁的、负责人自己做的、执行者已经离开队伍的，和发回去会与另一个正在做的子任务改到同一处的，交给负责人。都写上看板告诉负责人。
- **重写结论**：挑错结束时，成果在负责人写完报告之后又变过，Janus 就请它重写一次再交付（`critique.settled`）。提示只给事实：改了哪些文件、还有哪些问题没解决。只有负责人自己去改的那几轮，它的回复本来就在改动之后，不再问一次。重写时又改了成果，就再挑一轮，仍受 5 轮限制；已经满 5 轮时照常交付，写明最后一次改动之后没有再挑错。
- **一个子任务的挑错**不请负责人写结论。满 5 轮就放行下游，问题留在清单里。

轮数按一次交付计，交付之后从头数。

<a id="issues"></a>
### 问题

一条问题（`Issue`，`backend/crates/janus-model/src/run/issues.rs`）写明哪里不对（`what`）、怎样复现或依据是什么（`basis`）、谁发现的，知道时写是哪个子任务的。没有依据的不收。挑错的人、负责人（[`issues`](../interfaces/20261031-board_mcp.md#lead_tools) 的 `raise`）和 Janus（挑错期间文件变了）记下的进同一份清单，编号 `I1`、`I2`……。清单从 `issue.*` 事件推出，不另存。

| 状态 | 怎样进入 | 发回去改 | 算进「有没有减少」 | 挡住合并 |
| --- | --- | --- | --- | --- |
| 没解决 | `issue.raised` | 是 | 是 | 是 |
| 没解决，负责人写明不改 | `issue.declined`，带理由 | 否 | 否 | 是 |
| 已解决 | `issue.resolved`：后一轮挑错的人确认它不成立了 | | | 否 |

- **只能被解决，不能被删**：负责人和做的人都没有把它去掉、改写或标成已解决的办法。负责人能做的只有写明不改；之后挑错的人确认它不成立时，照样算已解决。
- **给用户看的是原话**：交付、子任务页和挑错的那一页写问题的原文、依据、谁发现的；负责人写明不改的带上理由。
- **Janus 自己记下的事实不进清单**：子任务失败、没有执行、没有人做，看板上本来就有，重试成功就没有了，不用挑错的人确认。负责人写明理由取消的子任务，连同理由列给用户，不挡合并。
- **挡住合并**：还有没解决的问题时，worktree 里的结果先不合并，等用户验收，见[工作目录](20261206-run_workdir.md#workdir_merge)。用户验收过的问题标为「你接受了」，不再挡后面的交付。

<a id="delivery_conditions"></a>
## 交付条件

调度循环每次唤醒都重新判断结果。「没有可执行子任务」指没有子任务在执行，也没有执行者还在队伍里、依赖已全部成功的 `pending` 子任务。因暂停或并发上限而没有启动的子任务仍算可执行：负责人在暂停期间结束时，Run 等用户继续，不会丢下这些子任务直接交付。

| 条件 | 结果 |
| --- | --- |
| 没有可执行子任务，且负责人会话异常结束 | Run 失败（`run.failed`），可以从中断处继续 |
| 没有可执行子任务，且负责人结束了一轮、留下了要交付的报告（`LeadPhase::Ready`） | 交付（`run.delivered`），摘要取这一轮负责人最后一条回复；worktree 中的 Run 同时合并回源分支，上次合并之后还有失败、没执行的子任务，或还有没解决的问题时先不合并、等用户验收，见[工作目录](20261206-run_workdir.md#workdir_merge)。交付后进入 `LeadPhase::Delivered` |
| 同上，但从上次交付以来成果变了 | 先[挑错](#critique)，结束后才交付 |
| 同上，但这一轮（worktree 中的 Run 是上次合并之后，先前交付留下、还没放进分支的也算）还有失败的子任务、没有人做的子任务，或等着别的子任务的问题解决而没开始的，这一轮还没提醒过，负责人的会话开着、这一轮不是用户接管或结束的 | 先不交付，把这些事实告诉负责人（`run.delivery_held`，每一轮一次，从事件推出）；负责人回答的这一轮结束前不交付（它的会话断了就按上一份报告交付），结束后照常判定：返工的等返工跑完，剩下的照旧列给用户。提醒在挑错之前。见 [ADR：交付前把没处理的失败和否决告诉负责人一次](../decisions/20261217-tell_lead_unresolved_before_delivery.md) |
| 交付后的对话里，负责人通过看板提交了新子任务或返工 | 回到运行；子任务完成时负责人这一轮还没结束的，调度循环不交付，等这一轮结束后用这一轮的回复再次交付（只交付一次）。应用在新子任务开始时就不再提供上一次交付的验收 |
| 交付后的一轮里负责人的会话异常结束，没有可执行子任务 | 交付这一轮的子任务，不带负责人的报告（上一次的报告不是这一轮的） |
| 已交付或已验收的 Run，对话中的一轮改了文件：worktree 中的 Run 有未提交的改动或做了提交（`worktrees::moved_on`：`HEAD` 不再是上次合并带到的提交或任务开始的提交），不是 Git 目录的 Run 负责人在上一次交付之后有编辑工具调用（`Traces::lead_edited_since`） | 再次交付，审的是这一轮；worktree 中的 Run 交付时把新改动合并回源分支，等用户再验收。只是问问结果、没有改文件的一轮不再次交付，这一轮结束时记一条 `member.status`（`turn` 为 `idle`，「这一轮已结束，等待你的消息」），应用据此知道交付仍然有效。上一次交付没能合并（用户那边挡住、仍然冲突）时，之后每一轮结束都会再次交付、再判断一次；因为有没完成的事先没合并（`held`）时，只有副本里的改动和那次交付列出的整个任务的 diff 不同了，或没完成的事已经处理掉（返工成功、取消并写明理由）才再次交付，只是问问的一轮让那次交付照旧等验收（`Runs::held_as_delivered`） |
| 交付后的一轮通过看板提交过新子任务或返工（`orchestration.accepted`、`subtask.reopened` 在上次交付之后） | 这一轮结束时再次交付，即使没有改文件 |
| 交付或验收时合并不下去，Janus 交给了负责人 | 之后负责人的每一轮结束都再次交付（`merge_stop`，从 `run.merge_handed_back` 推出），交付时合并，直到合并成功；验收时停下的，这期间的交付不因为有没完成的事先不合并（`accepted_unmerged`，用户已经验收过） |
| 用户暂停或 Janus 暂停（重开后没有进展又断了），且没有子任务在执行 | 暂停 |
| 其他 | 继续运行 |

做它的人离开了队伍、一直没有另派的子任务不拦着交付：它们和等它们的子任务留在 `pending`，交付时逐个列出，也算没完成的事（先告诉负责人一次，worktree 里的结果先不合并）。

子任务失败不会让 Run 停下来等用户；交付前没处理的失败只告诉负责人一次，不拦着交付。负责人结束时还有协作者在等负责人回答的，提问转给用户，见[目标模式与共享看板](20261031-goal_mode.md#question_routing)。

用量不是交付条件：交付结果里没有用量，应用在 Run 页从 `GET /api/runs/{id}/usage` 读账本，和看板 `board` 的子任务详情读同一份，见[用量口径](../interfaces/20261213-usage.md#usage_accounting)。没有会话上报 token、费用缺失或口径未知时，Run 照常交付。

交付后负责人的会话不结束，而是保留为常规对话：用户可以直接写接下来做什么，或用 `/goal` 设置新的目标。负责人空闲等消息时不接收看板推送，协作者的提问转给用户；处理一条消息的这一轮里，看板推送和提问照第一个目标处理（见[提问的流转](20261031-goal_mode.md#question_routing)）。它在对话中通过看板提交的新子任务会重新启动调度循环，完成后再次交付；赶上上一个调度循环正要退出（已经判定交付、还没放开）时也一样，那个循环放开后再看一次，有可以开始的子任务就重新启动（`driver_ended`）。

验收要等交付真的定下来：负责人正在处理用户在交付后交代的一轮，或还有等用户回答的请求时，`accept` 返回错误，说明先等它结束或先回答。

交付之后用户打断负责人这一轮（`interrupt`），负责人转为人工接管，等用户决定：目标的原会话和重新打开的对话都一样，这一轮改了一半的东西在用户交还（`release`，负责人接着做）或以当前结果完成（`finish`，按现在的样子交付）之前不会交付，所以也不会合并进用户的分支。

服务重启或会话退出后（负责人的 Agent 进程退出时，这个 Run 在没有调度在跑后离开内存），第一次给负责人发消息会重新打开会话：能 `session/load` 就恢复原会话（系统层和原来相同，不再注入，见[恢复会话时的系统层](../interfaces/20261031-acp_integration.md#reload_system_layer)），否则新建会话，并带上目标、交付摘要和最近的对话（不含这条还没送到的消息，它作为第一条提示发出）。已验收的 Run 也按同样方式恢复，继续工作或再次交付时重新打开。

<a id="run_statuses"></a>
## Run 状态

| 状态 | 含义 |
| --- | --- |
| `queued` | 在[派发队列](#dispatch_queue)里等名额，还没有开始任何东西 |
| `starting` | 刚开始，负责人会话正在启动 |
| `running` | 运行中；暂停时状态也保持 `running` |
| `delivered` | 已交付，等待验收 |
| `accepted` | 用户核对后验收。只能从 `delivered` 进入；继续下指令或设置新目标时重新打开 |
| `cancelled` | 用户取消 |
| `failed` | Run 失败，例如负责人会话异常结束 |
| `interrupted` | 编排器重启时 Run 还未结束 |

状态是 `RecordStatus`（`backend/crates/janus-model/src/record/status.rs`，Solo 也用它），合法转移集中在 `RecordStatus::can_transition_to`。目标 Run 的状态写进数据库时，`Db::set_run_status` 也按这条规则只从能转过去的状态改，不合法的写入失败、状态不变，重新排队、重启时标成中断这类不经 `set_status` 的写入也一样。`paused` 不是独立状态：暂停时状态保持 `running`，只有 `starting` 和 `running` 可以暂停和继续，已暂停的不能再暂停，没暂停的不能继续；Run 离开这两个状态（交付、失败、取消、中断）时暂停随之结束，之后再回到 `running`（交付后继续对话、从中断处继续）不是暂停的。服务内存（`Own::take_status`）、Run 的视图（事件回放）和重启后的判断（`goes_on_after_restart` 读视图）都按 `RecordStatus::holds_pause` 这一条规则；只有 `delivered` 可以验收；交付过的（包括之后又回到运行中的）、已验收、已取消的 Run 不能再停止；已验收的 Run 在会话里继续工作或再次交付时重新打开；取消直接由 `status == RecordStatus::Cancelled` 表示，不另存布尔标记。

Run 和 Solo 的状态只经 `Sessions::set_status`（`backend/crates/janus-session/src/status_move.rs`）改变，两者走同一个流程：先按 `can_transition_to` 检查，不合法的转移是调用方的错误，记日志并丢弃，不生效；再写库，写成功了才改内存，写失败时内存和库都停在原来的状态，错误交给调用方。所以用户的停止没写进库时，操作直接报错，会话不会被停掉，重启后也不会把用户以为已停止的 Run 接着跑。已取消的 Run 不再改变状态：调度循环、交付、失败处理在放开锁之后才改状态，用户的取消落在这中间时，这些晚到的改动在 `set_status` 里被丢弃，取消保持有效；它们可能已经写下的 `run.failed`、`run.delivered`、`run.interrupted` 事件，在事件折叠（`RunState::apply`）里同样不改变已取消的状态。用户的停止反过来也不会落在驱动方的改动中间：`cancel` 在同一次持有 Run 状态锁时按规则（`GoalFacts::allowed`）检查、写 `run.cancelled` 并改状态，驱动方先改成失败、中断或交付的，规则看到后拒绝停止。

<a id="user_actions"></a>
## 用户操作

用户通过 `POST /api/runs/{id}/actions` 操作 Run，参数见 [HTTP API](../interfaces/20261206-http_api_runs.md#run_actions)：

- **回答与审批**：`answer`、`approve`、`input`。
- **介入会话**：`message`、`retract`、`interrupt`、`takeOver`、`handBack`、`finish`。`retract` 撤回用户在这个会话里最近发的一条消息，见[撤回消息](#retract)。会话正在运行时，消息通过 ACP 实时插入（支持 `_session/steering` 时，见[插话](../interfaces/20261031-acp_integration.md#steering)）或排队到这一轮结束；会话已结束时，消息保留到这个 Agent 下一次开始工作。每条消息发出时立即记录，之后再记录它的去向和送达时刻，见[消息的流转](../interfaces/20261031-events.md#message_flow)。
- **改名**：`rename` 给 Run 另起一个标题，目标不变，见[改名](#record_title)。
- **额度用完**：`quota` 回答一个 Agent 额度用完以后怎样接着做，见[额度用完](#quota)。
- **改队伍**：`crew` 加人、减人、改分身数，还没开始时可以整支换掉，见[进行中改队伍](#crew_change)。
- **控制 Run**：`pause`、`resume`、`cancel`（界面上叫「停止」）、`accept`、`resumeRun`。结果放进过用户的分支或目录之后（worktree 中的 Run 有过 `run.merged` 或 `run.accepted`；不在 worktree 中的 Run 交付过一次，`Runs::result_brought`）`cancel` 返回错误：停止只会关掉负责人的对话、把 Run 记为已取消，撤不回结果；要停下负责人这一轮用 `interrupt`，不想要这个结果就让负责人回退（新的一轮）。交付了但结果没进分支（先不合并的 `held`，或合并不下去）时可以停止，停止后可以删除任务。
- **删除 Run**：应用里删除一个已结束的 Run（`DELETE /api/runs/{id}`，见 [HTTP API](../interfaces/20261206-http_api_runs.md#run_delete)）。删除会移除它的事件、派生索引，以及 `~/.janus` 下的输出、日志、附件和成员资源包，不可恢复；工作目录中的文件不动。`starting`、`running` 的 Run 不能删除，要先停止；排队中的 Run 可以删除，先离开队列（记 `run.cancelled`），不会在删除期间开始。删除不是取消，也不影响其他 Run。

取消 Run（`run.cancelled`）和取消子任务（`subtask.skipped_by_decision`）在用量账本里的范围不同：前者把取消时刻仍在跑的所有尝试记「已取消」，备注「任务被取消」；后者只影响那个子任务的尝试，备注「负责人取消了这个子任务」，同一个 Run 里其他子任务的尝试保持「未完成」。两者都不改动取消前已经结束的尝试（失败、验证没通过、过期保持原状态），已经上报的用量照常计入。Janus 不为这两类取消写尝试级事件，杀连接后可能还有一条失败事件，也不算真的失败。见[用量口径](../interfaces/20261213-usage.md#usage_accounting)。

子任务的重试、接受和取消由负责人通过看板处理，用户不直接操作子任务；用户可以给负责人发消息提出要求。

<a id="crew_change"></a>
## 进行中改队伍

用户给目标 Run 换一支[团队](20261031-agents_and_employees.md#teams)（`crew` 操作，`Runs::change_crew`，`backend/crates/janus-runs/src/orchestrator/crew.rs`）。能不能改由 `GoalFacts::allowed` 决定：

| Run 的状态 | 能改什么 |
| --- | --- |
| 排队中，或没能开始 | 整支换掉，包括负责人：只改快照的 `who`，开始时按新团队准备。换了负责人时去掉从对话带来的模型和强度（`leadPicks`），新负责人也不再接对话的会话 |
| 正在准备 | 不能，稍后再试（409） |
| 进行中、暂停、中断、失败、交付、验收 | 加人、减人、改分身数。负责人不能换：计划和看板都在他的会话里 |
| 已停止 | 不能：它不会再接着做 |

中断、失败、交付和验收后的 Run 都还能接着做，所以能改；改队伍本身不让它们开始，也不重新打开会话。新团队要合规则，和现在一样时拒绝；新来的人的 Agent 要能用，用不了时什么都不改。

**谁留下、谁离开**（`Sessions::recrew`，`backend/crates/janus-session/src/crew.rs`）：

- 留下的人保持自己的快照：额度用完后换过的 Agent、当时的数字员工版本和职责都不变。
- 新来的人按现在的设置做快照，Skill 复制进资源包。
- 减分身时，先去掉没有活的，再去掉手上的子任务还没开始的，最后才是正在做的。
- 离开的人留在快照里，标着 `left`：之后的会话、名单和派活都不再有他（`Hub::members`），做过的事仍然认得出是谁（`Hub::everyone`）。离开后又回来的人用原来的 id（分身按空着的编号），按现在的设置重新做快照，不回到以前的会话。

**离开的人手上的活**：正在做的子任务立即停下，会话关掉，和排着没开始的一起回到 `pending`（`subtask.reopened`，`reason` 为 `member.left`），不算失败，也不占尝试次数；工作目录里已有的改动留着。它们不自动交给别人：谁合适由负责人判断，用 `retry` 带 `member` 另派，或者取消。被失败的依赖挡住的保持 `blocked`。他后来又回到队伍里、子任务还没另派时，由他接着做。没有别的活时，负责人的 `wait` 当场返回，写明哪些子任务没有人做。

**告诉负责人**：Janus 给他发一条消息，写明谁来了（和协作说明里的名单同一种写法，`member_line`）、谁走了、哪些子任务要另派，请他把新人排进来。加载的旧会话换不了系统层，所以名单的变化靠这条消息；新开的会话直接用新名单。会话开着时照[消息](../interfaces/20261031-events.md#message_flow)的规则送达；交付后闲着时不为它单独开一轮，和用户的下一条消息一起读；Run 不在运行时留到下次打开会话。

**额度用完**：离开的人不再等[额度](#quota)；一条等待里没有人了就了结（`quota.settled`，`members` 为空）。新来的人用的 Agent 正在等额度时，他也停在那条等待里。

改动记一条 `run.crew_changed`，会话页显示一行「队伍改了」。时间线保留离开的人做过的段，没做过事的不再列出。快照、成员和事件在 Run 的状态锁里一起改，调度循环不会把活派给日志里还没有的人；重启后从快照和事件重建，结果相同。

<a id="record_title"></a>
## 改名

列表和记录页用的标题默认来自记录本身：目标 Run 是目标的第一行，[对话](20261120-chats.md#chat_model)是用户发的第一条消息。用户可以给目标 Run 和对话另起一个标题（`rename` 操作，`Sessions::rename`，`backend/crates/janus-session/src/action/rename.rs`），值班和整理不能改名。

- **规则**（`given_title`，`backend/crates/janus-model/src/record/title.rs`）：标题去掉首尾空白，中间的换行和连续空白并成一个空格；为空或超过 100 个字时返回 400，写明原因。Run 在不在服务里都可以改。
- **存放**：目标 Run 记在 `runs.title`（为空时用目标），对话记在 `solos.title`。目标 Run 的目标不变，负责人不会收到任何消息。改名记一条 `run.renamed`（`data.title`），和最近一次改名、存着的标题都相同时什么都不记（两次改名同时进来、存下的是另一个时，再改一次能纠正）；会话里不显示这条事件。
- **之后**：对话改过名后，第一条消息不再成为标题（`set_solo_title_if_none` 只写还没有标题的对话），撤回第一条消息也不清空标题（`clear_solo_title_unless_renamed` 在同一条语句里查有没有 `run.renamed`，撤回和改名同时进来时也不会清掉刚改的名字）。
- **显示**：改名后通知列表（`Happened::Relisted`），侧栏、项目页、收件箱和记录页都换成新标题。
- **入口**：Mac 应用里在侧栏或项目页右键一个任务或对话，选「重命名」，这一行就地变成输入框，↩ 保存，Esc 取消，点别处时改过的先问要不要保存；会话页的标题栏里也能这样改。

<a id="retract"></a>
## 撤回消息

用户可以撤回自己在一个会话里最近发的一条消息，改好再发（`retract` 操作，`Sessions::retract`，`backend/crates/janus-session/src/action/retract.rs`）。对话、负责人和协作者的会话、值班的会话都可以，只要这个会话的输入框还能发消息。

- **哪一条**：用户在这个会话里最新的一条消息（`aside::retractable`）：之后没有再发过、还没撤回过、不是斜杠命令（命令单独作为一轮发出，新目标还会打断这一轮）。视图的 `retract` 给出它，操作按同一条规则检查，不是这一条时返回 400。
- **还没送到**：排在这一轮之后的（`queued`）从队列里拿掉，正在进行的这一轮不受影响；留给下次会话的（`next`）从留言里拿掉。Agent 不会收到它，服务重启后也不恢复为留言。
- **已经送到**：作为新一轮发出、插进这一轮或已经送达的消息，Agent 已经读到。会话正在进行一轮时先停下这一轮，和「停止这一轮」「打断并接管」相同：对话等下一条消息，目标 Run 和子任务的会话转为人工接管；一轮已经结束的只记录。用户在这个会话里发的下一条消息前面，Janus 加一句「我撤回了上一条消息，不要再按它做：「…」。以下面这条为准。」（按 Run 的语言，`after_retract`），会话里显示的仍是用户写的原话；`user.message` 的 `data.replaces` 记着它接替的是哪一条，服务重启后它作为留言恢复时同样带上这句。下一条是斜杠命令时不加。撤回之后、下一条消息之前，Agent 因为别的原因开始新的一轮（看板推送、值班开工）时，它还不知道这条被撤回了。
- **记录与显示**：写 `message.retracted`（`data.read`、`data.stopped`，见[事件参考](../interfaces/20261031-events.md#message_flow)）。会话里这条消息标「已撤回」，不再出现在待发送的消息里；它不算交付审阅里这一轮的要求，不进看板的决定记录，团队动态里给协作者的话标「已撤回」；新会话带上的最近对话（`recent_exchanges`）不含它。撤回的是对话的第一条消息时，对话的标题清空，下一条消息成为新的标题；用户给对话改过名时标题不变，见[改名](#record_title)。
- **会话不在服务里**：对话的会话闲置后关掉、服务重启后已交付的 Run 等，撤回只写记录，不重新打开会话（`retract_stored`）。

<a id="recovery"></a>
## 中断与恢复

编排器启动时按顺序恢复：目标 Run 处理自己的尝试和 Run（`Runs::recover`），Solo 处理自己的记录（`Solos::recover`），最后会话层处理所有记录共有的命令和请求（`Sessions::recover`）。每一步逐条处理下面的记录：某一条写不进去（例如磁盘写满）时记进日志、保持原样，下次启动再处理，其余照常恢复，服务照常启动；只有数据库连列出这些记录都失败时服务才起不来。

- 仍在进行的尝试标记为 `interrupted`。
- 未结束的 Run 写入 `run.interrupted` 事件，状态改为 `interrupted`。事件的 `data.after`（`AfterRestart`）写明之后怎样：目标 Run 为 `goes_on`，服务开始监听后自动继续；重启时它仍在用户的暂停中（按 Run 的视图回放，规则见 [Run 状态](#run_statuses)）为 `paused`；仍在 Janus 自己的暂停中为 `janus_paused`，`data.causes` 列出每个断掉的会话（`member`、协作者的 `subtask`、`error`），任务页继续显示原因，直到从中断处继续；上次重启后自动继续过、到这次重启之前没有任何 Agent 做过事（说话、思考、写计划、调用工具、交结果、编排、完成子任务，`EventKind::is_agent_progress`）、也不是在等[额度](#quota)的为 `no_progress`，避免一个让服务停下的 Run 被反复拉起；对话、值班的会话和整理项目记忆为 `person`，由下一条消息或下一次开工打开。见 [ADR：服务重启后自动继续](../decisions/20261125-continue_after_restart.md)。
- 服务开始监听后（`continue_after_restart`），`goes_on` 的 Run 逐个从中断处继续，和用户「从中断处继续」走同一条路，只是由「时间表」发起（`Asker::Schedule`，座位排在用户在等的会话之后）：`run.recovered` 的 `actor` 为 `janus`、`data.auto` 为 `true`。它们重新开始之前就算作在做（`App.continuing`），[补位](#dispatch_queue)不会先把名额交给排队的新 Run。自动继续失败时 Run 保持中断，再记一条 `run.interrupted`（`after` 为 `person`，带 `error`），等用户处理。
- 上一个进程没做完的用户操作命令标记为 `interrupted`（是否生效不知道）。等待中的决定只在服务进程里，重启后没有人再等：日志中仍未回答或撤回的提问、审批和表单（`Db::open_requests`）一律撤回（`decision.withdrawn`，`withdraw_stale_requests`），包括没有 `run.interrupted` 的已交付 Run 留下的。负责人和值班用 `ask_user` 交出的提问除外（`question.escalated` 的 `data.from` 为 `lead`），它们重启后重新等待回答，回答时先把 Run 重新打开，见[提问的流转](20261031-goal_mode.md#question_routing)。
- 已验收的 Run 留下的 worktree 被移除（结果已经合并回源分支）。worktree 里有上次合并之后的改动或提交时保留，Run 再次交付（`redeliver_after_restart`，带上一次交付的内容）并合并回源分支，等用户验收。

自动继续、用户「从中断处继续」（`resumeRun`），或直接给某个 Agent 发消息时，`resume_run_by` 从 `runs.snapshot` 重建团队，从事件日志重建子任务；在 worktree 中的 Run，worktree 不在了就先重建。恢复、验收（`Runs::accept`，运行中和不在运行的 Run 走同一个流程）和删除一个不在运行的 Run 先拿 Run 登记表的恢复锁（`Runs::revival`），一次只做一件：两条消息同时发给已中断或已交付的 Run 时，第二条等第一条把 Run 恢复好，再发进同一个 Run，不会各自恢复出一个负责人会话；恢复期间到达的验收按运行中的 Run 处理：

- 从所有 `orchestration.accepted` 事件重建看板上的子任务（含 `owns`、`critiqued`、`continues`），从 `critique.opened` 重建挑错的子任务，从 `issue.*`、`critique.*` 重建问题清单和挑到第几轮（`Critiques::of`）。Token 参考值只用于显示。已成功的子任务从它的 `subtask.succeeded` 读回完整结果（摘要、`handoff`、证据、风险、`traceGaps`、`traceNotes`、`checks` 及每条的证据方法，负责人用 `amend` 接受的还有接受理由），证据方法计数和提醒随之重建，所以重启后看板、`board` 的子任务详情和交付给出的证据汇总不变；没有完成的子任务读回最后一次 `result.submitted`。失败和阻塞的子任务保持原状态（子任务的状态取它最后一条结论事件，`subtask.unblocked` 之后的子任务不算阻塞），尝试次数按 `attempt.launch_requested` 计数（会话没开起来的尝试也占一个编号），被连带取消的子任务记住是因哪个上游取消的，未完成的子任务重新开始（负责人重试时选的会话、要改的问题都从最后一条 `subtask.reopened` 重建）；重启前仍在进行的尝试，以及失败后还在等重试的尝试（最后一条是 `next` 为 `retry` 的 `attempt.failed`），Agent 支持 `session/load` 时重新打开原会话，后者告诉它上一次因为什么中断；这次尝试里用户接管或打断后还没交还（最后一条 `session.taken_over`、`session.handed_back`、`session.interrupted` 是前两者之一，以当前结果完成的打断除外，`held_when_stopped`），会话重新打开后仍由用户接管：不发继续的提示，记一条 `actor` 为 `janus` 的 `session.taken_over`，等用户发消息或交还。协作者和负责人的文件改动痕迹（`Actor::Subtask` 与 `Actor::Lead`）及已报告的冲突一并从事件日志恢复。
- 排队但还没送达的消息保留下来，用户撤回的除外。
- 负责人接着推进目标（`lead_goal`，看板的状况在调度重新开始子任务之前取下，`board_on_resume`）。Agent 支持 `loadSession` 时用 `session/load` 加载负责人原来的会话，用的是它打开时的那份系统层（`recorded_system`，和交付后的对话相同，见[恢复会话时的系统层](../interfaces/20261031-acp_integration.md#reload_system_layer)），不再发 `/goal`：目标随会话保留（Claude Code 从会话记录中恢复），负责人最后报告的目标状态（`goal.status`）是进行中、之后也没有交付时，Janus 按目标进行中跟随会话（`goal_was_active`）。第一条提示（`session.prompt`，`channel: "resume"`）告诉它编排器重启过、之前的上下文都在、不要重做已完成的部分，列出重启时看板上每个子任务的状况，附上这期间留给它的消息，并说明这期间看板上需要它处理的消息（协作者的提问、用户的回答）由下一次 `wait` 或看板推送带来。负责人的会话在上次交付之后被用户接管、还没交还（接管中发新目标算交还），而原会话加载成功时，同样仍由用户接管：记一条 `session.taken_over`，文字按重新打开的原因写「服务重启前你接管了负责人的会话」或「负责人的会话断开前你接管着它」（`still_held`）。恢复提示等用户先动作再发，不管用户先做什么，留给负责人的消息都会送到（`HandingBack::Restored`）：用户先发消息，恢复提示放在这条消息前面，合成一轮发出；用户直接交还，恢复提示就是交还的话；用户先发新目标，`/goal` 单独作为一轮发出，这时看板状况已经过时，不再发，只把留给它的消息作为 Janus 的一条消息送进目标那一轮，和这一轮里收到的其他消息一样，Agent 支持[插话](../interfaces/20261031-acp_integration.md#steering)时插进这一轮，否则排队到这一轮结束；用户先发别的斜杠命令（如 `/compact`），命令也单独作为一轮发出，看板状况同样不再发，留给它的消息排进队列，等用户交还时随交还的话一起发出。用户接管期间 Janus 发给负责人的话不开新的一轮，排队等交还。加载失败或不支持时新建会话，重新发 `/goal`（用户最后设置的目标，`goal_now`），负责人说明中写明这是新会话、之前做过和读过的都不在了，列出同样的看板状况和最近与用户的对话（`recent_exchanges`），同样说明这期间的看板消息由下一次 `wait` 或推送带来。看板从负责人上次读到的地方接着（`runs.lead_read_to`，见[看板推送](20261031-goal_mode.md#board_push)），不跳到最新，所以重启前后协作者问它的问题不会被跳过。
- 看板状况逐个子任务写：已完成的写摘要；未完成的写负责人 `retry` 发回的会话选择和 `note`，或在改哪些问题，重启时是否正在执行（接回自己的会话继续，不能加载时新开），以及更早一次尝试的结果（标明是更早的，不是现在的状态）；还没结束的子任务附上负责人最后一次对它说的话。

`run.failed` 之后同样可以从中断处继续；停止（`cancelled`）的 Run 不能。恢复后调度照常进行，重启前的暂停不保留（`run.recovered` 之后应用也不再显示暂停）。已交付的 Run 在重启后仍可验收（`accept`），不需要恢复。

用量账本不存数据库表，重启后从事件重算，所以恢复前后的数字相同；取消、失败和过期尝试的用量也照常从事件里读回，见[用量口径](../interfaces/20261213-usage.md#usage_accounting)。
