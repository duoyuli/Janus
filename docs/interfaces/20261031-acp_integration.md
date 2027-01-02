# ACP 集成

Janus 是 ACP 客户端：每个会话启动一个 Agent 的运行组件，经 stdio 用 ACP v1 和它说话。协议的收发由官方 Rust SDK 做，进程和握手在 [`AcpConn`](../../backend/crates/janus-session/src/acp/client.rs)。运行组件怎样安装见[运行组件](../architecture/20261031-runtimes.md)，权限模式的规则见[权限模式](../domains/20261031-agents_and_employees.md#permission_modes)，为什么这样选见[决策：支持哪些 Agent，程序从哪来](../decisions/20261223-agent_runtimes.md)。

**单个 Agent 的事，以 ACP 和 Agent 自己的会话为准**，用起来要和直接用它基本一样。恢复会话、历史、命令这些，协议或 Agent 已经能做的就用它的，Janus 不另拼一份。SQLite 里的事件供审计和多 Agent 协同用，看板、交接、管家、导出和重开页面都读它，不追着 Agent 的每次更新写。

<a id="kinds_differ"></a>
## 各种 Agent 的差异

六种 Agent 说的都是 ACP，细节各不相同。

- 差异只写在每种 Agent 自己的 [`Profile`](../../backend/crates/janus-agents/src/kinds/profile.rs) 和 [`Driver`](../../backend/crates/janus-agents/src/kinds/mod.rs) 里，会话层不按类型分支。实测到的怪癖写成字段旁的注释，带上试过的版本。
- 能力没试过就按没有处理。`loads_elsewhere`、`loads_new_skills` 这类字段，用真实的运行组件试过才打开：有的 Agent 不报错，却在旧文件夹里继续干活。
- 协议本身能声明的（能不能恢复或加载会话、连 HTTP MCP、插话、收图片、报额度），读 `initialize` 的回答，不写死。

<a id="opening"></a>
## 会话的开场

一个会话一个进程。环境变量只来自 Janus 拼好的 [`AgentSpec`](../../backend/crates/janus-session/src/acp/client.rs)，不继承 Janus 自己的；进程自成一组，结束会话时整组关掉，不留下它启动的命令。

开场（[`Opening`](../../backend/crates/janus-session/src/open.rs)）是 MCP 服务器、Skill 和系统层，`session/new`、`session/resume` 和 `session/load` 给的一样，恢复的会话才不会丢东西。

- Codex 的系统层在启动进程时的配置里。Pi 的整个开场，OpenCode 的 Skill 和系统层，也要在启动时给（[`Opening::at_launch`](../../backend/crates/janus-session/src/open.rs)）。
- 会话的令牌不放在 Agent 运行的命令读得到的地方：它的命令继承进程的环境变量。所以 Pi 的启动器读完就删掉变量，OpenCode 的变量里不写 MCP 地址。
- 资源库的 MCP 服务器和它们的值不交给 Agent，都经 Janus 的[路由](../domains/20261116-resource_library.md#delivery)。例外是操作电脑的程序：它在 macOS 上只认 Codex 作父进程，在 Windows 上要靠 Codex 随请求带的轮次编号（[`computer_use.rs`](../../backend/crates/janus-session/src/computer_use.rs)）。

<a id="system_layer"></a>
## 系统层

整个会话都有效的话放在系统层，依次是 Janus 的说明（协作机制、共享资料、项目记忆）、「关于你」、之前的对话、用户的长期要求（Agent 的自定义提示词和数字员工的指令）。工具和 Skill 的用法不写在这里，由工具说明和 Agent 自己的机制给出。

- **恢复的会话拿回它原来那一份，一个字不改**（[`recorded_system`](../../backend/crates/janus-session/src/converse.rs)）。内容一变，Agent 就会当成新指令再收一遍。所以改了数字员工的指令，旧对话和进行中的任务仍用原来的，之后新建的才用新的（值班除外，见[快照](../architecture/20261031-data_model.md#snapshots)）；周围变了而它必须知道的事，另用一条提示告诉它（`Conversant::changed_since`）。
- 系统层在启动时就定下的 Agent（`Profile::system_at_launch`），原来的会话没了、要新开时得换一个进程（[`Sessions::open_conversation`](../../backend/crates/janus-session/src/converse.rs)）。

<a id="reopening"></a>
## 恢复会话

恢复由 Agent 自己做（[`reopen`](../../backend/crates/janus-session/src/reopen.rs)）：声明了 `session/resume` 的用它，不重放历史；没有的用 `session/load`。

- **以 Agent 的答复为界，不等固定的时间。** 答复之前来的都是历史，不记成新内容，只留下最后一份命令列表和用量；之后来的都算新的。答复之前提出的请求当场拒绝，不然两边会互相等；之后提出的照常交给用户。
- **只有两种情况新开会话**：Agent 说没有这个会话，或者文件夹变了而它不能在别处加载。新会话带上最近的对话，并写一条说明告诉用户换了和为什么（[`Replaced`](../../backend/crates/janus-model/src/record/replaced.rs)）。一句话都没说过的会话没有可丢的，不说明。
- **其他失败都保留原来的会话**：登录失效、额度用完、进程起不来、超时都不说明会话没了。原因告诉用户，再发一条消息会再试。
- 各种 Agent 说「没有这个会话」的方式不同，由它的 `Profile::refuses` 读错误码和结构化的字段来认（[`Refusal`](../../backend/crates/janus-agents/src/kinds/refusal.rs)）。认不出的按会话还在处理：多试一次没有损失，误判会丢掉整段上下文。
- Codex 和 Pi 的会话记录被删之后，恢复照样报成功，却什么都不记得（`Profile::reopens_gone`）。所以记录文件不在时改用 `session/load`，重放里也没有任何对话，才算没了。
- 上一个进程没退干净时，会话还被占着，隔一会儿再试。

<a id="settings"></a>
## 模型、模式和权限

- 会话打开后，按数字员工的选择设模型、强度和各控制项（[`configure_session`](../../backend/crates/janus-session/src/open.rs)）。Agent 不提供选定的模型时报错，不悄悄换一个；强度没有就用当前的。
- **计划模式只在对话里用**（[`plan_mode.rs`](../../backend/crates/janus-agents/src/plan_mode.rs)）。团队和值班里没有人等着同意计划，所以不列，会话以它打开时先换掉；Codex 还会停掉 `/goal` 的续推。
- 它是模式里的一项，Codex 则是单独的控制。会话里没有列出来的（Grok，和不请求批准的 Antigravity），Janus 给一个开关，用 `session/set_mode` 切换。Pi 没有。
- Agent 交出的计划是一条审批，由 [`plan_review.rs`](../../backend/crates/janus-agents/src/kinds/plan_review.rs) 认出全文和选项的意思。退回的意见随回复带回去，带不了的等这一轮停下后作为下一条消息发。OpenCode 和 Antigravity 不发审批，计划写在回复里。
- 同意之前不改文件由 Agent 保证，Janus 不校验。OpenCode 只拦编辑工具，不拦 Shell。
- 有的权限模式只在打开会话时生效（`Profile::opening_modes`），这样打开的会话中途不能切换模式。
- Janus 自己的工具在哪种 Agent 里都不询问，否则协作者交不了结果。请求里由运行组件写明的 Janus 直接允许，模型写的不算（[`asks_for_own`](../../backend/crates/janus-session/src/calls.rs)），其余写进 Agent 规则（OpenCode 的 `launch_opening`，Claude Code 的 `open_meta`）。
- 其他批准和表单原样交给用户，选项一个不少，回复的是 Agent 自己的选项。用户拒绝而 Agent 没给拒绝的选项时，回复「已取消」，绝不退成某个允许的选项（[`Sessions::user_request`](../../backend/crates/janus-session/src/requests.rs)）。
- 等用户回答时，这一轮照常往下读：有的 Agent 会同时问几件事，还接着做别的。每个请求各自显示和回答（[`Requests`](../../backend/crates/janus-session/src/requests.rs)）；用户的消息排到这一轮结束；打断、会话结束或 Agent 退出，没答的全部撤回。用户拒绝后 Agent 自己停下来等新的指示，不算失败。

<a id="turns"></a>
## 一轮、目标和插话

- `session/prompt` 返回不等于目标做完。目标还在进行时，主会话继续跟随 Agent 的输出：它可能自己再开一轮。
- 负责人等看板时不占着一轮反复查，各种 Agent 有自己的等法（[`NativeWait`](../../backend/crates/janus-agents/src/kinds/profile.rs)），由 `Run::lead_waits_by` 按当时的情况选。
- 用户的话优先插进正在进行的一轮，插不进去就排到这一轮结束。十几秒没等到答复时，Agent 可能已经收到，所以不重发也不排队，只告诉用户没有确认（[`Sessions::steer_into_turn`](../../backend/crates/janus-session/src/steering.rs)）。
- 排着的消息，用户能改、能删、能立即发送，都由会话自己的循环裁决，所以一条消息要么拿得回来，要么已经送出（[`Sessions::on_waiting`](../../backend/crates/janus-session/src/waiting.rs)）。立即发送先试插话，插不进去就打断这一轮。
- 斜杠命令和新目标总是单独作为一条提示：和别的话拼在一起，Agent 只把它当文字读（[`Sessions::take_queued`](../../backend/crates/janus-session/src/messages.rs)）。

<a id="background"></a>
## 后台命令，和 Agent 自己开始的一轮

只有用户自己开的对话放开后台命令（[`Conversant::keeps_background`](../../backend/crates/janus-session/src/converse.rs)）。别处以一轮的结束为活的结束，所以关着；Codex 没有开关，只是不跟踪。

- **各家说法不同，只在 [`Background`](../../backend/crates/janus-agents/src/kinds/background.rs) 里翻译成同一种消息。**
- **两轮之间也在读**（[`Sessions::between_turns`](../../backend/crates/janus-session/src/background.rs)）。命令结束后，Claude Code 和 Grok 自己接着做，那也是一轮（`turn.began`）。
- **停下一轮不停后台命令**，和各家的命令行一样；会话结束才停。

<a id="rewind"></a>
## 撤回

用户在对话和值班里撤回 Agent 已经读到的消息时，让 Agent 在自己的会话里忘掉它：同一个会话接着用，之前的内容都在，下一条消息原样发出（[`Sessions::forget_taken_back`](../../backend/crates/janus-session/src/rewind.rs)）。每种 Agent 的办法是 [`Rewind`](../../backend/crates/janus-agents/src/kinds/profile.rs)，能不能用以 `initialize` 的声明为准；Grok 没有声明，按试过的版本认定。

- **忘不掉就说出来，不悄悄留着。** Agent 没有这个能力、拒绝、超时或已经退出时，用户的下一条消息前面写明撤回了哪一句、以新的为准。
- **只撤这一条独占的一轮。** 插进别的消息那一轮的、和别的话一起发出去的，撤掉整轮会带走别的内容，所以只在下一条消息里说明。
- **宁可不撤，不多撤。** 撤回点必须对得上这一条：分叉只从紧挨着的前一轮之后开始，前一轮没有留下消息就不用；两轮说的是同一句话，又只能从回放里认时，也不用。
- **第一条前面没有撤回点**，就在同一个进程里新开一个会话，系统层和用户切换过的选项照旧。会话 id 变了的，之后只恢复新的。
- **文件不还原。** 只用不动文件的办法，消息下面写明 Agent 改过的文件没有还原。
- 会话关着时撤回，或撤回时 Agent 退出了，下次打开后先忘掉，再读新消息。
- 任务的会话可以由用户接管，仍用下一条消息说明。

<a id="session_view"></a>
## 会话里能看到什么

会话更新在 [`acp/updates.rs`](../../backend/crates/janus-session/src/acp/updates.rs) 变成事件，工具调用的形状在 [`calls.rs`](../../backend/crates/janus-session/src/calls.rs) 认出来，只写这一处。

- 一段回复在 Agent 停顿、调用工具、转去思考或这一轮结束时写成一条事件，存全文。思考和正文按到达的先后记；Agent 给了 `messageId` 的，换了一条消息就分开（[`Piece`](../../backend/crates/janus-session/src/acp/updates.rs)）。所以实时看到的顺序和重开后的一样。
- 这之前的逐字输出是实时帧，不入库。事件和帧各走一路，先后不定，用事件序号判断哪个新（[`Previews`](../../backend/crates/janus-view/src/preview.rs)）。
- 只有最新一次才有用的状态（上下文用了多少、正在哪个调用里）留在内存里，由视图叠加显示，变化时经实时帧提醒应用重读视图（[`now.rs`](../../backend/crates/janus-session/src/now.rs)）。上下文用量在一轮结束时写一条 `session.usage`，重启后看到的就是它。
- 一轮的用量见[用量](20261213-usage.md)。
- Agent 压缩上下文时，状态行写「正在压缩上下文」，会话里一条分隔线写着结果（[`compaction.rs`](../../backend/crates/janus-session/src/compaction.rs)）。不报压缩的 Agent（Pi 只有一段回复，Antigravity 什么都不说）不从正文里猜。
- Agent 自己重试模型请求时显示「正在重试」，不算有动静。Agent 把登录问题当普通回复说出来的，按出错处理（[`Profile::answered`](../../backend/crates/janus-agents/src/kinds/profile.rs)）；`pi-acp` 把模型报错的一轮当正常结束，原因由 Janus 的启动器从 Pi 的输出里取出来带上（[`janus-pi-report.mjs`](../../backend/crates/janus-assets/pi/janus-pi-report.mjs)），不读它的会话记录。

<a id="subagents"></a>
## Agent 自己派出的子 Agent

ACP v1 没有子 Agent，各种 Agent 各报各的：怎样听懂、怎样读回全程，写在 [`kinds/subagents.rs`](../../backend/crates/janus-agents/src/kinds/subagents.rs)，没填的就是没有。Antigravity 只说派出过，不说过程和结果，所以没有「打开」。

- 带子会话 id 的更新只进这个子 Agent，绝不写进主会话（[`InTurn`](../../backend/crates/janus-session/src/subagents/mod.rs)）。它放到后台的命令和会话自己的[一起跟踪](#background)。
- SQLite 里一个子 Agent 只有两条事件：派出（名字、任务、它的会话 id）和结束（状态、用时、调用次数、最后的话），另有它要过的审批。全程留在 Agent 自己的会话里，打开时才读（[`Sessions::subagent_whole`](../../backend/crates/janus-session/src/subagents/replay.rs)）：还在跑的读内存，结束了又不在内存里的起一个临时进程回放。代价是 Agent 删了自己的记录，就只剩派出和结果。
- 停下这一轮，它们也停。有的 Agent（OpenCode）的子 Agent 不跟着主会话停，要另外逐个请求（`Subagents::stop`）；它们也可能在这一轮结束后接着做，这时会话不因空闲关闭，用户可以停掉它们，后台命令一起停。
- 它不是团队成员：没有数字员工，不进看板，也不能和它说话。

<a id="new_kind"></a>
## 新增一种 Agent

先看[决策](../decisions/20261223-agent_runtimes.md#kinds)里已经放弃过的做法。

1. 在 `kinds/` 写它的 `Profile` 和 `Driver`，编译器会要求填齐每个字段；没试过的填「不能」。它在用户目录里读写哪些地方（`host_paths`、`never_linked`），见[本机环境](../operations/20261031-security.md#host_env)。
2. 程序从哪来、怎样核对和更新，见[运行组件](../architecture/20261031-runtimes.md)。新的下载来源先写决策，再更新[外部来源](../operations/20261213-security_sources.md#adapter_install)。
3. 用真实的运行组件试：开场的三样东西都到了模型那里，恢复会话后还在，会询问的模式下能调 Janus 的工具。
4. 看它的 MCP 调用、计划、用量和报错长什么样，`calls.rs` 认不认得。
5. 不填 `goal`，它就只做协作者、对话和值班。要让它当负责人，先看[谁能当负责人](../domains/20261031-agents_and_employees.md#lead_capable)。
6. 应用里加上它的图标（[`AgentLogo`](../../frontend/macos/Sources/JanusDesign/AgentLogo.swift)），没有时只显示首字母。
