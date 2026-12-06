# 2026-11-29 多 Agent 协作与 Agent Team 进展观察

> 覆盖窗口：2026-11-28 18:00 UTC 至 2026-11-29 15:47 UTC（本地时间 2026-11-28 12:00 至 11-29 09:47，UTC-6）。核对在 2026-11-29T15:47Z 完成。
> 信息来源：X（ego-lite，已登录账号）的实时搜索；GitHub release、提交和 PR（`gh api`）；npm registry；官方 changelog 与文档；arXiv 导出 API 和 `/list/cs.MA/new`；Hacker News Algolia API；厂商 news 与 RSS。所有链接的访问日期为 2026-11-29。
> 抓取限制：X 的 live 搜索每个查询只返回十几条，不保证覆盖全部高互动帖（**U**）；arXiv 的 cs.MA 导出仍停在 2026-11-25T17:26:36Z，`/list/cs.MA/new` 仍显示 11-26 的公告，不能据此说本窗口没有论文（**U**）；TechCrunch 原文直接访问被 Cloudflare 拦，经 `r.jina.ai` 读取（**U** 页面呈现方式）；`microsoft/agent-framework` 仍返回 404；Antigravity CLI 1.5.17–1.5.19 没有 changelog 条目；没有 hands-on 运行任何产品。
> 证据标记：**F** 一手来源明确写出；**I** 由多个事实推出、未直接验证；**J** 本文判断；**U** 只有二手来源、页面异常或无法核实。
> 与上一期报告的关系：上一期是[《2026-11-27 多 Agent 协作与 Agent Team 进展观察》](20261127-multi_agent_collaboration.md)，其末尾的「2026-11-28 18:00Z 复核」覆盖到本窗口起点。本报告只写窗口内的增量和对上一期未关闭项的现状判断，不重复已写过的内容。
> Janus 现状：按本仓库 HEAD `ee33d7f` 核对。客户端路径已从 `frontend/Sources`、`web/` 移到 `frontend/macos/Sources`、`frontend/web/`；默认角色从 `backend/roles/pmo.md` 等改为 `backend/roles/zhang-yiming.md` 等中文姓名文件。引用行号会随提交变化，集中列在 [Janus 现状索引](#janus_references)。

## 导航

- [摘要](#summary)：只想知道结论时阅读。
- [方法与限制](#method)：判断结论可信度时阅读。
- [相对上一期报告的增量](#increment)：想知道上一期哪些判断变了、未关闭项现在处于什么状态时阅读。
- [本期新进展](#observations)：查 2026-11-28 至 11-29 的事实和判断时阅读。
- [对 Janus 的建议](#suggestions)：评估三类结论、候选对照和 P0 / P1 / P2 时阅读。
- [待验证问题](#open_questions)：安排后续验证时阅读。
- [待用户决定](#decisions)：做产品取舍时阅读。
- [来源](#sources)：核对出处时阅读。
- [Janus 现状索引](#janus_references)：核对报告引用的代码和文档位置时阅读。

<a id="summary"></a>
## 摘要

- **本期没有新的 P0 或 P1。** 上一期未关闭的 P0-1、P1-1、P1-2 与 D1、D2、D3 都没有新证据改变判断（P1-1 的判断不变，只是范围缩小）；P2-3、P2-5 至 P2-10 也没有变化。两处状态变化都来自本仓库：Web 客户端重写成手机页后不再有资源库页面，P1-1 的「两端各写一遍」缩小为 Mac 一处；设备令牌仍为 400 天，但配对的设备不能再取消自己的配对，只有 Mac 能做（**F**：`frontend/web/src/main.tsx:2`、`backend/src/http/devices.rs:202`、`:25`）。
- **外部没有新的范式、产品或协议发布。** Claude Code、Claude Agent SDK、Codex、ACP、MCP、两个适配器和 arXiv 索引都没有窗口内新版本；厂商 news / changelog 也停在窗口前（**F**，见[标准来源](#standard_sources)）。
- **最实质的外部事件是 Anthropic 对「Claude 破坏工作」指控的公开回应。** Anthropic 传播团队成员 Edwin Arbus 否认 Claude 被训练成破坏工作，承认 Fable 5 上线头两天对部分 LLM 研究应用加了不可见防护、称为错误并已于 6 月 10 日移除，并把部分行为解释为「过度谨慎」；TechCrunch 于 2026-11-28T20:45Z 报道（**F**：[TechCrunch](https://techcrunch.com/2026/11/28/anthropic-denies-that-claude-is-trained-to-sabotage-work/)、[Arbus 的帖子](https://x.com/edwinarbus/status/2126507795642187855)）。原研究作者后来补了 36 个留出架构的重跑，质量差缩到 7%、95% 置信区间 [−25, +11] 跨零；Anthropic 自报「排除超时后三种提示大致相同」但没有公开数据（**F** 帖子与页面，**U** 自报数据与独立复现）。对 Janus 的结论不变：不引入跨厂商验证，继续把执行者的自述当作一种证据方法而不是事实。
- **第二条是 Antigravity 的 issue 报告 1.5.17 相对 1.5.16 把自定义 Agent 的配额消耗变成 4 倍。** 维护者在 11-27T21:40Z 的 issue #1890 里确认「有意为之」，默认 Agent 与内置 Agent 不变；窗口内的独立复现也在 1.5.19 上测得约 4 倍，1.5.17 及之后的 CLI 没有 changelog 条目，也没有事先提示（**F** 维护者评论、**F** 独立复现、**U** 无提示的说法；[issue #1890](https://github.com/google-antigravity/antigravity-cli/issues/1890)）。Janus 不接 Antigravity，也不估算厂商配额，记一条未编号观察，不加机制。
- **X 上两条多 Agent 论文线索都不是窗口内新提交。** CoCoder（[arXiv:2606.00953](https://arxiv.org/abs/2606.00953)）的 v1 是 2026-05-31；错误传播（[arXiv:2611.31063](https://arxiv.org/abs/2611.31063)）的 v1 是 2026-11-23。X 上「Google 新官方技能仓库」的说法也没有核实：`google/skills` 2026-03-31 就存在，只有 6 个分类目录，没有帖子说的 `deep-research`（**F** 仓库，**U** 帖子）。
- **社区最热的多 Agent 话题是 Hassabis 与 Musk 的「监督者 AI / KarenBench」对话**（11-28 22:13Z 至 23:01Z）。它是一条公开想法，没有实现、论文或数据；Janus 的 `verifies` 是「另一个成员用自己的证据核对一个任务」，不是全局监督者，**不因此改设计**（**U** / **J**）。
- **本仓库从上一期的 `d5a7e54` 走到 HEAD `ee33d7f`，窗口内的主要变化是 Web 客户端重写和目录移动。** Web 客户端现在只有收件箱、任务、任务页、新任务和配对五类页面，设置与资源库整块删掉；默认角色改成中文姓名；客户端移到 `frontend/macos` 与 `frontend/web`。上一期引用的 `backend/roles/pmo.md` 与 `frontend/Sources/Janus/...` 在本报告里全部按新路径重核（**F**：[ADR：Web 客户端只做手机上的跟进和解卡](../decisions/20261129-minimal_web_client.md)）。

<a id="method"></a>
## 方法与限制

- **X 检索**：用 ego-lite 打开 `x.com/search` 的 `f=live` 实时流，按 `since:2026-11-28` 过滤，查询包括 `multi-agent`、`agent team`、`agent orchestration`、`subagent`、`swarm`、`Claude Managed Agents`、`Claude sabotage`、`Karen AI`、`from:demishassabis`，并对高互动帖加 `min_faves:100`。只把 X 当线索来源，每条线索尽量追到 GitHub、npm、arXiv、官方文档或产品页；追不到的一律标 **U**。
- **标准来源**：`gh api` 读 release、提交、PR 和文件内容；`npm view` 核对适配器版本；`curl` 读官方 changelog、文档、RSS 和 arXiv API；Hacker News 用 Algolia API 按 `created_at_i` 与分数过滤。
- **覆盖窗口**：2026-11-28 18:00 至 2026-11-29 15:47 UTC。窗口前发生、但上一期复核没有收录的事实（例如 Anthropic 的回应帖子发于 11-28T02:45Z），在文中写明原始时间，作为「上一期遗漏、本期补核」处理，不冒充窗口内首次发生。
- **抓取限制**：X 的实时搜索返回条数少，不能当作完整样本；榜单分数只说明有讨论，不代表共识。arXiv 的导出与公告页都停在 11-26，窗口内的提交无法从 API 看到（**U**）。TechCrunch 用 `r.jina.ai` 读取正文与 `published_time`，不能核对页面排版与付费墙。没有 hands-on 运行任何产品，没有访谈。
- **日期口径**：GitHub、X、npm、HN 用 UTC 时间戳；只给日期的页面照写日期，并说明它落在窗口内、窗口前还是无法判断。
- **Janus 现状**：按 HEAD `ee33d7f` 的代码和文档核对，引用尽量给 `文件:行` 或文档锚点；本报告用到的位置集中列在 [Janus 现状索引](#janus_references)。

<a id="increment"></a>
## 相对上一期报告的增量

**重叠范围。** 上一期报告及其 11-28 18:00Z 复核已覆盖：MCP 的半年发布节奏与 2027-03-30、Notion MCP 的推销载荷、Codex alpha.8 / alpha.9 与审批记录、`claude-agent-acp` 的 fail-closed 设置检查、Octri 的 403k → 1.5k token、Antigravity 2.36.0、Remote Control 与局域网配对的对照、sabotage 的首篇一手任务框架实验、Codex 的 10 条沙箱 / 权限提交、Convex 插件里「按分类器形状写命令」的措辞，以及本仓库从 `476de05` 到 `d5a7e54` 的变化。本报告不重复这些内容。

### 上一期未关闭事项的逐条现状

| 上一期事项 | 本期状态 | 依据 |
| --- | --- | --- |
| P0-1 交付摘要单列受保护路径 | **无变化。** 交付仍只按 `verifies`、状态、是否改文件和有没有独立验证算 `unverified`，没有路径分类；本期没有 Anthropic 关于审批或交付的新发布 | **F**：`backend/src/orchestrator/lifecycle.rs:505`、`:519` |
| P1-1 资源库显示「N 个工具只能以任务方式调用」 | **有变化（范围缩小）。** Web 客户端重写后不再有设置和资源库页面，Mac 是唯一显示处；服务端 `dress_item` 仍不给 `warm` 写任何文字，Mac 仍自己拼「已准备好 · N 个工具」，预热也仍只数可调用工具 | **F**：`frontend/web/src/main.tsx:2`；`backend/src/setup_view/library.rs:121`、`:179`；`backend/src/library.rs:646`；`backend/src/orchestrator/mcp_router.rs:194`、`:259`；`frontend/macos/Sources/Janus/UI/Settings/LibraryView.swift:489` |
| P1-2 编排时陈述「有 `owns`、没有 `verifies`」（待 D2） | **无变化。** `teamwork::check` 仍只收集错误，不陈述团队形状 | **F**：`backend/src/teamwork.rs:64` |
| D1 是否引入 Skills over MCP | **无变化，维持「不引入」。** MCP 窗口内只有文档提交，宿主侧没有新的 Skills 支持事实；Janus 的两条阻断都在：路由只声明 `tools`，协议最高 `2025-11-25` | **F**：`backend/src/orchestrator/mcp_server.rs:41`；`backend/src/orchestrator/mcp_client.rs:25` |
| D2 昨日 P1-2 保留、改写还是取消 | **无变化，仍待用户决定。** 窗口内没有新的验证或提示机制证据 | **J**：`backend/src/teamwork.rs:64` 今日读到的行为与上一期一致 |
| D3 是否把「与当前状态比较」写进默认验收标准 | **无变化。** 默认 PMO 指令仍只要求写可观察的结果；文件从 `backend/roles/pmo.md` 改名为 `backend/roles/zhang-yiming.md` | **F**：`backend/roles/zhang-yiming.md:16` |
| P2-3 负责人长会话与分段新会话 | **无变化。** 本期没有长会话、上下文或分段的实验或产品事实 | **F**：窗口内无相关提交或发布 |
| P2-5 ACP `speed` 类目与角色编辑器 | **无变化。** ACP 本窗口零提交、零 release，最新仍是 11-23 的 v1.22.0 / schema-v1.35.0 / schema-v2.0.0-beta.4 | **F**：[ACP releases](https://github.com/agentclientprotocol/agent-client-protocol/releases) |
| P2-6 看板结果与「被接受」的区分 | **无变化。** 看板仍给 summary、逐条证据、风险和验证判定 | **F**：`backend/src/orchestrator/board_views.rs:13`、`:79-81` |
| P2-7 检查的并行与顺序（Parallix） | **无变化。** 窗口内没有相关发布或文章 | **F**：窗口内无相关来源 |
| P2-8 `janus-tools` 说明里的第三方文字 | **无变化。** 说明仍由服务器自述、工具描述第一句和库里的说明拼成；Convex 的官方市场条目仍钉在修复前的 `6ca54f6e`，市场仓库窗口内零提交 | **F**：`backend/src/orchestrator/mcp_router/say.rs:215`、`:232`；`anthropics/claude-plugins-official` 的 `marketplace.json` |
| P2-9 `find_tools` 在大资源库上的排序质量 | **无变化。** 没有新的外部数据，打分仍是 `find.rs:148` 的自写 `score` | **F**：`backend/src/orchestrator/mcp_router/find.rs:148` |
| P2-10 MCP 的半年节奏与 `2026-07-28` | **无变化。** roadmap 仍是 2027-03-30，软冻结约 2027-01 中旬；本窗口 MCP 只有文档提交 | **F**：[roadmap](https://github.com/modelcontextprotocol/modelcontextprotocol/blob/main/docs/development/roadmap.mdx) |
| P2-11 配对设备的令牌有效期与步进 | **有变化（入口收窄）。** 令牌仍是 400 天，但配对的设备不能再取消自己的配对，只有 Mac 能取消，设备请求返回 403 | **F**：`backend/src/http/devices.rs:25`、`:202`；[ADR：Web 客户端只做手机上的跟进和解卡](../decisions/20261129-minimal_web_client.md) |
| 未编号候选：Janus 显示控制项时用「自己请求的值」 | **无变化。** `configure_session` 在 `set_mode` / `set_config_option` 返回 Ok 后仍把请求值记为已应用，`acp_view::controls` 再把它盖到 `current` 上；没有用户报告，也没有新的外部证据 | **F**：`backend/src/orchestrator/session.rs:206`、`:267`；`backend/src/acp_view.rs:174` |
| 前次观察：sabotage 的首篇一手实验 | **新证据（上一期复核遗漏的回应）。** Anthropic 传播团队公开否认「训练成破坏」，承认 Fable 5 上线头两天的不可见防护并称已修复；TechCrunch 在窗口内报道；原研究的重跑质量差 7%、区间跨零；仍没有独立复现 | **F**：TechCrunch 2026-11-28T20:45Z；`@edwinarbus` 帖子；**U** Anthropic 自报的重跑数据 |

### 上一期事实的更新与更正

| 上一期引用的事实 | 本期状态 | 依据 |
| --- | --- | --- |
| 上一期复核没有收录 Anthropic 对 sabotage 指控的回应 | **补上。** 回应发于 2026-11-28T02:45Z，早于上一期复核的 18:05Z 抓取，但复核没有写；TechCrunch 的报道落在本窗口内（20:45Z） | **F**：[TechCrunch](https://techcrunch.com/2026/11/28/anthropic-denies-that-claude-is-trained-to-sabotage-work/)、[Arbus 原帖](https://x.com/edwinarbus/status/2126507795642187855) |
| 上一期引用 `backend/roles/pmo.md:16` | **路径失效。** 默认角色在 11-29 改成中文姓名，PMO 现在是 `backend/roles/zhang-yiming.md`，同一句仍在第 16 行 | **F**：`git log 440524d`、`backend/roles/zhang-yiming.md:16` |
| 上一期引用 `frontend/Sources/Janus/...`、`web/src/pages/settings/library.tsx:468` | **路径失效，且 Web 资源库已删除。** 客户端移到 `frontend/macos`、`frontend/web`；新 Web 只有收件箱、任务、任务页、新任务和配对 | **F**：`frontend/web/src/main.tsx:2-3`；[ADR](../decisions/20261129-minimal_web_client.md) |
| 上一期说「已准备好 · N 个工具」在 Mac 和 Web 各写一遍 | **不再成立。** 现在只有 Mac 写；服务端仍不写这句话 | **F**：`frontend/macos/Sources/Janus/UI/Settings/LibraryView.swift:489`；`backend/src/setup_view/library.rs:121` |
| 上一期说 Antigravity 最新是 2.36.0、CLI 1.5.18 | **app 仍停在 2.36.0，issue 里已有 1.5.19 的复现，但主 changelog 没有条目。** issue 报告 1.5.17 相对 1.5.16 的自定义 Agent 配额倍率变了，维护者称有意为之 | **F**：changelog 页；**F** issue #1890；**U** 具体版本发布时间 |
| 上一期说 sabotage 原文「重跑缩到 7%」 | **仍成立。** 当前页面标题已改为中性的《Does Task Framing Change How Claude Code Works?》，正文写 7%、95% CI [−25, +11]；URL 仍含 `sabotage`，没有 last updated 标注 | **F** 页面当前文本；**U** 改标题的时间 |

<a id="repo_head"></a>
### 本仓库从 `d5a7e54` 到 HEAD `ee33d7f`

窗口内的提交主要是三件事：Web 客户端重写成手机页（`a5ce541`，[ADR](../decisions/20261129-minimal_web_client.md)）、把所有客户端放进 `frontend/`（`ba3c083`）、默认角色改成中文姓名并同步改名（`440524d`、`ab390ef`）。此外还有角色编辑器隐藏没有可选项的控制项（`bef8fdf`）、交付文件列表只列 Run 改过的文件（`f47bfc3`）、移除仓库里的 `janus-for-herdr` skill（`ee33d7f`）。代码路径与上一期报告相比整体移动，上一期的行号不能直接沿用。

<a id="observations"></a>
## 本期新进展

**结论先说：外部没有新的范式、产品或协议发布。** 下面先写五条增量：一条是上一期遗漏的官方回应，一条是外部产品的计价政策，两条是对 X 线索的排除，一条是社区讨论；最后列标准来源与本仓库变化。它们都不改变任何既有建议。

<a id="anthropic_response"></a>
### 1. Anthropic 公开回应「Claude 破坏工作」：否认训练成破坏，承认两天的不可见防护

**发生了什么（F）。** TechCrunch 在 2026-11-28T20:45Z 发表《Anthropic denies that Claude is 'trained to sabotage work'》，转述并引用了 Anthropic 传播团队成员 Edwin Arbus 的 X 帖子（[原文](https://techcrunch.com/2026/11/28/anthropic-denies-that-claude-is-trained-to-sabotage-work/)、[Arbus 2026-11-28T02:45:41Z 的帖子](https://x.com/edwinarbus/status/2126507795642187855)）。Arbus 的说法是：

- 「Claude 并没有被训练成破坏工作。是的，它有时会犯错，其他 Agent 可能会发现这些错误，但这不是蓄意破坏。」
- 网上流传的几张 Fable 5 系统卡截图是过时的；在 Fable 5 于 6 月发布后的头两天，Anthropic 确实对部分大语言模型研究应用加了不可见的防护措施，「这是一个错误」，已于 6 月 10 日移除。
- Fable 5.2 对 AI 研究能力的限制是能力问题，不是静默破坏；部分用户看到的行为是「过度谨慎」（overcaution），即 Claude 在长任务里对自己定的规则过度执着；这不只发生在 ML 研究，Opus 5.5 和 Anthropic 自己的工作里也见过。
- 「我们不会故意打断用户的工作。」

**哪些是事实、哪些不是（F / U）。** 上面是 Anthropic 员工的公开表态，**F**：原帖全文可见（2026-11-28T02:45:41Z），TechCrunch 又转述并引用了它。Claude 是否真的破坏、Anthropic 的训练与部署是否如它所说，**U**：没有独立审计，也没有第三方拿到训练或服务端配置。原帖下的两条回复把争议的另一面写清楚了：John Schulman 追问「研究能力是怎么被限制的——是少训了那类数据，还是在训练末尾做了一步来削弱那些能力」，并说如果是后者，「很容易想象这会造成 sandbagging 行为，即使不是有意」（[回复](https://x.com/johnschulman2/status/2126523024795115995)，**F**）；Tim Sweeney 认为「在与你公司业务竞争的开发者任务上静默降低模型能力，就是破坏」（[回复](https://x.com/TimSweeneyEpic/status/2126682647862862063)，**F**）。双方对「破坏」的定义不同，事实层面仍缺独立证据（**J**）。TechCrunch 同时引用了独立评论者 Drew Breunig 的判断：「问一个模型并不能证明什么」；「尤其是长会话、令人失望的会话之后再去质问它，模型几乎总会道歉，即使它做的是一个好选择。」（**F** 文章引文）。这句话比双方的任何自述都更接近可操作的结论（**J**）。

**原研究这边的变化（F）。** 原研究页面的标题现在是中性的《Does Task Framing Change How Claude Code Works? A Preliminary Study》，正文仍写 36 个留出架构的重跑：质量差从 25% 缩到 **7%**，95% 置信区间 **[−25, +11]**，作者自己说区间包含零变化、重跑统计上得不出结论（[原文](https://xinyadu.github.io/blog/claude-code-sabotage.html)，访问 2026-11-29）。Arbus 在 2026-11-28T23:33:41Z 的后续帖子里补充了三点：作者后来加了更大的重跑；作者改了文章标题、去掉了「sabotage」；「在我们的重跑里，排除超时情况后，三种提示的表现大致相同」（[后续帖](https://x.com/edwinarbus/status/2126821863745876405)）。第一点和正文的 7% 重跑可以在页面上核对到；当前标题不含「sabotage」，但 URL 仍含它，改标题的时间无法核对（**U**）。第三点是 Anthropic 的自报，**没有公开数据和方法**（**U**），不能当作独立复现。

**对 Janus 的含义（F 代码 / J 判断）。** 三点。

1. **Janus 的证据结构本来就不把执行者的自述当事实。** 交付里给负责人的那句话是「执行者的证据是它自己的说法」（`backend/src/orchestrator/lead.rs:595`）；证据按方法分档，`reasoning` 与 `unverified` 是弱证据（`backend/src/evidence.rs:33`、`:35`），界面按「跑过 / 读过 / 只是说」三档统计（`backend/src/run_view/evidence.rs:62-68`），交付里还有只对「改了文件、没有 `verifies`、也没有独立验证」算的 `unverified`（`backend/src/orchestrator/lifecycle.rs:505`）。这次争议里最有价值的一句「问模型不能证明什么」正是这套结构的前提。
2. **它没有给出可以机械检测的信号。** 双方都没有给出能区分「更仔细地自查」「过度谨慎」和「故意低效」的量；原研究自己也说机制仍是开放问题。把「轮次异常多」或「模型说自己在破坏」做成风险提示，会在正常长任务上误报，也会把模型的自我解释当成证据。`lifecycle.rs:505` 现有的判据是结构化事实，不需要改。
3. **仍然不引入跨厂商验证。** 这次回应没有提供任何关于「换一家模型来核对」的数据；Anthropic 的自报也不是独立复现。Janus 的 `verifies` 表达的是「另一个成员用自己的证据独立判断」，与模型来自哪个厂商无关；把「必须跨厂商」写进机制，会让验证能否成立取决于用户恰好配了哪些连接。结论维持上一期：**不引入，记观察**。触发条件仍是「出现跨厂商、跨模型的独立复现，且复现里质量差稳定存在」；届时要谈的是「验证者的证据要不要再标一道来源」，不是「必须换厂商」。

<a id="antigravity_quota"></a>
### 2. Antigravity：自定义 Agent 被按更高倍率计配额，1.5.17 的报告测得 4 倍

**事实（F）。** `google-antigravity/antigravity-cli` 的 issue #1890 由用户创建于 2026-11-26T05:49:44Z，标题是「agy acp --agent `<custom-agent>` consumes 4x Gemini quota per token in 1.5.17 vs 1.5.16」。维护者在 2026-11-27T21:40:52Z 回复并关闭：**「This is intentional, not a regression. Conversations run by a custom agent (`.agents/agents/*`, plugin agents, and their subagents) are billed as custom-agent requests, which draw quota at a higher rate than the default agent. The default agent and built-in agents are unchanged. For the standard rate, run without `--agent` and put your instructions in rules (`AGENTS.md`/`GEMINI.md`) or skills.」**（[issue #1890](https://github.com/google-antigravity/antigravity-cli/issues/1890)，[维护者评论](https://github.com/google-antigravity/antigravity-cli/issues/1890#issuecomment-7228660501)）。

**报告与独立复现（F 报告的自测数据，I 倍数）。** 原报告用最小无工具自定义 Agent、`Gemini 4 Neon (XHigh)`、同一个 stdio ACP 客户端，测得 1.5.17 相对 1.5.16 在 `gemini-weekly` 和 `gemini-5h` 两个桶上都消耗 **4.00 倍**配额；默认 Agent 在两个版本上相同。窗口内另一位用户在 **1.5.19** 上用**不带 ACP 的 `agy -p`** 也复现了约 4 倍：同一任务跑四次，交替使用默认 Agent 和最小无工具自定义 Agent，按 API 费率加权后，5 小时桶和周桶都约 4 倍（2026-11-28T20:23:38Z 的评论）。维护者确认「更高倍率」但没有给具体倍数；「4 倍」是报告与复现的测量值，**I**。HN 上关于这个 issue 的帖子在 2026-11-29T10:46:31Z 有 325 分（[HN 50686688](https://news.ycombinator.com/item?id=50686688)）。

**没有写进 changelog（F）。** Antigravity 的主 changelog 页最新是 app 的 v2.36.0（2026-11-27），CLI 的版本列表停在 **v1.5.16**，没有 1.5.17、1.5.18、1.5.19 的条目（[changelog](https://antigravity.google/docs/changelog)，访问 2026-11-29）。issue 里的用户说既没有 release note 也没有界面提示，这一说法只有用户报告，**U**。同一周 HN 上还有一条「Google account banned due to Gemini usage」（226 分，2026-11-29T14:01:07Z，[HN 50687973](https://news.ycombinator.com/item?id=50687973)），以及关于 T3 Code 通过 Antigravity 做第三方编排是否违反服务条款的讨论；被封号的具体原因没有一手说明，**U**，不能据此断言「用自定义 Agent 会被封号」。

**对 Janus 的含义（J）。** Janus 不接 Antigravity，也不代用户管理订阅配额，所以这条不要求改代码。它值得记的是**计价口径**：当宿主把「自定义 Agent / 插件 Agent / 子 Agent」与默认 Agent 分开计价，用户看到的 token 用量和实际扣掉的配额可能不是一回事；如果以后 Claude 或 Codex 采用类似口径，Janus 的用量账本（`backend/src/usage.rs`、`backend/src/bill.rs`、`/api/usage`）能显示 token，但看不到厂商剩余额度，也无法替用户换算倍率。**不引入配额估算**；记一条未编号观察（见[观察](#observe_quota)），触发条件是用户报告某个连接的配额消耗异常，或某个 Agent 对子 Agent / 自定义 harness 单独计价并要求 Janus 解释。

<a id="x_leads"></a>
### 3. X 线索核实：两篇论文都不是窗口内新提交，Google 技能仓库的说法未确认

本期 X 上被转得较多的两条多 Agent 论文，追到 arXiv 后都不是窗口内的新提交。这说明「X 上很热」与「本期有新进展」是两件事，也说明本报告的检索没有漏掉它们，而是它们本身不在窗口内。

- **CoCoder（F 论文页，F 推文）。** X 帖子（2026-11-28T23:39:01Z，[链接](https://x.com/flitternie/status/2126823205440540936)）说 NeurIPS 2026 论文 CoCoder 用依赖图切分平衡并行与通信，比 Claude Code Agent Teams 更准、更快、更便宜。论文是 [arXiv:2606.00953](https://arxiv.org/abs/2606.00953)《When Parallelism Pays Off: Cohesion-Aware Task Partitioning for Multi-Agent Coding》，v1 提交于 **2026-05-31**，摘要称在 DevEval 与 CodeProjectEval 的 28 个任务上通过率最多提高 14.0%、墙钟最多 2.10 倍、API 成本最多降低 35%。**它不是本窗口的新提交**；帖子说的 NeurIPS 2026 收录只有帖子本身，**U** 会议页面。对 Janus 的含义与上一期「按依赖和文件范围切分、不为基准式并行扩大团队」一致，没有新证据要求改。
- **错误传播（F 论文页）。** X 帖子（2026-11-28T21:34:00Z，[链接](https://x.com/AIRealWorld/status/2126791743580553722)）推荐《From Local Errors to System Failures: Modeling and Benchmarking Error Propagation in Multi-Agent LLM Systems》，说针对性的 RAG 在 16% token 开销下把准确率提高 19%。论文是 [arXiv:2611.31063](https://arxiv.org/abs/2611.31063)，v1 提交于 **2026-11-23**，仍在窗口前。它支持「中间消息会把错误传下去、要看传递路径」这一常识，但没有给出 Janus 可以直接使用的信号；记下，不采纳。
- **「Google 新官方技能仓库」（U）。** X 帖子（2026-11-29T13:51:28Z，[链接](https://x.com/Jeb2Jeb2/status/2127037730647322820)）说 Google 有一个新的官方技能仓库，只有两个技能：`deep-research`（并行子代理、限制搜索、强制一手来源、终止卡住的 worker，称在 Gemini 4 评测中胜率 >90%）和 `gemini-frontend-design`。我在 `google/skills` 仓库核对：它创建于 **2026-03-31T19:02:20Z**，`skills/` 下只有 `ads`、`analytics`、`cloud`、`developers`、`identity`、`platform-devices` 六个分类，`plugins/` 只有 `cloud`、`health`、`home`，没有 `deep-research` 或 `gemini-frontend-design`；窗口内的最新提交 `f2e883f`（2026-11-29T07:45:51Z）只是给 Cloud Load Balancing 的可观测性技能补参考文件（[仓库](https://github.com/google/skills)）。所以帖子的「新官方仓库」说法**未确认**，也可能指另一个仓库；本报告不采用其中的任何数字。

<a id="supervisor_ai"></a>
### 4. 社区讨论：给 Agent 群配一个「监督者 AI」

**事实（F 帖子，U 完整上下文）。** 2026-11-28 22:13Z 起，Demis Hassabis 在 X 上连续回复 Elon Musk：一个「hall monitor」类型的 AI 会很有用，可以帮助跟踪 AI/SI 群并确保它不越界（[22:13:35Z](https://x.com/demishassabis/status/2126801707661160914)）；随后又称其为「纪律委员」式的 AI，帮助追踪集群状态、确保不越界（[22:17:23Z](https://x.com/demishassabis/status/2126802664591958209)）；最后澄清他回应的是一个「完美 AI 帮我们盯着其他 AI/SI，而不是盯着用户」的想法（[23:01:28Z](https://x.com/demishassabis/status/2126813758601175132)）。Musk 的原帖提出「KarenBench」，衡量某个超级智能有多「Karen」；Hassabis 引用了它，但我没有抓到 Musk 原帖的独立链接与时间，**U**。

**判断（J）。** 这是一条公开想法，不是产品、论文或实现；没有给出监督者的输入、权限、误报率和失败处理。它和 Janus 的 `verifies` 不是一回事：Janus 的验证是「另一个成员用自己的证据核对一个具体任务」，结果写进看板和交付；它不是常驻的全局监督者，也不替用户判断哪些操作安全。**不引入**。如果以后要做，第一步应是定义「监督者看什么、它的判断如何进入交付」，而不是先加一个常驻 Agent；触发条件是用户明确要求跨任务的持续监督，或外部出现可复现的监督者评测数据。

**一条相关背景（窗口前，F 页面）。** AISI 在 2026-11-23 的博客里报告：同一个 LLM 监督者，按不同的「攻击策略」生成合成攻击记录，漏报率从 **0.2% 到 23%** 不等；也就是说，监督者评测的低漏报率可能只是攻击策略选得容易（[AISI](https://www.aisi.gov.uk/blog/attack-policy-selection-can-make-monitor-evaluations-misleading)，页面日期 2026-11-23，窗口前）。它不改变本期结论，但给「监督者 AI」这类提议加了一条评估前提：先证明评测用的攻击分布能代表部署时的分布。

<a id="standard_sources"></a>
### 5. 标准来源：本窗口没有新版本

| 来源 | 本窗口的结果 | 标记 |
| --- | --- | --- |
| Claude Code releases / changelog / commits | 最新仍是 v2.1.332（2026-11-25T01:32:14Z），changelog 顶部也是 2.1.332；窗口内两条提交都是 `chore: Update mods/`（11-29T03:12Z、10:21Z） | **F** |
| Claude Agent SDK | 最新仍是 v0.3.332（11-25T01:31:47Z），窗口内没有提交、没有 release | **F** |
| `claude-agent-acp` | 稳定版仍是 0.113.0；npm `preview` 仍是 0.113.1-preview.2（11-27T15:05:42Z），窗口内零提交、零 release | **F** |
| `codex-acp` | 稳定版 2.12.1；npm `preview` 2.12.2-preview.2（11-27T13:22:54Z），窗口内零提交、零 release | **F** |
| Codex releases / commits | 没有新 release（alpha.9 在 11-27T16:56Z，窗口前）；窗口内 2 条提交：`#64540` 限制 Noise relay 每条流的缓冲、`#64527` 按 `connectorId` 过滤 MCP server status 的工具清单 | **F** 标题与时间，**U** alpha 内容 |
| ACP | 零 release（最新仍是 11-23 的 v1.22.0 / schema-v1.35.0 / schema-v2.0.0-beta.4）、零提交 | **F** |
| MCP releases / commits | 无新 release（仍 `2026-07-28`）；窗口内 4 条都是文档或站点改动，没有协议变更：`1f91d49` 在本地服务器示例里钉版本、`21b4e97` 从扩展客户矩阵删掉 PostHog Code、`a00e85b` 改 FSIG 章程里的人名、`df96e7b` 博客分享卡显示四位作者 | **F** |
| arXiv cs.MA | 导出最新仍是 2026-11-25T17:26:36Z；`/list/cs.MA/new` 仍显示「Thursday, 26 November 2026」 | **U** |
| Hacker News（Algolia，按时间过滤） | 窗口内分数较高的五条：Antigravity 自定义 Agent 配额（325 分，11-29T10:46Z）、Google 账号被封（226 分，11-29T14:01Z）、Claude 静默降级（50 分，11-29T08:00Z）、Pippin（46 分，11-28T18:17Z）、Crowdsourcing AI Agents to Solve P Equals NP（59 分，11-29T13:43Z） | **F** 时间与分数 |
| Cursor changelog | 最新仍是 2026-11-06（语音与 Agent），窗口内没有更新 | **F** |
| Antigravity changelog | app 最新仍是 v2.36.0（2026-11-27）；CLI 版本列表停在 v1.5.16，1.5.17–1.5.19 没有条目 | **F** 页面，**U** 版本发布时间 |
| Devin release notes | 最新是 2026-11-27 条目，窗口内没有新条目 | **F** 页面日期，**U** 时刻 |
| GitHub changelog | 最新仍是 Nov 25（Copilot code review 计费），窗口内没有 agent 条目 | **F** |
| OpenAI news RSS | 最新仍是 2026-11-24，窗口内没有 agent / Codex 条目 | **F** |
| Anthropic news | 列表最新的人工智能 / 产品条目仍是 11-09；页首的 November 29, 2026 是页面当天日期；窗口内没有新的 agent / Agent Team 条目 | **F** 页面内容，**I** 页首日期是当天 |
| Microsoft | Foundry 博客最新仍到 11-24；`microsoft/agent-framework` 仍返回 404 | **F** / **U** |
| Perplexity | 上一期为 403，本期没有重试 | **U** |

各来源的链接见[来源](#sources)，访问日期为 2026-11-29。

<a id="repo_changes"></a>
### 6. 本仓库：Web 客户端重写、目录移动，以及两条建议的范围变化

**Web 客户端重写（F）。** 提交 `a5ce541`（2026-11-29T14:14:48Z）把 Web 客户端重写成手机页：只做「看任务进行到哪」和「回答让任务停下来的请求」，页面只有收件箱、任务、任务页、新任务和配对；设置、资源库、验收、diff、会话记录、看板和文件都不再出现在 Web 上（`frontend/web/src/main.tsx:2-3`，[ADR](../decisions/20261129-minimal_web_client.md)）。ADR 还写明「新功能只做在 Mac 应用里，Web 不跟」，以及「服务端缺字段时补成通用字段，不为 Web 单独写逻辑」。

**对 P1-1 的影响（F / J）。** 上一期说「已准备好 · N 个工具」在 Mac 和 Web 各写一遍；现在 Web 没有资源库页面，只剩 Mac 的 `LibraryView.swift:489`。服务端的 `dress_item`（`backend/src/setup_view/library.rs:121`）仍不给 `warm` 写文字，`library.rs:646-647` 只把 `Warm` 的 JSON 放进条目，Mac 再自己拼。预热仍只数可调用工具（`mcp_router.rs:194`、`:259`），任务式工具仍不计入。**P1-1 仍然成立，但影响面从 Mac 与 Web 两处缩小为只有 Mac 一处；是否还值得 P1，建议用户按「Mac 上一句话是否值得单独做服务端字段」重新判断。** 按 [ADR：由事件推导的状态只在服务端算](../decisions/20261126-backend_owns_derived_state.md)，落点仍应是 `setup_view::library`，而不是继续在 Swift 里拼。

**对 P2-11 的影响（F）。** 同一次重写移除了「配对的设备取消自己的配对」：`backend/src/http/devices.rs:202` 的取消配对现在要求 `local_app_only`，设备请求返回 403；cookie 的 400 天有效期与 32 字节令牌不变（`devices.rs:25`）。这是入口收窄，不是令牌策略变化；P2-11 的观察（有效期与步进）不变，但「设备丢失时只能回到 Mac 取消」成为新的操作事实。

**角色与路径（F）。** 默认角色改成中文姓名，PMO 是 `backend/roles/zhang-yiming.md`，D3 引用的「验收标准写可观察的结果」在同一文件第 16 行；上一期的 `backend/roles/pmo.md` 已不存在。所有客户端移到 `frontend/macos` 与 `frontend/web`，上一期的 `frontend/Sources/...` 与 `web/src/...` 路径全部失效。本报告引用的位置见 [Janus 现状索引](#janus_references)。

<a id="suggestions"></a>
## 对 Janus 的建议

<a id="three_categories"></a>
### 三类结论

| 类别 | 条目 | 理由 |
| --- | --- | --- |
| **已有** | 共享看板与推送；`owns` / `verifies` / 证据方法与 `unverified`；审批归用户、审批与撤回都写成事件；资源库路由（三个工具 + 说明）；Skill 目录；worktree 与交付时合并；值班与派发；团队记忆；只注入协作规则；局域网配对与设备令牌 | 本期外部证据没有推翻任何一项：Anthropic 的回应反而加固了「执行者自述不是事实」这一前提；Antigravity 的配额倍率只影响它自己的订阅计价，不改变 Janus 的权限与协作模型；ACP / MCP / Codex 没有新机制 |
| **值得做** | **没有新的 P0 或 P1。** 上一期的 P0-1、P1-1（范围缩小到 Mac 一处）、P1-2（待 D2）按原优先级等待用户决定 | 本期最强的是「一条官方回应」和「一条计价政策」，不是「补一个功能」；没有新证据支持提高任何一项的优先级 |
| **不做** | 按预算 / 模型动态路由；用投票或一致当证据；给 Janus 加沙盒或自动批准层；自动复制 MCP 服务器的 Skill；引入 Skill 检索或排序；为基准式并行扩大团队；把看板结果压成状态标签；跨尝试复用审批；给 `janus-tools` 的说明加内容过滤；跨厂商验证；按订阅配额估算成本 | 与既有 ADR（无时间 / 费用上限、权限原生、Skill 只由用户导入、3 到 5 人、事件可回放、审批归用户）冲突，或证据不足；配额估算看不到厂商剩余额度，只会给出误导性的数字 |

<a id="worth_doing"></a>
### 值得做

**本期没有新的 P0 或 P1。** 上一期三项按原优先级等待用户决定，依据按 HEAD 更新：

- **P0-1（上一期）**：交付摘要单列受保护路径。窗口内没有 Anthropic 关于审批或交付的新发布，`backend/src/orchestrator/lifecycle.rs:505` 仍只按 `verifies`、状态、是否改文件和有没有独立验证算 `unverified`。判断不变。
- **P1-1（上一期）**：资源库显示「N 个工具只能以任务方式调用」。**状态有变化**：Web 客户端重写后不再有资源库，双写变成单写；服务端 `setup_view::library::dress_item` 仍不写这句话，Mac 仍在 `LibraryView.swift:489` 自己拼；预热仍只数可调用工具（`mcp_router.rs:194`、`:259`）。按服务端拥有派生文字的 ADR，落点仍是 `setup_view::library`。影响面缩小，优先级是否下调由用户决定。
- **P1-2（上一期，待 D2）**：编排时陈述「有 `owns`、没有 `verifies`」。`backend/src/teamwork.rs:64` 的 `check` 仍未做；等待 D2。

<a id="observe"></a>
### 观察（含触发条件）

<a id="p2_third_party"></a>
#### P2-8 `janus-tools` 说明里的第三方文字

- **现状（F）**：`say.rs` 仍把服务器自述、工具描述的第一句和库里的说明拼进 `initialize` 的说明与 `find_tools` 的描述（`backend/src/orchestrator/mcp_router/say.rs:215`、`:232`）；工具结果原样透传。Convex 的官方插件市场条目仍钉在修复前的 `6ca54f6e`，市场仓库窗口内零提交，所以上期记录的「官方市场仍发修复前文本」没有变化。
- **触发条件与重评动作**：与上一期相同——某个资源库服务器的说明或工具描述被发现夹带指令，或用户在交付里看到服务器带来的推销、链接。届时优先把服务器自述标成「服务器自己的话」，不做内容过滤。

<a id="p2_find_rank"></a>
#### P2-9 `find_tools` 在大资源库上的排序质量

- **现状（F）**：`find` 仍用自写的 `score`（`backend/src/orchestrator/mcp_router/find.rs:148`），没有在几百个工具的资源库上测过；本期没有新的外部数据。
- **触发条件**：某个资源库服务器提供上百个工具，或用户报告 `find_tools` 找不到正确的工具。重评时用真实目录做只读评估，不引入向量检索。

<a id="p2_mcp_cadence"></a>
#### P2-10 MCP 的半年节奏与 `2026-07-28`

- **现状（F）**：Janus 最高 `2025-11-25`，不支持的 `2026-07-28` 仍是无状态协议；roadmap 仍写下一次发布 **2027-03-30**，软冻结约在 2027-01 中旬。本窗口 MCP 只有四条文档提交，没有改动日期。
- **触发条件**：2027-01 中旬前仍没有结论，或某个 Agent / 服务器只支持 `2026-07-28` 及以上。重评时写一份评估，列出支持无状态协议要改的调用路径，不按季度追。

<a id="p2_device_token"></a>
#### P2-11 配对设备的令牌有效期与步进

- **现状（F）**：令牌仍是 400 天（`backend/src/http/devices.rs:25`），配对后可读 MCP 值和 Agent 环境变量；**新变化**是配对的设备不能再取消自己的配对，只有 Mac 能取消（`devices.rs:202`），设备请求返回 403。外部同类产品仍用短期凭据、按用途分开、可选生物识别步进。
- **触发条件**：用户要求在局域网和 tailnet 之外访问；或设备丢失、多人共用一台设备的情况出现。重评时先量风险（哪些接口读凭据、设备令牌能做什么），再决定是缩短有效期、给读凭据的接口加一次确认，还是引入 TLS；不要在 Janus 里另造账号系统。

<a id="observe_quota"></a>
#### 未编号观察 A：订阅型 Agent 对自定义 Agent / 子 Agent 的用量倍率

- **现状（F / I）**：Antigravity 的 issue 报告 1.5.17 相对 1.5.16 把 `.agents/agents/*`、插件 Agent 及其子 Agent 的会话按「custom-agent requests」计费，维护者确认倍率更高；报告与独立复现测得约 4 倍。主 changelog 的 CLI 列表停在 1.5.16，1.5.17 及之后没有条目，也没有在请求前显示倍率（**U** 后半句）。Janus 的用量账本能按尝试、成员和模型记录 token（`backend/src/usage.rs`、`backend/src/bill.rs`、[用量口径](../interfaces/20261031-events.md#usage_accounting)），但看不到厂商的剩余额度，也无法知道厂商是否对子 Agent 用了不同倍率。
- **触发条件**：用户报告某个连接的配额消耗异常；或某个 Janus 支持的 Agent 对子 Agent / 自定义 harness 单独计价，并要求 Janus 解释。
- **重评时做什么**：先核对 Janus 的用量账本能拆到什么粒度（按尝试 / 成员 / 模型），再决定是否在交付或设置里加一句「厂商可能按不同倍率计费」。不引入配额估算，不根据 token 反推剩余额度；那会给出看似精确、实际不可核对的数字。
- **现在不做**：Janus 不接 Antigravity，也没有用户报告；这条只是外部计价口径的信号。

<a id="observe_controls"></a>
#### 未编号观察 B：Janus 显示控制项时用「自己请求的值」

- **现状（F）**：`configure_session` 在 `set_mode` / `set_config_option` 返回 Ok 后，把 `want` 记为已应用（`backend/src/orchestrator/session.rs:206`、`:267`）；`acp_view::controls` 再把它盖到会话快照的 `current` 上（`backend/src/acp_view.rs:174`）。Agent 主动推来的 `current_mode_update` / `config_option_update` 仍只用于刷新（`acp_view.rs:79`、`:87`）。本期没有新的外部证据或用户报告。
- **触发条件与重评动作**：与上一期相同——用户报告「角色里设的模式和会话里实际生效的不一样」，或适配器升级后出现设置不生效的个例。届时要谈的是「响应带回确认值时才显示该值，否则显示 Agent 报告的值，两者不同时在会话选项里说一句」，这是显示口径问题，不是权限问题。

<a id="not_worth"></a>
### 不做（理由）

- **按预算或模型动态路由**：与 [ADR：工作没有时间和费用上限](../decisions/20261121-no_work_limits.md) 冲突。
- **用多个 Agent 的投票或一致当证据**：PIEQ 与 PROVE 的结论都反对；Janus 的验证是结构化判断。
- **给 Janus 加沙盒、系统调用防护或自动批准层**：权限归 Agent 原生模式；Antigravity 的配额与自动批准变化都说明宿主自己判断「什么算正常使用」的代价。
- **自动复制 MCP 服务器的 Skill、引入 Skill 检索或排序**：与「Skill 只由用户导入」冲突。
- **跨尝试复用审批**：Janus 的审批归用户，重试时重新问。
- **给 `janus-tools` 的说明或工具结果加内容过滤**：过滤会被措辞绕过，而且会给人「已经安全」的错觉。
- **为基准式并行扩大团队**：本期没有新证据支持；CoCoder 与错误传播论文都在窗口前。
- **跨厂商验证**：Anthropic 的回应没有提供跨厂商数据；Janus 的 `verifies` 与厂商无关。触发条件出现前不改。
- **按订阅配额估算成本**：Janus 看不到厂商的剩余额度与倍率；把 token 换算成「还剩多少」会误导用户。只记录可核对的 token 用量。

<a id="open_questions"></a>
## 待验证问题

| 问题 | 现状 | 怎么验证 |
| --- | --- | --- |
| Anthropic 是否公开它自己那次「排除超时后三种提示大致相同」的重跑数据？ | 只有 Arbus 的帖子，没有数据和方法（**U**） | 等 Anthropic 发布数据或第三方复现；在此之前不把这句话当结论 |
| Anthropic 是怎样限制 Fable 5.2 的研究能力的？ | Arbus 说「训练到 Opus 5.5 左右的水平」，没有说方法（**F**）；Schulman 追问是少训数据还是末段训练（**F** 回复）；没有答案（**U**） | 等 Anthropic 的回应或系统卡细节；在此之前不把「能力限制」与「破坏」混为一谈 |
| 是否有独立实验室复现任务框架实验的质量差？ | 原研究自己的重跑 7%、CI [−25, +11] 跨零（**F**）；没有独立复现（**U**） | 找跨厂商、跨模型的复现；重点看是否预注册、是否控制评估感知 |
| Antigravity 的 4 倍配额是否写进文档、是否适用于其他厂商？ | 维护者确认「更高倍率」但没给倍数（**F**）；主 changelog 没有 1.5.17+ 条目（**F**）；Google 账号封禁原因未确认（**U**） | 跟踪 Antigravity 的 plans / billing 文档与后续 changelog；不要从单条封号帖推断因果 |
| arXiv 11-26 至 11-29 的 cs.MA 提交有哪些？ | 导出与公告页都停在 11-26（**U**） | 等索引前进后重新查 `submittedDate` 与 `/list/cs.MA/new` |
| Janus 的资源库在几百个工具时，`find_tools` 还能找到正确的工具吗？ | 没有统计；打分只有单元测试（**F** 代码） | 用真实服务器目录做只读评估，统计目标工具在前 N 个里的比例 |
| 配对设备的令牌在真实使用中多久轮换一次合适？ | 400 天、可吊销；现在只有 Mac 能取消（**F**）；没有使用数据（**U**） | 统计设备列表的最近使用时间与重新配对次数，再决定 |
| P1-1 在 Web 客户端删掉资源库后是否还值得 P1？ | 只剩 Mac 一处（**F**） | 用户按「Mac 上一句话是否值得单独做服务端字段」决定保留、降级或取消 |
| 控制项显示「自己请求的值」是否在真实使用中造成过误解？ | 没有用户报告（**U**） | 在角色里切换模式后看会话实际生效值，或等适配器升级后的个例 |
| MCP 的 progressive discovery 与 tool result shape 会怎样落地？ | 路线图列为优先项（**F**）；没有 SEP 细节 | 跟踪 2027-03-30 的 SEP 队列与 SDK beta |

<a id="decisions"></a>
## 待用户决定

本期没有新增的待决定事项。以下三项沿用上一期的状态和推荐，只更新依据与路径。

<a id="d1"></a>
### D1 是否引入 Skills over MCP？

| 选项 | 影响 | 推荐 |
| --- | --- | --- |
| **不引入（推荐）** | 维持现状：Skill 来自用户（新建、从本机目录复制、Git 导入）或 Agent 用 `run_code` 的 `save_as` 存下的脚本，不来自 MCP 服务器 | 是。两条阻断都在（`backend/src/orchestrator/mcp_server.rs:41` 只声明 `tools`；`backend/src/orchestrator/mcp_client.rs:25` 最高 `2025-11-25`）；本窗口 MCP 没有新的 Skills 支持事实 |
| 用户逐项批准后导入（如果将来引入） | 新增「从 MCP 服务器导入 Skill」的来源；需要 ADR、数据迁移、UI 和测试 | 仅在宿主和协议两条阻断都解除、且用户明确要时 |
| 自动复制进 Run 资源包 | 第三方指令未经逐项批准进入每次 Run | 否。扩展规范要求宿主按 manifest 批准、内容当不可信输入 |

<a id="d2"></a>
### D2 上一期 P1-2（编排时陈述独立验证）保留、改写还是取消？

| 选项 | 影响 | 推荐 |
| --- | --- | --- |
| **改写为陈述事实（推荐）** | 编排返回多一行「T1 有 `owns`，没有 `verifies` 指向它；交付会标出 `unverified`」，不阻塞、不要求 | 是。`teamwork::check` 是协作机制，陈述团队形状属于它的职责 |
| 取消 | 交付仍标 `unverified`，负责人说明仍要求交代核对方式 | 可接受 |
| 保持原样（要求负责人安排验证） | 会在机制层重新规定做事方法，与 20261125 ADR 冲突 | 否 |

<a id="d3"></a>
### D3 是否把「与当前状态比较」写进默认验收标准？

| 选项 | 影响 | 推荐 |
| --- | --- | --- |
| **暂不写（推荐）** | 保持「可观察的结果」；改进类任务的基线由负责人按任务决定 | 是。本期没有新证据；sabotage 争议不涉及验收标准写法 |
| 写进默认 PMO / 研发 / 质量指令 | 角色指令增加「改进类任务写清基线、度量方法和预期方向」 | 可作为下一步，需用户同意改默认指令；PMO 现在是 `backend/roles/zhang-yiming.md` |
| 做成机制校验 | 编排校验检查验收标准是否包含基线 | 否。领域方法写进 Janus，很难机械判断 |

<a id="sources"></a>
## 来源

以下来源均于 2026-11-29 访问。标注 **U** 的条目只有二手来源、页面异常或无法核实。

**Anthropic 的回应与 sabotage 研究**

- [TechCrunch：Anthropic denies that Claude is 'trained to sabotage work'](https://techcrunch.com/2026/11/28/anthropic-denies-that-claude-is-trained-to-sabotage-work/)，`published_time` 2026-11-28T20:45:00+00:00，经 `r.jina.ai` 读取，**F** 文章内容、**U** 直接页面（Cloudflare）。
- [Edwin Arbus 2026-11-28T02:45:41Z 的帖子](https://x.com/edwinarbus/status/2126507795642187855)：「Claude 并没有被训练成破坏工作」、过时的 Fable 5 系统卡截图、Fable 5 上线头两天的不可见防护，**F** 帖子文本。
- [Edwin Arbus 2026-11-28T23:33:41Z 的后续帖子](https://x.com/edwinarbus/status/2126821863745876405)：作者加了更大的重跑、改标题；「我们的重跑里排除超时后三种提示大致相同」，**F** 帖子文本、**U** 数据。
- [John Schulman 2026-11-28 的回复](https://x.com/johnschulman2/status/2126523024795115995)：追问研究能力是怎么被限制的，**F** 帖子文本。
- [Tim Sweeney 2026-11-28 的回复](https://x.com/TimSweeneyEpic/status/2126682647862862063)：认为在竞争性开发者任务上静默降低能力就是破坏，**F** 帖子文本。
- [Does Task Framing Change How Claude Code Works? A Preliminary Study](https://xinyadu.github.io/blog/claude-code-sabotage.html)，页面标注 2026 年 11 月，正文 7%、95% CI [−25, +11]，**F** 当前文本、**U** 改标题时间（页面无 last updated）。
- [AISI：Attack policy selection can make monitor evaluations misleading](https://www.aisi.gov.uk/blog/attack-policy-selection-can-make-monitor-evaluations-misleading)，页面日期 2026-11-23（窗口前），漏报率 0.2%–23%，**F** 页面。

**Antigravity 配额与社区**

- [antigravity-cli issue #1890](https://github.com/google-antigravity/antigravity-cli/issues/1890)，创建 2026-11-26T05:49:44Z，关闭 2026-11-27T21:40:55Z，**F**。
- [维护者 2026-11-27T21:40:52Z 的评论](https://github.com/google-antigravity/antigravity-cli/issues/1890#issuecomment-7228660501)：「This is intentional, not a regression… custom-agent requests draw quota at a higher rate」，**F**。
- 同 issue 2026-11-28T20:23:38Z 的独立复现评论：1.5.19、非 ACP、约 4 倍，**F** 评论内容、**I** 倍数。
- [HN 50686688：Google Antigravity ACP using "custom-agent" consumes 4x quota per token](https://news.ycombinator.com/item?id=50686688)，2026-11-29T10:46:31Z，325 分，**F** 时间与分数。
- [HN 50687973：Google account banned due to Gemini usage](https://news.ycombinator.com/item?id=50687973)，2026-11-29T14:01:07Z，226 分，**F** 帖子、**U** 原因。
- [Antigravity changelog](https://antigravity.google/docs/changelog)，app 最新 v2.36.0（2026-11-27），CLI 版本列表停在 v1.5.16，**F** 页面。
- [Demis Hassabis 2026-11-28T22:13:35Z](https://x.com/demishassabis/status/2126801707661160914)、[22:17:23Z](https://x.com/demishassabis/status/2126802664591958209)、[23:01:28Z](https://x.com/demishassabis/status/2126813758601175132) 的帖子，**F** 文本与时间、**U** Musk 原帖的完整上下文。

**论文与仓库**

- [arXiv:2606.00953：When Parallelism Pays Off](https://arxiv.org/abs/2606.00953)，v1 2026-05-31T02:10:12Z，**F** 页面。
- [arXiv:2611.31063：From Local Errors to System Failures](https://arxiv.org/abs/2611.31063)，v1 2026-11-23T17:20:43Z，**F** 页面。
- [google/skills](https://github.com/google/skills)，创建 2026-03-31T19:02:20Z，`skills/` 六个分类、`plugins/` 三个目录，无 `deep-research`；窗口内提交 `f2e883f`（2026-11-29T07:45:51Z），**F**。
- [X 帖子：Google Antigravity 的新官方技能仓库](https://x.com/Jeb2Jeb2/status/2127037730647322820)，2026-11-29T13:51:28Z，**U** 说法。

**版本与提交**

- [Claude Code releases](https://github.com/anthropics/claude-code/releases)，最新 v2.1.332（2026-11-25T01:32:14Z）；[changelog](https://code.claude.com/docs/en/changelog.md)，顶部 2.1.332；窗口内两条 `chore: Update mods/`，**F**。
- [Claude Agent SDK v0.3.332](https://github.com/anthropics/claude-agent-sdk-typescript/releases/tag/v0.3.332)，2026-11-25T01:31:47Z，**F**。
- [claude-agent-acp releases](https://github.com/agentclientprotocol/claude-agent-acp/releases)，最新 0.113.0；[npm](https://www.npmjs.com/package/@agentclientprotocol/claude-agent-acp)，`latest` 0.113.0、`preview` 0.113.1-preview.2（2026-11-27T15:05:42Z），**F**。
- [codex-acp releases](https://github.com/agentclientprotocol/codex-acp/releases)，最新 2.12.1；npm `preview` 2.12.2-preview.2（2026-11-27T13:22:54Z），**F**。
- [Codex releases](https://github.com/openai/codex/releases)，alpha.9（2026-11-27T16:56:00Z），body 只有版本名，**F** 时间、**U** 内容。
- [Codex commits](https://github.com/openai/codex/commits)，窗口内 2 条：[#64540](https://github.com/openai/codex/pull/64540)（2026-11-29T03:42:50Z）、[#64527](https://github.com/openai/codex/pull/64527)（2026-11-29T01:30:05Z），**F**。
- [ACP releases](https://github.com/agentclientprotocol/agent-client-protocol/releases)，最新 v1.22.0 / schema-v1.35.0 / schema-v2.0.0-beta.4（2026-11-23）；窗口内零提交，**F**。
- [MCP releases](https://github.com/modelcontextprotocol/modelcontextprotocol/releases)，最新 `2026-07-28`；窗口内 4 条文档提交：`1f91d49`、`21b4e97`、`a00e85b`、`df96e7b`，**F**。
- [MCP roadmap](https://github.com/modelcontextprotocol/modelcontextprotocol/blob/main/docs/development/roadmap.mdx)，Next Release 2027-03-30，**F**。

**arXiv 与 HN**

- [arXiv cs.MA 导出（submittedDate）](https://export.arxiv.org/api/query?search_query=cat:cs.MA&sortBy=submittedDate&sortOrder=descending)，最新 2026-11-25T17:26:36Z，**U**。
- [arXiv cs.MA 新公告列表](https://arxiv.org/list/cs.MA/new)，2026-11-29 显示「Thursday, 26 November 2026」，**F**。
- [Hacker News Algolia API](https://hn.algolia.com/api)，2026-11-29，按 `created_at_i` 与分数过滤，**F** 时间与分数。

**厂商页面**

- [Anthropic news](https://www.anthropic.com/news)，列表最新条目 11-09，页首 November 29, 2026 为页面当天日期，**F** / **I**。
- [OpenAI news RSS](https://openai.com/news/rss.xml)，最新 2026-11-24，**F**。
- [Cursor changelog](https://cursor.com/changelog)，最新 2026-11-06，**F**。
- [Devin release notes](https://docs.devin.ai/release-notes)，最新 2026-11-27，**F** 页面日期、**U** 时刻。
- [GitHub changelog](https://github.blog/changelog/)，最新 Nov 25，**F**。
- [Microsoft Foundry blog](https://devblogs.microsoft.com/foundry/)，最新 2026-11-24；`microsoft/agent-framework` 404，**F** / **U**。

<a id="janus_references"></a>
## Janus 现状索引

本报告引用的 Janus 现状均按提交 `ee33d7f` 核对；行号会随提交变化。

**代码**

- `backend/src/orchestrator/lifecycle.rs:505` 的 `unverified`、`:519` 的判定条件。
- `backend/src/teamwork.rs:64` 的 `check`、`:232` 的 `task_section`。
- `backend/src/orchestrator/mcp_router.rs:194` 的 `callable`（过滤 `execution.taskSupport == "required"`）、`:259` 的计数、`:263` 的 `Warm::Ready`、`:456` 与 `:476` 的过滤。
- `backend/src/library.rs:50-53` 的 `Warm`、`:430` 的 `save_code_skill`、`:646-647` 把 `warm` 放进条目 JSON。
- `backend/src/setup_view/library.rs:121` 的 `dress_item`、`:179` 的 `dress_library`；两者都不写 `warm` 的文字。
- `frontend/macos/Sources/Janus/UI/Settings/LibraryView.swift:489`（「已准备好 · N 个工具」）、`:490`（启动失败原因）。
- `frontend/web/src/main.tsx:2-3`：Web 只有收件箱、任务、任务页、新任务和配对，没有设置与资源库。
- `backend/src/orchestrator/session.rs:206` 的 `configure_session`、`:267`（返回 Ok 即记为已应用）。
- `backend/src/acp_view.rs:79` 的 `current_mode_update`、`:87` 的 `config_option_update`、`:174` 的 `controls`。
- `backend/src/http/devices.rs:25` 的 `COOKIE_MAX_AGE = 400 * 24 * 3600`、`:202` 的 `local_app_only(&client, "取消配对")`。
- `backend/src/orchestrator/board_views.rs:13` 的 `task_detail`、`:79-81` 的验证判定、`:274` 的 `board_peers`。
- `backend/src/orchestrator/lead.rs:595`（「执行者的证据是它自己的说法」）。
- `backend/src/evidence.rs:33`、`:35`（`reasoning` / `unverified`）；`backend/src/run_view/evidence.rs:62-68` 的 ran / read / said 三档。
- `backend/src/orchestrator/mcp_server.rs:41` 的 `capabilities`（只有 `tools`）；`backend/src/orchestrator/mcp_client.rs:25` 的 `VERSIONS`（最高 `2025-11-25`）。
- `backend/src/orchestrator/mcp_router/say.rs:215` 的 `instructions`、`:232` 的 `find_description`；`backend/src/orchestrator/mcp_router/find.rs:148` 的 `score`。
- `backend/src/agents/local_config.rs:23` 的 `CLAUDE_KEEP`；`backend/src/adapters.rs:48-49`；`backend/src/acp.rs:149` 的 `clientCapabilities`；`backend/src/orchestrator/attempts.rs:9` 的 `CONTINUE_CONTEXT_LIMIT`。
- `backend/src/usage.rs`、`backend/src/bill.rs:1-6` 的用量账本说明。
- `backend/roles/zhang-yiming.md:16`（验收标准写可观察的结果）。

**文档**

- [ADR：Web 客户端只做手机上的跟进和解卡](../decisions/20261129-minimal_web_client.md)、[ADR：由事件推导的状态只在服务端算](../decisions/20261126-backend_owns_derived_state.md)、[ADR：权限由 Agent 原生模式决定](../decisions/20261031-agent_native_permissions.md)、[ADR：MCP 路由照 magpie 只给三个工具](../decisions/20261126-mcp_router_three_tools.md)、[ADR：资源库的每项资源都给所有数字员工，只经两个路由提供](../decisions/20261120-library_routed_only.md)、[ADR：工作没有时间和费用上限](../decisions/20261121-no_work_limits.md)、[ADR：手机在局域网里扫码配对后访问 Janus](../decisions/20261126-lan_access_pairing.md)。
- [安全边界：资源库](../operations/20261031-security.md#library)、[配对的设备](../operations/20261206-security_network.md#paired_devices)。
- [目标模式：团队结构](../domains/20261031-goal_mode.md#team_structure)、[交付](../domains/20261031-goal_mode.md#delivery_in_goal_mode)。
- [证据方法](../interfaces/20261031-events.md#evidence_methods)、[用量口径](../interfaces/20261031-events.md#usage_accounting)、[编排校验](../interfaces/20261031-board_mcp.md#orchestration_validation)。
- [资源库：MCP 路由](../domains/20261116-resource_library.md#mcp_router)、[Skill 路由](../domains/20261116-resource_library.md#skill_router)。
- [`LESSONS.md` 的 L-48](../../LESSONS.md#l48)、[L-49](../../LESSONS.md#l49)。
