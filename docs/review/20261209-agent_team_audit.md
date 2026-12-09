# Agent Team 功能、提示词与隐式状态审查及改进计划

> 上级索引：[审查文档](index.md)

审查日期：2026-12-09。基线提交：`7a2d3af9`。审查人：Claude Code（Opus 5.5），分四路只读审查：负责人的工具与提示词、协作者的工具与提示词、Run 与任务的隐式状态机、视图层与客户端的派生状态，再由主审汇总。范围限制：只读代码和文档，没有运行 Run 或测试；标「已核实」的条目由主审对照源码逐行确认，其余是审查推断，标「待复现」的应先写流程测试确认。11-18 的[隐式状态机审查](20261118-implicit_state_machines.md)之后已经显式化的模型（`TaskPhase`、`Reopen`、`Pending{owner, ask}`、`Hold`、`LeadGoal`、`LeadState::on_duty`、`SessionKey`、`AfterRestart`、`Watch`）不再重复报告。

## 导航

- [结论](#summary)：先读这一节了解全貌。
- [行为缺陷](#defects)：TA-01 至 TA-12，会导致错误交付、卡死或丢指令的问题。
- [工具的冗余与矛盾](#tools)：TA-13 至 TA-19。
- [提示词编排](#prompts)：TA-20 至 TA-26，以及负责人和协作者收到的全部文字。
- [隐式状态机](#implicit_state)：TA-27 至 TA-34。
- [代码重复与死代码](#code)：TA-35、TA-36。
- [改进计划](#plan)：分阶段的改动、验收和提交拆分。
- [需要用户决定的事项](#decisions)。
- [文档与代码的不一致](#doc_drift)。

<a id="summary"></a>
## 结论

1. **负责人的「交付后又一轮」没有状态。** `LeadGoal::Done(text)` 同时表示「可以交付」和「交付报告」，交付后再派活时不回到进行中，调度器在子任务完成时拿旧报告交付（TA-01）；在岗与离岗由四处代码分别写，其中一处不转交协作者的提问（TA-02）；第一次交付后停滞检测也不再覆盖负责人（TA-09）。根因是负责人会话的生命周期散在 8 个布尔和 `Option` 字段与两个几乎相同的循环里（TA-27）。
2. **调度器的决定没写进事件。** 解除阻塞、尝试失败后的去向（重试、失败、取消）、取消时只改运行中的任务，这三件事只在内存里决定，恢复和视图各自猜，已经猜得不一样（TA-06、TA-07、TA-29）。
3. **结构化的东西有两条路。** 待用户决定的事项既有 `ask_user` 工具，又从最终回复的「## 需要你决定」切出来；长期事实既有 `remember`，又从「## 建议更新共享资料」切出来（TA-14、TA-15）。这两节已经被交付审查和管家的微信通知消费，按 [ADR：负责人报告用文字](../decisions/20261126-lead_report_in_prose.md)的条件，到了该改成工具的时候。
4. **提示词有矛盾，而且同一规则写了 4 到 6 遍。** 三条 `[Janus]` 通知让协作者写 `blocker`，而 `blocker` 不会让它停下，随后被判「没交结果」（TA-13）；「谁来做决定」在负责人说明和 `ask_user` 描述里各写一份，内容已经不一致（TA-20）；负责人的留言被标成「用户补充的信息，优先考虑」（TA-22）。
5. **视图层另有一套 13 态的 `TaskShown`，字符串当状态用了十几处**（TA-29、TA-31），违反合并前检查第 10 条。

<a id="defects"></a>
## 行为缺陷

<a id="ta_01"></a>
### TA-01 交付后又派活时，子任务一完成就拿旧报告交付（高，已核实，待复现）

- **证据**：调度器的交付条件只有 `finished && st.lead.goal.ended()`（`orchestrator/lifecycle.rs:229`）；交付后编排只调用 `ensure_driver`，不把目标改回 `Working`（`orchestrator/lead_tools.rs:150`）；`LeadGoal::Working` 只在 `goal()` 中设置（`orchestrator/lead.rs:66`）；`deliver` 不检查负责人是否还在一轮中。
- **后果**：用户在交付后让负责人再做一件事，负责人编排了子任务并在 `wait`。子任务完成时 Run 用上一次的报告标为 `Delivered`。这一轮结束后，`turn_after_delivery` 只在 worktree 又有改动或是 `/goal` 一轮时才再交付（`orchestrator/lead.rs:707`），这一轮的结论可能进不了交付卡片；如果是 `/goal` 一轮，会先后交付两次。
- **修复方向**：调度器的交付条件加上「负责人不在一轮中」；结构性修复见 TA-27。

<a id="ta_02"></a>
### TA-02 负责人在交付后的一轮中异常退出，协作者的提问没人转交（高）

- **证据**：提问的去向由 `on_duty = !goal.ended() || in_turn` 决定。`in_turn` 由四处写成 false：首次目标结束（`orchestrator/lead.rs:157`）、`lead_goes_idle`（`orchestrator/lead.rs:214-224`）、提问时发现负责人不在岗（`orchestrator/attempts.rs:474`）、`end_main_session`（`orchestrator/conversation.rs:268-275`）。最后一处不调用 `escalate_open_questions`；`goal()` 中「交付后会话结束」的分支（`orchestrator/lead.rs:158-164`）和 `spawn_conversation` 的结束路径（`orchestrator/conversation.rs:227-238`）也不转交。
- **后果**：协作者在负责人在岗时提问，负责人随后退出。问题既不推给负责人也不转给用户，协作者持有 `Held` 守卫，停滞检测不报，一直卡住。
- **修复方向**：`LeadState` 上只留一个 `set_on_duty(bool)`，离岗时统一转交协作者提问、撤回 `ask_user`。

<a id="ta_03"></a>
### TA-03 残留的 `resume_session` 盖过负责人 `retry` 的选择和新说明（中高）

- **证据**：下一次尝试的会话来源由两份内存状态决定：`RunState.resume_session[task]`（重启或失败时写入，`orchestrator/attempts.rs:99`、`orchestrator/recovery.rs:110`）和 `Task.reopen`。`session_resume` 先取前者（`orchestrator/attempt_session.rs:96`）；`board_cancel` 不清它（`orchestrator/lead_tools.rs:736`）。
- **后果**：任务自动重试后在 Pending 排队，负责人 `cancel` 后用 `session="new"` 带新说明 `retry`，实际仍加载旧会话；`first_prompt` 遇到 `resumed` 提前返回「从中断处继续」（`orchestrator/attempts.rs:943-961`），负责人的 `instructions`、`accept`、`from`、`note` 都没送到，而 `attempt.started` 记着 `reopen`。
- **修复方向**：把重载信息放进 `TaskPhase::Pending { resume }` 或并入 `Reopen`，删掉 `RunState.resume_session`。

<a id="ta_04"></a>
### TA-04 用户在会话里直接结束、Agent 没交结果时，子任务必然失败（高，已核实）

- **证据**：`finished_by_user`（`orchestrator/prompts.rs:407`）造出的结果 `checks` 为空、摘要取回复第一行；`verify_result` 调 `gaps_for`，对每条验收标准报「没有核对第 n 条」（`evidence.rs:344-352`），任务记为失败且不重试。`flow_tests/collaboration.rs:580` 对成功和失败两种结局都算通过。风险文字写死为中文。
- **后果**：用户用「以当前结果结束」收尾，得到的是失败。文档 `run_lifecycle#structured_result` 的描述读起来像能成功。
- **修复方向**：用户结束作为单独的结局，不走验收核对，不从正文造摘要，交给负责人决定接受与否（见[需要用户决定的事项](#decisions)第 4 条）。

<a id="ta_05"></a>
### TA-05 `GOAL_DONE` 确认会替掉已写好的交付报告（中，已核实）

- **证据**：确认提示（`goal_settle.rs:26-28`）要求「第一行写 GOAL_DONE，再给最终总结」，没提说明要求的「## 结论」结构；`lead_report`（`orchestrator/report.rs:16-20`）取最后一条回复，即这条确认；回复只有 `GOAL_DONE` 时 `confirmed` 为空串，被 `filter` 去掉后 `unwrap_or(t)` 把字面的「GOAL_DONE」当摘要。测试 `flow_tests/lead.rs:511` 只覆盖标记后有正文的情况。
- **修复方向**：确认回复没有正文时取确认提示之前的那条回复；提示改为「上一条回复已经是交付报告时只写 GOAL_DONE」。

<a id="ta_06"></a>
### TA-06 解除阻塞不记事件，重启后已开跑的任务恢复成 Blocked（中）

- **证据**：调度器 Blocked → Pending 不发事件（`orchestrator/lifecycle.rs:184`）；恢复取 Succeeded、Failed、Blocked、Skipped、Reopened 中最后一个事件（`orchestrator/recovery.rs:397-414`），只给 Pending 的任务恢复会话（`orchestrator/recovery.rs:424`）；视图只在阻塞它的任务收到 `task.reopened` 时解除（`run_view/state.rs:1157`）。
- **后果**：解除阻塞后开跑的任务遇到重启，被恢复成 Blocked，丢掉会话重载；`amend` 接受了失败的依赖、复审通过等不经 reopen 的路径，视图一直显示阻塞。

<a id="ta_07"></a>
### TA-07 视图把失败的任务显示为已取消，尝试失败一律显示为待开工（中，已核实）

- **证据**：`RunCancelled` 把所有非成功任务设为 Cancelled（`run_view/state.rs:641`），编排器只改运行中的（`orchestrator/attempts.rs:85-86`），`TaskStatus::can_transition_to` 也不允许 Failed → Cancelled；`AttemptFailed` 一律设为 Ready（`run_view/state.rs:854`），而重试、失败还是取消由编排器在锁内决定（`orchestrator/attempts.rs:76-90`），没写进 `attempt.failed`。

<a id="ta_08"></a>
### TA-08 重启后尝试计数偏小，尝试编号复用并覆盖 attempts 行（中，待复现）

- **证据**：运行中派发即 `t.attempts += 1`（`orchestrator/lifecycle.rs:209`）；恢复只数 `attempt.started`（`orchestrator/recovery.rs:345-347`）；会话打不开、启动超时时只有 `attempt.failed`。`start_attempt` 是 `INSERT OR REPLACE`（`db.rs:740`）。
- **后果**：重试预算多给一次；同一编号出现两次失败，按（任务，尝试）聚合的视图把两次尝试混在一起。
- **修复方向**：尝试编号由数据库分配，恢复和运行中用同一来源。

<a id="ta_09"></a>
### TA-09 负责人第一次交付后不再做停滞检测（中）

- **证据**：首次交付时 `run.watch.remove(Lead)`（`orchestrator/lead.rs:497`），之后只有三处调用 `watch_session`（`orchestrator/attempts.rs:257`、`orchestrator/loops.rs:451`、`orchestrator/lead.rs:438`），交付后的各轮都不在其中。文档 `run_lifecycle#watchdog` 写负责人按同样规则检查。

<a id="ta_10"></a>
### TA-10 成功状态和成功序号分两次加锁写入，独立验证的依赖判断有窄竞态（中低）

- **证据**：先 `set_phase(Succeeded)`（`orchestrator/attempts.rs:606`），发事件后另一次加锁写 `last_success_seq`（`orchestrator/attempts.rs:655`）；`accept_result` 同样（`orchestrator/lead_tools.rs:557`、`:575`）。返工后的任务保留旧序号，`DepGate`（`orchestrator/run_state.rs:667`）在窗口内读到旧值，可能放行判定前编排的下游。
- **修复方向**：`TaskPhase::Succeeded { seq }`，先取序号再在同一把锁里转移。

<a id="ta_11"></a>
### TA-11 只在内存里的状态，重启或停放后丢失（中）

| 状态 | 位置 | 丢失后的表现 |
| --- | --- | --- |
| 人工接管 `Control.hold` | `orchestrator/run_state.rs:327`；恢复时不读 `control.taken` | 重启并自动继续后，Agent 不等人，自己接着做 |
| `lead.merge_stop` | `orchestrator/run_state.rs:787`、`orchestrator/actions.rs:258`；`parkable` 不看它（`orchestrator/parking.rs:28-34`） | 停放或重启后，下一次交付把同一个合并问题再交给负责人 |
| `last_verification` | `orchestrator/run_state.rs:706` | 看板不再显示没通过核对的原因；任务 reopen 后也不清空 |
| `goal_active` | 加载会话时假定为 true（`orchestrator/lead.rs:435`） | 实际已结束的目标只能靠 90 秒乘 3 次的确认询问兜底 |

<a id="ta_12"></a>
### TA-12 同一轮先 `submit` 再 `ask`，已交的结果被覆盖（低，待复现）

- **证据**：`Handed` 每个任务只有一个槽（`orchestrator/hand_in.rs:103-130`），`warned` 随之丢失。另外 `asked`、`total_pauses` 是累计计数，报错文字却是「连续 4 轮仍在提问」。

<a id="tools"></a>
## 工具的冗余与矛盾

负责人有 8 个看板工具（`board`、`wait`、`orchestrate`、`reply`、`retry`、`amend`、`cancel`、`ask_user`），协作者有 4 个（`board_post`、`board`、`submit`、`ask`），两边另有团队记忆的 `recall`、`remember` 和 Artifact 工具。

<a id="ta_13"></a>
### TA-13 三条通知让协作者写 `blocker`，与「需要等决定时用 `ask`」矛盾（高）

- **证据**：`board_post` 的说明（`orchestrator/board_tools.rs:245`）和 `teamwork::task_section` 都要求需要负责人决定时用 `ask`；但同改一批文件（`orchestrator/edits.rs:78`）、改了别人负责的文件（`orchestrator/edits.rs:95`）、上游返工（`orchestrator/lead_tools.rs:506`）三条通知都让它写 `blocker`。
- **后果**：协作者写了 `blocker` 后结束这一轮，被提醒「还没交结果」，再不交就算这次尝试失败。
- **改法**：三条通知统一改为「用 `ask` 问负责人」；`board_post` 去掉 `kind=blocker`，只报进展（见[需要用户决定的事项](#decisions)第 5 条）。

<a id="ta_14"></a>
### TA-14 待用户决定的事项有两条路：`ask_user` 和「## 需要你决定」（中）

- **证据**：负责人一轮结束时 `withdraw_lead_questions`（`orchestrator/lead.rs:231-246`）撤回没得到回答的 `ask_user`，负责人只好在正文里再写一遍；「需要你决定」由 `orchestrator/report.rs:163` 从正文按标题切出，已被交付审查（`run_view/review.rs:157`）和管家的微信通知（`steward/team_notes.rs:214`）使用。
- **改法**：交付时由服务端把仍未回答的 `ask_user` 作为交付的待决定事项（不再撤回，改为随交付保留），负责人说明删掉「需要你决定」一节。

<a id="ta_15"></a>
### TA-15 长期事实有两条路：「## 建议更新共享资料」和 `remember`（中）

- **证据**：前者写在负责人说明（`orchestrator/lead.rs:616`），从正文切出（`orchestrator/report.rs:164`）放进 `briefSuggestions`（`orchestrator/lifecycle.rs:571`）；后者是团队记忆工具（`orchestrator/memory/tools.rs:382`）。负责人分不清用哪个。
- **改法**：给负责人一个交付工具字段或 `remember` 的参数来提交共享资料建议，替掉标题解析；两者的区别（工作区共享资料由用户维护，团队记忆由团队维护）写进工具描述，只写一处。

<a id="ta_16"></a>
### TA-16 `amend` 一词两义，由子任务状态隐式决定（低到中）

- **证据**：同一个 `text`，对已完成的子任务是修订后的结论，对没通过验收核对的是接受理由（`orchestrator/lead_tools.rs:715-723`、`orchestrator/board_tools.rs:185-187`）。
- **改法**：加显式的 `accept: true`，与子任务状态不符时拒绝。

<a id="ta_17"></a>
### TA-17 `retry` 与 `orchestrate.continues` 重叠（低）

- **证据**：两者都能回到协作者的原会话，「上下文超过 75% 或不能加载就新开」写了两遍（`orchestrator/board_tools.rs:113`、`:154`）；`retry` 还能改 `instructions` 和 `accept`（`orchestrator/board_tools.rs:165-172`），等于重新定义子任务，和 `note` 的用途重叠。
- **改法**：`retry` 只保留 `session`、`from`、`note`；要改标准的走重新编排。共用规则抽成常量。

<a id="ta_18"></a>
### TA-18 `submit` 的字段重叠，说明与校验不一致（中）

- `checks[].criterion` 要求原样复述验收标准，服务端却按位置对应 `accept[i]`，从不比对，只用于提醒的显示名，显示的是复述版本。建议删掉，由服务端用 `accept[i]` 填。
- 顶层 `evidence` 和 `checks[].evidence` 重叠；不填时服务端自补「最终回复：{id}-a{n}-report.md」（`orchestrator/attempts.rs:540`），只有中文，且第二轮起报告文件名带 `-r{round}`，补的那条指向第一轮。建议删掉自动补写，顶层字段改为可选的「其他证据」或删除。
- 说明（`orchestrator/board_tools.rs:271`）和 `board_mcp.md` 都说验证任务必填 `verdict`，`gaps_for` 却不检查，由 `effective_verdict` 推导；`inconclusive` 推导不出来（见[需要用户决定的事项](#decisions)第 3 条）。
- `handoff` 被截到 1200 字（`HANDOFF_LIMIT`），schema 没写 `maxLength`。

<a id="ta_19"></a>
### TA-19 「派活之后」按整个 Run 算，交付后和合并冲突交还时也报越界（中）

- **证据**：看板上有子任务后，负责人改任何文件都记 `lead.edited`（`orchestrator/edits.rs:116`）并推送「没有经过任何子任务的验收」（`orchestrator/board_entries.rs:334`），交付后同样成立；合并失败的交还提示（`orchestrator/prompts.rs:488` 起）要负责人自己解决冲突（这条路径触发越界报告是推断）。`lead_tools_after_plan`（`traces.rs:62`）从不清空，「调用了资源库工具」在之后每次交付里重复出现（`orchestrator/lifecycle.rs:534`）。
- **改法**：「派活之后」按一轮算，交付时清零；交还合并冲突的那一轮不算。

<a id="prompts"></a>
## 提示词编排

### 负责人收到的文字

| 文字 | 来源 | 什么时候发 | 大约大小 |
| --- | --- | --- | --- |
| 负责人说明（系统层，含工作目录、提交规则、共享资料、图片） | `goal_brief`（`orchestrator/lead.rs:581`） | 新开会话 | 中文约 1350 字，另加共享资料 |
| 恢复说明（系统层） | `resume_brief`（`orchestrator/resume.rs:134`） | 重启或中断后新开会话 | 约 150 字，另加看板和最近对话 |
| 团队记忆一节 | `memory_section` | 新开会话 | 约 60 字 |
| 数字员工的指令 | `standing_instructions`（`orchestrator/prompts.rs:9`） | 新开会话 | 不定 |
| 留言 | `notes_text`（`orchestrator/messages.rs:478`） | 新开会话 | 不定 |
| `/goal <目标>` | `goal_condition`（`orchestrator/lead.rs:707`） | 开始 | 最多 3800 字 |
| 恢复提示 | `resume_prompt`（`orchestrator/resume.rs:184`） | 原会话加载成功 | 约 120 字，另加看板 |
| MCP initialize 简介 | `Caller::instructions`（`orchestrator/board.rs:95`） | 连接 MCP | 约 400 字 |
| 工具描述 | `LeadTool::definition`、记忆、Artifact | 加载工具 | 约 3900 字 |
| `wait` 返回、看板推送 | `board_wait_inner`、`push_board`（`orchestrator/lead.rs:303`） | 每次调用；有需要处理的事件后 2 秒合并推送 | 每个完成的子任务约 300 到 600 字 |
| 目标确认 | `goal_settle::ask` | 安静 90 秒后，最多 3 次 | 约 150 字 |
| 排队消息加目标原文 | `orchestrator/lead.rs:474` | 交付前用户发消息 | 消息加目标 |
| 交还会话 | `resume_after_hold`（`orchestrator/resume.rs:215`） | 用户接管后交还 | 40 字加目标原文 |
| 合并目标变了、合并冲突交还 | `merge_target_note`、`merge_handback`（`orchestrator/prompts.rs:155`、`:488`） | 用户改合并目标；交付时合并失败 | 约 80 字；约 400 字 |
| 撤回消息说明、Artifact 意见 | `after_retract`、`artifact_feedback` | 用户撤回已读消息；在 Artifact 上写意见 | 约 50 字加原文 |
| 「[负责人改了文件]」「[负责人用了资源库工具]」 | `lead_entry`（`orchestrator/board_entries.rs:330-345`） | 派活后改文件或调用资源库工具 | 约 60 字 |

### 协作者收到的文字

| 文字 | 来源 | 什么时候发 | 大约大小 |
| --- | --- | --- | --- |
| 协作者约定、团队记忆、数字员工的指令 | `collaborator_rules`、`memory_section`、`standing_instructions` | 会话打开时进系统层，续接不重发 | 约 400 字加指令 |
| MCP 简介与工具描述 | `Caller::instructions(Member)`、`MemberTool::definition` 等 | 连接与加载工具 | 约 2400 字 |
| 子任务提示（说明、标准、负责的文件、worktree 说明、上游结果与交接、同时在跑的任务、上次失败原因） | `task_prompt`、`teamwork::task_section`、`workdir_note`、`upstream_entry`、`last_failure` | 新会话第一轮 | 150 字起，每个上游最多约 2000 字 |
| 验证任务另附 | `task_section`、`FilesSince::for_verifier` | 验证者第一轮 | 250 字起加清单 |
| 返工、复审、负责人说明 | `Review::section`、`reopen_section`、`continued_prompt` | 负责人 `retry` | 100 到 300 字 |
| 续接或恢复 | `first_prompt` 的 followup、resumed 分支 | `continues` 加载成功；重启或失败后续跑 | 60 到 350 字 |
| 没交结果的提醒 | `work_until_result`（`orchestrator/attempts.rs:401`） | 一轮结束没交，每次尝试一次 | 约 70 字 |
| `submit` 退回、收下、有没达到的标准 | `board_submit` | 交结果时 | 15 到 60 字加清单 |
| `ask` 的回复、问题的回答 | `board_ask`、`ask_lead` | 提问后、负责人或用户回答后 | 30 到 60 字加回答 |
| 运行中的 `[Janus]` 通知 | `record_edits`、`record_lead_edits`、`tell_takers` | 改了同一批文件、负责范围冲突、上游返工或修订 | 每条约 30 到 80 字 |
| 负责人的回复 | `board_reply` | 插进运行中的一轮，或存成留言 | 「负责人：」加内容 |

<a id="ta_20"></a>
### TA-20 同一规则写 2 到 6 遍，已有副本互相不一致（中）

- 负责人一侧：「谁来做决定」在说明（`orchestrator/lead.rs:620-622`，列凭据、花费、外部资源、工作目录之外）和 `ask_user` 描述（`orchestrator/board_tools.rs:209`，列账号或付费资源、不可逆）各一份，内容不同；推送机制写 3 遍（`orchestrator/lead.rs:607`、`orchestrator/board_tools.rs:125`、`orchestrator/lead.rs:305`）；「没达到标准时提醒一次」写 4 遍（`orchestrator/lead.rs:609`、`orchestrator/board_tools.rs:101`、`:179`、`orchestrator/board_entries.rs:218`）；「验证没通过时用 `retry` 并填 `from`」写 4 遍（`orchestrator/board_tools.rs:113`、`:158`、`:179`、`orchestrator/board_entries.rs:463`）；「一个协作者一次只做一个子任务」写 2 遍。
- 协作者一侧：「交了以后结束这一轮」写 4 遍，「提问后结束这一轮」写 5 遍，「逐条按验收标准回报」写 6 遍，`verdict` 三个取值的解释写 3 遍；「文件没变，证据仍然有效」在系统层对所有协作者说，实际只有验证者会遇到，且验证者那段已经说过。
- **改法**：每条机制只留一处：工具的用法写在工具描述，流程写在说明，工具返回只写结果本身（「已收下」）。

<a id="ta_21"></a>
### TA-21 注入的说明超出协作机制，数字员工的指令又写了协作机制（中）

- 协作者一侧的做事方法：复审「先核对上一轮的问题，再查返工影响」（`orchestrator/prompts.rs:255`）、带验证意见返工「同意就改，不同意不要硬改」（`orchestrator/prompts.rs:338`）、`workdir_note` 的「改了依赖就重新安装」、失败后「请避开同样的问题」、「最多尝试 N 次」。
- 负责人说明点名了 `janus.publish_artifact`（`orchestrator/lead.rs:615`），和 `goal_mode#lead_brief`「说明里不列工具」矛盾；用法另在 `orchestrator/artifacts.rs:31`、`:48` 各写一份。
- 反方向：默认负责人角色 `backend/roles/zhang-yiming.md:14` 写了「一旦派出子任务，你就只做管理，不再自己改文件，子任务做不下去时也不自己接手」，这是负责人说明（`orchestrator/lead.rs:605-606`）已有的协作机制；`:28` 的交付前核对、`:30` 的交付摘要结构也和说明重叠。这违反 `backend/roles/recruiter.md:27` 自己定的「不要写 Janus 已经提供的协作机制」。
- **改法**：方法类句子挪进对应数字员工的指令或删除；`zhang-yiming.md` 删去协作机制部分；说明里用「给人读的报告发布成 Artifact」代替工具名。

<a id="ta_22"></a>
### TA-22 所有留言都标成「用户补充的信息，优先考虑」（中）

- **证据**：`notes_text`（`orchestrator/messages.rs:478-483`）不分来源。留言有三种来源：负责人 `reply` 一个没在跑的子任务（`orchestrator/lead_tools.rs:296-299`）、回合之间才到的 `[Janus]` 通知、用户本人。
- **改法**：Note 记作者（枚举：用户、负责人、Janus），按作者选标题。

<a id="ta_23"></a>
### TA-23 失败续跑不分原因，续跑提示可能缺上游变化（中）

- 一轮结束没交结果先提醒一次，仍不交就算尝试失败，随后 `attempt_failed` 回原会话续跑，提示是「从中断的地方继续」，`reminded` 重新计数；提问超过 4 轮的失败走同一条路。默认最多 2 次尝试，一个不交结果的 Agent 被提醒 2 次、续跑 1 次。
- **改法**：失败分类型：进程或 ACP 出错才自动续跑；不交结果、问太多轮直接交给负责人。
- 未核实：失败后续跑的提示只带留言，不带上游的新结果或修订；`tell_takers` 只通知正在跑的任务，处于两次尝试之间的任务可能漏掉上游修订。

<a id="ta_24"></a>
### TA-24 目标原文重复发送（低）

交付前用户每发一条消息都附完整目标（`orchestrator/lead.rs:474-477`），`resume_after_hold`（`orchestrator/resume.rs:226`）也一样。目标最长 3800 字，负责人已持有 `/goal`。改为一句「继续推进目标」。

<a id="ta_25"></a>
### TA-25 从回复正文解析的地方（中）

| 位置 | 解析什么 | 处理 |
| --- | --- | --- |
| `orchestrator/report.rs:160-164` | 结论、需要你决定、建议更新共享资料 | 结论保留为文字（ADR 已接受）；后两项见 TA-14、TA-15 |
| `goal_settle.rs:36` | `GOAL_DONE` 标记 | ADR 已接受；修 TA-05 |
| `orchestrator/prompts.rs:409` | 用户结束时取回复第一行当摘要 | 见 TA-04，删除 |
| `orchestrator/lead.rs:713`、`orchestrator/conversation.rs:183` | `goal_refused` 用子串匹配适配器的英文报错 | 改用 ACP 错误码或 `stopReason` |

<a id="ta_26"></a>
### TA-26 看板消息的注释写「只陈述事实」，内容带操作指示（低）

`orchestrator/board_entries.rs:145-146` 注释为「Entries state facts」，但 `:134`、`:173`、`:194`、`:202`、`:254`、`:463` 带「用 `janus.reply`」「返工用 `retry`」等指示，其中与工具描述重复的删除，带具体 id 的保留并改注释。

<a id="implicit_state"></a>
## 隐式状态机

<a id="ta_27"></a>
### TA-27 负责人会话的生命周期是一组布尔和 `Option`（高，结构性）

- **现状**：`LeadState` 有 `goal`、`goal_active`、`in_turn`、`waiting`、`session`、`parked`、`idle_since`、`merge_stop`（`orchestrator/run_state.rs:762-788`），另加 `driving.active()`、`lead_goal` 的局部变量 `delivered`、`push_loop` 的退出条件（`goal.ended() && session.is_none()`）。可以表示 `parked && in_turn`、`waiting && session == None`、`delivered = true` 而 `goal == Working` 这类不可能组合。
- **转移分散**：交付后的对话由 `lead_goal` 的循环（`orchestrator/lead.rs:441-526`）和 `spawn_conversation`（`orchestrator/conversation.rs:169-224`）各写一份，细节不同：`/goal` 被拒时前者报错、后者只记提示；接管判断只在后者对非对话 Run 生效。这也违反合并前检查第 8 条。
- **目标模型**：两个正交的枚举，都由 `LeadState` 独占修改：

  ```rust
  enum LeadPhase { Pursuing, Delivered { report: String }, Round { since_seq: i64 }, Failed(String) }
  enum LeadSession { Opening, InTurn { follow_goal: bool }, Waiting, Idle { since: Instant }, Parking, Closed }
  ```

  调度器的交付条件是「`LeadPhase` 不在 `Round`」，报告只在一轮结束时写入；停滞检测随 `InTurn` 进出（TA-09）；两个循环合并。

<a id="ta_28"></a>
### TA-28 在岗与离岗由四处代码分别写（高）

见 TA-02。目标：`LeadState::set_on_duty(bool)` 是唯一入口，离岗时转交协作者提问、撤回或保留 `ask_user`（随 TA-14 的决定）。

<a id="ta_29"></a>
### TA-29 任务状态有三处推导，视图另有 13 态的 `TaskShown`（中）

- **现状**：编排器内存的 `TaskPhase`（`orchestrator/run_state.rs:402`）、恢复时扫事件（`orchestrator/recovery.rs:398-418`）、视图的 `TaskShown`（`run_view/state.rs:12-55`，转移散在约 20 个分支，`:636-875`、`:1140-1197`）。`Verifying`、`VerificationFailed` 既不在 `is_busy` 也不在 `is_waiting_to_start`（`run_view/state.rs:42-49`），成员行掉到兜底文字。有效判定由编排器写进 `task.succeeded`（`orchestrator/attempts.rs:644`），视图在 `evidence.rs:176` 又算一遍，而 `accept_result`（`orchestrator/lead_tools.rs:561`）不写判定。
- **目标**：调度器的每次任务状态变化都有事件（`task.unblocked`、`attempt.failed` 带 `next`、取消只记运行中的任务）；恢复和视图用同一个「事件到 `TaskStatus`」的函数；视图是「调度器状态加显示层叠加态」，用 `TaskStatus::can_transition_to` 断言；所有成功路径都写判定，视图只读不算。

<a id="ta_30"></a>
### TA-30 「负责人这一轮」和「能不能验收」各算两遍（中）

- `RunState.lead_turn`（`run_view/state.rs:582`，交付时强制 idle）和 `SessionFold.turns["lead"]`（`run_view/sessions.rs:118-124`，交付时不重置）是两份折叠，审阅阶段读前者、输入框读后者；`leadTurn` 发给客户端，Mac 只解码不用，Web 不用。
- 审阅阶段（`run_view/review.rs:119-150`）用事件折叠，「验收」按钮（`orchestrator/actions.rs:692-702` 的 `facts_in`）读内存，可能出现「等你验收」但按钮不可点。
- `Hold { Agent, Person, Finish }` 在视图被压成 `SessionTurn { person, idle }`，`Finish` 不改变状态（`run_view/state.rs:101`）。
- **目标**：负责人一轮只留一份按 `SessionTarget` 分键的折叠；`Review` 带上由同一函数算出的 `accept: { ok, why }`；删掉无人使用的 `leadTurn`。

<a id="ta_31"></a>
### TA-31 用字符串表示已有枚举的状态（中，违反合并前检查第 10 条）

| 字符串 | 位置 | 已有或应有的枚举 |
| --- | --- | --- |
| `MsgView.delivery`（`"pending"` 等） | `run_view/state.rs:369`、`:1024`，`run_view.rs:616`，`run_view/aside.rs:371`，`run_view/turns.rs:59`、`:119`、`:123` | `messages::Delivery`（现为 `pub(super)`）；认不出的值让消息静默不显示 |
| `channel`（`"fix"`、`"followup"`、`"system"`、`"instructions"`、`"history"`、`"board"`） | `run_view/state.rs:868`、`run_view/sessions.rs:103`、`run_view/turns.rs:49-53` | `PromptChannel`（后三个值不在枚举里，来源待查） |
| `ReopenReason` | `run_view/feed.rs:318`、`:337` | `ReopenReason` |
| `verdict` | `run_view.rs:611`、`run_view/state.rs:288`、`run_view/feed.rs:279`、`orchestrator/board_entries.rs:42` | `Verdict` |
| `acceptedBy == "lead"`、`via != "lead"` | `run_view/state.rs:1183`、`run_view/feed.rs:283`、`orchestrator/board_entries.rs:45` | 新枚举 |
| `turn == "idle"` | 写：`orchestrator/conversation.rs:143`、`orchestrator/messages.rs:167`、`orchestrator/lead.rs:510`、`:748`；读：`run_view/state.rs:103`、`:974`、`run_view/sessions.rs:92` | 新枚举 |
| 工具名 `"janus.wait"` 决定 `AgentPhase` | `run_view/state.rs:708`、`:712` | 事件带类型化字段 |
| `agent == "lead"` 判断负责人 | `orchestrator/messages.rs:228`、`orchestrator/actions.rs:412`、`orchestrator/recovery.rs:470` | `Member.lead` 字段已存在 |
| `InboxEntry.kind: String` 混装三类值 | `run_view/inbox.rs:33` | `InboxKind` |

<a id="ta_32"></a>
### TA-32 从键、id 或数据形状读出归属和阶段（中）

- 交付的 evidence 写成 `"T1：…"`（`orchestrator/lifecycle.rs:470`），视图拆开取任务 id（`run_view/state.rs:1233-1246`）；同处的 risks 已带 `task` 字段。改为字段，旧数据加迁移（合并前检查第 11 条）。
- 收件箱的 kind 由 `what.split('-').next()` 从 `"delivered-2"` 截出（`run_view/inbox.rs:113`）。
- 「出了队但没装配好」由 `config["team"].is_null()` 判断（`orchestrator/actions.rs:661`）。
- 交付时「这一轮包含哪些任务」由「上次交付之后带 `task` 的任意事件」推出（`orchestrator/lifecycle.rs:441`），停滞提醒和留言也会把旧任务算进来。

<a id="ta_33"></a>
### TA-33 派发槽位由多份集合拼算（低）

槽位数 = 数据库中运行中的目标 Run − 内存中暂停的 Run − `continuing` + `continuing`（`orchestrator/queue.rs:203-208`），`fresh`、`continuing` 是 `App` 上的两个 `HashSet`（`orchestrator.rs:251`、`:255`）。配合 TA-32 第 3 条，给 `Planning` 加一个写进 `runs` 表的装配子状态。

<a id="ta_34"></a>
### TA-34 macOS 客户端里的规则（低，违反「客户端只展示」）

- 收件箱颜色按 kind 字符串和 `canWait` 自定（`frontend/macos/Sources/Janus/UI/InboxView.swift:91-98`），服务端给工作区行算的 tone（`orchestrator/views.rs:466-467`）规则不同；图标同理（`Core/Inbox.swift:49-59`）。
- 哪些阶段显示完整审阅（`Core/Review.swift:78`）；`ReviewStage(served:)` 遇到未知值静默当成 `.stopped`（`Core/Review.swift:108`）。
- `MergeState.waitsOnPerson`（`Core/Review.swift:26`）与服务端 `ReviewStage::Blocked` 是同一规则的两份实现。
- `kind == "session"` 决定指向哪个会话（`Core/RunState.swift:241-251`）；计划步骤完成数在客户端数（`UI/Run/SessionParts.swift:12`）；工具调用预览按事件形状推出会话键（`UI/Run/ChatItem.swift:127`）。

<a id="code"></a>
## 代码重复与死代码

<a id="ta_35"></a>
### TA-35 同一流程写了多份（低，合并前检查第 8 条）

- 子任务结果两套渲染：`succeeded_entry`（`orchestrator/board_entries.rs:352-505`）和 `task_detail`（`orchestrator/board_views.rs:13-272`），「证据方法」「提醒（不影响是否通过）」各写一份，冲突消息措辞不同。
- 「找子任务，找不到报 `no_task`」在 `reply`、`retry`、`amend`、`cancel` 各一份；字符串数组去空白三份（`orchestrator/board_tools.rs:424`、`orchestrator/lead_tools.rs:325`、`:766`）；依赖环检查两处（`orchestrator/board_tools.rs:476-494`、`teamwork.rs:148-160`）。
- 「越权编辑覆盖同组共享编辑」在 `orchestrator/board.rs:378-387` 和 `run_view/turns.rs:100-114` 各实现一遍。
- `gaps_for` 在 `board_submit` 和 `verify_result` 各跑一遍，第二遍只多查「自认没达到」和 TA-04 那条绕过 `submit` 的路径。

<a id="ta_36"></a>
### TA-36 死代码和过时注释（低，合并前检查第 7 条）

- `lead_summary`（`orchestrator/report.rs:111`）只是 `trim()`，一处调用；`orchestrator/lead.rs:379` 的 `(String::new(), BrokeOff::Restart)` 是占位绑定。
- `collaborator_rules` 的注释说「没有系统层的 Agent 在第一条提示末尾收到」，但 `InstructionChannel` 只有 System 和 Developer。
- `VerificationFailed` 的注释说「验证命令失败」，Janus 已不运行验证命令。
- `edits.rs` 的 `notify` 用未登记的 id 发 `Steer::Message`，回合恰好结束时可能排队多出一轮（待复现）。
- 拆分提议的计数靠扫事件 `has_split_request_since`（`orchestrator/attempts.rs:810`），可改为 `Handed::Question` 带 `split` 标记。

<a id="plan"></a>
## 改进计划

六个阶段按依赖排序。每一项一个提交（合并前检查第 3 条），提交说明写明跑了哪些测试（第 12 条）。阶段 1 先于其他阶段，因为按第 6 条，已知的高影响问题排在新改动前面。

### 阶段 0：复现

为 TA-01、TA-02、TA-03、TA-04、TA-05、TA-08、TA-12 各写一条会失败的流程测试（`orchestrator/flow_tests/`），先确认问题存在。待复现的条目如果测试通过，在本报告的跟进记录中注明不成立。

### 阶段 1：修行为缺陷

| 项 | 改动 | 验收 |
| --- | --- | --- |
| TA-01 | 调度器的交付条件加「负责人不在一轮中」；交付后编排时目标进入「一轮中」 | 交付后编排、子任务完成时负责人仍在 `wait`：Run 不交付，这一轮结束后用新报告交付一次 |
| TA-02 | `set_on_duty(false)` 作为唯一的离岗入口，`end_main_session` 和两个结束分支都走它 | 交付后一轮中协作者提问、负责人进程退出：问题转给用户 |
| TA-03 | 删除 `RunState.resume_session`，重载信息并入 `TaskPhase::Pending` | 自动重试排队时 `cancel` 再 `retry(session="new")`：新会话收到新说明 |
| TA-04 | 用户结束成为单独结局，不走 `gaps_for` | 用户以当前结果结束、Agent 没交：任务不是失败，负责人在看板上看到并决定 |
| TA-05 | 确认回复无正文时取前一条回复；改确认提示 | 只回 `GOAL_DONE`：交付摘要是前一条报告 |
| TA-13 | 三条通知改用 `ask`；按决定处理 `kind=blocker` | 改了别人负责的文件后按通知操作：子任务停下等负责人，不被判没交结果 |

### 阶段 2：调度器的决定写进事件

- 新增或扩充事件：`task.unblocked`、`attempt.failed` 的 `next: retry | failed | cancelled`、取消时逐个记录被取消的任务（TA-06、TA-07）。
- 尝试编号由数据库分配，恢复与运行中同源（TA-08）。
- 所有成功路径写有效判定；交付 evidence 带 `task` 字段并加迁移（TA-29、TA-32 第 1 条）。
- 恢复和视图共用一个「事件到 `TaskStatus`」的函数，视图 `TaskShown` 改为镜像加叠加态（TA-29）。
- 验收：回放到任一事件，视图的任务状态与当时调度器的状态一致；解除阻塞后中断再恢复，任务从原会话续接。

### 阶段 3：负责人状态显式化

- 引入 `LeadPhase` 与 `LeadSession`（TA-27），由 `LeadState` 独占修改；合并 `lead_goal` 与 `spawn_conversation` 的循环。
- 停滞检测随 `InTurn` 进出（TA-09）；`TaskPhase::Succeeded { seq }`（TA-10）。
- 「派活之后」按一轮计，交付时清零，`lead_tools_after_plan` 一并清零（TA-19）。
- TA-11：`merge_stop` 从最后一次交付的 `merge.state` 推出；`last_verification` 从事件推出；接管状态按决定处理。
- 验收：新增架构测试，禁止在 `LeadState` 之外直接写 `in_turn`、`goal` 等字段（合并前检查说明：能对着源码核对的约定在 `backend/tests/architecture.rs` 加测试）。

### 阶段 4：工具收敛

- TA-14、TA-15：按决定收掉「需要你决定」「建议更新共享资料」两节的正文解析。
- TA-16：`amend` 加 `accept`。TA-17：`retry` 去掉 `instructions`、`accept`。
- TA-18：删 `checks[].criterion` 与 evidence 自动补写；`verdict` 按决定定为必填或从说明删掉「必填」；`handoff` schema 写上长度上限。
- TA-12：结果和提问分槽，或规定交了结果后不能再 `ask`。
- 改了工具参数会影响已有 Run 的回放和恢复，每项检查旧事件是否仍能读；改了存储的加迁移。

### 阶段 5：提示词瘦身

- TA-20：建一张「机制 → 唯一出处」表，按表删重复；`ask_user` 描述与说明的决定标准合成一份。
- TA-21：方法类句子挪进数字员工指令或删除；`backend/roles/zhang-yiming.md` 删协作机制；说明不点名工具。
- TA-22：Note 带作者枚举。TA-23：失败分类型。TA-24：不再重发目标原文。TA-25：`goal_refused` 改用结构化错误。TA-26：改注释并删重复指示。
- 验收：负责人说明与协作者约定的字数各减少（以改动前后的实测为准，不预设目标数字）；跑一次完整 `just e2e` 和一个真实 Agent 的目标 Run，对照改动前的协作行为没有退化。

### 阶段 6：类型化与客户端

- TA-31 的字符串改为枚举，在读事件时解析一次；`InboxKind`、`turn`、`acceptedBy` 新建枚举。
- TA-30：负责人一轮只留一份折叠，`Review` 带 `accept`，删 `leadTurn`。
- TA-32 其余条目、TA-33 的装配子状态。
- TA-34：tone、symbol、`review.full`、合并状态语气改为服务端字段；未知的 `ReviewStage` 不再静默当成 `.stopped`。
- TA-35、TA-36：提取共用函数，删死代码，修注释。

<a id="decisions"></a>
## 需要用户决定的事项

1. **待用户决定的事项（TA-14）**：一轮结束时未回答的 `ask_user` 由服务端随交付保留为待决定事项（建议），还是新增一个交付工具让负责人显式列出？
2. **共享资料建议（TA-15）**：给 `remember` 加一个「建议写进共享资料」参数（建议），还是保留标题解析、只在说明里划清和 `remember` 的边界？
3. **验证任务的 `verdict`（TA-18）**：定为必填（建议，`inconclusive` 推导不出来），还是保持推导并改说明？
4. **用户直接结束、Agent 没交结果（TA-04）**：交给负责人决定接受与否（建议），还是视为用户已接受、直接记为完成？
5. **`board_post` 的 `kind=blocker`（TA-13）**：去掉（建议，需要等的都用 `ask`），还是保留为「不需要停下的阻塞报告」？
6. **人工接管在重启后（TA-11）**：从 `control.taken` 恢复，还是明确接受重启后丢失并写进文档？

<a id="doc_drift"></a>
## 文档与代码的不一致

本次只读，未修改，跟进时一并处理：

- `domains/20261031-run_lifecycle.md#structured_result`：用户直接结束、没交结果时的描述与实际结果不符（TA-04）。
- `domains/20261031-run_lifecycle.md#watchdog`：写负责人按同样规则检查停滞，第一次交付后实际不检查（TA-09）。
- `domains/20261031-run_lifecycle.md#recovery`：没写解除阻塞后中断的任务会被恢复成 Blocked（TA-06）。
- `interfaces/20261031-board_mcp.md` 的 `submit` 字段表把 `verdict` 写成验证任务必填，与代码不符（TA-18）。
- `domains/20261031-goal_mode.md#lead_brief`「说明里不列工具」与 `orchestrator/lead.rs:615` 矛盾（TA-21）。
- `domains/20261119-collaboration_roles.md` 开头只提到 `recall`、`remember`，漏了负责人和协作者都有的 Artifact 工具。
