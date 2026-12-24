# ADR：Antigravity 默认不请求批准，选了权限模式的照所选

- 状态：已采纳（accepted），记录于 2026-12-23。来源：维护者对照 Lody 核对各 Agent 的能力后，同意「Antigravity 默认跳过权限确认，数字员工明确选了模式的按所选」。
- 补充：[ADR：Codex 和 Claude Code 默认不受限运行](20261118-unrestricted_default_mode.md)，那里的默认值规则现在也适用于 Antigravity。
- 相关文档：[会话控制项与权限模式](../domains/20261031-agents_and_employees.md#permission_modes)、[Antigravity 的权限参数](../interfaces/20261031-acp_integration.md#antigravity_permissions)、[安全边界](../operations/20261213-security_sources.md#opencode_antigravity)、[ADR：加入 OpenCode 和 Antigravity](20261223-agent_runtimes.md#own_programs)。

## 背景

六种 Agent 里，只有 Antigravity 默认会停下来等批准：Janus 给它的默认是 Auto，它自己拿不准的操作和 MCP 工具仍会请求批准，协作、对话和值班因此停在收件箱里。`agy` 在 ACP 里没有「不询问」的模式，只有启动参数 `--dangerously-skip-permissions`。

用 `agy` 1.6.3 在临时目录里实测（配置目录用 `--gemini-dir` 隔离，模型换成本地脚本，不用任何账号）：

| 启动方式 | 会话的模式 | 工作目录内改文件 | 工作目录外改文件、运行命令、调用 MCP 工具 |
| --- | --- | --- | --- |
| 不带参数 | Default | 询问 | 询问 |
| 不带参数 | Accept edits | 不询问 | 询问 |
| 带参数 | Default、Accept edits，打开时设或中途切换 | 不询问 | 不询问 |

- 参数写在 `acp` 前面或后面都有效，不改变会话列出的模式。
- 是否询问由进程决定，不记在会话里：不带参数的进程恢复以前跳过批准的会话，会重新询问；带参数的进程恢复以前会询问的会话，不再询问。
- 带了参数，会话里选什么模式都拦不住。

没有验证的：

- **Auto**：`agy` 只对一部分账号提供它，上面的测试环境里没有。「选了 Auto 时该问的还会问」依据的是不带参数时它照自己的规则执行，没有用真实账号跑过。
- `agy` 的更新记录写着，带参数时系统命令的禁止清单、企业管理员要求的审查和用户自己的拒绝规则仍然有效。这是厂商的说法，没有测。

## 决策

1. **没有选权限模式时跳过批准**：默认模式是 `skip-permissions`，名字用参数的叫法 Skip permissions，说明写「工具直接执行，不请求批准」。它是一个打开会话时给的模式（`Profile::opening_modes`，和 Grok 共用），给的方式是启动参数（`OpeningMode::args`）。它排在 `agy` 自己列出的模式旁边（`Profile::lists_modes`）。
2. **选了 Default、Accept edits 或 Auto 的，进程不带这个参数**：每个会话有自己的进程，所以参数只影响这一个会话。新开、恢复和值班再次开工，都按成员快照里的模式决定带不带。
3. **拿不准时询问**：只有快照里明写 `skip-permissions` 才带参数，没写模式的不带。选过的模式 `agy` 现在不提供（例如账号没有 Auto）时，用 `agy` 当前的模式，不落回默认；保存数字员工的其他设置时，也留着这个选择。
4. **会话打开后不能在「跳过」和「会询问」之间切换**：跳过批准的会话不列出权限切换，服务端也拒绝，因为切过去以后界面写着会询问，实际不会。会询问的会话照常在 `agy` 自己的模式之间切换，里面没有 Skip permissions。
5. **已有的也改**（数据版本 149）：没有选过权限的任务、对话和值班改用 Skip permissions。旧的默认值 `auto` 写在成员快照里，和选了 Auto 看上去一样，所以按记录判断：在会话里切换过权限、数字员工现在或当时选了模式、数字员工已经找不到，都算选过，保持不变。

## 取舍

- **影响范围变大**：没有改过权限的 Antigravity 可以不经确认修改任意文件、执行命令、访问网络和调用资源库的工具，和 Codex、Claude Code、Grok 的默认相同。它读到的网页和仓库内容里要是有恶意指令，也少了用户确认这一道。
- **不给所有 Antigravity 进程都带参数**：那样最简单，但 Default 和 Accept edits 会形同虚设。
- **不由 Janus 代为批准请求**：Janus 收到请求就自动同意也能不停下来，但权限由 Agent 的原生机制决定（[ADR：权限交给 Agent 原生模式](20261031-agent_native_permissions.md)），Janus 不替用户点同意。
- **直接和 Agent 的对话里选过 Auto 的，有一种情况认不出来**：旧版本里 Auto 就是默认，开始页选它和不选存的一样。这样的对话要是从没用过别的模式，升级后按没选过处理。

## 后果

- 数字员工编辑器和开始页多一项 Skip permissions，标为默认，编辑器写明从新开的会话起生效。要让它先问，改选其他三种之一。
- 额度用完、换成另一种 Agent 接着做时，权限用那种 Agent 的默认值，换到 Antigravity 也是如此，和换到 Codex、Claude Code 的规则相同。
- 协作者选了会询问的模式时，请求照常进收件箱，子任务停在那里等用户。
