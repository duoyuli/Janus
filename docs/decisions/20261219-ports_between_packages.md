# ADR：功能包之间经端口调用

- 状态：已采纳（accepted），记录于 2026-12-19。补充 [Run 只做团队编排，对话、值班和整理是 Solo，两者共用会话层](20261210-solos_and_session_layer.md)的取舍「会话层用一个小接口往上问」：那里的三类为分层而设的接口之外，加上第四类。
- 相关文档：[模块与启动顺序：包](../architecture/20261116-modules.md#packages)、[编排器的各部分](../architecture/20261116-modules.md#agent_parts)、[管家的 Wiki：关于你](../domains/20261206-steward_wiki.md#about_you)。

## 背景

后端按包拆开（`backend/crates/`），包只朝下依赖，同层的包互不依赖。拆开之前，各部分都在 `janus` 一个包里，下层要问上层时写成组合根的 `App` 方法：会话开始时带不带「关于你」是 `app/about_you.rs` 里的 `App::about_you`，由它去问管家。会话层分成包 `janus-session` 以后，它点不到 `App`，也点不到管家；之后目标 Run、Solo、管家各自成包，值班要派目标 Run、管家要开对话和读收件箱，都是平级或朝上的调用。

Rust 不让别的包给 `App` 加方法，下层也不能依赖上层，所以这些调用需要一种固定的写法。

## 决策

1. **端口是 `janus-ports` 里的 trait。** 一个功能（目标 Run、Solo、视图、交汇处、管家）要用另一个它不在其上的功能时，用的一方只认端口，不点实现方的名字。端口的签名只用功能之下各包的类型（`janus-model`、`janus-kernel`、`janus-session` 这些），不用任何一个功能自己的类型；签名要用功能自己的数据类型时，先把它移到 `janus-model`。`janus-ports` 在会话层之上、各功能之下。
2. **组合根装配。** 用的一方持有 `Arc<dyn 端口>`，由组合根交给它。实现的一方在另一个功能里，由它的服务对象实现（目标 Run 的 `Runs` 实现 `GoalRuns`，Solo 的 `Solos` 实现 `SoloStarts`，团队记忆的 `Memories` 实现 `TeamMemory`）；还在 `janus` 包里的功能由它的服务对象实现端口（交汇处的 `Holding` 实现 `Records`），或用一个持有 `Weak<App>` 的小结构体实现（`WikiAboutYou`），在 `App::new` 的 `Arc::new_cyclic` 里建，还在 `janus` 包里的用的一方经 `App.ports` 问；功能分成包以后，实现和端口的持有都移到它的服务对象。
3. **有这几个端口：**

   | 端口 | 谁用 | 谁实现 |
   | --- | --- | --- |
   | `GoalRuns` | Solo 的各种类（值班、整理）、管家 | 目标 Run |
   | `SoloStarts` | 管家、交汇处（值班的标题、所属团队和醒没醒） | Solo |
   | `Holds` | 交汇处（列表、收件箱、操作、删除、关掉最闲的会话） | 目标 Run、Solo，各自回答自己的记录 |
   | `Records` | 管家、记录页（`Pages`：在不在内存里、能做哪些操作） | 交汇处和收件箱（`Holding`） |
   | `RecordViews` | 管家、目标 Run、值班、交汇处（一条记录要你处理什么、它在收件箱里的那一份） | 视图（`Views`，从它为每条记录留着的折叠读） |
   | `TeamMemory` | 目标 Run、管家 | 团队记忆 |

4. **会话层往上问的接口留在会话层。** 会话层要问上面的事，接口的签名里有会话层自己的类型，或者只有会话层问，所以和它服务的代码放在 `janus-session`：问持有者的 `Holder`、`Conversant`，路由的使用者 `Reach`，会话开始时问「关于你」的 `AboutYouSource`（管家的 Wiki 回答），撤回前问用户最后说的话的 `SaidSource`（视图回答）。`KindHooks` 跟着 Solo。持有者的回调不再收 `&App`：`Run`、`Solo` 自己持有上层的 `Weak`，回调里先取它，服务停了就什么都不做；`AboutYouSource`、`SaidSource` 的实现由组合根交给 `Sessions::new`。
5. **交汇处也经端口问它交汇的功能。** 交汇处（叶子包 `janus-holding`：交汇的地方和收件箱，服务对象 `Holding`）把目标 Run 和 Solo 一起交给用户：列表、收件箱、操作、删除、关掉最闲的会话。它不点两者的名：两者各自实现 `Holds`，回答自己的记录在不在内存里、操作规则读到的事实（`OpFacts`）、做用户的操作、删除（值班的会话随值班删）、最闲的会话、在干活的记录、是否占着某个 Agent；交汇处按记录的属主（`LogOwner`）选一个。会话层的 `Holder` 有关联类型，做不成 `dyn`，所以按持有者类型分派、泛型地调会话层的事不留在交汇处：会话的 `janus` MCP 服务和资源库路由由两边各自服务（`janus_session::serve::SessionServers`），两边都用的 Artifact 工具在会话层。交汇处也不点视图的名：收件箱经 `RecordViews` 问每条记录的那一份；记录页反过来由视图组出（`Pages`），它要的现场状态和操作经 `Records` 问交汇处。
6. **端口只表达调用的方向，不表达种类。** 这是仓库里第四类为分层而设的接口（前三类是测试替身的 `Io`、`Talk` 和会话层的 `Holder`）。「封闭的集合用列出每一项的 `match`」仍然成立：Solo 的三种、Agent 的种类仍用 `match`，不为它们建端口。

## 取舍

- **端口在会话层之上**：管家要对记录做的操作（`ActionRequest`）、要读的行（`RecordRow`）是会话层和 kernel 的类型，端口在它们之上就能直接用，不用把它们搬进 `janus-model`。会话层自己往上问的两件事不放进 `janus-ports`，和 `Holder` 一起放在会话层。
- **`dyn` 而不是泛型**：给 `Sessions` 加类型参数会让每个用到它的类型都带上参数，改一个实现就要重编所有用的一方，和分包少编译的目的相反。端口的调用不在热路径上，虚调用的开销可以忽略。
- **不经 `Happened` 的总线**：总线用来说「发生了什么」，说的一方不要回答，各监听者自己处理。端口用来问问题和下命令，要拿到回答。两者并存：状态变了、记录删了仍然 `Kernel::tell`。
- **上层还在 `janus` 包里时由持有 `Weak<App>` 的结构体实现**：这是实现方现在所在的位置，不是兼容层；上层成包后实现移到它的服务对象，用的一方和端口都不改。

## 后果

- 新包 `janus-ports`；`app/about_you.rs` 移到 `janus-session`（`Sessions::about_you` 先看团队的开关，再经 `AboutYouSource` 问管家）。
- 撤回经 `SaidSource::last_said` 读视图，返回的 `LastSaid` 和消息的类型 `MsgView`、`Retraction` 移到 `janus-model` 的 `session::message`。
- `Holder`、`Conversant`、`Reach` 的方法不再收 `&App`；`Reach` 改收 `&Sessions`。
- 值班、整理和管家经 `GoalRuns` 排目标、读交付的文字和合并回分支的记录；值班再派同一个 key 时经 `message_lead` 把新的话转告给还在干活的 Run 的负责人。端口签名要的 `Origin`、`MergeBack`，以及纯函数 `delivery_text`、`runs_named` 移到 `janus-model` 的 `run`；派出的 Run 的查询（`dispatched` 这类）移到 `janus-kernel` 的 `RecordsDb`；负责人和值班共用的 `escalate`、`settle_questions` 只碰会话，移到 `janus-session`；团队共享资料的一节移到 `janus-library` 的 `team.rs`。纯函数和数据类型不做成端口，放到两边都在其上的包里。
- 管家经 `SoloStarts` 开对话（`ChatOpening`，和谁是 `ChatWho`）、看各团队的值班（`LoopGlance`，带醒没醒）和叫醒值班；对话的查询（`ChatsDb`）移到 `janus-kernel` 的 `records/chats.rs`，项目的名字（`project_name`）移到 `janus-model` 的 `chat`。
- 管家经 `Records` 读一条记录现在要用户处理什么（`RecordAsks`）、状态胶囊、列表的一行（`RecordGlance`）和收件箱（`InboxLists`），并像页面上的按钮一样对记录做操作；经 `RecordViews` 读目标 Run 的概况（`GoalGlance`），视图从它留着的折叠直接读出，不经交汇处组出整页。一条事件的说法（`said`）、它用到的撤回原因（`Withdrawal`）和交付没做完的事（`Unfinished`）是纯函数和数据，在 `janus-model` 的 `record::said`、`session::withdrawal`、`run::unfinished`，管家和目标 Run 直接用。待处理的事（`PendingFact` 这一组）、收件箱的条目（`InboxEntry`、`InboxKind`）、审批选项的种类（`PermissionKind`）和按事件写法读 JSON 的函数移到 `janus-model`，列表的称呼（`row_title`）和所属团队（`team_of`）移到 `janus-session`，和 `RecordSnapshot` 放在一起。
- 目标 Run 和值班经 `RecordViews` 读视图：重启时和值班看它派出的 Run 时，谁按日志暂停着这条记录（`pause`，返回 `janus-model` 的 `LoggedPause`：用户，或 Janus 和它为哪些会话暂停）；负责人看的用量账本（`usage_ledger`，类型是 `janus-agents` 的 `Ledger`，所以 `janus-ports` 依赖 `janus-agents`）。删除一条记录时视图自己听 `Happened::Gone` 放掉它的折叠，目标 Run 和 Solo 不再点视图的名。
- 视图成了叶子包 `janus-view`：只有服务（`janus` 包）依赖它，叶子包之间不互相依赖（架构测试 `only_the_service_depends_on_a_leaf`）；服务里只有组装处（`app/`、`api/`）点它的名，别的部分经 `RecordViews` 问（`the_view_is_asked_through_its_port`）。它的路由是记录页的视图、新打开的行、输入框的建议、会话的资源和用量账本（`api.rs`）；记录页（服务对象 `Pages`，在交汇处之后建）要的现场状态和操作经 `Records` 问交汇处，值班的标题经 `SoloStarts` 问。
- 管家在整理团队记忆后记跟进时，经 `TeamMemory::corrections` 读整理留下的用户的纠正；返回的 `Corrections`、它带的记忆（`Memory`、`MemoryKind` 和一个词的叫法 `kind_label`）和说过的话（`Said`）移到 `janus-model` 的 `memory`。管家不再点任何部分的名，架构测试 `the_steward_asks_the_other_parts_through_ports` 不留例外。
- 架构测试的 `PACKAGES` 加上 `janus-ports` 和 `janus-session`，会话层不认识上层由包的依赖保证，原来按文本检查的那条测试删掉；新加的两条测试守住 Solo 的各种类和管家不点目标 Run 的名（`goal_runs_are_asked_through_their_port`）、管家只经端口问其他部分（`the_steward_asks_the_other_parts_through_ports`）。
- 目标 Run 的服务对象 `Runs` 持有内存里的 Run、派发队列和它的时限（`RunsConfig`），实现 `GoalRuns`；`App` 只持有它的 `Arc`，不再有目标 Run 的方法。负责人和协作者的会话说明末尾的团队记忆一节（有几条记忆、怎样看待）经 `TeamMemory::note` 问团队记忆。worktree 的写锁（`WorktreeWrites`）是目标 Run 和值班共用的一把锁，组合根建一份 `Arc` 交给两边，不是端口。
- 目标 Run 成了叶子包 `janus-runs`：只有服务依赖它，服务里只有组合根（`main.rs`、`app/`、`api/`）点它的名（`goal_runs_are_asked_through_their_port`）。它自己的路由是创建和创建前的提醒（`api.rs`）。原来由交汇处为目标 Run 和 Solo 一起做的事移到会话层：`janus` MCP 服务（`Sessions::serve_janus`，会话有哪些工具由持有者的上层经 `JanusTools` 给出）和用户操作请求的检查（`Sessions::request_action`）；看板工具的分派是 `Runs::board_tool`，资源库的条目改了由 `Runs` 自己听 `Happened::ItemChanged`。所以只靠目标 Run 的流程测试背后只有 `Runs`，放在它自己的包里，要用视图的留在服务。Artifact 的工具目标 Run 和 Solo 都用，放在会话层（`janus_session::artifact_tool`），两边各自服务会话的 MCP 时调用它。
- Solo 成了叶子包 `janus-solos`：对话、值班、团队记忆和它的整理连同各自的路由（`api.rs`）都在里面，服务对象 `Solos` 实现 `SoloStarts`，自己听总线（值班、团队记忆、整理，资源库的条目改了时停掉各 Solo 的服务器）；值班和整理经 `GoalRuns` 派目标 Run、读交付，经 `RecordViews` 读暂停和用量。团队记忆是另一个服务对象 `Memories`，实现 `TeamMemory`：目标 Run 在建的时候就要它，而 `Solos` 要先有目标 Run 的 `GoalRuns`，所以组合根先建 `Memories`、再建 `Runs`、最后建持有两者的 `Solos`，不需要 `Weak` 绕回。服务里只有组合根（`app/`、`api/`）点它的名（`the_solos_are_asked_through_their_ports`）；它自己的模块按层检查（`solo/` 不点各种类的名）。对话开始前的会话控制项（`/api/chats/draft`）要视图写出控制项的样子，留在交汇处。
- 交汇处经 `Holds` 问目标 Run 和 Solo（`Runs`、`Solos` 各自实现），值班的标题和所属团队经 `SoloStarts::loop_of`、`loops` 问（`LoopGlance` 带上它的会话 `solo`）。端口签名要的操作规则移到 `janus-model`：Solo 的规则 `SoloFacts`、`SoloWhy` 在 `solo::ops`，按种类选规则的 `OpFacts` 在 `record::facts`。列表、运行卡片和收件箱共用的状态胶囊（`row_label`、`delivered_unfinished`、`pending`）是纯函数，移到 `janus-session` 的 `label`，和 `row_title` 一样放在两边都在其上的包里。
- 交汇处经 `RecordViews` 问视图：一条记录现在要你处理什么（`asks`）、它在收件箱里的那一份（`inbox_entries`，返回 `janus-model` 的 `RecordEntries`：条目、对话等你接话的回复、读没读它的事件）、放掉收件箱不再读的折叠（`keep_only`）。收件箱条目的写法（`inbox.rs`）和 Agent 最近给的命令的查询（`store.rs`）随之移进视图，系统通知的内容 `Alert` 移到 `janus-model` 的 `inbox`。`Records` 加上 `live`、`facts`，供记录页问。
- 交汇处和收件箱成了叶子包 `janus-holding`：服务里只有组合根（`main.rs`、`app/`、`api/`）点它的名，管家经 `Records` 问（`where_runs_and_solos_meet_is_asked_through_its_port`）。它的路由是列表、收件箱、删除 Agent 和记录页的读取、操作、删除、导出（`api.rs`）；团队的列表读的 `run_teams` 从目标 Run 的表移到它的 `store.rs`。要整个服务才测得了的收件箱和删除的测试留在 `janus` 的流程测试里。
- 管家成了叶子包 `janus-steward`：服务对象 `Steward` 持有它问的端口（`StewardPorts`：`GoalRuns`、`SoloStarts`、`Records`、`RecordViews`、`TeamMemory`），自己听总线，原来 `App` 上的 `ports` 和管家的方法都移到它上面；给会话层的 `AboutYouSource` 由它的 `WikiAboutYou` 实现，只持有 kernel，不再要 `Weak<App>`。它的包只依赖 `janus-ports` 和功能之下的包，架构测试 `the_steward_asks_the_other_parts_through_ports` 改成读它的 `Cargo.toml`；组合根里点叶子名字的文本检查（`goal_runs_are_asked_through_their_port` 这一组）随之删掉，叶子之间不互相依赖由 `only_the_service_depends_on_a_leaf` 和编译器守住，见 [ADR：后端分成 workspace 的各层](20261220-workspace_layers.md)。
