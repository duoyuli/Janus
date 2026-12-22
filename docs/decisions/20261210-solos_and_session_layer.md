# ADR：Run 只做团队编排，对话、值班和整理是 Solo，两者共用会话层

- 状态：已采纳（accepted），记录于 2026-12-10。取代 [ADR：和一名数字员工的对话是一种 Run](20261120-chats_as_runs.md)；部分取代 [ADR：工作区值班派发独立的 Run](20261121-workspace_loops.md) 的第 2 条（值班的会话是 `kind` 为 `loop` 的 Run），以及 [ADR：工作区的团队记忆由 Agent 写、记来源、定期整理](20261123-team_memory.md) 第 5 条中「`kind` 为 `dream` 的 Run」。
- 相关文档：[模块与启动顺序](../architecture/20261116-modules.md#modules)、[数据模型](../architecture/20261031-data_model.md#sqlite_tables)、[对话](../domains/20261120-chats.md)、[工作区值班](../domains/20261121-loops.md)、[团队记忆](../domains/20261123-project_memory.md)、[HTTP API：Run](../interfaces/20261206-http_api_runs.md)、[看板 MCP](../interfaces/20261031-board_mcp.md)。

## 背景

对话、值班的会话和团队记忆的整理都是 `runs` 表里的一行（`kind` 为 `chat`、`loop`、`consolidation`），和目标 Run 共用一套编排：`Run` 结构、事件写入、主会话的驱动、`/api/runs/{id}/…` 接口。2026-12-10 理现状时看到：

- 四种 Run 只有两种形状。目标要排队、建 worktree、跑看板和子任务、交付；另外三种只有一名 Agent 的一个主会话，没有看板和交付。`RunKind::single_session()` 和 `delivers()` 正好互补。
- 只有目标用的状态（子任务、交付、改动轨迹、`board_wake`、`lead_nudge`、worktree）放在每个 `Run` 上，对话也背着它们。
- 编排的钩子混进了共用的路径：`emit` 每写一条事件都去通知看板；共用的一轮循环 `lead_turns` 放在 `team/goal/lead.rs`，里面按种类调用值班和整理的收尾；`SessionKey`、`Ctx` 把子任务和尝试带进了会话的每个函数。
- 服务代码里大约 140 处按 `RunKind` 分支。

用户的判断：Run 应该只服务 Agent Team 这种形式，它有很多编排逻辑和很重的钩子，才需要抽象这一层；对话应该直接建在 ACP 会话之上，贴近原生 Agent 的用法。值班和整理也走会话层，存储和接口一起拆开。

## 决策

1. **三层**：ACP 客户端（`engine/acp`，协议本身）之上是会话层（`engine/session`），会话层之上是 Run（`team/run`，团队编排）和 Solo（`engine/solo`，一名 Agent 单独做）。
   - Run 和 Solo 是平级的，互不引用。两者共有的东西按「记录」命名，放在它们之下：记录是什么、它的状态和整条记录的操作在 `engine/record`，由事件推出的视图在 `janus-view`，用户对一条记录做的事（请求的类型、会话上的操作、撤回）在 `engine/action`。
   - 两者相遇的地方在它们之上的 `engine/holding`：服务持有的一条记录是 Run 还是 Solo（`Holding`），用户的操作按记录的归属分给 Run 或 Solo，`janus` 工具、删除、按上限关掉最久没用的会话和视图的缓存。
2. **会话层是一名 Agent 的一个 ACP 会话**：在沙箱里启动、占座位、`session/new` 或 `session/load`、一轮的流式输出、插话和取消、Agent 的权限请求和追问、写事件和实时帧、读用量、挂上资源库的 MCP 路由和 `janus` 工具、空闲时关进程。它不认识 Run 和 Solo：
   - 事件写进持有者给的记录（`Log`：id、序号、删除后不再写）；Run 在写入之后再通知看板，Solo 不做别的。
   - 会话的归属是持有者给的不透明范围（Run 填主会话或某个子任务的某次尝试），会话层只原样带进事件和请求。
   - 会话层要往上问的几件事（是否已取消、一次工具调用和改动的观察、卡住检测要的「在等人」）由持有者经一个小接口提供。只有 Run 和 Solo 两个实现，这是为了让下层不依赖上层，不是为了扩展。
   - 「贴近原生」在这一层落实：能 `session/load` 就加载，加载不了才补历史；Agent 自己的斜杠命令、模式和配置项原样露出；权限按 Agent 自己的模式。会话层只提供能力，不加 Janus 的规则。
3. **Run 只有目标**：`RunKind` 删除。`Run` 持有负责人和协作者的会话，以及排队名额、worktree、看板、子任务和尝试、交付和合并、卡住检测、推送、服务重启后自动继续。交付后负责人接着对话，用会话层提供的对话驱动（见第 4 条）。
4. **Solo 是一名 Agent 单独做的事**：`SoloKind` 是 `chat`、`loop`、`consolidation` 三种，界面上仍然分别叫对话、值班、整理。Solo 持有一个会话和自己的事件记录，可以跨多次 ACP 会话（重开、`session/load`）。驱动在会话层：打开会话（加载或新开并补历史）→ 等消息 → 一轮 → 收尾 → 空闲时关进程。按种类做的事集中在 `engine/solo/kind.rs` 一处：只看种类的规则是列出三种的 `match`；只有种类自己的模块知道的事（系统层里的协作说明、一轮结束后、会话出错后、用户回答了提问之后）是接口 `KindHooks`，值班的实现在 `team::loops`，整理的在 `team::memory::consolidation`，对话是不加任何东西的 Solo。服务启动时 `App::solo_kinds` 把实现交给各种类，Solo 不引用这些模块。建 Solo（工作目录、成员、记录）在 `engine/solo/create.rs`，三种共用：
   - 系统层：对话只带历史和员工指令；值班带值班说明和团队记忆；整理带整理说明和记忆索引。
   - `janus` 工具：沿用 `Tools`（对话：Artifacts，打开了的才有提议数字员工；值班：值班的工具、团队记忆、Artifacts；整理：只有整理用的记忆工具）。
   - 一轮结束后：对话起标题、按上限关掉最久没用的；值班 `loop_turn_ended`；整理交付并关会话。
   - 会话出错后：都记失败；值班还结束这次唤醒。
   - 服务重启后：对话和值班等下一条消息或下次唤醒再打开；整理不能继续。
5. **存储拆开**（数据版本 97）：新建 `solos` 表（`id`、`kind`、`title`、`workdir`、`snapshot`、`status`、`created_at`），把 `kind` 为 `chat`、`loop`、`consolidation` 的行从 `runs` 移过去；`runs` 只剩目标，删掉 `kind` 列。事件表共用，`run_id` 列改成记录的 id，加 `owner` 列（`run` 或 `solo`），不再从 id 的形状判断属于谁。数据版本 98 把 `events`、`commands`、`memories`、`memory_revisions` 里这一列改名 `record_id`，事件里的 `runId` 跟着改为 `recordId`。值班的设置里指向会话的 `run` 改成 `solo`。Janus home 的目录（`chats/`、`loops/`、`consolidations/`）不动，由 `SoloKind::dir` 给出。
6. **接口拆开**：会话页共用的那组接口（视图、事件流、动作、资源、建议、用量、图片、文档、改动、导出、删除）在 `/api/solos/{id}/…` 下各有一份，和 `/api/runs/{id}/…` 共用同一份实现。Solo 的列表是 `GET /api/solos?kind=`，`/api/runs` 只列目标。对话自己的接口在 `/api/chats/…`（新建、草稿、项目、提议）。值班和整理的接口（`/api/loops/…`、`/api/memories/consolidations/…`）不变，返回里指向会话的字段改成 `solo`。MCP 和 Artifact 页面的路由带上 `owner`。全局事件流的通知带上 `owner`。
7. **客户端跟着改**：Mac 应用的对话、值班、整理页按 `solo` 取数据，`SessionCard` 不变；Web 客户端的收件箱按 `owner` 链接，不再把对话和值班链到目标的页面。

## 取舍

- **不让对话直接拿 ACP 连接自己做**：沙箱和隔离的配置目录、座位、权限请求、事件和用量都要，其中隔离是安全边界。对话直接对接的是会话层，会话层薄、只提供能力，对话的驱动不经过任何编排。
- **Solo 一张表，不按种类各建一张**：三种 Solo 的列相同，各建一张要把读写、事件流和接口复制三份；种类写成 `kind` 字段，种类各自的东西放在 `snapshot` 和各自的表（值班的设置、记忆的版本）里。
- **事件表共用，加 `owner` 列**：视图、事件流、导出和恢复都按事件工作，两张事件表要把这些复制一份。id 仍然全局唯一，属于谁写在 `owner` 里。
- **会话层用一个小接口往上问，而不是 `match` Run 和 Solo**：下层不能依赖上层。这是仓库里第三处为分层而设的接口（另外两处是测试替身的 `Io`、`Talk`），和「封闭的集合用列出每一项的 `match`」不冲突：Solo 的三种、Agent 的种类仍然用 `match`。
- **一次大改**：前后端、存储和端到端场景都要动。分四步做（见后果），前两步只动后端、行为不变，后两步改存储、接口和客户端；全部做完跑一次完整的 `just e2e` 和 `just e2e --packaged --real` 再发版。

## 后果

- 分四步做：
  1. 抽出会话层，Run 改用它；行为不变。
  2. 建 Solo 和它的驱动，对话、值班、整理改为 Solo，暂时仍存在 `runs` 表、仍走 `/api/runs`。
  3. 数据版本 97：`solos` 表、事件的 `owner`、值班设置的 `solo`，`runs` 只留目标，删掉 `RunKind`。
  4. 接口和客户端：`/api/solos/…`、MCP 和 Artifact 路由、全局事件流的 `owner`，Mac 应用和 Web 客户端，端到端场景。
- 词汇表加「Solo」；「任务」只指目标 Run；「会话」仍是一次 ACP 连接，Run 和 Solo 都有会话。
- 文档跟着改：模块与启动顺序、数据模型、对话、工作区值班、团队记忆、HTTP API、看板 MCP、macOS 应用。
- 架构测试加四条：`engine/session` 不经 `crate::` 用 `team::run`、`engine::solo` 和各领域模块；`team/run` 不用 `engine::solo` 和 `chat`，`engine/solo` 和 `chat` 不用 `team::run`（`a_run_and_a_solo_do_not_name_each_other`）。Run 和 Solo 共同依赖的 `engine/acp`、`engine/session`、`engine/record`、`janus-view`、`engine/action` 不用 `engine::holding`，需要区分 Run 和 Solo 时由调用它的持有者把所需的东西传进来（`what_runs_and_solos_stand_on_does_not_name_holding`）。Run、Solo 和它们依赖的各部分之间不成环（`the_parts_of_runs_and_solos_name_each_other_in_one_direction`）。
- 四步之后又整理了一轮：两者共有的代码移出 `team/run`（上面第 1 条的 `record`、`view`、`action`、`holding`），共有的类型和存储按记录改名（`RecordStatus`、`RecordDirs`、`RecordView`，数据版本 98 的 `record_id`），接口的处理函数在 `api/records.rs`。
- 再之后按高内聚、低耦合整理了一轮，各部分只朝一个方向引用（见[模块与启动顺序](../architecture/20261116-modules.md#agent_parts)）：事件日志（`EventKind`、`Ev`、失败的事件）归到 `engine/record`；会话的 `janus` 工具（`Tools`、`Toolset`、`MemoryAccess`）放到 `engine/tools.rs`；worktree 单独成 `worktrees/`，目标 Run 和值班共用；`team/goal` 并进 `team/run`，按负责人、看板、尝试分目录；Solo 按种类不同的事改由各种类实现 `KindHooks`，建 Solo 的代码移到 `engine/solo/create.rs`；资源库的 MCP 路由移到会话层（`engine/session/router/`），连接 MCP 服务器的客户端留在 `library/mcp/client.rs`。
