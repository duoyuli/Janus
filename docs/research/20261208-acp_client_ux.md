# ACP 客户端的会话体验：对照 Zed、JetBrains、Lody 的整改方案

- 日期：2026-12-08。
- 对象：ACP 客户端怎样呈现 Agent 会话，包括会话流、工具调用、diff、审批与表单、输入框、计划与控制项、异常状态、历史、通知和用量，以及斜杠命令和用斜杠命令查看 Skill、MCP（[斜杠命令与资源查看](#slash)，同日补充）。对照的是 Janus 当天 `chore/tech-debt` 分支的 macOS 应用、Web 客户端、`backend/src/run_view/` 和 `backend/src/orchestrator/turn.rs`。
- 信息来源：
  - 浅克隆的源码：Zed `56a9b85`；Lody `b826ca4`、`acp-extension-core` 0.4.0、Lody 的 iOS 客户端 `ee3eb72`；协议仓库 `agentclientprotocol/agent-client-protocol` `1041d6c`，包括规范、RFD、schema 和 registry；`claude-agent-acp`、`codex-acp` 的 `docs/` 和命令相关的 `src/`；`pi-acp`；Codex CLI 的 `codex-rs/tui`；Toad、agent-shell、CodeCompanion.nvim、Obsidian Agent Client、aizen、Agmente。
  - JetBrains 的官方文档、博客、插件更新日志和 YouTrack issue。
  - 来源清单在文末。
- 范围限制：
  - 只读源码，没有构建或运行任何一个客户端。
  - JetBrains AI Assistant 和 Air 是闭源的，相关结论只来自公开文档和 issue。
  - Lody 的部分源码细节由子代理读出，只抽查过其中几处。
  - 标「未确认」的内容没有核实。
  - Janus 现状里的行号对应当天的工作区：基于提交 `7dd171ce`，含 `chore/tech-debt` 上还没提交的改动（如审批选项改用 `PermissionKind`）。

<a id="conclusion"></a>
## 结论

Janus 会话页的骨架已经和 Lody、JetBrains Air 是同一路数：按轮折叠、服务端写好摘要、请求卡片停在输入框上方、插话和排队分开。差距不在页面结构，在三处：

1. **数据在落库时就被截断或丢掉，界面画不出来。**
   - 长回复超过 8000 字丢结尾。
   - 工具调用的输出只留 300 字，输入只留 240 字。
   - `_meta` 在合并工具调用更新时被丢掉。
   - `max_tokens`、`refusal` 这类结束原因被当成正常结束。
2. **Agent 已经发来、或者声明一下就会发来的结构化信息没有接。**
   - Janus 在 `initialize` 里声明了 `_meta.jetbrains.air`，但没写 `version` 和 `capabilities`。`claude-agent-acp` 因此已经把 Janus 当作 AIR 客户端，审批标题、`defaultToNo`、命令说明、模式的放权程度这些字段一直在发，Janus 没有读。
   - 要按能力开启的结构化错误、后台任务、本轮改动清单，Janus 拿不到。
   - 标准协议 2026 年稳定的 `notice`、`compaction_update`、`plan_update`、`subagent_update`，Janus 也一个都没声明。
3. **工具调用、审批、错误这几类卡片，信息密度和键盘操作落后于 Zed。**
   - 工具调用没有类型图标，文件不能点开，没有耗时和退出码。
   - 审批定位不到对应的工具调用，没有快捷键。
   - 错误只是一行原始报错，没有分类，也没有恢复按钮。
4. **斜杠命令只是 Agent 命令的转发，会话里看不到资源。**
   - Janus 没有自己的命令。资源库的 Skill 在路由后面，不在 `/` 列表里。
   - 会话用着哪些 Skill、MCP 服务器，哪个没准备好、调用出了什么错，会话里都看不到。
   - 排队的命令会和别的排队消息拼成一条提示发出去，排在后面的命令不会执行。

整改分三批，斜杠命令单独一组：

- **P0：修正确性。** 截断、插话的重复送达、结束原因、写死在事件里的中文、`_meta` 丢失、排队的命令被拼接。
- **P1：补能力声明，重做工具调用、审批、错误和排队这几类卡片。**
- **P2：会话列表、diff 审阅、子 Agent、登录状态和 ACP v2 的准备。**
- **斜杠命令（U24–U31）**：查看和管理资源的主入口仍是设置 › 资源库，这和各家一致。在会话里加 `/janus:skills`、`/janus:mcp`，就地查看这个会话在用什么。

不做的有五项：客户端的 fs 和 terminal 能力、实时逐 hunk 接受或拒绝、客户端记住「始终允许」、团队交接、手机的 Live Activity。理由见[不采纳的部分](#not_adopted)。

<a id="external"></a>
## 各家的做法

只列和 Janus 整改相关的做法。各家完整的源码位置在调研过程的工作笔记里，这里只给关键入口。

<a id="ext_stream"></a>
### 会话流与折叠

| 做法 | 谁 | 入口 |
| --- | --- | --- |
| 一轮结束后，回答之前的所有工作折成「Worked for 2m 13s」。进行中的一轮、被打断的一轮、只有工具没有回答的一轮保持展开。用户手动展开或收起的状态优先 | Lody、JetBrains Air | Lody `packages/components/src/components/ai-gui/AGENTS.md`「Turn Folding」 |
| 相邻的思考和工具调用合成一组，组头是摘要，例如「Ran 3 commands · Read 2 files」。状态用动词时态表达：进行中「Reading」加扫光，完成「Read」，失败标题变红。不堆图标 | Lody、agent-shell、aizen | Lody `ai-gui/assistant-turn-render-blocks.ts`、`view.tsx` 的 `TOOL_VERB_FORMS` |
| 思考块默认「流式时展开，结束后收起」，用户手动展开过的不收。另有 preview 档：限高加顶部渐隐 | Zed、Agmente | Zed `thread_view.rs` 的 `render_thinking_block` |
| 流式文本先进缓冲，每 16 ms 放出一段，目标是 200 ms 内把积压放完。Markdown 在后台解析，同一时间只跑一个任务，解析完成前继续显示上一次的结果 | Zed | `acp_thread.rs` 的 `StreamingTextBuffer`，`markdown.rs` 的 `append` |
| 50 ms 合并一次 chunk；遇到结构性更新先冲掉缓冲，保证顺序 | agent-shell、aizen | `agent-shell.el:5898-5935` |
| 滚动契约：在末尾时跟随；用户上滚立即停止跟随；插话和排队不移动视图；切换标签再回来，保持原来的阅读位置 | Lody | `specs/conversation-scroll.zh.md` |

<a id="ext_tools"></a>
### 工具调用

- **两级视觉**（Zed）：
  - 需要确认的调用、`edit` 和 `execute` 用带边框的卡片。
  - `read`、`search`、`fetch` 只是一行灰字：图标加标题。
  - 状态主要靠边框表达：失败、取消、拒绝改成虚线边框，加红色 ×。
  - 取消且没有任何输出的调用直接隐藏（`thread_view.rs` 的 `render_tool_call`）。
- **按 kind 配图标**：Zed、Obsidian、aizen 都这样做。规范说 `kind`「helps choose icons」。Lody 配了图标但只用文字标签，是有意的取舍。
- **终端卡片**（Zed `render_terminal_tool_call`）：
  - 头部是工作目录和命令，悬停可以复制命令。
  - 运行超过 10 秒才显示耗时。
  - 失败时悬停显示「Exited with code N」。
  - 输出被截断时，用一个图标说明「输出共 X，只回传了 Y 给 Agent」。
- **locations 可点**：
  - Zed：只有一个 location 时，整行标题可以点，打开文件并定位到行。
  - aizen：每轮结束有一张摘要卡，每个文件一行 `+/-`，点开在编辑器里打开。
- **截断时展示完整命令**（CodeCompanion）：一行摘要放不下时，另起代码块显示完整命令，避免 `| sh` 这样的结尾被藏起来。
- **工具调用约定**（`claude-agent-acp/docs/air-extensions.md`「Tool call contract」）：
  - 参数在 `rawInput`，结果在 `content`，命令输出走 terminal 通道。
  - 命令的说明文字放在 `_meta.jetbrains.air.commandTitle`。

<a id="ext_diff"></a>
### diff 与审阅

- **Zed 的活动条**：贴在输入框上方，从上到下依次是待确认的权限、计划、改动汇总（「Edits · N files」加 `+/-`）、排队消息。多文件审阅时可以逐 hunk 接受或拒绝。这建立在 Agent 通过客户端的 `fs/write_text_file` 写文件上（`agent_diff.rs`、`action_log.rs`）。
- **JetBrains Air**：
  - 审阅可以选范围：未提交的改动，或者到某个提交为止的全部改动。
  - 已看过的文件做标记。
  - 可以在行号旁写 Code Notes，用「Finish & Attach Comments」作为附件交回输入框，让 Agent 再改一轮。
  - 普通 ACP Agent 没有 diff 接受或拒绝，是 YouTrack 上反复出现的抱怨（LLM-27579）。
- **Lody**：
  - 每轮回复下方列「Edited N files」。
  - 右栏「Changes」显示整个会话的改动，默认对比 merge-base。
  - 行评论可以「Send to chat」。
  - 远程 diff 还在同步时显示「不可用」，不用最新快照去猜。
- **CodeCompanion**：diff 按大小分流，6 行以内内联，更长的开单独的窗口。
- **`agentFileChangeReport`**（AIR 扩展）：一轮结束时报告改过的路径，文档明说「不保证完整」，不覆盖 Bash 改的文件。

<a id="ext_requests"></a>
### 审批与表单

- **按钮照原样**：选项按 Agent 给的顺序和原文渲染，不改名、不合并。这是 Zed、Lody 的做法，也是规范要求：「始终」类决定由 Agent 记，`kind` 只是 UI 提示。
- **一个回答入口**（Lody、Obsidian）：
  - 请求卡片替换或钉在输入框上方，多个请求带「2/3」计数和翻页。
  - 对话里只留一行「Waiting for your answer」。
  - Obsidian 的审批卡和对话用同一个内容视图渲染工具调用，批准的就是记录下来的。
- **键盘**：
  - Zed：⌘Y 允许一次，⌘⌥Y 总是允许，⌘⌥Z 拒绝。快捷键只绑在第一个待处理的请求上。
  - Lody：Esc 只做单次拒绝；Enter 不批准，防止刚才打字时的回车误批。
  - Toad：`a` / `A` / `r` / `R`，Agent 没给的那种选项按了不生效。
- **默认项**：
  - Lody：「始终」类选项永远不能成为建议项。
  - AIR：`_meta.jetbrains.air.permission.defaultToNo` 为真时，焦点放在拒绝上。
- **滚出视口时**（Zed）：原卡片不在视口内时，活动条浮出「Awaiting Confirmation (N)」，带一份卡片副本和滚动按钮。
- **隐藏字符**：
  - Zed：命令或路径里有双向控制符、零宽字符时，禁用「允许」，并显示警告。
  - 规范 `security.mdx` 要求把这些字符显示出来。
- **多端回答**（Lody）：结果分三种，相同答案是 `accepted`；别处已经给了不同答案是 `conflict`，提示「It was already answered elsewhere」；请求已失效是 `stale`。

<a id="ext_composer"></a>
### 输入框、排队与插话

- **排队消息可以操作**：
  - 每条可以编辑、删除、「Send Now」。Zed、JetBrains Air、Lody 都有。
  - 当前轮结束后自动发第一条；用户正在编辑这一条时不发。
  - Lody 还冻结了排队时的运行配置，和当前选择不同时显示差异；Stop 只暂停队列，不清空。
- **插话的确认**（Lody `acp-extension-core`）：
  - 插话由 Agent 发 `steer_applied` 确认。
  - **只有被明确拒绝才退回普通队列。** 传输错误、超时一律记为 `delivery_unknown`，不自动重发；用户手动重发时要提示「原消息可能已执行」。
- **停止分两级**：先请 Agent 停，不行再结束进程。JetBrains 用户多次报告停止无效、界面卡在「Working」（LLM-26124）。Lody 在 Codex 上等 5 秒，ACP 请求还没结束就终止旧会话。
- **斜杠命令发送前校验**（Zed）：以 `/` 开头但不在 `available_commands` 里时，报错并列出可用命令，提示「想发普通消息就在 `/` 前加空格」。
- **按能力提供功能**（Zed）：Agent 不支持图片时，直接不接受粘贴和拖拽，不等到发送后才报错。

<a id="ext_plan_controls"></a>
### 计划与会话控制项

- **计划常驻在输入框上方**，折叠时只露「当前：……」和「还剩 N 项」（Zed、Obsidian、aizen）。
  - 标准的 `plan_update` 和 `plan_removed` 支持一个会话有多份计划，也支持 Markdown 计划带文件路径。
  - 客户端要声明 `clientCapabilities.plan`。
- **控制项按 category 分放**：
  - Zed：每个 category 取第一个上工具栏，其余进溢出菜单。
  - 切换后，用 Agent 返回的值存成默认值，不用请求的值，避免把被拒绝或被规范化的选择存下来。
  - 规范要求按 Agent 给的顺序显示，未知类型忽略。
- **放权程度统一配色**（AIR）：每个模式标 `_meta.jetbrains.air.kind`：`standard`、`plan`、`auto_review`、`full_access`，客户端据此统一图标和颜色。

<a id="ext_errors"></a>
### 异常状态

- **Zed**：
  - 运行中的错误分类成 Callout：限流、服务不可用、连接中断、输出达到上限、提示词过长、需要认证。每个都带一句下一步怎么做，以及 Retry 和 Copy。
  - 重试时显示「下次重试在 N 秒后（第 i 次，共 n 次）」。
  - 进程退出时附上 stderr 的尾部。
  - 断线后讲清「Agent 可能已经执行了，Zed 没有重发」。
- **JetBrains**：
  - `sessionFailure` 把错误写成对话里的一条记录，不是临时横幅。分 `service`、`limit`、`request`、`connection` 四类，按钮（`retry`、`login`、`new_session`）由适配器给出。
  - 出错时给「清理运行时后重试」和「Get ACP Logs」按钮。
- **Lody**：
  - 输入框上方的状态条按固定优先级只显示一条原因，带可以操作的按钮。
  - 「不知道 Agent 是否还在工作」直接说出来：「This device isn't receiving updates, so it can't tell whether the agent is still working.」
- **Toad**：每种非 `end_turn` 的结束原因各有一段说明。

<a id="ext_history"></a>
### 历史、通知与用量

- **通知**（Zed）：
  - 只在 Agent 状态不可见时发：窗口不活跃，或者面板没显示这个会话。
  - 用户处理完请求后，自动撤回已发的通知。
  - 刚自动发出排队消息时不通知，因为 Agent 并没有真正空闲。
- **会话列表**：
  - JetBrains Air 按「最近一次用户提问」排序，Agent 自己继续干活不会让会话往上跳。
  - Lody：委派出去的子会话正常完成时不点亮未读，审批和失败才点亮。状态徽标有固定的优先级。
- **会话标题**：来自标准的 `session_info_update`，Lody 另标了标题的来源。
- **上下文**：
  - Zed：平时只是一个圆环，85% 起变色；80% 时在输入框上方提示，给出「新开会话」和 `/compact` 的建议。
  - `compaction_update` 在时间线上是一行，位置固定在第一次收到的地方。

<a id="ext_protocol"></a>
### 协议在 2026 年的变化

| 能力 | 状态 | 客户端要做的 | 对 Janus |
| --- | --- | --- | --- |
| `notice`（info、warning、error） | 1.11.0 稳定 | 声明 `clientCapabilities.session.notices`，作为提示显示，不进历史 | 没声明 |
| `compaction_update` | 1.11.0 稳定 | 声明 `session.compaction`，在时间线上显示一行 | 没声明 |
| `plan_update` / `plan_removed` | 1.20.0 稳定 | 声明 `clientCapabilities.plan`，支持多份计划和 Markdown 计划 | 没声明，只接旧的 `plan` |
| `subagent_update` | 1.20.0 稳定 | 声明 `clientCapabilities.subagents`，子会话有四种状态：running、requires_action、idle、unknown | 没声明 |
| `session_info_update` 的标题 | 0.11.1 稳定 | 用作会话名 | 只读 `_meta.jetbrains.air.goal`，标题被丢掉 |
| `auth/status` | 1.23.0 稳定（2026-12-07） | 建会话之前就显示登录状态和账号 | schema 锁在 1.22.0 |
| ACP v2 | Preview（2026-11-20） | 去掉客户端的 fs 和 terminal；工具调用增加 `paused`、`cancelled`；会话状态走 `state_update` | 不该再往 fs 和 terminal 上投入 |

`backend/Cargo.lock` 锁的是 `agent-client-protocol` 5.6.1 和 `agent-client-protocol-schema` 1.22.0。Janus 用未类型化的 JSON 收发 `initialize` 和 `session/update`（`backend/src/acp.rs:137-151`、`orchestrator/turn.rs:633`），所以声明上表的能力不依赖升级 SDK；用 `auth/status` 这类新方法时再升级。

<a id="janus_now"></a>
## Janus 的现状

逐项对照，问题用代码位置说明。已经做得好的部分不展开：按轮折叠、服务端写摘要（`run_view/turns.rs`）、请求卡片停在输入框上方、插话和排队分开、`/` 补全用的就是 `available_commands`。

<a id="janus_lost"></a>
### 落库时丢掉的内容

- **回复丢结尾**：
  - `flush_message` 写 `agent.message` 时用 `clip(raw, 8000)`（`orchestrator/turn.rs:405-415`）。`clip` 保留开头（`text.rs:8-15`），所以 Agent 连续输出、中间没有停顿 1 秒的长回复，结尾会被截掉。
  - 实时帧同样用 `clip(unshown, 8000)`（`orchestrator/live.rs:46`），超过 8000 字后预览不再增长。
- **工具调用只存摘要**：
  - 输入截到 240 字（`turn.rs:1113`），输出截到 300 字（`summarize_output`，`turn.rs:1149-1170`）。
  - 文档写的是「每次工具调用一行，点开看完整输入和输出」（[会话中的消息](../architecture/20261213-macos_session_card.md#session_messages)），代码和文档不一致。
- **`_meta` 被丢掉**：合并 `tool_call_update` 时只拷 `title`、`kind`、`rawInput`、`rawOutput`、`content`、`status`、`locations` 七个字段（`turn.rs:711`）。`live.rs:101` 读 `_meta.terminal_output` 的代码因此不起作用，AIR 的 `commandTitle` 等字段也读不到。
- **结束原因只判断 `cancelled`**（`turn.rs:136`）：`max_tokens`、`max_turn_requests`、`refusal` 按正常结束处理，界面上没有任何提示。
- **非文本块被丢掉**：消息里的图片和资源（`turn.rs:694`）。`session_info_update` 除了目标，其余字段都被丢掉（`turn.rs:671`）。

<a id="janus_meaning"></a>
### 送达和文字的正确性

- **插话超时后可能重复执行**：
  - 现状：`steer_into_turn` 在超时（15 秒，`run_state.rs:12`）或传输出错时返回 `false`（`turn.rs:200-212`），调用方把消息改为排队，或者打断这一轮后作为下一轮发出（`turn.rs:288-316`）。
  - 风险：Agent 可能已经收到这条插话，同一条消息就会执行两次。
- **事件里写死中文**：
  - 审批的「原因」和「影响」（`turn.rs:969-970`）、审批和表单的摘要（`turn.rs:960`、`turn.rs:966`）、工具调用的默认标题「工具调用」和输出摘要「修改 文件」（`turn.rs:717`、`turn.rs:1156`），都在写事件时定成中文。
  - 视图原样显示（`run_view/cards.rs:306-314`），英文界面也会是中文。
- **控制项切换的文案写的是原始 id**：例如「你把 model 切换为 gpt-5」（`run_view/lines.rs:350-371`），和菜单里显示的名称对不上。

<a id="janus_cards"></a>
### 卡片与交互

- **工具调用**：
  - 没有类型图标，`pending` 和 `in_progress` 看起来一样（`UI/Run/ChatItem.swift:107-158`）。
  - `locations` 只用来统计改了哪些文件（`turn.rs:1050-1082`），界面上不能点。
  - 没有耗时；退出码被拼进文字（`turn.rs:1127-1129`）。
  - 运行中只显示输出的最后 16 行，结束后只剩 300 字。
- **审批**：
  - 事件不存 `toolCallId`（`turn.rs:966-972`），对话里定位不到对应的工具调用。
  - 没有快捷键（`UI/Run/Requests.swift:150-158`）。
  - 多个请求时只显示最早的一张，写「1 / N 个请求」，不能切换（`UI/Run/Session.swift:244-252`）。
  - 已经发来的 `_meta.jetbrains.air.permission.title` 和 `defaultToNo` 没有读。
- **Web 端**：审批卡片没有 diff（`frontend/web/src/pages/cards.tsx:38-47`），表单没有「取消请求」（`cards.tsx:153-160`）。
- **待发送区**：只能看，不能编辑、删除或立即发送（`Session.swift:364-390`）。
- **停止有三种叫法**：「停止这一轮」「打断这一轮」「打断并接管」（`run_view/sessions.rs:449-476`）。
- **思考**：固定显示 2 行（`ChatRows.swift:261-279`），不随流式状态展开或收起。
- **错误**：
  - Agent 崩溃、没登录、没装运行组件，在会话里都是一行原始报错（`turn.rs:172`、`adapters.rs:238`）。
  - 限流没有任何识别。
  - Mac 断线 2 秒后重连，界面上没有提示（`Core/RunModel.swift:433-435`）。Web 端显示「连接中…」。
- **通知**：只在收件箱有新事项时发（`Core/Notifier.swift:24-45`）。对话回复完成不通知（`run_view/inbox.rs:161-165`），处理完的请求也不撤回已发的通知。
- **diff 有三种画法**：
  - 会话里的 `InlineDiff`：没有行号，没有 hunk 头（`SessionParts.swift:185-204`）。
  - `DiffReview`：有双侧行号（`DiffReview.swift:115-116`）。
  - Web：没有 diff。
  - `DiffReview` 的审阅意见存在视图状态里，关窗口是否会丢，未确认。

<a id="slash"></a>
## 斜杠命令与资源查看

同日补充的调研，问题是：斜杠命令怎样支持，能不能用斜杠命令查看 Skill、MCP 这类资源。

<a id="slash_external"></a>
### 各家怎么做

先说共识：**没有一家在客户端里做通用的资源面板。**

- 查看和管理资源都放在设置页：
  - Zed：设置 › AI › MCP Servers、Skills。
  - JetBrains Air：设置 › MCP Servers，分「你的、组织下发、来自插件」三组。
  - Lody：设置 › 项目 › Skills，只读渲染 SKILL.md。
- 斜杠菜单只负责调用。
- 想在对话里看 MCP 状态，靠的是 Agent 一侧自己实现的 `/mcp`。

客户端：

| 做法 | 谁 | 入口 |
| --- | --- | --- |
| 菜单分组，名字后面用灰色小字写来源（来源不参与匹配）；按组内最佳匹配给组排序；用户开始输参数后去掉组标题 | Zed | `crates/agent_ui/src/completion_provider.rs` 的 `group_by_relevance`、`build_slash_item_label` |
| 客户端命令和 Agent 命令分开：Toad 加命名空间（`/toad:about`），CodeCompanion 换触发符（Agent 命令用 `\`），agent-shell 不占用 `/`。规范要求客户端 SHOULD 把两者区分开（`docs/protocol/v1/security.mdx:27`） | Toad、CodeCompanion、agent-shell | Toad `src/toad/widgets/conversation.py` 的 `_build_slash_commands` |
| 客户端只接管很少几个命令，并且让着 Agent 的同名命令：`/login`、`/logout` 只在 Agent 没提供时由 Zed 接管 | Zed | `thread_view.rs` 约 2301 行 |
| 来源由客户端判定。Zed 判断「原生命令」看的是 `_meta.command_category`，这个字段外部 Agent 也能填，Zed 没有剥掉，是它的漏洞 | Zed | `thread_view.rs` 的 `leading_native_command` |
| 发送前校验未知命令，提示里列出可用命令 | Zed | `message_editor.rs` 的 `validate_slash_commands` |
| 会话起来之前用缓存的命令填菜单，缓存按启动参数做 key，可以手动刷新 | Lody | `specs/acp-capability-refresh-cache.md` |
| 分档排序：完全相同、前缀、词首、包含、子序列，最后是只匹配到描述 | Lody | `packages/components/src/lib/command-slash-search.ts` |
| 在斜杠命令里看资源：`/mcp` 是选择器，每行有状态图标、ready / starting / stopped 和工具数，选中即切换启停；`/skills` 是带 SKILL.md 预览的选择器。**唯一这样做的客户端** | CodeCompanion | `lua/codecompanion/interactions/chat/slash_commands/builtin/mcp.lua`、`skills.lua` |
| Skill 详情面板（scope、作者、路径）；Skill 调用在对话里显示成可以点开 SKILL.md 的按钮 | Lody、Zed | Lody `mentions/mention-registry.ts` 的 `toSkillCandidate` |

Agent 一侧：

- **claude-agent-acp**（`src/slash-commands.ts`、`src/mcp-command.ts`）：
  - 广播的命令：Claude Code SDK 的命令，加上适配器自己的 `/mcp`、`/plugin`、`/remote-control`。
  - 过滤掉的命令：`clear` 和只能在终端用的命令；`/context`、`/usage`、`/compact`、`/status` 透传。
  - `/mcp` 由适配器执行：按失败、要登录、连接中、已连接分组，每行是名字、精简后的错误和工具数，不列工具名。
  - `reconnect`、`enable`、`disable` 也由适配器执行；需要 OAuth 时用 URL 表单发起登录。
- **codex-acp**（`src/CodexCommands.ts`、`src/mcp/McpCommand.ts`）：
  - 内置命令：`plan`、`mcp`、`skills`、`status`、`review`、`compact`、`goal`、`rename`、`logout`；每个 Skill 一条 `$<name>`。
  - `/skills` 输出纯文本列表。
  - `/mcp` 按状态分组，带工具数；`reconnect` 会重新加载所有会话。
  - `/status` 写模型、目录、权限、账号和上下文。
- **pi-acp**：
  - 命令来自 Pi 的提示词，Skill 显示为 `/skill:<name>`。
  - 没有 `/mcp` 和 `/skills`。
  - 不消费 `session/new` 的 `mcpServers`，Janus 由自己的 Pi 启动器补上（`backend/src/adapters.rs:73-74`）。
- **注入的 MCP 分不出来**：
  - Claude 的服务器状态里，注入的来源是 `dynamic`，但 `/mcp` 只在名字重复时才显示来源（`src/mcp-command.ts:165-170`）。所以 `janus-tools` 和用户自己的服务器看起来一样。
  - Codex 遇到用户配置里已有同名服务器时，会静默跳过注入（`src/CodexAcpClient.ts:1339-1390`）。
- **原生 CLI 的信息范本**：
  - Claude Code 的 `/mcp`：每台服务器的状态（已连接、要登录、失败、待批准、被策略拦下等）、工具数、来源、认证、重连、开关和失败原因。`/skills` 可以过滤、按 token 数排序、切换可见性。
  - Codex 的 `/mcp verbose`：再列出认证方式、工具名、resources。
  - Gemini CLI：`/mcp list|desc|schema|auth|enable|disable|reload`。

协议：

- 稳定的 `AvailableCommand` 只有 `name`、`description`、`input.hint`；没有命令参数补全的提案。
- ACP v2 的 `skill` 命令条目和 `skill` 内容块还在 unstable（RFD `agent-skills` 是 Draft）。客户端要声明 `session.commands.skill`。RFD 明确不做三件事：启用或禁用 Skill、完整的资源清单、来源字段。
- 没有查询 MCP 服务器状态或工具清单的接口。能用的只有 `notice`，它的例子正是「MCP 服务器不可用」。

<a id="slash_janus"></a>
### Janus 的现状

- **`/` 列表只有 Agent 广播的命令。**
  - 来源：`acp_view.rs:57-78` 记成 `session.commands`，`run_view/aside.rs:144-157` 取最新的一份。带 AIR `kind: "skill"` 的分进「Skill」组。
  - 资源库的 Skill 在 `janus-skills` 路由后面，不在列表里（[Skill 路由](../domains/20261116-resource_library.md#skill_router)）。
- **已经做好的部分**：
  - 排序已经是六档（`run_view/suggest.rs:44-83`）。
  - 只输 `/` 时分「Agent 命令」「Skill」两组。
  - 选中后参数提示显示成灰字（`UI/Composer.swift:78-83`）。
- **菜单最多 50 条**，Skill 排在 Agent 命令后面（`suggest.rs:122-126`）。命令多时，Skill 组会整组被截掉。
- **Janus 没有自己的斜杠命令。** `/goal` 是 Agent 的命令。
- **排队的命令会被拼接。**
  - 命令作为普通消息交给 Agent，这一轮进行中时只能排队（`orchestrator/turn.rs:284-300`）。
  - 排队的消息在 `take_queued` 里用空行拼成一条提示（`orchestrator/messages.rs:98-115`）。所以排在普通消息后面的命令、连续的两个命令，后面那个会被当成文字。
  - 负责人的目标还没交付时，Janus 还会在后面追加推进目标的提示（`orchestrator/lead.rs:468-483`）。
  - 这和文档写的「作为单独的一轮发出」不符。
- **命令列表可能过期或丢失**：
  - 会话关闭后，菜单仍用这个会话最后一次的命令（`aside.rs:147`）。
  - 两轮之间、`session/load` 回放期间收到的通知被丢弃（`orchestrator/conversation.rs:442`、`orchestrator/session.rs:146-158`）。空闲时到达的命令更新可能丢失，实际影响未确认。
  - 会话没起来时列表为空，没有任何提示。
- **会话里看不到资源**：
  - 注入记录 `data.config.resources`（`library/deliver.rs:94-121`，含跳过的原因）视图里不展示。
  - `mcp.routed`、`skill.used` 不在会话的显示列表里（`run_view/sessions.rs:20-55`）。
  - 调用资源库 MCP 的工具行写的是 `mcp__janus-tools__call_tool`，真实的服务器和工具只在点开后的输入里。
- **设置 › 资源库的缺口**：
  - MCP 只给工具数，不列工具名（`library.rs:50-54`），而名片缓存里其实有工具定义。
  - 导入的 Skill 看不到内容（`UI/Settings/LibraryView.swift:459`），而 `GET /api/library/items/{id}` 已经返回 `content`。
  - 准备状态的文字由应用写（`LibraryView.swift:476-480`），违反「文字在服务端写」。

<a id="plan"></a>
## 整改方案

编号 U1 起，后续的 ADR、提交说明和文档可以引用。

每项都守仓库的约定：

- 派生状态和文字在服务端算（`run_view/`），客户端只展示。
- 按 Agent 声明的能力决定界面，不按 Codex、Claude Code、Pi 分支。
- 界面上不出现 ACP、适配器这类词。

改了存储的数据就加迁移（规则 11），改了用户可见的行为就补端到端场景（规则 12）。

<a id="p0"></a>
### P0：正确性

**U1 回复、工具调用的输入和输出不在落库时截断**

- 现状：见[落库时丢掉的内容](#janus_lost)。
- 改法：
  - `agent.message` 存全文。单条太大时，在段落边界分成几条事件，不丢字。
  - 工具调用的完整输入和输出不放进事件表，写进这次尝试的产物目录，事件里只存路径、字节数和摘要。
  - 视图按需读取；点开工具调用时由服务端给出全文。输出过长时只给尾部，并写明「只显示最后 N KB，共 M KB」。
  - 实时帧改发尾部（`text::tail`），不再用 `clip`。
- 借鉴：Zed 截断时说明「Agent 实际收到了多少」；Lody 存储层设上限，并显示「Earlier output not shown」。
- 文档：同步改[会话中的消息](../architecture/20261213-macos_session_card.md#session_messages)和[会话中能看到什么](../interfaces/20261031-acp_integration.md#session_view)，写明上限。

**U2 插话分三种结果**

- 改法：
  - `steer_into_turn` 返回三种结果：已插入、被拒绝、不确定。
  - 只有 Agent 明确回了非 `injected` 的结果（包括 JSON-RPC 的拒绝错误）时，才改为排队。
  - 超时和传输错误记成不确定：消息留在待发送区，标「可能已经送到」，由用户选「再发一次」或「不发了」，Janus 不自动重发。
  - 不确定状态由服务端写进消息的流转事件（[消息的流转](../interfaces/20261031-events.md#message_flow)），文案由视图写。
- 借鉴：Lody 的 `delivery_unknown`；Zed 断线后讲清「可能已执行，没有重发」。

**U3 处理结束原因和取消**

- 改法：
  - `max_tokens`、`max_turn_requests`、`refusal` 各写一条会话旁注，由服务端按语言写，带下一步建议：继续、新开会话、换个说法。
  - 用户取消或打断时，把还没完成的工具调用标为「已取消」。规范要求客户端这样做（`prompt-turn.mdx`）。
  - 取消且没有输出的调用不显示。
- 借鉴：Toad 为每种结束原因写一段说明；Zed 隐藏空的取消卡片。

**U4 合并工具调用更新时保留 `_meta`**

- 改法：`turn.rs:711` 的字段列表加上 `_meta`，按 ACP v2 的补丁语义合并：没给的不变，`null` 清除。`live.rs` 读 `terminal_output` 的代码随之生效。U7 要读的 AIR 字段依赖这一步。

**U5 事件只存结构化字段，文字在视图里按语言写**

- 改法：
  - 审批的原因和影响、审批和表单的摘要、工具调用的默认标题、输出摘要里的「修改 文件」、对话失败、尝试失败，改成在 `run_view/` 里用 `tr!` 写。
  - 旧事件里已经写死的中文，用迁移补上结构化字段，不在读取代码里兼容（规则 11）。
- 借鉴：这是 Janus 自己「同一件事在所有页面用同一个词」的延伸，外部没有对应的做法。

**U6 控制项切换的文案写显示名**

- 改法：`lines.rs` 写「切换为 ……」时，按这个会话最近一次 `session.controls` 查选项的显示名，查不到再用 id。

<a id="p1"></a>
### P1：能力声明与卡片

**U7 补全 `initialize` 的能力声明，读取已经发来的字段**

- 标准能力：
  - `clientCapabilities.session.notices: {}`：`notice` 作为页面上的 `Note` 或右上角的通知显示，不进历史。
  - `clientCapabilities.session.compaction: {}`：压缩上下文在会话里写一行「压缩了上下文 · 120K → 30K」。
  - `clientCapabilities.plan: {}`：见 U14。
- AIR 扩展：
  - 声明改成 `{"version": 1, "capabilities": [...]}`。先开 `sessionFailure`（结构化错误，配合 U10）和 `asyncTasks`（后台命令）；`agentFileChangeReport` 和 `diffPatch` 留到 U18 再评估。
  - 已经在发、只缺读取的字段：
    - `permission.title`、`description`、`defaultToNo`：用于 U9。
    - Bash 调用的 `commandTitle`：工具调用行的副标题。
    - 模式的 `kind`：权限菜单统一图标和颜色，`full_access` 用红色，和数字员工编辑器里放得更宽的权限模式一致。
    - `skill`、`mcp`、`subagent` 标记：工具调用行按用途显示。
    - `contextCompaction`。
- 风险：AIR 扩展标的是 Experimental，按 JetBrains 的渲染规则设计，变化时会直接影响 Janus。每个开启的能力都写进 [initialize](../interfaces/20261031-acp_integration.md#initialize)，并在 `backend/testdata/` 的替身 Agent 里补用例。Pi 不发这些字段，界面只按有没有收到字段决定显示什么。

**U8 重做工具调用卡片**

- 服务端（`run_view/lines.rs`、`turns.rs`）给每次调用增加这些字段：
  - 图标名，按 `kind` 映射成 SF Symbols。
  - 布局：一行或卡片。`edit`、`execute`、带审批的、失败的用卡片，其余一行。
  - 耗时：超过 10 秒才给。
  - 退出码。
  - 可以打开的文件，相对工作目录的路径加行号。
  - 输出是否被截断，以及完整输出的位置（U1）。
- 应用侧：
  - 一行的调用是图标加动词加对象，灰色。
  - 卡片的头部是命令或文件；命令可以复制；失败时边框换成红色调（`Card` 的 `tint`）。
  - 文件点开后在 Janus 的文档窗口或系统默认编辑器打开。界面写相对路径，不出现副本的路径（[不提 worktree](../architecture/20261206-macos_ui_conventions.md#interaction)）。
  - 命令被一行截断时，展开后显示完整命令。
- 借鉴：Zed 的两级卡片和终端头部、aizen 的 SF Symbols 和动词、CodeCompanion 的完整命令。

**U9 审批卡片：关联、默认项、快捷键、翻页**

- 关联：
  - `approval.requested` 存 `toolCall.toolCallId`。
  - 对话里对应的工具调用行标「等你审批」；点卡片上的「在对话里看」滚到这一行。
- 默认项：
  - 标题优先用 AIR 的 `permission.title`。
  - `defaultToNo` 为真时，主按钮是「拒绝」。
  - 「始终允许」和「始终拒绝」永远不做主按钮。
- 快捷键：只绑在输入框上方显示的那一张。⌘↩ 选主按钮，⌘⌫ 拒绝一次；单独的 ↩ 不回答，防止打字时的回车误批。不用 Esc，因为 Esc 在任务页已经是「退出回放、返回」（[交互约定](../architecture/20261206-macos_ui_conventions.md#interaction)）。这一条要同步写进交互约定。
- 翻页：多个请求时「1 / 3」带左右切换，切换时保留各表单的草稿。
- 隐藏字符：服务端检查命令、路径和 diff 里的双向控制符、零宽字符。检出时卡片写一行警示，把字符显示成可见的转义，并禁用「始终允许」。
- Web：审批卡片补上 diff（共用 U18 的渲染），表单补「取消请求」。在 Mac 上已经回答过的请求，Web 再回答时写「已经在 Mac 上回答了」，不报错。
- 借鉴：Zed 的快捷键和隐藏字符检查、Lody 的默认项规则和多端三态、Obsidian 的翻页。

**U10 错误分类，给出恢复按钮**

- 服务端把以下几类来源合并成一种会话记录（新事件，或复用 `agent.status` 加类型字段），带分类和按钮：
  - AIR 的 `sessionFailure`；
  - 结束原因（U3）；
  - 进程退出码和 stderr 的最后 20 行；
  - 适配器安装失败；
  - 认证失败。
- 分类和按钮：

  | 分类 | 一句话（示意） | 按钮 |
  | --- | --- | --- |
  | 限流 | 「额度用完了，N 分钟后恢复」 | 稍后重试 |
  | 没登录 | 「这个 Agent 还没登录」 | 去设置 › Agent |
  | 上下文满了 | 「上下文满了」 | 新开会话 |
  | 崩溃 | 「Agent 进程意外退出」，下面是 stderr 的尾部 | 复制、重试 |
  | 运行组件 | 「运行组件没装好」 | 重新安装 |

- Mac 断线：应用和 Janus 服务断开时，在页面顶部用 `Note` 写「和 Janus 服务断开了，正在重连」。
- 状态不明：Agent 状态不明时直说「收不到更新，不知道 Agent 还在不在干活」，不继续显示扫光。
- 借鉴：Zed 的分类 Callout、JetBrains 的 `sessionFailure` 和 Get ACP Logs、Lody 的状态条优先级和「不知道是否在工作」。

**U11 待发送区可以操作，停止的叫法统一**

- 待发送区：每条可以编辑（拉回输入框，发送键变成「保存」）、删除、立即插话。停止这一轮时暂停队列，不清空。
- 停止：只用一种叫法。建议「停下这一轮」，Run 级的「停止」不变。接管仍然是单独的操作。
- 停止 10 秒后这一轮还没结束时，按钮换成「强制结束」，结束 Agent 进程，下一条消息接上原会话。10 秒是建议值，待定。
- 借鉴：Zed、JetBrains、Lody 的排队操作；JetBrains 的两级停止；Lody 的「Stop 暂停队列」。

**U12 思考块随流式状态展开、收起**

- 正在流式输出时展开，限高并在顶部加渐隐；结束后收成一行「想了 12 秒」。用户手动展开过的不再收起。
- 开始和结束时间由服务端给出。

**U13 流式文字均匀显示**

- 服务端仍是每 100 ms 一帧（`live.rs:18`）。
- 应用把每帧新增的文字在下一帧到来之前分几次放出，不再一帧跳一大段。这只是显示上的平滑，不算客户端计算。
- Markdown 解析放到后台，同一时间只跑一个任务；解析完成前保留旧结果。
- 借鉴：Zed 的 `StreamingTextBuffer`。

**U14 计划**

- 声明 `plan` 能力，接 `plan_update` 和 `plan_removed`，一个会话可以有多份计划。
- `PlanStrip` 折叠时写「当前：…… · 还剩 N 项」，展开是列表。Markdown 计划有文件路径时可以打开。旧的 `plan` 消息照常显示。
- 借鉴：Zed、Obsidian、aizen 的计划条；规范 `agent-plan.mdx`。

**U15 通知按可见性发，处理完撤回**

- 增加两种通知：「对话回复好了」和「会话在等你回话」。
- 只在应用不在前台，或当前页面不是这个会话时发。
- 用户在任一端处理完请求后，撤回这条已发的系统通知（`UNUserNotificationCenter.removeDeliveredNotifications`）。
- 自动发出排队消息造成的「一轮结束」不通知。
- 借鉴：Zed 的 `show_notification` 和 `dismiss_notification_if_resumed`。

**U16 上下文快满时提醒**

- `ContextMeter` 不变。用量超过 80% 时，在输入框上方用 `Note` 写「上下文快满了」，带「新开会话」；Agent 有 `/compact` 命令时再带「压缩」。
- 子任务已经在超过 75% 时自动新开会话，这条提醒只用于对话和负责人。

<a id="p2"></a>
### P2：会话列表、审阅与协议演进

- **U17 对话的名字和列表**：用 `session_info_update` 的标题作为对话名，用户改过的名字优先；对话列表加搜索和重命名。
- **U18 一个 diff 组件，用在三处**：
  - 会话里的改动、审批卡片、交付审阅、Web，共用一套服务端给的 hunk 和行号，加上语法高亮。
  - 小 diff 内联，大 diff 只显示统计，点开进审阅窗口（CodeCompanion 的分流）。
  - 交付审阅增加「已看」标记；行意见的草稿由服务端保存，关窗口不丢。
  - 评估 `agentFileChangeReport` 和 `diffPatch`。改动清单仍以副本的 git diff 为准，因为 JetBrains 自己说明了适配器报告不完整。
- **U19 子 Agent**：
  - 声明 `subagents`。Claude Code 内部的 Task 子代理作为子会话，挂在发起它的工具调用下面：一行摘要加状态，点开看它的过程，不能直接给它发消息。
  - 断线后状态写「不确定」，不写「运行中」（规范 `subagents.mdx`）。
  - 协作者已经有自己的会话卡片，不改。
  - 适配器在 v1 下是否真的发 `subagent_update`，未确认，先用替身 Agent 验证。
- **U20 回到某条消息重来**：`claude-agent-acp` 的 `sessionRewind`、标准草案的 `session/fork` 成熟后，评估「从这条消息重新开始」。这和副本里已经改了的文件怎样回退有关，要先写 ADR。
- **U21 登录状态**：升级 schema 到 1.23 以后，设置 › Agent 用 `auth/status` 在建会话之前显示登录状态和账号；没登录时就地给出登录方式。这会改变「检查」的流程，先读 [Agent 配置检查](../domains/20261031-agents_and_employees.md)。
- **U22 斜杠命令发送前校验**：以 `/` 开头但不是 Agent 的命令，也不是 Skill 时，输入框下方提示「没有这个命令，想发普通消息就在 / 前加空格」。和 [U25–U27](#p_slash) 一起做：Janus 的命令和缓存的命令都算已知命令；会话没起来、也没有缓存时不校验。
- **U23 为 ACP v2 做准备**：
  - 工具调用状态预留 `paused`、`cancelled`。
  - 会话状态向「运行中 / 等你处理 / 空闲 / 不确定」四态靠拢。
  - 不再投入客户端的 fs 和 terminal。

<a id="p_slash"></a>
### 斜杠命令与资源查看（U24–U31）

三条原则：

- **主入口不变。** 查看和管理资源的主入口仍是设置 › 资源库，和各家一致，也符合「设置放在它影响的地方」。斜杠命令补的是「在会话里就地看这个会话在用什么」。
- **来源由 Janus 判定。** 菜单里每一项的来源由 Janus 判定，写成枚举字段（规则 10），不读 Agent 填的 `_meta` 来定。AIR 的 `kind: "skill"` 只用来分组。
- **两类命令分开。** Janus 自己的命令和 Agent 的命令分开显示，这是规范 `security.mdx` 的 SHOULD。

**U24（P0）排队的命令单独成一轮**

- 现状：见 [Janus 的现状](#slash_janus)。
- 改法：
  - `take_queued` 按排队的顺序切段：每个命令单独发一轮，相邻的普通消息合成一轮。
  - 推进目标的提示不追加在命令后面，等命令那一轮结束后另发。
  - 负责人输入框里手打的 `/goal …` 和目标面板一样，先打断这一轮（现在只排队，对比 `turn.rs:284` 和 `actions.rs:416`）。
- 验证：流程测试排「一句话 + `/compact`」，断言发出两轮，第二轮以 `/compact` 开头。

**U25（P1）命令列表不丢、不过期**

- 两轮之间、`session/load` 回放期间收到的 `available_commands_update` 也写成 `session.commands`。为此去重状态按会话保存，不再按轮。
- 会话已关闭时，菜单标「上次会话的命令，接上后可能有变」。
- 会话还没起来时，用这个 Agent 在本机最近一次的命令列表填菜单，同样标注。借鉴 Lody 的能力缓存。
- 菜单开着时收到新列表，服务端经全局事件流推送，应用刷新，不轮询。

**U26（P1）菜单的分组和来源**

- 服务端给每一项一个来源：Agent 命令、Agent 的 Skill、Janus 命令。
- 组的先后按组内最佳匹配排（Zed）。每组各自限额，不再全局截 50 条。
- 每行名字后面用灰色小字写来源，例如「Claude Code」「Skill」「Janus」，来源不参与匹配。
- 和 Agent 的命令同名时两条都列，Janus 的那条带 `janus:` 前缀。

**U27（P1）Janus 的两个查看命令：`/janus:skills` 和 `/janus:mcp`**

- 共同规则：
  - 不发给 Agent，Janus 自己处理。
  - 输入 `/skills`、`/mcp` 也能匹配到，和 Agent 自己的 `/mcp`、`/skills` 分在两组里并列。
  - 结果是从输入框弹出的 popover。这符合[弹出层约定](../architecture/20261206-macos_ui_conventions.md#overlays)：就地看、不用保存。不往对话里插消息，因为对话是发给 Agent 的记录。
  - popover 底部是「在设置 › 资源库里管理」。
- `/janus:mcp` 列出这个会话经 `janus-tools` 能用的服务器：
  - 每台服务器的名字和状态：「已准备好 · N 个工具」「准备中」「启动失败：原因」。
  - 本会话调过几次，最近一次出错的原因，来自 `mcp.routed`。
  - 点开列出工具名和说明，来自名片缓存。
  - 每台有「重新准备」。
  - Agent 没接上 `janus-tools` 时，在最上面写明。依据是 Claude 对 `dynamic` 来源服务器发的 `notice`（要先做 U7）和 Codex 的启动报告。
  - Agent 广播了自己的 `/mcp` 时，末尾一行写「Agent 自己配的服务器，用 /mcp 看」。
- `/janus:skills` 列出这个会话注入的 Skill：
  - 名字、一句说明、来源，本会话用过几次（来自 `skill.used`）。
  - 被跳过的 Skill 写原因，来自注入记录的 `skipped`。
  - 点开在文档窗口里看 SKILL.md。
- 数据和文字都由服务端算：`run_view/` 新增一份会话的资源视图，接口名等实现时再定。
- 只做查看和「重新准备」，不在这里开关资源。项目约定是资源库全员可用、不按角色或会话选择。

**U28（P1）会话里显示资源的使用**

- 经 `janus-tools` 的那次工具调用，行上改写成「用 GitHub · search_issues」（服务器 · 工具），失败时带原因。
- `skill.used` 在会话里显示成一行「用了 Skill：……」。
- 一段开头的注入行下面，加一行「资源：N 个 Skill、M 个 MCP 服务器」，点开是和 U27 相同的内容。

**U29（P1）设置 › 资源库补齐**

- MCP 展开后列出工具名和说明。
- 导入的 Skill 可以只读查看内容。
- 准备状态的文字改由服务端写。

**U30（P2）防止注入被静默跳过**

- Codex 遇到同名服务器会跳过注入。
- 为此 `/janus:mcp` 和设置 › 资源库要显示「Agent 没接上」，路由服务器的名字也要保持足够独特。
- 是否把 `DISABLE_MCP_CONFIG_FILTERING` 放进 Codex 会话的环境，要先核对它的其他影响，未确认。

**U31（P2）跟进协议的 Skill 条目**

- ACP v2 的 `skill` 条目和内容块稳定、适配器也实现以后，声明 `session.commands.skill`。
- 届时菜单里 Agent 的 Skill 按这个类型分组，选中后发 `skill` 内容块，不再发 `/name` 文本。

**待你决定：从菜单调用资源库的 Skill。**

- 各家都能用 `/` 或 `$` 直接调用 Skill。
- Janus 的资源库 Skill 在 `janus-skills` 路由后面，要调用就得在提示词里点名这个 Skill。而项目约定写的是「Skill、MCP 和指令……不在提示词……中暴露」。
- 这一项要么放宽约定，要么先写 ADR。在此之前只做查看。

<a id="order"></a>
### 落地顺序

按「一个提交只做一件事」（规则 3）拆，建议的顺序：

1. U4、U1：存储和视图的截断。要加迁移，要改两篇文档。
2. U2：插话的三种结果，补流程测试的反例：超时后不重发。
3. U3、U5、U6：结束原因和语言。U5 要加迁移。
4. U7：能力声明。先只声明、只读字段，界面不变，并在替身 Agent 里验证字段能到。
5. U9、U10：审批和错误卡片，补端到端场景并核对页面上的文字。
6. U8、U12、U13：会话流的显示。
7. U11、U14、U15、U16。
8. P2 各项单独评估。U20 和 U21 先写 ADR。
9. U24 跟 P0 一起做。它和 U2 同属消息送达，放在第 2 步之后。
10. 斜杠命令按 U25、U26、U22 的顺序做，然后是 U27、U28、U29。U27 是新的视图和接口，要补端到端场景。

U1 把完整输出写进产物目录，属于 Janus home 内新的写入。按[规则 5](../../AGENTS.md) 核对是否扩大了信任边界：不涉及新的读写位置和网络监听，预计不算；写 ADR 前再确认一次。

<a id="not_adopted"></a>
## 不采纳的部分

- **客户端的 fs 和 terminal 能力**：Zed 用 `fs/write_text_file` 记下 Agent 的每次写入，所以能逐 hunk 接受或拒绝。但 ACP v2 已经去掉这两项能力，而 Janus 的改动本来就以副本的 git diff 为准，没有必要再从客户端接管写文件。
- **实时逐 hunk 接受或拒绝**：Janus 的审阅是「写意见交给负责人」加交付时合并，和 JetBrains Air 的 Code Notes 是同一个闭环。逐 hunk 回退会绕过负责人，和[负责人处理合并](../decisions/20261128-lead_handles_merge_back.md)冲突。
- **客户端记住「始终允许」**：规范和 AIR 约定都要求由 Agent 记，也符合 Janus「权限交给 Agent」的约定。aizen 300 秒后自动拒绝、CodeCompanion 自动批准，都不采纳。
- **团队交接和多人会话**：Janus 是单机单用户。Lody 静态分享时的裁剪规则（去掉终端输出和凭据）留作导出事件日志时的参考。
- **iOS Live Activity 和灵动岛审批**：Janus 没有原生手机应用，Web 客户端只做跟进和解卡。
- **跟随 Agent 打开文件**：Zed 的 follow 依赖编辑器。Janus 的替代是 U8 的「点开文件」。
- **会话列表按实时状态分桶**：Lody 试过以后改回了用户掌控的顺序，Janus 的侧栏已经是按工作区和对话分组。
- **在会话里开关 MCP 或 Skill**：包括 Lody 输入框「+」菜单里按轮勾选服务器、CodeCompanion 的 `/mcp` 切换启停、Claude Code 的 `/mcp enable`。Janus 的资源库全员可用、不按角色选择，开关属于设置页。
- **换一个触发符**：CodeCompanion 让 Agent 命令用 `\`，多一个要记的符号。分组、来源后缀加 `janus:` 前缀已经能区分两类命令。
- **把查看结果作为消息插进对话**：这是 Toad 和 Agent 自己的 `/mcp` 的做法。Janus 的对话是发给 Agent 的记录，查看结果不发给 Agent，所以用 popover。

<a id="unverified"></a>
## 待核实

- 被打断、一直没完成的工具调用，在历史里是否一直显示扫光（`run_view/turns.rs:133-142`）。
- `DiffReview` 的审阅意见在关窗口后是否丢失。
- 「N 秒没有新输出」按最后一条事件计时，正在流式出字时是否会误报。
- `claude-agent-acp`、`codex-acp`、`pi-acp` 在 v1 下是否发 `subagent_update`。
- `codex-acp` 的 AIR 扩展清单和 `claude-agent-acp` 是否一致（只读了后者的 `docs/air-extensions.md`）。
- Lody `steering.upstreamTurn` 和 `configPolicy` 的确切语义。
- 空闲时或 `session/load` 期间到达的命令更新，实际是否丢失。
- 排队命令被拼接后，真实 Agent 的行为（代码已核实，没有用真实 Agent 实测）。
- 资源库的路由 Skill 在 Claude Code 的命令列表里叫什么（推测是 `janus:janus-skills`）。

<a id="sources"></a>
## 来源

源码，括号里是读过的关键位置：

- Zed（`zed-industries/zed` `56a9b85`）：`crates/agent_ui/src/conversation_view.rs`、`conversation_view/thread_view.rs`、`conversation_view/message_queue.rs`、`entry_view_state.rs`、`agent_diff.rs`、`config_options.rs`、`message_editor.rs`、`unicode_confusables.rs`，`crates/acp_thread/src/acp_thread.rs`、`diff.rs`、`terminal.rs`，`crates/action_log/src/action_log.rs`，`crates/markdown/src/markdown.rs`，`assets/keymaps/default-macos.json`，`docs/src/ai/agent-panel.md`、`external-agents.md`。
- Lody（`LodyAI/Lody` `b826ca4`）：`specs/` 下的 `permission-requests.zh.md`、`message-queue.zh.md`、`conversation-scroll.zh.md`、`sidebar-status-view.zh.md`、`interrupted-turn-continuation.md`、`session-initialization-deadline.zh.md`、`auth-recovery.zh.md`，`.agents/docs/sessions-live-status.md`、`sessions-render-cost.md`，`packages/components/src/components/ai-gui/view.tsx`、`sessions/floating-permission-request.tsx`，`locales/en.json`，`site-docs/content/docs/en/` 下的文档。
- `LodyAI/acp-extension-core` 0.4.0：`src/capabilities.ts`、`subagent-events.ts`、`usage.ts`。
- Lody 的 iOS 客户端（`ee3eb72`）：`packages/LodyKit/Sources/LodyKit/Sessions/SessionController+Permission.swift`、`apps/ios/Extensions/LiveActivity/`。
- 协议（`agentclientprotocol/agent-client-protocol` `1041d6c`）：`CHANGELOG.md`，`docs/protocol/v1/` 下的 `tool-calls`、`prompt-turn`、`agent-plan`、`session-config-options`、`subagents`、`authentication`、`security`、`extensibility`，`docs/protocol/v2/`，`docs/rfds/`，`schema/v1/schema.json`。
- `agentclientprotocol/claude-agent-acp`：`docs/air-extensions.md`。`agentclientprotocol/codex-acp`：`docs/air-extensions.md`、`steering.md`、`permission-profiles.md`。
- `agentclientprotocol/registry`：`AUTHENTICATION.md`、`FORMAT.md`、`.protocol-matrix/latest.md`。
- 其他客户端：Toad（`batrachianai/toad`）`src/toad/widgets/tool_call.py`、`screens/permissions.py`；agent-shell（`xenodium/agent-shell`）`agent-shell.el`；CodeCompanion.nvim `lua/codecompanion/interactions/chat/acp/`；Obsidian Agent Client（`RAIT-09`）`src/ui/`；aizen（`vivy-company/aizen`）`aizen/Features/Chat/`；Agmente（`rebornix/Agmente`）`Agmente/ChatRendering/`。

JetBrains：

- 文档：`jetbrains.com/help/ai-assistant/` 下的 `acp.html`、`agents.html`、`activate-agents.html`、`claude-agent.html`、`codex-agent.html`；`jetbrains.com/help/air/` 下的 `air-in-ides-manage-sessions.html`、`air-in-ides-review-changes.html`、`air-in-ides-start-a-session.html`、`air-in-ides-interact-with-the-agent.html`、`air-in-ides-manage-agents.html`、`air-in-ides-settings.html`。
- 博客：`blog.jetbrains.com/ai/2026/01/acp-agent-registry/`、`/ai/2026/10/air-in-ides-eap/`、`/ai/2026/11/air-in-jetbrains-ides-ga/`。
- YouTrack：LLM-20693、LLM-22699、LLM-23653、LLM-24706、LLM-26124、LLM-27579、LLM-30050、LLM-31720，IJAI-2576、IJAI-2625、IJAI-3720。

Lody 文档：`lody.ai/docs/acp-feature-support/`。

斜杠命令的补充调研：

- 客户端：
  - Zed：`crates/agent_ui/src/completion_provider.rs`、`message_editor.rs`，`docs/src/ai/skills.md`、`mcp.md`。
  - Lody：`specs/command-mention-triggers.md`、`acp-capability-refresh-cache.md`，`packages/components/src/lib/command-slash-search.ts`、`components/mentions/mention-registry.ts`。
  - CodeCompanion：`lua/codecompanion/interactions/chat/slash_commands/builtin/mcp.lua`、`skills.lua`。
  - Toad：`src/toad/widgets/slash_complete.py`。
- 适配器：
  - `claude-agent-acp`：`src/slash-commands.ts`、`claude-code-commands.ts`、`mcp-command.ts`、`plugin-command.ts`、`mcp-servers.ts`。
  - `codex-acp`：`src/CodexCommands.ts`、`src/mcp/McpCommand.ts`、`src/mcp/McpStatusMarkdown.ts`、`src/CodexAcpClient.ts`。
  - `pi-acp`（`svkozak/pi-acp`）：`src/acp/agent.ts`、`src/acp/pi-commands.ts`。
- 协议：`docs/protocol/v1/slash-commands.mdx`、`docs/protocol/v2/slash-commands.mdx`、`docs/protocol/v2/draft/slash-commands.mdx`、`docs/rfds/agent-skills.mdx`、`docs/rfds/mcp-over-acp.mdx`。
- Codex CLI（`openai/codex`）：`codex-rs/tui/src/slash_command.rs`、`history_cell/mcp.rs`。
- 文档：
  - Claude Code：`code.claude.com/docs/en/commands`、`/en/mcp`。
  - Gemini CLI：`geminicli.com/docs/reference/commands/`。
  - JetBrains Air：`jetbrains.com/help/air/commands.html`、`skills.html`、`air-in-ides-extend-agent-capabilities.html`。
  - Junie：`junie.jetbrains.com/docs/slash-commands.html`。
