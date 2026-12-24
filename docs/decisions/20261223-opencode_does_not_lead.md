# ADR：OpenCode 不当负责人

- 状态：已采纳（accepted），记录于 2026-12-23。
- 部分取代：[ADR：加入 OpenCode 和 Antigravity](20261211-opencode_and_antigravity.md) 第 5 条中 OpenCode 能担任负责人的部分，以及取舍中的「多发一条提示」；[ADR：负责人把等待交给 Agent 自带的机制](20261219-lead_waits_natively.md) 中 OpenCode 的部分（第 1 条表格里的一行、取舍中的「OpenCode 不用后台 shell」）。
- 不变：Antigravity 和 Pi 不当负责人；OpenCode 做协作者、对话和值班；它的下载、登录和启动时给出的开场。
- 相关文档：[能担任负责人的 Agent](../domains/20261031-agents_and_employees.md#lead_capable)、[目标状态](../interfaces/20261031-acp_integration.md#goal_status)、[`wait`](../interfaces/20261031-board_mcp.md#wait)。

## 背景

OpenCode 默认不直接调用 MCP 工具，而是写一段脚本，在它自己的 `execute` 工具里调用。经 ACP 报给 Janus 的只有这一次 `execute`，看不出里面调用的是哪个服务器的哪个工具。Janus 要从工具调用里认出负责人在调用看板（`calls::janus_own`）：等看板的 `wait` 会用同样的参数反复调用，认不出来就当成连续做同样的事，误报负责人在原地打转。

另外，OpenCode 的 `/goal` 是一条命令，这一轮立刻返回，Janus 要再发一条继续推进的提示才能跟上，这段流程只有它用。

## 决策

1. **OpenCode 不能担任负责人**，和 Pi、Antigravity 一样由 `Profile::goal` 为空表示。界面选不到，保存数字员工、团队预设、项目和开始任务时拒绝，`janus guide` 由同一份 Profile 写出谁能当。
2. **只为它存在的代码删掉**：`/goal` 返回后的继续提示（`Goal::after_turn`、`goal_settle::carry_on`）、`_meta["opencode/goal"]` 的读取，以及替身 Agent 的 `goal-command`。Grok 也用的 `GoalClear::Command` 和长挂的 `wait` 保留。
3. **拒绝时写出 Agent 的类型和能当负责人的类型**，不再写「不支持 /goal」：OpenCode 有 `/goal`，这句话对它不成立，用户也要知道能换成什么。
4. **不处理已有的数据**：没有人用 OpenCode 当负责人，不加迁移，也不为它写兼容代码。

## 取舍

- **不在 OpenCode 里运行 Janus 的插件**：插件能报出脚本里的每次调用，但要在 OpenCode 的进程里运行 Janus 的代码，并跟着它的插件接口改。只为多一种负责人，不值得。
- **不关掉它用脚本调用工具的方式**：那会改变 OpenCode 在协作、对话和值班里的行为，用户选它就是要它原来的样子。
- **不放宽原地打转的检测**：为了一种 Agent 把认不出的调用都放过，其他负责人真的卡住时也报不出来。

## 后果

- 能担任负责人的 Agent 是 Codex、Claude Code 和 Grok。
- 以后接入的 Agent 要当负责人，除了经 ACP 报告 `/goal` 的状态，还要在工具调用里写明 MCP 的服务器和工具。
- 负责人的额度用完时，不会再建议换到 OpenCode。
- 2026-12-23：脚本做完后，OpenCode 在结果里列出它调用过的工具，值班的原地打转检测据此不计只调用 Janus 工具的脚本，见 [OpenCode 的脚本](../interfaces/20261031-acp_integration.md#opencode_scripts)。决定不变：调用进行中仍看不出是哪个工具，负责人正在等看板也就认不出来。
