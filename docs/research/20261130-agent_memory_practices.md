# Agent 记忆的做法

- 日期：2026-11-30。
- 对象：Janus 的团队记忆（当天 `main` 的 `orchestrator/memory.rs`、`db/memories.rs`，数据版本 22），对照编码 Agent 和记忆框架的记忆机制，以及 2026 年关于 Agent 记忆的评测和安全论文。
- 信息来源：各家文档、博客和源码（Codex 读本地源码 `ed33bb35af`，Nowledge Mem 读 `nowledge-co/community` 的插件源码），论文和本机 `~/.janus` 的只读查询，见文末「来源」。
- 范围限制：论文的数字来自各自的评测集，不能直接套到 Janus；各产品的行为以文档和源码为准，没有逐项在 Janus 里复现。本机数据只有 3 个工作区、5 条笔记，只用来说明现象，不用来下统计结论。

## 结论

分量最重的证据是 2026 年三篇针对编码 Agent 的评测：VibeMemBench 里 12 种记忆配置有 11 种不超过关闭记忆的基线，只有直接注入验证过的经验才有正收益；Delivered-Not-Used 在 8000 个回合里发现交付了记忆和没交付的解决率差不到 0.4 个百分点；MemDev-Bench 发现无关的历史会让本来能解决的任务失败。记忆系统没用，原因不是记得太少，而是交出去的条目不相关、已经过时，或者交了也没被用上。所以 Janus 的改进放在「笔记准不准、有没有被用上、出了错能不能找回」，不追求记得更多。采纳的设计见 [ADR：团队记忆记下依据和每个版本，整理可以撤销](../decisions/20261130-memory_sources_and_versions.md)，当前行为见[团队记忆](../domains/20261123-project_memory.md)。

## 调研时 Janus 的现状

- 工作区级的笔记，存在 SQLite 的 `memories` 表；类型 4 种（事实、决定、坑、做法）；Agent 用 `remember` 写、写入即生效，用 `recall` 按关键词检索；只有整理能删；用户在工作区页查看、修改、删除或加入共享资料。
- 本机数据：3 个工作区共 5 条笔记，没有跑过整理。9 个目标和值班 Run 里，4 个有会话在开工时调用了 `recall`，大多不带参数列一次目录。5 条里有 2 条说的是「人」而不是「事」（一条持仓成本、一条「值班处理 issue 不弹用户问题」），现有类型放不下；有一条是某天收盘的基准快照，几天后就过时，没有任何标记。
- 读代码发现：笔记只记最后写它的人，整理改写后原作者和原 Run 都没了；`forget` 直接删行；`recall` 交出去的笔记没有记录；整理的提示里每个 Run 只有目标和交付摘要（各截到 200 和 600 字）。

## 外部现状

### 编码 Agent

- **Codex**：会话闲置 6 小时后另开模型从记录里提取，再由整理 Agent 合并成摘要注入每个会话；整理先读和上次的 git diff。Agent 只在用户明确要求时改记忆。用了要在回复末尾引用（`<oai-mem-citation>`），按引用计 `usage_count` 和 `last_usage`，30 天没用的不再进入整理。偏好要跨任务出现才写成偏好：用户说一次「先给我看计划」只能写成「这次要求」。读过外部内容（MCP、网页搜索）的对话可以配置为不进入记忆生成（`memories.disable_on_external_context`）。功能默认关闭。
- **GitHub Copilot Memory**：每条带代码引用（路径和行号），用之前按当前分支核对，矛盾就存更正版，核对通过就再存一次刷新时间；PR 合并率从 83% 升到 90%。90 天不用即过期。有用户审计约 310 条，只有 65% 准确。
- **Claude Code auto memory**：类型 user、feedback、project、reference；`MEMORY.md` 索引常驻（200 行或 25KB），正文按需读。用户投诉截断时截掉的是最新条目，旧记忆没有新鲜度提示。
- **Devin、Augment、Gemini CLI**：每条带来源会话和日期；Devin 的 Dreaming 会补上漏记的教训，整理每次改了什么都看得到。Augment 让记忆先进入待审再生效，人明确说的立即生效，推断的要重复出现才生效。

### 托管与框架

- **Anthropic Managed Agents**：每次修改生成不可变版本，记录哪个会话改的，保留 30 天，可以抹除；共享资料以只读方式挂载以防注入；Dreams 默认在副本上整理，原库不动。
- **Letta、Mem0、Zep / Graphiti、LangMem、Cognee**：Graphiti 用 `valid_at` / `invalid_at` 让旧事实失效而不删除；Mem0 写入前先取相似的旧记忆，再决定增、改、删或不动；LangMem 区分对话中写和事后在后台写；Letta 的 MemFS 每次修改都是一次提交。

### Nowledge Mem

- 原始会话（thread）和提炼的记忆分两层，记忆带 `source_pointer` 指回原文。
- 新旧记忆之间标 replaces、enriches、confirms、challenges，旗子分矛盾、过时、待核实，旧的不删。
- 每天一份 Working Memory 简报加 standing rules 在会话开头注入；插件在每条用户消息后附一句检索提醒，压缩上下文之前提醒先存。
- 8 种类型含 preference；可以给记忆打 0.1 到 1.0 的重要度；把多条记忆合成综述（crystals），由过往工作编成 Skill 并记录用得好不好。
- 团队空间的规则是不自动扩大可见范围。

### 论文

- **评测**：VibeMemBench、Delivered-Not-Used、MemDev-Bench（见结论）；STALE 和 Memory Trust Gap 发现过时的笔记看起来较新时危害最大，给笔记加上时间和来源元数据有用；Causal Memory Policy 指出从没被检索的记忆无法估计价值，不能据此自动删除。
- **偏好的副作用**：Memory-induced tool drift 发现偏好类记忆会在无关场景里悄悄改变 Agent 的做法，8 个模型的退化率 0.38 到 0.83。
- **整理丢掉来源**：MemLineage 记录每条记忆从哪些来源派生；Authority collapse 在 49 种配置里有 48 种在整理时丢掉权限约束；Compaction Laundering 发现压缩会把不可信内容「洗」成可信的，保留说话人这一点必须在代码里做。
- **记忆投毒**：MINJA、Unit 42 的间接提示注入、MPBench 和 OWASP ASI06 都把摘要和整理列为投毒入口，要求来源可查、能回滚。
- **写入分流**：SAGE 按新颖程度决定新写还是并入旧的。

## 对照 Janus

| 编号 | 借鉴 | 采纳的做法 | 可能的问题 |
| --- | --- | --- | --- |
| M1 | Copilot 的代码引用和使用前核对；STALE、Memory Trust Gap | `refs` 依据的文件，读到时写明变没变；每条写明写于几天前、之后交付了几个任务 | 常改的文件一直显示「不一样了」；改名显示为「不在了」；Agent 不填就没有这层保护 |
| M2 | Managed Agents 的版本；Graphiti 失效不删；OWASP ASI06 要求回滚 | `memory_revisions` 存每个旧版本；整理删掉的 30 天内可恢复；用户删除仍是彻底删除 | 多一张表；整理删掉的敏感内容还留 30 天 |
| M3 | Devin 的来源链接；MemLineage；Authority collapse | 来源分最初和最后两层，由历史推出；`forget` 的 `into` 把被并的来源算到留下的那条 | 整理不填 `into` 时合并关系就断了 |
| M4 | Codex 的「后来的纠正优先」；Augment 人给的优先 | 用户改过的笔记整理不能改写也不能删（代码拦截）；用户删掉的标题告诉下一次整理 | 用户改过的笔记过时了只能由用户修 |
| M5 | Codex 的 `usage_count`；Delivered-Not-Used | `memory.recalled` 记下交给会话的笔记，次数从事件算出 | 检索到不等于用上；不用于排序以免自我强化 |
| M6 | Copilot 过期、Codex 30 天不进整理；Causal Memory Policy | 长期没被检索的标给整理判断，不自动过期 | 低频但关键的笔记可能被误删，靠说明和恢复兜底 |
| M8 | Claude Code 的 user / feedback；Codex 的偏好规则；Nowledge 的 preference | 新类型 `preference`，写原话、场合和范围，一次的要求不写成长期偏好 | tool drift：偏好在无关场景改变做法；个人信息进入笔记 |
| M9 | Codex 第一阶段提取；Devin Dreaming；LangMem 事后写 | 整理的提示补上用户说的话、返工和没通过的核对，标明说话人 | 输入变长；用户贴进来的外部文字也算「用户说」 |
| M10 | Mem0 写前取相似；SAGE；Nowledge「先搜，已有就更新」 | 新写时列出相近的笔记，提示并入，不拦截 | 关键词相近度粗，常见词会误报 |
| M11 | Claude Code、Devin 不记会话摘要和任务状态 | 说明点名不记进度、PR 号、某一天的数据 | 说明变长 |
| M12 | Codex 读取提示：反复出错时重查；Nowledge 检索信号 | `instructions` 那一行加上「卡住时（反复失败、行为奇怪）」 | 搜得更勤，读进来的不相关笔记也更多 |
| M14 | Codex `disable_on_external_context`；Managed Agents 只读挂载；Unit 42 | 写之前读过网页或资源库 MCP 工具的，这一版标 `external`，合并时跟着走 | 研究类会话几乎都上网，标记会很常见；识别不全 |
| M15 | Anthropic Dreams 在副本上整理；Devin 能看改了什么；Copilot Dreaming 被批评不能撤销 | 整理页逐条列出改动和前后版本，可以整次撤销 | 之后有新写入时只能部分撤销 |

## 不采纳

- **会话开始时由 Janus 检索一次（M13 的 B）、常驻摘要（C、N4）**：和按需检索的决定相反；Delivered-Not-Used 和 MemDev-Bench 说明系统送过去的笔记大多不相关，不相关的还会有害；Claude Code 和 Codex 的用户都在投诉常驻内容截断和过时。
- **Agent 交回「用上了哪几条笔记」（M7）**：负责人的交付是正文，覆盖不全；先看检索记录攒一段时间再说。
- **跨工作区的个人记忆（M16）**：股票研究工作区的持仓会出现在写代码的工作区；对话要先有记忆工具；跨工作区的规则可以写进数字员工的指令。
- **向量检索、知识图谱、实体抽取（N1）**：一个工作区最多 300 条短笔记，关键词打分足够；嵌入模型或外部服务会扩大信任边界。
- **重要度打分（N2）**：写入的 Agent 自评没有校准，检索记录是观察到的事实。
- **每条写入先等用户批准（N3）**：逐条批准笔记就攒不起来，改为靠依据核对、版本、外部内容标记和整理的撤销控制错误。
- **搜索历史 Run 原始记录的工具（N5）**：要新增工具并处理历史 Run 的权限和体量；先用来源指回最初的 Run 和整理的输入补全。
- **整理产出综述、Skill，或提议修改共享资料（N6）**：要给整理新的交付通道；已有交付时的「建议更新共享资料」。
- **按时间自动过期（N7）**：低频但关键的笔记会被误删。
- **重新打开 Claude Code 和 Codex 自带的记忆（N8）**：都是单人、单 Agent 的记忆，会把同一工作区的知识分散，也不经过来源和凭据检查。

## 来源

- Codex：本地源码 `openai/codex` `ed33bb35af`（memories 相关模块），2026-11-30 读取。
- GitHub Copilot Memory：<https://docs.github.com/en/copilot/concepts/agents/copilot-memory>，<https://github.blog/ai-and-ml/github-copilot/building-an-agentic-memory-system-for-github-copilot/>
- Devin：<https://docs.devin.ai/product-guides/memory>，<https://cognition.com/agent-memory-repo>
- Augment：<https://www.augmentcode.com/blog/how-we-built-memory-review>，<https://docs.augmentcode.com/cosmos/experts-code-review-memory>
- ChatGPT：<https://help.openai.com/en/articles/8590148-memory-in-chatgpt>
- Letta：<https://docs.letta.com/v1-sdk/memory/shared-memory>，<https://www.letta.com/blog/our-next-phase/>
- Mem0：<https://github.com/mem0ai/mem0>，<https://mem0.ai/blog/introducing-openmemory-mcp>
- LangMem：<https://langchain-ai.github.io/langmem/concepts/conceptual_guide/>
- Cognee：<https://docs.cognee.ai/python-api/memify>；CrewAI：<https://docs.crewai.com/en/concepts/memory>；Cline：<https://docs.cline.bot/best-practices/memory-bank>
- Nowledge Mem：<https://mem.nowledge.co/docs>，<https://mem.nowledge.co/docs/memories>，<https://mem.nowledge.co/docs/advanced-features>，<https://github.com/nowledge-co/community/tree/main/nowledge-mem-claude-code-plugin>
- MemDev-Bench：<https://arxiv.org/pdf/2610.27524>
- OWASP ASI06：<https://genai.owasp.org/agentic-applications-2026/asi06-memory-context-poisoning/>
- Unit 42：<https://unit42.paloaltonetworks.com/indirect-prompt-injection-poisons-ai-longterm-memory/>
- 其余论文（VibeMemBench、Delivered-Not-Used、STALE、Memory Trust Gap、Memory-induced tool drift、Causal Memory Policy、SAGE、MemLineage、Authority collapse、Compaction Laundering、MINJA、MPBench）按名字列出：调研时由检索代理读到的链接没有逐条留存，引用其数字前要重新核对原文。
