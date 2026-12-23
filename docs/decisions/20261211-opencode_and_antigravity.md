# ADR：加入 OpenCode 和 Antigravity，Antigravity 由 Janus 下载、只做协作者和对话

- 状态：部分被取代（superseded），记录于 2026-12-11。来源：维护者要求经 ACP 接入 OpenCode 和 agy（Google Antigravity CLI），并确认了下载方式和登录方式。第 5 条中 OpenCode 能担任负责人的部分和取舍中的「多发一条提示」已被 [ADR：OpenCode 不当负责人](20261223-opencode_does_not_lead.md) 取代（superseded，2026-12-23），其余各条仍然有效。第 3 条之外多了一种认证方式「Google 账号」，见 [ADR：在应用里登录 Antigravity 的 Google 账号](20261223-antigravity_sign_in.md)。
- 取代：[ADR：加入 Pi](20261202-pi_runtime.md) 第 4 条中「现在是 Codex 和 Claude Code」这一句，能担任负责人的条件不变。
- 相关文档：[Agent、数字员工与团队](../domains/20261031-agents_and_employees.md#providers)、[运行组件管理](../architecture/20261031-runtimes.md#release_runtimes)、[ACP 集成](../interfaces/20261031-acp_integration.md#opencode_launch)、[目标状态](../interfaces/20261031-acp_integration.md#goal_status)、[安全边界](../operations/20261213-security_sources.md#opencode_antigravity)。

## 背景

用户希望用 OpenCode 和 Antigravity 的 `agy` 做数字员工。两者都自带 ACP 模式（`opencode acp`、`agy acp`），不需要第三方适配器。对照 OpenCode 2.5.1 的源码和 `agy` 1.5.29 的实测：

- OpenCode 在 npm 上（`@opencode/cli`），原生程序在按平台分的可选依赖里。它不读 `session/new` 的 `_meta`，配置可以从环境变量 `OPENCODE_CONFIG_CONTENT` 内联给出，但其中的 `instructions` 只接受文件路径或链接。它的 `/goal` 是命令：这一轮立刻返回，目标在后台推进，这部分工作不经过 ACP 发给客户端；目标状态在 `session_info_update._meta["opencode/goal"]` 里报告，没有 `_session/goal`，清除要发 `/goal clear`。
- `agy` 不在 npm 上。官方安装脚本从 Google 自动更新服务读发布清单（`{version, url, sha512}`），下载 `storage.googleapis.com` 上的压缩包，还会运行 `agy install` 改 shell 配置。`agy acp` 读 `_meta.antigravity.systemPrompt.append` 和 `additionalRoots`；它的 `/goal` 只在回复正文里写完成标记，不通过 ACP 报告状态。Google 登录只存在 macOS 钥匙串里，配置目录由启动参数 `--gemini-dir` 指定，没有对应的环境变量。`auto` 模式下它调用 MCP 工具前仍会请求批准，也没有在会话级放行某个服务器的 `_meta`。

## 决策

1. **新增 Agent 类型 `opencode` 和 `antigravity`**，各是一个驱动（[ADR：每种 Agent 是一个驱动](20261211-agent_drivers.md)）。运行组件就是它们自己的程序，不经过 Node 启动（`Source::NpmProgram`、`Source::Release`）。
2. **Janus 自己下载 `agy`**：读写在代码里的发布清单，只接受 `https` 地址和 128 位十六进制的 SHA-512，下载整个压缩包、校验后只解出程序，不执行安装脚本。版本和自动升级、切回、固定都走已有的运行组件管理；Janus 启动它们时关掉它们自己的自动更新（`AGY_CLI_DISABLE_AUTO_UPDATE`、`OPENCODE_DISABLE_AUTOUPDATE`）。
3. **Antigravity 共用本机的 Google 登录**：认证方式是「共用这台 Mac 上 agy 登录的 Google 账号」（并复制 `~/.gemini` 里的默认模型）或「Gemini API Key」。前者靠隔离 HOME 链接进去的钥匙串，Janus 不读也不复制凭据。选 API Key 时，Janus 在 Agent 的隔离配置 `antigravity-cli/settings.json` 里写 `modelProvider: gemini`，否则钥匙串里的登录优先。
4. **OpenCode 的开场在启动时给出**：Skill 目录和系统层写进 `OPENCODE_CONFIG_CONTENT`；系统层写成 Agent 临时目录下按内容命名的文件，由 `instructions` 引用。MCP 服务器照常放在 `session/new` 的 `mcpServers` 里。
5. **OpenCode 能担任负责人，Antigravity 不能**：能担任负责人要求 Agent 报告 `/goal` 的状态。OpenCode 的 `/goal` 这一轮返回后，Janus 紧接着发一条继续推进的提示（`Driver::goal_after_turn`）。这条提示加入正在进行的工作，它这一轮到目标结束推进才返回，负责人的工作因此能在会话里看到。确认完成后用 `/goal clear` 清除（`GoalClear::Command`）。
6. **Janus 自己工具的批准请求直接放行**：任何 Agent 为看板工具或 `find_tools` 发来 `session/request_permission` 时，Janus 回复它的 `allow_once`，不问用户。作用与 Claude Code 的 `permissions.allow: ["mcp__janus"]` 相同；经路由调用的资源库工具照常询问。
7. **不读它们的会话记录**：两者的用量只来自 ACP 上报。删除 Run 时删掉 Antigravity 按会话 ID 存在配置目录里的记录；OpenCode 的会话在它的 SQLite 数据库里，不删。

## 取舍

- **新的下载来源**：`agy` 不是开源软件，Janus 下载并执行 Google 发布的程序。SHA-512 和程序来自同一份清单，只能发现传输损坏，不能发现发布方本身的问题，信任边界与运行官方安装脚本相同，但不让脚本改用户的 shell 配置。
- **共用一个 Google 账号**：所有 Antigravity Agent 用同一个账号，用量和账号要求的验证都落在它上面。Google 要求验证账号时，`agy` 只回复「Verification Required」，照常结束这一轮；Janus 认出整条都是这句提示时按登录类错误处理（见[账号要验证的提示](../interfaces/20261031-acp_integration.md#account_notice)）。需要分开计费时选 Gemini API Key。
- **系统层落成文件**：OpenCode 的 `instructions` 只接受路径，系统层只好写进 Agent 自己的临时目录。它不在任何配置目录里，每次启动 Janus 时清空；同一用户的其他进程能读到它，与系统层在 Codex 进程环境变量里的暴露程度相同。
- **多发一条提示**：OpenCode 的会话里会多出一条「按目标继续推进」的提示。不发的话，负责人推进目标的过程不会出现在会话里，Janus 还会在安静 90 秒后打断它问是否完成。OpenCode 自己的目标审查不一定在这一轮结束前给出结论，这时仍由「问负责人是否完成」收尾。
- **Antigravity 不做负责人**：它的 `/goal` 不报告状态，Janus 只能从回复正文里找完成标记来判断目标结束。仓库约定要 Agent 交回结构化的东西时给工具、不解析正文，「问负责人是否完成」里的标记只是兜底，不能当作主路径。

## 后果

- 「添加 Agent」多出 OpenCode 和 Antigravity；Antigravity 的编辑器顶部写明不能担任负责人。
- 隔离 HOME 默认挡住 OpenCode 的配置和数据（`~/.config/opencode`、`~/.local/share/opencode`、`~/.local/state/opencode`、`~/.opencode`）和 `~/.gemini`。
- 新的下载来源、共用的登录和系统层文件写进[安全边界](../operations/20261213-security_sources.md#opencode_antigravity)。
