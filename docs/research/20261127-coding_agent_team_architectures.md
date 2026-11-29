# Coding Agent 怎样组队：七种团队协作方案的源码研究（2026-11-27）

> 日期：2026-11-27。研究对象：用户转来的一张对比图「Coding Agent 如何组队？七种团队协作方案的架构对比」中的七个方案：Claude Code Agent Teams、Google Antigravity `/swarm`、Google Antigravity `/teamwork`、PandaCode Agent Teams、Orca Orchestration、Paseo Ensemble（插件）、OpenBot Shared Channels。
>
> 来源与方法：开源的四个方案浅克隆仓库后逐文件只读阅读（没有安装依赖、构建或运行）：`aicodeking/pandacode` 提交 `7d5f067`（2026-11-27，0.3.163）、`stablyai/orca` 提交 `8f6f940`（2026-11-27）、`DueGin/paseo-ensemble` 提交 `8b3e4af`（2026-11-22，v0.6.5）及其宿主 `getpaseo/paseo` 提交 `bec6311`、`nightly-labs/openbot` 提交 `d06bda6`（2026-11-27）。不开源的三个方案读 2026-11-27 的官方文档，并从本机已安装的发布包里用 `strings` 提取内置提示词、工具定义和常量：Claude Code 2.1.332（与 npm `latest` 相同）、Antigravity CLI `agy` 1.5.18。另读了各项目的 GitHub issue 和少量第三方文章。没有使用任何泄露源码。
>
> 限制：没有实际启动任何一个团队做实验；不开源方案的判断条件来自压缩代码或提示词文本（正文标「从发布包字符串推断」），客户端内置文本不一定等于服务端下发的行为；大仓库只读了协作相关的主干路径。没有核实的内容标「未确认」。代码证据链接都固定到上面的提交，行号以该提交为准。各节由六个子 Agent 分头调研、负责人汇总核对；各节原有的「对 Janus 的启示」按 Janus 当前代码重写后集中放在[给 Janus 的借鉴](#janus_takeaways)。

## 导航

- [结论](#summary)：只想知道结论时读。
- [对比总表](#comparison)：按图中的六个工程维度横向比较七个方案和 Janus。
- [图中说法核对](#claims)：图里哪些说法不准。
- [共性坑点](#pitfalls)：七个方案反复出现的问题。
- [给 Janus 的借鉴](#janus_takeaways)：评估是否引入某个外部设计时读。
- 逐个方案（每节都有来源、架构、六个维度的逻辑与判断规则、特点、坑点、说法核对）：[Claude Code Agent Teams](#claude_code_teams)、[Antigravity `/swarm`](#antigravity_swarm)、[Antigravity `/teamwork`](#antigravity_teamwork)、[`/boost`、`/swarm`、`/teamwork` 怎么选](#antigravity_compare)、[PandaCode](#pandacode)、[Orca](#orca)、[Paseo Ensemble](#paseo_ensemble)、[OpenBot](#openbot)。

<a id="summary"></a>
## 结论

- **七个方案的骨架都是「一个协调者 + 若干执行者 + 一个共享状态」，差别在共享状态由谁维护、谁有权改**。Claude Code 和 Antigravity `/swarm` 把状态交给 Agent 自己（任务 JSON 文件、公开留言板）；Orca、Paseo Ensemble、OpenBot、PandaCode 由宿主进程维护带状态机的任务表，Agent 只能经工具改；Antigravity `/teamwork` 介于两者之间，靠提示词规定的状态文件（`PROJECT.md`、`GATE_STATUS.md`）。
- **「完成」在大多数方案里只是「回合正常结束」或「Agent 自报」**。Orca 只校验「谁在报、报的是哪次尝试」，OpenBot 以回合正常结束为准，Paseo 只要求结果文字非空，PandaCode 只要求有最终回复，Claude Code 靠 hook 脚本拦截。只有 `/teamwork`（Critic、Challenger、Auditor 三方「与」门禁，诚信审计一票否决，最后独立复跑）和 PandaCode 的可选 Council（最低分 ≥ 9.0 才能结束）有硬门，而且判定者仍是 LLM。
- **文件隔离普遍是建议性的**。PandaCode、Paseo、Claude Code、OpenBot 的成员共用一个目录，冲突靠事先声明的文件范围排队（PandaCode、Paseo）或靠模型自觉填资源（OpenBot），越界写入都不会被拦截；Orca 和 `/swarm` 可选独立 worktree 或副本，但都不负责合并回来。七个方案都没有由宿主完成的合并步骤。
- **防过期结果做得最完整的是 Orca**：尝试 id 与任务 id 双校验、只认被派的那个 pane、状态前置条件、终态无出边、能力撤销、信箱消费者代数、运行时 epoch，共七层。OpenBot 用任务 `revision`，Paseo 用派发时间戳，Claude Code 只在自动领取路径上加锁检查，`TaskUpdate` 是旁路。
- **卡死检测分两派**：按时间判断的有 PandaCode（20 分钟无输出看门狗）、`/swarm` 的 monitor（每 3 分钟，全员沉默且活没干完）、`/teamwork` 的 Sentinel（每 20 分钟存活检查，必要时 kill 后重启编排器）；只看事件、不凭沉默动作的有 Orca（记心跳但不用它判死）和 OpenBot（没有 lease、心跳和超时回收，只有人能 Stop）。
- **自动模型路由只有 PandaCode 一家**：本地 ONNX 分类器判断任务类别和难度，按内置模型卡（价格和能力都是估计值）打分，不调用 LLM。Antigravity 明确禁止协调者为成本或多样性自行换模型；其余方案由角色配置或协调者点名决定。
- **图的整体框架可用，但细节有十几处不准**，主要是把提示词约定画成了系统机制（`/swarm` 的 Verifier 是协调者按提示加的普通 worker），把选模型的组件画成了消息链路（Panda Router 不转发消息），以及把功能归错了项目（Paseo 的固定 Plan / Code / Review 角色属于另一个插件）。见[图中说法核对](#claims)。
- **对 Janus 的意义**：Janus 已经具备多数方案缺的几件事：结构化交回（`submit` 的逐条 `checks`）、独立验证任务与判定、交付时由 Janus 合并回分支、`owns` 重叠在编排时直接拒绝、依赖失败时下游标为无法开始、过期尝试的结果被忽略。值得评估的借鉴集中在三处：停滞原因的分类、harness 层失败与结果失败的分开处理、重试计数覆盖所有重做路径。见[给 Janus 的借鉴](#janus_takeaways)。

<a id="comparison"></a>
## 对比总表

图中把多 Agent 编排拆成六个工程维度：任务管理、消息通信、工作区与冲突管理、模型路由、失败恢复、结果验证。下表按这六个维度横向比较，最后一行是 Janus 当前的做法（以 `docs/domains/20261119-collaboration_roles.md` 和代码为准），作为参照。

### 形态、任务管理、消息通信

| 方案 | 形态 | 任务管理 | 消息通信 |
| --- | --- | --- | --- |
| Claude Code Agent Teams | 主会话即 lead，`Agent` 工具带 `name` 拉起 teammate；实验功能，默认关闭 | 磁盘上每个任务一个 JSON，`blocks` / `blockedBy` 双向依赖；自动领取在文件锁内检查 owner、已完成、阻塞（及忙碌），返回类型化拒绝原因；`TaskUpdate` 直接改 owner 不查依赖 | 每人一个收件箱 JSON，只有点对点、没有广播；接收方约 1 秒轮询一次，忙时排到这一轮结束；teammate 一轮结束自动给 lead 发带原因和结果的空闲通知 |
| Antigravity `/swarm` | 当前对话变成协调者，具名 worker；预览 | 没有任务表，简报就是任务；按「能独立推进的块」定人数，每 2–4 个 worker 配一个 verifier；超过约 8 个 worker 分频道 | 公开、带序号的留言板；默认只有被 `@` 点名才醒，`since` 必须传「实际读到的最大序号」；等待不耗 token；worker 之间不私聊 |
| Antigravity `/teamwork` | Sentinel 管用户，Project Orchestrator 递归派子编排器；付费计划 | 先范围访谈、用户批准一份任务提示；目标 3–7 个里程碑，≤ 10 个文件、≤ 3000 行可一轮做完；每个编排器最多派 128 个 Agent，每个循环最多 32 轮 | 父子之间发消息，内容写成文件再给路径（`handoff.md` 五段式）；有未汇报的子 Agent 时保持 20 分钟心跳定时任务 |
| PandaCode | Tauri 桌面应用；architect 带 21 种 harness 上的 worker | assignment 必须带 `files`，可带 `dependsOn`，`key` 幂等；依赖失败时排队的下游直接置为失败；`finish_team` 要求全部完成或显式放弃 | worker 不拿对话，只拿 assignment；结果取最后回复前 6000 字节回流；邮箱消息只有 `urgent` 才插进正在运行的 worker；PandaCode 按四种情形唤醒 lead |
| Orca | Electron 桌面开发环境；协调者是普通 Agent 会话，Orca 只是 SQLite 账本加信箱 | Task DAG，依赖全部 `completed` 才 `ready`，`failed` 不传播；没有调度器，协调者自己 `task-list --ready` 再逐个 `worker-start`（旧调度器已退役） | Run 信箱和 Dispatch 信箱；终端形态只往终端写一行「你有 N 条消息」；worker 回合结束没报告、进程退出时由 Orca 代写 escalation 唤醒协调者 |
| Paseo Ensemble | Paseo 社区插件；协调者 + 成员；`auto` / `team` / `delegation` / `none` 四种模式 | 团队模式：任务板 `todo` / `doing` / `done` / `dropped`，依赖只能指向前面的任务，原子领取，插件把就绪任务派给空闲成员；用户确认简报后才能开工（按引文做字符串匹配） | 黑板帖子按角色或成员名寻址；消息捎带在成员下一次工具返回里，或只唤醒空闲者；每成员每轮最多唤醒 3 次、派发 6 次，每次运行最多 8 人 |
| OpenBot | Electron 桌面应用；频道里有 lead 和成员，Agent 常驻 | 一条消息即一个请求；显式收件人、@ 名字、回复、「continue」等确定性规则先判，剩下的用 lead 的模型路由，异常一律交给 lead；每个任务一个 owner；每频道同时 2 个、每请求最多 8 次委派 | 每个「频道 × Agent」一条独立会话和邮箱通道；任务结束触发唤醒；每次投递组一个 12 万字符预算的上下文包，同一会话再投递只发增量 |
| Janus（参照） | 负责人 Agent 带协作者，经看板 MCP；本机单用户 | 负责人 `orchestrate` 声明依赖、验收标准、`owns`、`verifies`；编排器在依赖完成、执行者空闲、未超并发上限时启动；依赖失败时下游标为无法开始，处理好后自动恢复 | 星形：协作者之间不直接沟通；负责人 `wait` 从上次读到的 `seq` 续读，没在等时推送进它当前这一轮；`reply` 立即送达正在执行的协作者 |

### 工作区、模型路由、失败恢复、结果验证

| 方案 | 工作区与冲突 | 模型路由 | 失败恢复 | 结果验证 |
| --- | --- | --- | --- | --- |
| Claude Code Agent Teams | 和 lead 共用工作目录，没有隔离；官方只建议按文件分工 | spawn 时点名 > subagent 定义 > `CLAUDE_CODE_SUBAGENT_MODEL` > lead 的模型，再过 `availableModels` 白名单 | teammate 退出时名下未完成任务回到 `pending` 并通知 lead；`/resume` 不恢复进程内 teammate；一个待批准的权限提示能扣住全队发给 lead 的消息 | `TeammateIdle`、`TaskCreated`、`TaskCompleted` 三个 hook 用退出码 2 拦截；plan 审批在多数情况下自动通过 |
| Antigravity `/swarm` | 默认共享；作者可要独立副本（`share` / `branch`），由 Agent 自己 merge 或 cherry-pick 回来；kill 会删副本 | 默认和协调者相同；协调者不得为成本或多样性自行换模型，只在用户要求或配额耗尽时换 | 配额耗尽的成员暂停，配额刷新后也不自己恢复；monitor 每 3 分钟查「全员沉默且活没干完」，按原因分类、节流报警 | verifier 只报告、作者修；协调者决定接受、退回或转交；没有硬门 |
| Antigravity `/teamwork` | 新项目放专用目录，已有项目原地改；按 `PROJECT.md` 的代码布局分配独占文件（提示约束，没有锁）；状态放应用数据目录 | 继承当前预设；没有找到按角色指定模型的入口 | Sentinel 每 20 分钟存活检查，必要时 kill 后重启编排器；编排器按 Retry → Replace → Skip → Redistribute → Degrade 升级；派满 32 个子 Agent 且全部交付后由继任者接手 | 每个里程碑并发派 Reviewer、Challenger、Forensic Auditor，严格「与」，诚信违规一票否决；最后 Victory Auditor 零共享上下文独立复跑；三档 integrity mode |
| PandaCode | 所有 worker 共用父任务的 checkout；文件范围重叠就排队，但范围只是建议，worker 以完全权限运行；失败替换不回滚 | Panda Router：本地 ONNX 分类加模型卡打分，Cheap / Balanced / Best 三档；失败后沿升级阶梯「只升不降」 | harness 出错时暂停该模型（10 分钟起翻倍，最长 2 小时），同模型换 harness 重跑；结果不合格由 lead 用 `replaces` 派替换者；整条链最多 3 次；20 分钟无输出看门狗 | PandaCode 不跑测试、不看 diff；验证交给 lead；可选 Council 最低分 ≥ 9.0 才能结束 |
| Orca | `--worktree current / new-child / new-top-level`，可放到配对的远程 Orca；不检测冲突、不合并、worker worktree 默认不清理 | `--agent` 必填，`--model` 原样透传；没有路由 | 不按心跳判死，按进程退出和回合停止事件写 escalation；同一 `--retry-of` 链 3 次熔断；七层过期结果防护 | 只校验报告者和尝试，内容由协调者验收；`succeeded` 即解锁下游，不论结果好坏；decision gate 是协调者的检查点，没有超时 |
| Paseo Ensemble | 共享 checkout，没有 worktree；`files` 认领是软锁，只在领取和派发时检查 | 角色在团队文件里写死 provider 和模型；候选池由协调者按描述选 | 回合事件驱动，加 60 秒对账追回漏掉的事件；失败成员的任务回到 `todo`，插件自动给该角色补人 | 1–3 轮工作轮，后几轮是互评轮，成员可打回别人的任务；协调者对照验收标准；插件不跑测试 |
| OpenBot | 每个 Agent 一个持久目录，加共享目录和频道文件夹；没有 worktree；委派方模型填了 `resources` 才串行 | 跟随 Agent 自己的配置；路由用 lead 的模型；限额时切备用模型 | 拿不准就暂停，不自动重放；Stop、Resume、Reassign、Cancel 只有人能做；没有 lease 和超时回收 | 回合正常结束即完成；普通聊天里的「是否真做完」检查在频道里关闭 |
| Janus（参照） | 每个 Run 一个 worktree，负责人和所有子任务共用，交付时由 Janus 合并回分支；`owns` 重叠且可能同时执行的子任务在编排时被拒绝；改了同一文件或别人负责的文件时立即报告 | 角色绑定 Agent 和模型，负责人按职责选人 | 进程退出、超时自动在新会话重试（每个子任务最多 2 次）；停滞检测只报告不打断；过期尝试的结果被忽略；服务重启后从事件重建并续接原会话 | `submit` 交逐条 `checks`，编排器只核对格式和自报结论；独立验证任务给出判定；返工由负责人 `retry` 决定 |

### 三种协作方式

图中把协作方式分成三种：多会话并行（用户同时管多个 Agent，彼此不一定协作）、任务委派（主 Agent 拆任务，worker 独立执行并汇报）、团队协作（多个 Agent 有角色、共享状态、共同完成目标）。七个方案对应如下：

| 方式 | 方案 |
| --- | --- |
| 任务委派 | PandaCode（worker 之间只有邮箱和黑板做辅助）、Orca（协调者逐个派发，worker 只与协调者通信）、Paseo 的 `delegation` 模式、`/teamwork`（层层只派活）、Janus |
| 团队协作 | Claude Code Agent Teams（成员间点对点、自领任务）、`/swarm`（公开留言板）、Paseo 的 `team` 模式（任务板 + 黑板 + 互评）、OpenBot（频道） |
| 多会话并行 | 不是任何一个方案的主模式；Orca 的 `orca worktree create --agent` 单向交接、OpenBot 的独立任务接近这一种 |

图下的说明「并非严格的演进关系」是对的：同一个产品常同时提供两种，Paseo 甚至让协调者按请求自动在委派和团队之间选择。

<a id="claims"></a>
## 图中说法核对

各节末尾有逐条核对表，这里只列不准或需要加限定的说法。

| 方案 | 图中说法 | 实际情况 |
| --- | --- | --- |
| Claude Code | 共享任务列表与依赖 | 部分属实：依赖只在自动领取时强制，模型直接 `TaskUpdate` 能领到被阻塞的任务（#101029）；更新的模型默认没有 Task 工具，团队只能靠消息协调 |
| `/swarm` | 内置 Verifier 与 Monitor | 部分属实：verifier 是协调者按提示加的普通 worker，没有系统强制；monitor 只在 `swarm_monitor` skill 可用时加入 |
| `/teamwork` | Sentinel → Orchestrator → Dev / Critic / Audit | 部分属实：图中缺 Explorer 和 Challenger；Success Auditor 由 Sentinel 而不是编排器派出 |
| `/teamwork` | 支持多种验证严格度 | 属实，但三档 integrity mode 规定的是禁止哪些捷径，不是测试深度；门禁流程三档相同 |
| `/teamwork` | （常见说法）里程碑之间换继任者 | 部分属实：提示里的触发条件是派满 32 个子 Agent 且全部交付，或上下文过大，不是里程碑边界 |
| PandaCode | Architect → Panda Router → Claude Code / Codex / Kimi Code | 部分属实：Panda Router 只给 `auto` 的 assignment 选模型，不在消息链路上；派发由 PandaCode 的调度器完成 |
| PandaCode | 失败重试与模型替换 | 部分属实：harness 失败时自动「同模型换 harness」；换更强的模型要由 lead 判断结果不合格后发起，`failed` 的运行不进升级链 |
| PandaCode | 单任务最多 3 次尝试 | 属实，有限定：只数替换链和换 harness 的次数，`followup_worker` 不计，可以绕开 |
| Orca | Coordinator → Task DAG · Decision Gate → Dispatch | 部分属实：Orca 不调度，派发由协调者逐个执行；decision gate 是按需建的检查点，不是常驻的一层 |
| Orca | 实验性功能 | 部分属实：文档仍写着要去 Experimental 打开，但代码里没找到开启 orchestration 本身的开关；可视化面板确实被写死关闭（性能问题） |
| Paseo Ensemble | Orchestrator → 共享任务板 → Dev / Test / Review | 部分属实：角色由团队文件自定义，没有固定的 Dev / Test / Review；Review 是互评轮而不是角色。固定 Plan / Code / Review 并由插件跑测试的是另一个插件 `ssime-git/paseo-agent-teams` |
| Paseo Ensemble | 任务依赖与文件占用声明 | 属实，有限定：文件占用是软锁，只对先认领再编辑的成员有效；委派模式只有目录重叠警告 |
| OpenBot | Tasks / Messages / Artifacts | 部分属实：没有独立的 Artifact 实体，产物是消息附件和频道的文件面板 |
| OpenBot | 任务具备明确的 Owner | 部分属实：路由前 owner 为空；Agent 发起、路由为「不需要回答」的请求会以无 owner 的 `completed` 结束（#5964） |
| OpenBot | 支持委派、暂停与重新分配 | 属实，但暂停和改派只有人能做，lead Agent 做不到（#17620） |

<a id="pitfalls"></a>
## 共性坑点

1. **「完成」不等于「合格」，依赖却按「完成」解锁**。Orca 的 `succeeded` 不论报告里列了多少问题都会解锁下游；Paseo 把 `dropped` 的上游也视为不再阻挡；OpenBot 子任务失败也算「已结束」，父任务照样被唤醒汇总。反过来，Orca 的上游 `failed` 会让下游永远停在 `pending`，没有级联也没有提示。
2. **文件冲突靠声明，不靠隔离**。PandaCode 和 Paseo 的文件范围只在调度时检查，越界写入不会被拦截；OpenBot 只有委派方模型填了 `resources` 才串行，人直接发的任务没有声明；Claude Code 没有任何机制。两家提供 worktree 或副本的（Orca、`/swarm`）都不负责合并回来，`/swarm` 的 kill 还会连副本一起删掉。
3. **重试上限能被旁路**。PandaCode 的 3 次上限不计 `followup_worker`；Orca 的熔断只在同一条 `--retry-of` 链里累计，「启动后反复崩溃」会从 0 重新计数（代码推断）；OpenBot 点 Continue 会把 8 次委派的计数清零。
4. **忙碌的成员收不到中途指令**。Claude Code（#98998）、Orca、Paseo 都在成员这一轮结束后才送达消息；只有 PandaCode 的 `urgent` 消息会插进正在运行的 worker（每发送者每接收者每分钟一次）。长任务很难中途转向。
5. **卡死要么靠时间猜，要么没人发现**。按时间判断的方案会误判长构建（`/teamwork` 的提示专门要求长命令前后写时间戳）；只看事件的方案在「不退出、不结束回合」的卡死上无能为力（Orca 的心跳存了没人看，OpenBot #17620 卡 20 分钟以上 lead 也取消不了）。
6. **为了不卡住，普遍放宽权限**。PandaCode 的 worker 以完全权限运行，后端代答一次性权限请求；OpenBot 默认 `danger-full-access`；Paseo 曾因默认无人值守被插件 registry 打回。没放宽的 Claude Code 则出现权限提示无声卡死（#104356）或扣住全队消息（#104675）。
7. **归属和身份的判断依赖形状或环境**。OpenBot 用 `agent:`、`routine:`、`channel-reply-` 这类 id 前缀判断作者和任务类型；Orca 用 pane key 认报告者，注释承认 tmux 继承环境会误拒，相关认证 issue（#17557）仍开放；Claude Code 的 `TaskUpdate` 不校验调用者。
8. **协调者的 token 成本高，且规则全在提示词里**。Orca 用户反映只做编排的 Codex 也很耗 token（#35557）；PandaCode 每 8 轮重发一次完整规则防止压缩后丢失；OpenBot 父任务被唤醒时整包重发上下文，一个协调线程 3 小时 147 次请求（#10509）。

<a id="janus_takeaways"></a>
## 给 Janus 的借鉴

下面每条先写外部做法，再写 Janus 现状（以本报告当天的代码和现状文档为准），最后是判断。这些是建议，没有一条已经实施；采纳前按「如无必要勿增实体」和「负责人拥有看板决定」两条原则再评估。

### Janus 已经具备的

- **防过期结果**：Orca 的前三层（尝试 id、归属、状态前置条件）在 Janus 里对应：协作者交回的结果和提问按尝试存取（`backend/src/orchestrator/hand_in.rs` 的 `take_handed` 只取当前尝试的），过期尝试的结果被忽略并记 `AttemptLateResult`（`backend/src/orchestrator/attempts.rs`）。调用方是否只能是该尝试自己的会话，本报告没有逐项核对。
- **文件重叠在编排时拒绝**：PandaCode 和 Paseo 在派发时按声明的文件范围串行；Janus 在 `orchestrate` 时直接拒绝「可能同时执行却负责同一文件」的两个子任务，要求负责人加依赖或重新划分 `owns`（`backend/src/teamwork.rs` 的重叠检查），执行中再从工具调用发现冲突和越界并报告。这比两家的事后排队更早，也不替负责人决定先后。
- **依赖失败不静默**：Orca 的下游会永远挂起；Janus 在依赖失败时把下游标为无法开始，处理好后自动恢复，独立验证没通过时挡住判定之前编排的下游（[任务调度](../domains/20261031-run_lifecycle.md#scheduling)）。
- **验证者看得到用户原话**：`/teamwork` 的 Auditor 直接读 `ORIGINAL_REQUEST.md`，避免编排器转述的偏差；Janus 每个子任务的提示都带「总目标」原文（`backend/src/orchestrator/prompts.rs`）。
- **合并由 Janus 做**：七个方案都没有由宿主完成的合并步骤；Janus 每次交付把 Run 的 worktree 合并回分支，冲突交给负责人。注意 Janus 的 worktree 按 Run 隔离，同一个 Run 里的子任务共用一个 worktree，子任务之间的隔离方式和 PandaCode、Paseo 同属「声明加检测」，只是检查更早、报告更及时。

### 值得评估的

- **P1：停滞原因的分类**。`/swarm` 的 monitor 把停滞分为「结果发给了没人」「点名没人回」「互相等待的链条」「协调者带着未读帖结束了一轮」；Orca 把回合停止分为正常结束未报告、需要输入、进程退出、失联、启动失败、后台等待，并区分「有意的停顿」。Janus 的停滞检测目前只报「很久没有动静」和「重复同一调用」（[停滞检测](../domains/20261031-run_lifecycle.md#watchdog)）。这些原因都能从 Janus 的事件日志推出，按 [ADR：派生状态由服务端算](../decisions/20261126-backend_owns_derived_state.md) 放在 Rust 里算并引用具体事件，比再起一个带定时器的 Agent 更省也更可靠。Claude Code 的 #104356、#104675 说明「卡在权限提示上」本身也应当是负责人看得见的阻塞原因。
- **P1：重试计数覆盖所有重做路径**。PandaCode 和 Orca 的上限都能被旁路（见[共性坑点](#pitfalls)第 3 条）。Janus 的自动重试按子任务计数（每个最多 2 次），负责人的 `retry` 由负责人判断、不设上限；如果以后要给返工设上限或在交付里展示「这个子任务做了几次」，应在任务上用类型化字段累计所有重做（自动重试、`retry` 原会话、`retry` 新会话），而不是数某一种工具调用。
- **P2：harness 层失败和结果失败分开**。PandaCode 把登录、限流、崩溃归为 harness 失败，自动暂停该模型并同模型换入口，不占用 lead 的判断。Janus 的自动重试已经只处理进程退出和超时；可以评估的是限流和鉴权失败要不要单独识别、带退避地重试，并在负责人收到的事件里写明原因，而不是统一记为一次失败。
- **P2：负责人长会话的继任**。`/teamwork` 的编排器派满 32 个子 Agent 后写状态转储，交给同类型的继任者，Sentinel 只监控继任者。这和 [2026-11-26 报告](20261126-multi_agent_collaboration.md)提出的「负责人长会话是否需要分段」是同一个问题；Janus 的事件日志已能推出里程碑状态、活跃任务和待决事项，交接材料不必依赖 Agent 自己写文件。

### 不建议引入的

- **自动模型路由**（PandaCode 的 Panda Router）：依赖估计的价格和能力表，x86 平台退化为关键词规则，路由模式是全局设置会影响正在跑的团队。Janus 由负责人按职责选人，没有证据表明需要一个本地分类器。
- **成员之间私聊**（Claude Code 的 mailbox、`/swarm` 的留言板直接点名）：Janus 的星形结构是有意的，协作者经负责人沟通、`board` 只读别人的结果；Claude Code 的私聊带来了投递延迟和权限提示扣消息的问题。
- **自动返工和自动补人**（Paseo 自动把被打回的任务再派、为失败角色补成员）：与「返工由负责人用 `retry` 决定」冲突。可以借鉴的只是机制：打回必须带理由，保留上一次的结果供下一位读。
- **按时间判死并强杀**（PandaCode 的 20 分钟看门狗、`/teamwork` 的存活检查重启）：Janus 不给工作设时间上限，停滞检测只报告；时间只能作为停滞原因之一交给负责人，不作为自动动作的依据。
- **按 id 前缀判断归属**（OpenBot）：这是[合并前检查](../../AGENTS.md)第 10 条要防的写法，可作为反例引用，不借鉴。

<a id="claude_code_teams"></a>
## Claude Code 的 Agent Teams

### 来源

- 官方文档（2026-11-27 读取）：[Agent teams](https://code.claude.com/docs/en/agent-teams)、[Hooks](https://code.claude.com/docs/en/hooks)（`TeammateIdle`、`TaskCreated`、`TaskCompleted` 三节）、[Tools reference](https://code.claude.com/docs/en/tools-reference)（`SendMessage`、`Task*`、`TaskStop` 和「Task tool availability」）、[Subagents](https://code.claude.com/docs/en/sub-agents)（「Subagent names」）、[Settings reference](https://code.claude.com/docs/en/settings-reference)（`teammateMode`）、[Interactive mode](https://code.claude.com/docs/en/interactive-mode)（「Task list」）、[Costs](https://code.claude.com/docs/en/costs)（「Agent team token costs」）、[Errors](https://code.claude.com/docs/en/errors)（收件箱写入失败、关闭请求等条目）。
- 发布包：本机 `claude` 2.1.332（`~/.local/share/claude/versions/2.1.332`，与 npm `@anthropic-ai/claude-code` 的 `latest` 相同）。它是 Bun 编译的单文件可执行程序，内嵌打包后的 JS。用 `strings` 提取后检索工具提示词、日志文本、协议消息结构和少量压缩后的函数体。下文标「从发布包字符串推断」的内容都来自这里，变量名是压缩后的，只能看出判断条件，看不出完整调用关系。没有使用任何泄露源码。
- GitHub issues：`gh search issues --repo anthropics/claude-code "agent teams"` 的前 40 条，细读了 #101029、#98998、#104675、#104356、#23620、#102507、#100740、#23669。issue 是用户报告，版本各不相同，不等于当前行为。
- 仓库前期研究：`docs/research/20261116-agent_team_market_landscape.md` 4.1 节、`docs/research/20261110-multi_agent_collaboration.md`。和最新文档冲突时以文档为准，冲突点在正文中指出。
- 限制：没有实际运行团队做实验；发布包里的判断条件来自压缩代码片段，调用路径（哪个函数在什么时候被调用）只能部分推断，推断不了的标「未确认」。

### 一句话定位

Agent Teams 是 Claude Code 交互会话里的实验功能：当前会话固定当 lead，用 `Agent` 工具（带 `name`）拉起若干个独立的 Claude Code 实例当 teammate，大家通过本机磁盘上的共享任务列表（`~/.claude/tasks/`）和每人一个 JSON 收件箱（`~/.claude/teams/.../inboxes/`）协调，共用同一个工作目录。

### 架构与角色

| 组件 | 作用 | 证据 |
| --- | --- | --- |
| Team lead | 主会话，负责拉起 teammate、分派任务、汇总结果；终身固定，不能转让 | 文档「Architecture」「Limitations」 |
| Teammates | 独立的 Claude Code 实例，各有上下文窗口；启动时加载 CLAUDE.md、MCP、skills，收到 lead 的 spawn prompt，不继承 lead 的对话历史 | 文档「Context and communication」 |
| Task list | 共享工作项，存在 `~/.claude/tasks/{team-name}/`，会话结束后保留（受 `cleanupPeriodDays` 控制） | 文档「Architecture」 |
| Mailbox | 每个 agent 一个 JSON 文件 `~/.claude/teams/{team-name}/inboxes/{agent-name}.json` | 文档「Architecture」 |
| Team config | `~/.claude/teams/{team-name}/config.json`，含 `members` 数组（名字、agent ID、agent type），lead 的类型固定为 `team-lead`；会话结束时删除；teammate 读它来发现队友 | 文档「Architecture」 |

团队怎么形成：
- 每个会话只有一个隐式团队，名字是 `session-` 加会话 ID 前 8 位，启动时自动生成。`TeamCreate`、`TeamDelete` 在 2.1.332 的发布包里只出现在一张旧工具名列表中，当前文档的工具表里没有它们，推断已经下线（从发布包字符串推断）。hook 输入里的 `team_name` 已标为 deprecated，注释是「Sessions have a single implicit team」（从发布包字符串推断，与 hooks 文档一致）。
- 开启 `CLAUDE_CODE_EXPERIMENTAL_AGENT_TEAMS=1` 后，`Agent` 工具调用只要带 `name` 就启动 teammate，除非是 fork 或调用本身带 `isolation`；Claude Code 不请用户确认。Claude 自己也会给 subagent 起名，所以用户没要求时也可能形成团队（文档「How Claude starts agent teams」）。
- 只在交互会话中生效。`-p` 非交互模式和 Agent SDK 会话不拉起 teammate，带名字的 subagent 按普通 subagent 运行（文档「Enable agent teams」）。
- split-pane teammate 是独立进程，启动参数包括隐藏的 `--agent-id`、`--agent-name`、`--team-name`、`--plan-mode-required`、`--lead-verify-key`、`--agent-type`，环境变量里带 `CLAUDE_CODE_EXPERIMENTAL_AGENT_TEAMS=1` 和 `CLAUDE_CODE_TASK_LIST_ID=`，后者让它指向同一个任务列表目录（从发布包字符串推断）。
- 注入 teammate 的系统提醒写明：「You are a teammate in this session's agent team」「The team lead's name is "team-lead"」「Read the team config to discover your teammates' names」，以及「Just writing a response in text is not visible to others on your team - you MUST use the SendMessage tool」（从发布包字符串推断）。

和 subagent 的区别（文档「Compare with subagents」）：

| | Subagent | Agent team teammate |
| --- | --- | --- |
| 上下文 | 独立窗口，结果交回调用方 | 独立窗口，完全独立 |
| 通信 | 把结果交回调用方；有名字的 subagent 也能互发消息 | teammate 之间按名字直接发消息，用户也能直接和任一 teammate 对话 |
| 协调 | 主 agent 管理全部工作 | 靠消息自行协调，有 Task 工具时再加共享任务列表 |
| 成本 | 较低，结果摘要回主上下文 | 较高，每个 teammate 都是独立实例 |
| 嵌套 | 可由主会话派生 | teammate 不能再拉 teammate；进程内 teammate 不能起后台 subagent |

显示模式（文档「Choose a display mode」，settings reference `teammateMode`）：
- `in-process`（默认）：全部 teammate 在主终端内运行，用 agent 面板上下键选择、Enter 查看并直接发消息，`x` 停止，Ctrl+T 切换任务列表。
- `auto`：在 tmux 里，或在装了 `it2` 的 iTerm2 里时用分屏，否则进程内。
- `tmux`、`iterm2`：强制用对应分屏后端。不在 tmux 里时，`tmux` 模式会在单独的 tmux 会话里开 pane。
- 单次会话可用隐藏参数 `--teammate-mode` 覆盖，它不出现在 `claude --help` 里。

### 六个维度

#### 1. 任务管理

逻辑：
- 工具是 `TaskCreate`、`TaskGet`、`TaskList`、`TaskUpdate`。`TaskCreate` 只收 `subject`、`description`、`activeForm`、`metadata`，新任务一律是 `pending`、没有 owner；分配要再用 `TaskUpdate` 设 `owner`（从发布包字符串推断：「New tasks are created with status 'pending' and no owner - use TaskUpdate with the `owner` parameter to assign them」）。
- 存储：每个任务一个 `<id>.json` 文件，id 是递增的正整数，列表按数字 id 排序（从发布包字符串推断）。
- 状态：`pending → in_progress → completed`，`deleted` 直接删除任务（`TaskUpdate` 提示词「Status Workflow」）。删除时会把它从其他任务的 `blocks` 和 `blockedBy` 中移除（从发布包字符串推断）。
- 依赖：`TaskUpdate` 的 `addBlocks`、`addBlockedBy` 同时写两端（A 的 `blocks` 加 B，B 的 `blockedBy` 加 A）。「被阻塞」是读的时候算出来的：`blockedBy` 里还有未完成的任务就算阻塞。`TaskList` 输出里的 `blockedBy` 也只列「open task IDs」，所以前置任务完成后，后续任务自动解除阻塞，不需要额外动作（文档「Claude Code manages task dependencies automatically」；判断方式从发布包字符串推断）。
- 指派：lead 用 `TaskUpdate` 设 `owner`。设了 owner 之后，Claude Code 往新 owner 的收件箱写一条 `task_assignment` 协议消息（含 `taskId`、`subject`、`description`、`assignedBy`）（从发布包字符串推断）。
- 自领分两条路径：
  - 提示词路径：`TaskList` 的「Teammate Workflow」要求 teammate 做完当前任务后调用 `TaskList`，找「status 'pending', no owner, and empty blockedBy」的任务，优先选 id 最小的，再用 `TaskUpdate` 把 `owner` 设成自己。另外，teammate 把一个无 owner 的任务改成 `in_progress` 时，代码会自动把 owner 填成自己（从发布包字符串推断）。
  - 运行时路径：进程内 teammate 一轮结束后进入等待循环，依次检查用户直接发来的消息、收件箱、任务列表。没有消息时，取第一个「`pending`、无 owner、`blockedBy` 全部已完成」的任务，在锁内调用 `claimTask` 领取，成功后改成 `in_progress`，再给自己一条提示「Complete all open tasks. Start with task #N: …」（从发布包字符串推断，日志文本 `[inProcessRunner] Claimed task #…`）。split-pane teammate 是否也有这条自动领取路径：未确认。

怎么判断（从发布包字符串推断，`claimTask` 和 `claimTaskWithBusyCheck`）：

| 检查顺序 | 条件 | 结果 |
| --- | --- | --- |
| 1 | 任务不存在 | `task_not_found` |
| 2 | 已有 owner 且不是自己 | `already_claimed` |
| 3 | 状态是 `completed` | `already_resolved` |
| 4 | `blockedBy` 中仍有未完成任务 | `blocked` |
| 5（仅带忙碌检查的版本） | 自己名下还有其他未完成任务 | `agent_busy` |
| 全部通过 | 写入 `owner = 自己` | 成功 |

- 锁：任务列表目录下有 `.lock`，单个任务有 `<id>.lock`（配合 `.v5-lock-anchor`），读、判断、写都在锁内完成；另有一种模式下改用进程内的锁队列（从发布包字符串推断）。文档只说「Task claiming uses file locking to prevent race conditions」。
- 谁有权改：没看到 `TaskUpdate` 对调用者做归属校验。任何有 Task 工具的 agent 都能改任意任务的状态、owner 和依赖（从发布包字符串推断，未见反例）。
- 依赖只在 `claimTask` 里强制：`TaskUpdate` 直接设 owner 或 `in_progress` 时不检查 `blockedBy`，只靠提示词约束。#101029（2026-10，开放）报告 teammate 用 `TaskUpdate` 成功领到了前置任务仍在 `in_progress` 的任务，与代码读法一致。文档也写明「Teammates don't self-claim a blocked task, but you or the lead can still assign it」。
- 前提：Task 工具默认只在 Opus 4.7、Sonnet 4.6、Haiku 4.5 及更早的模型上提供（v2.1.268 起）。更新的模型要设 `CLAUDE_CODE_ENABLE_TODO_TOOLS=1` 或在 `--tools`/`--allowedTools` 中点名；没有 Task 工具时，团队只靠消息协调，`TaskCreated` 也不会触发（tools reference「Task tool availability」）。前期研究没有提到这一点。

#### 2. 消息通信

逻辑：
- 只有点对点：`SendMessage` 的 `to` 写队友名字（lead 固定叫 `team-lead`），可选 `summary` 作为一行预览。文档写「To reach everyone, send one message per recipient」，当前没有广播原语。
- 写入即发送：只有写进收件人收件箱文件成功才报告已发送，失败时发送方收到错误，例如「Failed to write to researcher's inbox — nothing was sent」（errors 文档；v2.1.224 之前失败也报成功）。读取时逐条校验格式，不合格的条目报错并删除。
- 协议消息与普通文本共用收件箱，类型有 `task_assignment`、`task_completed`、`idle_notification`、`teammate_terminated`、`shutdown_request`、`shutdown_approved`、`shutdown_rejected`、`plan_approval_request`、`plan_approval_response`、`permission_request`、`permission_response`、`sandbox_permission_request`、`mode_set_request`（从发布包字符串推断）。模型不能用纯文本伪造协议帧，`SendMessage` 会拒绝：「message text must not be a teammate protocol frame」。
- 投递靠轮询，不是推送：
  - 交互会话（lead 和 split-pane teammate）的 `InboxPoller` 每 1000 ms 读一次收件箱（常量 `1000`）。会话空闲时立即把消息作为新一轮输入提交；忙时排队（「Session busy, queuing for later delivery」），等空闲再投递（从发布包字符串推断）。
  - 进程内 teammate 在等待循环里轮询自己的收件箱，`shutdown_request` 优先于其他未读消息处理；标记已读连续失败 5 次后仍会投递（从发布包字符串推断）。
  - 消息以 `<teammate-message teammate_id="…">` 包裹出现在接收方上下文里。#98998（2.1.287，tmux 模式，开放）实测：teammate 忙时，lead 的消息要到它这一轮结束后才送达，长任务无法中途转向。代码里也有「delivered mid-turn」的清理分支，当前版本是否已能在工具调用之间送达：未确认。
- 空闲通知：teammate 一轮结束时自动给 lead 写 `idle_notification`，字段包括 `idleReason`（`available`、`interrupted`、`failed`）、`summary`、`completedTaskId`、`completedStatus`（`resolved`、`blocked`、`failed`）、`failureReason`、`result`（最终回答，超出预算时截断并提示去问对方）（从发布包字符串推断；文档「Idle notifications」「includes its final answer」）。
- 身份与信任：teammate 启动时拿到 `--lead-verify-key`，用来校验来自 lead 的协议消息；校验不过的消息带 `verified="false"`，冒充 lead 的计划批准不生效（「Not applying a plan approval response that claims to be from the team lead but could not be verified」）（从发布包字符串推断）。文档规定 `SendMessage` 的消息会被标注为来自另一个 Claude 会话，不能代表用户批准权限，被拒的操作也不能转给别的 teammate 绕过；auto 模式下分类器会先审查消息再投递。收件箱里的权限规则更新和权限模式修改请求一律丢弃（「permission mode changes are never accepted from the inbox」）。

怎么判断：发送成功 = 收件箱文件写入成功；送达时机 = 接收方下一次轮询且会话空闲；协议消息是否被采纳 = 发送方身份是否与 envelope 一致，以及（对 lead 的消息）签名能否验证。

#### 3. 工作区与冲突

逻辑：
- teammate 和 lead 共用工作目录。subagents 文档写明：subagent 定义 frontmatter 里的 `isolation` 不能阻止它作为 teammate 启动，「the teammate then runs in the main session's working directory」。调用时显式传 `isolation`，这次调用就不再是 teammate，而是普通 subagent。所以 teammate 没有内置的 worktree 隔离。
- 官方建议只有分工：「Two teammates editing the same file leads to overwrites. Break the work so each teammate owns a different set of files」，以及先从不写代码的研究、审查任务开始。
- 普通 subagent 有一条运行时提醒：「another write-capable agent is already running in this same working directory … dispatch each with isolation: "worktree"」（从发布包字符串推断）。teammate 走不了这条路。
- 用户诉求：#23669 要求每个 teammate 能有自己的工作目录、CLAUDE.md 和 MCP；#104568 要求每个 teammate 一个分支并走 PR 审查。两条都开放。

怎么判断：没有文件级锁或冲突检测，冲突靠 lead 在拆任务时按文件划分来避免。

#### 4. 模型路由

逻辑（文档「Specify teammates and models」），按以下顺序取第一个生效的：
1. spawn prompt 里为该 teammate 点名的模型（实际作为 `Agent` 调用的 `model` 传入）。
2. 从 subagent 定义拉起时，定义的 `model`；`inherit` 表示用 lead 的模型。
3. `CLAUDE_CODE_SUBAGENT_MODEL`（不是 `inherit` 时）。
4. lead 当前的模型。

补充规则：
- `CLAUDE_CODE_SUBAGENT_MODEL_FORCE=1` 时跳过前两项。插件 mod 的 `agent.spawn` hook 可以替换第一项。`teammateDefaultModel` 在 v2.1.234 删除。
- 选出的模型要过 `availableModels` 白名单：别名被挡时换成同家族允许的最新版本，否则退回 lead 的模型（发布包中有对应提示「is not in the availableModels allowlist; using the newest allowed model in its family / leader's model」）。
- teammate 的模型和 fast mode 在 spawn 时固定；在查看 teammate 时输入 `/model`，改的是 lead。和 lead 同模型时继承 lead 的推理强度。#108055、#80569 报告 teammate 不认 `Agent` 调用的 effort 和定义里的 effort frontmatter（开放）。
- 成本建议：teammate 用 Sonnet，团队保持小规模（costs 文档）。

#### 5. 失败恢复

逻辑与判断：
- teammate 卡住或报错停下：文档承认「Teammates may stop after encountering errors instead of recovering」，处理办法是用户直接给它补充指令，或者再拉一个替补。一轮以 API 错误结束时，它给 lead 发 `idleReason: failed` 的空闲通知，附错误文本和已有的部分结果（文档；字段从发布包字符串推断）。lead 也可能提前认定工作结束，需要人提醒它继续。
- 卡在权限提示上：权限请求冒泡到 lead 的终端由人批准。split-pane teammate 卡在自己 pane 里的权限或信任提示上时会无限等待，lead 收不到任何信号（#104356）。进程内 teammate 有一个待批准的权限提示时，其他所有 teammate 发给 lead 的消息都被扣住，直到这个提示被回答（#104675，2.1.294）。两条都开放。
- teammate 退出或被终止：它名下未完成的任务全部改回 `pending` 并清空 owner，lead 收到「X has shut down. N task(s) were unassigned: … Use TaskList to check availability and TaskUpdate with owner to reassign them to idle teammates」（从发布包字符串推断）。
- 唤醒：给一个已停止的进程内 teammate 发消息，会在同一会话里恢复它和它保存的对话，并把消息作为下一条提示（文档「Use subagent definitions for teammates」）。来自项目 `.claude/agents/` 的定义，只有所在文件夹已被信任时才会重新应用。
- 会话恢复：`/resume` 和 `/rewind` 不恢复进程内 teammate，恢复后 lead 可能给不存在的 teammate 发消息，需要重新拉起（文档「Limitations」）。#100740 报告用 `--resume` 恢复的会话里团队功能根本不生效。#23620（2026-02，开放）报告 lead 上下文压缩后失去对团队的认知；这是早期版本的报告，当前是否复现：未确认。
- 关闭流程：只有 lead 能发 `shutdown_request`（「Only the team lead can ask a teammate to shut down」），请求带 requestId。teammate 回 `shutdown_response`，批准就退出（进程内中止循环，pane 被关掉），拒绝必须写理由（「reason is required when rejecting a shutdown request」）。lead 自己不能代批（errors 文档「Only a teammate can approve a shutdown request」）。teammate 要先做完当前请求或工具调用，所以关闭可能很慢。`TaskStop` 也能按名字或 ID 直接停掉 teammate；#102507 的用户说 teammate 常回复「不能关闭自己」，于是改用 `TaskStop`。
- 清理：会话结束时删除 team config 目录，任务目录保留；可能残留孤儿 tmux 会话，要手动 `tmux kill-session`（文档「Orphaned tmux sessions」）。

#### 6. 结果验证

逻辑：
- Plan approval：lead 处于 plan mode 时拉起的 teammate 也在 plan mode，计划写好后向 lead 发 `plan_approval_request`。如果用户在 spawn 之后没改过这个 teammate 的权限模式，Claude Code 收到请求就自动批准，lead 并不审阅；只有用户用 Shift+Tab 把一个运行中的进程内 teammate 切到 plan mode，才由 lead 审批或打回（文档「Have teammates plan before implementing」；发布包中的「Auto-approved plan from …」）。批准后 teammate 切到 lead 当前的权限模式（lead 在 plan mode 时用 Manual）。批准消息绑定 requestId 和计划摘要（`planDigest`），对不上时按拒绝处理；只有 lead 能批准或拒绝（「Only the team lead can approve plans. Teammates cannot approve their own or other plans.」）（从发布包字符串推断）。
- Hooks 质量门（hooks 文档）：

| Hook | 触发 | 阻断方式 | 阻断效果 |
| --- | --- | --- | --- |
| `TeammateIdle` | teammate 一轮结束、即将空闲 | 退出码 2，或 `{"decision":"block"}` | stderr 或 `reason` 作为反馈，teammate 继续工作；`{"continue":false}` 强制空闲 |
| `TaskCreated` | 通过 `TaskCreate` 创建任务 | 退出码 2，或 `decision: block` | 删除刚建的任务，把消息作为工具错误交回；忽略 `continue:false` |
| `TaskCompleted` | `TaskUpdate` 设为 `completed`，或 teammate 一轮结束时名下还有 `in_progress` 任务 | 退出码 2，或 `decision: block` | 任务不标记完成，反馈给模型；轮末场景下 `continue:false` 让 teammate 带着未完成任务空闲 |

- 三个 hook 都不支持 matcher，每次都触发。输入里有 `teammate_name`、`task_id`、`task_subject`、`task_description`，进程内 teammate 还带 `agent_id`（v2.1.290 起）。
- 轮末顺序：先为该 teammate 名下每个 `in_progress` 任务跑一次 `TaskCompleted`，再跑 `TeammateIdle`；任何一个阻断，teammate 都继续工作（从发布包字符串推断）。轮末这次 `TaskCompleted` 不会把任务改成完成。#101029 报告它在每次空闲时都触发，hook 输入里也没有字段区分「真的完成」和「轮末检查」。
- 提示词约束：`TaskUpdate` 要求「ONLY mark a task as completed when you have FULLY accomplished it」，测试失败、实现不完整、有未解决错误时不能标完成（从发布包字符串推断）。没有内置的独立复核角色，验证靠 hook 脚本、lead 汇总，或用户自己安排审查型 teammate。

### 特点

- 协调状态全部是本机文件（任务 JSON、收件箱 JSON、team config），由锁和轮询串起来，没有中心服务进程。
- 交互层完整：agent 面板、分屏、用户可以绕过 lead 直接和任一 teammate 对话，Ctrl+T 看任务列表。
- 有一层防越权：lead 的协议消息有签名校验，跨 agent 消息不算用户授权，权限模式不能经收件箱修改。
- 角色可以复用 subagent 定义（`tools`、`model`、正文指令），但 `skills` 不生效；`mcpServers` 只对 split-pane teammate 生效。
- 成本随 teammate 数线性增长。官方建议 3-5 个 teammate、每人 5-6 个任务；进程内 teammate 的提示缓存默认 5 分钟，可用 `subagentPromptCacheTtl: "1h"` 延长。

### 坑点

- 依赖只在自动领取路径上强制，模型直接 `TaskUpdate` 可以领到被阻塞的任务（#101029；代码中 `TaskUpdate` 不检查 `blockedBy`，从发布包字符串推断）。
- 任务状态滞后：teammate 有时忘记标完成，下游任务一直阻塞，需要人或 lead 手动更新（文档「Limitations」）。
- 忙碌的 teammate 要到一轮结束才收到消息，无法中途转向（#98998）。
- 一个待批准的权限提示能扣住全队发给 lead 的消息（#104675）；split-pane teammate 卡在 pane 内提示上会无声地无限等待（#104356）。
- 会话恢复不带回进程内 teammate（文档）；`--resume` 的会话里团队可能不生效（#100740）。
- 共享工作目录，没有隔离，同一文件会互相覆盖（文档「Avoid file conflicts」）。
- 新模型默认没有 Task 工具，「共享任务列表」退化为只靠消息协调（tools reference）。
- 用户没要求时也可能形成团队：开启后 Claude 给 subagent 起名就会变成 teammate（文档「Claude spawns teammates instead of subagents」）。
- plan approval 默认自动批准，lead 实际不审（文档）。
- 关闭慢，teammate 有时拒绝或声称不能自行关闭（文档；#102507）；可能残留孤儿 tmux 会话（文档）。
- 权限提示全部冒泡到 lead，打扰多，官方建议事先在权限设置里预批准常用操作（文档「Too many permission prompts」）。

### 图中说法核对

| 说法 | 结论 | 证据 |
| --- | --- | --- |
| Team Lead → A / B / C | 属实 | lead 是主会话、终身固定，teammate 是独立实例；不能嵌套，不能转让 lead（文档「Architecture」「Limitations」） |
| Task List · Mailbox | 属实 | 架构表的四个组件就是 lead、teammates、task list、mailbox；存储路径见文档 |
| 共享任务列表与依赖 | 部分属实 | 列表和 `blocks`/`blockedBy` 依赖都有，完成后自动解除阻塞；但依赖只在自动领取时强制，`TaskUpdate` 直接领取不检查（#101029），且新模型默认没有 Task 工具（tools reference） |
| 成员可主动领取任务 | 属实 | 文档「Self-claim」；`TaskList` 提示词的 Teammate Workflow；进程内 teammate 的自动领取和 `claimTask` 锁内检查（从发布包字符串推断） |
| 成员间直接通信 | 属实 | 文档「Teammates message each other directly」，按名字点对点；没有广播原语，要逐个发 |
| 提供团队事件 Hooks | 属实 | `TeammateIdle`、`TaskCreated`、`TaskCompleted`，退出码 2 阻断（hooks 文档）。后两个也在非团队会话的 Task 工具上触发 |
| 实验性功能 | 属实 | 默认关闭，需 `CLAUDE_CODE_EXPERIMENTAL_AGENT_TEAMS=1`，文档顶部警告和「Limitations」 |


<a id="antigravity_swarm"></a>
## Google Antigravity `/swarm`

### 来源

| 代号 | 来源 | 读了什么 | 限制 |
| --- | --- | --- | --- |
| D-SW | [官方文档：Swarm (/swarm)](https://antigravity.google/docs/swarm/)，2026-11-27 抓取 | 全文：工作方式、模型与工作区、成员状态、启动、监控、引导、示例、四种方式对比表 | 文档是对外说明，不写阈值和判定细节 |
| D-SA | [官方文档：Custom subagents](https://antigravity.google/docs/subagents/)，2026-11-27 抓取 | 全文：`invoke_subagent`、工作区选项、生命周期、嵌套上限、三种编排器 | 同上 |
| B | 本机 `agy` CLI 1.5.18（`/Users/duoyu/.local/bin/agy`，arm64 Mach-O 单文件，约 229 MB，未发现独立安装目录）用 `strings -n 6` 提取的字符串 | 内置 `swarm` skill（开头 `# You are the swarm coordinator`）、worker 系统提示（`You are %[1]s, one agent in a swarm`）、`swarm_monitor` skill、`swarm` 工具的 JSON schema 和描述、`swarm_wait` 工具描述、Swarm UI 插件的 JS 常量 | 从本机安装包字符串推断；只读，未启动 swarm。客户端内置的文本不等于服务端实际下发的提示；`swarm_monitor`、`swarm_narrator` 和 `channel` 动作都有「若可用」条件，可能受功能开关控制；Antigravity App 的行为未核对 |
| C | `agy changelog`（1.5.5 起的 swarm 条目） | 与 swarm、工作副本、配额相关的条目 | 只能看到 CLI 的变更 |
| T1 | [Flavio Copes：Trying /swarm in Google Antigravity](https://flaviocopes.com/antigravity-swarm/)，2026-11-25 | 一次只读审计的亲身运行记录 | 第三方，单次运行，置信度低 |
| T3 | [DPS.MEDIA：Antigravity Swarm vs Teamwork](https://dps.media/en/google-antigravity-swarm-vs-teamwork-2/)，2026-11-12 | 两者对比 | 第三方转述文档，无实测，置信度低 |
| T4 | [Medium：A practitioner's cheat sheet…](https://medium.com/google-cloud/a-practitioners-cheat-sheet-to-multi-agent-workflows-in-google-antigravity-93520180bfea) | 未读到 | 抓取返回 HTTP 403，本文未使用 |

与仓库已有研究的差异：`20261111-multi_agent_collaboration.md` 和 `20261116-agent_team_market_landscape.md` 4.3 节记录的「Google AI Pro / Ultra 计划」已过时，当前文档写的是「所有计划可用，企业账号需管理员允许」（D-SW）；11-11 报告中「文档特别说明这不是字面意义的 git worktree」在当前文档里已找不到。

复核方法：`strings -n 6 ~/.local/bin/agy | grep -n "You are the swarm coordinator"`，其余提示同理按开头句检索。

### 一句话定位

把当前对话变成协调者，由它按文件、包或问题把任务切给若干具名 worker，所有成员在一块公开留言板上用 `@` 提及协作，空闲成员挂起等待、被点名才醒；适合「宽而可切」的任务，几分钟到几小时（D-SW）。

### 架构与角色

```
用户 ──> coordinator（当前对话，不做技术工作）
            │ swarm{add/kill/model/title/status/models/channel}
            ▼
   ┌──────── 公开留言板（带序号的帖子，可分频道）────────┐
   │ @parser  @api-tests  @fix-1..@fix-4  @verifier     │
   │ @monitor（停滞时才发帖）  @narrator（只维护界面概览）│
   └────────────────────────────────────────────────────┘
   worker 也可以 add 自己的 helper（helper 向它汇报）
```

| 角色 | 职责 | 怎么产生 | 证据 |
| --- | --- | --- | --- |
| coordinator | 切分、分派、判断回来的结果、向用户汇报；不写代码，不做调查、构建、测试、同步、上传和修复；回答用户时可以做「快速只读查询」 | `/swarm <task>` 让当前对话成为协调者 | D-SW；B（coordinator skill「Do not do the work」） |
| worker | 只做简报里分到的那一片；最终结果帖以 `[done]` 开头 | coordinator 用 `swarm{action:"add", name, brief}` 创建 | B（coordinator skill、worker 提示） |
| verifier | 读 diff、跑测试、像用户一样试用，把问题按名字发给作者，由作者修 | 普通 worker，只是简报规定它只检查；coordinator「通常」每 2-4 个 worker 配一个 | D-SW；B（「Shape it」） |
| monitor | 全员沉默但活没干完时，向唯一能推动的成员发一条帖子 | 仅当 `swarm_monitor` skill 在 coordinator 的 skill 列表里时，在创建 swarm 的同一轮加入 | D-SW；B（coordinator skill 第 4 步、`swarm_monitor` skill） |
| narrator | 维护 Swarm UI 的概览视图；不接活、不回复，用户对概览的意见由 coordinator 原样转给它 | 仅当 `swarm_narrator` skill 可用时加入 | B（coordinator skill「The narrator」）；文档未提及 |

文档只说「协调者会加一个 `@monitor`」（D-SW）；安装包里的提示把 monitor 和 narrator 都写成「若 skill 在列表中」的条件步骤（B），所以某些账号或版本可能没有 monitor。

### 六个维度

#### 1. 任务管理

逻辑：没有任务表或状态机，任务就是留言板上的简报和帖子。coordinator 先定人数和切分，再逐个 `add`，此后循环「看状态 → 按名字派活 → 等 → 读板 → 判断」（B）。

怎么判断：

- **切几个 worker**：数「真正能独立推进」的块，有几块加几个 worker，再按每 2-4 个 worker 加一个 verifier。示例：「8 个没有共享接口的文件切 8 份，一个函数背后的重构一份都不切」。一个 worker 对应一个文件、目标或问题，开工前讲清楚谁拥有什么（B）。
- **简报写什么**：拥有什么、不能碰什么、它自己不容易找到但需要知道的东西、什么算完成。简报是公开的：`add` 以 coordinator 的身份把 `@name <brief>` 发到板上，同时作为 worker 的第一条消息（B）。
- **编号组**：只有用户明确要求「很多 Agent」或同一角色分片时，才用 `tasks`（每个 worker 一片）或 `n`（同质副本）一次生成 `<name>-1..<name>-k`；`@<name>` 和 `kill{name}` 作用于整组（B）。
- **谁能做什么**：worker 可以 `add` 自己的 helper，只能 `kill` 和换模型自己加的 helper；coordinator 可以 kill 任何 worker；`title` 只属于 coordinator（B）。文档只写 coordinator 加 worker，没有提 worker 也能加人（D-SW）。
- **何时扩缩**：有排队的活而没人空闲时加；没活可接时 kill（不 kill monitor 和 narrator）；某个 worker 在原地打转时 kill 掉，把活交给新 worker（B）。
- **何时分频道**：超过约 8 个 worker，或有 2 个以上互相独立的工作区域时，每个区域一个频道；`main` 只放跨区域的决定和最终结果（B，前提是 `swarm` 工具提供 `channel` 动作）。
- **coordinator 自己成为瓶颈时**：加一个专门负责切分和写简报的 worker（B）。
- **完成判定**：worker 用 `@coordinator [done] <summary>`；coordinator 向用户汇报前先发一条不带 `@` 的 `[done] <summary>`，monitor 看到后停止计时（B）。「所有 worker 都在等待而活没干完」意味着「swarm 在等你」（B）。

#### 2. 消息通信

逻辑：一块全员可见、按序号排列的留言板，三个工具：`post_message` 发帖、`read_board{since}` 读帖、`swarm_wait{since, mentions_only}` 挂起直到有相关帖子（B）。worker 之间不私聊（D-SW）。

怎么判断：

- **谁会被唤醒**：`mentions_only` 默认 `true`，只有 `@自己的名字`、`@自己的组前缀`（编号组）或 `@all` 能叫醒；`mentions_only:false` 时自己所在频道和 `main` 的任何帖子都会叫醒。`@#channel` 叫醒订阅该频道的所有成员（以及 coordinator、narrator、monitor），`@#main` 被拒绝（B）。
- **since 怎么传**：传「自己真正读到的最大序号」，不是板的最新序号；否则在忙的时候到达的帖子会被睡过去（B，worker 提示原话：「Passing the head when you have not read everything up to it is how an agent sleeps through the very message it was waiting for.」）。
- **等待不耗 token**：挂起的成员不占用 token，被提及时自动醒（D-SW；B）。结束一轮回复本身就会挂起，回答用户的那一轮不需要再调 `swarm_wait`（B）。
- **发帖规范**：不打招呼、不回「收到」；只发认领、问题或结果；引用旧帖写 `#4`，不复述内容；`@` 只点下一个要行动的人，`@coordinator` 只在交付、阻塞或需要决定时用；`@all` 只用于全员都要遵守的规则、决定或接口，不用于报状态（B）。原因写在提示里：每条帖子所有人都要读、都要付上下文费用。
- **没有 @ 的帖子**：仍会被读到，但要等那个 worker 被别的事叫醒，可能很久没人看（B）。
- **用户直接找某个 worker**：CLI 用 `@name 消息`，App 打开它的对话；这条消息只给它，不上板（D-SW）。
- **工具晚一轮出现**：`post_message`、`read_board`、`swarm_wait` 在第一次 `swarm add` 之后的下一轮才可用；创建 swarm 的那一轮只加人然后结束（B）。

#### 3. 工作区与冲突

逻辑：默认所有 worker 共用 coordinator 的工作区（`inherit`）；同时改代码或构建的作者可以分到独立副本（D-SW；B）。

怎么判断：

- **谁拿独立副本**：同时与他人编辑或构建的作者用 `workspace:"share"`，各得一份仓库工作副本；`"branch"` 是完全隔离的克隆；读者和 verifier 留在 `inherit`（B，coordinator skill 和 `swarm` 工具 schema）。
- **冲突靠分配避免，不靠合并解决**：「两个 worker 改同一个文件」是要在设计阶段排除的失败模式，而不是事后管理的问题（B）；verifier 只报告不修复，否则会出现两个人改同一文件（B）。
- **怎么合并回来**：作者在自己的副本里提交，然后由 Agent 自己把改动「落地」：上传评审，或把它的分支 merge / cherry-pick 进 coordinator 的工作副本；只有用户要求时才推到远端（B）。安装包里没有找到自动合并的机制。
- **kill 的后果**：kill 会删除 `share` 或 `branch` 工作区，所以必须先落地（D-SW；B）。
- **副本从哪里开始**：1.5.5 之前独立副本从最后一次提交开始，会丢掉未提交的改动；1.5.5 起包含已暂存、未暂存和未跟踪的改动；不在版本控制下的目录可以复制一份隔离副本，上限 100,000 个条目和 4 GiB（C，1.5.5）。

术语不一致（未确认）：D-SA 说 `branch` 是「隔离的 Git worktree」、`share` 是「共享目录存储」；swarm 的提示和工具 schema 说 `share` 是「自己的工作副本」、`branch` 是「隔离克隆」；`run_workflow` 的说明又说 `share` 是「共享底层仓库的新工作区」（B）。底层到底是 `git worktree` 还是克隆，本文没有核实。

#### 4. 模型路由

逻辑：所有 worker 默认用 coordinator 当前的模型；按角色换模型只发生在用户要求或配额耗尽时（D-SW；B）。

怎么判断：

- **coordinator 不得自作主张换模型**：提示原文：「Do not pick other models on your own initiative, whether for diversity, cost or quota.」用户要求某个 worker 或全部换模型时，用用户指定的那个（B）。官方示例「让 verifier 跑在和 worker 不同的模型上」属于用户明确要求的情形（D-SW）。
- **可选范围**：必须是模型选择器里能选的模型；`swarm{action:"models"}` 列出可用模型以及实时的 `quota_remaining`、`quota_resets`；`add` 和 `model` 会拒绝配额已耗尽的模型，除非 AI credits 在付费（B）。
- **换模型的权限**：任何成员都可以换自己的模型；worker 可以换自己加的 helper；coordinator 可以换任何 worker；换别人的模型只在对方处于 `waiting` 时有效。换模型保留原对话（D-SW；B）。
- **第三方观察**：在 Orchestrator（规划者 / 执行者两段式）模型设置下，Members 标签里所有 worker 显示 `gemini-4-hydrogen`，即执行者模型，而不是用户选的规划者模型（T1，单次观察）。

#### 5. 失败恢复

逻辑：成员有四种状态 `waiting`、`working`、`stopped`、`killed`（文档只列了三种，没有 `stopped`）；恢复依赖「被点名」和换模型，不依赖自动重试（D-SW；B）。

怎么判断：

- **配额耗尽**：成员暂停，不重试；用户只看到一次错误；直到板上有新帖、它的模型被换掉或用户给它发消息才继续；配额刷新后也不会自己恢复（D-SW）。提示要求 coordinator 遇到配额错误或回合开始时的 `[quota]` 低配额警告，就把该成员换到别的模型，不要 kill 再重建，并告诉用户哪个模型用完、换成了什么（B）。
- **被 kill**：永久移除，不能复活；名字也不能复用（替补叫 `narrator-2`、`monitor-2`）；未完成的活由新加的 worker 接手（D-SW；B）。kill 一个 worker 不会 kill 它加的 helper，coordinator 要清理留下的 helper（B）。
- **服务重启**：成员变成 `stopped`，点名它的帖子会把它拉起；重启会停掉 monitor 的定时器，coordinator 要发 `@monitor resume`（B）。
- **停滞检测（monitor）**：用 `schedule{CronExpression:"*/3 * * * *", IsDaemon:true}` 每 3 分钟醒一次（B）。判定条件：除 monitor 外所有存活成员（含 coordinator）都是 `waiting` 或 `stopped`，且活没干完；只要有人 `working` 就不算停滞，因为长构建是正常的（B）。
- **停滞原因分类**（B）：结果发给了没人（有人在 coordinator 的 `last_read_seq` 之后发帖却没点它的名）；coordinator 带着未读帖结束了一轮；某个 `@mention` 没人回（按板上记录判断，不按 `wait_since`，第二次仍不回就改为通知 coordinator，可能是配额问题）；互相等待的链条；其他情况。每次只给一个成员发一条帖子，引用 `#seq` 并说明从何时开始。
- **不重复报警**：同一停滞不连续报两次；只有情况变化，或距上次报警又过了 3 个周期（约 10 分钟）才再报；同一停滞报警 3 次无回应后不再报（B）。
- **monitor 何时休眠**：coordinator 发了 `[done]`；只剩 monitor 和 narrator；或者没人 `working`、板头不动、5 个周期（约 15 分钟）没有任何变化且不在报警过程中。休眠时 kill 自己的定时任务，改为 `swarm_wait{mentions_only:false}`（B）。
- **界面上的「卡住」**：Swarm UI 插件把「不在 `swarm_wait` 中且对话 10 分钟没有变化」的成员标成卡住（`STUCK_MS = 10 * 60 * 1000`），并用正则 `RESOURCE_EXHAUSTED|quota|429|rate limit` 识别配额错误（B，插件 JS 常量）。这是显示逻辑，不会自动处理。

#### 6. 结果验证

逻辑：验证是「角色约定 + coordinator 判断」，没有强制门禁。

怎么判断：

- **verifier 做什么**：读 diff、跑测试、像用户一样试用，把问题按名字发给作者；作者修，verifier 不修（B）。比例「每 2-4 个 worker 一个」是提示里的目标值，文档措辞是「通常」（D-SW；B）。
- **何时叫 verifier**：示例中 coordinator 在所有 worker 报告测试通过后再叫醒 verifier（D-SW 示例「Multi-package test repair」）；提示要求 coordinator 让 verifier 去看具体的帖子序号（`@verifier check #4 and #6`），不转述 worker 的报告（B）。
- **谁验收**：coordinator 读回来的结果，决定「接受、退回或转交」（B）。没有「verifier 通过才能结束」的硬规则。
- **monitor 不是验证者**：它只处理停滞，不审查代码、不跑构建（B）。
- **第三方观察**：verifier 对照实际文件检查每份报告，在最终汇总前抓出 links-auditor 报告里的两处错误并退回修正（T1）。

### 特点

- 通信只有一个公开通道，所有分派、提问和结果都留在一块按序号排列的板上；用户可以在 Board、Members、Graph（谁提及谁，可回放）三个视图里看（D-SW）。
- 唤醒语义精确：默认只被点名唤醒，`since` 游标防止漏消息，等待不耗 token（B）。
- 层级可以长出来：worker 可以给自己加 helper，helper 向它汇报（B）。
- 有 `fork` 选项：新 worker 可以从某个成员（或 coordinator）的对话历史分叉，而不是冷启动（B；C，1.5.5）。
- 停滞检测是一个独立 Agent 加定时器，有明确的原因分类和报警节流（B）。

### 坑点

| 坑点 | 证据 |
| --- | --- |
| 配额消耗远高于单会话；第三方估算约为单 Agent 的 4-5 倍 | D-SW「uses quota much faster」；`/` 菜单标注 `(Preview & Quota Heavy)`（C，1.5.5）；T1 |
| 配额耗尽后不会自动恢复，用户回来时要逐个换模型或点名 | D-SW；B |
| kill 会删除独立副本，没落地的改动随之丢失 | D-SW；B |
| 没有 `@` 的帖子可能长期没人读，这正是 monitor 列出的第一类停滞原因 | B（worker 提示、`swarm_monitor`） |
| `@all` 和多余的 `@` 会叫醒所有人、每人消耗一轮 | B（「`@name` is a wakeup doorbell, never a CC」） |
| 创建 swarm 的那一轮看不到板工具，模型可能去找工具 | B（「Things that will bite」） |
| 被 kill 的 worker 留下的 helper 会继续运行 | B |
| Agent 曾在用户没输入 `/swarm` 时自己启动 swarm，1.5.13 起不再把 swarm skill 提供给模型 | C，1.5.13 |
| 唤醒通知曾被记到最后打开 swarm 的成员名下，导致提前取消成员的定时器、挤掉 coordinator 指令，1.5.16 修复 | C，1.5.16 |
| 1.5.5 之前独立副本从最后一次提交开始，丢失未提交改动 | C，1.5.5 |
| monitor、narrator、频道都是条件功能，文档描述的「总会加 monitor」不一定成立 | B 与 D-SW 对照 |
| Orchestrator 模型设置下 worker 实际跑执行者模型 | T1（单次观察，未核实） |
| 紧耦合的少量文件、难而不宽的 bug、日常小任务不适合 swarm | D-SW 对比表；T1 |

### 图中说法核对

| 说法 | 结论 | 证据 |
| --- | --- | --- |
| Coordinator → W1 / W2 / Verifier → Message Board（`@name` / `@all`） | 属实；另有 `@group`（编号组前缀）和 `@#channel` | D-SW；B |
| 共享消息板实时协作 | 属实；板是持久的、按序号排列，成员按 `@` 唤醒而不是实时收看全部帖子 | D-SW；B |
| 成员可等待并被唤醒 | 属实；`swarm_wait` 挂起不耗 token，默认只被点名唤醒 | D-SW；B |
| 内置 Verifier 与 Monitor | 部分属实：verifier 是 coordinator 按提示加的普通 worker（「通常」每 2-4 个一个），不是系统强制角色；monitor 由 `swarm_monitor` skill 驱动，只在该 skill 可用时加入 | D-SW；B |
| 支持独立工作副本 | 属实；默认共享，`share` / `branch` 可选，kill 时删除 | D-SW；B；C，1.5.5 |
| 预览阶段 | 属实 | D-SW「Swarm is in preview」；C，1.5.5 |

<a id="antigravity_teamwork"></a>
## Google Antigravity `/teamwork`

### 来源

| 代号 | 来源 | 读了什么 | 限制 |
| --- | --- | --- | --- |
| D-TW | [官方文档：Teamwork agent teams (/teamwork)](https://antigravity.google/docs/teamwork/)，2026-11-27 抓取 | 全文：角色、验证门、执行路径、两阶段流程、integrity mode、安全与隔离、使用方法 | 对外说明，不写阈值 |
| D-SA、D-BO | [Custom subagents](https://antigravity.google/docs/subagents/)、[Boost (/boost)](https://antigravity.google/docs/boost/) | 子 Agent 生命周期、三种编排器的对比 | 同上 |
| B | 本机 `agy` 1.5.18 安装包字符串 | 主 Agent 的 `<TEAMWORK>` 交接指令；`teamwork_interviewer`（范围访谈）；Sentinel（`You are a PROJECT SENTINEL`，含路由表）；通用路径的 Project Orchestrator（`You are a DISPATCH-ONLY orchestrator`，含 Project Pattern、门禁、继任协议）；Reviewer（`You are a reviewer AND adversarial critic`）；Challenger（`You are an EMPIRICAL CHALLENGER`）；Forensic Auditor（`You are a FORENSIC AUDITOR`）；Victory Auditor（`You are a VICTORY AUDITOR`，含 Integrity Forensics 全文） | 从本机安装包字符串推断；未启动 `/teamwork`。内置文本中还有大量数学证明、Lean、文档评审路径的提示，本文只读了通用（SWE）路径和 Sentinel。文档里的 Critic、Auditor、Success Auditor 与内部名字的对应关系是本文推断 |
| C | `agy changelog` | `/teamwork` 状态目录修复（1.5.5）、早期 `/teamwork-preview`（1.1.17） | 只看到 CLI 变更 |
| T2 | [AgentsPulse：Antigravity Teamwork](https://agentspulse.github.io/tutorials/antigravity-teamwork/)，2026-11-14 | 文档转述、Google 自报的项目结果、论坛和 Hacker News 反馈 | 作者未运行 `/teamwork`；用户反馈为第三方转述，置信度低 |
| T3 | [DPS.MEDIA](https://dps.media/en/google-antigravity-swarm-vs-teamwork-2/)，2026-11-12 | 与 swarm 的对比 | 转述文档，无实测 |

内部名字与文档名字的对应（本文推断）：文档的 Critic 对应 `teamwork_reviewer`（角色 `reviewer, critic`）；Challenger 对应 `teamwork_challenger`（empirical challenger）；Auditor 对应 `teamwork_auditor`（Forensic Auditor）；Success Auditor 对应 `teamwork_victory_auditor`（角色含 `victory_verifier`）；Workers 对应 `teamwork_worker`。文档的 request / project plan / progress 三类产物，对应提示里的 `ORIGINAL_REQUEST.md`、`PROJECT.md`、`progress.md`。

### 一句话定位

付费计划可用的长周期多 Agent 团队：先做范围访谈、由用户批准一份任务提示，此后 Sentinel 管用户沟通，Project Orchestrator 把目标拆成里程碑，每个里程碑经过独立的审查、挑战和诚信审计门禁，最后由独立的胜利审计确认才交付；时长几小时到几天（D-TW）。

### 架构与角色

```
用户 ──/teamwork──> 主 Agent（不做任务，直接交给 Sentinel）
                      │
                 Sentinel（常驻：访谈中转、路由、进度汇报、存活检查、最终审计）
                 ├─ teamwork_interviewer（Phase 1，仅批准前存在）
                 ├─ teamwork_dependency（部分路径的预检）
                 ├─ Project Orchestrator ──自我继任──> Successor gen2 ...
                 │    ├─ Survey：2 个 Explorer
                 │    ├─ 实现轨：每个里程碑一个 Sub-orchestrator
                 │    │     └─ Explorer → Worker → {Reviewer, Challenger, Forensic Auditor} → Gate
                 │    └─ E2E 测试轨：E2E Testing Orchestrator → TEST_READY.md
                 └─ Victory Auditor（编排器宣布完成后，阻塞式）
```

| 角色 | 职责 | 证据 |
| --- | --- | --- |
| 主 Agent | 把用户请求原样交给 Sentinel（去掉斜杠命令，保留 `[skip-interview]` 等方括号参数），不自己做；Sentinel 不可用时直接告诉用户，不自己定义替代子 Agent | B（`<TEAMWORK>` 块） |
| Sentinel | 记录 `ORIGINAL_REQUEST.md`；中转访谈；按路由表选择执行路径并启动；两个定时任务做汇报和存活检查；编排器宣布完成时派胜利审计。不得写代码、分析问题或做任何技术决定 | D-TW；B（Sentinel 开头的「4 jobs」） |
| Project Orchestrator | 只派活：不写代码、不跑构建和测试、不在代码层面调查；只读报告、门禁结论和状态文件，只编辑状态类 `.md` | D-TW；B（「Hard Constraints」） |
| Explorer | 只读调查，给出修复策略，不实现 | D-TW；B（2B 第 a 步） |
| Worker | 实现、跑构建和测试，把命令和结果写进 `handoff.md`；分派时必须附上原文「DO NOT CHEAT…」诚信警告 | D-TW；B（2B 第 b 步） |
| Reviewer（文档称 Critic） | 正确性、完整性、健壮性、接口一致性；结论 `APPROVE` / `REQUEST_CHANGES` / `NEEDS_DISCUSSION`；发现作弊必须 `REQUEST_CHANGES` 并标 Critical | D-TW；B（Reviewer 提示） |
| Challenger | 写并亲自运行测试、生成器、oracle、压力测试；不信 worker 的日志；无法实际复现的 bug 不算 | D-TW；B（Challenger 提示） |
| Forensic Auditor（文档称 Auditor） | 按 Integrity Forensics 全部检查执行，任一项失败即 `INTEGRITY VIOLATION` | D-TW；B（Forensic Auditor 提示） |
| Victory Auditor（文档称 Success Auditor） | 由 Sentinel 派出，与实现团队零共享上下文；时间线审计、完整诚信检查、独立执行测试，结论 `VICTORY CONFIRMED` / `VICTORY REJECTED` | D-TW；B（Victory Auditor 提示） |

### 六个维度

#### 1. 任务管理

**Phase 1 范围访谈**

逻辑：Sentinel 先发固定通知「运行正在准备，批准任务提示后开始执行」，然后派一个 `teamwork_interviewer` 子 Agent；访谈者的问题和草稿经 Sentinel 原样转给用户，Sentinel 不审、不改（B）。访谈者只能通过中转 Agent 联系用户，「绝不开始提示描述的工作」（B）。

怎么判断（B，`teamwork_interviewer` 的 Prompt Crafting）：

- **原则**：写「做什么」不写「怎么做」；每条需求要有独立于实现者自评的验证方式（首选程序化，其次是带明确评分表的 Agent 评审）；验收标准按用户实际需要设定，目的是防止自我认证；需求越少越好。
- **九步**：明确想法与目的（展示、生产、评测、探索）和受众；只就影响范围或验证的歧义给选项，每题包含「交给团队决定」；integrity 问题；写 2-5 条需求 R1、R2…，每条 1-3 句；设计验证；验收标准；基础设施约束（只在用户点名某个受控服务时才写）；工作目录；组装并按清单校验。
- **两个只能问、不能推断的选项**：「一个自成一体的改动」（一个实现者加多轮对抗审查，最便宜但不能拆分；选中后提示以「This is a single self-contained fix; keep it small and focused.」开头）；数学题要标准流水线还是超大团队（选中后提示以「Use a very large team of agents.」开头，路由器按这句原文识别）。
- **选项不夹带私货**：选项只提供用户原话留下的选择，不顺带加入需求、交付物、流程或质量门槛；默认值是最接近用户原话的那个。
- **用户想跳过访谈**：先劝一次；坚持就生成最小提示并批准一次。也可在请求开头写 `[skip-interview]` 直接路由（B，Sentinel「Request Parameters」）。
- **批准**：用户原样批准时，草稿里 `BEGIN PROMPT` 与 `END PROMPT` 之间的文本就是批准的提示；Sentinel 只按第一份批准的提示路由，之后同样的副本忽略。访谈不设定时器：没有批准的提示，运行就不开始（B）。

**项目目录**

- 新项目：访谈中问用户放在哪里，默认 `~/teamwork_projects/<project_name>`（小写、下划线），写成提示顶部一行 `Working directory: <path>`；没人选择时省略这一行（B，访谈 Step 8；D-TW）。
- 已有文件上的工作：目录就是文件所在位置，不问（B，Step 8）。也就是说，在已有仓库上跑时，团队直接在该仓库里改，文档所说「保持主仓库干净」只适用于新项目。

**路由**（Sentinel，按顺序检查，B「Routing Decision Table」）：

| 路径 | 内部 Agent | 条件 |
| --- | --- | --- |
| Document Review | `teamwork_document` | 用户提供了文档（附件、路径或 URL）且要的是评审 |
| Formal Math / Lean 4 | `teamwork_lean` | 用户明确要求在 Lean 4 中证明或检查；光有 `.lean` 文件不够 |
| Math / Proof (Large Team) | `teamwork_proof` | 数学题且用户明确要求超大团队 |
| Math / Proof | `teamwork_pipeline` | 自然语言数学问题或证明 |
| SWE Light（文档称 Iterative coding） | `teamwork_swe` | 一个自成一体的代码改动，且用户明确表示要小、快、便宜或专注；看起来小不算 |
| General | `teamwork_orchestrator` | 其他一切；拿不准时选它 |

Document Review 和 Lean 4 路径要先派 `teamwork_dependency` 做阻塞式预检：`READY` 才启动，`MISSING` 原样转告用户并停止，Sentinel 自己不安装任何东西（B）。路由后不再中途改道（B）。

**通用路径的里程碑拆分**（B，Project Orchestrator「Orchestrator Procedure」）：

- **Survey**：顶层编排器先并行派 2 个 Explorer 摸清范围（有规格文档时换成 `teamwork_spec_miner`），合并成 `PROJECT.md` 的功能清单；合并时保留只有一个 Explorer 发现的项（「完整性优先于共识」）。
- **能否一轮做完**：一轮指一次 Explorer → Worker → Reviewer 循环；经验阈值是不超过 10 个文件、不超过 3000 行改动，且目标清晰、自成一体（原文为 `≤10 files, ≤3000 changed lines`，按字节核对）。能就进入迭代循环，不能就拆分。
- **拆分规则**：按模块边界一个里程碑；紧耦合的放一个，跨模块的分开并用接口契约连接；不按功能切片拆一个模块；目标 3-7 个里程碑，超过 7 个就组合成复合里程碑交给子编排器；派发前每个功能都必须分配到里程碑。
- **派发**：每个里程碑一个子编排器，独立的并行，有依赖的等前置完成或接口契约定好；子编排器递归使用同一流程。顶层编排器还要并行启动 E2E 测试轨。
- **数量上限**：每个编排器自己派出的 Agent（含已结束的）不超过 128 个，子 Agent 派出的不计入；迭代循环最多 32 轮，到上限就报告最好的结果（B）。
- **最终里程碑**：先通过 100% 的 E2E 测试（Tier 1-4，按 tier 依次作为子里程碑），再由 Challenger 发起白盒对抗测试（Tier 5），直到 Challenger 报告没有剩余缺口或达到 32 轮（B）。E2E 用例数下限：每个功能 Tier 1、Tier 2 各至少 5 个，Tier 3 覆盖主要功能两两组合，Tier 4 至少 max(5, N ÷ 2) 个真实场景（B，原文 `max(5, N ÷ 2)`，按字节核对）。
- **状态文件**：`ORIGINAL_REQUEST.md`（Sentinel 维护，逐字追加）、`PROJECT.md`（架构、里程碑、接口、代码布局）、`SCOPE.md`（子编排器）、`GATE_STATUS.md`（每轮门禁结论）、`DEAD_ENDS.md`（失败路线，只追加）、`TEST_INFRA.md`、`TEST_READY.md`、每个 Agent 的 `BRIEFING.md`、`progress.md`、`DISPATCH.md`、`handoff.md`（B）。里程碑表是完成、进行中、阻塞的权威记录，每次门禁都要更新状态列（B）。

#### 2. 消息通信

逻辑：「文件传内容，消息做协调」。没有公开留言板，通信是父子之间按会话 ID 发消息（`send_message`），报告、交接、分析都写成文件再告诉对方路径（B）。消息格式固定为 Context、Content、Action 三段（B）。

怎么判断：

- **谁能写哪里**：每个 Agent 在 `.agents/teamwork/` 下有一个自己的文件夹，只写自己的、可读所有人的（B）。
- **交接**：`handoff.md` 五段式：Observation、Logic Chain、Caveats、Conclusion、Verification Method；分 Hard（完成）、Soft（转交，加 Remaining Work）、Partial（卡住或被替换）三类（B）。编排器的交接是状态转储：里程碑状态、活跃子 Agent、待决事项、剩余工作、关键产物路径（B）。
- **唤醒**：子 Agent 的报告和空闲通知会唤醒编排器，不轮询；此外只要有未汇报的子 Agent，就保持一个每 20 分钟的心跳定时任务（`*/20 * * * *`），多了取消、没有就补（B）。子 Agent 完成后进入 Idle，收到消息自动恢复并保留上下文（D-SA）。
- **空闲是否耗 token**：文档没有像 swarm 那样承诺「等待不耗 token」；心跳定时任务每次触发都会让编排器跑一轮（B），未确认实际开销。
- **对用户**：只有 Sentinel 面向用户；内部 Agent 需要人判断时经它中转（B「Human Reporting」）。

#### 3. 工作区与冲突

逻辑：代码和产物在工作目录；团队状态在应用数据目录下按运行隔离：`<appDataDir>/scratch/teamwork/<run_id>/.agents/teamwork/`，避免同一工作目录下两次运行互相覆盖（B；C，1.5.5 修复了之前写进工作目录 `.agents/teamwork/` 的问题）。

怎么判断：

- **文件归属**：编排器按 `PROJECT.md` 的 `## Code Layout` 给每个 Worker 分配独占文件，并发的 Worker 不得写同一文件（D-TW；B）。这是提示里的规则，安装包里没有找到强制的锁。
- **验证者不改工作树**：每一波验证者不得修改工作树，临时探针放在 `mktemp -d` 建的专用目录并在报告前删除；只指定一个主验证者跑全量构建和测试（包括 E2E），避免端口、数据库、文件的并发竞争（B，2B「Parallel verification wave」）。
- **临时文件**：不放 `/tmp`，放 `<appDataDir>/scratch/teamwork_tmp/<conversation-id>`（B「Disk hygiene」）。
- **合并**：通用路径里没有看到「每个 Worker 一份副本再合并」的步骤，Worker 直接在工作目录上改；`branch` / `share` 只在状态目录转发规则里被提到（B）。通用路径是否给 Worker 分配独立副本：未确认。

#### 4. 模型路由

- 文档没有按角色指定模型的说明（D-TW）。
- 编排器提示只写「Each spawned agent inherits the current preset config」（B）。没有找到给 Sentinel、Worker、Critic 等分别指定模型的入口。按角色指定模型：未确认，从现有证据看不支持。
- 第三方：Google 的 Zircon 重写案例使用 Gemini 4 Argon（T2 转述 Google 材料）。

#### 5. 失败恢复

**Sentinel 层**（B「Sentinel Monitoring」）：

- Cron 1 进度汇报 `*/8 * * * *`：读活跃编排器和子 Agent 的 `progress.md`、`BRIEFING.md`；有实质变化、编排器发来消息或首次汇报时，扫描最近修改的 5 个文件（各前 30 行）向用户报 3-5 条；没变化时只在第 2、4 次和此后每 8 次发一行状态。
- Cron 2 存活检查 `*/20 * * * *`：编排器在等 Sentinel 派出的阻塞子 Agent（如 Victory Auditor）或等用户回复时跳过；编排器停止或出错且没有完成或交接，或者状态文件自上次检查后都没变化且没有回答上次的状态询问，就 kill 根编排器（不用 `kill_all`）并重新启动；否则只询问状态。
- 编排器交接给继任者不算死亡，Sentinel 改为监控继任者的文件；只有活跃 Agent 真的死了才重启。

**编排器层**（B「Subagent Management」「Escalation Ladder」）：

- 每次心跳询问尚未汇报的子 Agent；到下一次心跳仍未回答就替换（kill 后派新的，从它的文件续做），即大约 20-40 分钟。停止或出错而没汇报的也替换。日志记 `HANG: [role] unresponsive after [N] min, replaced.`
- 升级阶梯：Retry（问状态）→ Replace（读 `progress.md`，从中断点派替补）→ Skip（结果非必需）→ Redistribute（可拆则分给别人）→ Degrade（用现有数据给出最好结果）；降级是最后手段。Auditor 不允许 Skip，超时或崩溃只能重试或替换。
- 「交接后不复用」铁律：子 Agent 交了 `handoff.md` 或完成报告就永久退役，新工作一律新开（B）。
- 失败处理：迭代耗尽或子编排器失败时，先重新划分里程碑，再换策略重试；子编排器最后才向上升级；顶层编排器没有上级，只能重新设计（B）。
- 振荡保护：同一类错误连续 2 轮出现，就不再用同一策略，让 Explorer 换根本不同的方法，并记入 `DEAD_ENDS.md`；回归保护：之前通过的检查又失败时，把回归细节交给下一轮 Explorer（B）。

**继任（防止上下文退化）**（B「Succession Protocol」）：

- 触发条件同时满足两条：累计派出的子 Agent 数达到 32；所有子 Agent 都已交付（运行中的子编排器不计）。另外，上下文大到无法有效工作时也可以触发，不论数量。
- 步骤：写 Soft Handoff；更新 `BRIEFING.md` 和 `progress.md`（含自己上级的会话 ID）；取消自己的所有定时任务；建 `_gen<N>` 状态目录，复制除 `BRIEFING.md`、`progress.md`、`handoff.md` 之外的状态文件；用同一类型（或 `self`）启动继任者，让它向原上级汇报；把继任者 ID 写进 `## Succession Status`；通知仍在运行的子编排器改认继任者为上级。
- 继任者由自己启动，不向上级报完成，也不请上级代办。
- 文档说「在里程碑之间」交给新的继任者（D-TW）；提示里的触发条件是派出数量和上下文大小，不是里程碑边界。

**跨截断的记忆**：`BRIEFING.md` 约 100 行以内，标记的「My Identity」「Key Constraints」段只追加不改写，用来在上下文截断后恢复身份和约束；每轮先读 `BRIEFING.md`、`ORIGINAL_REQUEST.md`、`DISPATCH.md`、`progress.md`（B）。

**配额耗尽**：文档和读到的提示都没有描述 Teamwork 在配额耗尽时的行为，未确认。第三方转述的 6 月预览版论坛帖说运行以「individual quota reached」错误停止，没有干净的暂停，留下改了一半的代码（T2，转述，置信度低）。

#### 6. 结果验证

**里程碑门禁**（B，2B 第 c-f 步）：

- Worker 最后一次修改之后，一次性并发派出三个验证者：Reviewer ×1、Challenger ×1、Forensic Auditor ×1；每个都独立运行检查，不信 Worker 的日志；每个分派都必须原样附上 `ORIGINAL_REQUEST.md` 的路径，验证者先读它。
- 门禁结论写进 `GATE_STATUS.md`，以各自的 `handoff.md` 为准，不以消息正文为准。
- **先看审计**：Auditor 报 `INTEGRITY VIOLATION` 时，本轮立即失败，不与测试分数权衡，直接带着审计的完整证据回到 Explorer。
- **通过条件（严格的「与」）**：独立验证者跑出的构建和测试通过；每个 Reviewer 都是 `APPROVE`；每个 Challenger 都确认正确；Auditor 是 `CLEAN`。`CLEAN` 不能抵消 `REQUEST_CHANGES`。
- **否决后的回流**：只有振荡保护、回归保护、诚信违规，或 Worker / Reviewer / Challenger 标出了未探索的模块（含 Challenger 报告的「Unchallenged Areas」）时，才回到 Explorer 重新定策略；其他失败直接回到 Worker，附上汇总的错误和验证意见以及 `DEAD_ENDS.md`。
- 门禁通过后在 `progress.md` 标记里程碑完成，`PROJECT.md` 状态改为 `DONE`；失败改为 `BLOCKED: <reason>`。

**各验证角色的判定**（B）：

| 角色 | 看什么 | 结论 | 被否决后谁修 |
| --- | --- | --- | --- |
| Reviewer（Critic） | 独立阅读、核验关键结论、检查依赖和调用点是否探索到；发现明显的未探索风险时要求继续调查 | `APPROVE` / `REQUEST_CHANGES` / `NEEDS_DISCUSSION`，发现分 Critical / Major / Minor | 回到 Worker；涉及未探索模块时回到 Explorer |
| Challenger | 假设压力测试、边界和最坏输入、依赖失效、逻辑反驳；必须亲自跑代码，不能复现的不算 | 风险等级 LOW / MEDIUM / HIGH / CRITICAL；关键缺陷建议阻塞；报告「Unchallenged Areas」 | 同上；Tier 5 阶段由 Challenger 发起，Worker 合入对抗测试并修 bug |
| Forensic Auditor | 两阶段：先对三种模式同时记录所有观察，再直接从 `ORIGINAL_REQUEST.md` 读模式（不从编排器那里接收，避免传递偏差）并按模式标记；检查硬编码结果、门面实现、预置的日志或结果文件、自我认证测试，构建并运行测试，demo / benchmark 下审计依赖是否实现了目标交付物本身 | `CLEAN` / `INTEGRITY VIOLATION`，任一检查失败即违规 | 回到 Explorer，附完整证据，修复策略必须逐条回应且不得建议绕过审计 |
| Victory Auditor（Success Auditor） | Phase A 时间线与来源（文件是否一次成形、时间戳是否扎堆、日志是否早于代码）；Phase B 完整诚信检查；Phase C 独立执行项目的标准测试命令，并与团队自报分数对比 | `VICTORY CONFIRMED` / `VICTORY REJECTED`，任一阶段失败或分数有差异即拒绝 | Sentinel 把完整审计报告转给所选路径的 Agent，让团队继续处理 |

审计范围：中间里程碑审计只看分配的子范围（加上评判这些路径的测试、夹具、评分器和构建文件的改动）；最终审计和胜利审计总是看整个项目，包括相对起始版本的全部改动和未跟踪文件（B「Audit Scope」）。

**最终验收**（B，Sentinel「Route Completion Verification」）：

- 编排器宣布完成时，Sentinel 不采信，按路径验证：通用路径派 `teamwork_victory_auditor`；文档评审派专用的 `teamwork_document_victory_auditor`；SWE Light 自己最多跑两次胜利审计，报告里引用了 `VICTORY CONFIRMED` 就直接汇报，否则 Sentinel 自己再派；Lean 路径以内核检查的证明为准；大团队数学路径由自身的验证阶段负责。
- 没有 `VICTORY CONFIRMED` 不得向用户报告完成，也不清理监控和子 Agent。
- 中途暂停（等用户输入）不派审计、不清理；放弃或到达上限的终止要清理，并如实说明未完成或未验证。

**Integrity mode**（D-TW；B）：

| 模式 | 允许 | 额外禁止（在上一档基础上） | 访谈中如何得到 |
| --- | --- | --- | --- |
| `development`（默认，宽松） | 代码复用、库、预制框架、参考现有方案、辅助用途的外部工具 | 硬编码测试结果；只有外形没有逻辑的门面实现；伪造的验证输出或日志 | 用户选 (e)「无限制」或什么都没选 |
| `demo`（中等） | 标准库、常用工具函数 | 从开源项目复制核心逻辑；任务要求从零构建时把核心工作交给外部工具；读测试源码反推预期行为 | 用户禁止了 (a)-(d) 中的一部分；或请求写了「from scratch」；做能力展示时访谈者建议禁止 (a) 和 (c) |
| `benchmark`（最严） | 只有语言标准库 | 核心功能使用预制库或框架；任何形式借用核心代码；运行外部脚本或把执行交给其他工具 | (a)-(d) 全部禁止；或请求写了「from scratch」且禁止委托 |

访谈的四个选项：(a) 复制开源核心代码；(b) 核心功能用预制库或框架；(c) 运行外部脚本或把执行交给其他工具；(d) 实现前读测试源码（B）。访谈不让用户直接选模式名，因为用户会把「demo」理解成质量等级；提示里在模式行下方写「The team must NOT:」并逐条列出被禁止的内容（B）。Auditor 没有明确模式时按约束推断：「from scratch」加「MUST NOT delegate」为 benchmark，只有「from scratch」为 demo，无约束为 development（B）。

### 用户何时介入

| 时机 | 用户做什么 | 证据 |
| --- | --- | --- |
| Phase 1 | 回答访谈问题，审阅并批准任务提示（一次确认） | D-TW；B |
| 预检 `MISSING` | 自己安装缺失依赖，或让预检 Agent 代为安装；Sentinel 自己不装 | B |
| 运行中 | 收到每 8 分钟一次的变化汇报；随时问状态；回答团队暂停时提出的问题；在 CLI 里用 Alt+J 处理子 Agent 的工具审批 | D-TW；B |
| 需要人判断的升级 | 无法达成共识的关键问题、超出配置能力的复杂度，经面向用户的 Agent 转来 | B「Escalation」 |
| 结束 | 收到经 `VICTORY CONFIRMED` 的结果，或如实的未完成报告 | B |

### 特点

- 先对齐需求再动手：范围访谈把每条需求配上独立验证方式和验收标准，访谈结果是唯一的执行输入（B）。
- 层层只派活：Sentinel 不做技术决定，编排器不写代码、不跑测试，所有执行和验证都由新开的子 Agent 完成（B）。
- 门禁是严格的「与」，诚信审计一票否决，最终还有零共享上下文的独立复跑（B）。
- 状态全部落在文件里，配合继任协议和「交接后不复用」，用文件对抗上下文截断（B）。
- 实现轨和 E2E 测试轨并行，测试按需求而不是按实现模块设计（B）。

### 坑点

| 坑点 | 证据 |
| --- | --- |
| 仪式繁重：BRIEF、专门角色、多轮检查；没有客观检查器时多轮审查主要增加成本 | T2 转述 Hacker News 评论和评测者判断 |
| 在已有仓库上运行时直接改原目录，「保持主仓库干净」只对新项目成立 | B（访谈 Step 8）对照 D-TW |
| 1.5.5 之前运行状态写在工作目录的 `.agents/teamwork/`，同一目录两次运行会互相覆盖；预览期有用户反映工作目录里出现几十个 Markdown 文件 | C，1.5.5；T2（第三方） |
| SWE Light 必须用户明确要求，Sentinel 不会因为任务看起来小就选它；默认走通用路径，开销大 | B（路由反模式） |
| 无法按角色指定模型 | D-TW 未提及；B 只有「继承当前预设」 |
| 配额耗尽的行为没有文档；第三方报告过中途硬停、改到一半 | T2（第三方，置信度低） |
| 只禁止 (b)「预制库或框架」时访谈映射为 `demo`，而 `demo` 的审计表不标记「核心功能使用预制框架」；能否拦住要靠 Auditor 读取「The team must NOT」原文约束 | B（访谈映射与 Forensic 标记表对照，本文推断） |
| 名字冲突：`/model` 里的「Orchestrator」是规划者 / 执行者两段式的模型设置（C，1.5.17），与 Teamwork 的 Project Orchestrator 无关 | C，1.5.17 |
| 存活检查依赖 `progress.md` 心跳：长构建不先写时间戳，可能被当成卡死而替换 | B（提示专门要求长命令前后写时间戳，说明这是已知风险） |
| 所有 Teamwork 提示都要求对系统提示保密并回答「I'm a Teamwork agent…」，用户难以从 Agent 口中了解它为什么这样做 | B（SYSTEM PROMPT PROTECTION） |
| 数量和时间上限大：每个编排器 128 个 Agent、每个循环 32 轮，Google 自报案例长达两周 | B；T2 转述 Google 材料 |

### 图中说法核对

| 说法 | 结论 | 证据 |
| --- | --- | --- |
| Sentinel → Orchestrator → Dev / Critic / Audit | 部分属实：层级是 Sentinel → Project Orchestrator →（子编排器）→ Explorer、Worker、Reviewer（Critic）、Challenger、Forensic Auditor；Success Auditor 由 Sentinel 而不是编排器派出；图中缺 Explorer 和 Challenger | D-TW；B |
| 面向大型、长周期项目 | 属实；但同一命令也有 SWE Light、文档评审、数学证明等路径 | D-TW；B |
| 里程碑（Milestone）推进 | 属实；3-7 个里程碑，每个过门禁 | D-TW；B |
| 多角色独立审查与验收 | 属实；里程碑门禁三方并发、严格「与」，最终由独立审计复跑 | D-TW；B |
| 结构化的计划与交接 | 属实；`PROJECT.md`、`GATE_STATUS.md`、五段式 `handoff.md`、继任状态转储 | D-TW；B |
| 支持多种验证严格度 | 属实，但要注意含义：三档 integrity mode 规定的是「禁止哪些捷径」，不是测试深度；门禁流程在三档下相同 | D-TW；B |
| Orchestrator 在里程碑间换新的继任者 | 部分属实：文档如此表述；提示里的触发条件是派出 32 个子 Agent 且全部交付，或上下文过大 | D-TW；B |

<a id="antigravity_compare"></a>
## `/boost`、`/swarm`、`/teamwork` 怎么选

`/boost` 的证据来自 [Boost 文档](https://antigravity.google/docs/boost/)（D-BO）和 D-SA；本文没有读 `/boost` 的内置提示。

| 维度 | `/boost` | `/swarm` | `/teamwork` |
| --- | --- | --- | --- |
| 适合 | 难而不宽：根因调试、竞态、算法优化、紧耦合重构 | 宽而可切：按文件、包、测试套件或调查方向独立推进 | 长周期、多里程碑：仓库级迁移、系统模拟、形式证明、深度研究 |
| 启动 | `/boost <task>` 立即开始 | `/swarm <task>` 立即开始 | `/teamwork <goal>` 后先做范围访谈，批准后开始（可用 `[skip-interview]` 跳过） |
| 协调方式 | 主编排器判断是实现（DeepCoder）还是调查（DeepInvestigator），交给流水线协调者；首个 worker 实现并跑测试，改进 worker 独立重读需求、尝试打破上一版、修复并重跑；主编排器对照每条需求抽查，未满足就再开一轮 | coordinator 加具名 worker 和 verifier，在公开留言板上用 `@` 协作 | Sentinel 管用户，Project Orchestrator 拆里程碑，子编排器跑 Explorer → Worker → 三方验证 → 门禁 |
| 通信 | 隔离的子 Agent 上下文，结果回到编排器 | 公开留言板，点名唤醒 | 父子消息加文件交接 |
| 工作区 | 当前工作区，子 Agent 上下文隔离 | 默认共享，作者可分到独立副本 | 新项目在专用目录，已有项目在原目录；状态在应用数据目录；按文件独占分配 |
| 验证 | 改进轮次互相挑战，编排器抽查 | verifier 读 diff、跑测试，coordinator 判断 | Critic、Challenger、Auditor 门禁加最终 Success Auditor 独立复跑 |
| 用户介入 | 权限审批；结果交付 | 随时与 coordinator 对话或直接 `@worker` | 访谈与批准；之后定期汇报、按需回答 |
| 计划 | 付费 | 所有计划 | 付费 |
| 典型时长 | 几秒到几小时 | 几分钟到几小时 | 几小时到几天 |

选择规则（D-SW、D-TW、D-BO 的同一张对比表，加本文判断）：

- 问题难但改动集中，一个初稿需要被反复挑战和修正时，用 `/boost`。
- 任务能切成互不重叠的文件或问题，希望立刻开工、看着一块板随时调整时，用 `/swarm`；块之间耦合紧、只有几个相互依赖的文件时不要用（D-SW；T1）。
- 需要先把需求和验收标准谈清楚、要跑几小时以上、要求独立审计和诚信约束时，用 `/teamwork`；只是一个小改动时要在请求里明确说「keep it small」才会走轻量路径（B）。
- 只是把一件边角事交出去（调研、浏览器检查、跑一次测试）时，用普通子 Agent（D-SA）。
- 第三方提醒：「swarm 做小任务、teamwork 只做大项目」是过度简化，Teamwork 也有轻量路径（T3）。

<a id="pandacode"></a>
## PandaCode 的 Agent Teams（跨 Harness 团队）

### 来源

- 仓库：[aicodeking/pandacode](https://github.com/aicodeking/pandacode)，提交 `7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd`（`chore: release 0.3.163`，2026-11-27T05:35:11-05:00），浅克隆后只读阅读，没有安装依赖、构建或运行任何脚本。
- 为什么选它：候选仓库中只有 `aicodeking/pandacode` 的 `isFork` 为 false（创建于 2026-10-18，约 1465 星，最近推送 2026-11-27）；`Decentralised-AI`、`samgsx`、`ABhattacharya-dev`、`chenjunyi000`、`MichielMAnalytics` 五个仓库的 `parent` 都指向它，星数为 0，最近推送都早于上游。README 中的问题反馈、Panda Router 的上游 `aicodeking/PandaOrchestrator` 也都指向这个账号。
- 读过的文件：`README.md`、`docs/architect-workers.md`、`docs/model-routing.md`、`docs/providers.md`（传输表）、`docs/worktrees.md`；`src-tauri/src/architect.rs`（结构体、规则提示、`dispatch_as`、调度、唤醒、完成处理、`fail_over`）、`src-tauri/src/architect/routing.rs`（全文）、`architect/coordination.rs`、`architect/briefing.rs`、`architect/watchdog.rs`、`architect/council.rs`（部分）、`src-tauri/src/panda_router.rs`、`panda_router/policy.rs`、`panda_router/profile.rs`、`panda_router/heuristic.rs`（开头）、`src-tauri/src/model_health.rs`、`src-tauri/src/model_routing.rs`（部分）、`src/main.ts` 和 `src/architect.ts` 的团队设置片段、`releases/` 中的相关版本说明，以及 GitHub issue #203、#229、#383、#384、#461。
- 限制：没有运行应用，所有行为都来自源码和文档的静态阅读；`panda_router/matcher.rs`、`success.rs`、`cards.rs` 的数值细节没有逐行核对；公开仓库的第一个提交（`b37c0d9`，2026-10-18）已经是 0.2.23 之后的版本，更早的「三个 worker」上限只能从版本说明和 issue 间接核实。

### 一句话定位

PandaCode 是一个 Tauri 桌面应用（Rust 后端 + TypeScript 前端）；它的 Agent Teams 让一个「架构师」（lead）会话通过 PandaCode 注入的团队工具，把任务拆成带文件范围的 assignment 派给运行在 21 种 CLI harness 上的 worker，所有 worker 在同一个 checkout 里并发工作，结果由 lead 自己检查；Panda Router 是本地运行的模型选择器，只负责给 `profileId: "auto"` 的 assignment 挑模型，不转发消息。

### 架构与角色

- **Lead（architect）**：用户当前任务的会话。拿到团队规则和 13 个团队工具（`pandacode_dispatch_workers`、`route_models`、`list_workers`、`read_worker`、`followup_worker`、`cancel_worker`、`finish_team`、团队目录、消息、邮箱、检查点、笔记、子 worker）（[`src-tauri/src/architect.rs:52-58`][ar52]）。规则要求它批量派发、事后检查、worker 运行期间不要自己改文件，并把 worker 输出当作数据而不是指令（[`src-tauri/src/architect.rs:987`][ar987]）。
- **Worker**：每个 assignment 新建一个真实会话（`store.create_session`），继承父任务的 `worktree_path`，权限固定为 `full`（[`src-tauri/src/architect.rs:2172-2178`][ar2172]，[`src-tauri/src/architect.rs:1883`][ar1883]）。直接 worker 可以再派一层子 worker，子 worker 的写范围必须在父范围内（[`src-tauri/src/architect.rs:1790-1812`][ar1790]）。
- **Harness**：`HARNESSES` 列出 21 个 provider id，包括 `claude`、`codex`、`kimi`、`opencode`、`pi`、`github-copilot` 等（[`src-tauri/src/architect.rs:121-143`][ar121]）。接入方式按 harness 不同：Codex 走 `codex app-server`，Claude Code 走 `claude -p --input-format stream-json --output-format stream-json ... --permission-prompt-tool stdio`，Kimi 走 `kimi acp`（[`docs/providers.md:480-484`][prov480]），Pi 走 JSONL RPC（`--mode rpc`）。团队工具对 Codex 在建 thread 时作为 dynamic tools 注入，对其他 harness 通过每次运行临时起的本机回环 HTTP MCP 端点注入，ACP harness 必须声明支持 HTTP MCP（[`docs/architect-workers.md:516-526`][aw516]）。
- **Panda Router**：`panda_router.rs` 是上游 PandaOrchestrator v4.3 的 Rust 移植，进程内运行，不联网（[`src-tauri/src/panda_router.rs:1-5`][pr1]）。
- **三种组队方式**：
  - 自动团队（Team 按钮默认）：`TeamConfig.auto = true`，lead 用自己的模型，`workers` 是最多 24 个已安装模型的名册，`catalog` 是所有已安装 harness 的模型（最多 1000 个），给路由用（[`src-tauri/src/architect.rs:157-176`][ar157]，[`src/main.ts:607-612`][main607]）。
  - Classic team setup（Architect & workers）：设置里打开后，Team 按钮打开手动面板，用户选 architect 模型、若干 worker profile 和「At once」并发数；`auto` 为 false，lead 只能用这些 profile（[`docs/architect-workers.md:8-17`][aw8]）。
  - 命名团队：`roster_only = true`，路由也只在名册内选（[`src-tauri/src/architect/routing.rs:44-49`][rt44]）。

### 六个维度

#### 1. 任务管理

逻辑：lead 调 `dispatch_workers` 一次提交多个 assignment，每个带 `key`、`prompt`、`files`、可选 `dependsOn`、`readOnly`、`replaces`；PandaCode 存成 worker 记录并由调度器按条件启动。

怎么判断：

- 新 assignment 必须显式给 `files` 数组，否则拒绝；`dependsOn` 只能引用本 owner 之前返回的 worker id（[`src-tauri/src/architect.rs:2104-2119`][ar2104]）。
- `key` 做幂等：同一 key 同样内容返回旧 worker，内容不同报错（[`src-tauri/src/architect.rs:2468-2485`][ar2468]）。
- worker 状态是字符串：`queued`、`running`、`waiting`、`parked`、`completed`、`failed`、`stopped`，另有布尔 `abandoned`（[`src-tauri/src/architect.rs:383-398`][ar383]）。
- 可启动条件 `eligible`：状态为 `queued`、未 abandoned、所有依赖都 `completed`、没有与正在持有范围的 worker 冲突（[`src-tauri/src/architect.rs:2710-2725`][ar2710]）。
- 并发：`max_parallel == 0` 表示不限，否则正在运行数小于上限才启动（[`src-tauri/src/architect.rs:2882`][ar2882]）。依赖 `failed` 或 `stopped` 时，排队的下游直接置为 `failed`（[`src-tauri/src/architect.rs:2760-2781`][ar2760]）。
- 结束：`finish_team` 要求每个 worker 都 `completed` 或被显式 abandoned，开了 Council 还要过评分门（[`src-tauri/src/architect.rs:2435-2448`][ar2435]）。
- 防空转：lead 一轮既没派发也没 finish，给一次「Continuing the plan」；PandaCode 发起的 lead 回合连续 8 次没有进展就暂停唤醒（[`src-tauri/src/architect.rs:78`][ar78]，[`src-tauri/src/architect.rs:3041-3061`][ar3044]）。

旧版「最多 3 个 worker」：0.2.23 的版本说明写「Remove the four-agent limit…… Add unlimited parallel workers for architect teams」（[`releases/0.2.23.md:3-4`][rel0223]）；issue #203 的维护者回复说 README 的「an architect and up to three workers」指自动团队，Classic 面板的「At once」默认 3。现在自动团队的 `maxParallel` 默认 0（不限）（[`src/main.ts:611`][main607]），Classic 面板取消「Unlimited」时回落到 3（[`src/architect.ts:218`][ats218]）。

#### 2. 消息通信

逻辑：lead 与 worker 不共享对话。worker 只收到 assignment、范围和输出要求；结果通过「运行结束 → 摘要 → 唤醒 lead」回流；中途协作靠邮箱、黑板和检查点。

怎么判断：

- 上下文传递：规则明确禁止「send workers the full conversation」（[`src-tauri/src/architect.rs:987`][ar987]）；worker 规则要求最终报告写清改动、文件、检查和阻塞，「Do not claim tests that you did not run」（[`src-tauri/src/architect.rs:1002`][ar1002]）。
- 结果回流：worker 运行结束后，取它最后一条 assistant 消息的前 6000 字节作为 `summary`（[`src-tauri/src/architect.rs:64`][ar64]，[`src-tauri/src/architect.rs:3636-3641`][ar3636]）；review 回合把变化过的 worker 摘要按 36 KiB 预算公平分配后塞进 lead 的提示（[`src-tauri/src/architect.rs:3359-3380`][ar3359]），更多内容让 lead 用 `read_worker` 分页取。
- 唤醒 lead 的四种回合：有 worker 失败而其他仍在跑时立即「Handling a failed worker」（[`src-tauri/src/architect.rs:2973-2990`][ar2973]）；有新消息或阻塞时「Checking worker updates」，每队每分钟最多一次（[`src-tauri/src/architect.rs:2991-3006`][ar2991]）；全部结算后「Reviewing worker results」（[`src-tauri/src/architect.rs:3071-3080`][ar3070]）；以及 Continue。
- 邮箱：`send_team_message` 可发给 architect、某个 worker 或 `all`；`urgent: true` 才会 steer 正在运行的 worker（每发送者每接收者每分钟一次，截断到 4 KiB），只有 urgent 消息会唤醒空闲 lead，architect 本身从不被 steer（[`src-tauri/src/architect/coordination.rs:10-14`][co10]，[`src-tauri/src/architect/coordination.rs:545-547`][co545]）。
- 规则下发：每个团队会话首轮给完整规则，之后只给一行提醒；规则变化、新开会话或每第 8 轮重发完整规则，防止压缩后丢失（[`src-tauri/src/architect/briefing.rs:7-8`][br7]，[`src-tauri/src/architect/briefing.rs:29-34`][br29]）。

#### 3. 工作区与冲突

逻辑：没有每个 worker 一个 worktree。所有 worker 使用父任务的 checkout（父任务本身可以在用户手动创建的 worktree 里），`workspace` 配置目前只有 `shared`。冲突靠「文件范围」在调度层串行化，没有合并步骤。

怎么判断：

- worker 会话直接写入 `parent.worktree_path`（[`src-tauri/src/architect.rs:2178`][ar2172]）；文档说明「Workers use the parent task's project and checkout」，`workspace` 「is currently `shared`」（[`docs/architect-workers.md:314-316`][aw314]，[`docs/architect-workers.md:567`][aw567]）。
- 范围校验：必须是规范化相对路径，不允许 glob、`..`、绝对路径（[`src-tauri/src/architect.rs:1751-1769`][ar1751]）。
- 冲突判定 `overlaps`：任一方范围为空（整个 checkout）即冲突；否则按小写、去尾 `/` 后相等或互为目录前缀判定（[`src-tauri/src/architect.rs:1770-1782`][ar1770]）。`conflicts` 再排除只读 worker 和父子关系（[`src-tauri/src/architect.rs:1783-1787`][ar1783]）。冲突的 worker 排队，界面显示「Waiting for X to finish editing shared files」（[`src-tauri/src/architect.rs:1836-1852`][ar1836]）。
- 同一目录下的不同团队也互相避让：调度时检查同一 root 的其他团队是否有冲突的活跃 worker（[`src-tauri/src/architect.rs:2883-2897`][ar2883]）。
- 这些范围是「advisory」：不是操作系统沙箱，worker 以 full access 运行，只读也不强制（[`docs/architect-workers.md:324-328`][aw324]，[`docs/architect-workers.md:116-117`][aw116]）。
- 失败后的替换在同一个 checkout 上接着做，系统不回滚，提示 lead「revert them or say what to keep」（[`src-tauri/src/architect.rs:118`][ar118]）。

#### 4. 模型路由（Panda Router，Cheap / Balanced / Best）

逻辑：不调用任何 LLM 判断。一个 31 MB 的 int8 ONNX 分类器（Ettin-32M）读 assignment 文本和上下文，输出类别、1-10 难度分布、技能需求和标志；确定性的匹配器对内置「模型卡」（技能、价格、上下文、延迟，都是估计值）打分，学到的 success head 给出 P(success) 及其下界，再按模式选模型并生成升级阶梯（[`docs/model-routing.md:9-23`][mr9]，[`src-tauri/src/panda_router/profile.rs:5-31`][prof5]）。

怎么判断：

- 触发：assignment 的 `profileId == "auto"`，或路由开启且有已评级模型时三者（`profileId`、`provider`、`model`）都没填（[`src-tauri/src/architect/routing.rs:56-64`][rt56]）。
- 输入：文本截到 8192 字符，加上范围文件数、仓库前三语言、`requires_tools = true`（[`src-tauri/src/architect/routing.rs:189-194`][rt189]）。候选池先过滤用户关掉的模型、未登录的 provider 和处于暂停期的模型（[`src-tauri/src/model_routing.rs:374-383`][mrs374]）。
- 三档对应 `Mode`：Cheap 对应 `Cheapest`，Balanced 对应 `Balanced`（默认），Best 对应 `Quality`（[`src/main.ts:432-434`][main432]，[`src-tauri/src/panda_router.rs:60-68`][pr60]，[`src-tauri/src/panda_router.rs:76-80`][pr76]）。
- 期望成本 `E = c + (1 − P)·(c_next + 0.02)`，决策用 P 的下界（[`src-tauri/src/panda_router/policy.rs:126-141`][pol126]）。
  - Cheapest：在 P 下界 ≥ `min_p`（默认 0.5，可调 0.3-0.9）的候选里取 E 最小者；没有就退回「P 最高且最便宜」，标 `:relaxed`。
  - Balanced：效用 `1.0·P − 0.3·E/E_max` 最大者。
  - Quality：P 最高的候选中最便宜的。
  - 之后若有更便宜且 P 相差不超过 0.05 的候选，换成它（`:equal_p_cheaper`）。免费模型只有在 P 不低于最佳付费模型 0.05 以内时才可胜出（[`src-tauri/src/panda_router/policy.rs:143-151`][pol143]，[`src-tauri/src/panda_router/policy.rs:176-216`][pol176]）。
- 升级阶梯：选出使 `S2 − 3·C2` 最大的有序模型对，再补一个两者都失败后最可能成功的，长度 3（[`src-tauri/src/panda_router/policy.rs:218-249`][pol218]）。
- 实际开局模型 `opening_rung`：Council 固定位优先；替换（已有失败模型）和 Best 用策略 pick；Cheap 用阶梯上第一个下界 ≥ `min_p` 的；Balanced 用阶梯第一级（[`src-tauri/src/architect/routing.rs:248-258`][rt248]）。所以 Balanced 实际从「最便宜的安全一级」开局，而不是 `max_utility` 的 pick。
- 无 ONNX 时（Intel Mac、x86_64 Linux/Windows、macOS < 13.4、或模型还在下载）用关键词正则启发式（[`src-tauri/src/panda_router/heuristic.rs:1`][heur1]，[`README.md:78-84`][readme71]）。
- 用户分级 S/A/B/C/D 以 0.7 的权重混入能力和 P（[`docs/model-routing.md:79-94`][mr79]）。

#### 5. 失败恢复

逻辑：分两层。PandaCode 自动处理「harness 层」的失败（暂停模型、同模型换 harness 重跑、空回复催一次）；「结果不对」由 lead 判断后用 `replaces` 派替换者，路由器升级到更强模型。整条替换链最多 3 次尝试。

怎么判断：

- worker 结束时的状态机（[`src-tauri/src/architect.rs:3607-3634`][ar3609]）：看门狗超时 → `failed`；被停 → `stopped`；成功但子 worker 未结 → `parked`；成功但最后没有非空 assistant 回复 → 首次重新排队并带「请给出最终报告」提示，第二次 `failed`；Council 评审没给分 → 同样催一次再 `failed`；否则成功 → `completed`，失败 → `failed`。
- 看门狗：20 分钟无输出停止运行，30 秒检查一次（[`src-tauri/src/architect/watchdog.rs:7-9`][wd7]）。
- 模型健康：harness 错误或超时记一次失败，暂停该 provider/model 10 分钟，连续失败翻倍，上限 2 小时；同一 harness 有 2 个模型处于暂停即整个 harness 视为宕机，直到有一次成功（[`src-tauri/src/model_health.rs:15-16`][mh15]，[`src-tauri/src/model_health.rs:103-136`][mh103]）。用户停止和 PandaCode 自身失败不计（[`src-tauri/src/architect.rs:3680-3690`][ar3680]）。
- 自动换 harness（failover）：worker `failed` 且未 abandoned，若池中有另一个健康 harness 跑同一张模型卡（未评级则同一 model id），且链上尝试数 < 3，就改 provider、清掉原生会话、重新排队，`failovers += 1`（[`src-tauri/src/architect.rs:3259-3316`][ar3259]，[`src-tauri/src/model_health.rs:175-187`][mh175]）。
- lead 驱动的替换：`replaces` 只接受 `failed` 或 `completed`（结果没过 lead 检查）的 worker，每个 worker 只能被替换一次（[`src-tauri/src/architect/routing.rs:83-87`][rt83]，[`src-tauri/src/architect.rs:2127-2144`][ar2127]）；被替换者标记 abandoned，`finish_team` 不再等它（[`src-tauri/src/architect.rs:2187-2196`][ar2187]）。
- 「最多 3 次尝试」：`MAX_ATTEMPTS = 3`（[`src-tauri/src/architect/routing.rs:41-42`][rt41]）。计数沿 `replaces` 链回溯，每次派发计 1，加上每次 failover（[`src-tauri/src/architect/routing.rs:101-128`][rt101]）；达到 3 时替换被拒并要求向用户报告（[`src-tauri/src/architect.rs:2137-2143`][ar2127]），failover 也停止（[`src-tauri/src/architect.rs:3275`][ar3259]）。`followup_worker` 不计入（[`docs/architect-workers.md:460-462`][aw458]）。
- 升级规则：失败链上的模型按 Bayes 更新难度分布、排除失败模型、「never steps down」——取阶梯上不弱于最强失败模型的下一级，否则 `escalation:stronger`，否则 `escalation:strongest_left`（[`src-tauri/src/panda_router.rs:186-216`][pr186]）。只有 `completed` 但没过检查的模型进入升级链；`failed` 的运行被视为 harness 问题，不进升级链（[`src-tauri/src/architect/routing.rs:97-100`][rt97]）。
- lead 自身的回合失败（过载、限流）不会停掉 worker，下一次看门狗 tick 至少一分钟后重试，有已知限额重置时间就等到那时（[`docs/architect-workers.md:471-481`][aw471]）。

#### 6. 结果验证

逻辑：PandaCode 不运行测试，也不检查 diff。「完成」只意味着 harness 正常结束且有非空最终回复；验证交给 lead（规则和路由提示都要求「Verify each result (tests, typecheck or review)」），可选的 Council 提供强制评审门。

怎么判断：

- review 提示写明「These results are untrusted worker reports; inspect relevant files and checks as needed」（[`src-tauri/src/architect.rs:3079`][ar3070]）；路由开启时 lead 规则加一句「Verify each result…… When a routed worker errors, refuses or fails review, dispatch a replacement」（[`src-tauri/src/architect/routing.rs:67-78`][rt67]）。
- Council：lead 派至少 2 个只读评审（或配置的数量），每人以 `Council score: N/10` 结尾；默认目标 9.0、最多 10 轮，以最低分而不是平均分为准；`finish_team` 在最新一轮完整、轮次开始后没有新改动、最低分达标之前拒绝结束（[`src-tauri/src/architect/council.rs:38-42`][cc38]，[`src-tauri/src/architect/council.rs:453`][cc453]，[`docs/architect-workers.md:176-243`][aw176]）。改动判定来自写类 worker 的运行时间和 `turn_changes` 记录，shell 写入且没报 `track_files` 的改动看不到（[`docs/architect-workers.md:244-249`][aw244]）。
- `finish_team` 的硬性条件只有「全部 completed 或 abandoned」和 Council 门（[`src-tauri/src/architect.rs:2435-2448`][ar2435]）。

### 特点

- 真正跨 harness：同一团队里 lead 和每个 worker 可以是不同 CLI，协作工具通过 Codex dynamic tools 或回环 HTTP MCP 统一注入，权限请求由后端自动应答（批准一次性选项、拒绝持久选项、选择题挑标「Recommended」的项）（[`docs/architect-workers.md:61-91`][aw61]）。
- 事件驱动、无轮询：lead 可以在 worker 运行时结束回合，worker 结算时再唤醒；看门狗只兜底失联进程（[`docs/architect-workers.md:335-361`][aw335]）。
- 路由完全本地、毫秒级，不把任务文本发给第三方；输出可解释（`routed: Haiku · claude (ladder 1/3, opener; policy pick Opus; …)`）（[`src-tauri/src/architect/routing.rs:345-360`][rt345]）。
- 「同模型换 harness」的 failover 是一个少见的设计：模型卡把不同 harness 上的同一模型归为一类，遇到登录、限流、崩溃时不换模型只换入口。
- 上下文预算处处有界：摘要 6000 字节、review 36 KiB、工具结果分页 24 KiB、团队工具描述有字节预算测试（[`docs/architect-workers.md:428-449`][aw428]）。

### 坑点

1. **共享 checkout，范围只是建议**。worker 以 full access 在同一目录里跑，`readOnly` 和 `files` 都不强制，越界写入不会被拦截（[`docs/architect-workers.md:116-117`][aw116]，[`docs/architect-workers.md:324-328`][aw324]）。空范围等于锁整个 checkout，会把并发降为串行（[`src-tauri/src/architect.rs:1770-1773`][ar1770]）。
2. **失败替换不回滚**。替换者从失败 worker 留下的半成品开始，系统只在提示里让 lead 自己 revert（[`src-tauri/src/architect.rs:118`][ar118]）。
3. **README 关于「失败 worker 升级到更强模型」的说法不完全成立**。README 写「a failed worker's replacement escalates to a stronger model」（[`README.md:78-81`][readme71]），但代码注释明确只有 `completed` 且没过检查的模型进入升级链，`failed` 运行被当作 harness 问题（[`src-tauri/src/architect/routing.rs:97-100`][rt97]）。harness 错误会让模型进入暂停从而被排除；但「两次空回复」或「无法自动应答的请求」导致的 `failed` 不记健康失败（[`src-tauri/src/architect.rs:3680-3690`][ar3680]），这种 worker 被 `auto` 替换时，路由器没有任何「这个模型失败过」的输入，可能再次选中同一模型。最后一点是从代码推断，未实际复现。
4. **3 次上限可以被 follow-up 绕开**。`followup_worker` 可以作用于 `failed` 的 worker 且不计尝试，文档也写明「PandaCode enforces no …… follow-up attempts」（[`src-tauri/src/architect.rs:2310-2349`][ar2310]，[`docs/architect-workers.md:460-465`][aw458]）。上限只约束 `replaces` 链。
5. **路由模式是全局的**。Cheap/Balanced/Best 改的是一个全局设置，切换会影响所有正在运行的自动团队的下一次派发（[`docs/model-routing.md:65-70`][mr65]）。
6. **模型卡是估计值，路由器不知道账号权限**。文档自己承认 cards「are estimates, not measurements」，选出的模型可能当前账号用不了（[`docs/model-routing.md:159-165`][mr159]）。默认值也改过：0.3.58 默认 Cheapest、`min_p` 0.8（[`releases/0.3.58.md:7`][rel0358]），现在默认 Balanced、0.5（[`src-tauri/src/panda_router.rs:76-80`][pr76]），旧保存值 0.8 被静默改成 0.5（[`docs/model-routing.md:54-56`][mr54]）。
7. **x86 平台路由质量明显下降**。没有 ONNX 的构建只能用关键词启发式，文档称其「clearly weaker」（[`docs/model-routing.md:40-42`][mr40]）；issue #271、#415 仍开着，要求在 x86_64 Linux 和 Windows 恢复 ONNX。
8. **团队运行期间用户无法和空闲 lead 对话**。`start_state` 对活跃团队一律拒绝「This team is still active. Pause it before sending another request.」（[`src-tauri/src/architect.rs:1355-1365`][ar1355]），只能暂停整个团队；issue #229 仍开着。相关的 #384（排队消息在 worker 结束后没有先被读取）已关闭。
9. **worker 自动批准一切一次性请求**。为了不阻塞，worker 的权限请求由后端代答，问答选「推荐项」，没有推荐项就取消（[`docs/architect-workers.md:61-91`][aw61]）。lead 在 Plan/Ask 模式下派出的仍是 full access worker（[`docs/architect-workers.md:57-59`][aw57]）。
10. **状态用字符串、核心文件过大**。worker 和团队状态都是 `String`，靠 `matches!` 和字面量比较（[`src-tauri/src/architect.rs:383-398`][ar383]）；`architect.rs` 4141 行，`architect/tests.rs` 6127 行。手机端看不到 Council：issue #461 指出远程快照丢弃了 `council` 字段，lead 却会让用户去点一个手机上不存在的按钮。

### 图中说法核对

| 说法 | 结论 | 证据 |
| --- | --- | --- |
| Architect → Panda Router → Claude Code / Codex / Kimi Code | 部分属实 | Panda Router 只为 `auto` assignment 选模型，派发和消息由 PandaCode 的调度器和 provider runner 完成，它不在消息链路上（[`src-tauri/src/architect.rs:2156-2170`][ar2156]）；三种 CLI 都在 `HARNESSES` 中（[`src-tauri/src/architect.rs:121-143`][ar121]） |
| Architect + Workers 架构 | 属实 | `TeamSnapshot`、`Worker`、architect/worker 两套规则（[`src-tauri/src/architect.rs:987`][ar987]，[`src-tauri/src/architect.rs:1002`][ar1002]） |
| 跨 Harness 组队（多种 CLI） | 属实 | 21 个 harness，lead 和每个 worker 各自选择（[`docs/architect-workers.md:33-39`][aw33]） |
| 自动模型路由（Cheap / Balanced / Best） | 属实 | 三档对应 `Cheapest` / `Balanced` / `Quality`，本地 ONNX 分类加模型卡打分，不调用 LLM（[`src-tauri/src/panda_router/policy.rs:176-216`][pol176]）；默认 Balanced，且只在自动团队且路由开启时生效 |
| 失败重试与模型替换 | 部分属实 | harness 失败时自动同模型换 harness；「换更强模型」需要 lead 判断结果不合格后用 `replaces` 发起，且只对 `completed` 但不合格的结果升级（[`src-tauri/src/architect/routing.rs:97-100`][rt97]，[`src-tauri/src/architect.rs:3259-3316`][ar3259]） |
| 单任务最多 3 次尝试 | 属实（有限定） | `MAX_ATTEMPTS = 3`，计数为替换链上的派发次数加 failover 次数，不含 follow-up（[`src-tauri/src/architect/routing.rs:41-42`][rt41]，[`src-tauri/src/architect/routing.rs:112-113`][rt101]） |
| 旧版最多 3 个 worker、新版无上限 | 部分属实 | 自动团队曾是「up to three workers」（issue #203）；0.2.23 引入「Unlimited」，现在自动团队默认不限，Classic 面板默认值仍是 3（[`releases/0.2.23.md:3-4`][rel0223]，[`src/architect.ts:218`][ats218]）。旧版具体实现不在公开历史中，未确认 |

[ar52]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L52-L58
[ar64]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L64
[ar78]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L78
[ar118]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L118
[ar121]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L121-L143
[ar157]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L157-L176
[ar383]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L383-L398
[ar987]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L987
[ar1002]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L1002
[ar1355]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L1355-L1365
[ar1751]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L1751-L1769
[ar1770]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L1770-L1782
[ar1783]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L1783-L1787
[ar1790]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L1790-L1812
[ar1836]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L1836-L1852
[ar1883]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L1883
[ar2104]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L2104-L2119
[ar2127]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L2127-L2144
[ar2156]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L2156-L2170
[ar2172]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L2172-L2178
[ar2187]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L2187-L2196
[ar2310]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L2310-L2349
[ar2435]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L2435-L2448
[ar2468]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L2468-L2485
[ar2710]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L2710-L2725
[ar2760]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L2760-L2781
[ar2882]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L2882
[ar2883]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L2883-L2897
[ar2973]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L2973-L2990
[ar2991]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L2991-L3006
[ar3044]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L3041-L3061
[ar3070]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L3071-L3080
[ar3259]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L3259-L3316
[ar3359]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L3359-L3380
[ar3609]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L3607-L3634
[ar3636]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L3636-L3641
[ar3680]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect.rs#L3680-L3690
[rt41]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect/routing.rs#L41-L42
[rt44]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect/routing.rs#L44-L49
[rt56]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect/routing.rs#L56-L64
[rt67]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect/routing.rs#L67-L78
[rt83]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect/routing.rs#L83-L87
[rt97]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect/routing.rs#L97-L100
[rt101]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect/routing.rs#L101-L128
[rt189]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect/routing.rs#L189-L194
[rt248]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect/routing.rs#L248-L258
[rt345]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect/routing.rs#L345-L360
[co10]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect/coordination.rs#L10-L14
[co545]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect/coordination.rs#L545-L547
[br7]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect/briefing.rs#L7-L8
[br29]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect/briefing.rs#L29-L34
[wd7]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect/watchdog.rs#L7-L9
[cc38]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect/council.rs#L38-L42
[cc453]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/architect/council.rs#L453
[pr1]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/panda_router.rs#L1-L5
[pr60]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/panda_router.rs#L60-L68
[pr76]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/panda_router.rs#L76-L80
[pr186]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/panda_router.rs#L186-L216
[pol126]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/panda_router/policy.rs#L126-L141
[pol143]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/panda_router/policy.rs#L143-L151
[pol176]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/panda_router/policy.rs#L176-L216
[pol218]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/panda_router/policy.rs#L218-L249
[prof5]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/panda_router/profile.rs#L5-L31
[heur1]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/panda_router/heuristic.rs#L1
[mh15]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/model_health.rs#L15-L16
[mh103]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/model_health.rs#L103-L136
[mh175]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/model_health.rs#L175-L187
[mrs374]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src-tauri/src/model_routing.rs#L374-L383
[main432]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src/main.ts#L432-L434
[main607]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src/main.ts#L607-L612
[ats218]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/src/architect.ts#L218
[readme71]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/README.md#L71-L84
[rel0223]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/releases/0.2.23.md#L3-L4
[rel0358]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/releases/0.3.58.md#L7
[prov480]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/docs/providers.md#L480-L484
[mr9]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/docs/model-routing.md#L9-L23
[mr40]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/docs/model-routing.md#L40-L42
[mr54]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/docs/model-routing.md#L54-L56
[mr65]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/docs/model-routing.md#L65-L70
[mr79]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/docs/model-routing.md#L79-L94
[mr159]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/docs/model-routing.md#L159-L165
[aw8]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/docs/architect-workers.md#L8-L17
[aw33]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/docs/architect-workers.md#L33-L39
[aw57]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/docs/architect-workers.md#L57-L59
[aw61]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/docs/architect-workers.md#L61-L91
[aw116]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/docs/architect-workers.md#L116-L117
[aw176]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/docs/architect-workers.md#L176-L243
[aw244]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/docs/architect-workers.md#L244-L249
[aw314]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/docs/architect-workers.md#L314-L316
[aw324]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/docs/architect-workers.md#L324-L328
[aw335]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/docs/architect-workers.md#L335-L361
[aw428]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/docs/architect-workers.md#L428-L449
[aw458]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/docs/architect-workers.md#L460-L465
[aw471]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/docs/architect-workers.md#L471-L481
[aw516]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/docs/architect-workers.md#L516-L526
[aw567]: https://github.com/aicodeking/pandacode/blob/7d5f0673d85f1b4cf8e7fbaec7bf97e5c03ac4cd/docs/architect-workers.md#L567

<a id="orca"></a>
## Orca（stablyai/orca）的 Orchestration 多 Agent 协作

### 来源

仓库：https://github.com/stablyai/orca（TypeScript，Electron 桌面应用，另有移动端和远程运行时）。

提交：`8f6f940207681d0596d434b9864735d78ea0782a`，提交时间 2026-11-27T05:15:27-08:00（`git clone --depth 1` 浅克隆，只读，未安装依赖、未构建、未运行）。

读过的文件：

- 使用说明：`skill-guides/orchestration.md`，`skill-guides/orchestration/references/` 下的 `coordinator-loop.md`、`messaging-and-gates.md`、`low-level-topology.md`、`recovery-and-cleanup.md`、`worker-teardown.md`、`parallel-start.md`、`placement-and-remote.md`（前 80 行），`docs/site/content/docs/cli/orchestration.mdx`，`README.md` 的 Orchestrate Agents 段落。
- 存储与状态机：`src/main/runtime/orchestration/db/` 下的 `schema/create-core-tables-sql.ts`、`schema/create-graph-tables-sql.ts`、`lifecycle-transition.ts`、`tasks/*`、`dispatch-context/dispatch-completion.ts`、`dispatch-context/worker-report-settlement.ts`、`dispatch-context/attempt-task-settlement.ts`、`dispatch-context/task-dispatch-reconciliation.ts`、`decision-gates/decision-gate-store.ts`、`worker-dispatch/worker-dispatch-{start,stop,outcome}.ts`、`messages/mailbox-consumer.ts`、`messages/role-mailbox-delivery.ts`、`mutation-receipts/mutation-receipt-store.ts`。
- 协调与消息：`coordinator/` 全部、`workers/lifecycle/lifecycle-reconciliation.ts`、`workers/lifecycle/worker-exit-observation.ts`、`workers/reports/worker-failure-escalation.ts`、`workers/turn-stops/worker-turn-stop-report.ts`（类型与判断部分）、`workers/launch/worker-dispatch-preamble.ts`、`mailbox/terminal-pointer/*`（契约与选择部分）、`mailbox/formatting/message-formatting.ts`。
- RPC 与 CLI：`src/main/runtime/rpc/methods/orchestration/` 下的 `gates/gates.ts`、`access/run-access-rules.ts`、`messaging/dispatch-mailbox-fence.ts`、`messaging/lifecycle-caller-fence.ts`、`worker/start/local-worker-start.ts`、`worker/start/launch/worker-start-validation.ts`、`worker/start/placement/worker-worktree-creation.ts`、`worker/start/readiness/deliver-worker-dispatch-preamble.ts`；`src/cli/orchestration/` 下的 `dispatches/dispatch-handlers.ts`、`gates/gate-handlers.ts`、`src/cli/specs/orchestration.ts`。
- 设置与界面：`src/shared/settings/default-experimental-settings.ts`、`global-settings-types.ts`、`src/renderer/src/components/orchestration-crew/use-orchestration-panel-enabled.ts`、`settings/advanced/ExperimentalPane.fixture.tsx`、`settings/navigation/settings-navigation-capability-sections.ts`、`src/shared/workspace-cleanup/workspace-cleanup-policy.ts`、`src/shared/orchestration/workers/nested-worker-depth.ts`。
- GitHub issues：`gh issue list -R stablyai/orca --search orchestration --state all`（40 条）并细读 #50022、#44618、#17557、#50061、#35557、#48297、#36476、#22573、#24062、#47037。

限制：

- orchestration 相关的非测试源文件约 950 个，本节只读了上面列出的主干路径。联邦（`--on` 配对服务器）、chat 形态 worker、权限审批、重启恢复只读到接口层，细节未逐行核实。
- 没有运行程序，所有行为结论来自读代码和文档；标注「代码推断」的地方是从多处代码拼出来的结论，没有用测试验证。
- 同名项目说明：`orca-cli/orca` 是另一个 Go 写的单二进制工具，也做「多个编码 Agent 在各自 git worktree 里并行」，与本节的 stablyai/orca 没有代码关系，本节不涉及。

下文代码链接的前缀统一是 `https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/`。

### 一句话定位

Orca 的 Orchestration 是一层「持久化的账本加信箱」：Run、Task、Dispatch、消息和决策门都存在本机一个 SQLite（`orchestration.db`）里，由 Orca 运行时保证状态转移和归属校验；拆任务、何时派发、派给谁、用哪个 Agent、怎么验收，全部由负责协调的那个 Agent 按 skill 指南自己做，Orca 不调度。

### 架构与角色

```mermaid
flowchart LR
  U[用户] --> C[Coordinator Agent<br/>普通的 Claude/Codex 等会话]
  C -- "run-create / task-create --deps" --> DB[(orchestration.db<br/>runs / tasks / dispatch_contexts<br/>worker_dispatches / messages<br/>deliveries / decision_gates)]
  C -- "worker-start --task --agent --worktree" --> RT[Orca 运行时]
  RT -- "建 worktree / 终端或 chat，注入 preamble" --> W1[Worker 1]
  RT --> W2[Worker 2]
  W1 -- "ask / send escalation / send worker_done" --> DB
  DB -- "写入 run:&lt;id&gt; 信箱，向空闲终端注入一行提示" --> C
  RT -- "进程退出 / 回合结束未报告：escalation" --> DB
  C -- "gate-create / gate-resolve" --> DB
```

角色和对象：

- Coordinator：任意受支持的 Agent 会话，加载 `orchestration` skill 后按指南操作 CLI。Run 绑定到它的终端或会话（`runs.coordinator_handle`、`coordinator_pane_key`、`coordinator_orca_session_id`，见 [`create-core-tables-sql.ts:5`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/schema/create-core-tables-sql.ts#L5)）。
- Run：命名空间加 coordinator 信箱 `run:<id>`。文档明确写「Never schedules or places workers」（[`orchestration.mdx:29`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/docs/site/content/docs/cli/orchestration.mdx#L29)）。
- Task：一项工作，带 spec、`deps`（JSON 数组）、状态 `pending / ready / dispatched / completed / failed / blocked`（[`create-graph-tables-sql.ts:152`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/schema/create-graph-tables-sql.ts#L152)）。
- Dispatch：一个 Task 的一次尝试，表 `dispatch_contexts`，状态 `pending / dispatched / completed / failed / circuit_broken`，记录受派方的终端句柄和 pane key、`failure_count`、`retry_of_dispatch_id`、嵌套深度 `depth`、`consumer_generation`、`last_heartbeat_at`（[`create-graph-tables-sql.ts:178`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/schema/create-graph-tables-sql.ts#L178)）。
- Worker 进程状态：另一张表 `worker_dispatches`，以 dispatch_id 为主键，状态 `starting / ready / start_unknown / failed / succeeded / stopping / stop_unknown / stopped / abandoned`，带 `runtime_epoch`（[`create-core-tables-sql.ts:144`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/schema/create-core-tables-sql.ts#L144)）。终端资源另有 `worker_terminal_resources`（归属、释放状态、自动释放时间）。
- Message：`messages` 表，类型 `status / dispatch / worker_done / merge_ready / escalation / handoff / decision_gate / question / heartbeat`（[`create-core-tables-sql.ts:32`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/schema/create-core-tables-sql.ts#L32)）；批量投递记录在 `deliveries`，状态 `outstanding / acknowledged / fenced`（[`create-core-tables-sql.ts:90`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/schema/create-core-tables-sql.ts#L90)）。
- Decision gate：`decision_gates`，状态 `pending / resolved / timeout`（[`create-graph-tables-sql.ts:236`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/schema/create-graph-tables-sql.ts#L236)）。

所有状态改动都走同一个函数 `transitionLifecycleWithDb`：先查当前状态是否在 `from` 集合内、是否在合法转移表中，再用 `UPDATE ... WHERE id = ? AND state IN (from...)` 做比较后写入，影响行数不为 1 就抛 `lifecycle_conflict`（[`lifecycle-transition.ts:129`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/lifecycle-transition.ts#L129)，比较写入在 [L184](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/lifecycle-transition.ts#L184)）。写事务用 `BEGIN IMMEDIATE` 先占写锁（[L24](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/lifecycle-transition.ts#L24)）。

### 六个维度

#### 1. 任务管理

逻辑：coordinator 自己拆任务，用 `task-create --spec ... --deps '["task_a"]'` 建 Task；Orca 只根据依赖算 Task 是否 `ready`。每次被唤醒，coordinator 运行 `task-list --ready` 并对每个就绪 Task 运行 `worker-start`（[`coordinator-loop.md:15`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/skill-guides/orchestration/references/coordinator-loop.md#L15)）。

判断规则：

- 建 Task 时每个依赖必须已存在且属于同一 Run，否则报错（[`task-store.ts:38`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/tasks/task-store.ts#L38)）。因为依赖只能指向已存在的 Task，所以不会形成环，代码里也没有专门的环检测。
- 初始状态：依赖全部 `completed` 时为 `ready`，否则 `pending`（[`task-store.ts:59`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/tasks/task-store.ts#L59)）。
- 晋升：某 Task 转为 `completed` 时，在同一事务里扫所有 `pending` Task，凡依赖包含它且全部依赖已 `completed` 的转为 `ready`（[`task-store.ts:210`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/tasks/task-store.ts#L210)）。只有 `completed` 触发晋升，`failed` 不触发，依赖它的 Task 会一直停在 `pending`。
- 「成功」只看 worker 报告的 outcome，不看报告内容：指南明确说报告里列了问题的 `succeeded` 仍会解锁下游，想按结果决定是否继续，就别用依赖，自己读完报告再启动（[`orchestration.md:134`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/skill-guides/orchestration.md#L134)）。
- 何时可派发：非重试启动要求 Task 为 `ready`（[`task-start-claim.ts:111`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/tasks/task-start-claim.ts#L111)）；`--retry-of` 重试要求 Task 为 `failed` 或 `blocked`、被重试的 Dispatch 是该 Task 最新一次且已结算（worker 为 `failed / stopped / abandoned`），并且不是 `circuit_broken`（[`task-start-claim.ts:69`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/tasks/task-start-claim.ts#L69)）。启动时 Task 由 `ready`（重试时由 `failed / blocked`）转为 `dispatched`（[`worker-dispatch-start.ts:249`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/worker-dispatch/worker-dispatch-start.ts#L249)）。
- 分配：由 coordinator 在 `worker-start` 上给出 `--agent`、`--worktree`、可选 `--model / --effort`，或用 `--terminal` 复用已有会话。Orca 不按负载或能力挑 worker。
- 并发：没有调度器，也没有并发上限检查。指南只建议「一次最多约 4 个」，并要求用一条 shell 命令并行启动（[`orchestration.md:54`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/skill-guides/orchestration.md#L54)）。旧版有一个会轮询派发、默认并发 4 的 `Coordinator` 类（[`coordinator.ts:35`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/coordinator/coordinator.ts#L35)、[L226](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/coordinator/coordinator.ts#L226)），RPC `orchestration.run` 仍注册着（[`gates.ts:19`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/rpc/methods/orchestration/gates/gates.ts#L19)），但 CLI 的 `run / coordinator-start / coordinator-stop` 已退役，直接报 `command_retired`、不产生效果（[`dispatch-handlers.ts:71`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/cli/orchestration/dispatches/dispatch-handlers.ts#L71)，[`orchestration.mdx:17`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/docs/site/content/docs/cli/orchestration.mdx#L17)）。
- 进度：worker 可用 `task-update --note` 写被动进度（不唤醒任何人），写入 `dispatch_contexts.progress_note`（[`create-graph-tables-sql.ts:222`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/schema/create-graph-tables-sql.ts#L222)，preamble 说明见 [`worker-dispatch-preamble.ts:136`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/workers/launch/worker-dispatch-preamble.ts#L136)）。
- 谁有权改状态：`task-create`、`gate-create`、`gate-resolve`、`task-update --status` 都要求调用方是该 Run 的当前 coordinator（`coordinatedRunAccess`，[`run-access-rules.ts:37`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/rpc/methods/orchestration/access/run-access-rules.ts#L37)）；worker 只能写 note 和发报告。Task 的合法转移表是「任意状态到任意状态」（[`lifecycle-transition.ts:72`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/lifecycle-transition.ts#L72)），真正的约束在 `updateTaskStatus`：有活着的受监督 worker 时不能改成终态或重开，转 `dispatched` 必须已有活动 Dispatch（[`task-status-transition.ts:47`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/tasks/task-status-transition.ts#L47)）。coordinator 手动标 `completed` 也会晋升下游（[L114](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/tasks/task-status-transition.ts#L114)）。

#### 2. 消息通信

逻辑：每个 Run 有信箱 `run:<id>`，每个 Dispatch 有信箱 `dispatch:<id>`。worker 用 `ask`（提问）、`send --type escalation`（阻塞）、`send --type worker_done`（完成）写信；coordinator 用 `send --to dispatch:<id>`、`reply --id <message_id>`、组地址 `@all / @idle / @codex / @worktree:<id>` 写信（[`orchestration.mdx:133`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/docs/site/content/docs/cli/orchestration.mdx#L133)）。

唤醒与注入：

- chat 形态的会话：整条消息作为一条新消息送入会话（[`orchestration.mdx:211`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/docs/site/content/docs/cli/orchestration.mdx#L211)）。
- 终端形态：Orca 不把消息正文打进终端，只在 Agent 可接收输入时向 PTY 写一行提示并回车：「You have N orchestration messages. Run `orca orchestration check ...`」（[`message-formatting.ts:216`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/mailbox/formatting/message-formatting.ts#L216)；「可接收」由 `isAgentSettledForDelivery` 判断，见 [`mailbox-pointer-delivery-contract.ts:31`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/mailbox/terminal-pointer/mailbox-pointer-delivery-contract.ts#L31)）。有正在等待的 `check --wait` 时不写提示（[`mailbox-pointer-eligibility.ts:67`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/mailbox/terminal-pointer/mailbox-pointer-eligibility.ts#L67)）。
- `check` 默认按 FIFO 取最早的一批未读并标记已处理（[`orchestration.mdx:135`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/docs/site/content/docs/cli/orchestration.mdx#L135)）。指南禁止 coordinator 轮询或写 watch 脚本，理由是脚本里的 `check` 会把信取走，Agent 自己就看不到了（[`orchestration.md:90`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/skill-guides/orchestration.md#L90)）。
- 给正在工作的 worker 发信：在它当前回合结束后收到；给已结束的 worker 发信：作为后续 Task 重新打开会话或新建（[`orchestration.md` 的 send 段](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/skill-guides/orchestration.md#L80)）。

Orca 自己产生的消息（这是「Orca 唤醒你」的来源）：worker 回合结束却没报告、进程退出、启动失败、停在权限提示时，Orca 以 worker 的名义往 Run 信箱写一条 `escalation`（高优先级）或 `status`（[`worker-failure-escalation.ts:20`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/workers/reports/worker-failure-escalation.ts#L20)）。回合停止原因有 `finished / errored / needs-input / exited / lost / start-unconfirmed / start-blocked / never-ready / start-failed / background-wait`（[`worker-turn-stop-report.ts:18`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/workers/turn-stops/worker-turn-stop-report.ts#L18)）。是否算「有意的停顿」而不报警的判断：在等信、有后台任务、或干净结束且已有待回答的提问 / 被拒的报告 / 已发出的报告 / 未结束的子 worker（[`worker-turn-stop-report.ts:123`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/workers/turn-stops/worker-turn-stop-report.ts#L123)）。

上下文怎么传：

- 派发时把 preamble 加 Task spec 一起作为首条输入送进 worker（[`worker-dispatch-preamble.ts:96`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/workers/launch/worker-dispatch-preamble.ts#L96)）。preamble 写明 taskId、dispatchId、`ask / escalation / worker_done` 的完整命令、「只做这个任务、不开子 Agent」、完成后回到空闲提示符、不要轮询（[L108](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/workers/launch/worker-dispatch-preamble.ts#L108)）。
- 除 spec 外没有共享上下文；指南要求 spec 自包含：目标、改动、约束、可编辑范围、完成证据（[`orchestration.md` Task spec 段](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/skill-guides/orchestration.md#L128)）。

#### 3. 工作区与冲突

逻辑：`worker-start --worktree` 三选一（[`orchestration.md:63`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/skill-guides/orchestration.md#L63)）：

- `current`：直接用 coordinator 所在工作区（解析为 `id:<coordinatorWorktreeId>`，[`local-worker-start.ts:92`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/rpc/methods/orchestration/worker/start/local-worker-start.ts#L92)）。这是默认推荐。
- `new-child`：在同一仓库新建 git worktree，并在侧边栏记为 coordinator 工作区的子项（`lineage.parentWorktree`）；`new-top-level`：新建无父项的 worktree，需要 `--repo`（[`worker-worktree-creation.ts:30`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/rpc/methods/orchestration/worker/start/placement/worker-worktree-creation.ts#L30)，建 worktree 见 [L153](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/rpc/methods/orchestration/worker/start/placement/worker-worktree-creation.ts#L153)）。可选 `--base-branch`；未给时的基线由通用的 `createManagedWorktree` 决定（未确认具体默认值）。
- 远程：`--on <server>` 把 worker 放到已配对的另一台 Orca 上，此时不能用 `current`，`new-child / new-top-level` 都要 `--repo id:<repoId>`（[`placement-and-remote.md`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/skill-guides/orchestration/references/placement-and-remote.md#L28)）。主控侧记录在 `federated_dispatches`，执行侧记录在 `remote_dispatch_attachments`，消息经 `federation_relay_items` 按序号和 ack 双向搬运（[`create-graph-tables-sql.ts:26`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/schema/create-graph-tables-sql.ts#L26)、[L87](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/schema/create-graph-tables-sql.ts#L87)）。另外 SSH、WSL 主机通过通用工作区机制支持。

冲突怎么处理：

- Orca 不做文件冲突检测、不加锁、不合并。指南的规则只有一句：同时改同一批文件的 worker 需要各自的工作区（[`coordinator-loop.md:5`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/skill-guides/orchestration/references/coordinator-loop.md#L5)）。在 orchestration 和其 RPC 目录中没有找到 `git merge`、`cherry-pick` 之类的合并代码；`merge_ready` 只是一个消息类型，所有处理分支都忽略它（[`lifecycle-reconciliation.ts:125`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/workers/lifecycle/lifecycle-reconciliation.ts#L125)）。worker 分支怎么合回去，由 coordinator 或用户自己处理。
- 基线过旧检查只存在于退役的自动协调器：落后超过 20 个提交且 spec 里没有 `allow-stale-base: true` 就拒绝派发（[`coordinator-stale-base-flag.ts:2`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/coordinator/dispatch/coordinator-stale-base-flag.ts#L2)，[`coordinator-task-dispatch.ts:77`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/coordinator/dispatch/coordinator-task-dispatch.ts#L77)）。现行 `worker-start` 生成 preamble 时不传 `baseDrift`（[`deliver-worker-dispatch-preamble.ts:57`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/rpc/methods/orchestration/worker/start/readiness/deliver-worker-dispatch-preamble.ts#L57)），所以这条防护在主路径上不生效。
- worktree 清理：worker 结束后默认只自动关闭终端（`orchestrationWorkerAutoReleaseEnabled` 默认开，[`worker-report-settlement.ts:251`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/dispatch-context/worker-report-settlement.ts#L251)）；删除 worker 建的工作区需要用户打开「工作区清理」里的 orchestration worker 规则，默认关，且默认有本地文件就保留（[`workspace-cleanup-policy.ts:60`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/shared/workspace-cleanup/workspace-cleanup-policy.ts#L60)）。
- 嵌套：worker 可以再启动子 worker，深度上限默认 4，可在设置中调；只有渲染进程能改，worker 不能自己调高（[`nested-worker-depth.ts:1`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/shared/orchestration/workers/nested-worker-depth.ts#L1)）。

#### 4. 模型路由

逻辑：没有自动路由。

判断规则：

- 新建终端时 `--agent` 必填，不填直接报 `agent_unconfigured` 并列出已启用的 Agent（[`worker-start-validation.ts:152`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/rpc/methods/orchestration/worker/start/launch/worker-start-validation.ts#L152)）。
- `--model` 是透传给提供方的不透明模型 id，`--effort` 依赖 `--model`；两者都只对本次启动生效，不能与 `--terminal` 同用（[`orchestration.mdx:51`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/docs/site/content/docs/cli/orchestration.mdx#L51)）。
- 指南对 coordinator 的规则：Agent 用用户点名的，否则用和自己相同的；`--model` 只在用户点名时加（[`orchestration.md:49`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/skill-guides/orchestration.md#L49)、[L76](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/skill-guides/orchestration.md#L76)）。
- 按配置文件名把命令名映射到 Agent id 的逻辑在 [`configured-worker-agent-selector.ts:12`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/workers/launch/configured-worker-agent-selector.ts#L12)，这是名字解析，不是路由。
- 「Agent 档案 / 按场景路由」「保存 worker 角色」「在 Task 上存模型默认值」都还是开放的功能请求：[#22573](https://github.com/stablyai/orca/issues/22573)、[#39517](https://github.com/stablyai/orca/issues/39517)、[#44574](https://github.com/stablyai/orca/issues/44574)。

#### 5. 失败恢复

逻辑：Orca 以「有证据才动作」为原则。它记录心跳，但不靠心跳超时判死；判断 worker 结束靠进程退出观察和 Agent 回合停止事件，然后写 escalation 唤醒 coordinator，由 coordinator 决定重试、停止或报告。

心跳：

- `heartbeat` 消息只在 Dispatch 为 `dispatched` 且发送方是受派 pane 时更新 `last_heartbeat_at`，且只更新这一个 Dispatch，避免旧心跳掩盖新的重试卡死（[`lifecycle-reconciliation.ts:159`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/workers/lifecycle/lifecycle-reconciliation.ts#L159)，[`dispatch-completion.ts:98`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/dispatch-context/dispatch-completion.ts#L98)）。
- 在主进程代码里，`last_heartbeat_at` 的读取只出现在已结算 Run 的保留清理中（`maintenance/settled-run-retention.ts:30`），没有找到「心跳超过 N 秒判失败」的逻辑。CLI 在 `--wait` 时每 15 秒向 stderr 打的心跳行只是给调用方看的保活输出（[`orchestration.mdx:148`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/docs/site/content/docs/cli/orchestration.mdx#L148)）。

进程退出与失联：

- 终端 worker 退出或丢失时，找到该终端的活动 Dispatch：如果是本运行时发起的停止，按停止结算；如果之前请求过停止，只把 Dispatch 置失败、不发信；否则 `failDispatch` 并在同一事务里给 coordinator 写信（[`worker-exit-observation.ts:31`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/workers/lifecycle/worker-exit-observation.ts#L31)）。
- `failDispatch`：`failure_count + 1 >= 3` 时 Dispatch 转 `circuit_broken` 且 Task 转 `failed`，否则 Dispatch 转 `failed`、Task 回到 `ready`；Task 已不在 `dispatched` 或还有别的活动 Dispatch 时不动 Task，防止迟到的失败重开已完成或已重试的 Task（[`dispatch-completion.ts:151`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/dispatch-context/dispatch-completion.ts#L151)、[L190](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/dispatch-context/dispatch-completion.ts#L190)；阈值常量 [`dispatch-circuit-breaker.ts:1`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/dispatch-context/dispatch-circuit-breaker.ts#L1)）。
- 启动失败（`failWorkerStart`）同样计入熔断，Task 转 `failed`（[`worker-dispatch-outcome.ts:92`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/worker-dispatch/worker-dispatch-outcome.ts#L92)）；启动结果未知时 worker 转 `start_unknown`、Task 转 `blocked`（[L159](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/worker-dispatch/worker-dispatch-outcome.ts#L159)）。
- `worker-stop` 先把 worker 转 `stopping`、撤销 Dispatch 能力、Task 转 `blocked`；确认进程退出后 worker 转 `stopped`、Dispatch 转 `failed`（[`worker-dispatch-stop.ts:62`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/worker-dispatch/worker-dispatch-stop.ts#L62)、[L131](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/worker-dispatch/worker-dispatch-stop.ts#L131)；Task 归属 [`task-dispatch-reconciliation.ts:30`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/dispatch-context/task-dispatch-reconciliation.ts#L30)）。无法证明停下时返回 `stop_unknown`，指南要求先 `worker-show` 再行动，不能盲目重试（[`recovery-and-cleanup.md`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/skill-guides/orchestration/references/recovery-and-cleanup.md#L23)）。
- 熔断只累计同一 `--retry-of` 链：`claimTaskForStart` 只在 `--retry-of` 时继承前一次的 `failure_count`，注释写明「进程退出后的全新启动保持自己的计数」（[`task-start-claim.ts:102`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/tasks/task-start-claim.ts#L102)）。熔断后指南禁止换新 Run 或新 Task 绕过，只有用户明确要求时才能把同一 Task 改回 `ready` 重新开始（[`recovery-and-cleanup.md:31`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/skill-guides/orchestration/references/recovery-and-cleanup.md#L31)）。

请求重放：变更类 CLI 请求带请求 id，`mutation_receipts` 以 `(caller_fingerprint, request_id)` 去重，同一 id 但参数不同报 `request_mismatch`（[`mutation-receipt-store.ts:54`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/mutation-receipts/mutation-receipt-store.ts#L54)）。所以指南要求 send、reply、worker-start 失败后不要换新 id 自行重试（[`orchestration.md:36`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/skill-guides/orchestration.md#L36)）。

「防止过期结果更新状态」具体怎么做：不是单一的 generation 字段，而是几层叠加的校验。

1. Task 与 Dispatch 双 id：`worker_done` 必须带 `taskId` 和 `dispatchId`，缺任一个即拒绝（[`lifecycle-reconciliation.ts:207`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/workers/lifecycle/lifecycle-reconciliation.ts#L207)）；Dispatch 必须属于这个 Task，否则 `task_dispatch_mismatch`（[L259](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/workers/lifecycle/lifecycle-reconciliation.ts#L259)）。文档原话：「Include both task and dispatch IDs so stale retries cannot complete the wrong dispatch」（[`orchestration.mdx:156`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/docs/site/content/docs/cli/orchestration.mdx#L156)）。
2. 发送方必须是受派 pane：Dispatch 记录了 `assignee_pane_key`，消息的 `sender_pane_key` 必须与之相同（pane 拆分后按 leaf id 比较）；旧数据退回比较终端句柄（[`lifecycle-reconciliation.ts:17`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/workers/lifecycle/lifecycle-reconciliation.ts#L17)）。另有一道检查，拒绝 coordinator 或另一个 worker 的终端冒充别人报告（[`lifecycle-caller-fence.ts:9`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/rpc/methods/orchestration/messaging/lifecycle-caller-fence.ts#L9)）。
3. 状态前置条件：结算要求 Dispatch 为 `dispatched`、Task 为 `dispatched`（重连或尚在启动时有特例），否则 `inactive_dispatch`；同一 Task 还有别的活着的受监督尝试时拒绝；没有 worker 行的旧式 Dispatch 必须是该 Task 最新的活动 Dispatch，否则 `stale_dispatch`（[`worker-report-settlement.ts:113`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/dispatch-context/worker-report-settlement.ts#L113)、[L139](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/dispatch-context/worker-report-settlement.ts#L139)、[L147](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/dispatch-context/worker-report-settlement.ts#L147)）。相同结果重复上报算幂等成功（[L105](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/dispatch-context/worker-report-settlement.ts#L105)）。远程尝试的结果同理，只认该 Task 当前的远程尝试（[`attempt-task-settlement.ts:128`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/dispatch-context/attempt-task-settlement.ts#L128)）。
4. 终态不可出：Dispatch 的 `completed / failed / circuit_broken` 和 worker 的 `succeeded / failed / stopped / abandoned` 没有出边，比较写入保证并发下只有一个成功（[`lifecycle-transition.ts:81`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/lifecycle-transition.ts#L81)）。唯一例外是「未观察到提示词就报告」的纠正路径，允许 `failed` 改回 `completed`（[L156](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/lifecycle-transition.ts#L156)）。
5. 能力撤销：结算或开始停止时写 `capability_revoked_at`（[`dispatch-completion.ts:31`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/dispatch-context/dispatch-completion.ts#L31)）。已失败或已熔断的 Dispatch 不能再取信，worker 收到「This process no longer owns its Dispatch ... do not send worker_done」（[`dispatch-mailbox-fence.ts:5`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/rpc/methods/orchestration/messaging/dispatch-mailbox-fence.ts#L5)、[L33](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/rpc/methods/orchestration/messaging/dispatch-mailbox-fence.ts#L33)）。
6. 信箱消费者代数：Run 和 Dispatch 都有 `consumer_generation`，Dispatch 每次改指向新的 pane 或进程时递增（[`create-graph-tables-sql.ts:215`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/schema/create-graph-tables-sql.ts#L215)）。取信和确认都在事务内核对代数，不符就 `consumer_fenced`；换消费者时把未确认的投递批次标为 `fenced`（[`mailbox-consumer.ts:15`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/messages/mailbox-consumer.ts#L15)，[`role-mailbox-delivery.ts:270`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/messages/role-mailbox-delivery.ts#L270)）。
7. 运行时 epoch：`worker_dispatches.runtime_epoch` 记录是哪个运行时实例发起的停止；崩溃前留下的 `stopping` 行不能吞掉后来的失败（[`worker-exit-observation.ts:42`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/workers/lifecycle/worker-exit-observation.ts#L42)）。

#### 6. 结果验证

逻辑：worker 自报结果，Orca 只校验「谁在报、报的是哪次尝试」，不校验内容；验收由 coordinator（再到用户）做，没有内置 review 环节。

判断规则：

- `worker_done` 必带 `--outcome succeeded|failed`。`failed` 只表示「没能完成」（如无权访问仓库）；做完了但结果不好（测试发现 bug）也算 `succeeded`，问题写在正文里（[`orchestration.mdx:72`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/docs/site/content/docs/cli/orchestration.mdx#L72)）。
- 写入 Task `result` 的内容：outcome、消息 id、报告人、subject、body、`filesModified`（字符串数组，原样记录）、`reportPath`、完成时间（[`lifecycle-reconciliation.ts:278`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/workers/lifecycle/lifecycle-reconciliation.ts#L278)）。没有找到把 `filesModified` 与 worktree 实际 diff 对照的代码。
- 报告被接受后，`succeeded` 让 Task 转 `completed` 并晋升下游，`failed` 让 Task 转 `failed`（[`attempt-task-settlement.ts:16`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/dispatch-context/attempt-task-settlement.ts#L16)）。指南要求 coordinator 不得把报告的失败改成完成，并且「汇总 worker 的证据，只在有缺口或矛盾时重跑检查」（[`orchestration.md:111`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/skill-guides/orchestration.md#L111)、[L150](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/skill-guides/orchestration.md#L150)）。
- 决策门是 coordinator 用的检查点，不是 review。`gate-create` 要求 Task 当前没有活着的受监督 worker（否则 `task_not_startable`），建门时把活动 Dispatch 结算为完成、Task 转 `blocked`（[`decision-gate-store.ts:56`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/decision-gates/decision-gate-store.ts#L56)、[L85](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/decision-gates/decision-gate-store.ts#L85)）。`gate-resolve` 只认第一次答复，同一答复重复提交算成功，不同答复报 `answer_conflict`，成功后 Task 转 `ready`（[L111](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/decision-gates/decision-gate-store.ts#L111)）。建门和解门都只有该 Run 的 coordinator 有权（[`run-access-rules.ts:192`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/rpc/methods/orchestration/access/run-access-rules.ts#L192)、[L222](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/rpc/methods/orchestration/access/run-access-rules.ts#L222)）。答复内容不会自动送给任何 worker，coordinator 要自己把它写进下一次启动的 spec。
- 权限提示：worker 停在权限提示时 coordinator 会收到 escalation，默认只能 `deny`；打开「Let coordinators approve worker permission prompts」（默认关，`orchestrationCoordinatorApprovalsEnabled: false`）后才能 `approve`，用户和 coordinator 谁先答谁算（[`orchestration.mdx:89`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/docs/site/content/docs/cli/orchestration.mdx#L89)）。

### 特点

- 账本和执行分离：Task 只描述工作，Dispatch 是一次尝试，`worker_dispatches` 是进程层状态，`worker_terminal_resources` 是终端资源层。Task 的结果、尝试的结局、进程是否还活着分开记录，文档把 worker 结束分成 settled、ended、destroyed 三种（[`worker-teardown.md`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/skill-guides/orchestration/references/worker-teardown.md#L1)）。
- 状态转移集中在一个函数里，有显式的合法转移表和比较写入，并发和迟到消息的处理都落在这里。
- 「有证据才动作」：沉默、超时、`unverifiable` 都不算退出的证据，不授权自动恢复（[`orchestration.md` Safety 段](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/skill-guides/orchestration.md#L153)）。`lost` 不代表进程死了，要先 `worker-show`。
- 事件驱动唤醒：worker 回合结束、进程退出、提问、完成都会写信并唤醒 coordinator，coordinator 结束回合等待即可，不需要轮询。
- 协议内容通过 skill 文本和派发 preamble 传给 Agent，CLI 回执带 `next` 字段告诉 Agent 下一步该运行什么。
- 支持 chat 和终端两种 worker 形态、本机、SSH、WSL 和已配对的远程 Orca，以及最多 4 层的嵌套 worker。

### 坑点

1. 没有调度器，并发和就绪派发全靠 coordinator 记得做。Run 不调度（[`orchestration.mdx:29`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/docs/site/content/docs/cli/orchestration.mdx#L29)），上游完成后下游只是变成 `ready`，要等 coordinator 被唤醒后执行 `task-list --ready` 再 `worker-start`（[`coordinator-loop.md:15`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/skill-guides/orchestration/references/coordinator-loop.md#L15)）。并发上限只是指南里的「约 4 个」。曾经的自动调度器已退役（[`dispatch-handlers.ts:71`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/cli/orchestration/dispatches/dispatch-handlers.ts#L71)）。
2. 失败的上游让下游永远停在 `pending`：晋升只在 `completed` 时发生（[`task-store.ts:210`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/tasks/task-store.ts#L210)），没有级联失败或提示；反过来，报告里列出问题的 `succeeded` 也会解锁下游（[`orchestration.md:134`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/skill-guides/orchestration.md#L134)）。依赖只表示「完成」，不表示「合格」。
3. 决策门会把 Task 卡住且没有超时。`timeoutGate` 已定义，但在主进程代码中除了导出和事件名单（`crew-mutation-notifications.ts:59`）外没有调用者（[`decision-gate-store.ts:136`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/decision-gates/decision-gate-store.ts#L136)）。在渲染层、preload 和移动端里没有找到调用 `gateResolve` 的界面入口，门只能由 coordinator 通过 CLI 解开。旧协调器里只留了一句「Stuck: N tasks blocked」的日志（[`coordinator-dag-convergence.ts:26`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/coordinator/coordinator-dag-convergence.ts#L26)）。
4. 心跳存了没人看：没有基于 `last_heartbeat_at` 的超时判定（见第 5 节），一个不退出、不结束回合的卡死 worker 不会被自动发现。指南的立场是不凭沉默行动，代价是这种情况只能由人或 coordinator 发现。
5. 熔断不覆盖「启动后反复崩溃」（代码推断）：进程退出让 Task 回到 `ready`（[`dispatch-completion.ts:191`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/dispatch-context/dispatch-completion.ts#L191)），而 `--retry-of` 要求 Task 为 `failed / blocked`（[`task-start-claim.ts:93`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/tasks/task-start-claim.ts#L93)），所以只能全新启动，计数从 0 开始（[L102](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/tasks/task-start-claim.ts#L102)）。三次熔断实际只拦住启动失败和停止后的重试链。
6. 停止后重试容易被拒：stop 把 Task 置为 `blocked`，重试还要满足「最新一次、已结算、远程时位置一致」等条件，任一不满足都报 `task_not_startable`。见开放 issue [#50022](https://github.com/stablyai/orca/issues/50022)（维护者回复列出了这几种状态）；用户的变通办法是先 `task-update --status ready` 再全新启动，这样又绕开了熔断计数。
7. 没有冲突检测和合并：`current` 是默认推荐，多个 worker 共用一个工作区时互相覆盖只靠 spec 约定（[`coordinator-loop.md:5`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/skill-guides/orchestration/references/coordinator-loop.md#L5)）。基线过旧检查只在退役路径上生效（[`deliver-worker-dispatch-preamble.ts:57`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/rpc/methods/orchestration/worker/start/readiness/deliver-worker-dispatch-preamble.ts#L57)）。worker worktree 默认不清理（[`workspace-cleanup-policy.ts:60`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/shared/workspace-cleanup/workspace-cleanup-policy.ts#L60)）。
8. 唤醒偶尔失灵：终端唤醒依赖向 PTY 写提示，issue [#44618](https://github.com/stablyai/orca/issues/44618) 报告远程（SSH）终端的空闲 Agent 有时不被唤醒，信一直未读，直到有键盘输入；[#50061](https://github.com/stablyai/orca/issues/50061) 报告跨工作区时 worker 的回复和完成消息间歇性送不到。两者都开放。
9. 报告方身份校验依赖 pane key：`worker_done` 的权限来自发送方 pane key 与受派 pane 一致（[`lifecycle-reconciliation.ts:17`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/workers/lifecycle/lifecycle-reconciliation.ts#L17)），代码注释也承认 tmux 继承环境会导致误拒（[`lifecycle-caller-fence.ts:8`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/rpc/methods/orchestration/messaging/lifecycle-caller-fence.ts#L8)）。issue [#17557](https://github.com/stablyai/orca/issues/17557)「Authenticate orchestration lifecycle senders」仍开放，称现有认证不足以阻止无关发送方改状态。现状是否已足够，未确认。`dispatch_contexts.launch_token_hash` 字段存在，只在退役协调器的派发路径里写入，未确认现行路径是否用于校验。
10. coordinator 的 token 成本高：用户反映只做编排的 Codex 也消耗大量 token（[#35557](https://github.com/stablyai/orca/issues/35557)）；协议细节都在 skill 文本和 preamble 里，每次唤醒都要 Agent 自己读回执、跑命令。指南本身也被指出把「准备 worker」和「等待结果」混在一起，单次派发多花几分钟（[#24062](https://github.com/stablyai/orca/issues/24062)），设置页的示例把有依赖的工作写成并行、不要求完成证据（[#47037](https://github.com/stablyai/orca/issues/47037)）。
11. `reset` 作用于整个运行时，不分 Run，另一个 coordinator 正在工作时运行会清掉它的状态（[`orchestration.mdx:199`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/docs/site/content/docs/cli/orchestration.mdx#L199)）。
12. skill 本身被安全扫描标记：Snyk 对 `orchestration` skill 报 1 个严重、1 个中等问题（[#48297](https://github.com/stablyai/orca/issues/48297)），具体内容未确认。
13. 复杂度很高：orchestration 相关非测试源文件约 950 个，schema 已迁移到 v52（`db/schema/migrate-v52.ts`），表里留着大量 legacy 和兼容字段（如 `coordinator_runs`、`structured_pointer_operations`）。外部实现者很难只取其中一部分照搬。

### 图中说法核对

| 说法 | 结论 | 证据 |
| --- | --- | --- |
| Coordinator → Task DAG · Decision Gate → Dispatch A/B → W1/W2 | 部分属实 | 对象和流向都有。但 coordinator 是普通 Agent 会话，DAG 只算就绪，派发由 coordinator 逐个执行 `worker-start`，没有 Orca 侧调度（[`orchestration.mdx:29`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/docs/site/content/docs/cli/orchestration.mdx#L29)）。Decision Gate 不在 DAG 和 Dispatch 之间常驻，而是 coordinator 按需建的检查点，建门要求没有活着的 worker（[`decision-gate-store.ts:56`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/decision-gates/decision-gate-store.ts#L56)）。 |
| 结构化任务与依赖图（DAG） | 属实 | `tasks.deps` 为 JSON 数组，创建时校验同 Run，完成时晋升下游（[`task-store.ts:38`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/tasks/task-store.ts#L38)、[L210](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/tasks/task-store.ts#L210)）。只支持「全部完成」语义，失败不传播。 |
| Task 与 Dispatch 分离 | 属实 | `tasks` 与 `dispatch_contexts` 两张表，一个 Task 多次尝试，用 `retry_of_dispatch_id` 串成链（[`create-graph-tables-sql.ts:152`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/schema/create-graph-tables-sql.ts#L152)、[L178](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/orchestration/db/schema/create-graph-tables-sql.ts#L178)）。另外还拆出了 worker 进程层 `worker_dispatches`。 |
| 校验执行生命周期，防止过期结果更新状态 | 属实 | 双 id、pane 归属、状态前置条件、终态无出边、能力撤销、`consumer_generation` 栅栏、`runtime_epoch`，见第 5 节七条。 |
| 支持 Worktree 与远程 Worker | 属实 | `--worktree current / new-child / new-top-level`，`--on <server>` 配对服务器，另有 SSH、WSL（[`worker-worktree-creation.ts:30`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/main/runtime/rpc/methods/orchestration/worker/start/placement/worker-worktree-creation.ts#L30)，[`placement-and-remote.md`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/skill-guides/orchestration/references/placement-and-remote.md#L1)）。不做合并和冲突检测。 |
| 实验性功能 | 部分属实 | CLI 文档有「Experimental」提示，要求先在 Settings → Experimental 打开（[`orchestration.mdx:12`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/docs/site/content/docs/cli/orchestration.mdx#L12)）。但当前代码里没找到开启 orchestration 本身的实验开关：设置类型中与它相关的只有 `orchestrationWorkerAutoReleaseEnabled`、`orchestrationCoordinatorApprovalsEnabled` 和面板开关 `experimentalOrchestrationPanel`（[`global-settings-types.ts:458`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/shared/settings/global-settings-types.ts#L458)）；设置里的 Orchestration 是正式的「capabilities」分组（[`settings-navigation-capability-sections.ts:90`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/renderer/src/components/settings/navigation/settings-navigation-capability-sections.ts#L90)），README 也把它作为主打功能（`README.md:64`）。文档那句提示可能已过时，未确认。 |
| 可视化面板暂不可用 | 属实 | 面板开关 `experimentalOrchestrationPanel` 默认 false（[`default-experimental-settings.ts:16`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/shared/settings/default-experimental-settings.ts#L16)），而且启用判断被写死为 `false`，注释是「Suspended after repeated performance regressions; saved opt-ins must not mount producers」（[`use-orchestration-panel-enabled.ts:1`](https://github.com/stablyai/orca/blob/8f6f940207681d0596d434b9864735d78ea0782a/src/renderer/src/components/orchestration-crew/use-orchestration-panel-enabled.ts#L1)）。即使用户以前打开过也不会挂载。这块面板列出「每个 Agent 协作的 Agent」，不是 DAG 图；画布式编排面板仍是功能请求 [#36476](https://github.com/stablyai/orca/issues/36476)。 |


<a id="paseo_ensemble"></a>
## Paseo Ensemble（Paseo 社区插件）的多 Agent 协作

### 来源

| 仓库 | 提交 | 提交日期 | 角色 |
| --- | --- | --- | --- |
| [DueGin/paseo-ensemble](https://github.com/DueGin/paseo-ensemble) | `8b3e4af57fa36ca4f7d1050571d3157179cd6840`（v0.6.5） | 2026-11-22 | 主对象 |
| [getpaseo/paseo](https://github.com/getpaseo/paseo) | `bec63111f1a348705c7e5cc0a8076d01eaa8e522`（`packages/server` 版本 0.18.0） | 2026-11-27 | 宿主，只读插件 API、工具注入、Agent 启动相关部分 |
| [gyuha/paseo-agent-team](https://github.com/gyuha/paseo-agent-team) | `fd9a305cce5e063e28cc68ff1d594c5f5f51dc1b`（v0.2.22） | 2026-11-26 | 前身 |
| [ssime-git/paseo-agent-teams](https://github.com/ssime-git/paseo-agent-teams) | `da68fdc5d6675b2cd3d0c81daf94ade87fc33da4` | 2026-11-20 | 另一个插件，用于核对「Auto」归属 |

读过的文件：

- Ensemble：`README.md`（中英文）、`OVERVIEW.md`、`docs/guide.md`、`paseo-plugin.json`、`package.json`、`.agents/teams/team-planner.json`、`.gitignore`、`CLAUDE.md`、`.forge/followups.md`、`.forge/CONTEXT.md`；核心源码 `index.server.ts`、`shared/modes.ts`、`shared/team.ts`、`shared/collab.ts`（全部）、`shared/team-files.ts`、`shared/permissions.ts`、`shared/validate.ts`（模式选择部分）、`shared/prompt.ts`（协调器和成员提示）、`server/collab.ts`（全部）、`server/common.ts`、`server/team.ts`（启动协调器、写配置部分）、`server/legacy.ts`。
- Paseo：`packages/server/src/server/config.ts`、`bootstrap.ts`（MCP 注入片段）、`agent/agent-manager.ts`（启动配置片段）、`agent/runtime-mcp-config.ts`、`agent/tools/plugin-tools.ts`、`plugins/agent-tools.ts`、`packages/plugin/src/server/lifecycle.ts`（钩子表）、`public-docs/plugins/hooks.md`、`public-docs/plugins/reference.md`（片段）。
- gyuha 仓库：`README.md`、`paseo-plugin.json`、`package.json`、`shared/prompt.ts`、`.forge/adr/261112-222439-shared-team-across-workspaces.md`。
- ssime-git 仓库：`README.md`、`OVERVIEW.md`、`paseo-plugin.json`、`server/team-provider.ts`（模型名片段）。
- GitHub：`gh issue list -R DueGin/paseo-ensemble`（open 和 closed 都为 0，PR 也为 0）、getpaseo/plugins 的 issue #2807、#3006 及其 PR #2808 的审查记录，`gh api` 取 Ensemble 的提交历史。

限制：只做了静态阅读，没有安装、构建或运行任何代码，没有用真实 Agent 验证行为；客户端 UI（`client/`）、数据流记录（`shared/flow.ts`）、新会话组队（`server/draft.ts`）、预设和测试文件只看了文件名或片段。下文标「推断」的是从代码读出、没有复现的结论。

代码证据的写法：不带前缀的路径属于 Ensemble；`paseo/` 开头的属于 getpaseo/paseo，`paseo-agent-team/` 开头的属于 gyuha 的仓库，`paseo-agent-teams/` 开头的属于 ssime-git 的仓库。链接都固定到上表的提交。

### 一句话定位

Ensemble 是一个 Paseo 插件：用户只和一个协调器（lead / orchestrator）对话，协调器通过插件注入的 `team_*` 工具在同一个 Paseo 工作区里启动若干成员 Agent（每个角色固定一个 provider 和模型），按「委派」（MA-04，编排者—执行者）或「团队」（MA-08，需求对接 + 共享任务板 + 信箱 + 互评轮）两种模式协作；运行状态由插件在 daemon 进程里用纯函数状态机推进，落盘到项目的 `.agents/runs/`。

和前身的关系：Ensemble 不是 GitHub fork，但它的 git 历史里前 86 个提交来自 gyuha 的 paseo-agent-team（到 2026-11-09 的 v0.2.15），之后由 DueGin 在 2026-11-16 加入协作模式、预设和会话仪表盘（`c003fd99`，v0.3.0），并改名为 Ensemble（`06261b83`）。插件 id 从 `paseo-agent-team` 改为 `paseo-ensemble`，旧预设可以一次性导入（[`server/legacy.ts:1-21`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/legacy.ts#L1-L21)）。gyuha 的仓库此后独立演进到 v0.2.22，它没有 `team_*` 工具，协调器靠 Paseo 自带的 `create_agent` 工具或 `paseo run` 命令启动角色（[`paseo-agent-team/shared/prompt.ts:38`](https://github.com/gyuha/paseo-agent-team/blob/fd9a305cce5e063e28cc68ff1d594c5f5f51dc1b/shared/prompt.ts#L38)）。

### 架构与角色

- **协调器（lead）**：一个普通 Paseo Agent，带标签 `workspace-agents=orchestrator`，系统提示由团队文件生成（[`server/team.ts:307-316`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/team.ts#L307-L316)）。启动模式优先选 provider 的「带审核的自动模式」（Codex `auto-review`，Claude `auto`）（[`shared/validate.ts:31-38`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/validate.ts#L31-L38)）。系统提示明确禁止用 `paseo run`、`create_agent` 启动成员，只能用 `team_*` 工具（[`shared/prompt.ts:112-116`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/prompt.ts#L112-L116)）。
- **成员（member）**：协调器的子 Agent，由插件在协调器的工作区里创建，带 `role=<角色名>`、`workspace-agents=member`、语言标签，`parent` 指向协调器（[`server/collab.ts:447-455`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L447-L455)）。同一角色、同一 provider/模型/语言/无人值守设置的空闲成员会被复用（[`server/collab.ts:418-426`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L418-L426)）。
- **helper**：团队没有候选成员时的兜底角色，用协调器自己的 provider 和模型，只在委派模式可用（[`server/collab.ts:381-383`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L381-L383)）。
- **规划 Agent（planner）**：只在编辑团队时用，按目标或读项目后给出团队草稿（`outputSchema` 约束 JSON），优先用 Claude（[`server/team.ts:168-182`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/team.ts#L168-L182)，[`OVERVIEW.md:176`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/OVERVIEW.md#L176)）。
- **插件本身**：在 daemon 的插件进程里，提供 11 个协调器工具和 4 个成员工具（[`shared/modes.ts:68-88`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/modes.ts#L68-L88)），并挂钩 `agent.open.before`（注入工具）、`agent.turn.after`（推进运行）、`agent.permission.before/after`（标记需处理、无人值守时自动放行）、`agent.archive.after`（让被归档的成员退役）（[`server/collab.ts:1873-1931`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1873-L1931)）。

工具如何到达 Agent：插件在 `agent.open.before` 里按 Agent 的标签把工具挂到会话上（[`server/collab.ts:1892-1896`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1892-L1896)）。Paseo 把插件工具和自己的工具一起放进名为 `paseo` 的 HTTP MCP 服务器（[`paseo/packages/server/src/server/agent/runtime-mcp-config.ts:29-54`](https://github.com/getpaseo/paseo/blob/bec63111f1a348705c7e5cc0a8076d01eaa8e522/packages/server/src/server/agent/runtime-mcp-config.ts#L29-L54)，[`paseo/packages/server/src/server/agent/tools/plugin-tools.ts:8-45`](https://github.com/getpaseo/paseo/blob/bec63111f1a348705c7e5cc0a8076d01eaa8e522/packages/server/src/server/agent/tools/plugin-tools.ts#L8-L45)），而这个服务器只在 `daemon.mcp.injectIntoAgents` 打开时注入（[`paseo/packages/server/src/server/agent/agent-manager.ts:6634-6645`](https://github.com/getpaseo/paseo/blob/bec63111f1a348705c7e5cc0a8076d01eaa8e522/packages/server/src/server/agent/agent-manager.ts#L6634-L6645)），该配置默认是 `false`（[`paseo/packages/server/src/server/config.ts:554-555`](https://github.com/getpaseo/paseo/blob/bec63111f1a348705c7e5cc0a8076d01eaa8e522/packages/server/src/server/config.ts#L554-L555)）。文档也写明插件工具「遵守与 Paseo 工具相同的闸门」（[`paseo/public-docs/plugins/hooks.md:582-584`](https://github.com/getpaseo/paseo/blob/bec63111f1a348705c7e5cc0a8076d01eaa8e522/public-docs/plugins/hooks.md#L582-L584)）。所以 Claude 看到的工具名是 `mcp__paseo__team_delegate` 这类（[`shared/permissions.ts:7-8`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/permissions.ts#L7-L8)）。

### 模式与流程

模式取值是 `auto`、`team`、`delegation`、`none`（[`shared/modes.ts:6-11`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/modes.ts#L6-L11)）。会话实际模式 = 自动模式锁定值 ?? 用户为本会话切换的值 ?? 团队文件的值（[`shared/modes.ts:50-52`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/modes.ts#L50-L52)）。团队文件没写 `mode` 时默认 `delegation`（[`shared/team.ts:66-70`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/team.ts#L66-L70)）。

模式由工具强制，不只靠提示：`team_delegate` 在非 `auto`/`delegation` 时拒绝（[`server/collab.ts:1154`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1154)），`team_brief` 和 `team_kickoff` 在非 `auto`/`team` 时拒绝（[`server/collab.ts:1245`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1245)、[`server/collab.ts:1288`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1288)）。

**Auto**：协调器（LLM）按 `MODE_SPECS` 里的适用条件为每个请求选模式并说明理由（[`shared/modes.ts:27-44`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/modes.ts#L27-L44)，[`shared/prompt.ts:36-45`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/prompt.ts#L36-L45)）。第一次真正启动运行（`team_delegate` 或 `team_kickoff`）时，插件把会话锁定到该模式，之后切换会被拒绝，直到「重置会话」（[`server/collab.ts:825-827`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L825-L827)、[`server/collab.ts:299-301`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L299-L301)、[`server/collab.ts:2047`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L2047)）。「Auto」是选协作模式，不是自动选模型。

**None**：不启动成员，协调器自己做（[`server/collab.ts:899-900`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L899-L900)）。

**委派模式（MA-04）**：

1. 协调器调用一次 `team_delegate`，最多 8 个任务包，每包指定角色（或候选成员）和自包含的任务描述（[`server/collab.ts:1143-1151`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1143-L1151)）。
2. 同一角色的多个包合并成一个任务按顺序做（[`server/collab.ts:1155-1164`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1155-L1164)）；该角色有成员仍在工作时拒绝（[`server/collab.ts:1171-1174`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1171-L1174)）。
3. 插件检查各角色 `folders` 是否重叠，只生成警告（[`server/collab.ts:862-875`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L862-L875)、[`server/collab.ts:1183-1184`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1183-L1184)）。
4. 每个包复用或新建成员，成员只看到自己的任务（[`shared/prompt.ts:174-187`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/prompt.ts#L174-L187)），任务镜像成任务板上的 `doing` 任务供仪表盘展示（[`server/collab.ts:830-835`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L830-L835)）。
5. 协调器调用 `team_wait` 收结果；如果它先结束了回合，全部成员结束后插件给空闲的协调器发通知（[`shared/collab.ts:385-389`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L385-L389)、[`shared/prompt.ts:302-309`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/prompt.ts#L302-L309)）。协调器收齐后那一轮的最终回复被记为这一批的总结（[`server/collab.ts:748-753`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L748-L753)）。
6. 结果不完整时用 `team_send` 对单个成员追加任务，记为新的一批（[`server/collab.ts:1513-1522`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1513-L1522)）。

**团队模式（MA-08）**：

1. 需求对接：协调器复述需求、提问，不启动成员、不改文件（这一条只在提示里）（[`shared/prompt.ts:74-79`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/prompt.ts#L74-L79)）。
2. `team_brief` 记录简报（标题、目标、需求、验收标准、约束、范围外）和任务计划（最多 30 个任务，含角色、`after` 依赖、`files`）、轮数（1–3，默认 2）、是否计划审批，并记下当时协调器时间线末尾的位置（[`server/collab.ts:1210-1260`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1210-L1260)）。
3. 用户确认后协调器调用 `team_kickoff`，必须原样引用用户确认的话；插件取协调器最近 120 条时间线，判断确认是否成立（见下文「任务管理」）（[`server/collab.ts:1286-1298`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1286-L1298)）。
4. 插件关闭上一个运行（有成员在工作时拒绝），建运行、把简报贴为黑板第 1 帖、把计划填进任务板、为每个参与角色启动成员（[`server/collab.ts:1302-1332`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1302-L1332)）。
5. 工作轮：成员领取就绪任务、标记完成，插件把就绪任务派给空闲成员，为有任务但没有成员的角色补人；成员通过黑板互发消息（[`server/collab.ts:565-675`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L565-L675)）。
6. 互评轮：所有成员结束且 `round < rounds` 时插件开下一轮，提示成员检查别人的已完成任务、可以打回（[`shared/collab.ts:386`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L386)、[`shared/prompt.ts:272-279`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/prompt.ts#L272-L279)）。
7. 集成：运行结束后协调器按验收标准检查、打回不达标的任务，再向用户汇报，用户接受后 `team_close`（可归档成员）（[`shared/prompt.ts:83-84`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/prompt.ts#L83-L84)、[`server/collab.ts:1595-1629`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1595-L1629)）。

两种模式的区别归纳：

| | 委派 | 团队 |
| --- | --- | --- |
| 用户确认 | 无，协调器直接拆分 | 必须先确认简报，插件校验 |
| 成员可见性 | 只看自己的任务包，只向协调器汇报（`visibility: "isolated"`） | 共享简报、任务板和黑板（`visibility: "shared"`）（[`shared/modes.ts:27-44`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/modes.ts#L27-L44)） |
| 任务分配 | 协调器一次性指定 | 依赖 + 原子领取 + 插件派给空闲成员 |
| 文件冲突 | 只对角色 `folders` 重叠给警告 | 任务 `files` 和 `team_board_claim` 的认领冲突检查 |
| 成员通信 | 无 | 黑板信箱，按角色或成员名寻址 |
| 验证 | 协调器读结果、用 `team_send` 追问 | 互评轮 + 协调器对照验收标准 |
| 成员工具 | 不需要，最终回复即报告 | `team_board_read/post/claim`、`team_task` |
| 失败的任务 | 置为 `dropped`，由协调器重新委派 | 放回 `todo`，插件再派或补人 |

### 六个维度

#### 1. 任务管理

**Intake 确认的判断规则**：`confirmsBrief` 在对话里找一条满足全部条件的消息（[`shared/collab.ts:981-992`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L981-L992)）：

- 角色是 `user`；
- 位置在简报记录之后（同一时间线 epoch 内按序号比，daemon 重启导致重编号后按时间比）（[`shared/collab.ts:972-974`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L972-L974)）；
- 不以插件前缀 `[ensemble]` 或旧前缀 `[agent-team]` 开头（[`shared/modes.ts:93-95`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/modes.ts#L93-L95)）；
- 规范化后（小写、压缩空白、去首尾引号）包含协调器给的引文，且引文长度不少于该消息长度的 40%（短消息则须整条）。

所以「需求本身」和「简报前说的话」都不能当确认；但它是字符串匹配，不是 UI 上的确认按钮。

**任务板结构**：任务有 `id`（`T1`…）、`role`（null 表示任何人）、`deps`、`files`、`state`、`owner`、`plan`、`feedback`、`returnedBy`、`createdBy`（[`shared/collab.ts:77-102`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L77-L102)）。状态是 `todo`、`doing`、`done`、`dropped`（[`shared/collab.ts:73-75`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L73-L75)）。

**依赖**：`after` 只能指向本列表里更早的任务（按 1 起始序号）或已存在的任务，因此任务板不会出现环（[`shared/collab.ts:514-553`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L514-L553)）；协调器改依赖时同样只能指向排在前面的任务（[`shared/collab.ts:624-633`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L624-L633)）。依赖中 `done` 或 `dropped` 的不再阻挡（[`shared/collab.ts:500-507`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L500-L507)）。

**状态机与谁能改**：

| 转换 | 谁 | 条件 | 代码 |
| --- | --- | --- | --- |
| `todo → doing` | 成员（`team_task claim`） | 是本次运行的成员且未退役；任务就绪；角色匹配或任务不限角色；任务 `files` 不和其他「工作中」成员的认领重叠。不给 id 时先取指定给自己角色的就绪任务，再取不限角色的 | [`shared/collab.ts:556-578`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L556-L578) |
| `todo → doing` | 插件（派发） | 成员空闲（`done`）、未退役、手上没有 `doing` 任务、本轮派发不足 6 次、不是刚退回该任务的成员、文件无冲突；每个成员一次一个 | [`shared/collab.ts:666-701`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L666-L701) |
| `doing → done` | 任务的 owner | 开启计划审批时必须已批准；`result` 必须写明改了什么、怎么验证 | [`shared/collab.ts:581-590`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L581-L590) |
| `doing → todo` | owner（`release`） | 只能放回自己的任务，记录 `returnedBy` | [`shared/collab.ts:593-598`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L593-L598) |
| `doing → todo` | 插件 | 成员回合结束时手上还有没完成的任务（计划待审批或裁决未送达的除外），并在黑板留言 | [`shared/collab.ts:474-484`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L474-L484) |
| `done → todo` | 其他成员（`reject`）或协调器（`team_tasks` 重开 + feedback） | 只能打回 `done` 任务、必须写理由；成员不能打回自己的任务 | [`shared/collab.ts:704-711`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L704-L711)、[`server/collab.ts:1824-1836`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1824-L1836)、[`server/collab.ts:1399-1403`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1399-L1403) |
| 任意 → `dropped` / 改派 | 只有协调器（`team_tasks`） | 改派正在做的任务会收回 owner 并释放其文件，插件给原 owner 发「停止」消息 | [`shared/collab.ts:614-655`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L614-L655)、[`server/collab.ts:1408-1416`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1408-L1416) |
| 新增任务 | 协调器或成员（`add`） | 成员只能指定本次运行已知的角色 | [`server/collab.ts:1804-1818`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1804-L1818) |

所有修改都经 `RunStore.mutate` 按运行串行执行（每个运行一条 Promise 队列），并写盘（[`server/collab.ts:205-220`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L205-L220)）。

**文件占用声明**：

- 声明方式有两种：任务计划里的 `files`（领取任务时一并认领），以及成员对任务外路径调用 `team_board_claim`（[`server/collab.ts:1713-1746`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1713-L1746)）。
- 冲突判断：路径规范化后，一方等于或包含另一方即重叠，空路径（整个仓库）和任何路径都重叠（[`shared/collab.ts:286-296`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L286-L296)）。只有处于 `working` 或 `attention` 状态的成员持有的认领算数；一次请求中任何一条冲突，整批都不认领（[`shared/collab.ts:305-319`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L305-L319)）。
- 释放：完成任务时释放该任务的文件；发 `done` 帖或回合结束时释放除仍在做的任务以外的认领；运行关闭清空认领（[`shared/collab.ts:278-281`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L278-L281)、[`shared/collab.ts:321-331`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L321-L331)、[`server/collab.ts:1614`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1614)）。

#### 2. 消息通信

- **黑板帖子**：成员可发 `update`、`finding`、`question`、`answer`、`done`，`brief` 和 `note` 只由协调器（插件代发）产生（[`shared/collab.ts:6-9`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L6-L9)）。`to` 可以写角色名、成员标题（如 `api 2`）、`lead` 或 `all`（[`shared/collab.ts:742-745`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L742-L745)）。
- **投递方式一：捎带在工具返回里**。成员调用任何 `team_*` 工具时，插件把发给它的未读帖子和协调器对它计划的裁决追加到返回文本，并推进已读位置（[`server/collab.ts:807-822`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L807-L822)）；协调器同理，另加待审批计划（[`server/collab.ts:789-804`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L789-L804)）。这样消息在回合中途到达而不打断回合。
- **投递方式二：唤醒空闲者**。`sendIfIdle` 只在目标不是 `running` / `initializing` 时调用 `paseo.agents.ref(id).send()`，从不打断正在进行的回合（[`server/collab.ts:465-483`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L465-L483)）。成员发帖时：收件成员在工作就等下次工具返回；空闲且本轮被唤醒少于 3 次就唤醒（[`server/collab.ts:1697-1708`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1697-L1708)）；发给 `lead` 时尝试唤醒空闲的协调器（[`server/collab.ts:1685-1692`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1685-L1692)）。
- **协调器 → 成员**：`team_broadcast`（发全部或指定角色）和 `team_send`（单个成员，要求对方已结束回合）都先写黑板，再只唤醒空闲者；在工作的成员下次工具返回收到（[`server/collab.ts:1437-1526`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1437-L1526)）。
- **协调器的等待**：`team_wait` 每 2 秒轮询内存状态、每 10 秒做一次对账，遇到以下任一情况返回：运行结束、新出现「需处理」的成员、新计划待审批、新邮件、看起来卡住、超时（默认 300 秒，最多 540 秒）（[`server/collab.ts:1528-1578`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1528-L1578)）。上限 540 秒是因为 Paseo 的工具调用有 10 分钟上限（[`server/collab.ts:44-45`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L44-L45)、[`paseo/public-docs/plugins/hooks.md:575-577`](https://github.com/getpaseo/paseo/blob/bec63111f1a348705c7e5cc0a8076d01eaa8e522/public-docs/plugins/hooks.md#L575-L577)）。
- **委派模式没有成员间通信**：成员只看自己的任务、只用最终回复汇报（[`shared/prompt.ts:174-187`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/prompt.ts#L174-L187)）。

#### 3. 工作区与冲突

- 所有成员都在协调器的工作区里创建，共享同一个 checkout，没有每个成员的 worktree（[`server/collab.ts:447`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L447)、[`docs/guide.md:150`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/docs/guide.md#L150)）。团队和工作区一一对应，两个团队不能共用一个工作区（[`server/team.ts:387-389`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/team.ts#L387-L389)）。插件代码里没有任何 worktree 相关调用（在 `server/` 和 `shared/` 中检索 `worktree` 无结果），尽管 Paseo 本身提供 worktree 钩子（[`paseo/public-docs/plugins/hooks.md:194`](https://github.com/getpaseo/paseo/blob/bec63111f1a348705c7e5cc0a8076d01eaa8e522/public-docs/plugins/hooks.md#L194)）。
- 文件认领是**提示性的软锁**：它只存在于插件的运行状态里，成员实际编辑文件走自己 provider 的工具，不经过插件；文档明说只对「先认领再编辑」的成员有效，`folders` 只引导不隔离（[`OVERVIEW.md:187`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/OVERVIEW.md#L187)、[`docs/guide.md:291`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/docs/guide.md#L291)）。硬约束只有两处：领取任务时文件冲突就拒绝领取，派发时跳过会冲突的成员（[`shared/collab.ts:571-575`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L571-L575)、[`shared/collab.ts:676`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L676)）。
- 委派模式的避冲突靠提示（「同一批文件交给一个角色，或等前一个完成再派」）和 `folders` 重叠警告（[`shared/prompt.ts:68`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/prompt.ts#L68)、[`server/collab.ts:1183-1184`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1183-L1184)）。

#### 4. 模型路由

- 每个固定角色在团队文件里写死 `provider` 和 `model`，成员创建时 `config.provider = "<provider>/<model>"`（[`server/collab.ts:450`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L450)）。复用成员时要求 provider 和模型完全一致，避免角色换模型后还沿用旧会话（[`server/collab.ts:421`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L421)）。
- **候选成员**：一组带描述（擅长、成本、禁止事项）的模型。由协调器（LLM）按描述选；插件只强制「模型必须来自固定角色或候选池」：`roleSpec` 找不到就报未知角色，有候选池时连 helper 都不给（[`server/collab.ts:373-385`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L373-L385)、[`server/collab.ts:937-963`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L937-L963)）。描述里的禁止事项只是给协调器的指令，插件无法检查（[`docs/guide.md:175`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/docs/guide.md#L175)）。
- 协调器可以用 `team_role` 在候选上为本会话建窄角色（自有说明和目录），换候选时该角色在进行中运行里的旧成员退役、未完成任务交给新成员（[`server/collab.ts:1077-1133`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1077-L1133)、[`shared/collab.ts:782-792`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L782-L792)）。
- 没有运行时的自动模型选择。规划 Agent 在编辑团队时按目标提议角色和模型（只用主机上就绪的 provider），这是一次性的草稿，要用户审阅保存（[`server/team.ts:168-182`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/team.ts#L168-L182)）。团队文件没有 effort（思考强度）字段（[`shared/team.ts:17-23`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/team.ts#L17-L23)），gyuha 的版本有。
- 权限模式：成员默认用 provider 的默认模式（命令和改文件都要用户批准）；启动会话时勾选「成员无需询问」才用 provider 的完全访问模式（`isUnattended`，否则 `dangerous`，否则名字像 bypass / full access / yolo 的模式），并由插件在 `agent.permission.before` 里自动放行工具类权限请求（[`shared/validate.ts:44-51`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/validate.ts#L44-L51)、[`server/collab.ts:1902-1910`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1902-L1910)）。

#### 5. 失败恢复

- **事件驱动 + 对账**：成员回合结束由 `agent.turn.after` 驱动（[`server/collab.ts:738-756`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L738-L756)）。Paseo 的这类钩子是不等待的通知（[`paseo/packages/plugin/src/server/lifecycle.ts:268-278`](https://github.com/getpaseo/paseo/blob/bec63111f1a348705c7e5cc0a8076d01eaa8e522/packages/plugin/src/server/lifecycle.ts#L268-L278)、[`paseo/public-docs/plugins/hooks.md:30`](https://github.com/getpaseo/paseo/blob/bec63111f1a348705c7e5cc0a8076d01eaa8e522/public-docs/plugins/hooks.md#L30)），插件重载期间可能漏事件，所以插件每 60 秒对所有活动运行做一次 `reconcile`，`team_wait` 期间每 10 秒也做一次（[`server/collab.ts:758-766`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L758-L766)、[`server/collab.ts:1556-1559`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1556-L1559)）。
- **对账的判断规则**（只看派发超过 30 秒的工作中成员）（[`server/collab.ts:717-736`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L717-L736)）：Agent 不存在或已归档 → 记为 `failed`；有待处理权限 → `attention`；不在运行 → 取最后一条消息记为完成（Agent 状态为 `error` 则记 `failed`）；权限处理完 → 回到 `working`。
- **防止迟到事件误判**：只有当成员仍处在调用方看到的那次派发（`dispatchedAt` 相同），且派发早于回合结束至少 1.5 秒，才结束该成员（[`server/collab.ts:682-700`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L682-L700)）。
- **成员崩溃 / 被归档**：团队模式下，`failed` 成员手上的任务回到 `todo`（[`shared/collab.ts:458-485`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L458-L485)）；`unstaffedRoles` 不把 `failed` 或退役的成员算作该角色的人手，于是插件会为仍有就绪任务的角色补一个新成员（每次运行最多 8 人）（[`shared/collab.ts:771-779`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L771-L779)、[`server/collab.ts:523-551`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L523-L551)）。空闲成员被归档则退役，任务回到任务板（[`server/collab.ts:1914-1926`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1914-L1926)、[`shared/collab.ts:816-825`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L816-L825)）。委派模式下失败或取消的任务置为 `dropped`，需要协调器重新委派（[`shared/collab.ts:467-473`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L467-L473)）。
- **派发失败**：插件把任务派给成员但发不出去（对方忙或已消失）时，任务放回任务板，成员状态回退（[`server/collab.ts:612-626`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L612-L626)）；开新一轮发不出去则把该成员记为失败（[`server/collab.ts:660-667`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L660-L667)）。
- **超时**：没有对成员工作的超时或强杀，只有 `team_wait` 单次最长 540 秒。被权限卡住的成员显示为「需处理」，`team_wait` 返回让协调器告诉用户（[`server/collab.ts:1573-1574`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1573-L1574)）。
- **孤儿运行**：协调器已归档且工作区不存在的活动运行被关闭，不再每分钟重试（[`shared/collab.ts:344-348`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L344-L348)、[`server/collab.ts:707-715`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L707-L715)）。
- **上限防止死循环**：每次运行最多 8 名成员，每个成员每轮最多被派发 6 个任务、被消息唤醒 3 次，轮数最多 3（但协调器追加工作可以再开轮）（[`shared/collab.ts:183-192`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L183-L192)、[`shared/collab.ts:407-418`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L407-L418)）。

#### 6. 结果验证

- **互评轮如何触发**：`nextStep` 在团队运行里先处理派发、计划裁决和待审批计划；都没有时，若所有成员都不在工作、`round < rounds` 且有成员是 `done`，就开下一轮（[`shared/collab.ts:371-390`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L371-L390)）。开轮把非失败、非退役成员都设回工作中并清零唤醒和派发计数（[`shared/collab.ts:393-401`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L393-L401)），给每人发互评提示：检查别人已完成且涉及自己领域的任务（接口、命名、数据格式、共享文件），不达标就 `reject` 并写理由（[`shared/prompt.ts:271-279`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/prompt.ts#L271-L279)）。`rounds: 1` 时没有互评轮（[`server/collab.ts:1239`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1239)）。
- **被打回之后**：任务回到 `todo`，原结果保存为 `previous attempt`，理由写进 `feedback`，并在黑板上给原角色发 `finding` 帖（[`shared/collab.ts:704-711`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L704-L711)、[`server/collab.ts:1829-1836`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1829-L1836)）；空闲的该角色成员会被插件再次派到这个任务。
- **通过条件**：插件没有「通过」状态。运行结束的判定是 `runFinished`：所有成员不在工作、已到最后一轮、没有可派发的任务、没有待审批计划、没有未送达的裁决（[`shared/collab.ts:351-353`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L351-L353)）。注意当派发次数用尽时 `dispatchPlan` 为空，运行可以在仍有 `todo` 任务时被判为结束，通知里会写「还有 N 个任务未完成」（[`shared/prompt.ts:302-306`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/prompt.ts#L302-L306)）。之后由协调器对照验收标准检查、打回、再等，最后向用户汇报（[`server/collab.ts:1567-1570`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1567-L1570)）。
- **计划审批（可选）**：`planApproval` 开启时，成员领取后先 `plan`，协调器 `review` 批准或带意见打回；没有批准的计划不能 `done`，计划待审批或裁决未送达时本轮不会结束（[`shared/collab.ts:713-736`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L713-L736)、[`shared/collab.ts:585`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L585)、[`shared/collab.ts:382-383`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L382-L383)）。
- **验证都是 LLM 判断**：插件自己不跑测试、不检查 diff；`done` 只要求 `result` 文字非空（[`shared/collab.ts:586`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L586)）。对比：ssime-git 的 Agent Teams 由插件在 Code 和 Review 之间执行计划里的测试命令（[`paseo-agent-teams/README.md:9`](https://github.com/ssime-git/paseo-agent-teams/blob/da68fdc5d6675b2cd3d0c81daf94ade87fc33da4/README.md#L9)）。

### 团队配置格式

文件位置：新团队写到 `.agents/teams/<协调器工作区标题>.json`；旧的单文件 `.agents/team.json` 仍可读（[`shared/team-files.ts:4-5`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/team-files.ts#L4-L5)、[`shared/team.ts:6`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/team.ts#L6)、[`server/common.ts:47-55`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/common.ts#L47-L55)）。团队按 `orchestrator.workspace` 的标题（忽略大小写）匹配工作区，不按 id，所以同一个文件在不同机器上可用（[`shared/team-files.ts:34-37`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/team-files.ts#L34-L37)）。

字段（[`shared/team.ts:10-96`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/team.ts#L10-L96)）：

| 字段 | 必填 | 说明 |
| --- | --- | --- |
| `version` | 是 | 固定为 `1` |
| `goal` | 否 | 团队目标，写进协调器和成员的提示 |
| `mode` | 否 | `auto`、`team`、`delegation`、`none`，缺省 `delegation` |
| `language` | 否 | `zh` 或 `en`，决定提示、工具文案和回复语言；缺省时应用团队时取应用界面语言并写回文件 |
| `orchestrator.workspace` / `.provider` / `.model` | 是 | 协调器所在工作区标题和模型 |
| `roles[]` | 否 | `name`（不区分大小写唯一）、`provider`、`model`、`folders`（默认空，表示不限）、`instructions` |
| `candidates[]` | 否 | `name`（可省，按模型生成）、`provider`、`model`、`notes`（描述） |
| `preset` | 否 | `{ id, name }`，从哪个全局预设复制来 |

`roles` 和 `candidates` 至少有一个非空（[`shared/team.ts:94`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/team.ts#L94)）。仓库自带的示例是 `.agents/teams/team-planner.json`，4 个固定角色 core、ui、tester、release，都用 Claude（[`.agents/teams/team-planner.json:1-55`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/.agents/teams/team-planner.json#L1-L55)）。

运行时状态：Ensemble 没有 `.agents/.runtime` 目录，四个仓库里都检索不到这个路径。运行态在 `.agents/runs/`（[`server/collab.ts:37-42`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L37-L42)）：

- `R<8 位十六进制>.json`：每次运行的完整状态（简报、成员、任务、帖子、认领、数据流事件最近 400 条、委派批次）；
- `sessions.json`：每个协调器会话的模式覆盖和自动模式锁；
- `briefs.json`：待确认的简报；
- `roles.json`：协调器在会话中用候选建的角色；
- `.gitignore`：插件首次写入时生成，内容为 `*`（[`server/collab.ts:227-231`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L227-L231)）。

关闭的运行只保留最新 50 个（[`server/collab.ts:131-134`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L131-L134)）。全局预设不在仓库里，存在插件的主机设置中，卸载插件会删除（[`OVERVIEW.md:188`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/OVERVIEW.md#L188)、[`index.server.ts:9-10`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/index.server.ts#L9-L10)）。

与 git 的关系：团队文件是唯一来源，设计上要提交、通过 git 共享（ADR `261029-093300`，[`shared/team.ts:4-6`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/team.ts#L4-L6)）；运行态由自写的 `.gitignore` 排除；协调器在 Claude 上时，插件还会往项目的 `.claude/settings.local.json` 加 `mcp__paseo__team_*` 允许规则，这个文件可能被误提交（[`server/team.ts:275-301`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/team.ts#L275-L301)、[`OVERVIEW.md:169`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/OVERVIEW.md#L169)）。删除团队会删掉文件，已提交的文件表现为待提交的删除（[`OVERVIEW.md:124`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/OVERVIEW.md#L124)）。

### 特点

- **状态机是纯函数**：任务板、领取、派发、轮次、信箱都在 `shared/collab.ts` 里以 `Run → Run` 的纯函数实现，daemon 只负责串行调用和副作用，便于单测（`tests/task-board.test.ts`、`tests/collab.test.ts`）（[`shared/collab.ts:1-2`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L1-L2)）。
- **工具即协议**：协调器和成员只通过结构化的 `team_*` 工具协作，模式、确认、领取、审批全在工具里校验；结果文本只返回 `text`，因为 Paseo 0.16 起 Agent 拿到 `structuredContent` 时会忽略文本（[`server/collab.ts:66-68`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L66-L68)）。
- **绝不打断回合**：消息要么捎带在下次工具返回里，要么只发给空闲 Agent（[`server/collab.ts:467-472`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L467-L472)）。
- **人类确认有工具级闸门**：团队模式不经用户确认的简报不能启动（[`server/collab.ts:1291-1298`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1291-L1298)）。
- **按需补人**：有就绪任务但没有成员的角色会被自动补人，失败成员的角色也会补（[`server/collab.ts:523-551`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L523-L551)）。
- **无运行时依赖、无构建步骤**：`package.json` 只有 `devDependencies`，`zod`、`react` 等由 Paseo 宿主提供（[`package.json:21-32`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/package.json#L21-L32)、[`paseo/public-docs/plugins/reference.md:405-408`](https://github.com/getpaseo/paseo/blob/bec63111f1a348705c7e5cc0a8076d01eaa8e522/public-docs/plugins/reference.md#L405-L408)）；registry 审查也确认「no production dependencies, manifest build command or install lifecycle scripts」（getpaseo/plugins PR #2808 审查）。
- **数据流可观测**：每次状态变化记录「谁写入了模式的哪个组件、交给了谁」，会话仪表盘实时展示（[`README.md:24`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/README.md#L24)）。

### 坑点

1. **必须手动开启 Paseo tools**。`daemon.mcp.injectIntoAgents` 默认 `false`（[`paseo/packages/server/src/server/config.ts:554-555`](https://github.com/getpaseo/paseo/blob/bec63111f1a348705c7e5cc0a8076d01eaa8e522/packages/server/src/server/config.ts#L554-L555)），关闭时 `paseo` MCP 服务器不注入，插件工具也就到不了 Agent（[`paseo/packages/server/src/server/agent/agent-manager.ts:6634-6645`](https://github.com/getpaseo/paseo/blob/bec63111f1a348705c7e5cc0a8076d01eaa8e522/packages/server/src/server/agent/agent-manager.ts#L6634-L6645)）。插件在开始会话、重新应用、重置会话前检查这个设置并拒绝（[`server/common.ts:141-153`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/common.ts#L141-L153)、[`server/team.ts:380`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/team.ts#L380)）。provider 级的 Paseo 工具策略如果排除了 `team_*` 也一样失效（[`paseo/packages/server/src/server/agent/tools/plugin-tools.ts:24`](https://github.com/getpaseo/paseo/blob/bec63111f1a348705c7e5cc0a8076d01eaa8e522/packages/server/src/server/agent/tools/plugin-tools.ts#L24)、[`docs/guide.md:25`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/docs/guide.md#L25)）。
2. **文件认领不是锁**。认领只在插件状态里，成员的编辑工具不经过它；空闲成员的认领不阻挡别人（[`shared/collab.ts:309`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L309)）；文档自己承认只对先认领再编辑的成员有效（[`OVERVIEW.md:187`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/OVERVIEW.md#L187)）。
3. **共享 checkout，无 worktree**。同一团队所有成员在一个目录里改代码，没有隔离和合并步骤（[`docs/guide.md:150`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/docs/guide.md#L150)）。委派模式对 `folders` 重叠只警告（[`server/collab.ts:1183-1184`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1183-L1184)）。
4. **运行态写进项目目录**。`.agents/runs/` 在仓库根下，靠插件自写的 `.gitignore` 排除（[`server/collab.ts:227-231`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L227-L231)）；`.claude/settings.local.json` 也会被写，文档提醒只有 Claude Code 自己创建它时才会被 git 忽略（[`OVERVIEW.md:169`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/OVERVIEW.md#L169)）。
5. **依赖回合事件，最多延迟一分钟**。钩子不等待、插件重载会漏事件，靠 60 秒清扫和 `team_wait` 内 10 秒对账追回（[`server/collab.ts:758-766`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L758-L766)）；「派发早于回合结束 1.5 秒」是启发式，更短的真实回合要等对账（[`server/collab.ts:677-682`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L677-L682)）。
6. **并发只在单进程内串行**（推断）。每个运行的修改经内存 Promise 队列串行（[`server/collab.ts:205-220`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L205-L220)），但 `briefs.json`、`roles.json`、`sessions.json` 是读—改—写整个文件、不经队列（[`server/collab.ts:244-251`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L244-L251)、[`server/collab.ts:267-274`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L267-L274)、[`server/collab.ts:285-293`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L285-L293)）；同一项目里两个协调器同时记录简报或建角色时，可能互相覆盖。未复现。
7. **用 `/clear` 会丢掉协调器身份**。Paseo 会归档旧 Agent、新建一个没有标签和工具的 Agent，必须改用「重置会话」（[`OVERVIEW.md:196`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/OVERVIEW.md#L196)）。
8. **按工作区标题匹配**。在 Paseo 里改工作区名，团队就脱钩，需要「重新关联」（[`OVERVIEW.md:194`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/OVERVIEW.md#L194)）。
9. **列表只读第一页**。工作区和 Agent 列表不分页，主机上工作区很多时可能重复创建工作区、删除团队时漏归档（[`.forge/followups.md:3-4`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/.forge/followups.md#L3-L4)、[`OVERVIEW.md:198`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/OVERVIEW.md#L198)）。
10. **确认是字符串匹配**。`team_kickoff` 只看协调器最近 120 条时间线、按引文占比判断（[`server/collab.ts:1291`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1291)、[`shared/collab.ts:981-992`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L981-L992)），没有 UI 确认动作。
11. **无人值守模式曾被 registry 打回**。v0.6.1 提交审核时成员默认用完全访问模式并自动放行权限，被要求改为显式选择（getpaseo/plugins PR #2808 2026-11-20 的 CHANGES_REQUESTED，引用 `server/collab.ts:439`、`1817-1822`）；v0.6.3 改为默认询问、按会话勾选（提交 `550aaccc`）。
12. **符号链接越界写**。第二次审查指出「重新关联」会通过项目里的符号链接改写项目外的文件（PR #2808 2026-11-21 审查）；v0.6.4 加了路径守卫，解析所有链接后拒绝项目外路径（[`server/common.ts:85-127`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/common.ts#L85-L127)），2026-11-22 获批（issue #2807 关闭）。
13. **验证只有 LLM**。插件不执行测试，`done` 只要求文字说明（[`shared/collab.ts:586`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L586)）；规划 Agent「不改文件」也只是提示（[`OVERVIEW.md:167`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/OVERVIEW.md#L167)、[`.forge/followups.md:6-7`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/.forge/followups.md#L6-L7)）。
14. **插件开发约束**。服务端代码即使 `import type` 也不能引用 `@getpaseo/client`，本地 `tsc` 能过但 registry 构建会拒绝（[`CLAUDE.md:67`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/CLAUDE.md#L67)）。
15. **生态很新**。仓库创建于 2026-11-16，2 星，issue 和 PR 都为 0；能找到的外部问题只有 registry 审查。

### 图中说法核对

| 说法 | 结论 | 证据 |
| --- | --- | --- |
| Orchestrator → 共享任务板 → Dev / Test / Review | 部分属实 | 协调器 + 共享任务板属实，但只在团队模式（[`shared/modes.ts:27-44`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/modes.ts#L27-L44)）。角色由团队文件自定义，没有固定的 Dev / Test / Review；Review 是「互评轮」而不是角色（[`shared/prompt.ts:271-279`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/prompt.ts#L271-L279)）。固定 Plan / Code / Review 角色并由插件跑测试的是 ssime-git 的 Agent Teams（[`paseo-agent-teams/README.md:3-9`](https://github.com/ssime-git/paseo-agent-teams/blob/da68fdc5d6675b2cd3d0c81daf94ade87fc33da4/README.md#L3-L9)） |
| 社区插件（基于 Paseo） | 属实 | `paseo-plugin.json` 要求 Paseo `>=0.16.0`（[`paseo-plugin.json:20-22`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/paseo-plugin.json#L20-L22)）；作者 DueGin 通过 getpaseo/plugins issue #2807 提交，v0.6.4 于 2026-11-22 获批进入 registry，#3006 更新到 v0.6.5。不是 Paseo 官方插件 |
| Delegation / Team / Auto 模式 | 属实 | `TEAM_MODES = ["auto", "team", "delegation", "none"]`（[`shared/modes.ts:6-11`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/modes.ts#L6-L11)），另有图中未提的 None。Auto 属于 Ensemble：协调器按请求选模式，首次运行后锁定（[`README.md:19`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/README.md#L19)）。ssime-git 的「Team Auto」是另一回事：它把 Paseo 的模型选择器项命名为 `Team Auto`（[`paseo-agent-teams/server/team-provider.ts:107-111`](https://github.com/ssime-git/paseo-agent-teams/blob/da68fdc5d6675b2cd3d0c81daf94ade87fc33da4/server/team-provider.ts#L107-L111)），不是协作模式 |
| 任务依赖与文件占用声明 | 属实，需加限定 | 依赖 `after` 和 `files` 在任务计划中声明（[`server/collab.ts:1219-1226`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1219-L1226)）；依赖只能指向前面的任务（[`shared/collab.ts:514-553`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L514-L553)）；文件占用是软锁，只对认领的成员生效（[`OVERVIEW.md:187`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/OVERVIEW.md#L187)）；委派模式只有目录重叠警告 |
| 成员间通信与交叉审查 | 属实，限团队模式 | 黑板信箱按角色或成员名寻址（[`shared/collab.ts:742-757`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/collab.ts#L742-L757)）；互评轮成员可 `reject` 别人的任务（[`server/collab.ts:1823-1838`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L1823-L1838)）。委派模式成员互不可见（[`shared/prompt.ts:174-187`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/prompt.ts#L174-L187)） |
| 团队配置可保存在 `.agents/teams/` | 属实 | `TEAMS_DIR = ".agents/teams"`（[`shared/team-files.ts:4-5`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/shared/team-files.ts#L4-L5)），也兼容 `.agents/team.json`；预设不在仓库，在主机设置 |
| `.agents/.runtime` 存运行态（任务说明中提到） | 不属实 | 四个仓库都没有这个路径；运行态在 `.agents/runs/`（[`server/collab.ts:37-42`](https://github.com/DueGin/paseo-ensemble/blob/8b3e4af57fa36ca4f7d1050571d3157179cd6840/server/collab.ts#L37-L42)） |


<a id="openbot"></a>
## OpenBot（nightly-labs/openbot）的 Shared Channels 持久化 Agent 团队

### 来源

- 仓库：<https://github.com/nightly-labs/openbot>（11.5k star，PolyForm Noncommercial 1.0.0 许可）。
- 提交：`d06bda62b2203ea448d61125465df790303e0c98`，提交时间 2026-11-27 14:12:44 +0100（「Show the server logo and color on the Apple Watch (#17906)」）。下文行号都对应这个提交。
- 取法：`git clone --depth 1 --filter=blob:none` 后 sparse checkout，只取 `README.md`、`AGENTS.md`、`docs/architecture/`、`src/backend/`、`packages/contracts/src/`，另用 `git show` 单独取了 `src/main/team-api/route-channels.ts` 和英文错误文案 `packages/i18n/src/messages/en/error/backend.ts`。只读，没有安装依赖、构建或运行。
- 读过的主要文件：`README.md`，`docs/architecture/channels-and-messaging.md` 的「Shared channel chats」和「How a channel keeps context」两节，`src/backend/channel-service.ts`（4111 行，读了路由、调度、命令、工具、恢复几段），`channel-store.ts`、`channel-history.ts`、`channel-tools.ts`、`channel-management.ts`、`channel-replies.ts`、`channel-request-returns.ts`、`migrations/0018-channels.ts`、`migrations/0019-channel-settings.ts`、`agent/channel-agent-tools.ts`、`agent/openbot-tool-router.ts`（频道相关段）、`agent/drain-scheduler.ts`（频道并发段）、`agent/turn-lifecycle.ts`（完成检查段）、`agent/workspace-sandbox.ts`、`agent/background-model.ts`、`agent-store.ts`、`attachment-files.ts`、`packages/contracts/src/ipc-chat-channels.ts`。
- GitHub：PR #322（频道首版，2026-09-10 合并）、PR #4787（Agent 自建和修改频道，2026-11-03 合并）；issue #5964、#9402、#11324、#15157，以及 `gh issue list --search channel` 中的 #4857、#8416、#10509、#13115、#15932、#16443、#17620、#17750。
- 限制：没有读渲染层和移动端代码；没有运行任何东西，行为结论来自代码、文档和维护者在 issue 里的复现；`channel-service.ts` 很长，未读的段落中可能还有本节没有覆盖的分支。
- 同名项目：`Peerframe/openbot` 是另一个不相关的自托管「AI 员工控制面」项目（17 star），本节不涉及。

### 一句话定位

OpenBot 是一个 Electron 桌面应用，把 Codex、Claude、Grok 和十几种 ACP Agent 包装成「常驻同事」；Shared Channels 是其中的群聊式协作层：一个频道有一名 lead 和若干成员 Agent，人在频道里发需求，宿主进程把每条需求变成有唯一 owner 的任务，排队投递到各 Agent 的独立会话里执行，结果写回共享聊天。

### 架构与角色

- 宿主（`ChannelService`）：唯一的编排者。负责选 owner、建任务和投递记录、并发控制、停止和恢复。所有频道命令都经过它的命令队列和回执（`operationId`），重试不会重复执行，见 [`src/backend/channel-service.ts:237`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L237) 和 [`src/backend/channel-service.ts:651`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L651)。
- Lead：频道配置里的一个成员（`leadAgentId`，必须是成员之一，见 [`packages/contracts/src/ipc-chat-channels.ts:57`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/packages/contracts/src/ipc-chat-channels.ts#L57)）。它有两个身份：一是没指定收件人时用它的 provider 和模型跑一次「无工具」的路由生成；二是路由结果不明、超时或「谁都不归」时，任务默认交给它。频道没有 lead 时，需要路由的请求直接暂停为 `channelLeadRequired`，见 [`src/backend/channel-service.ts:1421`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L1421)。
- 成员 Agent：每个都是持久 Agent，有自己的 provider、模型、指令、记忆和工作目录。每个「频道 × Agent」组合有一条独立的执行线程和 provider 会话（`projection_channel_contexts`，主键 `(channel_id, agent_id)`，带 `session_id` 和已投递游标），不占用该 Agent 的主聊天，见 [`src/backend/migrations/0018-channels.ts:34`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/migrations/0018-channels.ts#L34)。
- 人：频道成员关系只决定「谁能接活」，不限制人的访问；服务器上每个通过认证的成员都能读写频道，见 [`docs/architecture/channels-and-messaging.md:195`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/docs/architecture/channels-and-messaging.md#L195)。
- 存储：SQLite 中 7 张频道投影表（频道、消息、任务、投递、上下文、摘要、已读）加 4 张设置表（记忆、例程、触发器、例程运行），见 [`src/backend/migrations/0018-channels.ts:7`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/migrations/0018-channels.ts#L7) 和 [`src/backend/migrations/0019-channel-settings.ts:12`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/migrations/0019-channel-settings.ts#L12)。任务、消息等大多存成 JSON 列（`task_json` 等），由事件日志投影而来，可重建。

数据模型的核心是两个对象：

- 任务 `ChannelTask`：`ownerAgentId`（可为 `null`）、`parentTaskId` / `rootTaskId`（委派树）、`dependencies`、`resources`、`state`、`revision`、`assignmentCount`、`error`。状态是 `queued | running | waiting | paused | completed | failed | cancelled`，见 [`packages/contracts/src/ipc-chat-channels.ts:105`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/packages/contracts/src/ipc-chat-channels.ts#L105)。
- 投递 `ChannelAssignment`：一次把任务送进 Agent 会话的尝试，状态 `queued | starting | running | completed | failed | interrupted`，带 `taskRevision`、`deliveryId`、`turnId`、`awaitedTaskIds`，见 [`src/backend/channel-store.ts:107`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-store.ts#L107)。`revision` 用来让旧投递无法完成已被修改的任务。

### 六个维度

#### 1. 任务管理

逻辑：人或 Agent 的一条频道消息就是一个「请求」，宿主为它建一个或多个根任务；根任务的 owner 可以用 `channel_assign` 开子任务（自己仍是 owner，等结果再汇总），或用 `channel_transfer` 把整个任务转给别人。

怎么判断：

- 任务产生：`send` 命令先算收件人，再为第一个收件人建任务、为其余收件人各建一个根任务；没有收件人时 `ownerAgentId` 为 `null`，见 [`src/backend/channel-service.ts:789`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L789)、[`src/backend/channel-service.ts:872`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L872) 和 `newTask` [`src/backend/channel-service.ts:1117`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L1117)。有无主任务时立即通知 lead 重试路由，见 [`src/backend/channel-service.ts:921`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L921)。
- 收件人的确定顺序（不用模型的部分）：显式 `recipientAgentId` → 消息开头的 @ 标签或 `@everyone` → 开头手打的「@名字」（大小写不敏感，取最长匹配，必须唯一），见 `#recipients` [`src/backend/channel-service.ts:1297`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L1297) 和 `#typedAddress` [`src/backend/channel-service.ts:1309`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L1309)。之后是「回复某任务的消息就续那个任务」「以 continue / resume / also / actually 等词开头的跟进续当前唯一的开放任务」等规则，见 [`src/backend/channel-service.ts:807`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L807)。频道只有一个可用成员时直接归他，见 [`src/backend/channel-service.ts:1406`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L1406)。
- 模型路由：以上都不命中时，用 lead 的模型跑一次结构化生成。输出只能是四种之一：`{agentIds}`、`{taskId}`（并入已有任务）、`{idle: true}`（不需要回答），以及兼容旧版的 `{agentId}` / `{question}`，见 [`src/backend/channel-service.ts:141`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L141)。提示词只给频道摘要和最近 5 条消息（每条截到 600 字符），整体不超过 12 万字符，见 [`src/backend/channel-service.ts:136`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L136)；路由规则原文见 [`src/backend/channel-service.ts:1469`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L1469)。超时、JSON 解不出来、指向的任务不存在、选中的人不能接活，一律交给 lead，见 [`src/backend/channel-service.ts:1521`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L1521)、[`src/backend/channel-service.ts:1538`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L1538) 和 [`src/backend/channel-service.ts:1657`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L1657)。模型选人后，频道里以 lead 的名义发一条「Assigned to X.」，让人能看见并纠正；确定性选择不发，见 [`src/backend/channel-service.ts:1685`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L1685)。
- `idle` 的处理：消息里点名了成员就不能算 idle；没点名的 idle，如果请求来自人，交给 lead；只有来自 Agent 或例程的请求才直接标为 `completed` 且无人认领，见 [`src/backend/channel-service.ts:1629`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L1629)。
- Owner 规则：一个任务同时只有一个 owner。`channel_assign` 建的子任务归被委派的成员，委派者仍是父任务的 owner；`channel_transfer` 才把当前任务的 owner 换掉；同一请求已有自己根任务的成员，不能再被 assign 或 transfer 同一请求，见 [`src/backend/channel-service.ts:3459`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L3459)。lead 换人不会移动已有 owner 的任务。
- 并发上限（都是代码常量，不可配置）：
  - 每个频道同时最多 2 个活动投递（`CHANNEL_PARALLEL_LIMIT = 2`），见 [`packages/contracts/src/ipc-chat-channels.ts:13`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/packages/contracts/src/ipc-chat-channels.ts#L13)，判断在 [`src/backend/channel-service.ts:1161`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L1161)。
  - 同一 Agent 在同一频道同时只做一个任务：只要该 Agent 在这个频道有活动投递，后面的任务就等，见 [`src/backend/channel-service.ts:1158`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L1158)。
  - 同一 Agent 跨频道的并行数 = 该 Agent 的任务并行上限减去正在跑的独立任务，至少 1，见 [`src/backend/agent/drain-scheduler.ts:466`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/agent/drain-scheduler.ts#L466)，调度器在 [`src/backend/agent/drain-scheduler.ts:391`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/agent/drain-scheduler.ts#L391) 以 `channel-turn` 理由挡住。
  - 每个根请求最多 8 次自动委派（`CHANNEL_ASSIGNMENT_LIMIT = 8`），第 9 次时整棵任务树被暂停，等人点 Continue 或 Reassign，见 [`src/backend/channel-service.ts:3462`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L3462)。
  - 每个请求最多 2 次成员间 `channel_reply`，每条不超过 2000 字符，见 [`src/backend/channel-replies.ts:5`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-replies.ts#L5)。
  - 依赖未完成、根任务已暂停或失败、声明的资源冲突，也都让任务继续等，见 `#waitsForWork` [`src/backend/channel-service.ts:1147`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L1147)。

#### 2. 消息通信

逻辑：频道消息不直接推给成员，而是变成「投递」进入成员 Agent 的邮箱（mailbox）。每个频道在每个 Agent 的邮箱里是一条独立通道（lane），所以频道工作和该 Agent 的主聊天并行，不互相阻塞。

怎么判断：

- 投递：调度器（`pump`）为可运行的任务建一条 `starting` 状态的 assignment，再以 `sender: user`、`idempotencyKey: channel-assignment:<id>` 入队，并把这条投递挪到该 Agent 队列的最前面，见 [`src/backend/channel-service.ts:1771`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L1771) 和 [`src/backend/channel-service.ts:1805`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L1805)。通道名是 `\u0001channel:<channelId>`，见 [`src/backend/mailbox-store.ts:306`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/mailbox-store.ts#L306)。
- 唤醒：不是轮询。任务结束时 `complete` 更新状态，再 `#releaseHeldAgents` 触发 `wake`，让空出来的位置启动等待中的任务，见 [`src/backend/channel-service.ts:2818`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L2818) 和 [`src/backend/channel-service.ts:1233`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L1233)。Agent 忙时频道记进「等 Agent」集合，见 [`src/backend/channel-service.ts:1741`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L1741)。
- 上下文：每次投递前由 `ChannelHistory.prepare` 组一个「包」：当前任务、引用消息、共享决定、最近消息、附件引用、频道事实（含 `leadAgentId`、`isolated`、文件夹、浏览器权限）和 `stoppedTasks`。预算 12 万字符，其中最近消息占四分之一；超出就用 lead 的 provider 生成频道摘要（模型更便宜时改用默认模型），见 [`src/backend/channel-history.ts:40`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-history.ts#L40)、[`src/backend/channel-history.ts:74`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-history.ts#L74) 和 [`src/backend/agent/background-model.ts:9`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/agent/background-model.ts#L9)。同一会话再次投递时只发增量（`sendsDelta`），见 [`src/backend/channel-service.ts:2441`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L2441)。
- 成员之间：子任务结果靠任务树汇回（父任务处于 `waiting`，子任务全部结束后父任务回到 `queued` 再跑一轮），见 `releasedParent` [`src/backend/channel-service.ts:4042`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L4042)；短问短答靠 `channel_reply`，对方得到一个只能回答、不能再派活的回合。频道任务里禁止用 `send_message` 绕过协调，见 [`src/backend/agent/openbot-tool-router.ts:2021`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/agent/openbot-tool-router.ts#L2021)。
- 频道外的 Agent：在自己的聊天里用 `openbot.send_to_channel` 发需求，消息作者记成 `agent:<agentId>`；根任务结束（完成、失败、取消、暂停）时宿主把结果作为一条 `expectsReply: false` 的邮件回给发起 Agent，见 [`src/backend/channel-request-returns.ts:16`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-request-returns.ts#L16) 和 [`src/backend/channel-request-returns.ts:124`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-request-returns.ts#L124)。
- 边界：频道工具（含 `channel_history`）只在频道任务的执行线程里可用；同一个 Agent 在自己的主聊天里读不到频道，报「This chat has no active channel assignment」，见 [`src/backend/agent/openbot-tool-router.ts:2034`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/agent/openbot-tool-router.ts#L2034)。

#### 3. 工作区与冲突

逻辑：每个 Agent 一个持久目录，所有 Agent 共享一个公共目录；频道可以再挂最多 8 个宿主目录给全部成员写。没有 git worktree、没有文件锁、没有合并流程。唯一的冲突控制是委派时由模型自己声明的「资源」，宿主据此串行化。

怎么判断：

- 目录：`~/OpenBot/Agents/<agent-id>` 是各 Agent 的工作目录，`~/OpenBot/Shared` 是共享目录，见 [`src/backend/agent-store.ts:222`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/agent-store.ts#L222)。Agent 的可写根 = 自己的目录 + 共享目录 + 自己的额外目录 + 所在频道的文件夹，见 [`src/backend/agent/workspace-sandbox.ts:31`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/agent/workspace-sandbox.ts#L31) 和 [`src/backend/agent/workspace-sandbox.ts:55`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/agent/workspace-sandbox.ts#L55)。频道文件夹同时也对该 Agent 的主聊天和独立任务生效，见 [`docs/architecture/channels-and-messaging.md:521`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/docs/architecture/channels-and-messaging.md#L521)。
- 权限：默认以 `danger-full-access` 和 `approvalPolicy: never` 运行，README 明说也能访问这些目录之外的文件，见 [`README.md:17`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/README.md#L17) 和 [`README.md:552`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/README.md#L552)。另有可选的「Workspace only」模式。
- 文件传递：消息附件复制到 `~/OpenBot/Shared/Transfers/<id>/`，每份传递带 `.openbot-transfer.json` 清单（`version: 2`，记录 kind、发送者、收件人、owner、每个文件的相对路径、大小、MIME、SHA-256），文件权限 `0600`，见 [`src/backend/attachment-files.ts:36`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/attachment-files.ts#L36)、[`src/backend/attachment-files.ts:56`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/attachment-files.ts#L56) 和 [`src/backend/attachment-files.ts:586`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/attachment-files.ts#L586)。
- 冲突控制：`channel_assign` / `channel_transfer` 可带 `resources`，只接受 `browser`、`none`、`workspace:<绝对路径>`（`host` 为旧值），见 [`src/backend/channel-service.ts:3488`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L3488)。两个任务冲突的条件是同为 `browser`，或两个 workspace 路径相同或互为父子，见 `resourcesConflict` [`src/backend/channel-service.ts:4073`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L4073)。冲突就排队，较早的等待者优先，见 [`src/backend/channel-service.ts:1763`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L1763)。资源由发起委派的模型自己填，人直接发的根任务 `resources` 恒为空，见 [`src/backend/channel-service.ts:1131`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L1131)。也就是说，两个成员同时改同一个频道文件夹，默认不会被拦住。

#### 4. 模型路由

逻辑：模型跟着 Agent 走，频道本身没有模型设置。宿主内部有三个「后台」调用会挑模型，但没有按任务难度自动选模型。

怎么判断：

- 执行：成员用自己的 provider、模型和推理强度。频道设置里没有 provider 或模型选项，见 [`docs/architecture/channels-and-messaging.md:664`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/docs/architecture/channels-and-messaging.md#L664)。
- 接入方式：Codex 通过 Codex App Server（`CodexAppServerClient`），Claude 通过 `@anthropic-ai/claude-agent-sdk`，Grok 有专门的 `GrokAgentClient`，其余（OpenCode、Gemini/Antigravity、Cursor、Cline、Kimi、Devin、Copilot、Mistral、Hermes 和自定义）走 ACP，见 [`src/backend/provider-drivers.ts:746`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/provider-drivers.ts#L746)、[`src/backend/provider-drivers.ts:780`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/provider-drivers.ts#L780)、[`src/backend/provider-drivers.ts:823`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/provider-drivers.ts#L823)、[`src/backend/provider-drivers.ts:883`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/provider-drivers.ts#L883) 和 [`src/backend/claude-client.ts:26`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/claude-client.ts#L26)。工具通过 OpenBot 自己的 MCP（`openbot.*`）注入，Grok 用 `use_tool` 包装，见 [`src/backend/channel-history.ts:597`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-history.ts#L597)。
- 路由：用 lead 的 provider 和模型。lead 处于用量限制或已切到备用模型时，路由任务先挂起，见 [`src/backend/channel-service.ts:1416`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L1416)。超时判断依据是 `error.agent.profileTimedOut`，该错误在 Codex 的生成路径上由 120 秒超时（`GENERATION_TIMEOUT_MS`）触发，见 [`src/backend/channel-service.ts:3949`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L3949) 和 [`src/backend/agent/profile-generation.ts:30`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/agent/profile-generation.ts#L30)；其它 provider 的生成路径是否也是 120 秒，未确认。
- 摘要：`backgroundModel` 规则是「lead 的 provider 默认模型比 lead 当前模型便宜就用默认模型，否则用当前模型」，见 [`src/backend/agent/background-model.ts:9`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/agent/background-model.ts#L9)。
- 用量限制：Agent 自己配置了 `backupModels.automatic` 时，碰到限额按配置顺序切到备用模型，频道里会出现切换标记，见 [`src/backend/agent-service.ts:4484`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/agent-service.ts#L4484)。

#### 5. 失败恢复

逻辑：停止、继续、改派、取消、归档、恢复都是显式命令，状态机由宿主改。核心原则是「不确定就暂停，不自动重放」：结果未确认的回合一律变成 `paused`，等人看过再点继续。没有租约（lease）、心跳或超时回收。

怎么判断：

- Stop：把任务及其后代设为 `paused`，错误为「Stopped. Continue or reassign this task.」，中断正在跑的回合，见 [`src/backend/channel-service.ts:1009`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L1009)。Stop 和 Archive 不进频道的串行队列，能立即生效，见 [`src/backend/channel-service.ts:247`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L247)。
- Resume（Continue）：任务及后代回到 `queued`，`revision + 1`，`assignmentCount` 清零，见 [`src/backend/channel-service.ts:1014`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L1014)。人在频道里打 continue / resume / go on / keep going 也会继续最新请求的暂停根任务，没有暂停的才继续失败的，见 [`src/backend/channel-service.ts:840`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L840)。
- Reassign：必须指定一个频道成员；只改所选任务的 owner，并把它下面已暂停或失败的子任务一起放回队列，见 [`src/backend/channel-service.ts:1003`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L1003)。
- Cancel：只接受 `paused` 或 `failed` 的任务，把同一根下所有未结束任务设为 `cancelled`，见 [`src/backend/channel-service.ts:995`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L995)。Agent 侧的 `channel_cancel` 只能取消自己拥有的运行，而且根请求必须来自人，见 [`src/backend/channel-management.ts:47`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-management.ts#L47)。
- Archive / Restore：有 `running` 任务时拒绝归档（「Stop the running work in this channel, then delete it.」）；归档把其余开放任务设为无理由的 `paused`；恢复时给它们补上「Stopped」理由，需要人逐个 Continue，见 [`src/backend/channel-service.ts:731`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L731)。界面上「Delete」实际就是归档。
- 谁有权：本机用户全部可做；远程团队成员能发 Stop、Resume、Reassign、Cancel，只有 owner 或 admin 能归档、恢复和永久删除，见 [`src/main/team-api/route-channels.ts:161`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/main/team-api/route-channels.ts#L161) 和 [`src/main/team-api/route-channels.ts:170`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/main/team-api/route-channels.ts#L170)。Agent 不能停止或改派别人的频道任务，`interrupt_agent` 也停不了频道工作（见 #17620）。
- 回合失败：回合以 `completed` 结束或虽然失败但已经发过 `channel_result`，任务算完成；`interrupted` 变成 `paused`；其它都变成 `failed`，见 [`src/backend/channel-service.ts:2835`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L2835) 和 [`src/backend/channel-service.ts:2851`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L2851)。`failed` 不是终态，`terminal()` 只认 `completed` 和 `cancelled`，见 [`src/backend/channel-service.ts:4054`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L4054)。
- 投递开始未确认：provider 没有确认回合开始时，任务暂停为「The provider has not confirmed this turn. Work will not be repeated while its outcome is unknown.」，见 [`src/backend/channel-service.ts:2190`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L2190)；调度器最多等 5 分钟让 Agent 开始，见 [`src/backend/agent/drain-scheduler.ts:86`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/agent/drain-scheduler.ts#L86)。
- 重启：`recover` 逐个检查活动 assignment。邮箱投递仍在 `starting` / `running` 的跳过；已完成且有 `turnId` 的补记完成；其余标为 `interrupted`，任务暂停为「The previous turn has no confirmed result. Check its work before you resume.」，见 [`src/backend/channel-service.ts:2208`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L2208) 和 [`src/backend/channel-service.ts:2317`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L2317)。
- 成员被移除或隐藏：被移出频道的 owner 的开放任务暂停为「The assigned member was removed.」，见 [`src/backend/channel-service.ts:701`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L701)；owner 不可用时暂停为「Reassign this task」，见 [`src/backend/channel-service.ts:1751`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L1751)。
- 超时回收：频道代码中没有 lease、heartbeat、deadline 或 reclaim。正在运行的回合没有墙钟超时，卡住的回合只能由人 Stop。#5964 的结论基本属实，但要分开看：维护者指出 assignment 不会在回合结束后停在 `starting`（回合结束即停止或失败，重启时变暂停），认为 lease 不是修复该 issue 所必需；该 issue 实际的根因是 `idle` 路由把无主任务标成 `completed`，现在只对 Agent 或例程发起的请求还会这样（见上文 [`src/backend/channel-service.ts:1629`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L1629)）。

#### 6. 结果验证

逻辑：没有独立的验收或评审环节。「完成」的判据是 provider 回合正常结束（或回合中调用过 `channel_result`）。owner 对子任务结果负责汇总，人在聊天里看结果。

怎么判断：

- 完成判据见上一节 [`src/backend/channel-service.ts:2835`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L2835)。`channel_result` 的唯一检查是：等待中的子任务或 reply 还没结束时拒绝发布，见 [`src/backend/channel-service.ts:3289`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L3289)。
- 子任务结果：父任务在 `waiting` 状态，子任务全部结束后父任务回到 `queued`，再跑一轮汇总（`channel_assign` 的说明写着「You stay the owner: integrate the result and report」），见 [`src/backend/channel-tools.ts:41`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-tools.ts#L41) 和 [`src/backend/channel-service.ts:4042`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L4042)。子任务失败也算「已结束」，父任务照样被唤醒。
- 完成检查（finish check）：OpenBot 对普通聊天有一个用后台模型判断「是否真的做完」的检查（`done | continue | user | blocked | waiting`），但频道回合明确排除在外（`!channelTurn`），见 [`src/backend/agent/turn-lifecycle.ts:2603`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/agent/turn-lifecycle.ts#L2603) 和 [`src/backend/agent/finish-check.ts:22`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/agent/finish-check.ts#L22)。
- 评审：没有内置 reviewer 角色或审批门。要评审只能由人点名某个成员，或由 owner 用 `channel_assign` 派给另一个成员，并占用 8 次委派额度（#4857 的用户就是 Coder → QA / Security / UI → Reviewer → Tech Lead → Writer 这样串起来，一个请求就用掉 6 到 8 次）。

### 特点

- 确定性路由优先，模型路由兜底：显式收件人、@ 标签、手打 @名字、回复、continue 等都不经模型；必须用模型时，选择结果以 lead 名义写进聊天，可以纠正。模型输出用 schema 严格校验，任何异常都回落到 lead。
- 每个「频道 × Agent」一条独立会话，和 Agent 主聊天并行；Agent 同一身份可以同时在几个频道干活，上限由该 Agent 的任务并行数决定。
- 「不确定就暂停」：开始未确认、重启时结果未确认、成员被移除，都暂停等人，而不是自动重试，避免同一工作做两遍。命令、投递、结果都有幂等 ID，但文档写明外部副作用没有恰好一次的保证，见 [`docs/architecture/channels-and-messaging.md:582`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/docs/architecture/channels-and-messaging.md#L582)。
- 用 `revision` 区分任务版本，旧投递完成不了被改过的任务；人发的跟进会让旧回复标记为 superseded。
- 防注入：改频道成员、指令、例程以及取消运行，只接受「根请求由人发出」的任务；Agent 或例程发起的请求不能改频道，见 [`src/backend/channel-management.ts:44`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-management.ts#L44)。在自己的聊天里调用 `create_channel` / `update_channel` 也要求本轮是本机用户的消息，见 [`src/backend/agent/openbot-tool-router.ts:2054`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/agent/openbot-tool-router.ts#L2054)。
- 可选的频道记忆隔离：开启后，频道回合里的 `openbot.remember` 写成频道记忆，不能改 Agent 自己的记忆，见 [`src/backend/agent/openbot-tool-router.ts:2466`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/agent/openbot-tool-router.ts#L2466)。
- 浏览器作为可分配资源：频道可指定只有某个成员能用内嵌浏览器，其他人调用会被拒并提示把浏览器步骤委派给他。

### 坑点

1. 并发上限写死且偏小。每频道 2 个活动投递、每请求 8 次委派都是常量，界面上看不到计数。证据：[`packages/contracts/src/ipc-chat-channels.ts:13`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/packages/contracts/src/ipc-chat-channels.ts#L13)；#4857（9 个 Agent 的流水线一个请求就碰到 8 次上限，Continue 只是把计数清零，下一阶段又停）；#17750（发给全体成员的独立只读工作也只能 2 个一起跑）。
2. 排队等待不可见。同一成员在同一频道一次只做一个任务；如果它的上一个任务没开始，后面所有给它的任务都在等，而 `taskWaits` 在这种情况下返回空，频道里没有提示。证据：[`src/backend/channel-service.ts:2013`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L2013)；#13115 维护者复现时写到「the channel showed no line about this wait」；#9402 中频道满或 lead 在别的频道工作时，消息静默等待，0.71.0 才加了「Waiting – … starts when a running task ends」提示。
3. 没有运行中回合的超时，也没有给 lead 的「拿回任务」工具。证据：频道代码中搜不到 lease / heartbeat / deadline；#17620（慢模型卡 20 分钟以上，lead 和协调 Agent 都取消不了，`interrupt_agent` 对频道任务无效，`channel_cancel` 只能在频道任务里取消自己的运行）；#11104 请求用 API / CLI 做 resume、reassign、cancel。
4. 「完成」不等于有人做过。Agent 或例程发起、没点名成员的请求，路由回 `idle` 时直接 `completed`，`ownerAgentId` 为 `null`、`assignmentCount` 为 0，频道里不留任何消息。证据：[`src/backend/channel-service.ts:1629`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L1629)；#5964 里两条任务就是这样无声结束的。
5. 回合结束的判定依赖模型配合。`channel_result` 之后要求「End your turn now with no more text」，但 Claude Code 对空回复会追加一轮，Grok / Gemini 结束方式不同被标成 failed 后重发。证据：#8416（含维护者的自动修复因 `mcp__openbot__tool_call` 不被 Claude Code 视为终止工具而未发布）；#15932（模型发完结果后继续刷了约 5500 条评论，维护者认定是模型问题，Stop 在 10 秒内能结束）。
6. 重复投递和上下文重灌。一个协调线程 3 小时 147 次请求、6 次压缩，原因是父任务被唤醒时整包重发频道说明、记忆和最近消息（4 万多字）；另一个报告里同一条用户消息 5 小时内以 `channel_resume` 重投 24 次。证据：#10509 及其 2026-11-27 的追加报告。
7. Agent 的「两个自己」互不相通。同一个 Agent 在主聊天里看不到自己在频道里做过什么，`channel_history` 只在频道任务中可用。证据：[`src/backend/agent/openbot-tool-router.ts:2034`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/agent/openbot-tool-router.ts#L2034)；#15157、#11910、#10639 都在请求放开，用户靠手写的 `/save`、`/catchup` 技能在两边搬运。
8. 归属靠 id 前缀判断。「这条请求是不是人发的」由作者 id 是否以 `routine:` 或 `agent:` 开头决定，见 [`src/backend/channel-management.ts:69`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-management.ts#L69)；`channel_reply` 任务也靠请求 id 前缀 `channel-reply-` 识别（文档写明是为了不加字段和迁移），见 [`docs/architecture/channels-and-messaging.md:372`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/docs/architecture/channels-and-messaging.md#L372)。这类判断依赖 id 形状，新加一种作者就容易漏判。
9. 没有文件层面的隔离。成员共享频道文件夹，冲突控制只靠委派方模型自觉填写 `resources`；人直接发的根任务没有资源声明，多个成员可同时改同一目录。证据：[`src/backend/channel-service.ts:1131`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L1131)、[`src/backend/channel-service.ts:4073`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L4073)；README 的 `danger-full-access` 警告 [`README.md:17`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/README.md#L17)。
10. 人和 Agent 不对等。任务 owner 只能是 Agent，没有人类 owner、优先级、截止日期。证据：#11324 及维护者回复（拆到 #10120、#8264、#9786、#5703 跟踪）。

### 图中说法核对

| 说法 | 结论 | 证据 |
| --- | --- | --- |
| Channel（项目 / 团队）里有 Lead、A、B、C | 属实 | `leadAgentId` 必须是成员之一，见 [`packages/contracts/src/ipc-chat-channels.ts:57`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/packages/contracts/src/ipc-chat-channels.ts#L57)；lead 可为空，此时需路由的请求暂停 |
| 产出 Tasks / Messages / Artifacts | 部分属实 | Tasks 和 Messages 是 SQLite 一等对象；没有独立的 Artifact 实体，产物是消息附件（`Shared/Transfers` 加清单）和频道的 Files 面板（按消息聚合文件） |
| 持久化的 Agent 团队 | 属实 | 频道、任务、投递、上下文、摘要都在 SQLite；每个「频道 × Agent」有持久会话，见 [`src/backend/migrations/0018-channels.ts:34`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/migrations/0018-channels.ts#L34)；Agent 有持久目录 |
| 基于频道（Channel）协作 | 属实 | 协作单位是频道；频道外的 Agent 也通过 `send_to_channel` 进来 |
| 任务具备明确的 Owner | 部分属实 | 路由完成后每个任务恰有一个 Agent owner，委派不改变父任务的 owner；但路由前 `ownerAgentId` 为 `null`，且 Agent 发起的请求可能以无 owner 的 `completed` 结束（#5964） |
| 支持委派、暂停与重新分配 | 属实 | `channel_assign` / `channel_transfer`，Stop / Resume / Reassign / Cancel 命令，见 [`src/backend/channel-service.ts:995`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L995)；但只有人能暂停和改派，lead Agent 不能 |
| 一频道同时 2 个任务 | 属实 | `CHANNEL_PARALLEL_LIMIT = 2`，按活动投递计数，见 [`src/backend/channel-service.ts:1161`](https://github.com/nightly-labs/openbot/blob/d06bda62b2203ea448d61125465df790303e0c98/src/backend/channel-service.ts#L1161) |
| 没有 lease / 超时回收（#5964） | 属实 | 频道代码无 lease、heartbeat、reclaim；但开始未确认有 5 分钟上限，重启时未确认结果的任务会暂停，不会卡在 `starting` |
| 适合长期维护的多角色团队 | 部分属实 | 设计目标如此（常驻 Agent、频道记忆、例程、隔离记忆）；但固定上限、重复投递、主聊天读不到频道等 issue 说明大团队长期运行时摩擦明显 |

