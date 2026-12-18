# Janus 竞品、目标用户、定位差异与三个机会（2026-12-18）

- 报告日期：2026-12-18
- 覆盖时间：截至 2026-12-18 的公开网页、官方文档、定价/产品页与仓库文档；外部页面访问日期均为 2026-12-18（较早页面单独标注）。
- 研究对象：Janus（以工作目录的 `README.zh-CN.md` 与 `docs/domains/20261213-glossary.md` 为准）。
- 面向：产品负责人、用户。
- 证据标记：**外部证据**（一手 = 官方文档、发布页、调查原文、平台原文；二手 = 第三方报道）；**内部依据**（仓库当前文档、ADR、代码说明）；**推断**（由多个事实推出，未直接验证）；**假设**（待验证判断）；**未确认**（证据不足或来源异常）。文中 [[E01]](#e01) 等跳到[证据表与来源清单](#evidence)对应行，行内有原始链接；[[I1]](#i1) 等是仓库内文档。

<a id="toc"></a>
## 目录

- [结论摘要](#summary)
- [1. 问题、市场范围与核对口径](#scope)
- [2. 主要竞品（10 个）](#competitors)
- [3. 目标用户](#users)
- [4. 定位差异](#positioning)
- [5. 三个最值得做的机会](#opportunities)
- [6. 市场侧成功指标](#metrics)
- [7. 证据表与来源清单](#evidence)
- [8. 未核实事项与证据缺口](#gaps)
- [9. 与既有研究和旧结论的核对](#changes)

<a id="summary"></a>
## 结论摘要

1. **竞争格局分成四类：单厂商内置团队/工作流、平台控制面、本地并行 Agent 工作台、云端常驻个人/团队代理，另有通用 Agent 工作台。** 2026 年的关键变化：
   - **Claude Code**：Agent Teams 仍是实验特性、默认关闭；可保存、可重跑、带自检和对抗式核对的 **dynamic workflows** 于 2026-05-28 一般可用（GA）[[E04]](#e04)[[E05]](#e05)[[E06]](#e06)。
   - **OpenAI Codex app**：2026-02-02 在 macOS 发布，03-04 扩展到 Windows，用项目线程、worktree、Skills 与 Automations 做「多 Agent 指挥中心」[[E07]](#e07)[[E08]](#e08)。
   - **Cursor**：2026-08-14 被 SpaceX 收购，官网显示并改名为 **Grok Build**；已有 `/multitask` 异步子代理、worktrees、Cloud Agents（隔离云 VM）和多人 Agent 协作[[E09]](#e09)[[E10]](#e10)[[E11]](#e11)[[E12]](#e12)[[E13]](#e13)[[E14]](#e14)。
   - **Google Antigravity**：`/swarm` 为 preview，有 coordinator、worker、verifier（每 2–4 个 worker 配一个）、monitor、公开留言板；Remote Agents 在 Google 托管云环境执行[[E15]](#e15)[[E16]](#e16)[[E17]](#e17)。
   - **GitHub Agent HQ / Copilot**：把 Copilot、Claude Code、Codex 等接进 issue/PR、Mission Control/Agents 标签页和组织审计/控制面；2026 年 2 月 Claude/Codex 已在 GitHub 和 VS Code 进入 public preview[[E18]](#e18)[[E19]](#e19)[[E20]](#e20)[[E21]](#e21)[[E22]](#e22)。
   - **本地并行 Agent 工作台**：**Orca**（MIT 开源、macOS/Windows/Linux/iOS/Android、27 种 Agent、并行 worktree、coordinator、Slack/Linear/GitHub 机器人、远程服务器/SSH/云 VM）[[E23]](#e23)[[E24]](#e24)；**Conductor**（Mac 原生，支持 Claude Code、Codex、Cursor、OpenCode、Muse Code、Antigravity，每个任务独立 workspace、分支、终端、diff/review；2026-11-04 被 Meta 收购，宣布产品照常、云服务将关停）[[E25]](#e25)[[E26]](#e26)[[E27]](#e27)。
   - **云端常驻代理**：**Grok Bot**（账号共用一台持续云电脑，Bot 可并行、互转交、在 Slack/Teams 工作，不能选模型，按周用量）[[E28]](#e28)[[E29]](#e29)；**ChatGPT dots**（云端常驻、自己的电脑/浏览器、背景代理并行、dot 笔记与 ChatGPT 记忆、可创建 ChatGPT/Codex 任务）[[E30]](#e30)[[E31]](#e31)；**Claude Cowork**（已并入 Claude；非编码知识工作、文件夹与连接工具、内置浏览器、定时任务、关掉笔记本仍在云中继续、插件含子代理）[[E32]](#e32)[[E33]](#e33)[[E34]](#e34)。
2. **Janus 的真实空位是「本地 + 跨厂商 + 按验收标准拿证据交付的团队 + 只服务一人的本地管家」，不是「更多 Agent」或「云端常驻」。** 按 2026-12-18 仓库文档，Janus 已有：六种 Agent 混编、负责人 `/goal`、看板结构化子任务、每条验收标准带证据来源、独立验证（可选）、文件归属与 worktree、交付卡与事件回放、值班、手机跟进/解卡、Artifact、资源库、团队记忆、管家（读本地文件夹、Claude Code/Codex/Pi 会话、通知、Apple 应用与账号；写 Wiki、跟进、简报；微信对话与转交团队）[[I1]](#i1)[[I2]](#i2)[[I5]](#i5)[[I6]](#i6)。竞品正在把单点（worktree、验证者、定时、记忆、手机接管）商品化；Janus 的差异在**组合与数据模型**，不在某个单点功能。
3. **目标用户有两个首要人群，不是「所有开发者」。**
   - **P1：已经在同时用 2 个以上编码 Agent 的 macOS 独立开发者、创业公司技术负责人和小团队 Tech Lead。** 外部证据：Stack Overflow 2026 开发者调查（AI 章 n=17,464；总样本 30,000+）中 83% 用至少一种 AI 工具、66% 用编码助手、26% 用 agents/自动化工作流、75% 每周用 2–5 个 AI 产品；48% 只在容易核实时信任 AI，仅 7% 信任 AI 做重要决定；76% 靠本地运行验证输出，只有 10% 直接采用[[E01]](#e01)[[E02]](#e02)。GitHub Octoverse 2026 显示 2026 年 9 月已有超过 40% 的 PR 由 Agent 的首稿开始（3 月为 17%），55% 的 Copilot 月活用户使用过 agentic 功能（上年 35%）[[E03]](#e03)。
   - **P2：一人多线程、常把承诺和待办交给 AI 的创业者、产品/市场/运营负责人、独立顾问（中文语境里「事情多到记不住的人」）。** 外部证据：62.5% 用通用聊天工具，54% 希望个人掌控 AI 记忆而只有 15% 偏好组织集中管理，14% 拒绝保留记忆；ChatGPT dots 与 Claude Cowork 已把常驻记忆、定时任务、后台代理、手机接续做成大众产品[[E01]](#e01)[[E30]](#e30)[[E31]](#e31)[[E32]](#e32)[[E33]](#e33)。
   - **次要人群**：2–10 人小团队技术负责人（需要共享与治理，但 Janus 目前单机单用户，不作为近期首要目标）；安全/隐私敏感个人或小团队（偏好本地，但 Janus 没有操作系统级沙箱，不代表合规方案）；AI 工程/研究团队（评估多模型/多 Agent 的小众早期采用者）。见[第 3 节](#users)。
4. **定位差异中真正影响选择的是四件事，其余多为宣称或易复制：** ①本地数据边界；②跨厂商角色级混编（包括让验证者用另一名数字员工/另一家 Agent）；③逐条验收证据、独立验证、痕迹核对、事件回放组成的「可核对交付」；④从个人本机上下文（其他 Agent 会话、文件、通知、Apple 应用、账号）到团队任务与管家的闭环。前两项与事件模型较难短期复制；**「有 worktree」「有多 Agent」「有验证者」「有记忆」「有定时」「有手机审批」都已经或会很快成为标配**，只是宣称或很容易被复制。Janus 的短板也清楚：仅 macOS Apple Silicon、单机单用户、无 OS 沙箱、安装未签名、手机端只做跟进/解卡、无 token/费用上限、验证非强制、管家无主动打扰、没有多用户/企业治理、没有收入模式[[I1]](#i1)[[I4]](#i4)[[I8]](#i8)[[I9]](#i9)[[I10]](#i10)[[I11]](#i11)[[I12]](#i12)。
5. **三个最值得做的机会（按推荐顺序）：**
   - **O1 可配置的交付质量门禁与「可核对交付」强化（独立验证从可选变成用户显式策略）。** 目标 P1 的文件改动类交付。依据：用户信任赤字（48%/7%/76%）；竞品普遍加入 verifier/review/hooks/PR checks；Janus 已有 `verifies`、证据方法、交付卡、事件回放，但内部基线（2026-11-19 ADR）显示有文件改动的子任务仅约 63% 安排了独立验证，负责人看不到模型因而跨模型验证要求被删除，交付对「改了文件没有独立验证」只是轻提醒、不影响合并[[E01]](#e01)[[E04]](#e04)[[E15]](#e15)[[E24]](#e24)[[I5]](#i5)[[I9]](#i9)。缺口是**用户可选策略、验证角色与跨 Agent 绑定的可发现性、验证覆盖/质量的度量**。约 2–4 人周（判断，需工程评估）；主要风险是额外 token/时延、验证者走过场、需要修订 ADR。
   - **O2 可复用的团队打法与编排模板（从成功 Run 生成可编辑草稿）。** 目标 P1 的重复性多步骤工作（功能+测试+文档、迁移、发布检查、审阅、调研）。依据：Claude Code dynamic workflows 已把可保存/可重跑/自检的编排脚本 GA，并放进 `/` 命令与插件；Orca/Conductor/GitHub Agent HQ/Codex Automations/Grok routines/ChatGPT 定时任务都在产品化复用；问卷显示 26% 用 agents/workflows、19% 在编排者中选「Terminal Use」体现轻量编排偏好[[E05]](#e05)[[E06]](#e06)[[E18]](#e18)[[E21]](#e21)[[E23]](#e23)[[E29]](#e29)[[E31]](#e31)[[E01]](#e01)。Janus 已有数字员工、团队记忆、共享资料、值班、`orchestration.accepted` 的完整任务图（子任务、依赖、`owns`、`verifies`、验收标准），但没有可复用的任务图模板；团队记忆是知识而不是流程。约 4–6 人周；风险是模板过期、负责人照抄、维护成本。
   - **O3 本地跨模型「变更审阅」入口（PR/diff 的多模型独立审阅与证据报告）。** 目标 P1 中经常审查 PR/分支的开发者与维护者。依据：Octoverse 2026 显示超过 40% 的 PR 由 Agent 首稿开始，审阅负担上升；Stack Overflow 2026 显示 AI 对 review 有用（64%）、但仅 7% 信任重要决定、64% 对比代码库核对；Claude Code 官方把并行代码审阅列为 Agent Teams 的强用例，Antigravity 有 verifier 读 diff/跑测试，Claude dynamic workflows 支持按文件审阅再合并排序，Cursor/Grok Build、Devin Review 等把代码审阅变成产品[[E01]](#e01)[[E03]](#e03)[[E04]](#e04)[[E05]](#e05)[[E15]](#e15)[[E12]](#e12)[[E36]](#e36)。Janus 有跨厂商 Agent、独立验证、证据方法、本地代码、worktree 与 Artifact，但缺少变更审阅这一入口、审阅者角色/镜头模板、结构化发现与合并报告。约 4–8 人周；风险是误报、模型同质化、成本与 Copilot/GitHub/Devin Review 的竞争。**与 O1 共用验证引擎，但不是同一件事：O1 管团队交付自己的活，O3 是新增一个审阅别人/别的 Agent 改动的只读入口。**
6. **明确不作为首选的方向：** 费用/时长上限（ADR 20261121 明确删除，用户定下 token/费用只是观测指标）[[I8]](#i8)；强制独立验证（ADR 20261119 选择不强制，负责人也看不到模型）[[I9]](#i9)；多用户 SaaS、默认云端常驻（与单机单用户、本地优先定位冲突）；手机验收（ADR 20261129 明确手机只做跟进与解卡）[[I10]](#i10)；管家主动打扰/事件触发派活（ADR 20261208 去掉主动判断）[[I11]](#i11)；操作系统级权限层/沙箱（「权限交给 Agent 原生模式」，ADR 20261031）[[I12]](#i12)；Windows/Linux 跨平台（投入大、当前原生 macOS 范围明确，放在后续验证，见 H8）。这些不是「不知道」，而是与已定边界或 ADR 冲突，需先由负责人决定是否修订。

<a id="scope"></a>
## 1. 问题、市场范围与核对口径

### 1.1 本次要回答的问题

1. Janus 的主要竞品是谁（直接的多 Agent/面向编码 Agent 的编排产品，以及分流同一预算/注意力的相邻替代）？
2. 目标用户是谁：首要和次要人群、具体角色、典型场景、要完成的任务、今天怎么解决、痛点；哪些是外部证据、推断还是待验证假设？
3. Janus 和主要竞品在哪些真正影响选择的维度上不同；哪些差异可持续、哪些容易被复制或只是宣称？
4. 三个最值得做的产品机会：按推荐顺序，写清对象/场景、问题、依据、为什么适合 Janus、现有缺口、待验证假设、粗略投入/风险、领先指标。

### 1.2 当前产品事实核对（2026-12-18）

核对依据：`README.zh-CN.md`、词汇表、领域文档、配置文档与相关 ADR[[I1]](#i1)–[[I12]](#i12)。本报告不沿用 2026 年 11 月旧研究里已经过时的状态（例如旧研究报告写「尚未有值班/管家微信/手机访问/六个 Agent」等，见[第 9 节](#changes)）。

**已经具备（不作为新机会）：**

- 原生 macOS（Apple Silicon，macOS 15+）应用；本地服务与数据在 `~/.janus`，无需注册账号；MIT 许可、免费；模型费用走用户自己的 Agent 账号或 API[[I1]](#i1)[[I4]](#i4)。
- **六种 Agent**（Codex、Claude Code、OpenCode、Grok、Antigravity、Pi）通过 ACP 接入；同一团队可混编；负责人绑定 Codex、Claude Code、OpenCode 或 Grok；Pi/Antigravity 只做协作者和对话[[I1]](#i1)[[I2]](#i2)。
- **对话**：指定目录、挑 Agent/数字员工，一对一；计划、思考、工具调用、上下文用量展示；模型/推理强度/权限模式切换；Artifact 发布、页面评论与表单回收[[I1]](#i1)。
- **团队**：数字员工（绑定 Agent、模型、推理强度、权限模式与指令）；负责人 `/goal` 拆解、派子任务、打回、改派并交付；看板 MCP 结构化回执；每条验收标准需逐条作答并给出证据来源（测试/命令/检视/推理/未核实）；可安排另一名数字员工独立验证；文件归属与越界检测；Git 仓库每个任务独立 worktree、交付/验收时合回；收件箱汇总所有团队的审批、提问、待验收交付；值班（cron 或预设时间表）；手机扫码经局域网/Tailscale 看进展、回答问题、批准命令、填写 Agent 表单、捎话或新建任务；Artifact 可被任意 Agent 发布并在本地浏览器打开[[I1]](#i1)[[I5]](#i5)。
- **团队记忆**：Agent 写入的记忆带作者、依据文件、来源可信度（用户说的/核对过的/推断的）、版本与整理/撤销；目录是 Git 仓库时整理会读提交记录但不读代码与作者[[I1]](#i1)。
- **资源库**：Skill 和 MCP 只保存一份，所有数字员工通过一个 Skill 路由与一个 MCP 路由在会话启动时取用，不写各 Agent 配置文件；可导入 Git 仓库/本机目录或推荐一键添加；MCP 可走代码模式（`run_code`）[[I1]](#i1)。
- **管家**：读用户选择的文件夹、Claude Code/Codex/Pi 及 Janus 自身的会话记录（只取用户说的话）、勾选的应用通知、日历/提醒事项/备忘录（走系统授权）、连接的 GitHub/Gmail/Notion（只读）、远程 MCP；归纳成用户可改的 Markdown Wiki（Git 仓库/Obsidian 兼容、每条有出处、用户写的不被改、可撤销、可推到用户自己的私有 Git 仓库）；记跟进、到期提醒、每日简报（可发微信）；把事写成目标草稿，用户点「派出」或回复编号才派给团队/对话；把所有团队的提问/审批/输入/交付写回对话（可选「其他任务动静也告诉我」）；与小团队用微信 ClawBot 对话；用资源库 Skill/MCP；可开启 Shell 以用户账号运行命令；可提出文件夹收拾方案，用户确认后执行并可撤销；「关于你」的做事方式/偏好带进所有对话和团队任务[[I1]](#i1)[[I6]](#i6)。
- **其他**：招聘顾问在对话里提议数字员工/修改已有员工，用户确认后创建；数字员工分组与 Markdown 导出；文件分组、待办、Artifact、每版页面与评论[[I1]](#i1)。
- **边界**：单机、单用户；没有操作系统级沙箱（Agent 看到用户目录镜像，除默认挡住的路径外可读写）；服务只接受本机应用与配对过的手机/浏览器（局域网明文 HTTP）；Artifact 页面可加载外部资源但拿不到 Janus 凭据；管家派活只能起草，用户在 Mac 点「派出」或微信回复「派1」才派出；手机 Web 只有收件箱、任务和新建任务（跟进/解卡），不含管家页和派活确认；验收、设置、值班、Artifact 留在 Mac；没有 token/费用/时长上限，只有并发上限（默认 8 个目标 Run、12 个 Agent 进程）；工作目录不是 Git 时任务直接改目录，不保留 diff；commit/push/部署只在用户要求时进行[[I1]](#i1)[[I4]](#i4)[[I8]](#i8)[[I10]](#i10)。

**已经定下且需尊重、但会直接影响机会取舍的 ADR：**

| ADR | 决定了什么 | 对本次机会分析的影响 |
| --- | --- | --- |
| 2026-11-21 工作没有时间和费用上限[[I8]](#i8) | 删除 Run 墙钟、费用上限、`waiting_input`、`extendBudget` 等；token/费用只作观测；要求「不按 token、费用或时长设预算」；只保留防挂死上限 | **不把 Run 级预算/到线暂停列为机会**；只保留用量展示/估算建议 |
| 2026-11-19 负责人派出后只做管理[[I9]](#i9) | 不强制独立验证（负责人可派验证也可自己验证）；负责人看不到模型，删除「优先换模型交叉验证」；改了文件未独立验证只在交付标出、不作为合并阻断 | O1 只能做**用户显式开启的策略/模板**，不能默认强制；跨模型通过用户绑定不同数字员工/Agent 实现，负责人仍只看名字与职责；若要做系统默认或强制，需负责人先修订 ADR |
| 2026-11-29 Web 只做跟进和解卡[[I10]](#i10) | 不做手机验收、diff、设置；新功能只做在 Mac 应用 | **不把手机验收/移动端功能对齐列为机会** |
| 2026-12-08 管家去掉主动判断[[I11]](#i11) | 管家不主动打扰；只在用户消息或每日简报/到期提醒时出现；不做外部事件主动通知 | **不把主动通知/事件触发派活列为机会** |
| 2026-10-31 权限交给 Agent 原生模式[[I12]](#i12) | Janus 不另加读写开关或校验 | **不把 Janus 层权限/沙箱列为机会**；安全边界只作为限制说明 |

### 1.3 市场范围与筛选口径

市场范围不是「所有 AI 编码工具」，而是**把多个 Agent 组织起来完成工作，或会分流同一批用户订阅预算/注意力的产品**：

- **直接竞品**：以多个编码 Agent 会话/实例/工作区完成软件任务的编排产品——包括单厂商内置（Agent Teams、Codex app、Antigravity、Grok Build/Cursor）、平台控制面（GitHub Agent HQ/Copilot）、本地/远程并行 Agent 工作台（Orca、Conductor）以及云端 Agent 团队（Grok Bot）。
- **相邻替代**：拿走同一笔订阅和同一段注意力的通用/知识工作 Agent，以及能承担 Janus 一部分工作（个人记忆、定时任务、后台代理、目标委派、审批）的产品——ChatGPT dots、Claude Cowork。另监测但未列重点：Devin（Cognition）等云端自主编码平台，原因见 2.3。

**纳入 10 个重点竞品前检查 5 条：**

1. 2026 年可公开访问的一手资料（官方文档、发布/更新日志、定价页、产品页）或可信二手报道；
2. 与 Janus 首要或次要用户至少有一个群体重叠；
3. 在 Janus 核心工作（多 Agent 编排、目标到交付、独立验证/验收、个人上下文、人的审批/接管）中至少重叠两项；
4. 有可观察的市场信号（用户规模/使用率、分发、收购、快速迭代或清晰定价）；
5. 对定位判断有区分意义（不是同类里随便找一个）。

**证据与限制：**

- 外部事实来自官方页面/文档/发布页与公开调查，均标注发布日期或说明「页面未标日期，访问日期 2026-12-18」；二手报道单独标「二手」。
- 没有做用户访谈、付费试用、购买竞品账号、hands-on 运行竞品，也没有 Janus 的用户数、留存、收入或市场份额数据；本报告不编造任何此类数字。
- 调查数据（Stack Overflow）为受访者自报，存在样本选择偏差；GitHub Octoverse 为平台数据；Devin/Cognition 与部分厂商数据为自报；Orca 的星标是页面显示值，未独立审计；这些不等价于市场整体份额。
- 定位坐标图是**定性判断（J）**，来自公开文档，不是量化测量；仅用于展示差异方向。

<a id="competitors"></a>
## 2. 主要竞品（10 个）

### 2.1 重点竞品总览

| # | 竞品 | 类别 | 2026 年关键事实（证据） | 为什么纳入 |
| --- | --- | --- | --- | --- |
| C1 | **Claude Code Agent Teams / dynamic workflows**（Anthropic） | 直接：单厂商内置团队/工作流 | Agent Teams 仍是实验特性、默认关闭；lead + teammates、共享任务列表、直接消息/mailbox、`TeammateIdle/TaskCreated/TaskCompleted` hooks；权限随 lead、无法给 teammate 单独设权限；token 显著增加、建议 3–5 人；已知限制含恢复后进程内 teammate 停止、任务状态滞后、一个会话一个团队、不能嵌套团队、lead 固定；文件冲突风险[[E04]](#e04)。Dynamic workflows 于 2026-05-28 GA：Claude 写 JS 编排脚本，可保存/重跑，`agent()/pipeline()/parallel()`，默认最多 16 并发、每次最多 1,000 次 agent 调用，>25 个 Agent 或预计 >1.5M token 时显示 Large workflow 警告（仅提醒）；独立 Agent 对抗审查后在写入报告前核对[[E05]](#e05)[[E06]](#e06)。2026 调查中 Claude Code 在编码 Agent 用户里使用率 65.5%[[E01]](#e01)。 | 使用最广的编码 Agent 的原生团队与工作流路线；直接争夺「多 Agent 团队」用户与订阅，且已把可复用编排、自检、对抗审查产品化。 |
| C2 | **OpenAI Codex app** | 直接：单厂商桌面指挥中心 | 2026-02-02 在 macOS 发布，03-04 更新到 Windows；定位「多个 Agent、并行工作流、长时间任务的指挥中心」；按项目分线程；worktree 让多个 Agent 在同一仓库互不冲突；审阅 diff、评论、编辑器打开；Skills；Automations；包含在 ChatGPT 订阅（Plus/Pro/Business/Enterprise/Edu；限时向 Free/Go 开放；期间付费计划限额翻倍）[[E07]](#e07)。Worktree 文档：每个 worktree 专属于一个聊天、detached HEAD；Handoff 在 Local/Worktree 间移动；定时任务在后台 worktree 跑；默认保留最近 15 个 worktree；手机只能控制已连接的电脑[[E08]](#e08)。调查中 Codex 在编码 Agent 用户中 29.5%[[E01]](#e01)。 | OpenAI 直接用 macOS/Windows 桌面应用抢占「本地多 Agent 指挥中心」入口，与 Janus 的桌面、worktree、多 Agent 体验正面重叠。 |
| C3 | **Grok Build（原 Cursor；SpaceX 收购）** | 直接：多模型 Agent IDE/工作台 | 官网横幅「Cursor is now Grok Build」，2026-08-14 官方博客宣布被 SpaceX 收购；支持从 OpenAI、Anthropic、Gemini、SpaceXAI、Cursor 选模型；Cloud Agents、Slack/GitHub 集成、Agent SDK、语音、Live Apps、Multiplayer Agents[[E09]](#e09)[[E10]](#e10)[[E12]](#e12)。2026-04-24 v3.2：`/multitask` 用异步子代理并行；改进 worktree 可后台跨分支跑；单会话可指向多目录 workspace[[E11]](#e11)。Cloud Agents 文档：隔离云 VM 完整开发环境、可并行任意多 Agent、不依赖本机联网，Slack/Teams/Jira/Linear/GitHub 协作，按模型费率计费并可设 spend limit；Free/Plus 不含[[E13]](#e13)。2026-12-07 更新：Cloud Agents 默认支持多人协作/交接，Slack/Teams 用 `@Build`、GitHub PR 用 `@cursor`，以团队服务账号身份运行、不加载个人 secrets/files/skills[[E12]](#e12)。2026 调查中 Cursor 25.5%[[E01]](#e01)。 | 多模型、本地+云并行、团队协作的 Agent 工作台；直接竞争开发者预算与注意力；也暴露模型/品牌生态风险（OpenAI 曾于 2026-08-28 宣布终止供模型，12-02 达成新协议继续）[[E14]](#e14)。 |
| C4 | **Google Antigravity** | 直接：IDE/CLI 团队 + 远端云 | `/swarm` preview：当前对话变为 coordinator，拆不冲突任务并写公开 brief；worker 干净上下文；每 2–4 个 worker 配一个 verifier 读 diff、跑测试并把问题发回作者；`@monitor` 在全员沉默时提醒；所有分配/提问/diff/测试结果发到公开留言板，worker 不私聊；默认共享工作区，可给每个 worker 独立工作副本；空闲不耗 token；配额耗尽快停且不自动重启；被移除的 worker 永久消失；审批在 App/CLI[[E15]](#e15)。Remote Agents 在 Google 托管云环境运行、关浏览器继续；默认 Remote 权限预设为 Always proceed (Turbo)，也可 Request Review；需 Google AI Pro/Ultra、Team 或 Workspace 付费管理员开启，不含免费/Plus/GE Cloud[[E16]](#e16)。Google 官方访谈（2026-11-30）称 Gemini 4、Orchestrator、`/swarm`、Remote Agents、>50 工具/MCP 插件市场，并自述「每天有超过 10 万 Google 员工使用 Antigravity 和 Gemini 4」（厂商自述）[[E17]](#e17)。调查中 Antigravity 16.0%[[E01]](#e01)。 | 把公开看板、verifier、monitor 与远程云执行做成官方产品；验证了 Janus 的团队/验证方向，同时直接争夺同一用户。 |
| C5 | **GitHub Agent HQ / Copilot** | 直接：平台控制面 | 特性页：从 issue/PR 发起会话、并行任务在一个视图追踪进度、Automations 可按需/定时/由触发条件运行、PR review、桌面/CLI/编辑器/GitHub/Mobile 接续；Pro $10/月包含第三方 Agent（Claude Code、Codex），Pro+ $39、Max $100，AI credits 1 credit=$0.01；模型、instructions、skills、MCP、plugins[[E18]](#e18)。2026-01-26：仓库内新增「Agents」标签页，mission-control 式管理 Copilot 会话、日志、PR 链接、可在 Copilot CLI 继续[[E19]](#e19)。2026-02-04：Claude 和 Codex 在 GitHub 与 VS Code 进入 public preview，面向 Copilot Pro+/Enterprise，每次会话消耗 1 个 premium request，issue/PR 可分配 Agent，产出 draft PR[[E21]](#e21)。2026-02-26：Enterprise AI Controls 与 agent control plane GA，可按具体 Agent（含第三方）审计会话、组织用量、企业级 custom agents；MCP allowlist 仍 preview[[E20]](#e20)。Mission Control 指南（2025-12-01）强调统一分配、日志、运行中 steering、进入 PR，并说并行收益来自「同一时间解锁更多工作」而非单任务更快[[E22]](#e22)。Octoverse：2026-09 超过 40% PR 由 Agent 首稿开始，55% Copilot 月活用过 agentic 功能，61% Copilot 用户选过多个模型[[E03]](#e03)。 | GitHub 的分发、PR 工作流与组织治理最强；多厂商 Agent 接入平台，争抢团队/企业主预算；但绑定 GitHub/PR/云，不做本地个人工作空间和管家。 |
| C6 | **Orca**（Stably AI） | 直接：本地优先开源 Agent 工作台 | 官网：Agent Development Environment，MIT 开源免费；macOS/Windows/Linux 桌面 + iOS/Android 伴侣；27 种支持的 Agent（Claude Code、Codex、Grok、Gemini、Cursor、Copilot、OpenCode 等）；并行 Agent 各有 worktree；coordinator agents 可拉起 worker agents；Slack/Linear/GitHub 机器人及 Gmail/Google Calendar/Sentry/Vercel/Notion/Webhooks 连接；远程服务器、SSH、云 VM；插件、自动化、用量追踪、computer use；GitHub 仓库页显示 193.7k stars、12.5k forks（页面显示值，未独立审计），并称 Markdown 机器人记忆、基于自己订阅运行机器人舰队[[E23]](#e23)[[E24]](#e24)。 | 与 Janus 最接近的本地多 Agent 工作台替代：开源、跨平台、支持几乎全部 CLI Agent，直接压低价格与功能预期；公开文档未把「按验收标准逐条证据、独立验证、事件回放」作为核心交付契约，优势在通用工作台、远程与聊天入口。 |
| C7 | **Conductor** | 直接：Mac 原生并行 Agent 工作台 | 文档：并行运行 Claude Code、Codex、Cursor、OpenCode、Muse Code、Antigravity；每个任务独立 workspace、分支、文件、终端、diff、review 路径；审阅 diff、开 PR、合并、归档；隔离 workspace、workflow、diff viewer、checks、agent modes、API；仅 Mac[[E25]](#e25)。官方公告「Conductor is joining Meta」，2025 年 7 月上线，产品照常运行，Conductor Cloud 将在数周内关停，可把云 workspace 转到本地或导出全部数据，声明从未出售/训练用户数据；未写公告日期[[E26]](#e26)。TechCrunch 2026-11-04 报道 Meta 收购 Conductor，条款未披露，核心功能维持到明年初，云服务 11-20 关停（二手）[[E27]](#e27)。 | Mac 本地并行 Agent 工作台的代表，验证了「Mac 上并排跑多个 CLI Agent + diff/review/merge」需求；被 Meta 收购说明战略价值，云关停强化本地工作台的机会与整合风险。 |
| C8 | **Grok Bot**（xAI；页面署 © 2026 SpaceX Super Intelligence LLC） | 直接/相邻：云端常驻 Agent 同事 | 产品页：在 Slack/Teams 工作的 AI 队友，端到端做项目、学一次工作流后重复、记住上下文、敏感动作（发送、花钱、删除、发布）需审批；包含在 Premium/Super/Ultra 与团队/企业计划（页面未列美元价）；每个用户有自己的云电脑、Bot 可 24/7；Bot 互相求助、团队能看到每一步；可加进 Google Meet/Zoom/Teams 通话；市场含销售/招聘/财务/故障复现/Chief of Staff[[E28]](#e28)。FAQ 文档：同一账号所有 Bot 共用一台持续云电脑，共享文件、浏览器会话、登录；明确「不要把不同 Bot 当安全边界」；每个 Bot 有自己的屏幕、一次一个 computer-use 任务；关闭客户端仍继续后台轮次；角色记忆 + 少量共享资料；Skills/Routines；不能选模型（无 model picker）；用量按 Grok Build 计划与周池；需要云存储，不支持 Legacy Privacy Mode；Team/Enterprise 可用性[[E29]](#e29)。 | 云端常驻、非工程团队、群聊协作、Bot 互转交的直接对照；证明常驻体验的市场存在，同时是 Janus「本地 + 审批归用户 + 透明模型」的反向定位。 |
| C9 | **ChatGPT dots**（OpenAI） | 相邻：云端常驻个人 Agent | 文档：常驻云端、有自己的电脑和浏览器、设备关机仍可工作；可研究、分析、写文档、做软件；可用不同模型（新增 GPT-6.1 Terra）；通过 ChatGPT、Slack、电话/短信联系，换渠道不重置记忆；记忆来自对话、ChatGPT 记忆和自己的笔记；可把工作分给并行 background agents；可创建 ChatGPT 或连接电脑上的 Codex 任务；Cloud threads 出现在各端；会自动暂停并在需要时醒来；权限/审批检查；连接彼此独立；Pro 100/200/500 等可用、Plus 逐步开放、Business/Enterprise/Edu/Healthcare 可用；2026-11-18 起 Enterprise 管理员默认开启除非退出；短信 beta 在美国/加拿大/墨西哥；手机网页不支持；Pro/Business Premium 的 dot 对话不占 ChatGPT 额度，委派的 ChatGPT/Codex 任务占[[E30]](#e30)。Tasks 文档明确「一次完成的 run 本身并不能确认所要求的结果是否达成或交付」；重复任务需保存计划；笔记与 ChatGPT 已保存记忆分开[[E31]](#e31)。 | OpenAI 把常驻个人代理、记忆、后台并行代理、定时任务、审批做成大众产品，直接分流 Janus 管家目标用户的订阅与注意力；是「目标委派」的相邻替代，也是「run 完成 ≠ 结果确认」需求的官方佐证。 |
| C10 | **Claude Cowork**（Anthropic；已并入 Claude） | 相邻：知识工作 Agent 工作区 | 产品页：现为 Claude 的一部分；面向非编码知识工作，在用户选定的文件夹与连接工具里做多步任务；内置浏览器；处理文档、表格、演示、图片、数据/配置文件、notebook、代码；插件打包 skills、tools、sub-agents（法律、财务等）；删除必须审批；桌面/网页/手机；可定时任意频率无人值守运行，关掉笔记本仍在云中继续（企业可 opt in）；Pro 年付 $17/月（$200 一次性）或月付 $20，Max $100，Ultra $200，Team $20/座/月（2–150 座），Enterprise 含；消耗额度比 Chat 更快；页面提到内置浏览器 2026-08-26、企业部署 2026-04-09、私有插件市场 02-24[[E32]](#e32)。2026-09-16 公告 Cowork 与 chat 合并为 Claude，先向 Pro/Max/Ultra 推出，Enterprise 10-23、Team 11-12 全面可用；Docs/Slides/Design beta[[E33]](#e33)。2026-04-09 企业文章称 Cowork 在付费计划 GA，macOS/Windows 桌面，管理员用量分析、按连接器工具权限、OpenTelemetry；并说绝大多数 Cowork 使用来自工程团队之外（运营、市场、财务、法务）[[E34]](#e34)。 | 与 Janus 管家及非编码「把多步工作交给 Agent」正面竞争同一知识工作者与订阅；有云端续跑、定时、插件/子代理、审批；但单厂商云、看不到本机其他 Agent 会话/通知、无微信、无本地代码团队验收。 |

### 2.2 竞品分类与为什么是这 10 个

- **单厂商内置团队/工作流（C1–C4）**：证明「在编码 Agent 里直接组队/并行/验证」已是主流方向。它们强在模型、分发、免费包含在订阅里；弱在单厂商模型/生态、对本地多厂商混编与个人本地上下文的覆盖（部分支持云/多模型，但仍是单一产品生态）。
- **平台控制面（C5）**：强在 GitHub 的分发、issue/PR 原生工作流、组织治理与多厂商接入；弱在不以本地 Mac 工作空间、个人管家或跨厂商「一个团队角色混编」为中心，且强绑定 GitHub 与云。
- **本地并行 Agent 工作台（C6–C7）**：与 Janus 的入口最像（Mac/桌面、多个 CLI Agent、worktree、diff/review/merge、移动/远程）。Orca 跨平台、开源、功能覆盖广且带远程/聊天机器人；Conductor 被 Meta 收购、云服务关停。它们把「并行工作台」商品化，但公开材料不以逐条验收证据、独立验证者、事件回放为交付核心——这正是 Janus 的差异点，不过不能假定竞品永远不会加。
- **云端常驻团队与个人/知识 Agent（C8–C10）**：抢占「常驻、记忆、定时、后台代理、审批、一人多线程」的预算和注意力。它们证明需求真实；与 Janus 的本地优先边界相反，也提醒 Janus 不能靠「有记忆/有定时/有审批」本身当差异化。

### 2.3 未纳入 10 个重点、但持续观察的对象

| 对象 | 为何不纳入重点 | 事实与出处 |
| --- | --- | --- |
| **Devin / Devin Desktop（Cognition）** | 与 GitHub Agent HQ、Codex 云任务、Grok Bot 的云路线重叠；形态偏单厂商云端自主编码平台 + 桌面 IDE，Janus 的「本地跨厂商团队 + 个人管家」不是它的主战场。仍作为云端自主 Agent 的强竞争/合作参照监测。 | 官方 2026-07-14 年回顾：合并 Windsurf 后年度经常性收入从 $73M 到 $500M+、350 人、20M+ 行代码、数百万 Windsurf 用户；统一品牌 Devin Desktop；Devin 可管理/调度其他 Devin、自验证与 autofix；2026-03 有 Max 等 token 计划，04 推出自助计划（厂商自述）[[E35]](#e35)。2026-04-14 自助计划：Free、Pro $20/月、Max $200/月、Teams $80/月最低且按用量、Enterprise 定制；旧 Core/Team 退役；开始对 Ask Devin、Devin Review、DeepWiki 收费[[E36]](#e36)。定价页列 Max $200、Teams $80（最多 100 成员共享额度）、并发会话 Pro/Max 最多 150、Teams 每用户 150、Enterprise 无限，含 Devin Desktop[[E37]](#e37)。 |
| **OpenCode** | 是 Janus 支持的六种 Agent 之一，属于被编排的编码 Agent/开源替代，不是团队编排或工作台竞品；但它说明单一编码 Agent 正在商品化，用户预期价格趋近免费。 | 官网：开源 MIT、本地编码 Agent、桌面/终端/手机/SDK、200+ 模型提供商、支持 ChatGPT Plus/Pro 与 GitHub Copilot 订阅、可并行多个 Agent、免费模型无需账号、OpenCode Go 从 $10/月；页面显示 234K GitHub stars、22M 月开发者、1K+ 贡献者（页面显示值，未独立审计）[[E38]](#e38)。 |
| **通用 Agent 框架/SDK**（LangChain/LangGraph、OpenAI Agents SDK、Microsoft Agent Framework 等） | 是开发者自建编排的库，不是面向最终用户的工作空间；与 Janus 争夺的是「自己写脚本/框架」的替代，而不是产品体验。调查显示编排框架用户里 LangChain 30.2%、OpenAI Agents SDK 23.8%、LangGraph 18.8%，而「Terminal Use」18.9% 说明不少人偏好轻量直接编排而非专门框架[[E01]](#e01)。 | 本报告不逐一评估框架；它们会持续降低自建多 Agent 的门槛。 |
| **ACP 客户端/编辑器**（Zed、JetBrains、Lody 等） | 是 Janus 对话体验的 UX 对标（已有研究 `docs/research/20261208-acp_client_ux.md`[[I14]](#i14)），不是团队编排/个人上下文竞品。 | 不重复评估；会话体验差距仍在（工具调用全量、审批卡、错误分类等）。 |
| **通用任务/笔记/日历工具**（Notion AI、Apple 提醒事项/日历/备忘录、Motion/Reclaim 等） | 是管家功能的手工替代，但 2026 年更强的相邻替代是已带记忆+定时+后台代理的 ChatGPT dots 与 Claude Cowork；通用工具未在本轮单独调研。 | 不计入重点竞品；作为 P2 当前替代方案在[第 3 节](#users)提及。 |

### 2.4 2026 年市场信号（只列可核对来源）

- **AI 使用广、多工具常态化、agent/workflow 仍是早中期**：Stack Overflow 2026（2026-10-06 结果发布；总样本 30,000+，AI 章 n=17,464，调查持续 7 周）：83% 用至少一种 AI 工具；编码助手 65.9%、通用聊天 62.5%、agents/自动化工作流 26.2%；编码助手用户中 73.0% 每天用；55% 每天用 AI 至少 2 小时（31% 至少 4 小时）；75% 每周使用 2–5 个 AI 产品，仅 5% 用 6 个以上；一年内三分之二换过工具，最大原因是输出质量（25.1%），远高于集成（7.4%）、成本（6.4%）、安全（2.0%）；48.0% 只在容易核实时信任 AI、6.6% 信任重要决策、16.3% 仅用于低风险/非重要任务、12.3% 多数任务不信任；76% 通过本地运行验证、64% 对比代码库、53% 检查测试/安全，只有 10% 直接采用；54% 希望个人掌控 AI 记忆、15% 偏好组织集中管理、14% 拒绝保留记忆；13% 因隐私/安全而有意避免 AI[[E01]](#e01)[[E02]](#e02)。
- **编码 Agent 使用率（多选，编码 Agent/助手用户）**：Claude Code 65.5%、GitHub Copilot 58.7%、OpenAI Codex 29.5%、Cursor 25.5%、Google Antigravity 16.0%[[E01]](#e01)。注意这是受访者自报的多选使用，不是市场份额，也不代表付费份额。
- **Agent 产出进入主流开发流**：GitHub Octoverse 2026（2026-10-28，编辑 11-06；覆盖 2025-10-01 至 2026-09-30）：GitHub 225M+ 开发者、34.3B commits、1.3B merged PR；2026-09 超过 40% 的 PR 由 Agent 首稿开始（3 月 17%，9 月 1.1 亿个、约为 3 月 6 倍）；Agent 参与的 PR 改多文件比例 87% vs 79%，两周内合并率 90%；55% Copilot 月活用户使用 agentic 功能（35% 上年），Copilot 云 Agent 同比增长 230% vs agent chat 85%；61% Copilot 用户选过多个模型，付费用户可选 47 个模型且没有单一模型超过 25% 请求；GitHub 描述 Agent 从单会话走向跨天持续任务与云端执行，并说「仍必须由人决定它是否有效、是否合宜」[[E03]](#e03)。
- **战略与整合信号**：SpaceX 于 2026-08-14 完成对 Cursor 的收购并改名 Grok Build（官方博客；交易金额本报告未用一手来源核实，不引用）[[E10]](#e10)；Conductor 2026-11-04 被 Meta 收购、核心功能暂续、Conductor Cloud 关停（TechCrunch 二手；官方公告确认加入 Meta、云关停）[[E26]](#e26)[[E27]](#e27)；Cognition 自述年度经常性收入 $500M+（厂商自述）[[E35]](#e35)；OpenAI 2026-08-28 通知 SpaceX 将终止向 Cursor 供模型（拟 11-12 截止），12-02 达成新协议继续在 Grok Build 提供 OpenAI 模型[[E14]](#e14)。这些说明多 Agent 编码是战略高地，也说明供应商/平台风险真实存在。

<a id="users"></a>
## 3. 目标用户

### 3.1 方法与证据状态

- **没有做用户访谈、付费调研、可用性测试或问卷**；本节不是对真实 Janus 用户的统计。外部证据来自 Stack Overflow 2026、GitHub Octoverse 2026 与竞品官方页面；内部依据来自 Janus 的种子用户招募文与当前产品边界[[I3]](#i3)[[I1]](#i1)。
- **外部证据**：调查中的行为/态度数字；竞品产品页/定价页所展示的已上线或已售功能与价格；平台公开数据。
- **推断（I）**：把上述外部行为映射到具体人群、场景和 Janus 功能；人群规模、付费意愿、留存不是推断能给的，列为假设。
- **待验证假设（H）**：见 3.4 表；每条说明缺什么证据、怎样补。

### 3.2 首要用户群

#### P1：同时使用 2 个以上编码 Agent 的 macOS 独立开发者、创业公司技术负责人、小团队 Tech Lead

| 项 | 内容 | 证据状态 |
| --- | --- | --- |
| 具体角色 | 独立开发者、创业公司 CTO/技术负责人、全栈/平台工程师、开源维护者、2–10 人小团队里既写代码又负责验收与发布的人。 | 推断（I），依据调研对象与竞品用户画像；内部种子用户招募首类人「已经离不开编码 Agent 的人」[[I3]](#i3) |
| 典型工作与场景 | 并行为多个项目/仓库开多个 Agent：一个写功能、一个补测试、一个审查；跨模块重构或迁移；修 bug/调查假设；准备发布；审查 PR 与 diff；尝试不同厂商/模型的最佳组合。常在本地终端/IDE 之间切换，也会把任务交给云 Agent 或 GitHub。 | 外部证据（部分）：编码 Agent 使用率、多工具每周 2–5 个、66% 工程人日常使用 AI；GitHub >40% PR 由 Agent 首稿开始[[E01]](#e01)[[E03]](#e03)。具体角色/工作流拆分是推断（I） |
| 要完成的任务（JTBD） | 1）把有验收标准的多步骤目标交给团队，交付时知道每条标准是**跑了/执行了/看了代码**还是仅推断；2）多个 Agent 不互相踩文件、不无限等，随时知道谁在做什么、卡在哪、需要我拍板什么；3）代码、凭据、运行记录留在本机并能回放；4）把不同厂商的强项放在同一目标下，允许用另一名数字员工/另一模型核对执行者。 | 外部证据：信任/核对行为、多模型使用[[E01]](#e01)[[E03]](#e03)；JTBD 与 Janus 的对应是推断（I） |
| 今天怎么解决 | 手工多终端 + git worktree；Claude Code Agent Teams 或 dynamic workflows；Codex app（worktree/并行线程/Automations）；Cursor/Grok Build `/multitask`/Cloud Agents；Antigravity `/swarm`/Remote Agents；GitHub Agent HQ/Copilot；Orca；Conductor；自己写脚本或框架。 | 外部证据：各官方文档/产品页[[E04]](#e04)–[[E27]](#e27)；Stack Overflow 编排工具数据[[E01]](#e01) |
| 核心痛点 | ①**协调与成本**：Claude Code 官方说 Agent Teams 显著更耗 token、建议 3–5 人、有协调开销；dynamic workflows 也提示一次运行可能明显更耗 token；Antigravity 说每个 worker 都是独立 Agent、swarm 消耗配额快得多；Grok Bot 按周池、不能选模型[[E04]](#e04)[[E05]](#e05)[[E06]](#e06)[[E15]](#e15)[[E29]](#e29)。②**文件冲突与审阅/合并**：Claude Code 文档警告两个 teammate 改同一文件会互相覆盖；Codex worktree 有 detached HEAD/清理/分支占用限制；Conductor/Orca 的卖点就是隔离、diff、review、merge；GitHub Mission Control 指南把审阅日志/改动文件/测试作为重点[[E04]](#e04)[[E08]](#e08)[[E22]](#e22)[[E23]](#e23)[[E25]](#e25)。③**信任与核对**：仅 6.6% 信任 AI 重要决定、48% 容易核对时才信任；76% 本地运行验证；OpenAI dots 官方也写「一次完成 run 本身并不能确认结果达成或交付」；Claude Code 文档承认 lead 可能在任务未完成时提前结束；GitHub 说仍要人决定结果是否有效[[E01]](#e01)[[E31]](#e31)[[E04]](#e04)[[E03]](#e03)。④**工具碎片化**：75% 每周用 2–5 个 AI 产品、三分之二一年换过工具、输出质量是首要换工具原因；61% Copilot 用户多模型[[E01]](#e01)[[E03]](#e03)。⑤**数据与成本控制**：13% 因隐私/安全避免 AI、54% 希望个人掌控 AI 记忆；Grok Bot 要求云存储；Claude Cowork 云中继续；用户自带订阅/API 时费用自付[[E01]](#e01)[[E29]](#e29)[[E32]](#e32)。⑥**平台限制**：Codex app 已有 Windows（03-04）、Orca 跨平台，而 Janus 仅 macOS Apple Silicon[[E07]](#e07)[[E23]](#e23)[[I1]](#i1)。 | 外部证据（①②③④⑤部分）来自官方文档/调查；②中的具体体验是竞品自述与文档；⑥是外部事实。最终哪些痛点最影响选择、Janus 能否解决，是推断/假设 |
| 与 Janus 的匹配 | Janus 的本地 worktree、验收标准+证据方法、独立验证、交付卡、事件回放、六种 Agent 混编、手机跟进/解卡，直接对应上述 1–4；缺口是**独立验证仍可选、负责人看不到模型、没有验证覆盖的度量/策略**，以及没有可复用的团队打法、没有专门的变更审阅入口。 | 内部依据[[I1]](#i1)[[I5]](#i5)[[I9]](#i9)；推断（I） |

#### P2：一人多线程、把承诺和上下文交给 AI 的创业者、产品/市场/运营负责人、独立顾问

| 项 | 内容 | 证据状态 |
| --- | --- | --- |
| 具体角色 | 创业者/一人公司、产品经理、市场/运营负责人、独立顾问/自由职业者、需要同时推进多条工作线并管理多人协作的小团队管理者；不一定要写代码，但会用 AI 起草、记录、跟进，也会把一些事交给编码 Agent/团队。 | 内部种子用户招募第二类「事情多到记不住的人」与「两种都是」[[I3]](#i3)；外部竞品定位（ChatGPT dots、Claude Cowork、Grok Bot 非工程场景）佐证存在[[E28]](#e28)[[E30]](#e30)[[E32]](#e32)；具体人群切分是推断（I） |
| 典型场景 | 同时跟进多条工作线；在会议、聊天、邮件、Agent 会话里答应别人的事/别人等自己的事/有截止日期的事；随口说过的偏好、项目背景和做事方式需要反复重述；希望每天一份简报知道变化与今日要处理什么；想把某件事直接交给团队/对话并追踪，而不是手动复制到另一个工具。 | 外部证据：62.5% 用通用聊天、55% 每日用 AI ≥2 小时、54% 要个人控制记忆、14% 拒绝保留记忆[[E01]](#e01)；ChatGPT dots 的 tasks/memory 与 Claude Cowork 定时任务/手机接续说明「记忆+定时+后台代理」需求被大厂验证[[E30]](#e30)[[E31]](#e31)[[E32]](#e32)[[E33]](#e33)。具体场景是推断 |
| 要完成的任务（JTBD） | 1）不漏掉答应别人的事与截止时间；2）把散在文件夹、Agent 会话、系统通知、日历/提醒/备忘录、GitHub/Gmail/Notion 的信息沉淀成一份**有出处、我可改**的个人 Wiki；3）每日简报与跟进变化；4）把该做的事写成目标，经我确认后派给合适的团队/对话，并收到团队提问/审批/交付；5）让 Agent 记得我的做事方式和偏好而不用每次重复（且我能关掉/能看带了哪几条）。 | 外部证据：工具使用/记忆控制态度；竞品功能证明能力被需要[[E01]](#e01)[[E30]](#e30)[[E31]](#e31)[[E32]](#e32)；内部依据：README 管家/跟进/Wiki/转交/「关于你」[[I1]](#i1)[[I6]](#i6)；JTBD 与 Janus 功能映射是推断（I） |
| 今天怎么解决 | ChatGPT（记忆、dots 常驻代理、background agents、可创建 Codex 任务、计划任务）；Claude（记忆、Cowork 并入后的定时/云中继续、插件子代理）；Grok Bot（云端 Bot、记忆、routines）；Apple 日历/提醒事项/备忘录、Notion/Obsidian 手工整理；人类助理；Janus 管家（本地多源 Wiki、跟进、简报、微信、转交团队）。 | 外部证据：竞品官方文档[[E30]](#e30)–[[E34]](#e34)；内部依据[[I1]](#i1)[[I6]](#i6) |
| 核心痛点 | ①上下文散在 2–5 个 AI 产品与本地工具，记忆不互通；换渠道/换产品就丢；②担心记忆不可控：54% 要个人控制、14% 拒绝保留、13% 因隐私/安全避免 AI；③云端助手读不到本机 Claude Code/Codex/Pi 的会话、本机通知、Apple 应用与本地文件夹；④通用助手不能把「答应的事」在本地受控地派给一个跨厂商编码团队并接住团队的提问/审批/交付；⑤承诺/跟进靠人脑，容易漏；⑥国内用户还要在微信里完成「随口说→确认派出→回答团队问题」，海外产品没有微信入口。 | 外部证据：外部调查数字与竞品限制（如 dots 的连接分开、手机网页不支持、Texting 仅 US/CA/MX、云存储要求）[[E01]](#e01)[[E30]](#e30)[[E29]](#e29)；③–⑥部分是推断/假设（H6/H7） |
| 与 Janus 的匹配 | Janus 管家已经具备本地多源读取、用户可改 Wiki、出处、版本/撤销、跟进、简报、微信、目标草稿+确认派出、团队消息编号回复、关于你、资源库 Skill/MCP、Shell 与文件夹收拾[[I1]](#i1)[[I6]](#i6)。差异是与「团队交付」相连，而不是另一个聊天产品。**现存缺口不在「有没有管家功能」，而在激活与信任：授权范围/首次价值/隐私解释、外部信息源覆盖（如 Slack/Linear/Jira 原生连接）、中文市场的获客与留存验证；这些是运营/验证问题，不把已有功能当新机会。** | 内部依据[[I1]](#i1)[[I6]](#i6)；缺口判断为推断（I） |

### 3.3 次要用户群与不优先人群

| 客群 | 是否服务 / 场景与任务 | 为什么次要或暂不优先 | 证据状态 |
| --- | --- | --- | --- |
| **2–10 人小团队技术负责人** | 希望共享团队规范、审批、审计、按席位/团队统一计费；竞品已直接服务：GitHub Agent HQ 组织/企业控制面、Grok Bot Team/Enterprise、Claude Cowork Team $20/座/月、Devin Teams $80/月最低、Copilot Pro+/Max[[E18]](#e18)[[E20]](#e20)[[E28]](#e28)[[E32]](#e32)[[E36]](#e36)。 | Janus 是单机单用户，不提供多用户/共享工作区或团队审计；强行做多人 SaaS 与既定边界冲突。可作为「团队里每人各自用 Janus + 共享模板/导出」的中期方向，但不是近期首要用户。 | 外部证据（竞品面向团队）；Janus 边界为内部事实[[I1]](#i1)[[I4]](#i4)；小团队付费意愿为假设（H9） |
| **安全/隐私敏感的个人或小团队** | 不希望把源码、凭据、运行记录交给第三方云；希望本地审计与删除控制。 | 本地优先能降低云端暴露，但 Janus **没有操作系统级沙箱**，Agent 看到用户目录镜像（默认只挡部分路径），不能当作合规/隔离方案；适合「偏好本地控制」而非「强安全认证」人群。 | 外部证据：13% 因隐私/安全避免 AI、54% 要个人控制[[E01]](#e01)；Grok Bot 需云存储、Cowork 云中继续[[E29]](#e29)[[E32]](#e32)；Janus 限制为内部事实[[I1]](#i1)[[I4]](#i4)；合规需求为假设 |
| **AI 工程 / 研究团队** | 对比不同 Agent/模型/编排策略，需要统一事件、用量与证据口径；可作为设计伙伴/早期采用者。 | 人数小众，预算和决策链复杂；更可能自建或使用框架。不作为首要人群，但适合邀请做设计伙伴和案例共创。 | 外部证据：75% 每周用 2–5 个 AI 产品、61% Copilot 用户多模型[[E01]](#e01)[[E03]](#e03)；判断（J） |
| **不优先：大型企业统一采购、完全非技术的新手、仅 Windows/Linux 用户、不愿授权文件夹/通知/模型接口的人** | 大型企业要 SSO/SCIM/合规认证/多租户（竞品已有）；非技术新手需要零配置与无代码门槛（Janus 仍要接 Agent/Key）；Windows/Linux 与 Janus Apple Silicon macOS 范围不符；不愿授权的人无法获得 Janus 的本地上下文价值。 | 与当前产品边界、安装摩擦和平台范围不匹配；不要用营销误伤这些预期。 | 内部事实[[I1]](#i1)[[I4]](#i4)；推断（I） |

### 3.4 待验证假设（H）与如何补证据

| 编号 | 假设 | 影响什么决定 | 现有证据缺口 | 怎样验证（不编造结果） |
| --- | --- | --- | --- | --- |
| H1 | 对 P1 来说，「代码/凭据/会话留在本机、可本地回放」是选择 Janus 的真实理由，而不仅是不在意云端的次选 | 定位、渠道、销售话术；是否继续本地优先 | 无 Janus 用户访谈；调查只给隐私/记忆控制态度，不等于愿意为本地牺牲云便利 | 12 次 P1 访谈（最近一次多 Agent 任务、为何选/不选云、愿意放弃什么）；3 个设计伙伴真实项目试用 |
| H2 | P1 真的需要**跨厂商混编**（Claude Code 带队、Codex 写、Grok/其他验证），不是只用一个最强模型；多模型/换模型验证能提升结果 | 是否继续投资多 Agent 适配/验证；话术是否主打跨厂商 | 调查显示多工具/多模型使用（75%/61%），但未证明同一目标内混编是刚需 | 访谈排序；观察设计伙伴的角色配置与跨 Agent 验证使用；对比单 Agent vs 混编结果 |
| H3 | 让用户显式开启独立的跨 Agent/跨模型验证，并强化证据交付，能提高首次验收通过率、减少交付后 7 天返工，且额外成本/时延可接受 | O1 是否做、默认策略与范围 | 内部基线仅 63% 有文件改动子任务安排独立验证（2026-11-19 ADR）；无当前覆盖率/返工基线；无用户对验证成本容忍度 | 先测基线；设计伙伴 A/B（启用验证 vs 现状）；误报/驳回率；访谈；不默认强制 |
| H4 | 重复性工作值得复用「团队打法/编排模板」：能缩短创建→第一次编排接受的时间、提高首交付成功率，且用户会修改而非照抄 | O2 是否做、模板粒度与入口 | 外部有 dynamic workflows/Orca/GitHub 的复用趋势；Janus 无模板使用数据；不清楚哪些任务重复率最高 | 设计伙伴列出重复任务清单（发布检查/审阅/迁移/调研）；试点 2–3 个模板；观察使用率、修改率、结果 |
| H5 | P1 会使用「本地跨模型变更审阅」入口审 PR/分支 diff；多模型/多审阅镜头比单模型更能发现有效问题，误报和成本可接受 | O3 是否做、先做本地 diff 还是 PR 集成 | 外部显示 PR 审阅量和 AI review 有用性；无 Janus 用户审阅需求数据；无准确率基线 | 用真实 PR/diff 做盲评：单模型 vs 多模型多镜头；邀请维护者评审发现/误报；设计伙伴试点 |
| H6 | P2 愿意授权管家读取本机其他 Agent 会话、通知、Apple 应用、连接账号，并据此派活；授权摩擦与隐私担忧不阻碍首次价值 | P2 是否作为首要人群、引导与授权设计 | 调查只给对 AI 记忆的态度（54% 要个人控制）；无中文用户授权率/漏斗 | 种子用户 onboarding 漏斗（经同意）：授权项选择、首次 Wiki/跟进/派活；访谈「什么让你敢/不敢授权」 |
| H7 | 中文市场 + 微信入口是有效的差异化与留存因素（相比海外 ChatGPT dots/Cowork 无微信） | 获客渠道、是否继续投入微信/中文市场 | 没有中文用户样本；无微信使用留存数据；对手也可能在未来进入 | 种子用户 cohort：微信连接率、微信发消息/派活比例、7/30 天留存；访谈；不假设整体规模 |
| H8 | macOS Apple Silicon + macOS 15+ 在验证期不构成致命限制；若限制显著，是否值得投入 Windows/Linux | 是否/何时跨平台 | Orca 跨平台、Codex app 有 Windows、Claude Code 跨平台[[E07]](#e07)[[E23]](#e23)；无 Janus 潜在用户设备分布 | 报名/访谈的设备与系统分布；Windows/Linux 用户流失原因；不把跨平台当近期默认 |
| H9 | 存在可持续的商业模式（如付费支持/托管/团队版/增值服务），而不仅靠 MIT 免费 + 自带账号 | 长期投入与商业化 | Janus 目前 MIT 免费、无付费数据；用户没被问过付费 | 访谈价格敏感度与支付意愿；不编造付费率；先做设计伙伴/支持意向 |

<a id="positioning"></a>
## 4. 定位差异

### 4.1 定位陈述

**Janus 是给一个人的本地 Agent 工作空间：把你在用的不同厂商编码 Agent 组成一支对目标负责、按验收标准拿证据交付的团队，并配一个能读本机上下文、记跟进、把事转入团队的个人管家。**

它不是「云端常驻同事」、不是「更多的 Agent」、也不是「企业多用户 SaaS」。和竞品相比，最清楚的三个支撑点是：**本地数据边界、跨厂商角色级混编（可让另一名数字员工/模型验证）、逐条证据+独立验证+事件回放的可核对交付**；管家的本地多源上下文与微信入口是面向 P2 与中文市场的第二支撑。

### 4.2 七个决策维度对比

坐标与标记说明：`●` 强/明确具备；`◐` 部分/需要配置或有限制；`○` 不具备或不是核心；`?` 公开材料未说明（未确认）。所有判断依据 2026-12-18 访问的官方文档，详见各节来源；这是定性对照（J），不是评分量表。

| 产品 | D1 运行/数据边界 | D2 Agent 来源与混编 | D3 任务组织/协作通道 | D4 验证/证据/审计 | D5 人的介入面 | D6 个人上下文/跨场景记忆 | D7 费用模式 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **Janus** | ● 本地 macOS Apple Silicon；数据在 `~/.janus`，不用账号；服务仅本机/配对手机（局域网/Tailscale）；不默认云常驻[[I1]](#i1)[[I4]](#i4) | ● 六种 Agent 可混编；不同数字员工可绑不同 Agent/模型；验证者可由另一名数字员工/模型担任（需用户配置）[[I1]](#i1)[[I2]](#i2)[[I9]](#i9) | ● 负责人 `/goal` + 看板结构化子任务；验收标准、依赖、`owns` 归属、越界检测、每任务 worktree、交付/验收合回[[I1]](#i1)[[I5]](#i5) | ● 每条验收标准给证据来源（测试/命令/检视/推理/未核实）；独立验证可判 approved/rejected/inconclusive；Janus 痕迹核对 `traceGaps`；交付卡分「实际验证」与「只是说法」；事件可回放；未验证是轻提醒[[I1]](#i1)[[I5]](#i5)[[I9]](#i9) | ● 单一收件箱汇总所有团队的审批、提问、待验收交付；手机 Web 只做收件箱、任务和新建任务（跟进/解卡），不含管家页和派活确认（验收/设置/值班/Artifact 留 Mac）；管家在微信里可对话、确认派出草稿（回复「派1」）、回复团队编号问题[[I1]](#i1)[[I10]](#i10) | ● 管家读本地文件夹、Claude Code/Codex/Pi 及 Janus 会话中用户说的话、系统通知、日历/提醒/备忘录、GitHub/Gmail/Notion（只读）、远程 MCP；有出处可改 Wiki、跟进、简报、关于你；团队记忆带依据/版本[[I1]](#i1)[[I6]](#i6) | MIT 免费；自带 Agent 订阅/API；有 token/费用/上下文用量账本与显示，但无预算/时长上限[[I1]](#i1)[[I8]](#i8) |
| **Claude Code Agent Teams / dynamic workflows** | ◐ 本地终端为主；workflows 也有云会话可恢复；以 Claude 生态为主[[E04]](#e04)[[E05]](#e05) | ○ 仅 Claude 模型[[E04]](#e04)[[E05]](#e05) | ◐ lead + teammates、共享任务列表、直接消息/mailbox；动态工作流由 JS 脚本编排可保存/插件分发；实验性、默认关闭；一个会话一个团队、无嵌套、lead 固定[[E04]](#e04)[[E05]](#e05)[[E06]](#e06) | ◐ hooks 质量门、lead 综合、workflows 对抗审查/自检并过滤未证实 claim；无逐条验收标准证据账本；已知恢复/状态滞后限制[[E04]](#e04)[[E05]](#e05)[[E06]](#e06) | ◐ 终端/桌面 Code/IDE/Remote Control 等；workflows 可在 `/workflows` 看阶段/暂停/停止/重跑[[E04]](#e04)[[E05]](#e05) | ◐ CLAUDE.md、项目/用户 subagent、skills、跨会话消息；单产品内记忆与上下文[[E04]](#e04)[[E05]](#e05) | Claude Free/Pro/Max/Team/Enterprise 或 API/云厂商；Agent Teams 需显式开启；workflows 按计划开放（Pro 需开启）[[E04]](#e04)[[E05]](#e05)[[E06]](#e06) |
| **OpenAI Codex app** | ◐ macOS + Windows 本地，支持远程开发环境/云任务；工作树留在项目所在电脑或远程环境[[E07]](#e07)[[E08]](#e08) | ○ OpenAI/Codex 模型与技能[[E07]](#e07) | ◐ 多个按项目组织的线程、并行工作流、worktrees、Handoff、Automations 后台工作树、Skills[[E07]](#e07)[[E08]](#e08) | ◐ diff 审阅、评论、编辑器打开；无独立验证角色/逐条验收证据记录；人类审阅[[E07]](#e07)[[E08]](#e08) | ◐ 桌面 app + 手机控制已连接电脑（不能只靠手机跑 worktree）[[E07]](#e07)[[E08]](#e08) | ◐ Codex 记忆/AGENTS.md/skills/线程上下文；单产品；ChatGPT dots 可委托 Codex 任务[[E07]](#e07)[[E30]](#e30) | 含于 ChatGPT 订阅（Plus/Pro/Business/Enterprise/Edu；限时向 Free/Go 开放；期间付费计划限额翻倍）；用量含在订阅，可购额外 credits[[E07]](#e07) |
| **Grok Build（原 Cursor）** | ◐ 本地 IDE/Agents Window + 隔离 Cloud Agents VM；不依赖本机联网[[E09]](#e09)[[E12]](#e12)[[E13]](#e13) | ◐ 多模型（OpenAI/Anthropic/Gemini/SpaceXAI/Cursor），但同一产品/供应商生态；不是用户自带任意第三方 Agent 混编[[E09]](#e09) | ◐ Agents Window、`/multitask` 异步子代理、worktrees、多目录 workspace、Multiplayer agents/团队服务账号；Slack/Teams/GitHub 入口[[E11]](#e11)[[E12]](#e12) | ◐ 代码审阅/PR review、diff；Cloud Agents 可跑测试/浏览器/演示；无公开的逐条验收证据/独立验证者契约[[E12]](#e12)[[E13]](#e13) | ◐ IDE/桌面/web/手机、Slack/Teams、GitHub PR；支持语音、Live Apps、Agent SDK[[E09]](#e09)[[E12]](#e12) | ◐ 项目/仓库上下文、Rules/MCP 等单产品记忆；无证据显示读取本机其他 Agent 会话或系统通知 | 订阅 + usage/credits；Cloud Agents 按模型费率另计，首用要求 spend limit；Cloud Agents 不含 Free/Plus[[E13]](#e13) |
| **Google Antigravity** | ◐ 本地 App/CLI/IDE + Google 托管云 Remote Agents（关浏览器继续；默认 Turbo 免审批，也可 Request Review）[[E15]](#e15)[[E16]](#e16)[[E17]](#e17) | ○ Google Gemini 模型；同生态内可请求换模型，不是第三方 Agent 混编[[E15]](#e15)[[E17]](#e17) | ◐ `/swarm`：coordinator、workers、verifier（每 2–4 worker 配一个）、monitor；公开留言板、worker 不私聊；共享工作区或独立副本[[E15]](#e15) | ◐ verifier 读 diff/跑测试并把问题发回作者；monitor 解决全员沉默；成员状态 Active/Waiting/Killed；无逐条验收证据账本/用户自定义证据来源[[E15]](#e15) | ◐ App/CLI/Remote web；审批在 App/CLI（Alt+J 等）；Remote Agents 从 web/App/CLI 发起[[E15]](#e15)[[E16]](#e16) | ○ 单产品上下文；无个人跨场景管家/本地会话读取证据[[E15]](#e15) | Google AI Pro/Ultra/Team/Workspace 配额；swarm 消耗更快，耗尽暂停不自动重启；Remote 不含免费/Plus/GE Cloud[[E15]](#e15)[[E16]](#e16) |
| **GitHub Agent HQ / Copilot** | ○ 云端平台 + PR/issue/云 Agent；可从本地 CLI/IDE 接续，但以 GitHub 仓库为中心[[E18]](#e18)[[E19]](#e19)[[E21]](#e21) | ◐ 平台支持多厂商（Copilot、Claude Code、Codex、自定义 agents），但每个会话通常一个 Agent；不是本地团队多角色自由混编[[E18]](#e18)[[E21]](#e21) | ◐ issue/PR 分派、Mission Control/Agents 标签、并行会话、draft PR、PR 比较、custom agents、Automations、organization policies[[E18]](#e18)[[E19]](#e19)[[E20]](#e20)[[E21]](#e21)[[E22]](#e22) | ◐ PR review、checks、实时日志、运行中 steering、企业级 agent session 审计/用量；无按任务验收标准的证据来源分级/独立验证角色[[E18]](#e18)[[E20]](#e20)[[E22]](#e22) | ◐ github.com、VS Code、GitHub Mobile、CLI、后续 Slack 等；组织策略/审计[[E18]](#e18)[[E21]](#e21) | ◐ 仓库级 AGENTS.md/custom agents/skills/MCP/组织策略；个人跨场景本地记忆不在核心[[E18]](#e18)[[E19]](#e19) | Copilot Free/Pro $10/Pro+ $39/Max $100；AI credits $0.01；第三方 Agent 在 Pro 起含（2026-02 预览时是 Pro+/Enterprise，计划演进以当前页为准）[[E18]](#e18)[[E21]](#e21) |
| **Orca** | ◐ macOS/Windows/Linux 本地 + Remote servers/SSH/云 VM；MIT 开源[[E23]](#e23)[[E24]](#e24) | ● 27 种支持的 Agent（Claude Code、Codex、Grok、Gemini、Cursor、Copilot、OpenCode、Amp 等），可带自己的订阅；并行各 worktree[[E23]](#e23)[[E24]](#e24) | ◐ 并行 worktrees；coordinator agents 拉起 worker agents；Slack/Linear/GitHub 机器人、webhooks 触发；[[E23]](#e23)[[E24]](#e24) | ◐ diff/逐行注释反馈、draft commits/PR、GitHub/Linear 集成、failing checks 回给 Agent；无公开的逐条验收标准证据/独立验证角色/事件回放[[E24]](#e24) | ● 桌面/手机伴侣（iOS/Android）+ Slack/Linear/GitHub/Gmail/Calendar/Sentry/Vercel/Notion/webhooks + CLI[[E23]](#e23)[[E24]](#e24) | ◐ 插件、自动化、browser、Markdown 机器人记忆（仓库页）、用量追踪；不是本地多源个人 Wiki/跟进管家[[E23]](#e23)[[E24]](#e24) | MIT 开源免费；自带 Agent/API/远程主机费用另付；另 linked Enterprise 页[[E23]](#e23) |
| **Conductor** | ◐ macOS 本地 workspace；Cloud 服务将关停（迁移到本地/导出）[[E25]](#e25)[[E26]](#e26)[[E27]](#e27) | ◐ Claude Code、Codex、Cursor、OpenCode、Muse Code、Antigravity 并行[[E25]](#e25) | ◐ 每个任务独立 workspace、分支、文件、终端、diff、review 路径；并行 Agent；workflow、checks、agent modes、API[[E25]](#e25) | ◐ diff viewer、checks、review diff、开 PR、合并、归档；无逐条验收证据/独立验证/事件回放公开描述[[E25]](#e25) | ◐ Mac app + API；云关闭后本地为主[[E25]](#e25)[[E26]](#e26) | ○ 公开文档未把个人上下文/记忆作为核心能力[[E25]](#e25) | 文档未列价格；被 Meta 收购，产品照常、云服务关闭[[E26]](#e26)[[E27]](#e27) |
| **Grok Bot** | ○ 云端；每个账号一台持续共享云电脑（所有 Bot 共享文件/浏览器会话/登录）；需要云存储，不支持 Legacy Privacy Mode[[E28]](#e28)[[E29]](#e29) | ○ 使用 xAI 模型，不能选模型（无 model picker）；Bot 可互转交/求助[[E28]](#e28)[[E29]](#e29) | ◐ 持久具名 Bot；群聊/团队频道；Slack/Teams/Meet/Zoom；Team Bots；Marketplace 角色 Bot（销售/招聘/财务/故障复现/Chief of Staff）[[E28]](#e28)[[E29]](#e29) | ◐ 敏感动作审批、Vault/Secure Form；官方 Auto-review/审批按风险；无独立验证者/逐条证据账本公开描述；共享电脑非安全边界[[E28]](#e28)[[E29]](#e29) | ● Slack/Teams/会议/桌面 app；Bot 团队内部可见步骤；审批卡[[E28]](#e28) | ◐ 每 Bot 角色记忆 + 少量共享 profile 事实；Skills/Routines；不是本机多源个人 Wiki[[E29]](#e29) | 包含在 Premium/Super/Ultra 与 teams/enterprises（页面未列价格）；按 Grok Build 计划/周用量池，可设 on-demand cap[[E28]](#e28)[[E29]](#e29) |
| **ChatGPT dots** | ○ 云端常驻、有自己的电脑/浏览器；设备关机仍可工作；本机访问需连接且 ChatGPT app 在线[[E30]](#e30)[[E31]](#e31) | ○ OpenAI 模型（GPT-6.1 Terra 等）；可委派 ChatGPT/Codex 任务；不是用户自带多厂商 Agent 混编[[E30]](#e30) | ◐ 个人 dot + 并行 background agents；可创建 ChatGPT/Codex 任务；cloud threads；用户需检查结果（文档承认完成 run 不等于确认结果）[[E30]](#e30)[[E31]](#e31) | ◐ 权限/审批检查；proactive research 不发消息/不改 app；无独立验证者/逐条验收证据；doc 明确完成 run 不等于达成/交付[[E30]](#e30)[[E31]](#e31) | ● ChatGPT/Slack/电话/短信；手机网页不支持；短信 beta 仅 US/CA/MX；换渠道保留记忆[[E30]](#e30) | ● 对话记忆 + ChatGPT 记忆 + dot 自己的笔记跨渠道；可读历史 ChatGPT 对话；固定计划任务；笔记与 ChatGPT 记忆分开[[E30]](#e30)[[E31]](#e31) | Pro 100/200/500、Plus 逐步开放、Business/Enterprise/Edu/Healthcare；2026-11-18 起 Enterprise 默认开启除非退出；用量限制适用；Pro/Business Premium dot 对话不占 ChatGPT 额度，委派任务占[[E30]](#e30) |
| **Claude Cowork（并入 Claude）** | ◐ 桌面/网页/手机；桌面可访问本地文件夹/应用；任务可在云端关笔记本继续（企业 opt in）[[E32]](#e32)[[E34]](#e34) | ○ Claude 模型/子代理/插件（skills/tools/sub-agents）；单厂商[[E32]](#e32) | ◐ 把多步工作交给 Claude；插件打包角色（法律/财务等）；定时任意频率无人值守；内置浏览器[[E32]](#e32)[[E33]](#e33) | ◐ 删除需审批；用户可看每步并重定向；无独立验证者/逐条证据账本公开描述[[E32]](#e32)[[E34]](#e34) | ● 桌面/网页/手机/Chrome 侧栏；Slack 插件；管理员控制/审计/OpenTelemetry（Team/Enterprise）[[E32]](#e32)[[E34]](#e34) | ◐ Claude 记忆/Conversation/项目上下文；Cowork 产品页未列独立 memory 功能；与 Chat 合并后共享 Claude 体验[[E32]](#e32)[[E33]](#e33) | Pro $17/月年付（$200 一次性）或 $20 月付；Max $100；Ultra $200；Team $20/座/月（2–150）；Enterprise；额度比 Chat 消耗更快[[E32]](#e32) |

### 4.3 真正影响选择的差异与可持续性

| 差异 | 是否真正影响选择（依据） | 可持续性判断 | 容易被复制/只是宣称的部分 |
| --- | --- | --- | --- |
| **1. 本地数据边界（`~/.janus`、无账号、服务只本机/配对设备）** | 是，对隐私敏感/不愿把源码凭据交给云的个人与小团队；外部：54% 要个人控制记忆、13% 因隐私/安全避免 AI、Grok Bot 明确要云存储且不支 Legacy Privacy Mode[[E01]](#e01)[[E29]](#e29)。但多数开发者也会用云端便利（Claude/Codex/Cursor 云功能）[[E07]](#e07)[[E13]](#e13)。 | **中等偏强，但不是独占。** Orca/Conductor/Codex app/Claude Code 都能本地运行；Janus 的独占性只在「本地 + 跨厂商团队 + 证据 + 管家」的组合与「默认不云常驻」的取舍；跨平台竞品可复制本地模式。 | 「本地所以更安全」是宣称风险：Janus 无 OS 级沙箱，Agent 能看到用户目录镜像[[I4]](#i4)；不能当合规/隔离卖点。 |
| **2. 跨厂商角色级混编（六种 Agent 混在一个团队，独立验证可换另一名员工/Agent/模型）** | 是，对已在用 2–5 个 AI 工具、想用不同模型强项并互相核对的 P1；外部：75% 每周用 2–5 个 AI 产品、61% Copilot 用户多模型、63% Copilot 月活用过 agentic[[E01]](#e01)[[E03]](#e03)。单厂商内置团队无法混；Agent HQ 多厂商在平台层但每个会话一个 Agent、云/PR 中心；Orca/Conductor 支持多 CLI 并行但公开材料不以跨模型验收证据为核心。 | **中等偏强，1–2 年窗口。** 跨厂商进程编排、角色权限、证据格式、团队记忆与多模型验证的组合需要架构与产品投入；但 Orca 已支持 27 个 Agent、Agent HQ 已接入多家，单点很快被追平。 | 「支持很多模型/Agent」本身不是差异化（Cursor/Grok Build 多模型、Orca 27 种）；「负责人/验证者/多 Agent」标签也是宣称，必须用可核对的交付质量证明。 |
| **3. 可核对交付（验收标准×证据来源×独立验证×痕迹核对×事件回放×交付卡）** | 是，直接击中信任赤字：仅 6.6% 信任重要决定、48% 易核对才信任、76% 本地验证、64% 对比代码库；OpenAI dots 文档承认完成 run 不等于确认结果；Claude Code 文档承认 lead 可能提前结束；GitHub 说仍要人决定。[[E01]](#e01)[[E31]](#e31)[[E04]](#e04)[[E03]](#e03) 内部：Janus 已有 `verifies`、证据方法、交付卡、`traceGaps`、事件回放与交付前提醒/保留未完成结果[[I1]](#i1)[[I5]](#i5)[[I9]](#i9)。 | **架构上较难快速复制，功能上 1–2 年会趋同。** 事件日志+证据分类+回放+本地 worktree 合并是深数据模型，比单个「verify」按钮难复制；但 Antigravity 的 verifier+公开板、Claude 的 workflows 对抗审查/自检、GitHub PR checks、Orca/Conductor diff review 已在逼近。真正的护城河是**用户用真实交付验证过它减少返工**，不是功能清单。 | 「有验证者」「有 diff review」「有 hooks」都只是宣称/标配；Janus 若把独立验证保持可选且不度量，用户感知不到差异，反而会被大厂免费包含。见 O1。 |
| **4. 从个人本机上下文到团队任务的闭环（管家读本机多源→Wiki/跟进→草稿→确认派给团队→团队消息回微信）** | 是，对 P2 与中文市场：外面有 2–5 个 AI 工具与散落承诺（75%/63% 通用聊天/54% 要个人控制记忆）[[E01]](#e01)；ChatGPT dots 与 Claude Cowork 已验证「常驻记忆+定时+后台代理」需求[[E30]](#e30)–[[E33]](#e33)；但它们读不全本机 Claude Code/Codex/Pi 会话、系统通知、Apple 应用，且无微信，Janus 管家可以直接读并连到本地编码团队。内部种子用户第二类明确是「事情多到记不住的人」[[I3]](#i3)。 | **结构性部分较可持续（本机多源+本地数据+微信/中文场景），但外围会被逼近。** 云厂商原则上看不到用户本机其他终端 Agent 记录与系统通知；但 ChatGPT桌面/Claude Cowork 桌面端可读本地文件夹/应用，OS 级助手未来可授权更多，Orca 等本地工作台也可加记忆/连接器。微信入口和中文市场是区域差异化，不是全球护城河。 | 「有记忆/有每日简报/有跟进/有定时」都可复制且大厂已有；「微信接入」在中国是差异但也会被复制；不要把已实现的管家功能当未来机会。 |
| **5. 人的介入面：单一收件箱 + 手机/Tailscale + 微信** | 是，对离机时不想卡住任务的 P1/P2：GitHub Mission Control/Copilot、Codex app 手机、Cursor/Grok Build 手机/Slack、Orca 手机/Slack、ChatGPT dots 手机/Slack 都在做「一个地方看/批准/接管」[[E18]](#e18)[[E08]](#e08)[[E12]](#e12)[[E23]](#e23)[[E30]](#e30)；Janus 把审批/提问/交付汇进一个收件箱并覆盖多团队，加上微信管家，体验连贯。 | **易复制。** 大平台已有类似能力；Janus 手机端刻意只做跟进/解卡（ADR 20261129），是取舍而非领先；验收/证据在手机上不了[[I10]](#i10)，与竞品「手机可接管/验收」相比是短板。 | 「一个收件箱」「手机可管」容易被复制；不要当核心差异，只作体验支撑。 |
| **6. 成本与可拥有性（MIT 免费 + 自带订阅/API、不标价加价）** | 是，对价格敏感或已有多个订阅的个人/小团队；外部：Orca 也 MIT 免费、OpenCode 开源、Copilot Pro $10 起、Claude/ChatGPT 订阅已覆盖多产品[[E18]](#e18)[[E23]](#e23)[[E38]](#e38)。 | **不是护城河，且是收入风险。** 开源免费可降低试用门槛，但竞争对手 Orca 同样免费且跨平台；Janus 没有付费/商业模式数据，MIT+自带账号也意味着没有持续收入来源。 | 「开源免费」不是独占差异；不要用低价/免费作唯一理由。 |
| **7. 其他：worktree、值班/定时、团队记忆、资源库、Artifact、计划/调度、多模型列表** | 都有用，但**不构成选择差异**：Codex app 有 worktree/Automations/Skills；Orca/Conductor 有 worktree/并行/自动化；Claude Code 有 workflows/skills；Antigravity 有 verifier/monitor；ChatGPT dots/Cowork 有定时/记忆/后台代理；Orca/Conductor 多 Agent[[E04]](#e04)–[[E34]](#e34)。 | **已商品化。** | 所有「我们也有 X」都只是宣称；对外沟通只讲「本地 + 跨厂商 + 可核对交付 + 本机上下文到团队」，不要逐项比拼功能表（Janus 在跨平台、企业治理、云规模、手机验收上反而输）。 |

### 4.4 竞品更强的地方与 Janus 的短板（不可回避）

- **分发与模型质量**：Claude Code 在 2026 调查中 65.5% 编码 Agent 用户使用；Claude dynamic workflows 把可重跑脚本+对抗审查正式 GA；Codex 绑 OpenAI 大订阅生态且支持 macOS+Windows；Grok Build/Cursor 多模型、云 VM、多人协作；Antigravity 绑 Google 配额与 Remote Agents；GitHub 绑全球开发者与 PR 工作流；Orca 跨平台、MIT、27 种 Agent、聊天/远程入口。**Janus 不自己造模型、不造云；优势只能来自组织与信任层。**
- **Janus 自身短板**：仅 macOS Apple Silicon（macOS 15+）；单机单用户；无 OS 沙箱；安装包未经 Apple 证书签名；首次配置仍需用户接 Agent/模型接口（虽可让终端里的 Claude Code/Codex 代为配置）；手机 Web 只做跟进/解卡；验收/设置/值班/Artifact 留 Mac；管家不在对话外主动打扰；没有 token/费用/时长上限（按 ADR 是选择，但也意味着用户可能担心账单；只展示用量，不能阻止）；独立验证可选且负责人看不到模型（跨模型验证需要用户角色配置，不是系统强制）；没有编排模板；没有变更审阅专门入口；品牌/可信度/样本量小；没有收入模式。
- **含义**：不要与云端常驻（Grok Bot/dots/Cowork）比「全自动、随时在线」；不要与企业平台（Agent HQ）比组织治理；不要与 Orca/Conductor 比跨平台/通用工作台广度。要赢在**P1 的本地/跨厂商/证据交付**与**P2 的本机上下文+团队闭环**的窄而深组合，并用可核对指标证明。

<a id="opportunities"></a>
## 5. 三个最值得做的机会

**排序逻辑（判断 J）**：先做**能直接决定 P1 是否信任交付、且能立刻强化 Janus 核心差异**的 O1；再做**能把一次成功变成可重复资产、提升激活与留存**的 O2；再做**复用验证引擎、从高频审阅工作带来新增入口**的 O3。三者不重叠：O1 是团队交付自己的活；O2 是可复用流程资产；O3 是审阅外部变更的新工作流。O1/O3 共用独立验证能力，但用户、数据流、成功指标不同。

### 5.1 O1（首选）：可配置的交付质量门禁与「可核对交付」强化

| 项 | 内容 |
| --- | --- |
| 一句话 | 让用户可在团队里显式开启「改动类交付必须有独立验证」的轻量策略（不默认强制、不要求负责人看到模型），并把证据摘要、验证覆盖、验证结果做成交付页一眼可见、可回放的质量信号。 |
| 针对谁 / 什么场景 | P1：macOS 上把功能/修复/重构/发布交给团队、由 Agent 改文件并需要验收的独立开发者/技术负责人。场景：一个 3–5 个子任务的目标，Claude Code 执行、另一名不同 Agent/模型的数字员工（如「质量」）拿着 diff 核对，交付时用户能在 30 秒内看懂每条验收标准的证据强度与未独立验证项。 |
| 要解决的问题 | 用户不信 Agent 自述、验收成本高；即使有多 Agent 团队，执行者自评偏松、lead 可能提前结束、同一模型自评只是确认；用户需要知道「哪些是真跑过/看过，哪些只是说法」，并让独立验证不只是偶发。 |
| 依据（外部） | ①信任赤字：Stack Overflow 2026：48% 容易核对才信任，仅 6.6% 信任重要决策，12.3% 多数任务不信任，76% 运行本地验证、64% 对比代码库、53% 检查测试/安全、只有 10% 直接用[[E01]](#e01)[[E02]](#e02)。②竞品把验证/审阅做成产品：Antigravity `/swarm` 每 2–4 worker 配 verifier 读 diff 跑测试，monitor 管沉默[[E15]](#e15)；Claude Code Agent Teams 有 `TeammateIdle/TaskCreated/TaskCompleted` 质量门 hooks，但仍是实验特性、默认关闭、已知 lead 可能提前结束[[E04]](#e04)；Claude dynamic workflows 用独立 Agent 对抗审查并在写入报告前过滤未证实 claim，2026-05-28 GA[[E05]](#e05)[[E06]](#e06)；Grok Bot 对敏感动作审批、Auto-review 规则[[E28]](#e28)[[E29]](#e29)；OpenAI dots 官方承认「完成的 run 不等于达成或交付结果」[[E31]](#e31)；GitHub Mission Control 把日志/改动/测试审阅列为重点[[E22]](#e22)。③多模型/多工具普及：75% 每周用 2–5 个 AI 产品、61% Copilot 用户多模型[[E01]](#e01)[[E03]](#e03)。 |
| 依据（内部） | Janus 已有 `verifies` 独立验证（必须由另一名协作者、不能 owns 或 continues）、逐条 `checks` 证据方法与 `verdict`（approved/rejected/inconclusive）、`traceGaps` 痕迹对账、交付卡的「实际验证 vs 只是说法」、交付前对失败/否决的提醒与有未完成结果时等验收再合回[[I1]](#i1)[[I5]](#i5)[[I9]](#i9)；默认团队已含「质量」数字员工，用户可给它绑定与研发不同的 Agent/模型[[I1]](#i1)[[I2]](#i2)。**但** ADR 2026-11-19 明确「确认结果不强制独立验证」，背景基线显示有文件改动的子任务仅约 63% 安排了独立验证；负责人看不到模型，故删除「优先换模型交叉验证」；改了文件但没有独立验证目前只是交付轻提醒，不影响合并[[I9]](#i9)[[I16]](#i16)。ADR 2026-11-19 决策 3/6 与 2026-11-21 不是本机会要推翻的定位边界，但**落地 O1 需要负责人先决定是否修订/补充 ADR 20261119 的用户可选策略**。 |
| 为什么适合 Janus | 这是 Janus 最难被单点复制的组合：六种 Agent 可混编 + 数字员工可绑不同 Agent/模型（用户侧实现跨模型验证，不需要负责人看到模型） + 已有结构化证据与独立验证语义 + 本地事件回放 + worktree/交付卡。不用新建运行时或云端，完全在现有架构内；直接强化「可核对交付」定位。 |
| 现有能力还缺什么 | ①没有团队级「改动类交付要有独立验证」的可选用策略/开关（默认仍由负责人决定；意味着想稳定质量要用户手写共享资料提示，不稳定）；②没有把「验证者用不同 Agent/模型」做成可发现的配置引导或系统核对（当前只在数字员工绑定里，负责人看不到模型；交付也看不到验证者是谁/用什么 Agent）；③改了文件无独立验证只是轻提醒、不影响合并（是否阻断应让用户选，不能系统强制）；④没有验证覆盖率/驳回率/返工率/验证成本的本地度量与交付摘要趋势；⑤没有对验证者走过场的检测（如验证结论没有实际命令/测试证据）。 |
| 待验证假设 | **H3**：显式开启的跨 Agent/模型独立验证 + 更强证据交付，会让首次交付即验收比率上升、交付后 7 天返工率下降（建议目标在测到基线后设：如覆盖率提升到 80%、返工下降 20%，均为假设不是事实），且额外 token/时延可接受、不被大量用户关闭；验证者换模型是否真的比同模型更能发现问题，需要盲评/对照验证，而不是假定。 |
| 粗略投入与风险（J） | **小到中等：约 2–4 人周**（编排器默认/策略规则 + 验证角色/Agent 绑定核对提示 + 交付卡证据摘要/度量 + 可选合并策略；不动验证引擎）。风险：多 Agent token 与时延上升（官方文档明确提示）[[E04]](#e04)[[E06]](#e06)；验证者同质化/走过场；过度驳回让用户烦；需要 ADR 变更与安全边界确认（不新增权限）；先测基线、先做设计伙伴试点，默认仍不强制。 |
| 领先指标 | 改动类子任务独立验证覆盖率；跨 Agent/模型验证占比（由数字员工配置统计，不暴露给负责人）；验证判定 rejected/inconclusive 率与复核后有效率；未独立验证却交付的比例；首次交付即验收率；交付→验收耗时；交付后 7 天返工率；验证 token/时延占 Run 比例；用户开启质量策略的比例/关闭原因。数据：本地事件日志（`orchestration.accepted`、`subtask.succeeded`、`run.delivered`、验证事件）、经同意的设计伙伴指标/访谈。 |
| 成功指标 | 交付后 7 天返工率下降；首次交付即验收率提升；用户访谈中「知道哪些验证过」评分提升；验证成本每交付不超过设定容忍值（基线后定）；无未经用户确认的强制行为。 |
| 判断 | **值得做，排第一。** 它直接回答 2026 年最大的信任瓶颈、把 Janus 已有但未产品化的验证/证据能力变成用户可感知的差异，并与竞品「只加一个 verify 按钮」形成程度差。但必须按 ADR 边界做成**用户可选/模板化**，先修订 ADR 并测基线。 |

### 5.2 O2（第二）：可复用的团队打法与编排模板（从成功 Run 生成可编辑草稿）

| 项 | 内容 |
| --- | --- |
| 一句话 | 把一次成功交付的任务图（角色、子任务、依赖、`owns`、独立验证、验收标准）存为本地模板/打法，用户下次可从模板起草团队目标并修改；模板是给负责人和用户看的建议数据，不是自动执行脚本。 |
| 针对谁 / 什么场景 | P1 中重复做多步骤工作的开发者：每个功能都要「实现 + 测试 + 文档」、迁移/重构、发布前检查、PR/安全审阅、竞品/技术调研；以及 2–10 人小团队共享同一套验收习惯，但 Janus 当前每人本地使用。 |
| 要解决的问题 | 每次 Run 都从零拆解、从零写验收标准，协调开销与 token 成本高；好的团队打法留在某次 Run/某团队的共享资料/记忆里，新项目/新用户无法复用；用户不知道如何把目标切成干净的子任务和验证任务。 |
| 依据（外部） | ①Claude Code dynamic workflows：可保存为 `/` 命令、个人/项目/插件分发，带 `args`，可重跑；官方说「像你每个分支都跑的 review 这类流程，每次运行同一编排」；同时有成本警告与恢复机制[[E05]](#e05)[[E06]](#e06)。②Orca：coordinator agents、automations、bots、Markdown 记忆、插件；Conductor workspace；GitHub Agent HQ custom agents/Automations/Mission Control；Codex app Skills/Automations；Grok Bot Skills/Routines；ChatGPT dots 计划任务；Claude Cowork 定时与插件[[E05]](#e05)–[[E34]](#e34)。③调查：26.2% 用 agents/自动化工作流，编排者中 18.9% 选 Terminal Use（轻量直接编排）[[E01]](#e01)；GitHub 上 Agent 配置文件的仓库提交量更高（新仓库中带 Agent 配置的 8× commits）[[E03]](#e03)。 |
| 依据（内部） | Janus 已有数字员工（角色/指令/模型/权限可复用）、团队记忆（知识，带依据与版本）、共享资料（用户背景）、值班（按 cron/预设醒来）、`orchestration.accepted`（子任务、依赖、`owns`、`verifies`、验收标准的结构化任务图）、事件回放、worktree 合并与交付卡[[I1]](#i1)[[I5]](#i5)。**缺口确认**：README、领域文档与 CHANGELOG 没有「编排模板/任务图模板」；目前只能手工写共享资料或复制提示词；团队记忆是知识不是流程；值班是时间表不是任务图；数字员工是角色不是一次目标的任务结构。 |
| 为什么适合 Janus | 模板是本地数据，不需要云、脚本运行或新权限；可复用已有事件模型与看板校验；能把 Janus 的「角色绑定 + 验收标准 + 独立验证 + worktree」打包成可重复交付；与 Orca/Conductor 的通用工作台相比，Janus 模板可以带验收标准和验证环节，体现可核对交付；与 Claude dynamic workflows 的 JS 脚本相比，Janus 模板是给负责人/用户重排的建议，顺应「负责人 `/goal` 自己拆、用户最终拍板」而不是固定脚本。 |
| 现有能力还缺什么 | ①没有模板数据对象、存储、版本、校验（本地文件或 SQLite 新表）；②没有从成功 Run 提取任务图/角色的「存为模板」入口；③没有创建 Run 时选择/插入模板、让负责人按当前目标调整的 UI/提示；④没有模板的修改率、复用率、结果对比；⑤没有对过期路径/验收标准的检查与「按当前情况调整」提醒；⑥模板不能跨工作区/团队携带或导出为团队 Markdown（若做分享，需注意 ADR 20261126 不做数字员工文件导入；模板与员工导入不同，但分享需另议）。 |
| 待验证假设 | **H4**：重复任务足够常见且值得模板化；模板能缩短创建→第一次 `orchestration.accepted` 的时间、提升首交付成功率/首次验收通过率，且用户会修改而非照抄（修改率可作为健康信号）；模板过期/维护成本低于收益。未知：哪些任务类型重复率最高（先做设计伙伴清单：发布检查、PR/安全审阅、迁移、功能+测试+文档、调研）。 |
| 粗略投入与风险（J） | **中等：约 4–6 人周**（模板模型/存储 + 从一次 Run 提取/编辑 UI + 创建 Run 的建议机制 + 校验与度量；不新建运行时、不执行脚本）。风险：模板过时（路径/验收标准/角色已变）导致负责人照抄错误；模板让编排僵化、质量低于现场拆分；模板库维护/垃圾化；若允许导出含凭据/路径有泄露风险（先做本地、不自动分享/导出 secrets）。缓解：创建时显示「按当前目标调整」、校验工作目录、对模板结果与自由编排做对比、可一键删除/归档。 |
| 领先指标 | 使用模板创建的新 Run 比例；模板数量与 30/60 天仍被使用的比例；从创建 Run 到第一次 `orchestration.accepted` 的中位时间；模板 Run 的首次交付成功率/首次验收率/返工率/成本 vs 非模板；用户修改模板的比例与修改幅度；设计伙伴重复任务清单中愿意用模板的占比。数据：本地事件日志（Run 创建/编排事件）、本地模板表、经同意的设计伙伴访谈。 |
| 成功指标 | 激活（首次团队任务完成率/首个交付耗时）提升；重复任务复用率提升；模板 Run 不降低质量（验收/返工）且成本可控；模板维护负担低（过期模板自动标出、可撤销/删除）。 |
| 判断 | **值得做，排第二。** 市场已有明确复用趋势且与 Janus 结构化事件模型高度契合；它能同时改善激活与留存，也能成为 O1/O3 的载体（例如「改动类交付+独立验证」模板、「安全/性能/测试三镜头 PR 审阅」模板）。风险主要在内容生命周期，先做设计伙伴真实重复任务试点，不先做在线市场。 |

### 5.3 O3（第三）：本地跨模型「变更审阅」入口（PR/diff 的多模型独立审阅与证据报告）

| 项 | 内容 |
| --- | --- |
| 一句话 | 新增一个只读的「审阅变更」入口：读取本地分支/PR diff，让 2–3 名绑定不同 Agent/模型、带不同审阅镜头（安全、性能、测试覆盖、兼容性等）的审阅者独立给出带文件/行号与证据来源的发现，由一个负责人汇总去重排序，生成可评论/可回退的证据报告 Artifact；用户决定是否发到 PR。 |
| 针对谁 / 什么场景 | P1：经常审 PR/别人分支/自己改动、或要合并大量 Agent 产出的开发者、维护者、Tech Lead；场景包括合并 Claude Code/Codex/Cursor 生成的 PR、合并前安全/回归检查、跨模块重构、发布前 diff 审阅、用 LLM 交叉检查「只靠一个模型自评」。 |
| 要解决的问题 | PR/Agent 产出越来越多，审阅成为瓶颈；单模型审阅有盲区且可能自信地漏掉问题；用户需要多角度独立意见并对每条发现核对来源，而不是再多一个聊天回答；同时希望代码留在本机、不经云端代码托管分析。 |
| 依据（外部） | ①审阅负担与高频：GitHub Octoverse 2026 超过 40% PR 由 Agent 首稿开始（3 月 17%，9 月 1.1 亿个，约 6 倍），Agent PR 改多文件比例更高（87% vs 79%），仍要人决定是否有效[[E03]](#e03)。②验证/审阅是主要用例：Claude Code Agent Teams 官方文档把「并行代码审阅」列为强用例（三个 teammate 分安全、性能、测试覆盖审查同一 PR），文档也说 lead 综合发现[[E04]](#e04)；Claude dynamic workflows 官方示例「每个变更文件一个审阅者，合并成排序摘要」并内置 `/deep-research` 对抗式核对[[E05]](#e05)[[E06]](#e06)；Antigravity verifier 读 diff/跑测试[[E15]](#e15)；GitHub Copilot PR review + checks、Mission Control 强调日志/改动/测试[[E18]](#e18)[[E22]](#e22)；Cursor/Grok Build 官网有 code review/PR 集成，Devin Review 开始按用量收费（2026-04-14）[[E09]](#e09)[[E36]](#e36)。③用户态度：AI 对 review 有用 64%，但 48% 易核对才信任、6.6% 信任重要决定、64% 对比代码库、53% 检查测试/安全、只有 10% 直接用[[E01]](#e01)；多模型（61% Copilot 用户）与多工具（75% 每周 2–5 个）已是常态[[E03]](#e03)[[E01]](#e01)。 |
| 依据（内部） | Janus 已有六种 Agent 混编与数字员工角色、`verifies` 独立验证的只读语义（验证者不改文件、核查 diff/文件状态/证据、给 verdict）、逐条证据方法（测试/命令/检视/推理/未核实）、`traceGaps`、本地 worktree/分支（可读本地 diff、不破坏用户目录）、事件回放、Artifact（可呈现报告与表单）、值班（可定时审阅，但非必需）[[I1]](#i1)[[I5]](#i5)。**缺口**：没有「审阅变更」入口/作业类型；没有审阅者角色/镜头模板；没有面向 PR/diff 的结构化发现格式（现有验证 verdict 面向子任务，不是按行/按发现合并的报告）；没有把多审阅者发现去重、排序、标注误报/证据的报告视图；没有 PR/diff 导入（本地 diff 可先用）与可选回写。 |
| 为什么适合 Janus | ①天然多厂商：可以让 Claude Code 审安全、Codex 审测试、Grok/其他审性能/兼容，各自独立，减少同模型同质化；②已有独立验证与证据方法：审阅发现必须给文件/行、命令/测试/代码依据和置信度，用户可核对；③本地代码不离开 Mac（除非用户决定发 PR）；④只读、不改工作目录，不违反权限交给 Agent、不新增 OS 权限；⑤可复用 O1 的验证引擎与 O2 的模板，把「三镜头审阅」做成默认模板；⑥可作为新用户入口：审 PR 比组队写代码门槛低、价值直接。 |
| 现有能力还缺什么 | ①没有审阅入口/提交审查请求（本地 diff 选择、分支/base、可选 PR URL 读取）；②没有数字员工「审阅镜头」预设与审阅者角色模板（安全/性能/测试/兼容性/可维护性），也不要求不同审阅者绑定不同 Agent/模型；③没有结构化发现 schema（文件、行/块、严重度、类别、依据、证据方法、建议、是否可复现）与去重/排序/合并报告；④没有对审阅者误报/漏报的评估与校准；⑤没有审阅报告 Artifact 模板（摘要、逐条发现、未覆盖范围、怎样核对、还剩什么未做）；⑥没有用户确认后把报告作为 PR 评论/描述的可选回写（需要新的信任边界/ADR；先做本地只读）。 |
| 待验证假设 | **H5**：P1 会用本地多模型审阅 PR/diff；多模型+多镜头比单模型/单审阅者发现更多真实问题、误报率可接受、成本与时延值得；用户更愿意把报告用于人工审阅而非直接自动合并；先本地 diff 还是先 PR 集成取决于设计伙伴。验证方法：用 10–20 个真实变更做盲评（单模型 vs 多模型多镜头），由维护者标记有效/误报；设计伙伴试用；访谈审阅流程。 |
| 粗略投入与风险（J） | **中等到较大：约 4–8 人周**（审阅入口/diff 读取 + 审阅者角色/镜头模板 + 发现 schema/汇总报告/Artifact 模板 + 误报度量；PR 回写另算并需 ADR）。风险：误报太多让用户不信任；模型在相似训练数据下同质化、不同模型也可能一致漏报；多审阅者成本翻倍/时延；竞品（GitHub Copilot review、Devin Review、Cursor/Grok Build、Claude workflows）已强且部分免费包含；必须避免只读审阅被误当自动修复/自动合并。缓解：先小范围镜头/高风险文件，显示证据与未覆盖范围，不把「零发现」当安全结论（沿用既有研究判断），不自动改文件。 |
| 领先指标 | 审阅任务数/周；审阅者数量与跨 Agent/模型占比；每条发现的被采纳/被驳回（误报率）；每条发现可复现/有命令或行号证据比例；审阅耗时与成本；审阅后 7 天内返工/修复率；重复使用率（同一用户/团队 30 天内再次审阅）；从对话/聊天转向审阅入口的转化；用户对报告「看得懂/能核对」评分。数据：本地事件日志、审阅报告、设计伙伴盲评与访谈。 |
| 成功指标 | 有效发现率（维护者确认）高于单模型基线；误报率可接受；审阅时间缩短或首次合并前问题发现比例上升；用户愿意在下一个 PR 再用；成本/时延在容忍范围；无自动合并/自动修改越权。 |
| 判断 | **值得做，排第三。** 它复用现有验证能力、贴合 P1 的高频审阅工作，且本地跨模型/证据报告与云平台 single-vendor review 有清晰差异；但竞争激烈（GitHub/Copilot/Devin/Cursor/Claude workflows）、误报与成本风险高，应先以本地只读 + 小范围真实验证，PR 回写等留待证明后另写 ADR。 |

### 5.4 考虑过、但因边界或证据而降级/不首选的方向

| 方向 | 为何不首选（证据/边界） | 若未来要做的前提 |
| --- | --- | --- |
| **Run 级 token/费用预算、到线暂停** | ADR 2026-11-21 明确删除时间/费用上限，用户定下 token/费用只是观测指标、不要任何时间限制；现有 `run_token_reference` 只展示、不阻断[[I8]](#i8)[[I7]](#i7)[[I1]](#i1)。虽然多 Agent 成本高是外部事实[[E04]](#e04)[[E15]](#e15)[[E29]](#e29)，但与已定决策冲突。 | 用户重新决定恢复预算/暂停；先做用量预测展示（不阻断）和成本基线，不自动切模型 |
| **强制默认独立验证 / 系统按模型自动派验证者** | ADR 2026-11-19 选择「确认结果不强制独立验证」且负责人看不到模型；系统强制会违背现有取舍；O1 只做用户显式开启。 | 负责人修订/补充 ADR；先验证 H3；保留用户关闭权 |
| **多用户 SaaS、团队共享工作区、企业治理** | 与「单机、单用户、本地优先」定位冲突；近期无 SSO/SCIM/多租户/审计认证；竞品已强（Agent HQ、Grok Bot Team、Cowork Team、Devin Teams）[[I1]](#i1)[[I4]](#i4)[[E18]](#e18)[[E28]](#e28)[[E32]](#e32)。 | 如果要服务 2–10 人团队，单独写 ADR 与安全评审；先验证 H9 与共享需求 |
| **默认云端常驻/云电脑、主动后台执行** | 与本地优先、单机单用户、不默认云常驻冲突；Grok Bot 共享云电脑、dots/Cowork 云续跑都有云存储/凭据边界[[E28]](#e28)[[E32]](#e32)[[E33]](#e33)；Janus 已有本地值班但不做后台主动打扰。 | 明确新的数据出域/凭据/成本模型与 ADR；不作为首选 |
| **手机完成验收/看 diff/完整 Web 对齐** | ADR 2026-11-29 明确手机只做跟进/解卡，验收要看 diff 与证据；Web 不做通知、不做验收[[I10]](#i10)。竞品手机能力在增强，但 Janus 刻意取舍。 | 先修订 ADR，并解决手机端 diff/证据可读与安全边界；不是近期 |
| **管家主动判断、外部事件触发派活** | ADR 2026-12-08 去掉主动判断；管家只在用户消息/每日简报/到期提醒出现；主动打扰与复杂闸门被删[[I11]](#i11)。竞品（GitHub Automations、Codex Automations、Orca bots、Grok routines、dots 定时）在推进，但 Janus 方向不同。 | 新 ADR 处理外部事件、通知与信任边界；先验证用户重复任务 |
| **Janus 层权限开关/OS 沙箱** | 与「权限交给 Agent 原生模式」约定冲突[[I12]](#i12)[[I17]](#i17)；安全边界文档明确不是沙箱[[I4]](#i4)。 | 改变权限设计需新 ADR 与安全评审；不是当前机会 |
| **Windows/Linux 跨平台** | 与当前原生 macOS（Apple Silicon、macOS 15+）范围冲突；工程投入大；竞品已跨平台（Orca、Codex app Windows、Claude Code 等）[[I1]](#i1)[[E07]](#e07)[[E23]](#e23)；H8 尚未验证。 | 先验证 H8；若有明显需求与资源，再做独立产品/架构方案；不是前三 |
| **向量检索/自动写入 Memory/Skill 等** | 既有研究已明确不采纳向量检索、自动写记忆/Skill 要用户确认与版本化[[I15]](#i15)；Janus 已有团队记忆/共享资料/关于你，重复造不划算。 | 由新证据证明 BM25 不够或用户需要；不改现有方向 |

<a id="metrics"></a>
## 6. 市场侧成功指标（供产品经理写进 PRD）

原则：Janus 目前没有遥测；所有汇总必须获得用户同意，优先用设计伙伴与种子用户 cohort、本地事件日志导出、访谈与报名数据；下列目标值均为**假设/首轮建议**，先测基线再定，不是已经测得的数据。

| 阶段 | 指标 | 定义与数据来源 | 首轮目标/依据（假设） |
| --- | --- | --- | --- |
| 认知 | GitHub Releases 下载、官网访问、种子报名/设计伙伴申请、GitHub stars/forks | GitHub API/站点分析（获授权）、报名记录 | 先测基线；不编造目标 |
| 激活 | 安装后 24 小时内完成第一个对话或第一个团队 Run；首个交付；首个验收通过 | 本地事件日志（用户同意后汇总/设计伙伴） | 首 Run 交付率 ≥50%、24h 激活先测基线（不设虚构值） |
| 团队形成 | 工作区有 ≥2 个角色；首个 Run 使用 ≥2 个协作者；首个 Run 有独立验证或模板 | 角色/Run 事件（`orchestration.accepted`、`subtask.succeeded`） | 多角色工作区 ≥40%、独立验证覆盖率 ≥80%（O1 假设目标，先基线） |
| 交付质量/信任 | 首次交付即验收率；交付→验收耗时；未独立验证却改文件的交付比例；交付后 7 天返工率；验证驳回/复核有效率；用户对「知道哪些验证过」的评分 | `run.delivered`、`run.accepted`、`task.succeeded`、验证事件、访谈 | 验证覆盖率提升、返工率下降 20%、首次验收率提升（假设，先基线）；未授权外部动作=0 |
| 复用/留存 | 新 Run 使用模板比例；创建→第一次 `orchestration.accepted` 时间；模板修改率；7/30 天留存；每周活跃工作区；每 Run 子任务数；审阅入口重复使用率 | 本地事件日志、模板表、经同意 cohort | 7 天留存 ≥40%（假设）；模板/审阅使用率先基线 |
| 成本与可负担性 | 每验收交付的 token/费用（估算）；每 Run 成本分布；用户报告的账单意外比例 | 用量账本（`usage.rs`/`bill`/`/api/runs/{id}/usage`）；访谈 | 先测基线；不设上限因 ADR[[I8]](#i8)；只做透明报告 |
| 渠道/增长 | 种子用户转化、设计伙伴转化、微信连接率/微信消息/派活占比、NPS、推荐 | 报名/设计伙伴记录、经同意使用数据、访谈 | 3 个设计伙伴、12 次访谈、5 个明确付费意向信号（假设，沿用旧研究计划[[I13]](#i13)） |
| 风险/安全 | 未经用户确认的自动合并/推送/对外发布=0；审批请求来源正确率；错误记忆/验证误报投诉 | 事件审计、访谈、issue | 0 起未授权外部动作 |

**每个机会的领先指标见 5.1–5.3 表。** 产品经理写 PRD 时建议把 O1/O2/O3 各自的「基线→目标→数据来源→观察周期」单列，不要用全站单一指标替代；O3 的成功指标要包含**误报率与有效发现率**，否则容易只优化「多产出门」。

<a id="evidence"></a>
## 7. 证据表与来源清单

### 7.1 关键外部事实证据表

| 编号 | 关键事实（用于本报告） | 来源名称、发布日期、访问日期、类型 |
| --- | --- | --- |
| E01 | Stack Overflow 2026 开发者调查 AI 章：83% 用 AI；编码助手 65.9%、通用聊天 62.5%、agents/自动化工作流 26.2%；75% 每周 2–5 个 AI 产品；48% 易核对才信任、6.6% 信任重要决策；76% 本地运行验证、10% 直接用；54% 要个人掌控记忆；13% 因隐私/安全避免 AI；Claude Code 65.5%、Copilot 58.7%、Codex 29.5%、Cursor 25.5%、Antigravity 16.0%；编排框架 LangChain 30.2%、OpenAI Agents SDK 23.8%、Terminal Use 18.9% | [Stack Overflow 2026 Developer Survey — AI data](https://survey.stackoverflow.co/2026/ai/data)，页面未标实地日期（结果发布 2026-10-06，见 E02），访问 2026-12-18；**一手**（官方调查，受访者自报） |
| E02 | Stack Overflow 2026 调查结果发布：2026-10-06；30,000+ 人、历时 7 周；73% 使用编码助手/Agent 的人每天用 | [Stack Overflow Blog：The results of the 2026 Developer Survey are here!](https://stackoverflow.blog/2026/10/06/the-results-of-the-2026-developer-survey-are-here/)，2026-10-06，访问 2026-12-18；**一手** |
| E03 | GitHub Octoverse 2026：225M+ 开发者；2026-09 >40% PR 由 Agent 首稿开始（3 月 17%，9 月 1.1 亿个、约 6 倍）；Agent 参与 PR 改多文件 87% vs 79%、两周合并 90%；55% Copilot 月活用过 agentic 功能（上年 35%）；61% Copilot 用户选过多个模型；带 Agent 配置的新仓库 commits 8× | [GitHub Octoverse 2026](https://blog.github.com/news-insights/octoverse/octoverse-commits-pushes-reach-new-highs-in-2026-as-developers-build-with-agents/)，2026-10-28（编辑 11-06），访问 2026-12-18；**一手**（平台数据） |
| E04 | Claude Code Agent Teams 仍实验特性、默认关闭；lead+teammates、共享任务、mailbox、hooks；权限随 lead、不能单独设；token 显著增加、建议 3–5 人；文件冲突、limitations（恢复后 teammate 停止、状态滞后、关闭慢、一个团队/会话、无嵌套、lead 固定） | [Claude Code Docs：Orchestrate teams of Claude Code sessions](https://code.claude.com/docs/en/agent-teams)，文档未标日期，访问 2026-12-18；**一手**（厂商文档） |
| E05 | Claude Code dynamic workflows：JS 脚本、可保存/重跑/插件分发、`agent()/pipeline()/parallel()`、默认 16 并发、1,000 次 agent 调用/run、>25 Agent 或预计 >1.5M token 时 Large workflow 警告（仅提醒）、对抗审查与未证实 claim 过滤 | [Claude Code Docs：Orchestrate subagents at scale with dynamic workflows](https://code.claude.com/docs/en/workflows)，文档未标日期，访问 2026-12-18；**一手** |
| E06 | Dynamic workflows 发布与 GA：2026-05-28；Claude 写脚本并行子代理、自检/对抗 Agent、可保存复用；Pro/Max/Ultra/Team/Enterprise、API/云；「可消耗显著多于普通会话的 token」；Bun Zig→Rust ~750K 行 11 天为厂商示例 | [Claude：Introducing dynamic workflows in Claude Code](https://claude.com/resources/articles/introducing-dynamic-workflows-in-claude-code)，2026-05-28（更新：现已 GA），访问 2026-12-18；**一手**（厂商自述） |
| E07 | Codex app：2026-02-02 macOS 发布，03-04 更新 Windows；多个 Agent、并行工作流、长任务指挥中心；按项目线程；worktrees；diff 审阅；Skills；Automations；含于 ChatGPT 订阅（Plus/Pro/Business/Enterprise/Edu；限时向 Free/Go 开放；期间付费计划限额翻倍） | [OpenAI：Introducing the Codex app](https://openai.com/index/introducing-the-codex-app/)，2026-02-02，访问 2026-12-18；**一手** |
| E08 | Codex worktrees：独立聊天 worktree、detached HEAD、Handoff Local/Worktree、Automations 后台 worktree、手机不能本地跑 worktree、默认保留最近 15 个 worktree | [ChatGPT Learn：Worktrees](https://learn.chatgpt.com/docs/environments/git-worktrees)，文档未标日期，访问 2026-12-18；**一手** |
| E09 | Cursor 官网现显示「Cursor is now Grok Build」；定位 coding agent、并行/审阅/Cloud Agents；模型来自 OpenAI/Anthropic/Gemini/SpaceXAI/Cursor；Agent SDK、语音、Live Apps、Multiplayer Agents；博客日期含 2026-08-14 等 | [Cursor 官网](https://cursor.com/)，2026 更新（含 2026-08-14 等），访问 2026-12-18；**一手** |
| E10 | Cursor 官方博客：2026-08-14 完成被 SpaceX 收购；与 SpaceXAI 合作、计划更强更便宜的模型（提到 Grok 4.6）；「Cursor is now Grok Build」横幅 | [Cursor Blog：Cursor is now a part of SpaceX](https://cursor.com/blog/joining-spacex)，2026-08-14，访问 2026-12-18；**一手** |
| E11 | Cursor changelog v3.2：2026-04-24；`/multitask` 异步子代理并行、worktree 后台跨分支、多根 workspace | [Cursor Changelog 04-24-26](https://cursor.com/changelog/04-24-26)，2026-04-24，访问 2026-12-18；**一手** |
| E12 | Cursor/Grok Build changelog 最新：2026-12-07 Multiplayer Agents（Cloud Agents 多人协作/steering、Slack/Teams `@Build`、GitHub PR `@cursor`、团队服务账号、不加载个人 secrets/files/skills）；2026-11-06 Voice；11-05 Live Apps；10-20 Agent SDK；10-16 Cloud Agent Canvases/Environments API | [Cursor Changelog](https://cursor.com/changelog)，2026-12-07 等，访问 2026-12-18；**一手** |
| E13 | Grok Build Cloud Agents（原 Cursor docs 重定向）：隔离云 VM、完整开发环境、可并行任意多 Agent 不需本机联网、Slack/Teams/Jira/Linear/GitHub、按模型费率计费+spend limit、Premium+/Teams/Enterprise/legacy paid、Free/Plus 不含；曾名 Background Agents | [Grok Build Docs：Cloud Agents](https://docs.grok.com/build/agents-window/cloud-agent)（由 `cursor.com/docs/cloud-agent` 重定向），文档未标日期，访问 2026-12-18；**一手** |
| E14 | OpenAI 2026-08-28 通知 SpaceX 拟终止向 Cursor 提供 OpenAI 模型（拟 11-12 截止），称无法确信 SpaceX 会在 ToS 内使用；11-12 临时延长；12-02 达成新协议继续在 Grok Build（原 Cursor）提供 OpenAI 模型并扩大 Astra 访问 | [OpenAI：Our decision on Cursor following its acquisition by SpaceX](https://openai.com/index/our-decision-on-cursor-following-its-acquisition-by-spacex/)，2026-08-28（更新至 2026-12-02），访问 2026-12-18；**一手** |
| E15 | Antigravity `/swarm` preview：coordinator、worker 干净上下文、verifier 每 2–4 worker 读 diff 跑测试、monitor、公开留言板 worker 不私聊、共享工作区或独立副本、空闲不耗 token、quota 耗尽暂停不自动重启、Killed 永久、App/CLI 审批 | [Google Antigravity Docs：Swarm (/swarm)](https://antigravity.google/docs/swarm/)，文档未标日期，访问 2026-12-18；**一手** |
| E16 | Antigravity Remote Agents：Google 托管云隔离环境、关浏览器继续、web/App/CLI `agy --remote-agent`、默认 Always proceed (Turbo) 或 Request Review、Auto 未可用、Pro/Ultra/Team/Workspace 付费组织、未含免费/Plus/GE Cloud | [Google Antigravity Docs：Remote Agents](https://antigravity.google/docs/remote-agents/)，文档未标日期，访问 2026-12-18；**一手** |
| E17 | Google 访谈（Varun Mohan）2026-11-30：Gemini 4 Neon/Carbon/Hydrogen、Orchestrator、`/swarm` 隔离工作区+verifier、Remote Agents 云 VM、>50 工具/MCP 插件市场、Swarm UI 留言板/名单/轨迹图；自述 >100,000 Google 员工每天用 Antigravity+Gemini 4 | [Google Blog：How autonomous agents are reshaping software engineering](https://blog.google/innovation-and-ai/technology/developers-tools/google-antigravity-varun-mohan/)，2026-11-30，访问 2026-12-18；**一手（厂商自述）** |
| E18 | GitHub Copilot agents 特性页：从 issue/PR 开会话、并行任务一个视图追踪、Automations 按需/定时/触发、PR review；桌面/CLI/编辑器/GitHub/Mobile；Pro $10 含第三方 agents（Claude Code、Codex）、Pro+ $39、Max $100、credits $0.01；模型/instructions/skills/MCP/plugins | [GitHub：Copilot agents](https://github.com/features/copilot/agents)，页面未标日期，访问 2026-12-18；**一手** |
| E19 | GitHub changelog 2026-01-26：仓库 Agents 标签页，mission-control 式管理 Copilot 会话，日志分组、diff 预览、PR 链接、Continue in Copilot CLI | [GitHub Changelog：Introducing the Agents tab in your repository](https://blog.github.com/changelog/2026-01-26-introducing-the-agents-tab-in-your-repository/)，2026-01-26，访问 2026-12-18；**一手** |
| E20 | GitHub changelog 2026-02-26：Enterprise AI Controls 与 agent control plane GA；按具体 Agent（含第三方）搜索 agentic session 活动、组织用量、企业级 custom agents（`.github-private/agents/*.md`）；MCP allowlist 仍 preview | [GitHub Changelog：Enterprise AI Controls & agent control plane now generally available](https://blog.github.com/changelog/2026-02-26-enterprise-ai-controls-agent-control-plane-now-generally-available/)，2026-02-26，访问 2026-12-18；**一手** |
| E21 | GitHub blog 2026-02-04：Claude Code 与 Codex 在 GitHub 和 VS Code public preview，面向 Copilot Pro+/Enterprise；github.com、GitHub Mobile、VS Code 1.109+；每次会话 1 premium request；issue/PR 可分配、draft PR、`@Claude`/`@Codex`；需显式启用 | [GitHub Blog：Pick your agent: Use Claude and Codex on Agent HQ](https://blog.github.com/news-insights/company-news/pick-your-agent-use-claude-and-codex-on-agent-hq/)，2026-02-04，访问 2026-12-18；**一手** |
| E22 | GitHub Mission Control 指南：统一分配/steer/看日志/进 PR；并行收益是同一时间解锁更多工作；审阅要检查日志/改动/测试；post 日期 2025-12-01 | [GitHub Blog：How to orchestrate agents using mission control](https://github.blog/ai-and-ml/github-copilot/how-to-orchestrate-agents-using-mission-control/)，2025-12-01，访问 2026-12-18；**一手（较早背景）** |
| E23 | Orca 官网：Agent Development Environment；MIT 开源免费；macOS/Windows/Linux + iOS/Android；27 种支持 Agent（Claude Code、Codex、Grok、Gemini、Cursor、Copilot、OpenCode 等）；并行各有 worktree；coordinator agents 可拉 worker；Slack/Linear/GitHub bots + Gmail/Calendar/Sentry/Vercel/Notion/Webhooks；远程服务器/SSH/云 VM；插件、自动化、用量追踪、computer use；GitHub 显示 193.5k（页面未标 stars） | [Orca 官网](https://orca.dev/)，页面未标日期，访问 2026-12-18；**一手**（厂商页面） |
| E24 | Orca GitHub 仓库：星标 193.7k、fork 12.5k、MIT、macOS/Windows/Linux；Bots in Slack/Linear/GitHub、Coordinator agents、Remote Orca Server/SSH/cloud VM、手机伴侣、Review AI Output、Markdown-based bot memory、usage tracking、computer use；页面数据未独立审计 | [stablyai/orca GitHub](https://github.com/stablyai/orca)，页面未标日期，访问 2026-12-18；**一手（仓库页显示值，未审计）** |
| E25 | Conductor 文档：并行运行 Claude Code、Codex、Cursor、OpenCode、Muse Code、Antigravity；每任务独立 workspace/分支/文件/终端/diff/review；review diff、开 PR、合并、归档；隔离 workspace/workflow/diff viewer/checks/agent modes/API；仅 Mac | [Conductor Docs](https://conductor.build/docs)，页面未标日期，访问 2026-12-18；**一手** |
| E26 | Conductor 公告「Conductor is joining Meta」：2025-07 上线，产品照常运行，Conductor Cloud 数周内关停，可转本地或 Settings→Account→Export data；从未出售/训练用户数据；未标日期 | [Conductor：Conductor is joining Meta](https://www.conductor.build/announcement)，公告未标日期，访问 2026-12-18；**一手** |
| E27 | TechCrunch 2026-11-04：Meta 收购 Conductor，条款未披露；核心功能维持到明年初；云服务 11-20 关停；Multi-agent coding 升温；Meta Muse 服务 >1000 万用户（二手） | [TechCrunch：Meta acquires AI coding startup Conductor](https://techcrunch.com/2026/11/04/meta-acquires-ai-coding-startup-conductor/)，2026-11-04，访问 2026-12-18；**二手** |
| E28 | Grok Bot 产品页：Slack/Teams AI 队友、端到端项目、学工作流、记得上下文、敏感动作审批、含 Premium/Super/Ultra 与 teams/enterprises（未列美元价）；每个用户自己的云电脑、Bot 24/7；Bot 互相帮忙、团队看步骤；Meet/Zoom/Teams；Marketplace Bot（销售/招聘/媒体/财务/故障复现/Chief of Staff）；页脚 © 2026 SpaceX Super Intelligence LLC | [Grok Bot 产品页](https://grok.com/product/bot)，页面未标日期，访问 2026-12-18；**一手**（品牌方名称按页面原文） |
| E29 | Grok Bot FAQ：同一账号所有 Bot 共用一台持续云电脑，共享文件/浏览器/登录；不要把不同 Bot 当安全边界；每 Bot 有自己的屏幕、一次一个 computer-use；关闭客户端后台轮次继续；角色记忆+少量共享 profile；Skills/Routines；敏感动作审批；无模型选择；Grok Build 用量/周池；需云存储不支持 Legacy Privacy Mode；Team/Enterprise 可用性 | [Grok Bot Docs：FAQ](https://docs.grok.com/grok-bot/faq)，文档未标日期，访问 2026-12-18；**一手** |
| E30 | ChatGPT dots：常驻云端、有自己的电脑/浏览器、设备关仍工作；研究/分析/文档/软件；GPT-6.1 Terra；ChatGPT/Slack/电话/短信、跨渠道记忆；可把工作分给并行 background agents；可创建 ChatGPT 或连接电脑 Codex 任务；cloud threads；权限/审批；连接彼此独立；Pro 100/200/500、Plus 逐步、Business/Enterprise/Edu/Healthcare；2026-11-18 Enterprise 默认开除非退出；短信 beta US/CA/MX；手机网页不支持；Pro/Business Premium dot 对话不占额度、委派任务占 | [ChatGPT Learn：Meet dots](https://learn.chatgpt.com/docs/dots)，文档未标日期，访问 2026-12-18；**一手** |
| E31 | ChatGPT dots Tasks & memory：后台并行 agents 分工、完成的 run 本身不能确认结果达成/交付；重复任务需保存计划；示例仅风险/需决定时通知；笔记与 ChatGPT 记忆分开、非完整 transcript；proactive research 不发消息/不改 app；后续动作需相应审批 | [ChatGPT Learn：Tasks and memory](https://learn.chatgpt.com/docs/dots/tasks-and-memory)，文档未标日期，访问 2026-12-18；**一手** |
| E32 | Claude Cowork 产品页：已并入 Claude；非编码知识工作、选定文件夹/连接工具/内置浏览器；文档/表格/演示/图片/数据配置/notebook/代码；插件含 skills/tools/sub-agents；删除需审批；桌面/网页/手机；定时任意频率、关笔记本云中继续（企业 opt in）；Pro 年付 $17/月（$200 upfront）或月付 $20、Max $100、Ultra $200、Team $20/座/月 2–150、Enterprise；额度消耗比 Chat 快；内置浏览器 2026-08-26、企业部署 2026-04-09、私有插件市场 02-24 | [Claude：Cowork 产品页](https://claude.com/product/cowork)，页面含 2026 日期，访问 2026-12-18；**一手** |
| E33 | Claude Cowork 与 chat 合并为 Claude：2026-09-16 公告；先向 Pro/Max/Ultra 推出，Enterprise 10-23、Team 11-12 全面可用；Docs/Slides/Design beta | [Claude：Claude Cowork and chat are now one Claude](https://claude.com/resources/articles/cowork-is-now-claude)，2026-09-16，访问 2026-12-18；**一手** |
| E34 | Claude Cowork 企业：2026-04-09 起付费计划 GA、macOS/Windows 桌面；管理员角色/分组、按团队 spend limit、用量分析、按连接器工具权限、OpenTelemetry（Team/Enterprise）；DAU/WAU/MAU；多数 Cowork 使用来自工程团队之外（运营、市场、财务、法务）；Zoom MCP connector | [Claude：Making Claude Cowork ready for enterprise](https://claude.com/resources/articles/cowork-for-enterprise)，2026-04-09，访问 2026-12-18；**一手** |
| E35 | Cognition 年回顾：2026-07-14；合并 Windsurf 后收入 run rate $73M→$500M+、350 人、20M+ 行代码、数百万 Windsurf 用户；统一为 Devin Desktop；Devin 可管理/调度其他 Devin、自验证/autofix；2026-03 token 计划含 Max、04 自助计划；品牌自称 Switzerland of AI、Arena Mode | [Cognition：One Year of Building Together](https://cognition.com/blog/one-year-of-building-together)，2026-07-14，访问 2026-12-18；**一手（厂商自述）** |
| E36 | Cognition 自助计划（2026-04-14）：旧 Core/Team 退役，新增 Free/Pro $20/Max $200/Teams $80 最低按用量/Enterprise；开始对 Ask Devin、Devin Review、DeepWiki 收费；Devin Review 两周试用后按用量计费，可手动/首 PR/每 commit；链接标题提到 Devin Desktop（2026-06-02）与 More Devins in More Places（2026-05-27） | [Cognition：New self-serve plans for Devin](https://cognition.com/blog/new-self-serve-plans-for-devin)，2026-04-14，访问 2026-12-18；**一手** |
| E37 | Devin 定价页：Free、Pro $20、Max $200、Teams $80（最多 100 成员共享 on-demand credits；SSO、集中计费）、Enterprise 定制；并发会话 Pro/Max 至多 150、Teams 每用户 150、Enterprise 无限；含 Devin Desktop Tab | [Devin Pricing](https://devin.ai/pricing)，页面未标日期，访问 2026-12-18；**一手** |
| E38 | OpenCode：开源 MIT 本地编码 Agent；桌面/终端/手机/SDK；200+ 模型提供商；可用 ChatGPT Plus/Pro、GitHub Copilot、Google AI Ultra；并行会话；自定义 agents、SKILL.md、MCP、approval、/undo；OpenCode Go $10/月起；页面显示 234K stars、1K+ contributors、22M 月开发者、20,000+ commits（页面数字未审计） | [OpenCode 官网](https://opencode.ai/)，页面未标日期，访问 2026-12-18；**一手（部分数字未审计）** |

### 7.2 来源清单（全部可点击）

**外部来源（E01–E38）**

- <a id="e01"></a>E01 [Stack Overflow 2026 Developer Survey — AI data](https://survey.stackoverflow.co/2026/ai/data) — 页面未标实地日期（结果发布 2026-10-06）；访问 2026-12-18；一手。
- <a id="e02"></a>E02 [Stack Overflow Blog：The results of the 2026 Developer Survey are here!](https://stackoverflow.blog/2026/10/06/the-results-of-the-2026-developer-survey-are-here/) — 2026-10-06；访问 2026-12-18；一手。
- <a id="e03"></a>E03 [GitHub Octoverse 2026](https://blog.github.com/news-insights/octoverse/octoverse-commits-pushes-reach-new-highs-in-2026-as-developers-build-with-agents/) — 2026-10-28（编辑 11-06）；访问 2026-12-18；一手。
- <a id="e04"></a>E04 [Claude Code Docs：Agent Teams](https://code.claude.com/docs/en/agent-teams) — 未标日期；访问 2026-12-18；一手。
- <a id="e05"></a>E05 [Claude Code Docs：Dynamic workflows](https://code.claude.com/docs/en/workflows) — 未标日期；访问 2026-12-18；一手。
- <a id="e06"></a>E06 [Claude：Introducing dynamic workflows in Claude Code](https://claude.com/resources/articles/introducing-dynamic-workflows-in-claude-code) — 2026-05-28；访问 2026-12-18；一手。
- <a id="e07"></a>E07 [OpenAI：Introducing the Codex app](https://openai.com/index/introducing-the-codex-app/) — 2026-02-02；访问 2026-12-18；一手。
- <a id="e08"></a>E08 [ChatGPT Learn：Worktrees](https://learn.chatgpt.com/docs/environments/git-worktrees) — 未标日期；访问 2026-12-18；一手。
- <a id="e09"></a>E09 [Cursor 官网（现 Grok Build）](https://cursor.com/) — 2026 更新；访问 2026-12-18；一手。
- <a id="e10"></a>E10 [Cursor Blog：Cursor is now a part of SpaceX](https://cursor.com/blog/joining-spacex) — 2026-08-14；访问 2026-12-18；一手。
- <a id="e11"></a>E11 [Cursor Changelog 04-24-26](https://cursor.com/changelog/04-24-26) — 2026-04-24；访问 2026-12-18；一手。
- <a id="e12"></a>E12 [Cursor Changelog](https://cursor.com/changelog) — 2026-12-07 等；访问 2026-12-18；一手。
- <a id="e13"></a>E13 [Grok Build Docs：Cloud Agents](https://docs.grok.com/build/agents-window/cloud-agent)（由 [cursor.com/docs/cloud-agent](https://cursor.com/docs/cloud-agent) 重定向）— 未标日期；访问 2026-12-18；一手。
- <a id="e14"></a>E14 [OpenAI：Our decision on Cursor following its acquisition by SpaceX](https://openai.com/index/our-decision-on-cursor-following-its-acquisition-by-spacex/) — 2026-08-28（更新 2026-12-02）；访问 2026-12-18；一手。
- <a id="e15"></a>E15 [Google Antigravity Docs：Swarm (/swarm)](https://antigravity.google/docs/swarm/) — 未标日期；访问 2026-12-18；一手。
- <a id="e16"></a>E16 [Google Antigravity Docs：Remote Agents](https://antigravity.google/docs/remote-agents/) — 未标日期；访问 2026-12-18；一手。
- <a id="e17"></a>E17 [Google Blog：Varun Mohan 访谈](https://blog.google/innovation-and-ai/technology/developers-tools/google-antigravity-varun-mohan/) — 2026-11-30；访问 2026-12-18；一手（厂商自述）。
- <a id="e18"></a>E18 [GitHub：Copilot agents](https://github.com/features/copilot/agents) — 未标日期；访问 2026-12-18；一手。
- <a id="e19"></a>E19 [GitHub Changelog：Agents tab in repository](https://blog.github.com/changelog/2026-01-26-introducing-the-agents-tab-in-your-repository/) — 2026-01-26；访问 2026-12-18；一手。
- <a id="e20"></a>E20 [GitHub Changelog：Enterprise AI Controls & agent control plane GA](https://blog.github.com/changelog/2026-02-26-enterprise-ai-controls-agent-control-plane-now-generally-available/) — 2026-02-26；访问 2026-12-18；一手。
- <a id="e21"></a>E21 [GitHub Blog：Pick your agent: Use Claude and Codex on Agent HQ](https://blog.github.com/news-insights/company-news/pick-your-agent-use-claude-and-codex-on-agent-hq/) — 2026-02-04；访问 2026-12-18；一手。
- <a id="e22"></a>E22 [GitHub Blog：How to orchestrate agents using mission control](https://github.blog/ai-and-ml/github-copilot/how-to-orchestrate-agents-using-mission-control/) — 2025-12-01；访问 2026-12-18；一手（较早背景）。
- <a id="e23"></a>E23 [Orca 官网](https://orca.dev/) — 未标日期；访问 2026-12-18；一手。
- <a id="e24"></a>E24 [stablyai/orca GitHub](https://github.com/stablyai/orca) — 未标日期；访问 2026-12-18；一手（页面显示值未审计）。
- <a id="e25"></a>E25 [Conductor Docs](https://conductor.build/docs) — 未标日期；访问 2026-12-18；一手。
- <a id="e26"></a>E26 [Conductor announcement](https://www.conductor.build/announcement) — 未标日期；访问 2026-12-18；一手。
- <a id="e27"></a>E27 [TechCrunch：Meta acquires AI coding startup Conductor](https://techcrunch.com/2026/11/04/meta-acquires-ai-coding-startup-conductor/) — 2026-11-04；访问 2026-12-18；二手。
- <a id="e28"></a>E28 [Grok Bot 产品页](https://grok.com/product/bot) — 未标日期；访问 2026-12-18；一手。
- <a id="e29"></a>E29 [Grok Bot Docs：FAQ](https://docs.grok.com/grok-bot/faq) — 未标日期；访问 2026-12-18；一手。
- <a id="e30"></a>E30 [ChatGPT Learn：Meet dots](https://learn.chatgpt.com/docs/dots) — 未标日期；访问 2026-12-18；一手。
- <a id="e31"></a>E31 [ChatGPT Learn：Tasks and memory](https://learn.chatgpt.com/docs/dots/tasks-and-memory) — 未标日期；访问 2026-12-18；一手。
- <a id="e32"></a>E32 [Claude：Cowork 产品页](https://claude.com/product/cowork) — 页面含 2026 日期；访问 2026-12-18；一手。
- <a id="e33"></a>E33 [Claude：Claude Cowork and chat are now one Claude](https://claude.com/resources/articles/cowork-is-now-claude) — 2026-09-16；访问 2026-12-18；一手。
- <a id="e34"></a>E34 [Claude：Making Claude Cowork ready for enterprise](https://claude.com/resources/articles/cowork-for-enterprise) — 2026-04-09；访问 2026-12-18；一手。
- <a id="e35"></a>E35 [Cognition：One Year of Building Together](https://cognition.com/blog/one-year-of-building-together) — 2026-07-14；访问 2026-12-18；一手（厂商自述）。
- <a id="e36"></a>E36 [Cognition：New self-serve plans for Devin](https://cognition.com/blog/new-self-serve-plans-for-devin) — 2026-04-14；访问 2026-12-18；一手。
- <a id="e37"></a>E37 [Devin Pricing](https://devin.ai/pricing) — 未标日期；访问 2026-12-18；一手。
- <a id="e38"></a>E38 [OpenCode 官网](https://opencode.ai/) — 未标日期；访问 2026-12-18；一手（部分数字未审计）。

**内部依据（仓库文档，访问日期均为 2026-12-18）**

- <a id="i1"></a>I1 [README.zh-CN.md](../../README.zh-CN.md) — 当前产品能力、边界、六种 Agent、团队、管家、Artifact、手机访问。
- <a id="i2"></a>I2 [词汇表](../../docs/domains/20261213-glossary.md) — 术语与名字的唯一来源。
- <a id="i3"></a>I3 [招募种子用户：Janus 让你的编码 Agent 各司其职](../../docs/blog/20261206-seed-users.zh-CN.md) — 两类目标用户画像（内部招募文）。
- <a id="i4"></a>I4 [安全边界](../../docs/operations/20261031-security.md) — 单机单用户、无 OS 沙箱、网络暴露、凭据与管家边界。
- <a id="i5"></a>I5 [目标模式与共享看板](../../docs/domains/20261031-goal_mode.md) — 负责人 `/goal`、看板、验收标准、证据、`verifies`、交付。
- <a id="i6"></a>I6 [管家](../../docs/domains/20261202-steward.md) — 管家唤醒、Wiki、跟进、转交、工具、微信。
- <a id="i7"></a>I7 [配置项](../../docs/interfaces/20261031-configuration.md) — 并发上限、`run_token_reference`（仅参考值，达到后继续）。
- <a id="i8"></a>I8 [ADR：工作没有时间和费用上限](../../docs/decisions/20261121-no_work_limits.md) — 2026-11-21，删除时间/费用预算与等待状态；只保留防挂死上限。
- <a id="i9"></a>I9 [ADR：负责人派出子任务后只做管理](../../docs/decisions/20261119-lead_manages_after_delegating.md) — 2026-11-19，不强制独立验证；负责人看不到模型；交付轻提醒；背景基线约 63% 文件改动子任务有独立验证。
- <a id="i10"></a>I10 [ADR：Web 客户端只做手机上的跟进和解卡](../../docs/decisions/20261129-minimal_web_client.md) — 2026-11-29，不做手机验收/设置/diff/通知。
- <a id="i11"></a>I11 [ADR：管家去掉主动判断](../../docs/decisions/20261208-steward_no_judging.md) — 2026-12-08，管家不主动打扰，只在对话/简报/到期提醒。
- <a id="i12"></a>I12 [ADR：权限交给 Agent 原生模式](../../docs/decisions/20261031-agent_native_permissions.md) — Janus 不另加读写开关或校验。
- <a id="i13"></a>I13 [研究：Agent Team 市场与 Grok Bot（2026-11-16）](../../docs/research/20261116-agent_team_market_landscape.md) — 背景研究；部分产品状态已按 2026-12-18 核对更新。
- <a id="i14"></a>I14 [研究：ACP 客户端的会话体验（2026-12-08）](../../docs/research/20261208-acp_client_ux.md) — 背景研究；对话体验对标。
- <a id="i15"></a>I15 [研究：对话、团队和管家的记忆打通（2026-12-14）](../../docs/research/20261214-memory_across_parts.md) — 背景研究；已采纳关于你/BM25，不采纳向量检索与自动写入。
- <a id="i16"></a>I16 [CHANGELOG.md](../../CHANGELOG.md) — 2026-12 记录，含未验证轻提醒不影响合并、验证/交付改动。
- <a id="i17"></a>I17 [AGENTS.md](../../AGENTS.md) — 仓库约定（权限交给 Agent、客户端只展示、本地优先等）。

<a id="gaps"></a>
## 8. 未核实事项与证据缺口

**未核实/不确定（不要在对外材料里当事实）：**

1. **品牌与交易细节**：Grok Bot 页面署名「© 2026 SpaceX Super Intelligence LLC」与 xAI 品牌关系、Cursor→Grok Build 的精确改名日期（社区/第三方说 11-30，但官方只显示横幅、未给日期）、SpaceX 收购 Cursor 的交易金额（本报告未引用未核实金额）——标为未确认/仅按页面记录；Conductor 被 Meta 收购的日期/条款由 TechCrunch 二手报道，官方公告未写日期与金额。
2. **部分厂商指标为自报或页面显示**：Antigravity「每天 10 万 Google 员工使用」（Google 访谈自述）、Cognition $500M+ run rate/350 人/20M+ 行/数百万 Windsurf 用户（Cognition 自述）、Orca 193.7k stars/12.5k forks（GitHub 页面显示，未独立审计）、OpenCode 234K stars/22M 月开发者（官网显示，未独立审计）；均不能当市场份额或独立验证数据。
3. **竞品缺省未说明的能力**：很多产品未公开「独立验证者」「逐条证据来源」「事件回放」「记忆读取本机其他 Agent 会话」等；本报告写的「公开材料未见/未把 X 作为核心」都是基于 2026-12-18 可读文档，不代表永久不存在；用 `?`/○ 已区分。
4. **价格与计划频繁变化**：GitHub Copilot 第三方 Agent 在 2026-02 预览时是 Pro+/Enterprise，2026-12 特性页显示 Pro 起含；Grok Bot 产品页未列美元价；Anthropic/OpenAI/Google 计划与额度会变；以官方页面为准，采购前复核。
5. **brand/链接异常**：`cursor.com/docs/cloud-agent` 308 重定向到 `docs.grok.com/build/agents-window/cloud-agent`（品牌切换所致）；`x.ai/bot` 与 `docs.x.ai/grok-bot/faq` 分别重定向到 `grok.com/product/bot` 与 `docs.grok.com/grok-bot/faq`；引用时用重定向后的可访问 URL，并保留原 URL 说明。

- **链接抽查（2026-12-18）**：对报告中的 39 个外部 URL 逐一检查：使用命令行默认 User-Agent 时 38 个返回 200，TechCrunch 页面返回 403（站点反爬）；改用浏览器 User-Agent 复测，39 个（含 TechCrunch 正文）均返回 200。TechCrunch 仍按二手来源处理。

**证据缺口（必须补，不要编造）：**

- **无一手用户研究**：没有 P1/P2 访谈、问卷、可用性测试；不知道目标用户规模、地区/设备分布（H8）、授权意愿（H6）、付费意愿（H9）。
- **无 Janus 使用基线**：没有当前独立验证覆盖率、返工率、首次验收率、每 Run 成本/时延、模板需求、审阅需求、7/30 天留存；ADR 63% 是 2026-11-19 某本机基线，不能当全量现状。
- **无法验证验证/审阅的准确性**：没有验证者换模型 vs 同模型的对照、没有多模型审阅的误报/漏报评测；O1/O3 的核心收益假设需真实任务盲评。
- **中文市场与微信数据缺失**：没有中文开发者样本、微信连接/留存/派活数据；不能证明中文市场是现有优势还是假设。
- **竞品实测缺失**：没有购买账号 hands-on 跑 Claude Code Teams、Codex app、Grok Build、Antigravity、Agent HQ、Orca、Conductor、Grok Bot、dots、Cowork；所有竞品体验来自文档/发布页/官方博客，可能有未公开限制。
- **成本/商业模式**：Janus MIT 免费 + 自带账号，无收入数据；竞品定价变动的长期影响未评估；不在报告里给付费率或市场规模数字。
- **证据补法**：按 3.4 的 H1–H9 做 12 次访谈 + 3 个设计伙伴真实项目试点 + 种子用户 cohort（经同意）+ 真实 PR 盲评；先测基线再定目标值，不先写死阈值。

<a id="changes"></a>
## 9. 与既有研究和旧结论的核对

本报告参考了仓库既有研究作为背景[[I13]](#i13)[[I14]](#i14)[[I15]](#i15)，并按 2026-12-18 仓库文档与外部页面重新核对，以下旧状态不再沿用：

- **旧研究（2026-11-16）**说 Janus 尚未提供「值班/手机访问/管家微信/Artifact/团队记忆/关于你/六个 Agent（含 OpenCode、Grok、Antigravity、Pi）」等；当前 README、词汇表与变更记录显示这些已落地[[I1]](#i1)[[I2]](#i2)[[I16]](#i16)。旧研究中的 P0/P1/P2 建议也需按当前状态重看：例如全局并发上限已存在（默认 8 Run/12 Agent 进程）[[I7]](#i7)；独立验证已有但非默认（O1 重定义）；值班已存在（不再把定时列新机会）；预算已被 ADR 20261121 明确删除（不列机会）。
- **旧研究（2026-11-16）**提到 Grok / Pi 内置运行时被删除、Grok 只可通过自定义 ACP 接入；当前 README 显示六种 Agent 均通过 ACP 接入（含 Grok、Pi、OpenCode、Antigravity）[[I1]](#i1)；但每个 Agent 在 `~/.janus` 下独立配置目录、不写用户配置、资源库仍有能力差异（antigravity/Pi 不能负责目标等）[[I1]](#i1)[[I2]](#i2)。
- **旧研究（2026-11-16）**对竞品的描述（Grok Bot 1.0 为 2025-11-02、Claude Code Agent Teams 实验、Antigravity `/swarm` preview 等）部分仍有效，但 **2026 年外部变化**（Cursor→Grok Build/SpaceX、Conductor→Meta/云关停、Claude dynamic workflows GA、Codex app macOS/Windows、ChatGPT dots、Claude Cowork 并入 Claude、GitHub Agents tab/Enterprise controls/Claude+Codex preview）已更新到本报告[[E04]](#e04)–[[E38]](#e38)。
- **既有研究（2026-12-14）**已采纳「关于你」常驻、两节只认用户原话、共用 BM25；不采纳向量检索、对话自写记忆、团队记忆常驻、自动整理出 Skill；本报告不把这些重新提为机会，尊重这些结论[[I15]](#i15)。
- **既有研究（2026-12-08）**对会话体验（Zed/JetBrains/Lody 对照）的整改项属于对话 UX，不是本次市场机会；本报告只把它列为体验短板背景[[I14]](#i14)。
- 本报告新增（相对旧研究）：按 2026-12-18 最新外部证据重构 10 个重点竞品与四类/相邻替代筛选；用 Stack Overflow 2026 与 GitHub Octoverse 2026 重写目标用户证据与痛点；用七维表与可持续性判断取代旧版五表；明确 ADR 边界后提出 O1/O2/O3（排除费用上限、强制验证、手机验收、主动打扰、多用户 SaaS、沙箱与跨平台为首选）；给出更具体的领先指标/待验证假设与证据缺口。
