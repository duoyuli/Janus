# 隐式状态、功能缺口与设计模式审查

> 上级索引：[审查文档](index.md)

审查日期：2026-12-15。基线提交：`bdb974bd`（v2026.12.15.6）。审查人：Claude Code（Opus 5.5），分四路只读审查：团队、引擎、worktree 与对话，管家，其余后端模块，macOS 应用与 Web 客户端，再由主审汇总并逐条抽查高严重度的结论。每一路找三类问题：隐式状态（多个布尔、`Option`、字符串拼出的状态，从键或 id 的形状读出归属，可推出的值另存，内存与存储分叉）、功能缺口（取消、重启、并发、失败路径没处理完），以及能用设计模式收拢的重复代码。[2026-11-18](20261118-implicit_state_machines.md) 和 [2026-12-09](20261209-agent_team_audit.md) 两次审查之后已经类型化的模型不再重复报告。

范围限制：只读代码和文档，没有运行 Run；行号是基线提交时的。标「待确认」的条目依赖运行时顺序，修复前先核实。

## 导航

- [结论](#summary)
- [团队、引擎、worktree、对话](#team)：IS-01 至 IS-19。
- [其余后端](#backend)：IS-20 至 IS-42。
- [管家](#steward)：IS-43 至 IS-72。
- [Mac 应用](#mac)：IS-73 至 IS-90。
- [Web 客户端](#web)：IS-91 至 IS-96，以及 IS-80。

<a id="summary"></a>
## 结论

1. **会让用户丢数据或停在旧状态的有 8 处**：Wiki 同步的「历史被改写」询问只在内存里，重启后不问就合并（IS-43）；合并时出错跳过把用户未提交的改动放回去（IS-10）；Mac 的任务页断线只重连一次（IS-82）；Web 同一批通知只认最后一个 Run，重连后也不刷新任务页（IS-91、IS-92）；简报标志在请求取消后卡死（IS-44）；数字员工的 id 可以撞上 `user`、`janus` 这类事件发送方（IS-01）；收件箱的读接口删掉超出 500 条的标记（IS-33）；同一运行组件并发检查直接失败（IS-30）。
2. **跨模块的共性做法**：事件发送方、状态集合、派活来源仍是字符串，SQL 里写着状态字面值（IS-01、IS-21、IS-29、IS-51）；靠手动复位的标志和没有守卫的任务状态在取消或 panic 后卡住（IS-31、IS-44）；先做外部操作后落库、先检查后动手（IS-12、IS-58 至 IS-61）。
3. **可以收拢的重复**：管家后台任务各自抢锁（IS-65）；Run 与 Solo 的状态迁移、路由、验收各写两份（IS-17、IS-19、IS-40）；单行设置五份（IS-36）；连接器按方式分流七处（IS-67）；Mac 的读取、错误、sheet、忙碌标记各处手写（IS-74、IS-90），Web 没有统一的读取状态（IS-96）。

跟进：处理结果见[清理记录](../../LESSONS.md#cleanup_log)。

<a id="team"></a>
## 团队、引擎、worktree、对话

- IS-01 中：事件 actor / to 是字符串，`lead`/`user`/`janus`/`steward` 与成员 id 同空间；员工 id 由名字 slug 生成，只避让了 `lead`（`team/mod.rs:205-229`、`employee/employee_files.rs:45-50`、`store/db/mod.rs:46`、`usage/mod.rs:48`、`engine/view/state.rs:643,1068`、`engine/action/retract.rs:84`、`engine/view/turns.rs:449`、`team/run/board/entries.rs:346`）。名叫 User/Janus 的员工的事件被当成用户或 Janus 的。改：`enum Actor { User, Janus, Steward, Lead, Member(String) }`（序列化不变），新员工 id 避开全部保留词。
- IS-02 中：「出了队但没建好」由 `snapshot["members"].is_null()` 推出（`team/run/orchestrator/actions.rs:358-360`、`recovery.rs:256`、`model/ops.rs:151,165`）；snapshot 在约 20 处按字段名读（`recovery.rs:291,293`、`lifecycle.rs:523`、`actions.rs:317,359`、`merge.rs:305`、`holding/views.rs`、`memory/mod.rs:218`）。改：类型化的 `RunSnapshot`，读出时解析一次；准备阶段成为明确的状态。
- IS-03 中：值班 `pending: Option<WakeReason>` 后来的覆盖先来的（`team/loops/mod.rs:123,428,826`），用户的回答可能被定时盖掉、暂停时叫不醒；`Wake.msg` 用空串表示还没发出（`:136`）。
- IS-04 低：`goal_active` 在 `Main::Open` 之外（`engine/session/state.rs:28`），关会话不清、开新会话不重置；`turn.rs:404-418` 按字符串比较目标状态。
- IS-05 低：`LeadPhase` 在 5 处直接赋值，没有转换校验（`lead/mod.rs:63,149`、`recovery.rs:131`、`lifecycle.rs:487`、`run_state.rs:545`）。
- IS-06 低：工具调用结束状态一路是字符串（`engine/session/calls.rs:21-30`、`turn.rs:507`、`engine/view/lines.rs:265-272`、`holding/janus.rs:149`）；事件 data 里的裸字符串 `next`（`lead/mod.rs:116`）、`acceptedBy`（`feed.rs:288`）、`reason`（`feed.rs:572`）、`from`（`history.rs:126`）、`kind`（`lifecycle.rs:225`）。
- IS-07 低：状态转换不合法只记日志照样生效，写库失败只记日志（`orchestrator/mod.rs:127-135`、`solo/conversation.rs:118-128`），重启后可能把已取消的当成没完成继续跑。
- IS-08 低：可推出或成组的值分开存：`verdict`/`verdict_error`（`run_state.rs:165-169`）、`did`+`into`+`after`（`memory/consolidation.rs:54-64`）、`merged: bool` 与 `merged_at`（`engine/view/state.rs:163-167`）。
- IS-09 低：按工具标题 `contains("janus")` 判断是不是 Janus 自己的工具（`run_state.rs:720`、`solo/mod.rs:107`）。
- IS-10 高：合并时 `set_aside` 之后 `remove_file(..)?` 出错直接返回，跳过 `put_back`（`worktrees/mod.rs:212-218`）；`put_back` 失败只写日志，`Accepted` 照报成功（`:280-289`）。
- IS-11 中：启动恢复一条出错整个服务起不来，已标 Interrupted 的失去自动继续（`recovery.rs:243-288`、`main.rs:183`）。
- IS-12 中：保存提议的数字员工不是原子的，失败后重试建出 `xxx-2`（`chat/propose.rs:362-383`）。
- IS-13 低：恢复对话时每 50ms 轮询最多 30 秒，超时后返回正要关掉的 Solo（`solo/conversation.rs:59-70`）。
- IS-14 低：对话第一条消息没发出去时调用方拿不到对话 id；`set_solo_origin` 和建记录分两次写（`chat/mod.rs:101-121`）。
- IS-15 低：删除任务时保存的补丁路径只写进日志（`lifecycle.rs:530-534`）。
- IS-16 低：`delete_team` 的文档注释接在 `delete_employee` 前面（`team/mod.rs:180-185`）。
- IS-17 模式：Run 与 Solo 的状态迁移两份（`orchestrator/mod.rs:110-154`、`solo/conversation.rs:105-140`），收成一个泛型流程。
- IS-18 模式：发消息目标是 `(member, subtask)` 两个字符串，`""` 表示没有子任务（`engine/action/session.rs:17`，17 处 `send_steer(.., "lead", "", ..)`），改为类型化目标。
- IS-19 模式：`accept_live` 与 `accept_archived` 两套验收流程（`actions.rs:284-329`）。

<a id="backend"></a>
## 其余后端

- IS-20 中：`setup/readiness.rs` 在 `serde_json::Value` 上比较 `phase != "ok"`、读 `employee["lead"]`（`:61,104,163-190,207,239`），输入是 `App::agents()` 序列化出的 JSON。
- IS-21 中：记录状态集合写成 SQL 字面值（`store/db/mod.rs:473,739,744,888`、`store/db/solos.rs:31`）；「需要关注」的状态在 `api/records.rs:92`、`inbox/mod.rs:95` 各一份；`Db::set_run_status` 裸写，`team/run/queue.rs:350`、`orchestrator/recovery.rs:270` 绕过转换校验。加常量、SQL 生成和架构测试。
- IS-22 中：运行组件固定版本两个来源（pin 文件、current 链接），`use_runtime_version` 与自动更新交错时卡在「未固定但永不更新」（`agents/runtimes/mod.rs:330,467,551`）。
- IS-23 中低：`Agent.options` 是无类型 `Value`，按有没有 `effortByModel` 键识别旧数据（`engine/checks.rs:84`、`agents/session_options.rs`），违反规则 11。
- IS-24 中低：`LanListener { stop, failed }` 两个 Option，`serve` 退出不回写，界面照给连不上的链接（`devices/mod.rs:85-90`、`api/lan.rs:35-37`）。
- IS-25 中低：安装失败存成字符串再按文字反推原因（`agents/runtimes/mod.rs:215`、`runtimes/view.rs:158`、`base/problem/install.rs:14,27`、`check_node` `:769,775`）。
- IS-26 低：`Job` 由 state/detail/started/ended(0 哨兵) 拼成，`JobState::Idle` 从未构造（`agents/runtimes/mod.rs:156,173-179`）。
- IS-27 低：资源库来源 `check_error` 两种含义，检查成功会清掉更新失败（`library/sources.rs:40-46,380,407-408`）。
- IS-28 低：`InboxMark` 可同时推迟和忽略（`store/db/inbox_marks.rs:13-16`、`api/views.rs:146`）。
- IS-29 低：`RecordRow` 来源字段平铺（`store/db/mod.rs:253-258`）；管家派活 key 用 `steward:`/`follow-up:` 前缀和值班共用唯一索引（`steward/teams/drafts.rs:192`、`steward/follow_ups.rs:446-449`、`store/migrations/steps/teams.rs:126`）。
- IS-30 中：同一运行组件已有任务在跑时 `ensure_runtime` 直接失败，Agent 检查被判失败（`agents/runtimes/mod.rs:197-200,486-497`、`engine/checks.rs:82-88`）。
- IS-31 中：安装线程 panic 后任务永远是 Running（`agents/runtimes/mod.rs:390-399`）。
- IS-32 中（待确认）：客户端断开时 handler future 被丢，`commandId` 卡在执行中，同 id 重试一直 409（`api/records.rs:293`、`engine/holding/dispatch.rs:54-63`）。
- IS-33 中：`GET /api/inbox` 一条出错整页失败；读路径 `keep_inbox_marks` 删标记，每类最多 500 条，超出的条目标记被删（`inbox/mod.rs:98,124,132-133`）。
- IS-34 中低：MCP 预热与删除资源竞态，留下孤儿目录和 `warm` 条目，同一 revision 可并发预热（`library/mcp/cards.rs:58-96,126`、`library/mod.rs:577-588`）。
- IS-35 中低：`janus employee bind` 在 CLI 读改写整个员工，并在客户端重复了换 Agent 清空 model/effort 的规则（`cli/mod.rs:521-585`、`employee/employee_files.rs:115-120`）。
- IS-36 低：单行设置读取吞错成默认值（`devices/mod.rs:390`、`library/mod.rs:460`、`library/sources.rs:354`、`prefs/mod.rs:37,74`）；5 份重复的单行设置（`prefs/mod.rs:21-60`、`devices/mod.rs:93-103`、`library/mod.rs:150-163`、`library/sources.rs:67-75`），id 不统一。收成 `AppSetting` trait。
- IS-37 低：新建 Agent 分配 id 与写入不原子，编辑传入不存在的 id 跳过占用检查（`agents/mod.rs:527-539,638`）。
- IS-38 低：`check_sources` 在锁外 `create_dir_all`，重建已删除来源的目录（`library/sources.rs:398-400`）。
- IS-39 低：`periodic` 任务 panic 后静默停掉（`main.rs`）。
- IS-40 模式：Run 和 Solo 的 14 条路由逐条两份（`api/mod.rs:370-400`）。
- IS-41 模式：类型化视图模型代替 JSON 来回转换（`agents/runtimes/mod.rs:321-370` 与 `view.rs:17,58`、`library/view/mod.rs:182`、`cli/mod.rs:616`）。
- IS-42 模式：运行组件内部用字符串 id 线性查找，改用 `AgentKind` 做键（`agents/runtimes`）。

<a id="steward"></a>
## 管家

- IS-43 高：Wiki 同步「历史被改写」的询问只在内存，拉取已把同步点强制移到新历史（`steward/wiki/remote.rs:51-63,498-516,718-719`）；重启后不问就合并改写过的历史。
- IS-44 中高：`briefing` 标志手动复位，请求被取消后卡在 true 直到重启（`steward/briefs.rs:106,136`、`api/steward.rs:95-96`）；对话的 `driving` 遇 panic 同理（`conversation.rs:276,317`）。
- IS-45 中：`Source` 平铺四种信息源的字段，各处用 `connector` 有没有值和 `kind` 混着分流（`steward/mod.rs:317-338,362`、`connectors/mod.rs:559`、`sources/mod.rs:531,572`）。
- IS-46 中：跟进状态由 state/closed_at/closed_why/run 拼成，`close_follow_up`、`undo_follow_up` 绕过 `settle()`；整行 upsert 不比较原状态，并发关闭丢更新（`store/wiki.rs`、`follow_ups.rs:59,209,230,414,459,471-476`）。
- IS-47 中：「已退出登录」三种表达；`Collected` 的 `error`/`fault` 两个 Option 用「只有 fault」表示已退出（`connectors/mod.rs:591-607`、`connectors/view.rs:201`、`sources/mod.rs:35-41`）。
- IS-48 中：`Wake` 用一组 Option 区分任务，和 `job` 重复；`collecting` 有值就跳过 `may_use` 检查（`agent/work.rs:157-207,249-252`、`tools.rs:356`）。
- IS-49 中低：「上次归纳」存了三份，页面用内存那两份，重启后空白、失败也显示刚归纳过（`work.rs:684,723,725`、`wiki/mod.rs:655-656`）。
- IS-50 中低：会话条目的归属由 key 的路径前缀和 `janus:` 前缀推出；清理只认最近 300 次，改信息源会删更早的条目（`sources/mod.rs:359,735-746`）。
- IS-51 低：数据库读到不认识的枚举值悄悄用默认值（`store/wiki.rs:152-173`、`store/teams.rs:154-183`）；SQL 写状态字面量（`store/wiki.rs:196,247`、`store/tidy.rs:103`）。
- IS-52 低：非自定义连接器的 `transport`、`login` 可由 preset 推出却存进每行（`connectors/mod.rs:183-198`、`flow.rs:263-266`）；`Secrets` 平铺所有登录方式的字段（`connectors/mod.rs:310-318`）。
- IS-53 低：微信绑定状态拆在 `Binding{step,code,wrong}` 和两把锁里；`lapse`/`lapsed_at` 应成对（`wechat/mod.rs:66-80,112-117`、`store/wechat.rs:84-85`）。
- IS-54 低：隐式参数：`collect_steward` 用切片是否等于 `CONNECTOR_SOURCES` 判断强制采集（`sources/mod.rs:499`）；`open_signed` 用空 id 表示预览（`connectors/mod.rs:518`）；`teams/mod.rs:164` 注释写了不存在的 `auto`。
- IS-55 中：「现在归纳/收拾」与每分钟检查同时归纳同一批条目（`work.rs:497,562-572,690,717,226`）。
- IS-56 中：后台唤醒没有停止信号，撤回同意或删除全部数据后仍可能写 `Organized`（`work.rs:264,725-731`、`mod.rs:675-680`）。
- IS-57 中：每分钟检查串行 await 后台唤醒，拖住简报和到期提醒（`work.rs:496-527`、`main.rs:266-278`）。
- IS-58 中：执行整理方案先标 Done 再移动、最后写日志，中途被杀无法撤销；部分撤销也标成已撤销（`tidy/mod.rs:306,328`、`work.rs:777`）。
- IS-59 中低：保存管家设置时副作用在校验之前发生；密钥与设置先后写，失败时版本对不上（`mod.rs:618-665`、`teams/mod.rs:185`）。
- IS-60 低：先建任务或对话再决定草稿，失败后再派开出第二个对话（`teams/drafts.rs:338-344`、`follow_ups.rs:453-459`）。
- IS-61 低：撤销先检查再动手不加锁，并发两次都通过（`work.rs:759-777`）。
- IS-62 低：sidecar 安装每 200ms 轮询，panic 后永远 Installing，失败无退避每次重跑 `npm ci`（`sidecar/mod.rs:109-120`）。
- IS-63 低（待确认）：Wiki 的 `pending` 用不看退出码的 `git::output`，git 出错时当成没有未提交改动，可能覆盖用户编辑（`wiki/store.rs:258-262`、`base/git/mod.rs:44-46`）。
- IS-64 低：`forget_steward` 不复位 `briefing`、不清排队消息，正在进行的同步结束后写回旧状态（`mod.rs:701-730`）。
- IS-65 模式：后台任务改成命令加单一执行者（`BackJob` 通道），一次解决 IS-55 至 IS-57。
- IS-66 模式：管家工具名以字符串散在 6 处，资源库与 shell 两段检查重复（`tools.rs:82-102,125,379-418,439-479`、`connectors/lookup.rs:60-72`），改成类型化注册表。
- IS-67 模式：连接器按传输和登录方式分流 7 处，抽 `AccountBackend` 策略（`connectors/mod.rs:489,534`、`collect.rs:206-231`、`flow.rs:322,360`、`sources/mod.rs:531,572`）。
- IS-68 模式：`undo_steward` 与 `undo_blocked` 两个对应的大 match（`work.rs:766-775,797-820`），按活动类型分派。
- IS-69 模式：RAII 标志守卫，统一 `briefing`、`CollectedNow`、`Busy`、`Awake`、`driving`。
- IS-70 模式：按信息源互斥的两套机制（`StewardState.collecting` 与 `ConnectorState.busy`）实际不互斥，合成一个 `SourceLock`。
- IS-71 模式：「管家还没有设置好」的检查重复 5 处（`work.rs:241,462,565`、`briefs.rs:96`、`conversation.rs:343`）。
- IS-72 低：连接账号每一步能不能继续在 Mac 端算（`AppStore+Connect.swift:41-48`，如 `address.contains("@")`），改由服务端在 flow 里给出。

<a id="mac"></a>
## Mac 应用

- IS-73 中：管家页 `steward: JSON?` 同时表示没读过和读失败，第一次失败后一直转圈不重试（`Core/Steward.swift:68`、`UI/StewardView.swift:19`、`AppStore+Stream.swift:53,145`）；setup 步骤是字符串（`StewardView.swift:17`）。
- IS-74 中：多个 Optional 控制 sheet（`UI/MainView.swift:38,73-85` 6 个、`StewardView.swift:45-72` 4 个），另有 `agentEditorRequest`、`editingEmployee`、`editingMcp`、`Guide.pending` 绕开、`MemoryPanel.swift:175` sleep 400ms。改为一个 sheet 路由。
- IS-75 中：读取结果和错误分开的 Optional：用量（`UsageSettingsView.swift:11-12,38`）、文档（`DocumentViewer.swift:100-101,140`）、记忆历史（`MemoryPanel.swift:249,256`）、Diff（`DiffReview.swift:41-43,55`）。
- IS-76 中：手机访问页一个 `failure` 三个来源共用，换码失败后不重试一直转圈（`PhoneAccessView.swift:11,81,130,140-148`）。
- IS-77 低中：已有或该有枚举的状态用字符串比较：`RuntimeText.swift:11`、`EmployeesSettingsView.swift:503,604`、`AgentsSettingsView.swift:354`、`AppStore.swift:463`、`Inbox.swift:55-66,151`、`Steward.swift:79`（HTTP 方法）、`LoopView.swift:107,264`（频率）。
- IS-78 低：管家页本地 `waiting` 计数与服务端 `view.working` 重复（`StewardView.swift:154,239-248`）。
- IS-79 低：靠本地化标题识别「连不上服务」（`AppStore+Stream.swift:24`），`Problem` 加 kind。
- IS-80 低：客户端猜列表要不要重读：Mac 用 `goal.isEmpty`（`AppStore+Stream.swift:78-84`），Web 对每个 Solo 事件都重读 `/api/runs`（`web lib/live.ts:79`）。改由服务端在列表要变时发 `run` 通知。
- IS-81 低：退出前检查用缓存的 `working`（`App.swift:376`、`AppStore.swift:336`）。
- IS-82 高：任务页事件流断线只重连一次，读失败后不再订阅（`Core/RunModel.swift:396-401,468-472`）。
- IS-83 中：重连和 `lagged` 后的 `readAll` 不重读 setup、资源库、团队记忆、整理改动、已配对设备（`AppStore+Stream.swift:141-149`）。
- IS-84 中：约 40 处 `try?` 吞掉刷新错误（`AppStore.swift:311-317`、`Inbox.swift:101`、`Loops.swift:30`、`Memory.swift:10`、`Library` 等）；`RunPager.swift:57` 失败后翻页卡在转圈（`HomeView.swift:299`）。
- IS-85 中：读提议 `try?`，网络错误被说成「已经处理过」（`AppStore+Proposals.swift:29-33`）。
- IS-86 低中：防抖 `try? await Task.sleep` 后不检查取消（`HomeView.swift:504`、`AgentsSettingsView.swift:262,269`、`DiffReview.swift:108`）。
- IS-87 低：在 Task 里才设 `busy`，连点发两次（`StewardFollowUps.swift:168`、`StewardTidy.swift:96,100`、`StewardTeams.swift:179`）。
- IS-88 低：任务页读视图和用量 `try?`，失败后不重读（`RunModel.swift:118,147`）。
- IS-89 低：`freshFolders` 在 store 里 sleep 4 秒后清空，连加两次互相清（`Steward.swift:193`）。
- IS-90 模式：`Loadable<T>` + `LoadableView`、`refresh(\.keyPath)` 刷新辅助、`mutate` 修改辅助与 HTTP 方法枚举（合并 `stewardDo`、`libraryDo`）、`AsyncButton`、带防抖的 task 修饰符。

<a id="web"></a>
## Web 客户端

- IS-91 高：`touched` 一次只记一个 Run，同一批里连续赋值，页面只看到最后一个（`lib/live.ts:63`、`pages/run.tsx:28-31`），与 `docs/architecture/20261126-web.md#live` 不一致。
- IS-92 高：重连或 `lagged` 后不刷新任务页（`live.ts:74-78`）。
- IS-93 中：切换 id 不清空 view、不丢晚到的旧响应；有 view 后再出错整页换成错误文字（`pages/run.tsx:18-27,43`）。
- IS-94 中：「还没读完」「读失败」「真的为空」混在一起（`inbox.tsx:47`、`runs.tsx:16`、`new-run.tsx:18`、`live.ts:45-49`）。
- IS-95 低（待确认）：Web 的 `act` 不带 `expectedSequence`，Mac 带且 409 时重试（`api.ts:58`）。
- IS-96 模式：`useResource(path)`：按 key 重置、丢弃过期响应、错误与重试、断线重连后刷新。
