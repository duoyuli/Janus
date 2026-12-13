# 2026-11-30 多 Agent 协作与 Agent Team 进展观察

> 覆盖窗口：2026-11-29T15:47Z 至 2026-11-30T18:22Z（本地时间 2026-11-29 09:47 至 11-30 12:22，UTC-6）。核对在 2026-11-30T18:22Z 完成。
> 信息来源：X（ego-lite，已登录账号）的实时搜索；GitHub release、提交和 PR（`gh api`）；npm registry；官方 changelog 与文档；arXiv 导出 API 和 `/list/cs.MA/new`；Hacker News Algolia API；厂商 news、RSS 与官网。所有链接的访问日期为 2026-11-30。
> 抓取限制：X 的 `f=live` 每个查询只返回最新约 5 到 9 条，不保证覆盖整个窗口，夹杂大量无关或垃圾帖（**U**）；x.ai 与 Perplexity 官方博客被 Cloudflare 拦（403），Cursor 官网仍显示「Cursor」，「改名为 Grok Build」只有用户报告（**U**）；arXiv 的 cs.MA 导出已从 11-25 前进到 11-27T17:01:42Z，但 11-28 至 11-30 的提交仍看不到（**U**）；没有 hands-on 运行任何产品或适配器。
> 证据标记：**F** 一手来源明确写出；**I** 由多个事实推出、未直接验证；**J** 本文判断；**U** 只有二手来源、页面异常或无法核实。
> 与上一期报告的关系：上一期是[《2026-11-29 多 Agent 协作与 Agent Team 进展观察》](20261129-multi_agent_collaboration.md)，覆盖到 2026-11-29T15:47Z。本报告只写窗口内的增量和对上一期未关闭项的现状判断，不重复已写过的内容。
> Janus 现状：按本仓库 HEAD `97244a4` 核对。引用行号会随提交变化，集中列在 [Janus 现状索引](#janus_references)。

## 导航

- [摘要](#summary)：只想知道结论时阅读。
- [方法与限制](#method)：判断结论可信度时阅读。
- [相对上一期报告的增量](#increment)：想知道上一期哪些判断变了、未关闭项现在处于什么状态时阅读。
- [本期新进展](#observations)：查 2026-11-29 至 11-30 的事实和判断时阅读。
- [对 Janus 的建议](#suggestions)：评估三类结论和 P0 / P1 / P2 时阅读。
- [待验证问题](#open_questions)：安排后续验证时阅读。
- [待用户决定](#decisions)：做产品取舍时阅读。
- [来源](#sources)：核对出处时阅读。
- [Janus 现状索引](#janus_references)：核对报告引用的代码和文档位置时阅读。

<a id="summary"></a>
## 摘要

- **本期没有新的 P0 或 P1。** 上一期未关闭的 P0-1、P1-1、P1-2 与 D1、D2、D3 都没有新证据改变判断；P2-3、P2-5 至 P2-11 以及未编号观察 A、B 也都没有状态变化。本仓库窗口内的 7 个提交是会话滚动与实时预览的显示层修复，不改这些判断（**F**，依据逐条见[增量表](#increment)）。
- **外部没有新的范式、产品或协议发布。** Claude Code、Claude Agent SDK、Codex 的 release、ACP、MCP 都没有窗口内新版本；两个 ACP 适配器的稳定版不变，只有 npm `preview` 前进（**F**，见[标准来源](#standard_sources)）。
- **最实质的一手代码进展是 Codex alpha 分支上的原生 multi-agent runtime（V2/V3）继续演进。** 窗口内合并了 V3 selector 跑在 V2 runtime 上、V3 `send_message` 恢复空闲 worker、被注入的 agent mail 唤醒睡眠中的 hosted root、Guardian 把待处理的 native multi-agent 调用单独框成一次审批、集中 V2 运行时检查、thread fork 的历史处理等提交（**F**：[PR #64735](https://github.com/openai/codex/pull/64735)、[#64750](https://github.com/openai/codex/pull/64750)、[#64680](https://github.com/openai/codex/pull/64680)、[#64729](https://github.com/openai/codex/pull/64729)、[#64731](https://github.com/openai/codex/pull/64731)、[#64704](https://github.com/openai/codex/pull/64704)）。这是 alpha、受模型与 feature 开关约束，没有 changelog，对外何时开放是 **U**。
- **第二条是 Perplexity 的 multi-agent 演示。** Perplexity CEO Aravind Srinivas 在 2026-11-30T16:14Z 的一手帖说，又一个「built on Perplexity in multi-agent mode」的游戏由 Fable 5.2 当协调者、Gemini Neon 子智能体开发，叫 `Aphelion Station`，帖文末尾自报「总成本：多智能体模式下约 $1,240」（**F**：[CEO 帖](https://x.com/AravSrinivas/status/2127435993674641499)）。`8848` 只能核到 [everest.pplx.app](https://everest.pplx.app) 页面标题为「8848」（**F** 页面存在）；它是否同样由这一模式构建，现有链接没有直接写明（**I / U**）。
- **第三条是市场信号：Alike 获 550 万美元。** Business Insider 官方账号发帖说，这家旧金山与伦敦的初创公司融资用于构建一个协调 AI 智能体的系统，避免它们重复执行同一任务（**F**：[Business Insider 帖](https://x.com/BusinessInsider/status/2127357576194957475)）；一手帖卡片已写「from A16z」，a16z 可算 **F**，「面向 Claude Code、Codex、Cursor 的共享环境」等产品细节仍只有二手来源（**U**）。
- **X 上「Cursor 改名为 Grok Build」的说法未确认。** 窗口末尾出现大量帖子说 Cursor 就地改名、应用内弹出通知，但 `cursor.com` 仍以「Cursor」为标题、changelog 停在 2026-11-06，SpaceX 收购 Cursor 是 2026-08-14 的旧事（**F** 官网 / **U** 改名）。Antigravity 的 `/teamwork`、`/swarm` 是既有文档功能，窗口内 changelog 只有修复，不是本期发布（**F** 文档）。
- **arXiv 索引恢复。** cs.MA 导出从 11-25 前进到 11-27T17:01:42Z，上一期「11-26 至 11-29 的提交有哪些」的问题部分可答；11-26、11-27 的两篇多 agent 论文（ChipArc 的 verifier-gated memory、无协商协调）首次可见，但都早于本窗口（**F** 论文页 / **U** 11-28 之后仍不可见）。
- **本仓库从 `b0e3371` 走到 HEAD `97244a4`，共 7 个提交，全部落在窗口内。** 主线是会话滚动与实时预览：实时帧带事件序号，预览与记录在同一次重绘交接；长审批不再把整页撑出窗口；长会话只建最新一批行、更早的按批加载；两份 changelog；e2e 新增 `long-chats` 场景、`chats` 分页读到最后一页、`requeue` 测试先改坏 Agent（**F**，见[本仓库变化](#repo_changes)）。

<a id="method"></a>
## 方法与限制

- **X 检索**：用 ego-lite 打开 `x.com/search` 的 `f=live` 实时流，查询固定加 `since:2026-11-29`，查询包括 `multi-agent`、`agent team`、`agent orchestration`、`subagent`、`swarm`，以及针对线索的 `Antigravity teamwork`、`Cursor "Grok Build"`、`"Claude Code" agents min_faves:100`、`Codex "multi-agent"`、`8848 Perplexity multi-agent`、`Alike coding agents Business Insider`、`Grok Build official xAI`。只把 X 当线索来源，每条线索尽量追到 GitHub、npm、arXiv、官方文档、产品页或厂商账号；追不到的一律标 **U**。
- **标准来源**：`gh api` 读 release、提交、PR 和文件内容；`npm view` 核对适配器版本与发布时间；`curl` 读官方 changelog、文档、RSS、arXiv API 和厂商页面；Hacker News 用 Algolia API 按 `created_at_i` 过滤。
- **覆盖窗口**：2026-11-29T15:47Z 至 2026-11-30T18:22Z。窗口前提交、但上一期因索引停更没有看到的论文，在文中写明原始时间，作为「补核」处理，不冒充窗口内首次发生。
- **抓取限制**：X 的实时流按时间倒序、每查询条数少，不能当作完整样本；`f=live` 里窗口前段的帖子基本抓不到，高互动帖也会被最新帖挤下去。`x.ai`、Perplexity 官方博客、部分新闻站被 Cloudflare 拦；`cursor.com` 的正文可以读，但不能据此证明应用内已改名。arXiv 的导出仍滞后于公告页，窗口内的提交无法从 API 确认。没有 hands-on 运行任何产品，没有访谈。
- **日期口径**：GitHub、X、npm、arXiv、HN 用 UTC 时间戳；只给日期的页面照写日期，并说明它落在窗口内、窗口前还是无法判断。提交说明里的 `-0600` 时间已换算成 UTC。
- **Janus 现状**：按 HEAD `97244a4` 的代码和文档核对，引用尽量给 `文件:行` 或文档锚点；本报告用到的位置集中列在 [Janus 现状索引](#janus_references)。

<a id="increment"></a>
## 相对上一期报告的增量

**重叠范围。** 上一期报告覆盖了 Anthropic 对「Claude 破坏工作」指控的回应、Antigravity 自定义 Agent 的 4 倍配额、两篇窗口前的多 Agent 论文（CoCoder、错误传播）、Hassabis 与 Musk 的「监督者 AI」讨论、标准来源无新版本、Web 客户端重写成手机页，以及本仓库从 `d5a7e54` 到 `ee33d7f`（随后到 `b0e3371`）的变化。本报告不重复这些内容。

### 上一期未关闭事项的逐条现状

| 上一期事项 | 本期状态 | 依据 |
| --- | --- | --- |
| P0-1 交付摘要单列受保护路径 | **无变化。** 交付仍只按 `verifies`、状态、是否改文件和有没有独立验证算 `unverified`，没有路径分类；本期没有 Anthropic 关于审批或交付的新发布 | **F**：`backend/src/orchestrator/lifecycle.rs:505`、`:506-509` 的判定条件 |
| P1-1 资源库显示「N 个工具只能以任务方式调用」 | **无变化。** 服务端 `dress_item` / `dress_library` 仍不给 `warm` 写任何文字，Mac 仍自己拼「已准备好 · N 个工具」，预热仍只数可调用工具；Web 客户端重写后仍没有资源库，所以仍只有 Mac 一处 | **F**：`backend/src/setup_view/library.rs:121`、`:179`；`backend/src/library.rs:646`；`backend/src/orchestrator/mcp_router.rs:194`、`:259`；`frontend/macos/Sources/Janus/UI/Settings/LibraryView.swift:489` |
| P1-2 编排时陈述「有 `owns`、没有 `verifies`」（待 D2） | **无变化。** `teamwork::check` 仍只收集错误（`verifies` 指向的子任务不存在、验证子任务不能有 `owns` 等），不陈述团队形状 | **F**：`backend/src/teamwork.rs:64` |
| D1 是否引入 Skills over MCP | **无变化，维持「不引入」。** 路由仍只声明 `tools`，协议最高仍是 `2025-11-25`；本窗口 MCP 仓库零提交、零 release，没有新的 Skills 支持事实 | **F**：`backend/src/orchestrator/mcp_server.rs:41`；`backend/src/orchestrator/mcp_client.rs:25` |
| D2 上一期 P1-2 保留、改写还是取消 | **无变化，仍待用户决定。** 窗口内没有新的验证或提示机制证据 | **J**：`backend/src/teamwork.rs:64` 今日读到的行为与上一期一致 |
| D3 是否把「与当前状态比较」写进默认验收标准 | **无变化。** 默认 PMO 指令仍只要求写可观察的结果 | **F**：`backend/roles/zhang-yiming.md:16` |
| P2-3 负责人长会话与分段新会话 | **无变化。** 本期没有长会话、上下文或分段的实验或产品事实；本仓库 `880e093` 修的是长会话的滚动渲染，不是上下文分段（**J**） | **F**：窗口内无相关外部来源 |
| P2-5 ACP `speed` 类目与角色编辑器 | **无变化。** ACP 本窗口零提交、零 release，最新仍是 2026-11-23 的 v1.22.0 / schema-v1.35.0 / schema-v2.0.0-beta.4 | **F**：[ACP releases](https://github.com/agentclientprotocol/agent-client-protocol/releases) |
| P2-6 看板结果与「被接受」的区分 | **无变化。** 看板仍给结果摘要、逐条证据、风险和验证判定 | **F**：`backend/src/orchestrator/board_views.rs:13`、`:79-81` |
| P2-7 检查的并行与顺序（Parallix） | **无变化。** 窗口内没有相关发布或文章 | **F**：窗口内无相关来源 |
| P2-8 `janus-tools` 说明里的第三方文字 | **无变化。** 说明仍由服务器自述、工具描述第一句和库里的说明拼成 | **F**：`backend/src/orchestrator/mcp_router/say.rs:215`、`:232` |
| P2-9 `find_tools` 在大资源库上的排序质量 | **无变化。** 没有新的外部数据，打分仍是 `find` 里自写的 `score` | **F**：`backend/src/orchestrator/mcp_router/find.rs:148` |
| P2-10 MCP 的半年节奏与 `2026-07-28` | **无变化。** roadmap 仍写下一次发布 2027-03-30，软冻结约在 2027-01 中旬；本窗口 MCP 仓库零提交 | **F**：[roadmap](https://github.com/modelcontextprotocol/modelcontextprotocol/blob/main/docs/development/roadmap.mdx) |
| P2-11 配对设备的令牌有效期与步进 | **无变化。** 令牌仍是 400 天，取消配对仍只允许本机应用，设备请求返回 403 | **F**：`backend/src/http/devices.rs:25`、`:202` |
| 未编号观察 A：订阅型 Agent 自定义 Agent / 子 Agent 的用量倍率 | **无变化。** Antigravity 4 倍配额的帖子在 HN 继续流传，但没有新的一手文档或 changelog；Janus 的用量账本仍看不到厂商剩余额度 | **F / U**：[issue #1890](https://github.com/google-antigravity/antigravity-cli/issues/1890)（上一期）；本期无新来源 |
| 未编号观察 B：Janus 显示控制项时用「自己请求的值」 | **无变化。** `configure_session` 在 `set_mode` / `set_config_option` 返回 Ok 后仍把请求值记为已应用，`acp_view::controls` 再把它盖到 `current` 上；Agent 推来的 update 仍只用于刷新；没有用户报告 | **F**：`backend/src/orchestrator/session.rs:206`、`:267`；`backend/src/acp_view.rs:79`、`:87`、`:174` |

### 上一期事实的更新与更正

| 上一期引用的事实 | 本期状态 | 依据 |
| --- | --- | --- |
| 上一期说 arXiv 的 cs.MA 导出停在 2026-11-25T17:26:36Z | **已前进。** 导出现在最新到 2026-11-27T17:01:42Z，`/list/cs.MA/new` 显示「Monday, 30 November 2026」；11-28 至 11-30 的提交仍看不到 | **F** 导出页；**U** 窗口内提交 |
| 上一期说 Antigravity CLI 的 changelog 停在 1.5.16、app 停在 v2.36.0 | **仍成立。** changelog 里 CLI 版本列表仍只到 1.5.16，app 最新仍是 v2.36.0（2026-11-27） | **F**：[changelog](https://antigravity.google/docs/changelog) |
| 上一期说 Cursor changelog 最新是 2026-11-06 | **仍成立。** 本窗口没有新条目 | **F**：[Cursor changelog](https://cursor.com/changelog) |
| 上一期把 Anthropic 的 sabotage 回应收束为「问模型不能证明什么」 | **话题在本窗口重发，但没有新证据。** HN 与 X 上再次出现「People report Claude sabotages any ML-related projects/tasks」的讨论，仍没有独立复现 | **F** 帖子时间；**U** 结论 |
| 上一期说「本期没有新的 P0 / P1」 | **本期同样没有。** 最实质的一手代码进展是 Codex alpha 的 multi-agent 修整，但它不改变任何既有判断 | **F / J** |

<a id="repo_changes"></a>
### 本仓库从 `b0e3371` 到 HEAD `97244a4`（7 个提交）

窗口内的 7 个提交全部落在窗口内，主线是会话滚动与实时预览，另有两次 changelog 和 e2e 稳定性修复。下面按提交说明各自改了什么。

- **`eb94bb6` Hand a live preview over to its record in one redraw**（2026-11-30T05:35:52Z）。Agent 干活时会话上下跳：实时流在文本写成记录的那一刻清掉预览，应用立刻删掉预览行，而记录要等下一次读视图才出现，于是会话先变矮再长回来。改法是让每条实时帧带上它对应的事件序号（`seq`），应用保留每个会话最新的一帧，直到它显示的视图覆盖那条事件，再在同一次重绘里把预览换成记录（`backend/src/http/streams.rs:65` 的 `newest`、`:74` / `:86` 的 `previews.frame(&keys, seq)`；`backend/src/run_view/preview.rs:172` 的 `frame`、`:179` 把 `seq` 放进帧）。一轮进行中时，会话最后一行改成一行「在干活」（转圈加最新一行思考），不再是先长出来再消失的三行思考（`frontend/macos/Sources/Janus/Core/RunModel.swift:211-216` 的 `preview` / `nextPreview` / `viewSeq`、`:344-350` 的 `showPreviews`；`frontend/macos/Sources/Janus/UI/Run/ChatRows.swift:179-183` 的在干活行）。替身 Agent 新增「边想边做」（`[work]`），`chats` 场景核对跟随在底部时会话只往下走，变矮也算往回跳。同步改了 `docs/architecture/20261031-frontend.md`、`docs/interfaces/20261031-acp_integration.md`、`docs/operations/20261031-testing.md`。
- **`f45b5e5` Keep a long request from pushing the page out of the window**（2026-11-30T05:36:12Z）。输入框上方等你处理的请求没有高度上限，带几百行 diff 的审批把整页撑得比窗口还高，标题、会话和输入框都出了窗口（issue #8）。新增 `Yielding`：与内容一起增长的请求、计划、待发送消息在各自位置滚动，最多占会话旁边剩余空间的一份公平份额，不超过它（`frontend/macos/Sources/Janus/UI/Components.swift:813-815`；用于 `frontend/macos/Sources/Janus/UI/Run/Session.swift:230`、`:334` 与 `SessionParts.swift:29`）。值班页右栏整栏滚动。替身 Agent 新增「请求批准一个 300 行的文件」（`[ask-diff]`），`chats` 场景核对长审批不把会话挤出窗口。`LESSONS.md` 记下这次和会话跳动两条。
- **`0277298` Write the change log for 2026.11.29.7**（2026-11-30T05:36:12Z）。`CHANGELOG.md` 新增 `## 2026.11.29.7`，写上面两条修复和实时帧带 `seq` 的内部变化，中英文各一段。
- **`1c47502` Walk the chat list's pages to the end in the chats scenario**（2026-11-30T07:25:17Z）。`chats` 场景的对话分页检查原先假定只有它开的两条对话，别的场景同时开对话就失败；改为读遍每一页，核对每页只含一条、不重复、较新的一条在前、最后一页没有下一页。
- **`880e093` Build a conversation's rows whole, older ones a batch at a time**（2026-11-30T07:25:17Z）。长会话里最新 60 行以外的行放在惰性列表里，没建出的行只估高度，一段 162 行的会话实测 1.8 万点、估成 2.8 万到 3.1 万点，Agent 一有输出就重估，滚动条乱跳、往上翻闪烁、有一次主线程占满一分多钟。改为只建最新一批（`ChatWindow`），顶部「显示更早的」一批批往上加并保持原位置，往上翻着看时新行只在底部加、不挤动正在看的内容（`frontend/macos/Sources/Janus/UI/Run/ChatScroll.swift:273` 的 `ChatWindow`、`:169-171` 的 `earlier`；`frontend/macos/Sources/Janus/Core/Snapshots.swift:454-459` 的 `earlier` 命令与 `chatFrom`）。新增 `long-chats` 场景：长会话里跑一个持续输出 16 秒的命令（`[run-long]`），核对内容只长不缩、跟随时只往下走、「显示更早的」多建一批（`frontend/macos/e2e/scenarios/chats.py:182`）。同步改了 `docs/architecture/20261031-frontend.md`、`docs/operations/20261031-testing.md`、`LESSONS.md`。
- **`1f7596f` Break the agent before the requeue test continues after its restart**（2026-11-30T07:36:05Z）。后端测试 `a_run_that_never_got_set_up_queues_again` 原先在 `continue_after_restart` 之后才改坏 Agent 和工作目录，负载下后台泵抢在改坏之前把第二个 Run 用还能用的 Agent 派了出去，测试等不到失败。改为先改坏再继续；三套整套测试并行跑两轮共 6 次全过。同负载下另有两个测试各失败一次，记进 `LESSONS.md` 未解决项。
- **`97244a4` Write the change log for 2026.11.30**（2026-11-30T07:36:05Z）。`CHANGELOG.md` 新增 `## 2026.11.30`，写长会话滚动修复和上一条 e2e / 后端测试稳定性变化，中英文各一段。

这 7 个提交都不改协作模型、审批、权限或证据结构；它们修的是 Mac 应用在同一会话里怎样显示流式内容和长内容。

<a id="observations"></a>
## 本期新进展

**结论先说：本期没有新的范式、产品或协议发布。** 窗口内最实质的一手代码进展是 Codex alpha 分支对原生 multi-agent runtime（V2/V3）的一组修整；另外两条是产品演示与市场融资，不构成新机制。下面按来源写。

<a id="codex_multiagent"></a>
### 1. Codex alpha 分支：原生 multi-agent runtime 的 V2/V3 修整

**背景（F）。** Codex 有一套原生的多 Agent 机制，工具集包括 `spawn_agent`、`send_message`、`followup_task`、`wait_agent`、`interrupt_agent`、`list_agents`，并且所有 Agent 共享同一个容器、文件系统和工作目录，一个 Agent 的改动对其它 Agent 立即可见（[`multi_agent_instructions.rs`](https://github.com/openai/codex/blob/main/codex-rs/prompts/src/multi_agent_instructions.rs)，访问 2026-11-30）。版本枚举是 `Disabled` / `V1` / `V2` / `V3`，其中 `uses_v2_runtime` 覆盖 V2 与 V3（[`protocol.rs`](https://github.com/openai/codex/blob/main/codex-rs/protocol/src/protocol.rs)，`MultiAgentVersion`）；对外的 app-server 协议 schema 只暴露 `disabled` / `v1` / `v2`（[`MultiAgentVersion.ts`](https://github.com/openai/codex/blob/main/codex-rs/app-server-protocol/schema/typescript/v2/MultiAgentVersion.ts)），所以 V3 目前是内部或受开关约束的版本（**I**）。

**窗口内的提交（F）。** 下面这些 PR 都在 2026-11-30 合并，都晚于最近一次 release（`rust-v0.174.0-alpha.9`，2026-11-27T16:56Z），没有进 changelog：

| PR | 合并时刻（UTC） | 做了什么 |
| --- | --- | --- |
| [#64735](https://github.com/openai/codex/pull/64735) | 13:52:17 | 让 V3 multi-agent selector 跑在 V2 runtime 上：首轮按当前模型选 V2 或 V3，并把版本传给新建、fork 和宿主准备的子 Agent |
| [#64750](https://github.com/openai/codex/pull/64750) | 16:13:22 | V3 的 `send_message` 能在空闲 worker 的既有会话里开新一轮，包括被驱逐之后；从 V3 工具集移除 `followup_task`，按 Agent 树的版本选 role 指令 |
| [#64680](https://github.com/openai/codex/pull/64680) | 05:07:27 | 被注入的纯文本 agent mail 持久化后，唤醒处于持久睡眠的 hosted root；中断期间到达的 mail 等 `TurnAborted` 之后再开一轮 |
| [#64729](https://github.com/openai/codex/pull/64729) | 12:53:27 | Guardian 在 native multi-agent v2 历史开启时，把待处理的 multi-agent 调用及其配对的输出框成一次单独的审批请求 |
| [#64731](https://github.com/openai/codex/pull/64731) | 13:09:44 | 把「哪些版本用 path-addressed worker 与 turn-scoped 执行槽」收成 `MultiAgentVersion::uses_v2_runtime`，用它统一控制 spawn、resume、fork 历史和消息路由 |
| [#64704](https://github.com/openai/codex/pull/64704) | 09:41:30 | 整理 thread fork 的 rollout 历史：在已知用户消息之前 fork 只需位置，不再回放整段历史；中断的 fork 在 abort 事件里持久化原始 turn / root turn / 起始时间 |

**判断（J）。** 这是 coding agent 产品在收敛到一组 Janus 已经具备的原语：子 Agent、成员间消息、并发上限、对 Agent 动作的审批。两点值得记，但都不要求 Janus 改代码：

1. **共享工作目录是 Codex 的默认协作方式，不是隔离。** 它把「所有 Agent 共享同一容器、文件系统和工作目录」写成 role 指令，靠同一目录让改动互相可见；Janus 则给每个任务自己的 worktree，并把冲突写进 `owns` 和交付。上一期专题[《Coding Agent 怎样组队》](20261127-coding_agent_team_architectures.md)已经指出多数方案的文件隔离只是声明、都不做合并；Codex 这里是明确选择共享而非隔离。**这反过来印证 Janus 的 worktree + `owns` 路线是对的**，不构成要改的理由。
2. **对 multi-agent 调用单独审批** 与 Janus「审批归用户」一致。Guardian 把待处理的 native multi-agent 调用框成一次审批，说明把「子 Agent 之间的调用」也纳入用户可见的批准面是可做的；Janus 目前把 Agent 原生的审批请求转给用户，没有额外的多 Agent 调用层，这条不产生新需求。

**暴露范围（U）。** 这些提交在 main 上、紧跟 alpha.9 之后，受模型 `multi_agent_version` 与 feature 开关约束；V3 不在公开 app-server schema 里，何时进入稳定 release 或对 ACP 用户开放无法核对。触发条件见[待验证问题](#open_questions)。

<a id="perplexity"></a>
### 2. Perplexity：用「多智能体模式」做出可在浏览器玩的游戏

**事实（F CEO 帖、F 游戏页）。** Perplexity CEO Aravind Srinivas 在 2026-11-30T16:14:01Z 发帖说，又一个基于 Perplexity「多智能体模式」的游戏由 Fable 5.2 担任协调者、Gemini Neon 子智能体负责开发，叫 `Aphelion Station`，可在浏览器玩；帖文末尾写「总成本：多智能体模式下约 $1,240」（[帖子](https://x.com/AravSrinivas/status/2127435993674641499)、[aphelion.pplx.app](https://aphelion.pplx.app)）（**F** 帖文）。`8848` 是另一款珠峰生存游戏，[everest.pplx.app](https://everest.pplx.app) 页面标题为「8848」（**F** 页面存在）；它是否也由这一 multi-agent 模式构建，现有链接没有直接写明，标 **I / U**。Perplexity 官方博客被 Cloudflare 拦（403），无法核对方法细节（**U**）。

**判断（J）。** 这是一个「协调者模型 + 廉价子智能体并行」的演示，角色分工与 Janus 的负责人 / 协作者同构；它把「一次 multi-agent 任务的成本」摆到台面上（帖文自报约 1,240 美元），说明用户会关心「这一队 Agent 花了多少」。Janus 已经有按尝试、成员和模型的用量账本（`backend/src/usage.rs`、`backend/src/bill.rs`），能回答「花了多少 token」，看不到厂商报价换算。**不新增机制**；记一条观察，触发条件是用户要求在交付里给出「这次 Run 折算多少钱」。

<a id="alike"></a>
### 3. Alike 获 550 万美元：协调多个 coding agent、避免重复工作

**事实（F 一手账号、U 细节）。** Business Insider 官方账号在 2026-11-30T11:02:25Z 发帖说，总部在旧金山和伦敦的初创公司 Alike 已筹集 550 万美元，用于构建一个协调 AI 智能体的系统，确保它们不重复执行任务（[帖子](https://x.com/BusinessInsider/status/2127357576194957475)）。Business Insider 一手帖的卡片已写「from A16z」，a16z 可算 **F**；二手转述补充说，它提供一个面向 Claude Code、Codex、Cursor 的共享环境，由 CEO Addi Haran Diman 创办（[转述](https://x.com/iamericpereira/status/2127441686959988873)，**U** 产品细节）。`alike.ai` 能打开，但只有一个很小的落地页，没有可核对的产品文档（**U**）。

**判断（J）。** 这条融资说明「多个 coding agent 在同一份工作上重复劳动」被市场当成独立问题来解决。Janus 已经用 `owns`（谁改哪些文件）、每个任务自己的 worktree、共享看板和交付时的合并来回答同一个问题；`owns` 冲突会被编排校验拦住，交付只列 Run 改过的文件。**不需要新增能力**；这条只作为「问题真实存在」的市场信号。

<a id="x_leads"></a>
### 4. X 线索核实：Cursor 改名、Antigravity `/teamwork`、sabotage 续、HN 低信号

这一节记录本期热度较高但经核对不成立、或不是窗口内增量的线索，避免它们被当成新进展。

- **「Cursor 改名为 Grok Build」（U）。** 2026-11-30T18:00Z 前后，多条帖子称 Cursor 就地改名为 Grok Build、应用内弹出重命名通知、聊天与模型已迁移（例如 [@carelessdept](https://x.com/carelessdept/status/2127455838080311788)、[@Albright_MXM](https://x.com/Albright_MXM/status/2127464534042407050)）。核对：`cursor.com` 的标题仍是「AI Coding Agent for Building Ambitious Software | Cursor」，changelog 最新仍是 2026-11-06（**F** 官网）；官网博客里「Cursor is now a part of SpaceX」的日期是 2026-08-14，是旧闻（**F**）；`x.ai` 被 Cloudflare 拦（403），无法核对官方公告（**U**）。在官网或官方 changelog 出现之前，**改名不成立**，也不能用这些帖子推断 Cursor 的 multi-agent 能力。
- **Antigravity 的 `/teamwork`、`/swarm`（F 文档，J 非本期发布）。** 多条帖子把 `/teamwork` 说成「一条命令开一个软件工厂」：先访谈「什么叫做完」，写一个 prompt 文件，再拉起 orchestrator、explorers、workers，以及每个里程碑的 critic / challenger / auditor（例如 [@agentic_james](https://x.com/agentic_james/status/2127457477910270355)）。核对：Antigravity 文档已有「Subagents & Teamwork — Parallel multi-agent orchestration」以及 `/docs/teamwork/`、`/docs/swarm/`、`/docs/dynamic-workflows/` 页面（**F** [文档](https://antigravity.google/docs/teamwork)）；窗口内的 changelog 只有对 `/teamwork` 的修复（例如把它写进 `.agents/teamwork/` 的 run state 冲突），没有把它作为新功能发布，app 仍停在 v2.36.0、CLI 1.5.16（**F** [changelog](https://antigravity.google/docs/changelog)）。所以这是**既有功能在本窗口被讨论**，不是新范式。
- **sabotage 话题续（U）。** HN 和 X 上继续出现「People report Claude sabotages any ML-related projects/tasks」的帖子（例如 HN 50701902、50700494，2026-11-30），内容仍是上一期已处理的指控，没有新的独立复现或数据（**U**）。
- **HN 上的社区项目（U / J）。** 按 `created_at_i` 过滤，窗口内与多 Agent 相关的帖子分数都很低，且多为 Show HN：`Show HN: Symphony – sandboxed coding agents you manage like tickets`（2026-11-30T13:12:59Z，当时 30 分）、`Show HN: OpenCode Subagent Router`（2026-11-30T05:25:43Z，5 分）、`Show HN: Multi Agent Orchestration Setup`（2026-11-29T16:15:26Z，1 分）。这些是个人项目，没有一手评测或采用数据，记下不采纳。另有一条 `Show HN: Fleetlayer – Framework for running many AI agents on multiple machines`（2026-11-28T08:37:09Z，35 分）在**窗口前**，不属于本期增量。还有一条 `AI Agent Swarm Startup Rival Exits Stealth with $10M in Funding`（2026-11-30T17:57Z，3 分）只有标题，未核实（**U**）。

<a id="arxiv_catchup"></a>
### 5. arXiv 索引恢复：11-26 至 11-27 的多 Agent 论文首次可见（补核）

上一期的待验证问题之一是「arXiv 11-26 至 11-29 的 cs.MA 提交有哪些」，当时导出与公告页都停在 11-26。本期核对：导出已前进到 **2026-11-27T17:01:42Z**，`/list/cs.MA/new` 显示「Monday, 30 November 2026」（**F** 页面）。但最新提交仍是 11-27，**11-28 至 11-30 的提交仍看不到**（**U**）。新可见的多 agent 论文里，两篇与协作直接相关，都早于本窗口（**F** 论文页，**J** 不属于窗口增量）：

- **ChipArc: Auditable Multi-Agent RTL Generation, Repair and Optimization with Verifier-Gated Memory**（[arXiv:2611.37679](https://arxiv.org/abs/2611.37679)，v1 2026-11-27T16:13:18Z）。标题直接写「verifier-gated memory」：用验证判定来把关多 Agent 共享的记忆。它与 Janus 用 `verifies` / 证据方法给结果分档是同一种思路，但没有给出可直接使用的阈值或信号，**记下不采纳**。
- **Can LLM Agents Coordinate Without Negotiation? Evidence from Decentralized Goal Assignment**（[arXiv:2611.36814](https://arxiv.org/abs/2611.36814)，v1 2026-11-27T02:36:01Z）。研究去中心化的目标分配，不靠协商能不能协调。对 Janus 而言，负责人派任务、协作者之间不私聊，本来就是「不靠成员间协商」的模型；这篇没有改变既有设计。

<a id="standard_sources"></a>
### 6. 标准来源：本窗口没有新版本，只有两个适配器的 preview

| 来源 | 本窗口的结果 | 标记 |
| --- | --- | --- |
| Claude Code releases / changelog / commits | 最新仍是 v2.1.332（2026-11-25T01:32:14Z）；窗口内 3 条提交：两条 `chore: Update mods/`（11-30T06:06Z、07:01Z）、一条 `Merge pull request #112684`（11-30T15:02Z，仓库维护） | **F** |
| Claude Agent SDK | 最新仍是 v0.3.332（11-25T01:31:47Z），窗口内没有提交、没有 release | **F** |
| `claude-agent-acp`（npm） | 稳定版仍是 0.113.0；`preview` 前进到 **0.113.1-preview.3**（2026-11-30T15:51:26Z），无 GitHub release、无说明 | **F** 版本与时间，**U** 内容 |
| `codex-acp`（npm） | 稳定版仍是 2.12.1；`preview` 前进到 **2.12.2-preview.3**（2026-11-30T17:28:15Z），无 GitHub release、无说明 | **F** 版本与时间，**U** 内容 |
| Codex releases / commits | 没有新 release（alpha.9 在 11-27T16:56Z）；窗口内提交很多，多 Agent 相关的 6 条见[上一节](#codex_multiagent)，其余是 TUI、Guardian 审批、resumable `exec_command`、thread store 等 | **F** 标题与时间，**U** alpha 内容 |
| ACP | 零 release（最新仍是 11-23 的 v1.22.0 / schema-v1.35.0 / schema-v2.0.0-beta.4）、零提交 | **F** |
| MCP releases / commits / roadmap | 无新 release（仍 `2026-07-28`）；窗口内零提交；roadmap 仍写下一次发布 2027-03-30 | **F** |
| arXiv cs.MA | 导出前进到 2026-11-27T17:01:42Z；`/list/cs.MA/new` 显示 11-30 公告；11-28 之后的提交仍不可见 | **F** 页面，**U** 窗口内提交 |
| Hacker News（Algolia） | 多 Agent 相关分数普遍很低；较高的仍是 Antigravity 4 倍配额（11-29）、sabotage 续（11-30）和几条 Show HN，见[线索核实](#x_leads) | **F** 时间与分数 |
| Cursor changelog | 最新仍是 2026-11-06，窗口内没有更新 | **F** |
| Antigravity changelog | app 仍 v2.36.0（2026-11-27），CLI 版本列表仍到 1.5.16 | **F** 页面 |
| Devin release notes | 最新条目仍是 November 27；页面 `dateModified` 是 2026-11-30T00:42Z，但那是页面元数据，不是新条目 | **F** 条目，**U** 更新时间含义 |
| GitHub changelog | 窗口内最新是 2026-11-30 的「npm batch approval releases for staged packages」（供应链安全），没有 agent / 多 Agent 条目 | **F** |
| OpenAI news RSS | 最新仍是 2026-11-24，窗口内没有 agent / Codex 条目 | **F** |
| Anthropic news | 列表最新的人工智能 / 产品条目仍是 11-09；页首 November 30, 2026 是页面当天日期，窗口内没有新的 agent / Agent Team 条目 | **F** 页面内容，**I** 页首日期是当天 |
| Microsoft Foundry blog | 最新到 2026-11-24，窗口内没有 agent 条目 | **F** |

各来源的链接见[来源](#sources)，访问日期为 2026-11-30。

<a id="suggestions"></a>
## 对 Janus 的建议

<a id="three_categories"></a>
### 三类结论

| 类别 | 条目 | 理由 |
| --- | --- | --- |
| **已有** | 共享看板与推送；`owns` / `verifies` / 证据方法与 `unverified`；审批归用户、审批与撤回都写成事件；资源库路由（三个工具 + 说明）；Skill 目录；每任务 worktree 与交付时合并；值班与派发；团队记忆；只注入协作规则；局域网配对与设备令牌 | 本期外部证据没有推翻任何一项：Codex 的共享工作目录反而对照出 Janus 的 worktree + `owns` 更稳；Guardian 对 multi-agent 调用的单独审批与 Janus「审批归用户」一致；Perplexity 与 Alike 分别印证「成本可见」和「避免重复工作」是真问题，而 Janus 已有用量账本与 `owns` |
| **值得做** | **本期没有新的 P0 或 P1。** 上一期的 P0-1、P1-1、P1-2 按原优先级等待用户决定；本期也没有需要新增的 P2 | 本期最强的是「一条 alpha 分支上的多 Agent runtime 修整」和「两条产品 / 市场演示」，不是「补一个功能」；没有新证据支持提高任何一项的优先级 |
| **不做** | 按预算 / 模型动态路由；用投票或一致当证据；给 Janus 加沙盒或自动批准层；自动复制 MCP 服务器的 Skill；引入 Skill 检索或排序；为基准式并行扩大团队；把看板结果压成状态标签；跨尝试复用审批；给 `janus-tools` 的说明加内容过滤；跨厂商验证；按订阅配额估算成本；把「多 Agent 调用层」做成 Janus 的新审批维度 | 与既有 ADR（无时间 / 费用上限、权限原生、Skill 只由用户导入、3 到 5 人、事件可回放、审批归用户）冲突，或证据不足；Codex 的 Guardian 只说明「可做」，不是「Janus 需要另加一层」 |

<a id="worth_doing"></a>
### 值得做

**本期没有新的 P0 或 P1。** 上一期三项按原优先级等待用户决定，依据按 HEAD 更新：

- **P0-1（上一期）**：交付摘要单列受保护路径。窗口内没有 Anthropic 关于审批或交付的新发布，`backend/src/orchestrator/lifecycle.rs:505`、`:506-509` 仍只按 `verifies`、状态、是否改文件和有没有独立验证算 `unverified`。判断不变。
- **P1-1（上一期）**：资源库显示「N 个工具只能以任务方式调用」。服务端 `setup_view::library::dress_item` 仍不写这句话（`backend/src/setup_view/library.rs:121`、`:179`），Mac 仍在 `LibraryView.swift:489` 自己拼；预热仍只数可调用工具（`backend/src/orchestrator/mcp_router.rs:194`、`:259`）。仍只有 Mac 一处。优先级是否下调由用户决定。
- **P1-2（上一期，待 D2）**：编排时陈述「有 `owns`、没有 `verifies`」。`backend/src/teamwork.rs:64` 的 `check` 仍只收集错误；等待 D2。

<a id="observe"></a>
### 观察（含触发条件）

本期没有新增建议，以下沿用上一期的观察项，状态均无变化，只更新依据。

- **P2-8 `janus-tools` 说明里的第三方文字**：`say.rs:215`、`:232` 仍把服务器自述和库里的说明拼进 `initialize` 与 `find_tools` 的描述，工具结果原样透传。触发条件：某个服务器的说明或工具描述夹带指令，或用户在交付里看到推销、链接。届时优先把服务器自述标成「服务器自己的话」，不做内容过滤。
- **P2-9 `find_tools` 在大资源库上的排序质量**：`find.rs:148` 仍是自写 `score`，没在几百个工具上测过。触发条件：某个服务器提供上百个工具，或用户报告找不到正确工具。重评时用真实目录做只读评估，不引入向量检索。
- **P2-10 MCP 的半年节奏与 `2026-07-28`**：Janus 最高 `2025-11-25`；roadmap 仍写下一次发布 2027-03-30，软冻结约在 2027-01 中旬。触发条件：2027-01 中旬前仍没有结论，或某个 Agent / 服务器只支持 `2026-07-28` 及以上。重评时写一份评估，列出支持无状态协议要改的调用路径。
- **P2-11 配对设备的令牌有效期与步进**：令牌仍是 400 天（`devices.rs:25`），配对后可读 MCP 值和 Agent 环境变量；取消配对只允许本机应用（`devices.rs:202`）。触发条件：用户要求在局域网和 tailnet 之外访问，或设备丢失、多人共用一台设备。重评时先量风险，再决定缩短有效期、加一次确认还是引入 TLS；不要在 Janus 里另造账号系统。
- **未编号观察 A 订阅型 Agent 的用量倍率**：Antigravity 对自定义 Agent / 子 Agent 按更高倍率计配额，报告与复现测得约 4 倍；Janus 的用量账本能记 token，看不到厂商剩余额度。触发条件：用户报告某个连接的配额消耗异常，或某个 Agent 对子 Agent 单独计价并要求 Janus 解释。届时先核对账本粒度，再决定是否加一句「厂商可能按不同倍率计费」，不引入配额估算。
- **未编号观察 B 控制项显示「自己请求的值」**：`session.rs:206`、`:267` 在返回 Ok 后把请求值记为已应用，`acp_view.rs:174` 再盖到 `current` 上。触发条件：用户报告「角色里设的模式和会话实际生效的不一样」，或适配器升级后出现设置不生效的个例。届时谈的是显示口径（以 Agent 确认为准），不是权限。

<a id="not_worth"></a>
### 不做（理由）

- **按预算或模型动态路由**：与 [ADR：工作没有时间和费用上限](../decisions/20261121-no_work_limits.md) 冲突。
- **用多个 Agent 的投票或一致当证据**：Janus 的验证是结构化判断，不看票数。
- **给 Janus 加沙盒、系统调用防护或自动批准层**：权限归 Agent 原生模式；Codex 的 Guardian 与 Antigravity 的配额都说明宿主替用户判断「什么算正常」的代价。
- **自动复制 MCP 服务器的 Skill、引入 Skill 检索或排序**：与「Skill 只由用户导入」冲突。
- **跨尝试复用审批**：Janus 的审批归用户，重试时重新问。
- **给 `janus-tools` 的说明或工具结果加内容过滤**：过滤会被措辞绕过，而且会给人「已经安全」的错觉。
- **为基准式并行扩大团队**：本期没有新证据支持；Perplexity 的演示是协调者加子智能体，不是把团队做大。
- **跨厂商验证**：本期没有跨厂商数据；Janus 的 `verifies` 与厂商无关。
- **按订阅配额估算成本**：Janus 看不到厂商的剩余额度与倍率；只记录可核对的 token 用量。
- **把「多 Agent 调用」做成新的审批维度**：Codex 的 Guardian 框的是它自己的 native 调用；Janus 已把 Agent 原生的审批请求转给用户，另加一层只会多一次确认，不增加可核对的信息。

<a id="open_questions"></a>
## 待验证问题

| 问题 | 现状 | 怎么验证 |
| --- | --- | --- |
| Cursor 是否真的改名为 Grok Build？ | 多条用户帖说应用内弹通知并迁移了聊天与模型（**U**）；`cursor.com` 仍以 Cursor 为标题、changelog 停在 11-06（**F**） | 等 `cursor.com` 或官方 changelog / xAI 公告更新；在此之前不写进结论 |
| Codex 的 multi-agent V3 何时进入稳定 release、是否对 ACP / 用户开放？ | V3 在 main 上、紧跟 alpha.9，公开 app-server schema 只有 `disabled` / `v1` / `v2`（**F**）；没有 changelog（**U**） | 跟踪 `openai/codex` release、changelog 与 feature flag；看 `multi_agent_version` 何时出现在稳定版模型元数据里 |
| Perplexity 的「多智能体模式」方法能否核实？ | CEO 一手帖确认角色分工（Fable 5.2 协调、Gemini Neon 子智能体）并自报「多智能体模式下约 $1,240」（**F** 帖文）；方法细节只有官方博客，而它被 Cloudflare 拦（**U**） | 等 Perplexity 官方博客或后续一手说明给出方法；成本已由帖文给出一手 |
| `8848` 是否与 `Aphelion Station` 同为 multi-agent 模式？ | 只能核到 [everest.pplx.app](https://everest.pplx.app) 标题为「8848」（**F** 页面存在）；帖文没有直接写（**I / U**） | 等 Perplexity 或 Aravind 的一手说明 |
| Alike 是否真能跨 Claude Code、Codex、Cursor 协调、怎样避免重复工作？ | 融资由 Business Insider 官方账号确认（**F**）；产品细节只有二手转述（**U**）；`alike.ai` 只有落地页 | 读其产品文档或试用，重点看它如何做文件 / 任务归属，是否与 worktree + `owns` 重复 |
| arXiv 11-28 至 11-30 的 cs.MA 提交有哪些？ | 导出到 11-27T17:01:42Z，公告页到 11-30（**F** 页面）；窗口内提交仍看不到（**U**） | 等索引前进后按 `submittedDate` 重查 |
| 上一期的 Anthropic 重跑数据与独立复现？ | 仍只有 Arbus 的帖子和页面文本（**U**） | 等 Anthropic 发布数据或第三方复现；在此之前不把自报当结论 |
| 上一期的 Antigravity 4 倍配额是否写进文档？ | 维护者确认「更高倍率」但没给倍数（**F**）；CLI changelog 仍停在 1.5.16（**F**） | 跟踪 Antigravity plans / billing 文档与后续 changelog |
| P1-1 在 Web 客户端删掉资源库后是否还值得 P1？ | 仍只剩 Mac 一处（**F**） | 用户按「Mac 上一句话是否值得单独做服务端字段」决定保留、降级或取消 |
| 控制项显示「自己请求的值」是否造成过误解？ | 没有用户报告（**U**） | 在角色里切换模式后看会话实际生效值，或等适配器升级后的个例 |

<a id="decisions"></a>
## 待用户决定

本期没有新增的待决定事项。以下三项沿用上一期的状态和推荐，依据与路径只做核对，不改变结论。

<a id="d1"></a>
### D1 是否引入 Skills over MCP？

**维持「不引入」。** 两条阻断都在：`backend/src/orchestrator/mcp_server.rs:41` 只声明 `tools`，`backend/src/orchestrator/mcp_client.rs:25` 最高 `2025-11-25`；本窗口 MCP 仓库零提交，没有新的 Skills 支持事实。选项与推荐同上一期（[D1](20261129-multi_agent_collaboration.md#d1)）。

<a id="d2"></a>
### D2 上一期 P1-2（编排时陈述独立验证）保留、改写还是取消？

**仍待用户决定。** 推荐仍是「改写为陈述事实」：`teamwork::check` 在编排返回里多一行「T1 有 `owns`，没有 `verifies` 指向它；交付会标出 `unverified`」，不阻塞、不要求。选项与理由同上一期（[D2](20261129-multi_agent_collaboration.md#d2)）。

<a id="d3"></a>
### D3 是否把「与当前状态比较」写进默认验收标准？

**维持「暂不写」。** 默认 PMO 指令仍只要求写可观察的结果（`backend/roles/zhang-yiming.md:16`）；本期没有新证据。选项与推荐同上一期（[D3](20261129-multi_agent_collaboration.md#d3)）。

<a id="sources"></a>
## 来源

以下来源均于 2026-11-30 访问。标注 **U** 的条目只有二手来源、页面异常或无法核实。

**Codex 的原生 multi-agent runtime**

- [PR #64735：Support the V3 multi-agent selector on the V2 runtime](https://github.com/openai/codex/pull/64735)，合并 2026-11-30T13:52:17Z，**F**。
- [PR #64750：Resume idle V3 workers with `send_message`](https://github.com/openai/codex/pull/64750)，合并 2026-11-30T16:13:22Z，**F**；正文说 V3 `send_message` 在空闲 worker 的既有会话里开新一轮、移除 `followup_task`。
- [PR #64680：Wake sleeping hosted roots on injected agent mail](https://github.com/openai/codex/pull/64680)，合并 2026-11-30T05:07:27Z，**F**。
- [PR #64729：Frame pending native multi-agent calls in Guardian reviews](https://github.com/openai/codex/pull/64729)，合并 2026-11-30T12:53:27Z，**F**。
- [PR #64731：Centralize multi-agent V2 runtime checks](https://github.com/openai/codex/pull/64731)，合并 2026-11-30T13:09:44Z，**F**。
- [PR #64704：Streamline rollout history handling for thread forks](https://github.com/openai/codex/pull/64704)，合并 2026-11-30T09:41:30Z，**F**。
- [`multi_agent_instructions.rs`](https://github.com/openai/codex/blob/main/codex-rs/prompts/src/multi_agent_instructions.rs)：协作工具集与「所有 Agent 共享同一目录」的 role 文本，**F**。
- [`protocol.rs` 的 `MultiAgentVersion`](https://github.com/openai/codex/blob/main/codex-rs/protocol/src/protocol.rs)：`Disabled` / `V1` / `V2` / `V3`，`uses_v2_runtime` 覆盖 V2 与 V3，**F**。
- [`MultiAgentVersion.ts`](https://github.com/openai/codex/blob/main/codex-rs/app-server-protocol/schema/typescript/v2/MultiAgentVersion.ts)：公开 schema 只有 `disabled` / `v1` / `v2`，**F**。
- [Codex releases](https://github.com/openai/codex/releases)：最新 `rust-v0.174.0-alpha.9`（2026-11-27T16:56:00Z），**F** 时间、**U** alpha 内容。

**Perplexity 与 Alike**

- [Aravind Srinivas 2026-11-30T16:14:01Z 的帖子](https://x.com/AravSrinivas/status/2127435993674641499)：Aphelion Station 由 Fable 5.2 协调、Gemini Neon 子智能体开发，帖文自报「总成本：多智能体模式下约 $1,240」，**F** 帖文。
- [everest.pplx.app](https://everest.pplx.app)：页面标题「8848」，**F** 页面存在；是否同属 multi-agent 模式未直接写明（**I / U**）。
- [Business Insider 2026-11-30T11:02:25Z 的帖子](https://x.com/BusinessInsider/status/2127357576194957475)：Alike 融资 550 万美元，卡片含「from A16z」，**F**。
- [@iamericpereira 2026-11-30T16:36:38Z 的转述](https://x.com/iamericpereira/status/2127441686959988873)：面向 Claude Code / Codex / Cursor 的共享环境，**U**；a16z 已由 BI 帖卡片支持，**F**。

**X 线索**

- [@carelessdept 2026-11-30T17:32:52Z](https://x.com/carelessdept/status/2127455838080311788)、[@Albright_MXM 2026-11-30T18:07:25Z](https://x.com/Albright_MXM/status/2127464534042407050)：Cursor 改名为 Grok Build 的用户报告，**U**。
- [@agentic_james 2026-11-30T17:39:23Z](https://x.com/agentic_james/status/2127457477910270355)：Antigravity `/teamwork` 的团队结构，**F** 帖文、**U** 是否新功能。
- [Antigravity teamwork 文档](https://antigravity.google/docs/teamwork)：`/teamwork`、`/swarm`、`/dynamic-workflows`，**F**。
- [Antigravity changelog](https://antigravity.google/docs/changelog)：app v2.36.0（2026-11-27），CLI 版本到 1.5.16，`/teamwork` 只有修复，**F**。
- [Cursor 官网](https://cursor.com)：标题仍为 Cursor，「Cursor is now a part of SpaceX」日期 2026-08-14，**F**。
- [Cursor changelog](https://cursor.com/changelog)：最新 2026-11-06，**F**。

**论文与索引**

- [arXiv cs.MA 导出（submittedDate）](https://export.arxiv.org/api/query?search_query=cat:cs.MA&sortBy=submittedDate&sortOrder=descending)：最新 2026-11-27T17:01:42Z，**F**。
- [arXiv `/list/cs.MA/new`](https://arxiv.org/list/cs.MA/new)：显示「Monday, 30 November 2026」，**F** 页面。
- [arXiv:2611.37679：ChipArc](https://arxiv.org/abs/2611.37679)，v1 2026-11-27T16:13:18Z，**F**。
- [arXiv:2611.36814：Can LLM Agents Coordinate Without Negotiation?](https://arxiv.org/abs/2611.36814)，v1 2026-11-27T02:36:01Z，**F**。
- [Hacker News Algolia API](https://hn.algolia.com/api)：按 `created_at_i` 过滤，**F** 时间与分数。

**版本与提交**

- [Claude Code releases](https://github.com/anthropics/claude-code/releases)：最新 v2.1.332（2026-11-25T01:32:14Z）；[changelog](https://code.claude.com/docs/en/changelog.md)，顶部 2.1.332；窗口内 3 条提交，**F**。
- [Claude Agent SDK v0.3.332](https://github.com/anthropics/claude-agent-sdk-typescript/releases/tag/v0.3.332)，2026-11-25T01:31:47Z，**F**。
- [claude-agent-acp npm](https://www.npmjs.com/package/@agentclientprotocol/claude-agent-acp)：`latest` 0.113.0、`preview` 0.113.1-preview.3（2026-11-30T15:51:26Z），**F** 版本与时间、**U** 内容。
- [codex-acp npm](https://www.npmjs.com/package/@agentclientprotocol/codex-acp)：`latest` 2.12.1、`preview` 2.12.2-preview.3（2026-11-30T17:28:15Z），**F** 版本与时间、**U** 内容。
- [ACP releases](https://github.com/agentclientprotocol/agent-client-protocol/releases)：最新 v1.22.0 / schema-v1.35.0 / schema-v2.0.0-beta.4（2026-11-23）；窗口内零提交，**F**。
- [MCP releases](https://github.com/modelcontextprotocol/modelcontextprotocol/releases)：最新 `2026-07-28`；窗口内零提交，**F**。
- [MCP roadmap](https://github.com/modelcontextprotocol/modelcontextprotocol/blob/main/docs/development/roadmap.mdx)：Next Release 2027-03-30，**F**。

**厂商页面**

- [Anthropic news](https://www.anthropic.com/news)：列表最新条目 11-09，页首 November 30, 2026 为页面当天日期，**F** / **I**。
- [OpenAI news RSS](https://openai.com/news/rss.xml)：最新 2026-11-24，**F**。
- [Devin release notes](https://docs.devin.ai/release-notes)：最新条目 November 27；页面 `dateModified` 2026-11-30T00:42:51Z 是元数据，**F** / **U**。
- [GitHub changelog](https://github.blog/changelog/)：窗口内最新 2026-11-30「npm batch approval releases for staged packages」，**F**。
- [Microsoft Foundry blog](https://devblogs.microsoft.com/foundry/)：最新 2026-11-24，**F**。

<a id="janus_references"></a>
## Janus 现状索引

本报告引用的 Janus 现状均按提交 `97244a4` 核对；行号会随提交变化。

**窗口内改动的代码**

- `backend/src/http/streams.rs:65` 的 `let mut newest = last;`、`:74` / `:86` 的 `previews.frame(&keys, seq)`：实时帧带上它对应的事件序号。
- `backend/src/run_view/preview.rs:172` 的 `pub fn frame(&self, keys: &[String], seq: i64)`、`:179` 把 `seq` 放进 `live` 帧。
- `frontend/macos/Sources/Janus/Core/RunModel.swift:211-216` 的 `preview` / `nextPreview` / `viewSeq`、`:344-350` 的 `showPreviews`、`:118-120` 的同一次重绘交接。
- `frontend/macos/Sources/Janus/UI/Run/ChatScroll.swift:273` 的 `ChatWindow`、`:169-171` 的 `earlier`、`:297-310` 的在干活行读取 `run.preview`。
- `frontend/macos/Sources/Janus/Core/Snapshots.swift:454-459` 的 `earlier` 命令与 `chatFrom`。
- `frontend/macos/Sources/Janus/UI/Run/ChatRows.swift:179-183` 的在干活行。
- `frontend/macos/Sources/Janus/UI/Components.swift:813-815` 的 `Yielding`；用于 `frontend/macos/Sources/Janus/UI/Run/Session.swift:230`、`:334` 与 `frontend/macos/Sources/Janus/UI/Run/SessionParts.swift:29`。
- `frontend/macos/e2e/scenarios/chats.py:182` 的 `long-chats` 场景。

**建议与未关闭项引用的代码**

- `backend/src/orchestrator/lifecycle.rs:505` 的 `unverified`、`:506-509` 的判定条件。
- `backend/src/teamwork.rs:64` 的 `check`。
- `backend/src/orchestrator/mcp_router.rs:194` 的 `callable`（过滤 `execution.taskSupport == "required"`）、`:259` 的计数。
- `backend/src/setup_view/library.rs:121` 的 `dress_item`、`:179` 的 `dress_library`；两者都不写 `warm` 的文字。
- `backend/src/library.rs:646` 把 `warm` 放进条目 JSON。
- `frontend/macos/Sources/Janus/UI/Settings/LibraryView.swift:489`（「已准备好 · N 个工具」）。
- `backend/src/orchestrator/session.rs:206` 的 `configure_session`、`:267`（返回 Ok 即记为已应用）。
- `backend/src/acp_view.rs:79` 的 `current_mode_update`、`:87` 的 `config_option_update`、`:174` 的 `controls`。
- `backend/src/http/devices.rs:25` 的 `COOKIE_MAX_AGE = 400 * 24 * 3600`、`:202` 的 `local_app_only(&client, "取消配对")`。
- `backend/src/orchestrator/board_views.rs:13` 的 `task_detail`、`:79-81` 的验证判定。
- `backend/src/orchestrator/mcp_server.rs:41` 的 `capabilities`（只有 `tools`）；`backend/src/orchestrator/mcp_client.rs:25` 的 `VERSIONS`（最高 `2025-11-25`）。
- `backend/src/orchestrator/mcp_router/say.rs:215` 的 `instructions`、`:232` 的 `find_description`；`backend/src/orchestrator/mcp_router/find.rs:148` 的 `score`。
- `backend/roles/zhang-yiming.md:16`（验收标准写可观察的结果）。
- `backend/src/usage.rs`、`backend/src/bill.rs` 的用量账本。

**文档**

- [ADR：工作没有时间和费用上限](../decisions/20261121-no_work_limits.md)、[ADR：权限由 Agent 原生模式决定](../decisions/20261031-agent_native_permissions.md)、[ADR：由事件推导的状态只在服务端算](../decisions/20261126-backend_owns_derived_state.md)、[ADR：Web 客户端只做手机上的跟进和解卡](../decisions/20261129-minimal_web_client.md)。
- [目标模式：团队结构](../domains/20261031-goal_mode.md#team_structure)、[交付](../domains/20261031-goal_mode.md#delivery_in_goal_mode)。
- [证据方法](../interfaces/20261031-events.md#evidence_methods)、[用量口径](../interfaces/20261213-usage.md#usage_accounting)、[编排校验](../interfaces/20261031-board_mcp.md#orchestration_validation)。
- [资源库：MCP 路由](../domains/20261116-resource_library.md#mcp_router)、[Skill 路由](../domains/20261116-resource_library.md#skill_router)。
- [前端架构：实时预览](../architecture/20261213-macos_session_card.md#live_preview)、[ACP 集成：实时帧](../interfaces/20261031-acp_integration.md#live_frames)、[端到端验证](../operations/20261031-testing.md#e2e)。
- [`LESSONS.md` 的 L-48](../../LESSONS.md#l48)、[L-49](../../LESSONS.md#l49)。
