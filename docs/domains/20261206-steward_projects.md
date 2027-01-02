# 管家的跟进与转交

管家记下用户要跟进的事，并把用户交代的事转交出去：用户点名了 Agent 或团队，就直接派给它；没点名，项目里的事交给那里的项目主控，不属于项目的交给一个 Agent。它自己不动手，动静由 Janus 写回管家的对话。

项目、对话和任务的模型见[决策：项目、数字员工和对话](../decisions/20261223-projects_and_employees.md)。为什么这样转交见[决策：管家把事转交出去](../decisions/20261223-steward_handoff.md)，边界见[安全边界：管家](../operations/20261206-security_steward.md)。

```mermaid
flowchart LR
  用户 -->|说一句话| 管家
  管家 -->|写草稿| 草稿
  草稿 -->|用户派出，没点名| 对话["和主控的对话，或和 Agent 的临时对话"]
  草稿 -->|用户派出，点了名| 做事的["Agent 或团队"]
  管家 -.->|项目设成直接开工，不写草稿| 对话 & 做事的
  对话 -->|主控派出| 做事的
  用户 -->|从跟进页交出，可选任何人| 做事的
  对话 & 做事的 -->|Janus 按模板写回| 管家的对话
```

<a id="follow_ups"></a>
## 跟进

跟进是用户要跟进的事：答应别人的，别人在等的，有截止时间的（[`follow_ups.rs`](../../backend/crates/janus-steward/src/follow_ups.rs)）。管家记，Janus [整理项目记忆](20261123-project_memory.md#consolidation_follow_up)时也记，两边用同一个入口去重。

- **管家维护它们是真的**：做完了、不再需要的关掉，内容变了的改，都要写依据，都能撤销。交出去还没结束的不能改。
- **用户处理过的就此了结**：完成、忽略、删除之后不再提醒，管家也不再记同一句话。忽略的在「处理过的」里留 30 天，能重新打开；删掉的马上从列表里消失，在库里留一行，就是为了不再记。
- **忽略和删除按批做，也按批撤销**（[`settling.rs`](../../backend/crates/janus-steward/src/settling.rs)），单条是只有一条的一批，不影响已经交出去的活。撤销把每条放回原来的状态。能撤销的记录只在内存里，重启后没有：它是给刚做错的人用的，不值得为它存数据。
- 用户和管家同时处理一条时，后到的不覆盖先到的。一批里有的刚变过，就跳过它，其余照做，并说明动了几条；撤销也这样。
- 用户在跟进页上交出去：选项目和谁来做，先看过、可以改目标。这是用户自己的操作，不看管家的设置，可以交给任何人，选了项目时默认是主控。**一条只交一次**，那个任务或对话停止、失败或删掉之后才能再交（[`Steward::send_follow_up`](../../backend/crates/janus-steward/src/follow_ups.rs)）。

<a id="teams"></a>
## 派活

管家的协作工具是和主控共用定义的 `dispatch`、`send`、`status`、`stop`，只多几句它自己的说明（[`projects/prompt.rs`](../../backend/crates/janus-steward/src/projects/prompt.rs)）。

- **管家看得到所有项目**，包括它们的任务、值班和对话，状态取收件箱和列表已经算好的结果（[`projects/overview.rs`](../../backend/crates/janus-steward/src/projects/overview.rs)）。问一个项目时，主控的对话连同它派出的活、其他任务和单人对话一起给，各带最后的结论（[`projects/one_project.rs`](../../backend/crates/janus-steward/src/projects/one_project.rs)）。概况末尾还有 [Janus 自身的状况](20261202-steward.md#health)。
- **任何一个任务或对话都能看进去**，不管是谁开的：先给骨架，再按编号展开（[`projects/status.rs`](../../backend/crates/janus-steward/src/projects/status.rs)）。直接读事件日志，和「Agent 会话」信息源无关，只给前台，见[边界](../operations/20261206-security_steward.md#steward_reads)。
- **用户点了名就直接派，没点名就交给那里默认接活的**：项目里是主控，临时对话是默认的 Agent（[`Steward::goes_to`](../../backend/crates/janus-steward/src/projects/who.rs)）。只能点 Agent 或团队，团队要在项目里做。主控按身份认，改名不影响；用不了时说明原因和去哪里处理，不换别人。
- **点名派出的活归管家管**：结果送回管家，补要求、返工、停下和合并由它转达。主控看得到这件活和它的状态，数据取 [`RecordsDb::handed_out_in`](../../backend/crates/janus-kernel/src/records/mod.rs)。
- **管家只说要什么**，不定做法、拆分和规模。交出去之前先看这个项目里相关的活，写进背景；给同一件事补充要求，说给已经开着的那个对话，不另开。
- **只有回答用户一句话的那一轮能派活和推进**，写简报的一轮和后台都不行。一句话可以派给点到的几个，在一个项目里同一个对象只派一次。文件夹不是 Git 仓库时一次只做一件（[`Steward::room_for`](../../backend/crates/janus-steward/src/projects/drafts.rs)）。
- **先写成草稿，等用户派出**（[`Steward::dispatch`](../../backend/crates/janus-steward/src/projects/drafts.rs)）。用户在应用里点，或在对话里回「派N」「不派N」；只说「好」时，要只有一份草稿等着、是为他上一句话写的，而且管家没有另外问什么，才算答应（[`draft_meant`](../../backend/crates/janus-steward/src/projects/drafts.rs)）。Janus 在唤醒模型之前认出这些话，模型没有确认草稿的工具。草稿一天后作废，用户派出前能改目标、项目和交给谁；说了不派，作废之前还能放回来，除非那条消息后来已经交给过同一个对象。换了项目时，原来交给主控的跟着变，点了名的要用户重新选。
- **目标里的原话由 Janus 抄写**，和管家写的诉求、它查到的背景分开标明，冲突时以原话为准（[`goal_text`](../../backend/crates/janus-steward/src/projects/drafts.rs)）。
- **不会开两次**：先记下将要用的编号再开，中途退出时按编号查有没有开成（[`Steward::settle_sending_drafts`](../../backend/crates/janus-steward/src/projects/drafts.rs)）。

<a id="auto_dispatch"></a>
**让管家直接开工**：每个项目一个开关，默认关。打开后，管家在这个项目派的活不等确认就开始，其余规则都不变。开不开由服务端看设置，不看模型说了什么；只在应用里改，因为风险只在那里说明，`janus` 命令行不提供。临时对话不属于任何项目，始终先写草稿。没能开成时退回草稿，并如实告诉用户。

<a id="moving_on"></a>
### 推进和写回

- **推进**：`send` 转话、回复请求、让失败或中断的接着做、叫值班现在开工，`stop` 停下（[`projects/runs.rs`](../../backend/crates/janus-steward/src/projects/runs.rs)）。对所有项目的任务和管家开的对话有效。用户自己开的对话、值班和整理的会话只能看。
- 停下对话只停这一轮，它派出去的活不跟着停，还在做的列在返回里；没交付的团队任务停下就结束，交付后在返工的只停这次返工，交付过的结果不变。
- **回复请求（#N）要用户点到它**：这一句话之前用户已经看得到，话里写着 #N；只剩一项开着时，含着答案的短回复也算。否则任务写进对话的一句「用户已同意」就能借用户随口的话批准自己（[`reply_holds`](../../backend/crates/janus-steward/src/projects/runs.rs)）。
- **送出去的是选项全文，不是字母**。审批必须选一项；表单不替用户填，只能转达「不填」。
- 没有工具的：改设置和凭据、删除、合并团队没合并的交付。
- **动静由 Janus 按模板写，不唤醒模型**，每件只写一次并编号（[`projects/messages.rs`](../../backend/crates/janus-steward/src/projects/messages.rs)）。管家派出的任务全部写，只有它自己停下的不写，停下的那一行已经在它的回答下面；用户自己提的任务只写等用户的、失败的和卡住的。团队交付后，每一轮用完额度都写；交付前只在开始等额度时写一次。停机时错过的从事件日志补，几件合成一条。
- 这些消息在管家的上下文里标明是 Janus 转述的，不是用户说的。凡是对方自己写的，每一行带 `>`，里面转述的「用户说」不算（[`quoted`](../../backend/crates/janus-model/src/quote.rs)）。
- 从聊天应用里派的活，动静也发到[接收主动提醒的渠道](20261206-steward_channels.md#channels_outbox)；不是管家派出的任务，连着渠道时也发。在应用里派的只写在应用里。「全文在电脑上」这类话只发到聊天应用，应用里直接给打开的按钮。

<a id="chats"></a>
### 对话

- 在项目里直接在项目的文件夹做，不写项目就在自己的新目录里做。管家只能指项目，不能写文件夹的路径。
- 临时对话没点名时，用用户上次对话的 Agent 和设置。
- 每答完一轮，把 Agent 最后说的话写回管家的对话，不判断做没做完。没有主控核对的，上面加一行 Git 里看到的：这一轮期间变了几个文件、多了几个提交、副本里还有多少没进用户的分支。不说是谁改的，查不出就不写（[`TurnGit::line`](../../backend/crates/janus-model/src/worktrees/turn.rs)）。它等审批、等输入时也写回，带 #N；做到一半被 Janus 重启打断、Agent 出错或额度用完时也写回，写明原因和怎么接着做，同一次只写一条；重启后主控会自己接着处理送回的结果，这部分不写，同时丢下的为用户做的事照写（[`goes_on_with`](../../backend/crates/janus-session/src/messages.rs)）。
- **主控**派出的活里的表单，和它没决定、转给用户的提问和审批，也写回管家的对话，回复发到提出请求的那条记录；要补充要求时，话转给主控，不越过它。进展和失败由主控自己说（[`Steward::heard_for`](../../backend/crates/janus-steward/src/projects/chats.rs)）。
- **用户自己在里面说了话就算接手**，之后不再写回（[`Steward::chat_taken_over`](../../backend/crates/janus-steward/src/projects/chats.rs)）。
- 开对话不能撤销，Agent 在用户文件夹里做的事收不回来。
