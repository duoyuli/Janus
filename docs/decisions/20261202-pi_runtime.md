# ADR：加入 Pi 作为第三种内置 Agent，只做协作者和对话

- 状态：部分被取代（superseded），记录于 2026-12-02。第 1 条的「API Key」已被 [ADR：Pi 的自定义 API 填地址和密钥，模型列表由 Pi 进程拉取](20261204-pi_custom_api.md) 取代（superseded，2026-12-04）；第 4 条中「现在是 Codex 和 Claude Code」已被 [ADR：加入 OpenCode 和 Antigravity](20261211-opencode_and_antigravity.md) 取代（superseded，2026-12-11）；其余各条仍然有效。来源：[issue #13](https://github.com/duoyuli/Janus/issues/13)，方案在 issue 中经维护者确认。
- 取代：[ADR：内置运行时只保留 Codex 和 Claude Code](20261116-codex_and_claude_only.md) 中删除 Pi 的第 1 条；[ADR：去掉「自定义命令」](20261120-codex_and_claude_code_only.md) 中「Agent 类型只有 Codex 和 Claude Code」（第 1 条）和「每个 Agent 都能做负责人」（第 2 条中的这一句）。
- 部分取代：第 1 条的「API Key」已被 [ADR：Pi 的自定义 API](20261204-pi_custom_api.md) 取代；第 4 条中「现在是 Codex 和 Claude Code」已被 [ADR：加入 OpenCode 和 Antigravity](20261211-opencode_and_antigravity.md) 取代。
- 相关文档：[Agent、角色与工作区](../domains/20261031-agents_and_employees.md#providers)、[ACP 集成](../interfaces/20261031-acp_integration.md#pi_launch)、[ACP 适配器管理](../architecture/20261031-runtimes.md#fixed_versions)、[安全边界](../operations/20261213-security_sources.md#pi_runtime)、[目标模式](../domains/20261031-goal_mode.md#lead_role)。

## 背景

用户希望用 [Pi](https://github.com/earendil-works/pi)（`@earendil-works/pi-coding-agent`）做数字员工。2026-11-16 删除 Pi 时的理由是它的 ACP 适配器 `pi-acp` 启动 `pi` 的参数固定，会话拿不到 Skill。重新对照 `pi-acp` 0.0.35 和 Pi 1.7.0 的源码：

- `pi-acp` 忽略 `session/new` 的 `mcpServers` 和 `_meta`，`initialize` 声明不支持 HTTP MCP；它用 `PI_ACP_PI_COMMAND`（没有时用 `PATH` 里的 `pi`）启动 Pi 的 RPC 模式，把自己的环境原样传下去。
- Pi 自带 MCP，扩展可以在会话里用 `registerMcpServer` 注册服务器，不写文件；命令行有 `--skill`、`--append-system-prompt`、`-e`（加载扩展）和 `--no-approve`（不加载仓库 `.pi` 里的扩展、设置、MCP 和 Skill）。
- Pi 没有 `/goal`，也没有权限模式：命令和改文件都不经确认。
- `pi-acp` 在 `session/new` 返回后把启动信息（版本、加载的上下文文件）作为第一段 `agent_message_chunk` 发出，还把思考强度同时报成 `thought_level` 选项和 ACP 的 `modes`。

## 决策

1. **新增 Agent 类型 `pi`**，基础运行时 `Runtime::Pi`。认证有「复制本机配置」（`~/.pi/agent` 的 `auth.json`、`models.json` 和 `settings.json` 中与模型有关的项）和「API Key」（环境变量，Pi 自动选用有 Key 的厂商）。隔离目录变量是 `PI_CODING_AGENT_DIR`。
2. **会话的开场在启动进程时交给 Pi**：Janus 把这个会话的 MCP 服务器、资源包的 Skill 目录和系统层写进 `JANUS_PI_LAUNCH`，启动 `pi-acp`；`pi-acp` 经 `PI_ACP_PI_COMMAND` 启动 Janus 的启动器 `janus-pi`，启动器读出并删除这个变量，加上 `--no-approve -e janus-pi-ext.mjs --skill … --append-system-prompt …` 在同一进程里运行 Pi；扩展把服务器注册进 Pi 的 MCP。不写任何配置文件，符合[会话启动时注入](20261116-launch_time_resources.md)。
3. **版本由 Janus 锁定**：`pi-acp@0.0.35` 和 `@earendil-works/pi-coding-agent@1.7.0` 装在同一个版本目录 `0.0.35-pi1.7.0-j2`，启动器和扩展随 Janus 写入这个目录。不自动升级、不能手动切换，随 Janus 的新版本换成新的组合（`Fixed`）。Agent 上不能另指 Pi 的路径。
4. **只有提供 `/goal` 的 Agent 能担任负责人**（`Runtime::can_lead`，现在是 Codex 和 Claude Code）。Pi 的数字员工不能开启「可以担任负责人」，保存数字员工、工作区和创建 Run 时都检查；它做协作者、对话和值班以外的一切会话。这是以后接入 Agent 的通用规则。
5. **去掉 `pi-acp` 的启动信息**：`session/new` 的响应带启动信息时，Janus 等下一条消息，正好是这段文字的 `agent_message_chunk` 就丢掉，别的消息照常交回（`skip_startup_banner`）。配置检查的试运行同样处理，不会把它当成回复。
6. **重复的控制项只显示一次**：Agent 的 ACP `modes` 和某个选项的取值完全相同时，不再当作权限模式列出。

## 取舍

- **看板令牌在进程的启动环境里**：会话的看板地址（带令牌）放在 `pi-acp` 和启动器进程的启动环境里，同一用户的其他进程可以读到（例如 `ps -E`）。启动器在 Pi 启动前删掉这个变量，Pi 运行的命令看不到它。比写进文件或命令行参数更窄，明确接受。
- **Pi 不经确认执行**：Pi 没有权限模式，数字员工的「权限」区域是空的。Agent 编辑器顶部写明这一点；需要审批的工作用 Codex 或 Claude Code。
- **不跟随 Pi 的新版本**：锁定版本让启动器、扩展和 `--no-approve` 的行为经过测试再发布，代价是 Pi 的修复要等 Janus 发版。
- **不读 Pi 的会话记录**：Pi 的用量只来自 `pi-acp` 上报的 `usage_update`，没有[按会话记录核对 token](20261126-tokens_from_agent_records.md)。
- **`pi-acp` 的更新提示**：`PATH` 里有 `pi` 时 `pi-acp` 会运行 `pi --version` 和 `npm view` 拼进启动信息；这段文字被第 5 条丢掉，但这两条命令仍会运行。

## 后果

- 「添加 Agent」列出 Codex、Claude Code 和 Pi；空状态的快捷添加按服务端的类型列出。
- 数字员工编辑器在 Agent 不支持 `/goal` 时关掉「可以担任负责人」并写明原因；已经开启的仍可以关掉。
- 新的下载来源和启动方式写进[安全边界](../operations/20261213-security_sources.md#pi_runtime)。
