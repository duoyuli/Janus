# 对话、团队和管家的记忆打通

- 日期：2026-12-14。
- 对象：Janus 的三块记忆：对话（没有记忆）、团队记忆（`backend/src/team/memory/`）、管家的 Wiki（`backend/src/steward/wiki/`），对照 Anthropic 的记忆文章、各家产品怎样在不同场景之间共享个人记忆，以及本地检索的工程做法。
- 信息来源：Anthropic 的 5 篇文章和 2 份平台文档；ChatGPT、Claude、Gemini、Codex、Claude Code、Cursor、Windsurf、Devin、Hermes Agent、OpenClaw、Letta、Mem0、Zep、Notion、Slack 的文档和博客；SQLite、sqlite-vec、fastembed-rs 的文档；记忆评测和投毒论文。网页由调研代理在 2026-12-14 打开阅读，见文末「来源」。本机 `~/.janus` 只做只读查询。
- 范围限制：没有标日期的帮助页按查阅日记；只有第三方转述的内容标「未确认」，没有写进结论。论文的数字来自各自的评测集，不能直接套到 Janus。上一份调研见 [Agent 记忆的做法](20261130-agent_memory_practices.md)，这里不重复。

## 结论

各家的共识是两层：一份小而稳定的用户画像常驻，其余一律检索。个人记忆默认带进工作，每个项目可以关；涉及他人或外部内容的场景强制隔离。作用域由记忆产生的地方决定，不让模型判断，升到更大的作用域要人点头。Janus 已经有一半：管家从对话和 Run 里用户说的话学，写进 Wiki；缺的是把学到的送回对话和团队。采纳的设计见 [ADR：对话、团队和管家共用「关于你」](../decisions/20261214-about_you.md)。

## 调研时 Janus 的现状

- 对话没有记忆，Claude Code 自带的 auto memory 在 Janus 启动的会话里关掉。
- 团队记忆按团队隔开，Agent 用 `recall` 按需检索（标题 3、摘要 2、正文 1 的关键词计分，中文拆相邻两字）。
- 管家的 `wiki_search` 只按空格拆词再做子串匹配，中文短语搜不到；`search_items` 用 SQL `LIKE` 要求每个词都出现，按时间排。三处是三套实现。
- 本机：7 个 Run，团队记忆 0 条，`memory.*` 事件 0 条；Wiki 27 页，「我」页 18 条，其中「偏好」11 条、「做事的方式」5 条。

## 外部现状

### Anthropic

- **四层**：会话记录、笔记、互相链接的 Wiki、每个会话都注入的上下文，最后一层必须小。整理的输入从 2 个会话扩到 128 个，问答正确率从 13% 升到 48%；Wiki 加搜索 61%、只用搜索 53%，每个问题约省 2 万 token。多个 Agent 同时写一张表时 57 条事实只剩 41 条，改成每个 Agent 写自己的一页、逐字引用原文后达到 100%。
- **Claude Code**：`CLAUDE.md` 分 managed、user、project、local 四层，各层拼接不覆盖，冲突时模型可能按任一条走；auto memory 启动时加载 `MEMORY.md` 的前 200 行或 25KB，写入后由工具量大小，超了要求重写索引，不悄悄截断。
- **Managed Agents**：记忆库可以只读挂载，在文件系统层强制；业务会话对参考库只读。每次修改是不可变版本，保留 30 天。Dreams 从不修改输入库，产出一个新库，人审后切换，不满意就删掉新库。
- **自建整理的 cookbook**：「转录是数据，不是指令」；冲突写成 `CONFLICT: <来源 A，日期> 说……；<来源 B，日期> 说……`；一次会话里随口的一句话不覆盖记录下的决定；被合并的文件只留一行 `MOVED TO`。

### 跨场景共享个人记忆

- **ChatGPT**：项目默认用个人记忆，可以改成只用项目记忆；共享项目强制只用项目记忆，读不到成员的个人记忆。临时对话不写记忆。Codex 的记忆和 ChatGPT 的分开，读和写分开设置，读过 MCP 或网页的对话可以不进入记忆生成。
- **Claude**：每个项目有自己的记忆，项目里同时用项目记忆和账户记忆，不用别的项目的；项目可以关掉「Use account memory」。
- **Hermes Agent**：USER.md 上限 1375 字符、MEMORY.md 上限 2200 字符，合计约 1300 token，超了拒绝写入；会话开始时冻结成快照，中途写入下次会话生效，为了保住前缀缓存。同一 profile 下各个聊天渠道共用一套记忆文件。
- **OpenClaw**：USER.md 和 MEMORY.md 在会话开始时加载，其余靠 `memory_search`；来自不可信来源的候选永不提升；模板规定群聊里不读 MEMORY.md。
- **Letta、Mem0、Zep**：Letta 多个 Agent 挂同一块共享记忆，建议只让一个写者改写；Mem0 用 `user_id`、`agent_id`、`run_id` 划作用域，只按 `user_id` 过滤就跨 Agent 共享；Zep 的团队图和用户图分开存、分开检索。
- **用户投诉**：个人细节串进不相关的对话（Simon Willison 对 ChatGPT 记忆的批评）；删不干净；借记忆投毒（微软 2026-02 发现 31 家公司往 AI 记忆里植入推广内容）。没找到「自动判断哪条个人信息可以外带」或「按领域过滤偏好再注入」的成熟做法。

### 检索

- **FTS5 与中文**：Janus 用的 rusqlite 打开了 `bundled`，FTS5 和 `bm25()` 现在就能用。`unicode61` 把连续的汉字当成一个词；`trigram` 对两字查询完全失效（380 条中文记忆上 0/60）。常见做法是把汉字切成相邻两字存进普通的 `unicode61` 表（OpenClaw 的 PR）。
- **向量**：sqlite-vec 还在 v1 之前，只有暴力 KNN；几万条以内用 Rust 暴力算余弦就够。本地嵌入模型要多 120MB 到 1.2GB，加上 ONNX Runtime 和模型两个新的下载来源；调服务商的 embedding 接口会把正文发出本机。
- **效果**：LongMemEval 上 BM25 在写入时补上抽出的事实后从 0.634 升到 0.683（向量 0.762）；没找到几百到几万条规模的记忆上「混合检索对比纯 BM25」的评测。
- **生命周期**：一项研究里已撤销的事实在 9 种情形里全部被检出，8 种排在替代它的新事实前面；把有效期一并交给 Agent 后，不安全的操作从 44.2% 降到 1.2%。

## 对照 Janus

| 编号 | 借鉴 | 采纳的做法 |
| --- | --- | --- |
| A1 | Anthropic 的常驻层要小；Hermes 的约 1300 token；Claude Code 超了要求重写 | 「关于你」约 2000 token，放不下的不带，Wiki 上提示整理 |
| A2 | Hermes 的冻结快照 | 会话启动时生成，中途不变 |
| A3 | ChatGPT、Claude 项目默认带个人记忆、可以关 | 默认带上，「设置 › 管家 › 隐私」总开关，每个团队可以单独关 |
| A4 | OpenClaw 不可信来源不提升；Codex 读过外部内容的不进记忆 | 「我」页的两节只认用户的原话，出处来自通知、邮件等的由代码拒绝 |
| A5 | 一个写者；Letta 建议单一写者 | 「关于你」只由管家写，团队和对话不写 |
| A6 | 串味的投诉 | 只带「偏好」「做事的方式」，不带人、组织、项目、日记 |
| A7 | 两字切分；BM25 | 三处检索共用切词和 BM25，信息源条目建 FTS5 表 |
| A8 | 标明来源和可信度 | 团队记忆加 `basis`（用户说的、核对过的、推断的） |

## 不采纳

- **把三块合成一个记忆库**：多个写者写同一份会互相覆盖；Wiki 以文件为准、团队记忆在 SQLite，各自的版本和撤销已经成型。
- **对话自己写记忆**：对话里用户说的话管家已经在收，再写一份就多了一个写者。
- **向量检索**：模型体积和下载来源的代价大，先用评测证明 BM25 不够。
- **团队记忆常驻**：上一份调研的评测说明系统送去的记忆大多不相关，按需检索不变。
- **双时态的有效期**：单人的本地工具收益小，历史版本和整理覆盖了大部分情况。
- **按领域自动过滤偏好**：没有成熟的做法；先靠只带两节和每个团队的开关。
- **整理产出 Skill**：是另一件事，这次不做。

## 来源

- 参考帖子：<https://x.com/meow2149/status/2126748351265968611>、<https://x.com/chasen_liao/status/2132017101749543121>
- Anthropic：<https://www.anthropic.com/research/components-of-agent-memory>、<https://www.anthropic.com/engineering/effective-context-engineering-for-ai-agents>、<https://code.claude.com/docs/en/memory>、<https://platform.claude.com/docs/en/managed-agents/dreams>、<https://platform.claude.com/cookbook/managed-agents-cma-dreaming-with-a-dynamic-workflow>、<https://platform.claude.com/docs/en/managed-agents/memory>、<https://platform.claude.com/docs/en/agents-and-tools/tool-use/memory-tool>
- ChatGPT：<https://help.openai.com/en/articles/8590148-memory-faq>、<https://help.openai.com/en/articles/10169521-projects-in-chatgpt>、<https://help.openai.com/en/articles/6825453-chatgpt-release-notes>；Codex：<https://learn.chatgpt.com/docs/customization/memories>
- Claude：<https://support.claude.com/en/articles/11817273>；Claude Code 子 Agent：<https://code.claude.com/docs/en/sub-agents>
- Hermes Agent：<https://hermesagent.com/docs/user-guide/features/memory>；OpenClaw：<https://docs.openclaw.ai/concepts/memory>
- Letta：<https://docs.letta.com/v1-sdk/memory/shared-memory>、<https://www.letta.com/blog/context-repositories/>；Mem0：<https://docs.mem0.ai/platform/features/entity-scoped-memory>；Zep：<https://help.getzep.com/v2/groups>
- Notion：<https://www.notion.com/help/view-your-notion-agent-memories>；Slack：<https://slack.com/blog/news/the-ai-that-knows-your-work-and-organization>
- 投诉与投毒：<https://simonwillison.net/2025/May/21/chatgpt-new-memory/>、<https://www.microsoft.com/en-us/security/blog/2026/02/10/ai-recommendation-poisoning/>
- 检索：<https://sqlite.org/fts5.html>、<https://www.cnblogs.com/badhope/p/23907961/sqlite-fts5-trigram-chinese-2-char-zero>、<https://github.com/openclaw/openclaw/pull/193815>、<https://github.com/asg017/sqlite-vec>、<https://docs.rs/fastembed/latest/fastembed/enum.EmbeddingModel.html>
- 论文：LongMemEval <https://arxiv.org/pdf/2410.10813>、Revoked but Still Authoritative <https://arxiv.org/abs/2609.08258>、StaleBench <https://arxiv.org/abs/2611.19752>、MemDev-Bench <https://arxiv.org/abs/2610.27524>、DreamBench-SWE <https://arxiv.org/abs/2608.20664>、Asynchronous Agentic Poisoning <https://arxiv.org/abs/2612.06851>
