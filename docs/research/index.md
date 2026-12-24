# 研究文档索引

> 上级索引：[工程文档](../index.md)

## 范围

本分类记录外部产品、论文和社区进展的定期观察，以及从中得出的、给本项目的借鉴建议。报告描述的是外部事实和判断，不是 Janus 当前实现；当前行为以其余分类为准。

## 文档列表

定期观察每期一篇，文件名的日期是报告日，标题后写这一期的重点；专题研究按主题单独成篇。

### 定期观察：多 Agent 协作

2026-11-10 至 11-30 共 9 期，之后不再续写。

- [2026-11-10 多 Agent 协作：首期观察与分级建议](20261110-multi_agent_collaboration.md)：Anthropic、OpenAI、Microsoft 等一周的进展，按 P0 / P1 / P2 分级给出借鉴建议。阅读时机：评估显式中断、成本账本、证据分级、安全审查模板或紧急停止。
- [2026-11-11 多 Agent 协作：X 直接抓取补充](20261111-multi_agent_collaboration.md)：读 X 后补充 Antigravity `/swarm`、1,000-Agent 实验和并行小队论文，修正上一期结论并新增验证者模式。阅读时机：评估验证者角色、子任务拆分或可保存的编排模板。
- [2026-11-12 多 Agent 协作：千 Agent 的启动瓶颈与 Git 锁](20261112-multi_agent_collaboration.md)：大规模启动的瓶颈、Git 索引锁和成本可见性，建议只读 Git 探测、启动并发上限和 CI 门禁。阅读时机：评估会话启动并发、只读 Git 探测或 CI 合并检查。
- [2026-11-24 多 Agent 协作：Claude Ship 与受保护文件](20261124-multi_agent_collaboration.md)：Claude Ship 的三 Agent 审查、Codex Guardian、ACP 1.35 的归因字段，建议交付时单列受保护路径。阅读时机：评估受保护路径提示、独立验证默认提醒或 ACP 归因字段时。
- [2026-11-25 多 Agent 协作：MCP 服务器的 Skill 与宿主支持](20261125-multi_agent_collaboration.md)：Claude Code 加载 MCP 服务器的 Skill 但 Janus 路由接不上，另有大规模 swarm 实验，并复核上一期建议。阅读时机：评估 Skills over MCP 的宿主支持、团队规模或重启续接策略时。
- [2026-11-26 多 Agent 协作：长会话变陈旧与 `/plugin`](20261126-multi_agent_collaboration.md)：新鲜上下文、结果展示要连带证据、ACP 的 `speed` 类目，追加复核 `claude-agent-acp` 的 `/plugin`。阅读时机：评估负责人长会话分段、看板结果的显示程度、Fast mode 或 `/plugin` 时。
- [2026-11-27 多 Agent 协作：MCP 发布节奏与配对设备](20261127-multi_agent_collaboration.md)：MCP 定下六个月的发布节奏、第三方 MCP 返回里夹带指令、配对设备的信任边界对照，追加复核「Claude 破坏 ML 研究」。阅读时机：评估 MCP 协议升级时机、`janus-tools` 说明里的第三方文字或配对设备的凭据时。
- [2026-11-29 多 Agent 协作：破坏指控的回应与配额计价](20261129-multi_agent_collaboration.md)：Anthropic 回应「Claude 破坏工作」、Antigravity 配额计价的变化，上一期建议无状态变化。阅读时机：评估破坏指控的证据、订阅型 Agent 的配额计价时。
- [2026-11-30 多 Agent 协作：Codex 原生 multi-agent runtime](20261130-multi_agent_collaboration.md)：Codex alpha 的 multi-agent runtime 修整、Perplexity 的多智能体模式，上一期建议无状态变化。阅读时机：评估原生 multi-agent runtime 的审批与共享目录、多 Agent 任务的成本可见时。

### 专题研究

- [2026-11-16 magpie 的资源库](20261116-magpie_library.md)：magpie 怎样统一管理指令、MCP、Skill 并写进各 Agent 的配置，Janus 采纳和不采纳的部分。阅读时机：扩展资源库的资源类型，或评估 MCP 检测、MCP 路由、子代理。
- [2026-11-16 Agent Team 市场与 Grok Bot 研究](20261116-agent_team_market_landscape.md)：Grok Bot、Claude Code Agent Teams、OpenAI、Antigravity、GitHub Agent HQ 等的对比和给 Janus 的分级建议。阅读时机：评估 Agent Team 产品能力、验证者、成本预算、并发、编排模板或主动运行。
- [2026-11-17 动态数字员工与资源装配](20261117-dynamic_digital_workers.md)：负责人按任务创建临时成员并装配 Skill / MCP 的可行性、授权和分阶段建议。阅读时机：评估动态组队、临时成员或任务级资源附加。
- [2026-11-20 MCP 路由的通行做法](20261120-mcp_router_practices.md)：对照 MCP 规范、网关和 Agent 的工具搜索检查 `janus-tools`；采纳的部分落在[资源库：MCP 路由](../domains/20261116-resource_library.md#mcp_router)。阅读时机：评估工具搜索、MCP 协议升级或工具定义审核。
- [2026-11-20 Skill 路由的通行做法](20261120-skill_routing_practices.md)：对照 Agent Skills 规范、各 Agent 的 Skill 列表预算和检索论文检查 `janus-skills`；采纳的部分见 [ADR：Skill 路由是一份按需查找的目录](../decisions/20261120-skill_catalog.md)。阅读时机：评估 Skill 检索或资源库变大后的目录方式。
- [2026-11-20 Vercel Board 与 Janus 的工作台演进](20261120-vercel_board_workbench.md)：对照两者的身份、事件、任务与外部同步，给出工作台的目标形态。阅读时机：设计服务端收件箱、GitHub issue 入口、PR 交付或手机访问时。
- [2026-11-20 Vercel Board 模板源码研究](20261120-vercel_board_templates.md)：沿 factory 和 swarm 模板追踪从 issue 到 PR 的分流、执行、审查和跟进。阅读时机：核对凭据隔离、仓库权限、自动化预算和人工决策位置时。
- [2026-11-21 Codex 怎样用 git worktree](20261121-codex_worktrees.md)：读 Codex 源码和文档的两份报告，可借鉴的是 git 调用的加固和 worktree 的清理策略。阅读时机：改动 worktree 的创建、清理或 git 调用环境时。
- [2026-11-24 MCP 扩展进展与 Janus MCP 路由对照](20261124-mcp_skills_tasks_elicitation.md)：Skills over MCP、Tasks、Elicitation 和 Events 的进展，逐项对照 `janus-tools` 的能力声明。阅读时机：评估是否引入 MCP 的这些扩展或协议 `2026-07-28` 时。
- [2026-11-27 Coding Agent 怎样组队：七种团队协作方案的源码研究](20261127-coding_agent_team_architectures.md)：读七个产品的源码和发布包，按任务、通信、工作区、模型路由、失败恢复、验证六个维度比较，给出值得评估和不建议引入的项。阅读时机：评估借鉴这些产品的设计，或改动停滞检测、重试计数和 `owns` 冲突规则时。
- [2026-11-30 Agent 记忆的做法](20261130-agent_memory_practices.md)：对照各家编码 Agent 和记忆框架、评测与投毒论文，列出团队记忆借鉴和不采纳的部分；采纳的部分见 [ADR：团队记忆记下依据和每个版本](../decisions/20261130-memory_sources_and_versions.md)。阅读时机：评估团队记忆的注入、检索、过期或外部记忆服务时。
- [2026-12-03 端到端测试的提速与覆盖](20261203-e2e_speed_and_coverage.md)：量出 `just e2e` 的时间花在哪，对照各家的提速和覆盖率做法，列出采纳和不做的部分。阅读时机：`just e2e` 变慢要找原因，或评估端到端测试的调度、构建和覆盖率工具时。
- [2026-12-08 ACP 客户端的会话体验](20261208-acp_client_ux.md)：读 Zed、Lody、JetBrains 和其他 ACP 客户端的源码与文档，对照 Janus 的会话页，按 P0 / P1 / P2 列出整改项 U1–U23，另补斜杠命令和在会话里查看 Skill、MCP 的整改项 U24–U31，以及不采纳的部分。阅读时机：改动会话流、工具调用、审批或表单卡片、待发送区、斜杠命令、会话里的资源显示、错误显示、`initialize` 的能力声明，或评估 ACP 新能力时。
- [2026-12-09 Artifacts：Open Artifacts 与 magpie](20261209-artifacts.md)：两种让 Agent 把页面交给用户看的做法，Janus 采纳 magpie 的不可变版本和工具发布，不做守护进程和页面运行时。阅读时机：评估给 Artifacts 加分享、运行时接口或新的打开方式时。
- [2026-12-14 对话、团队和管家的记忆打通](20261214-memory_across_parts.md)：对照 Anthropic 的记忆文章、各家产品怎样在不同场景间共享个人记忆和本地检索的做法，采纳「关于你」常驻、两节只认用户原话、共用切词和 BM25；采纳的部分见 [ADR：对话、团队和管家共用「关于你」](../decisions/20261214-about_you.md)。阅读时机：评估会话带上哪些对用户的了解、记忆的作用域，或要不要上向量检索时。
- [2026-12-18 竞品、目标用户、定位差异与三个机会](20261218-competitive_positioning.md)：按 2026-12-18 的公开一手资料对照 Claude Code、Codex、Cursor/Grok Build、Antigravity、GitHub Agent HQ、Orca、Conductor、Grok Bot、ChatGPT dots、Claude Cowork 10 个竞品，给出目标用户与痛点、七维定位差异、市场侧成功指标和三个机会（用户可选的独立验证质量门禁、可复用的团队打法模板、本地跨模型变更审阅）。阅读时机：定义产品范围与市场侧成功标准，评估独立验证策略、编排模板或变更审阅入口，或说明 Janus 与竞品的定位差异时。
- [2026-12-22 在 macOS 虚拟机里跑锁屏时跑不了的界面测试](20261222-e2e_in_macos_vm.md)：锁屏只影响 4 处检查，用 Tart 开一个不锁屏的虚拟机补上它们的方案、试验标准和安全约束，以及以后有 Windows 版时怎么测；写成时还没有试验；2026-12-23 照更大的范围做过，当天撤回，见[ADR](../decisions/20261223-e2e_in_vm.md)。阅读时机：考虑 Windows 版的测试，或评估锁屏时怎样跑界面测试、要不要单独的测试机时。

## 约定

- 文件名用 `YYYYMMDD-<主题>.md`，日期是报告日。定期观察覆盖上一次报告到当天，专题研究按主题单独成篇。
- 每份报告开头写明覆盖窗口、信息来源和抓取限制。
- 结论尽量落到具体文档章节或代码位置；没有核实的内容标注「未确认」，不写成事实。
