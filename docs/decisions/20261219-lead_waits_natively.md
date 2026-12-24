# ADR：负责人把等待交给 Agent 自带的机制，由事件叫醒

- 状态：部分被取代（superseded），记录于 2026-12-19。OpenCode 的部分（第 1 条表格里的一行、取舍中的「OpenCode 不用后台 shell」）已被 [ADR：OpenCode 不当负责人](20261223-opencode_does_not_lead.md) 取代（superseded，2026-12-23），其余各条仍然有效。补充 [ADR：需要负责人处理的看板消息推送进负责人的会话](20261102-board_push.md)，不取代它。
- 相关文档：[看板 MCP 工具](../interfaces/20261031-board_mcp.md#wait)、[目标模式与共享看板](../domains/20261031-goal_mode.md#board_push)、[Run 生命周期](../domains/20261031-run_lifecycle.md#watchdog)、[ACP 集成](../interfaces/20261031-acp_integration.md#background_tasks)。

## 背景

负责人派完子任务后没事可做，只能反复调用 `janus.wait`，每次最多 50 秒。协作者跑 10 分钟，负责人就空转十几次：每次返回「没有新消息」都要调用一次模型。本机统计到 593 次这样的空转，约 8650 万 token，占负责人 token 的 57%。

用户要求参考 Claude Code 的 Monitor，等待时不调用模型，有事再由事件叫醒；同时明确要求 Janus 不暂停、不清除、不重设任何 Agent 的目标，目标状态只由 Agent 自己推进。

## 决策

1. 每种 Agent 用自己能做到的、等待期间不调用模型的方式：

   | Agent | 方式 | `wait` 的上限 |
   | --- | --- | --- |
   | Claude Code | 用 Monitor 盯本次 Run 的事件文件（`goals/<run>/lead-events`）后结束这一轮，Janus 把看板推送写进文件，Claude Code 读到后自己开一轮 | 30 分钟 |
   | Codex | 用自带的 `sleep`，Janus 插话叫醒 | 280 秒 |
   | OpenCode | 一次 `wait` 长挂到有事 | 60 分钟 |
   | Grok | 一次 `wait` 长挂到有事 | 30 分钟 |

2. `wait` 的上限按 Agent 给出，低于这个 Agent 等一次 MCP 调用的时间。Claude Code 的 30 分钟要靠三项环境变量（`MCP_TOOL_TIMEOUT`、`CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT=0`、`BUN_CONFIG_HTTP_IDLE_TIMEOUT`），只给负责人进程设，协作者和对话不变。
3. 有人给负责人发消息或接管它的会话时，`wait` 立即返回：四种 Agent 都要等工具返回才读插话、才把这一轮交给用户。
4. 负责人在等看板时，不问目标是否完成（`goal_settle`），不报没有动静，`sleep` 不算原地打转。「在等」由已有状态推出，不另存。
5. Codex 负责人的进程打开 `sleep` 工具（`features.sleep_tool`），协作者不开。

## 取舍

- **不动目标**：暂停目标再在有事时恢复，可以让所有 Agent 都不空转，但用户明确不要。所以只用不改变目标状态的等待：工具挂起、Agent 自己的睡眠和后台通知。
- **Claude Code 用 Monitor 而不是长挂**：长挂也不调用模型，但这一轮一直开着，人在会话里发的话要等 `wait` 返回；Monitor 下这一轮已经结束，Janus 可以立即开新的一轮。Monitor 每 30 分钟到期一次，负责人重新挂上，是唯一的周期开销。按文档，有后台任务在跑时 `/goal` 跳过这一轮的评估，探针确认挂着 Monitor 时目标仍是 `active`。
- **事件文件写完整的推送文字**：负责人醒来就看到消息，不用再调一次 `wait`。探针里一次写入 50 行也全部送达，没有被压掉，所以不改成只写一行信号。
- **OpenCode 不用后台 shell**：OpenCode 给 `wait` 的目标设了 30 分钟计时器，到点会自己把目标设成 paused，Janus 按约束不能恢复。shell 的输出不重置计时器，后台 shell 也躲不开；长挂一次 `wait` 时评审不运行，默认允许 12 小时。
- **Codex 上限 280 秒**：codex-acp 等一次 MCP 调用 300 秒，310 秒的调用在 300.0 秒失败。改它的配置要改令牌的存法，不值得；Codex 平时用 `sleep`，`wait` 只在它没照说明做时接住。
- **Grok 上限 30 分钟**：没有找到它等一次 MCP 调用的上限，所以不超过在 `/goal` 进行中试过的最长时长。这个 ADR 采纳时还没有能登录的账号，当时保持 50 秒，2026-12-23 实测后放宽。

## 后果

- 2026-12-19 的真实 Agent 探针：
  - Claude Code（claude-agent-acp 0.118.1）：不设变量时 90 秒的 MCP 调用在 60.4 秒失败，设了以后 2100 秒的调用成功返回；挂着 Monitor 时 `/goal` 的这一轮 15 秒返回，目标仍是 `active`，静默 10 分钟没有模型调用；写 3 行、一次写 50 行都由 Claude Code 自己开一轮，只经 `session/update` 推送，没有 prompt 响应，50 行全部读到；30 分钟到期时开一轮，负责人重新挂上。
  - Codex：模型自己调用 `sleep`，插话后醒来读到内容，睡眠期间没有模型调用；codex-acp 不把 `sleep` 报给 ACP 客户端，所以 Janus 从「`wait` 叫它睡」推出它在睡。
  - Codex 的 `wait` 280 秒成功，310 秒失败。
  - OpenCode（2.6.4）：`/goal` 里一次 3900 秒的 MCP 调用挂满后成功返回，之后只有一次模型调用。
  - Grok（1.0.116，2026-12-23 补测）：`/goal` 里一次 100 秒和一次 1850 秒的 MCP 调用都正常返回，之后目标照常完成。
- 真实 Run（`real` 场景）里，Claude Code 负责人第一次拿到 Monitor 的说明时没有照做，又调用了 `wait`：它的思考写着 Monitor 是延迟加载的工具还没加载，又担心结束这一轮会被 `/goal` 拦下。说明因此写明 Monitor 没加载时先用 ToolSearch 加载、结束这一轮不会结束目标，之后它照做了。没照做时 `wait` 照常挂起到上限，只是这一轮一直开着。
- 等待期间推送扩大到 `ends_board_wait`（子任务完成也叫醒），只在负责人在等时；它在干活时照旧只推需要它处理的消息。
- 新增 Agent 种类时，同时决定它的负责人怎样等看板（`Goal::board_wait`）。
- 2026-12-23：真实 Run 里，Codex 负责人被一次推送叫醒后没有再调用 `wait`，自己又睡了 12 小时，Janus 当它在干活，下一个子任务完成时没有叫醒它。codex-acp 从 2.17 起上报 `sleep`，「在睡」改为由还没返回的 `sleep` 调用推出，探针里那条推断只留给不上报的旧版本；睡着却没有事可等时由 Janus 问它，见 [Codex 负责人的 `sleep`](../interfaces/20261031-acp_integration.md#codex_sleep)。没有改成要求负责人必须先调用 `wait` 再睡：提示词约束不住模型。
- 2026-12-23：交付后的一轮没有进行中的目标，负责人照 `wait` 的说明挂上 Monitor、结束这一轮，Janus 就把这时的结束语当成报告交付，子任务的结果它还没看到。Monitor 因此只用在目标进行中的时候，其余的轮里 `wait` 长挂到有事（上限仍是 30 分钟，有人发消息时照样立即返回）。没有改成让 Janus 在 Monitor 挂着时继续跟随这一轮：没有目标的状态可看，Janus 分不清负责人自己开的哪一轮结束才算做完。
- 2026-12-23：交付后的一轮里，负责人仍可能不调用 `wait`、自己挂 Monitor 或什么都不挂就结束这一轮，同样把结果之前的结束语交付了。Janus 因此不看它挂没挂 Monitor，只看这一轮结束时它派出的子任务有没有做完：没做完的，等都有了结果先告诉负责人，它看过之后的那一轮才交付（见[交付条件](../domains/20261031-run_lifecycle.md#delivery_conditions)）。只对用 Monitor 的 Claude Code 负责人这样做，其他 Agent 结束一轮就是交付。
