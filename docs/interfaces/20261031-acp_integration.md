# ACP 集成

本文说明 Janus 作为 ACP 客户端，怎样与运行组件子进程通信：传输方式、使用的方法、`_meta` 扩展、会话设置和用户请求的回复格式。Agent 类型和权限模式的业务规则见 [Agent、数字员工、项目与团队](../domains/20261031-agents_and_employees.md)。

## 导航

- [传输](#transport)：修改运行组件进程的启动和结束时阅读。
- [initialize](#initialize)：修改能力协商时阅读。
- [使用的方法](#methods)：查 Janus 调用了哪些 ACP 方法时阅读。
- [`_meta` 扩展](#session_meta)：修改传给运行组件的扩展参数时阅读。
- [系统层：Janus 的说明和用户的长期要求](#standing_instructions)：修改系统层注入的内容时阅读。
- [会话设置](#session_setup)：修改会话打开后的设置时阅读。
- [会话中能看到什么](#session_view)：修改会话更新怎样变成事件时阅读。
- [实时帧](#live_frames)：修改会话输出在写成事件之前的预览时阅读。
- [换了文件夹的会话](#load_elsewhere)：修改会话换文件夹后怎样接上，或新增一种 Agent 时阅读。
- [会话中切换控制项](#session_controls)：修改中途切换模型或模式时阅读。
- [目标状态](#goal_status)：修改 `/goal` 的状态跟随时阅读。
- [插话](#steering)：修改插话时阅读。
- [Pi 的启动](#pi_launch)：修改 Pi 怎样拿到看板、Skill 和系统层，或它的启动信息时阅读。
- [OpenCode 的启动](#opencode_launch)：修改 OpenCode 怎样拿到 Skill 和系统层，或它的启动变量时阅读。
- [Antigravity 的权限参数](#antigravity_permissions)：修改 Antigravity 的启动参数，或它什么时候请求批准时阅读。
- [Claude Code 会话的环境默认值](#background_tasks)：修改 Claude Code 的环境变量时阅读。
- [操作电脑](#computer_use)：修改 Codex 会话怎样拿到操作电脑的程序，或怎样认出它的状态时阅读。
- [用户请求的回复](#user_request_replies)：修改审批、表单的回复时阅读。

<a id="transport"></a>
## 传输

- JSON-RPC 2.0 over stdio，每行一个 JSON 对象。帧、请求 id、响应路由和取消由官方 Rust SDK [`agent-client-protocol`](https://github.com/agentclientprotocol/rust-sdk) 处理（稳定 v1）；`backend/crates/janus-session/src/acp/client.rs` 负责启动子进程、`initialize`，并把 SDK 收到的通知和请求交给编排器。
- 每个会话一个子进程：环境变量只来自 Janus 构造的 `AgentSpec.env`，不继承 Janus 自己的环境；工作目录是 Run 的工作目录，stderr 写入 `~/.janus/logs/goals/<run>/`（对话是 `logs/chats/<run>/`）下的日志文件。运行组件本身怎样安装和选版本见 [运行组件管理](../architecture/20261031-runtimes.md)。
- 子进程在自己的进程组中运行，结束会话时整组终止：先向进程组发 `SIGTERM`，5 秒内没退出再向整组发 `SIGKILL`，运行组件启动的 Agent 进程不会留下来；之后最多再等 3 秒，卡在内核里退不出的进程不会让关闭会话一直挂着（`AcpConn::kill`）。
- 单个请求默认 30 分钟超时；进程退出时，所有未完成的请求以「Agent 进程已退出」失败，会话随后收到结束信号。

<a id="initialize"></a>
## initialize

Janus 声明的客户端能力：

```json
{
  "fs": { "readTextFile": false, "writeTextFile": false },
  "terminal": false,
  "elicitation": { "form": {}, "url": {} },
  "session": { "notices": {} },
  "_meta": { "jetbrains": { "air": {} }, "terminal_output_delta": true }
}
```

Janus 不代 Agent 读写文件或运行终端，Agent 用自己的工具直接操作工作目录。`elicitation` 表示 Janus 可以处理表单和链接两种表单请求。`session.notices` 表示 Janus 会把 Agent 的 `notice` 更新显示给用户（ACP schema 1.25.0 起稳定），见[会话中能看到什么](#session_view)。声明 AIR 客户端后，官方运行组件会提供目标状态（`_meta.jetbrains.air.goal`）。`_meta.terminal_output_delta` 让运行组件把命令的输出分段放在工具调用更新的 `_meta.terminal_output_delta` 里，退出码放在 `_meta.terminal_exit`：Codex 运行组件对没有声明它的 AIR 客户端完全不发命令的输出。

Janus 读取的 Agent 能力：

| 字段 | 用途 |
| --- | --- |
| `agentInfo.name`、`agentInfo.version` | 配置检查中显示；整个 `agentInfo` 记在 `attempt.started` 的 `data.agentInfo` |
| `mcpCapabilities.http` | 会话能不能连 HTTP MCP 服务器（`Profile::takes_http_mcp`，Pi 由 Janus 的扩展注册，总是算能）。协作者靠看板的 `submit` 交结果，不能时这次尝试直接失败；负责人、值班、整理和对话的会话不能时不给看板和 `janus-tools` |
| `loadSession` | 为 `true` 时，回到原会话都用 `session/load`：重启或失败后接着尝试、`continues` 续接、`retry` 的 `continue`、负责人和对话回到原会话；为 `false` 时新开会话 |
| `promptCapabilities.image` | 为 `true` 时，提示里附上图片块，见[图片附件](../domains/20261031-run_lifecycle.md#attachments) |
| `quota` | 声明了才读账号的剩余额度，见[剩余额度](#quota_status) |
| 顶层 `_meta.steering.supported` | 为 `true` 时，用户的消息、负责人的回复、看板推送和冲突提醒通过 `_session/steering` 插入正在进行的一轮，见[插话](#steering) |

<a id="methods"></a>
## 使用的方法

| 方向 | 方法 | 用途 |
| --- | --- | --- |
| Janus → Agent | `initialize` | 握手 |
| Janus → Agent | `session/new` | 打开会话，带 `cwd`、`mcpServers`、`_meta` |
| Janus → Agent | `session/load` | 回到原来的会话，带 `sessionId`、`cwd`、`mcpServers`、`_meta`；历史回放的更新被丢弃（等到 0.5 秒没有新消息，最多 10 秒），只有其中最后一份斜杠命令（`available_commands_update`）不是历史，放回去交给接下来读这个会话的地方记录；期间 Agent 的请求一律回复错误 |
| Janus → Agent | `session/set_config_option` | 设置模型、推理强度和其他会话控制项；会话进行中用户也可以切换，见[会话中切换控制项](#session_controls) |
| Janus → Agent | `session/set_mode` | 为通过 session modes 声明的控制项设置模式 |
| Janus → Agent | `session/prompt` | 发送一轮提示：一个文字块；Agent 声明了 `promptCapabilities.image` 时，后面附上文字点名的图片块，见[图片附件](../domains/20261031-run_lifecycle.md#attachments)；文字里以 `@路径` 提到的工作目录里的文件，每个附一个 `resource_link` 块（`file://` 绝对路径，`name` 是相对路径），ACP 要求所有 Agent 都支持这种块 |
| Janus → Agent | `session/cancel`（通知） | 打断当前一轮 |
| Janus → Agent | `_session/steering` | 把消息插入正在进行的一轮，内容块与 `session/prompt` 相同，带 `_meta.steering.idleBehavior: "promptRequired"`；返回 `outcome: "injected"` 表示成功；15 秒没有回答时不再等，按「不确定」处理，见[插话](#steering) |
| Janus → Agent | `_session/goal` | 清除负责人的目标（`action: "clear"`），见 [目标状态](#goal_status) |
| Janus → Agent | `quota/status` | 会话打开后问一次账号的剩余额度，见[剩余额度](#quota_status) |
| Agent → Janus | `quota/status_update`（通知） | 账号的额度变了，内容和 `quota/status` 的回答相同 |
| Agent → Janus | `session/update`（通知） | 流式输出（`agent_message_chunk`）、思考（`agent_thought_chunk`）、工具调用（`tool_call`、`tool_call_update`）、计划（`plan`）、斜杠命令（`available_commands_update`）、模式和选项的变化（`current_mode_update`、`config_option_update`）、用量（`usage_update`）、会话信息（`session_info_update`），见[会话中能看到什么](#session_view) |
| Agent → Janus | `session/request_permission` | 审批请求，转给用户 |
| Agent → Janus | `elicitation/create` | 表单或链接请求，转给用户 |

Agent 发来的其他请求（例如 `fs/*`、`terminal/*`）回复「janus does not implement this client method」错误。

<a id="session_meta"></a>
## `_meta` 扩展

`session/new` 和 `session/load` 用同一组 `mcpServers` 和 `_meta`（`Sessions::opening`），恢复的会话因此保留它的 Skill、MCP 和系统层。`mcpServers` 只有 Janus 自己的两个 HTTP 端点：成员有 MCP 服务器时是这个 Run 的 MCP 路由 `janus-tools`，然后是看板 `janus`（对话只在它的数字员工打开了 `proposeEmployees` 时有，见[看板 MCP 工具](20261031-board_mcp.md#transport)）；Agent 连不了 HTTP MCP 时两个都没有。资源库的服务器不逐个放进去，它们的值也不交给 Agent，见[资源库](../domains/20261116-resource_library.md#delivery)。`_meta` 按 Agent 类型不同；Pi 和 OpenCode 的运行组件不读它，开场见 [Pi 的启动](#pi_launch) 和 [OpenCode 的启动](#opencode_launch)。

Claude Code：

```json
{
  "claudeCode": {
    "options": {
      "settings": { "permissions": { "allow": ["mcp__janus"] } },
      "plugins": [{ "type": "local", "path": "<成员的资源包>" }]
    }
  },
  "systemPrompt": { "append": "<Janus 的说明和用户的长期要求>" }
}
```

- `claudeCode.options` 原样交给官方 Claude Code 运行组件，运行组件把它展开进 SDK 的选项。`settings.permissions.allow` 让 Janus 自己的看板工具（只读写这个 Run 的看板）不用审批；没有它时，Claude Code 在默认模式下每次协作者写进展都会请用户批准（真实运行中发现）。Codex 通过工具的只读标注得到同样的效果。数字员工选择的权限模式对其他所有工具照常生效。
- `plugins`：资源库里有 Skill 时才有。资源包作为本地插件加载，只在这个会话中有效，不写进配置目录；插件里只有一个 Skill `janus-skills`，在会话中显示为 `janus:janus-skills`，见[资源库](../domains/20261116-resource_library.md#delivery)。
- `systemPrompt.append`：负责人会话放负责人说明和用户的长期要求，协作者会话放协作约定和用户的长期要求（见下一节）。只追加，不替换 Claude Code 自带的系统提示。

Codex：

```json
{ "additionalRoots": ["<成员的资源包>"] }
```

- 资源库里有 Skill 时才有。运行组件调用 Codex 的 `skills/extraRoots/set`，读取资源包中的 `.agents/skills`，其中只有 `janus-skills`，显示为 `$janus-skills`；这个目录同时加入会话的文件访问范围。Codex 的系统层在进程环境变量 `CODEX_CONFIG` 中，不在 `_meta` 里，见下一节。

Antigravity：

```json
{
  "antigravity": { "systemPrompt": { "append": "<Janus 的说明和用户的长期要求>" } },
  "additionalRoots": ["<成员的资源包>"]
}
```

- `antigravity.systemPrompt.append`：`agy acp` 在 `initialize` 的 `agentCapabilities._meta.antigravity.systemPrompt.append` 声明支持，只追加到它自己的系统提示之后。顶层的 `systemPrompt` 它不读。
- `additionalRoots`：资源库里有 Skill 时才有。`agy` 从资源包的 `.agents/skills` 读到 `janus-skills`。
- Antigravity 选了会询问的权限模式时，调用 MCP 工具前会请求批准，没有放行某个服务器的 `_meta`；Janus 自己工具的请求由 Janus 直接放行，见[用户请求的回复](#user_request_replies)。

Grok：

```json
{
  "rules": "<Janus 的说明和用户的长期要求>",
  "pluginDirs": ["<成员的资源包>"],
  "yoloMode": true,
  "askUserQuestion": false
}
```

- `rules`：追加到 Grok 自己的系统提示之后（包在 `<human_rules>` 里）。只在建会话时读，`session/load` 恢复的会话保留建会话时的系统提示。
- `pluginDirs`：资源库里有 Skill 时才有。资源包按 Claude Code 插件的布局（`.claude-plugin/plugin.json` 和 `skills/`）作为插件只为这个会话加载。
- `yoloMode`、`autoMode`：会话的权限，`session/new` 和 `session/load` 都读。Always-approve（默认）是 `yoloMode: true`；Auto-review 是 `yoloMode: false`、`autoMode: true`；Ask 是两个都为 `false`，恢复时不能省略，省略就沿用会话原来的。只在打开会话时给：中途切换的 `x.ai/yolo_mode_changed` 没有回执，Janus 不用。见[会话控制项与权限模式](../domains/20261031-agents_and_employees.md#permission_modes)。
- `askUserQuestion: false`：关掉它问用户问题的工具，这个工具等不到回答要等 30 分钟。

<a id="standing_instructions"></a>
## 系统层：Janus 的说明和用户的长期要求

一个会话的系统层（`system_layer`）依次由下面几部分组成，在整个会话中都有效，优先级高于各轮提示：

1. **Janus 的说明**：负责人会话是负责人说明（`goal_collaboration`，后面接重启后新开会话时的看板状况 `resume_collaboration` 和留给负责人的消息；交付后的对话新开会话时还是它，后面接 `conversation_collaboration`：目标、上次交付和最近的对话），协作者会话是协作约定（`collaborator_rules`），见[目标模式](../domains/20261031-goal_mode.md#collaborator_rules)；值班的会话是值班说明（`loop_collaboration`），整理项目记忆的会话是整理说明（`consolidation_collaboration`）。能写记忆的会话（负责人、协作者、值班）在说明末尾接项目记忆一节（`memory_section`）。项目里的对话没有协作机制要说，这一段只有共享资料和项目记忆一节；临时对话没有这一段。这一段和之前的对话由持有者给出（目标 Run 的 `Runs::collaboration`，Solo 的 `Conversant::system`，按种类的协作说明由 `KindHooks::collaboration` 给出），会话层本身不按种类拼。
2. **关于你**：Wiki「我」页的「做事的方式」「偏好」两节的快照，对话和团队的会话都带，用户关掉时不带，见[管家的 Wiki：关于你](../domains/20261206-steward_wiki.md#about_you)。它由持有者给出（`Conversant::about_you`，负责人和协作者的会话在 `lead_goal`、`attempt` 里取）。
3. **之前的对话**：对话、值班和整理新开会话时的最近对话（`said_so_far`）。
4. **用户的长期要求**：Provider 的「自定义提示词」和数字员工的「指令」，`standing_instructions` 把两者合成一段（Provider 在前，数字员工在后）。整理项目记忆的会话只带 Provider 的自定义提示词，不带数字员工的指令，见[整理](../domains/20261123-project_memory.md#consolidation)。

系统层不写 MCP 工具和 Skill 的用法：看板、值班、项目记忆和资源库的工具由 Agent 从 `mcpServers` 自己加载，用法和限制只在各工具的说明里；每个服务器在 `initialize` 的 `instructions` 里介绍自己：看板一个工具一行、只说做什么，`janus-tools` 列出背后的服务器、用途和工具，让 Agent 知道有这些工具、用到时去看说明或用 `find_tools` 找（见 [ADR：MCP 路由照 magpie 只给三个工具](../decisions/20261126-mcp_router_three_tools.md)）；资源库的 Skill 经 `janus-skills` 由 Agent 按自己的 Skill 机制加载，见 [ADR：Janus 只注入协作规则](../decisions/20261125-collaboration_only_injection.md)。

Janus 编写的说明、段落标签、工具说明和看板消息按 Run 的语言（中文或英文）给出，见[注入的语言](../domains/20261031-goal_mode.md#prompt_language)。数字员工指令、Provider 自定义提示词、共享资料、用户留言和历史对话保留原文。

`Profile::instructions` 按 Agent 的类型选择注入方式（`InstructionChannel`，`backend/crates/janus-agents/src/kinds/`，写在每种 Agent 的 Profile 里）：

| Agent | 通道 | 做法 |
| --- | --- | --- |
| Claude Code | 系统提示 | `session/new`、`session/load` 的 `_meta.systemPrompt.append` |
| Pi | 系统提示 | Janus 的启动器给 Pi 加上 `--append-system-prompt`，见 [Pi 的启动](#pi_launch) |
| OpenCode | 系统提示 | 写成一个指令文件，经启动时的 `OPENCODE_CONFIG_CONTENT` 的 `instructions` 引用，见 [OpenCode 的启动](#opencode_launch) |
| Antigravity | 系统提示 | `session/new`、`session/load` 的 `_meta.antigravity.systemPrompt.append` |
| Grok | 系统提示 | `session/new` 的 `_meta.rules` |
| Codex | 开发者指令 | 运行组件启动时读取环境变量 `CODEX_CONFIG`（JSON），合并进 `thread/start` 和 `thread/resume` 的配置。Janus 每个会话启动一个运行组件进程，把 `developer_instructions` 写进这个进程的 `CODEX_CONFIG`，与网关配置合并；成员权限模式对应的线程审批和沙箱设置也一起写进去（`member_spec`，见[会话控制项与权限模式](../domains/20261031-agents_and_employees.md#permission_modes)） |

Janus 把注入的内容记成 `session.prompt` 事件，都带 `via`（`system` 或 `developer`），会话页可以展开查看。有 Janus 说明的会话记两条：协作说明（`channel` 为 `collaboration`，负责人说明、协作约定、值班说明或整理说明，会话页标为「团队协作说明」）和用户的长期要求（`channel` 为 `instructions`，会话页标为「数字员工的指令」）。临时对话没有前一条；新开会话接着之前的对话时，最近的对话另记一条（`channel` 为 `history`，标为「之前的对话」）。带了「关于你」的会话另记一条（`channel` 为 `about_you`，标为「关于你」，带「我」页的提交和条数）。

<a id="reload_system_layer"></a>
### 恢复会话时的系统层

`session/load` 恢复的会话已经有自己的系统层，Janus 原样交回它打开时的那一份，不重新拼：`recorded_system` 从事件日志中取这个会话最近一次记下的各段（带 `via` 的 `session.prompt`），按原顺序拼回。系统层一变，运行组件就会把它当作新的指令再交给模型（codex-acp 在 `thread/resume` 时把不同的 `developer_instructions` 当作修改系统提示词），所以恢复时只要有一个字不同，Agent 就会收到第二份指令。恢复成功时 Janus 不记新的 `session.prompt`，会话页不会出现第二份注入。

负责人的目标会话在编排器重启后从中断处继续时同样这样加载（`lead_goal` 和对话共用 `open_conversation`）。只有新开会话才用新拼的系统层：对话、值班、整理和交付后负责人的对话在这里带上之前的对话（`said_so_far`、`conversation_collaboration`），重启后新开的负责人会话带上看板状况和最近的对话（`resume_collaboration`）。Codex、Pi 和 OpenCode 的系统层在运行组件启动时就定了（`Profile::system_at_launch`），所以 `open_conversation` 先用原会话的系统层启动运行组件去加载；Agent 不支持加载或加载失败要新开、而新系统层和原来不同时，关掉这个运行组件，用新的系统层重新启动。Claude Code 和 Antigravity 的系统层随 `session/new` 传入，用同一个运行组件新开即可。子任务的尝试恢复会话（从中断处继续、`continues`、回到原会话返工）时，成员和协作约定都没变，系统层和原来相同，同样不再记录。

Skill、MCP 和权限模式本身不属于系统层，它们按各 Agent 自己的机制生效，系统层不提它们，见[资源库](../domains/20261116-resource_library.md#delivery)。

<a id="load_elsewhere"></a>
### 换了文件夹的会话

临时对话放进项目、值班的项目搬了位置之后，会话要在另一个文件夹里接着用。`session/load` 的 `cwd` 换成新文件夹时，各家的表现（2026-12-22 用真实的 Agent 试过，Grok 是 2026-12-23 用 1.0.116 试的）：

| Agent | 换 `cwd` 加载原会话 |
| --- | --- |
| Codex、Claude Code | 接着原来的会话，在新文件夹里干活 |
| OpenCode、Grok | 报错，加载不了 |
| Pi | 不报错，但仍在原来的文件夹里干活 |
| Antigravity | 没有试过，按不能处理 |

`Profile::loads_elsewhere` 记着这件事。不能的 Agent 在文件夹变过之后不加载原会话，直接在新文件夹里新开一个，带上最近的对话（`moved_since_session`，`backend/crates/janus-session/src/converse.rs`）。

<a id="load_library"></a>
### 恢复的会话和资源库

`session/load` 带着和上次不同的 Skill 或 MCP 服务器时，模型知不知道，各家不同（2026-12-22 用真实的运行组件接替身模型接口试过，看的是恢复后发给模型的请求；Grok 是 2026-12-23 用 1.0.116 和真实模型试的，看的是模型的回答）：

| Agent | 换了 Skill | 换了 MCP 服务器 |
| --- | --- | --- |
| Claude Code | 告诉模型新的 `janus-skills` 描述；一个不剩时不说 | 会话里已经有 `janus-tools` 时，不再告诉模型它的新介绍 |
| Codex | Skill 目录只在 `thread/start` 时登记，恢复时读存下的那份 | 每个请求都带 `janus-tools` 现在的介绍和工具 |
| Pi | 每次启动重新写进系统提示词 | 每个请求都带现在的工具 |
| Grok | 模型看不到新的资源包 | 告诉模型现在的介绍，工具能调用；模型也还记得之前的介绍 |
| OpenCode、Antigravity | 没有试过，按不能处理 | 没有试过，按不能处理 |

`Profile::loads_new_skills` 和 `loads_new_servers` 记着这件事，[值班](../domains/20261121-loops.md#watcher_settings)据此决定接着原来的会话还是新开。

<a id="session_setup"></a>
## 会话设置

打开会话后，`configure_session` 按以下顺序应用数字员工的选择：

1. 模型和推理强度：数字员工指定的值与当前值不同时，调用 `session/set_config_option`。Agent 不提供数字员工指定的模型时，会话以错误结束，提示重新选择模型；不提供指定的推理强度时，沿用当前值。改变模型后重新读取选项，因为可选的推理强度可能随模型变化。
2. 会话控制项：对成员 `session` 中的每个值（数字员工的选择，加上数字员工没有选择时 Codex 的 Full access 或 Claude Code 的 Bypass permissions，见[会话控制项与权限模式](../domains/20261031-agents_and_employees.md#permission_modes)），按控制项的来源调用 `session/set_config_option`（`configId` + `value`）或 `session/set_mode`（`modeId`）。
3. Plan 模式：开启着的 Plan 控制项设为关闭值（布尔为 `false`，Codex 的下拉为 `off`）；当前值为 `plan` 的下拉控制项改为第一个其他选项。规则见 [不使用 Plan 模式](../domains/20261031-agents_and_employees.md#no_plan_mode)。

用 `session/load` 恢复的会话也走这几步，前提是 Agent 在 `session/load` 的返回里给出 `configOptions`：给了才知道现在是什么、能切成什么。核实过 Claude Code、Codex、Pi 的适配器，以及 OpenCode（2.6.7）、Antigravity（1.6.3）和 Grok（1.0.116）会给，后三家换完以后下一轮确实用新的，记在各类型的 `Profile.loads_with_options`。Antigravity 恢复的会话不记得上次选的模型和强度，返回的是默认值，所以每次恢复都要重新切。[值班](../domains/20261121-loops.md#watcher_settings)的人换了模型时，据此决定接着原来的会话还是新开。选择改回「默认」（空值）时没有要切的值，会话留在原来的模型上，所以值班这时也新开。

实际生效的设置记录在 `data.config` 中：主会话（负责人、对话、值班、整理）在打开时的 `member.status`，协作者在 `attempt.started`。

<a id="session_view"></a>
## 会话中能看到什么

Janus 把会话的更新转成事件（`acp_view.rs`），应用照着显示，让人在 Janus 里看到的和直接用这个 coding agent 时一样：

| ACP 更新 | 事件 | 说明 |
| --- | --- | --- |
| `agent_message_chunk` | `member.message` | 回复文字，`data.text` 存全文，不截断（只有事件的一行摘要 `text` 截到 80 字）。连续的片段在 1 秒没有新内容、下一次工具调用或这一轮结束时写入一条，应用把同一个 Agent 连续的几条合成一个气泡 |
| `agent_thought_chunk` | `member.thought` | 思考，和回复同时写入，带想了多久（`data.ms`，从第一段到 Agent 开始说话或动手），应用中折叠成一行「想了 N 秒」 |
| `tool_call`（还没完成） | `tool.started` | 进行中的工具调用，`data.live` 为 `true`；完成后由同一 `callId` 的 `tool.call` 替换 |
| `tool_call_update`（完成、失败或取消） | `tool.call` | 带 `data.callId`、`data.status`（`completed`、`failed`、`cancelled`；Claude Code 因这一轮被打断而停下的调用报失败并带 `_meta.claudeCode.nonExecutionKind`，记为 `cancelled`）；输入输出的摘要放不下时，完整的输入（最多前 16000 字）和输出的最后 16000 字记在 `data.full`；命令的退出码（`_meta.terminal_exit`，或 Codex 输出外层 JSON 的 `exit_code`）记在 `data.exit`，输出里只留正文；从 `tool_call` 到结束用了多久记在 `data.ms`；`locations` 记在 `data.files`；AIR 扩展的 `_meta.jetbrains.air.commandTitle` 记在 `data.about`；MCP 调用的服务器和工具（AIR 扩展的 `_meta.jetbrains.air.mcp`、Claude Code 的 `mcp__<服务器>__<工具>`、Codex 输入里的 `server` 和 `tool`）记在 `data.mcp`，经 `janus-tools` 的 `call_tool` 转出的记它转到的那个；内容里的文件改动（`diff`）记在 `data.diffs`（`path`、`old`、`new`，每一边最多约 12000 字节） |

一轮结束时（正常返回、出错、被打断或 Run 被停止）还没回来的调用，Janus 照 ACP 对客户端的要求记为 `cancelled`（`end_calls`）。同一次调用的 `tool_call_update` 合进 Janus 记着的这次调用（`acp_view::merge_call`）：没给的字段不变；`_meta` 按 JSON merge patch（RFC 7396）合并，没提到的键不变，值为 `null` 的键删除，对象逐键合并；`_meta.terminal_output_delta` 的输出接在已有输出后面，记为 `_meta.terminal_output`（整段的 `terminal_output` 直接替换）。命令的输出、实时帧里运行中的输出都从这里读。
| `plan` | `member.plan` | 计划的全部条目（`content`、`status`、`priority`）；和上一份相同时不记录。Antigravity 不发 `plan`，它的计划是对自己的 `update_steps` 工具的调用（`name` 为 `update_steps`，`rawInput.steps` 是 `title` 和 `status`，每次给出整份），由 `Profile.plan_call` 换成同样的计划，不再记为工具调用；`done` 记为 `completed`，ACP 没有的 `skipped` 和 `failed` 原样保留，应用里分别标成已跳过和失败 |
| `available_commands_update` | `session.commands` | 斜杠命令（`name` 不带 `/`、`description`、`hint`）；官方运行组件给 AIR 客户端的 Skill 命令带 `_meta.jetbrains.air.kind: "skill"`，记为 `skill: true`，应用据此把 Skill 单独分组。Agent 什么时候发都记：一轮中、两轮之间（对话等用户的消息时，例如 Claude Code 在会话打开后、找到新 Skill 时发）和 `session/load` 之后（`Sessions::record_commands`）；和这个会话上一次记录的相同时不记录，这份记录按会话保存，新会话从头记 |
| `current_mode_update` | `session.control` | Agent 自己切换了模式。报来的模式和会话当前的模式相同时不记录：Claude Code 每轮开头都报一次当前模式，包括 Janus 打开会话时设好的那个，有时连报两次。当前的模式按这个会话记录过的事件推出（`agents::session_options::ModeTrack`）：会话打开时那条 `session.controls` 里类别为 `mode` 的选项的值，再加上之后每次成功的切换，包括用户切的和 Agent 真切的；之后的 `session.controls`（Agent 的 `config_option_update`、换模型时一并变了模式）只改当前值，不算会话里说过，紧跟着报来的这个模式照常记录。恢复的会话没有返回选项时，沿用事件里记下的模式。用户切到同一个模式照常记录。这项检查之前存下的重复记录按同一规则推断，会话视图不显示，数据不改 |
| `config_option_update` | `session.controls` | 选项变了，记录整份新的选项 |
| `usage_update`；`session/prompt` 返回的 `usage` 和 `_meta.quota.model_usage`（Grok 是 `_meta.usage`） | `session.usage` | 上下文快照（`used`、`size`、可选 `cost`）；一轮的 token（`inputTokens`、`outputTokens`、`totalTokens`、`cachedReadTokens`、`cachedWriteTokens`、`thoughtTokens`）和按模型的 `models`，Grok 另有这一轮的费用 `turnCost` |
| `notice` | `session.notice` | Agent 给用户的提示（例如某个集成用不了、退回了默认配置）：`data.severity`（`info` / `warning` / `error`，未知的值原样保存）、`data.title`、可选的 `data.description`。会话里显示为一行旁注，`warning` 用橙色、`error` 用红色，其余是灰色；不放进发给 Agent 的任何内容。一轮进行中到达的才记；会话空闲、等下一条消息时到达的不记 |
| `session_info_update` 的 `_meta.codex.error`（只有 Codex） | `session.retrying` | 模型请求失败、Agent 自己在重试，见[正在重试](#retrying) |
| `session/prompt` 返回的 `stopReason` 是 `max_tokens`、`max_turn_requests` 或 `refusal` | `turn.stopped` | 这一轮没做完就停了，`data.reason` 是原因（`StopReason`）；会话里由 Run 视图按读者的语言写一行旁注，带下一步建议：回复停在半截可以让它接着写，步数到了上限可以让它接着做，拒绝了可以换个说法或新开会话。`end_turn` 和 `cancelled` 不记 |
| 不经 ACP：Agent 自己的会话记录 | `session.usage`（`data.source: "records"`） | 会话到目前为止按模型的累计 token，这一轮进行中每 20 秒读一次、有变化才记，这一轮结束时（包括出错、超时和被打断）再记一次，见[用量口径](20261213-usage.md#usage_accounting) |

会话打开时，Janus 还把它提供的选项（模型、推理强度、其他下拉控制项，按 `agents::session_options` 整理，当前值是应用数字员工设置之后的值）记为一条 `session.controls`。

<a id="retrying"></a>
### 正在重试

模型请求失败时，Codex 自己重试几次，每次在 `session_info_update` 的 `_meta.codex.error` 里报告：`message` 是第几次（`Reconnecting... 2/5`），`additionalDetails` 是原因，`willRetry` 为 `true`。同一处也报告不再重试的错误，所以只认 `willRetry === true`（`Profile.retrying`）。Janus 每次重试记一条 `session.retrying`，内容和上一条相同时不记。

Codex 不说什么时候接上了。之后来了回复、思考、工具调用或计划，或者这一轮结束，Janus 就记一条 `data.over` 为 `true` 的 `session.retrying`。

会话的视图把还没结束的重试放在 `quiet` 里：立刻显示「正在重试：原因」，悬停提示是 Codex 的原话；认得出的原因（服务商出错、限流、断网等）用和失败时相同的文字。它不在会话里占一行，结束后就不再显示。重试不算停滞检测的「有动静」，见[停滞检测](../domains/20261031-run_lifecycle.md#watchdog)。形状取自 codex-acp 2.17.0 接一个断开连接、返回 503 的模型接口；别的 Agent 没有这样的上报。

<a id="account_notice"></a>
### 账号要验证的提示

Google 要求验证账号时，`agy` 不报错：这一轮只回复一句「⚠ Verification Required」（或「Verify your account to continue」），照常以 `end_turn` 结束。Janus 把它当成登录类错误（`Profile.account_notice`、`Profile::answered`）：这一轮以错误结束，不把这句话记成回复，用户看到的是账号要先验证、去哪里处理；检查里的试运行同样不通过。

只有这一轮说过的全部内容就是这句提示才算（去掉首尾空白、⚠ 和句号后整句相同）。回复里引用、解释这句话，或者它前后还有别的内容，都是正常回复。这句话单独出现时先不写入会话也不预览，后面还有内容就照常显示。这条规则按 `agy` 里的文字和其他客户端的处理写成，没有用要验证的真实账号试过。

### 用量字段的口径

`session.usage` 的几种形态含义不同，Janus 原样记录，口径由用量账本统一处理：

- `usage_update`：`used` 是此刻在上下文里的 token，`size` 是上下文窗口大小，`cost` 带 `amount` 和 `currency`，是会话的累计费用，但不是所有运行组件都发。快照按更新原样记录，不去重。
- `session/prompt` 返回的 `usage`：这一轮提示自己的 token。ACP v1 的 `Usage` 注释写「across session」，与 `PromptResponse` 的「Token usage for this turn」矛盾；v2 改为「the completed work」，Claude Code 和 Codex 运行组件也都按每轮实现（Claude Code 在每轮开始清零，Codex 取这一轮前后的会话总量之差）。
- 返回值的 `_meta.quota.model_usage`：Claude Code 和 Codex 运行组件按模型给出这一轮的计数（`token_count` 里缓存读取叫 `cachedInputTokens`，缓存写入叫 `cachedWriteTokens` 或 `cacheWriteInputTokens`，推理叫 `reasoningOutputTokens`）。Claude Code 的 `usage` 只算主循环，`model_usage` 还算子 Agent 和压缩，所以 Janus 把它按 ACP 的字段名记为 `models`，账本优先用它（`acp_view::prompt_usage`）。
- Grok 的返回没有 `usage` 和 `_meta.quota`，这一轮的用量和费用在 `_meta.usage`，见[用量口径](20261213-usage.md#usage_accounting)。
- 缺的字段写 `null`，不写 0。
- `session/prompt` 返回的 token 只在这一轮正常返回时才有：进行中的一轮看不到，崩溃、超时或被杀掉的一轮永远没有。所以 Janus 还读 Agent 自己的会话记录（`agent_records`），找到记录的会话只按记录计 token，返回值里的 token 照常记下但不再计入，见[用量口径](20261213-usage.md#usage_accounting)。

每轮相加、按模型归集、费用和提醒的规则见[用量口径](20261213-usage.md#usage_accounting)。会话卡片的「本会话 上下文」「上一轮 N tokens」读的是这个会话最后一条带上下文或顶层 `totalTokens` 的 `session.usage`（会话记录的读数只有按模型的累计值，不改变它们），和 Run 累计值分开，见 [macOS 应用](../architecture/20261206-macos_run_page.md#usage_ledger)。

Janus 仍然声明不提供文件读写和终端（`clientCapabilities.fs`、`terminal` 都是 `false`）：Agent 直接在工作目录里读写、运行命令，输出随工具调用回来（命令的输出在 `_meta.terminal_output_delta` 里，见 [initialize](#initialize)）。

<a id="live_frames"></a>
## 实时帧

事件按[上表](#session_view)写入：回复在 Agent 停顿 1 秒或开始下一次工具调用时写成一条，工具调用在完成时写成一条。在这之前，会话正在做的事先以帧的形式发出（`session/live.rs`），Run 的事件流把它们合成每个会话的预览送给客户端，让回复逐字出现、命令运行时就能看到输出。会话发出的帧：

| `kind` | 内容 |
| --- | --- |
| `say` | 还没写成事件的回复（`text`：全部，超过约 8000 字时只带结尾，从那一段的第一个换行起，让预览跟着 Agent 写的地方增长；写成的事件仍是全文）和思考（`thought`，最后约 4000 字） |
| `tool` | 运行中的一次工具调用：`callId`、`title`、`tool`（ACP 的 `kind`）、`input`、`status`，以及 `output`：到目前为止的输出，只取最后 16 行、约 4000 字 |
| `end` | 这一轮结束了，无论正常返回、出错还是被打断；它预览过的内容要么已经写成事件，要么不会再有 |

- 每帧都带 `actor`、`subtask`、`attempt`，说明是哪个会话的；还带 `seq`，即发出这一帧时这个 Run 最新事件的序号。
- 事件流为它自己发出的东西维护每个会话的预览（`run_view/preview.rs` 的 `Previews`），只把比客户端已经收到的同一会话记录更新的内容放进去：`say` 帧的 `seq` 小于这个会话最新一条 `member.message` 或 `member.thought` 时丢弃，发出更新的这两种事件时清掉预览；`tool` 帧在同一 `callId` 的 `tool.call` 发出后丢弃；`end` 帧清掉这个会话的预览。事件和帧走两路广播，到达顺序不固定，靠 `seq` 判断而不靠先后。
- 预览变了时，事件流发一条 `event: live`，`data` 是 `{"previews": {"<会话>": <预览> | null}, "seq": <事件序号>}`。`seq` 是这一帧对应的最新事件：事件流已经发出的最新事件，帧本身是在更新的事件之后做出的时取帧的 `seq`；因记录到达而清掉预览的帧就是那条记录的序号。客户端等它显示的视图覆盖了这条事件再换上预览，让预览和取代它的记录在同一次重画里交接。
- 预览的内容：会话按 `subtask:<id>`、`member:<id>` 命名（一个子任务会话的帧同时改变它的子任务会话和执行它的成员的会话），预览是 `{text, thought, tools}`，`tools` 按 `callId` 给出每个运行中的调用 `{title, tool, input, output, status, verb, what, mono}`（后三项是这次调用写成一行的动词和对象，按事件流的 `lang` 写好，`mono` 表示对象是命令或文件名）；`null` 表示这个会话没有要预览的了。客户端原样放进去，不自己合并或丢弃。一个 Agent 的会话优先显示它子任务之外的预览。
- 同一会话最多每 100 毫秒一帧：回复或思考有新片段、或某个运行中的调用有更新时才发，第一帧不等。写入事件的时机和内容不变，所以回放、用量账本、看板和收件箱都和没有实时帧时完全一样；实时帧只是预览，Run 不在内存中时没有，回放时应用也不显示。
- 没有应用订阅时不发帧。

<a id="session_controls"></a>
## 会话中切换控制项

会话打开期间，用户可以在会话卡片中切换 Agent 提供的模型、推理强度和模式（`control` 操作，见 [Run 操作](20261206-http_api_runs.md#run_actions)）。Janus 把它交给这个会话（`Steer::Control`），无论 Agent 正在执行一轮、还是在人工接管中等待消息：来源是 session modes 的调用 `session/set_mode`，其他调用 `session/set_config_option`。成功后记一条 `session.control`（`data.by` 为 `user`）；返回了新的选项时，再记一条 `session.controls`。失败时 `session.control` 的 `data.failed` 为 `true`，会话照常继续。只在打开会话时生效的权限（`via` 为 `opening`，见[会话控制项与权限模式](../domains/20261031-agents_and_employees.md#permission_modes)）记在 `session.controls` 里，但不列出来切换；以这种模式打开的会话收到切换 `mode` 的操作时，Janus 不发给 Agent，按失败记录。Plan 类的选项和值不在可选范围内，规则见 [不使用 Plan 模式](../domains/20261031-agents_and_employees.md#no_plan_mode)。恢复的历史会话沿用事件中最后一次 `session.controls`；重新打开的会话返回了选项时以新的为准。

<a id="goal_status"></a>
## 目标状态

Agent 报告 `/goal` 的状态（例如 `active`、`paused`、`complete`），位置写在 Profile 的 `goal`（`GoalReport`）里，Janus 只按这个会话的 Agent 读：官方 Codex 和 Claude Code 运行组件写在 `session_info_update` 的 `_meta.jetbrains.air.goal`，只在客户端声明了 AIR 时发送；Grok 用自己的扩展通知 `_x.ai/session_notification`，其中 `update.sessionUpdate` 为 `goal_updated`，带 `objective` 和 `status`（清除后是 `cleared`）。`Profile::session_update` 由此推出一条通知里哪部分算会话更新：ACP 的 `session/update`，以及目标报告所在的扩展通知（Grok 的这一条）。其他 Agent 的目标状态不读，它们[不能担任负责人](../domains/20261031-agents_and_employees.md#lead_capable)。Janus 只在主会话（负责人、对话、值班、整理）里读它，协作者的会话不读，状态变化记为 `goal.status` 事件（`data.status`，目标被清除时为 `null` 或 `cleared`；`data.objective`），事件文字由服务端按状态写：进行中、已完成、已暂停（Codex 的 `paused`，Grok 的各种 `*_paused` 和 `budget_limited`）、已清除，其他状态原样写出；状态为 `active` 时，即使 `session/prompt` 已经返回，也继续跟随会话的输出。

负责人确认完成后，Janus 按 `Goal::clear` 清除目标，不读 Agent 声明的 `controlMethod`：Codex、Claude Code 调用 `_session/goal`（`action: "clear"`，15 秒超时）；Grok 没有这个方法，发一轮 `/goal clear`。三种 Agent 的 `/goal` 都在发出它的这一轮里推进。

<a id="steering"></a>
## 插话

Agent 声明了 `_meta.steering.supported` 时，会话正在进行的一轮可以插入消息（`steer_turn`）：

1. Janus 发出 `_session/steering`，内容是消息的文字和 `@路径` 引用块，并带 `_meta.steering.idleBehavior: "promptRequired"`。返回 `outcome: "injected"` 时记 `message.routed`（`delivery: "steer"`）和 `message.delivered`（`data.applied: true`）。
2. Agent 在下一个安全点把消息交给模型：Codex 立即读到；Claude Code 在当前工具调用结束后读到。这次插入已经成功时，不再另发通知。
3. Agent 明确拒绝（返回别的 `outcome`，或 JSON-RPC 错误，例如这一轮正在结束）或没有声明插话时，用户的消息排队到这一轮结束；负责人的回复打断这一轮后立即发送。
4. 15 秒（`SessionsConfig::steer_timeout`）没有回答或连接断开时结果不确定：Agent 可能已经收到。Janus 不排队、不打断，也不自动重发，记 `message.routed`（`delivery: "steer"`，`data.unconfirmed: true`），不记 `message.delivered`；会话里这条插话写明没等到确认、可能已经读到，没生效的话由用户再发一次。重启后它也不再作为留言补发。
5. 用户的消息是斜杠命令（`/` 加一个以字母开头、不含 `/` 的名字，例如 `/compact`、`/review main`；`/Users/...` 这样的路径和 `/` 前带空格的不算，`is_command`）时不插话，直接排队到这一轮结束，作为单独的一轮发出：插进正在进行的一轮，或和别的文字拼成一条提示，Agent 只会把它当成一段文字读到，不会执行命令。

排队的消息在这一轮结束后按发出的顺序切段发送（`take_queued`）：每个斜杠命令单独一轮，相邻的普通消息合成一轮。Janus 自己要接在后面的话不拼在命令后面：负责人还没交付时，普通消息后面加「请结合这些信息继续推进目标」，命令后面不加；交还托管时，交还提示和命令之后排队的消息一起发，排在命令那一轮之后（`Control::resume`）。命令那一轮结束后，照常发下一段。用户接管着这个会话（接管，或打断并接管）时，这一轮里用户自己发的、没插进去的消息是用户给下一轮的话（`Control::word`）：这一轮结束后马上作为下一轮发出（`message.delivered`），和接管后用户再发的消息一样，不等交还，这一轮结束前撤回它时同样离开队列、没有读过（`unqueue`）；排队的其他消息（负责人的回复、Janus 的话）仍等交还；两轮之间用户接管着时收到的这些消息也一样，排队等交还，不作为下一轮发出。用户在这一轮里交还时，它们并进排队的消息。

会话还在打开时（Agent 已经启动，第一轮还没开始）用户发的消息，等第一轮开始就插进去。这一轮的 `session/prompt` 在开始跟随这一轮时就发出（`AcpConn::send_request` 调用时即发出请求，不等第一次等待回复），所以插话总在提示之后到达 Agent，有这一轮可以加入，不会被当作空闲会话的插话拒绝、排到这一轮结束。

负责人跟随进行中的目标（`session/prompt` 已经返回、目标仍是 `active`）时没有可以等待的一轮：插不进去的消息立即作为新的一轮发送，不等目标结束；一轮返回时队列里还有消息（例如排在命令后面的），也立即发下一段。

用户给负责人新的目标（`goal` 操作，或在目标任务负责人的输入框里发 `/goal …`，都是 `Steer::Goal`）时不插话也不排队：Janus 发 `session/cancel` 打断这一轮（`message.routed` 的 `delivery: "interrupt"`），这一轮返回后 `/goal <新目标>` 单独作为下一轮发出，排在已经排队的消息前面；负责人跟随进行中的目标时同样先 `session/cancel`，再立即发出。Claude Code 和 Codex 都按自己的 `/goal` 换掉目标，目标状态照常从 `session_info_update` 读（`goal.status`）。

`idleBehavior: "promptRequired"` 表示没有正在进行的一轮时不替客户端开始新一轮：Agent 返回 `promptRequired`，Janus 把消息留在队列里，按正常的 `session/prompt` 流程发送，完成和用量仍归那一轮。

<a id="pi_launch"></a>
## Pi 的启动

Pi 的运行组件 `pi-acp` 忽略 `session/new` 的 `mcpServers` 和 `_meta`，`initialize` 也不声明 HTTP MCP。所以 Pi 会话的开场在启动进程时交给它（`Profile::opens_at_launch`），而不是在 `session/new` 里：

1. 启动运行组件前，Janus 把这个会话的 MCP 服务器（看板、`janus-tools`，ACP 的 `mcpServers` 格式）、资源包里的 Skill 目录（`<资源包>/skills`）和系统层写成 JSON，放进运行组件进程的环境变量 `JANUS_PI_LAUNCH`（`Profile::launch_opening`、`Opening::at_launch`）。同时设 `PI_ACP_PI_COMMAND` 指向版本目录里的启动器 `janus-pi`，`JANUS_NODE` 是 Janus 用的 Node（`Fixed::env`）。
2. `pi-acp` 用 `--mode rpc` 启动 `janus-pi`。启动器读出并删除 `JANUS_PI_LAUNCH` 和 `JANUS_PI_PROVIDER`（自定义 API，见[下一节](#pi_gateway)），把 MCP 服务器放进进程内的全局变量，加上 `--no-approve -e janus-pi-ext.mjs --skill <目录> --append-system-prompt <系统层>`，在同一个进程里运行版本目录中的 Pi。
3. Janus 的扩展 `janus-pi-ext.mjs` 把服务器逐个注册进 Pi 自带的 MCP（`registerMcpServer`，`exposure: "direct"`），工具名是 `mcp__<服务器>__<工具>`；有自定义 API 时再注册它的模型。

启动器和扩展在 `backend/crates/janus-assets/pi/`，安装时写进 Pi 的版本目录，见[锁定版本的运行组件](../architecture/20261031-runtimes.md#fixed_versions)。不写任何配置文件。一个进程只开一个会话，开场随进程定下：对话恢复时系统层变了，就像 Codex 一样重启进程（见[恢复会话时的系统层](#reload_system_layer)）。Pi 没有 `/goal`，不能担任负责人。协作者、对话、[值班](../domains/20261121-loops.md#loop_model)和整理项目记忆都不用 `/goal`，也不要求能担任负责人，可以是 Pi，开场都这样交给它。取舍见 [ADR：加入 Pi](../decisions/20261202-pi_runtime.md)。

`pi-acp` 在 `session/new` 返回时带 `_meta.piAcp.startupInfo`，随后把同一段文字（Pi 的版本、加载的上下文文件、可能的更新提示）作为第一段 `agent_message_chunk` 发出。Janus 在打开会话和配置检查的试运行时等下一条消息（最多 5 秒），正好是这段文字就丢掉，别的消息照常交回（`AcpConn::skip_startup_banner`），所以它不会成为 Agent 的第一句话。

<a id="pi_gateway"></a>
### Pi 的自定义 API

Pi 自己只认各厂商的 Key 变量，不读 `ANTHROPIC_BASE_URL` 这类地址，也不会去自定义地址拉模型。所以「自定义 API」由 Janus 的扩展接上：

1. 启动 Pi 的会话时，`Driver::sign_in_env` 把接口格式、Base URL、API Key 和默认模型写成 JSON，放进 `JANUS_PI_PROVIDER`。启动器读出并删除它，Pi 和它运行的命令看不到。
2. 扩展（`janus-pi-gateway.mjs`）请求模型列表：OpenAI 的两种格式是 `<Base URL>/models`，带 `Authorization: Bearer`；Anthropic Messages 去掉地址末尾的 `/v1` 后请求 `/v1/models`，带 `x-api-key`。超时 20 秒。
3. 列表里的对话模型注册成 Pi 的模型来源 `janus`（`registerProvider`，Key 按原文传入，`$` 和开头的 `!` 转义）。每个模型的上下文窗口、最大输出、图片输入、推理和价格先取接口返回的字段（`context_window`、`context_length`、`max_output_tokens`、`modalities`、`reasoning`、`pricing` 等），再取 Pi 自带目录里同名模型的，最后用 Pi 的默认值；推理强度的映射取自 Pi 的目录。名字或类型是 embedding、rerank、语音、审核、图像生成的去掉，接口写明了服务端点（`native_endpoints`）的只留所选格式能用的。
4. 默认模型排在第一个；列表里没有它也照样加上。新会话（`session_start` 的 `startup`、`new`）的模型不是 `janus` 的时，扩展把它换成第一个。之后 Janus 的模型选项（[会话控制项](../domains/20261031-agents_and_employees.md#permission_modes)）照常切换。

拉列表失败（地址错、401、不是 JSON）或列表里没有对话模型时，扩展只在标准错误写一行原因（`Janus: could not read the model list: …`），Pi 照常启动但没有 `janus` 的模型，配置检查在打开会话或试运行一步失败，日志里能看到这行。取舍见 [ADR：Pi 的自定义 API](../decisions/20261204-pi_custom_api.md)。

<a id="opencode_launch"></a>
## OpenCode 的启动

OpenCode 的运行组件不读 `session/new` 的 `_meta`，Skill 和系统层在启动 `opencode acp` 时给出（`Profile::opens_at_launch`），MCP 服务器照常放在 `mcpServers` 里：

- **内联配置**：`launch_opening` 把一份配置写进进程的环境变量 `OPENCODE_CONFIG_CONTENT`。它的 `skills` 是成员资源包的 `skills` 目录，`instructions` 是系统层文件。OpenCode 的 `instructions` 只接受路径或链接，所以系统层写进 Agent 临时目录（`TMPDIR`）下的 `janus-opencode/<内容哈希>.md`，同样的内容落在同一个文件。`permission` 只有一条，放行 Janus 自己的工具，见[OpenCode 调用 Janus 的工具](#opencode_own_tools)。这份配置只在这个进程里有效，不写进 Agent 的配置目录，里面没有看板的地址和令牌：它运行的命令读得到这个变量。
- **配置目录**：`OPENCODE_CONFIG_DIR` 指向 Agent 的隔离配置目录，那里只有导入的模型和提供商设置，见[导入本机配置](../operations/20261031-security.md#local_config_import)。
- **自动更新**：设 `OPENCODE_DISABLE_AUTOUPDATE=1`，版本由 Janus 的运行组件管理决定。
- **权限**：OpenCode 默认允许全部工具，只有读 `.env` 一类的文件会询问；它只有 `build` 和 `plan` 两种模式，没有更细的权限模式。项目自己的 `opencode.json` 可以用 `permission` 改成每次都询问。

系统层在启动时就定了，恢复会话时系统层变了就要换一个进程，见[恢复会话时的系统层](#reload_system_layer)。

<a id="opencode_scripts"></a>
## OpenCode 的脚本

OpenCode 把 MCP 工具放进一段脚本里调用，经 ACP 报来的只有运行脚本的这一次 `execute`。实测 2.6.7：

- **做完才说调用了什么**：进行中只有脚本的文字（`rawInput.code`）。完成或出错时 `rawOutput.metadata.toolCalls` 列出脚本里的每一次调用，工具写成 `<服务器>.<工具>`，内置工具、`fetch` 和查找工具的 `search` 也在里面，不截断。
- **原地打转检测**：值班的检测不计 Janus 自己的工具。脚本按 `toolCalls` 认：只调用了 Janus 自己的工具（[`janus_<记录 id>`](#opencode_own_tools) 的，或 `janus-tools` 的 `find_tools`）的不计，混有任何别的调用照常计入，一次调用也没有的也计入（`calls::only_janus`）。不从脚本的文字判断。协作者的检测对每种 Agent 都计入所有调用，对话不做这项检测，这里没有区别。

<a id="opencode_own_tools"></a>
## OpenCode 调用 Janus 的工具

项目把 OpenCode 设成每次都询问时，它的协作者调用 `submit` 交结果也会询问。Janus 直接放行自己的工具（[用户请求的回复](#user_request_replies)）靠的是请求里写明的服务器和工具，OpenCode 的请求里没有。用真实的 2.6.7 加替身模型和替身 MCP 服务器实测：

- **逐个工具询问**：询问的不是整段脚本，是脚本里的每一次调用，混着调用时每个要问的各问一次。权限的名字是 `<服务器>_<工具>`，内置工具是它自己的名字，`fetch` 也要问。
- **请求里看不出是哪个工具**：`session/request_permission` 每次都只写 `execute` 和整段脚本，没有内部工具的名字。所以不能由 Janus 收到请求后放行，要由 OpenCode 自己的规则放行。
- **权限的名字会重**：`janus` 的 `ask_user` 和 `janus_ask` 的 `user` 都是 `janus_ask_user`，放行一个就放行了另一个。Janus 看不到项目的 `opencode.json` 里有哪些 MCP 服务器，排除不了。

做法：

- OpenCode 的会话里，Janus 的服务器叫 `janus_<记录 id>`（`Profile::own_server`），别的 Agent 仍叫 `janus`。别的服务器的名字不会以它开头，权限的名字就不会重。
- 内联配置放行 `janus_<记录 id>_*`。同一条也写进 `build` 和 `plan`，因为项目给某个模式写的规则排在给全部模式写的后面，后面的算数。其他工具一条不写，照项目和 OpenCode 的默认询问；同一段脚本里混着别的调用时，那个调用照样问。
- 系统层末尾加一句，说明文中写的 `janus.<工具>` 在哪个服务器上（`Sessions::opening`）。
- `janus-tools` 的 `find_tools` 不放行，照常询问。项目给自己定义的模式写了规则的，Janus 的工具也照那条规则询问。

<a id="antigravity_permissions"></a>
## Antigravity 的权限参数

`agy` 在 ACP 里列出 Default、Accept edits、Auto（只对一部分账号）和 Plan，没有不请求批准的模式。不请求批准要在启动时给参数 `--dangerously-skip-permissions`（`OpeningMode::args`，`member_spec` 加在 `acp` 和 `--gemini-dir <隔离目录>` 之后），成员快照里的模式是 `skip-permissions` 时才给，配置检查不给。

用 `agy` 1.6.3 实测，是否询问由进程决定，和会话的模式、会话以前怎样打开都无关：

- 带参数的进程里，Default 和 Accept edits 的会话也不询问，打开时设和中途切换都一样；恢复以前会询问的会话，也不再询问。
- 不带参数的进程恢复以前跳过批准的会话，会重新询问。
- 参数不改变会话列出的模式和当前值，所以 `add_opening_mode` 在 `session.controls` 里把这种会话的 `mode` 写成 `skip-permissions`，`via` 写成 `opening`。

不带参数时，Accept edits 只放行工作目录内的文件修改，Default 都询问。Auto 在测试环境里没有提供，没有实测。规则和取舍见[会话控制项与权限模式](../domains/20261031-agents_and_employees.md#permission_modes)和 [ADR：Antigravity 默认不请求批准](../decisions/20261223-antigravity_skips_permissions.md)。

<a id="background_tasks"></a>
## Claude Code 会话的环境默认值

Janus 为 Claude Code 设置 `CLAUDE_CODE_DISABLE_BACKGROUND_TASKS=1`：Janus 把返回的一轮当作 Agent 的回答，而 Claude Code 允许把命令或子 Agent 放到后台，这一轮会在工作完成之前返回。

`CLAUDE_CODE_DISABLE_BACKGROUND_TASKS` 不影响 Monitor 工具（官方文档写明 MCP 任务和 Monitor 照常在后台运行）。目标进行中的负责人用它盯看板的事件文件：挂上后这一轮返回，目标仍是 `active`，期间不调用模型；文件里有新行时，Claude Code 以 task-notification 自己开一轮，只经 `session/update` 推给客户端，没有 prompt 响应，Janus 照常跟随（见[看板推送](../domains/20261031-goal_mode.md#board_push)）。Monitor 到期时也开一轮。Monitor 的调用在 ACP 里是一个 `tool_call`（`_meta.claudeCode.toolName` 为 `Monitor`，`rawInput` 有 `command` 和 `timeout_ms`），立即完成。

负责人的进程另外设三项，让一次 `janus.wait` 能挂到 30 分钟（[`wait`](20261031-board_mcp.md#wait)）：`MCP_TOOL_TIMEOUT=2400000`（一次 MCP 调用的上限，默认 60 秒），`CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT=0`（不按没有输出判超时），`BUN_CONFIG_HTTP_IDLE_TIMEOUT=2400`（HTTP 连接的空闲上限，默认 300 秒）。协作者和对话不设，它们的 MCP 调用仍是 60 秒。三项来自 `Goal::board_wait`，替换 Agent 上填写的同名变量。

Janus 还设置 `CLAUDE_CODE_DISABLE_AUTO_MEMORY=1`：Claude Code 的 auto memory 按工作目录保存，而 Janus 里每个 Run 和对话都有自己的目录，下一个 Run 读不到；项目的知识放在[项目记忆](../domains/20261123-project_memory.md#native_memory)里。

官方 Claude Code 运行组件不提供 `dontAsk` 权限模式。选了这个模式的数字员工会以 Agent 当前的模式运行（实际生效的模式记在 `member.status` 的 `data.config` 中），需要在数字员工设置中重新选择。

<a id="codex_sleep"></a>
## Codex 负责人的 `sleep`

Codex 负责人的进程在 `CODEX_CONFIG` 里打开 `features.sleep_tool.mode = "always_on"`，不管用的是哪个模型，工具清单里都有 `sleep`；协作者和对话不开。`sleep` 睡到时长用完或有插话进来（「Sleep interrupted by new input」），期间不调用模型，`/goal` 的这一轮也不返回。睡下之前已经插进来、它还没读的话也会让 `sleep` 立即返回。看板有事时 Janus 插话叫醒它，见[看板推送](../domains/20261031-goal_mode.md#board_push)。

codex-acp 从 2.17 起把 `sleep` 报给客户端：开始时是一条 `tool_call`，`kind` 为 `other`，`title` 为 `Sleep 43200s`（不是整秒时写成 `Sleep 1500ms`），`status` 为 `in_progress`，`rawInput` 只有 `{ "durationMs": 43200000 }`；结束时是同一个 `toolCallId` 的 `tool_call_update`，只带 `status: "completed"`，没有说是睡满了还是被叫醒的。Janus 只在 `calls::codex_sleep` 认这个形状，并且只对 Codex 负责人自己的会话用（`Holder::sleeps_in`）；shell 里的 `sleep` 是 `execute` 调用，不算。负责人是不是在睡由这一轮还没返回的调用推出（`Turn::calls_out`，记在 `Watch::calls_out`），和是谁叫它睡的无关。

2.16 和更早的版本不上报 `sleep`。这时从 `wait` 叫它睡、它之后没再调用别的工具，推出它在睡（`Watch::told_to_wait`）；它不经 `wait` 自己睡下时 Janus 看不出来。

<a id="request_timeout"></a>
### 模型请求的超时

Janus 默认设置 `API_TIMEOUT_MS=120000`：Claude Code 自己默认等模型回复 10 分钟，网关收下请求却不回复时，会话会停在这一轮 10 分钟才重试；改成 2 分钟后，同样的情况 2 分钟就重发。这个值只是默认值，Agent 上填写的 `API_TIMEOUT_MS` 会替换它，`API_TIMEOUT_MS=` 会去掉它。

<a id="computer_use"></a>
## 操作电脑

Codex 的会话打开时，`mcpServers` 里多一个用命令启动的服务器 `computer-use`，`session/new` 和 `session/load` 都带（`Sessions::opening`，`backend/crates/janus-session/src/computer_use.rs`）。它是这个 Agent 自己目录里的那一份 OpenAI 的程序，怎样下载和放置见[操作电脑的程序](../architecture/20261031-runtimes.md#computer_use)。不写进 Agent 的配置文件，也不在提示词里提到。

- **谁有**：任务的负责人和协作者、对话、值班（`Holder::operates_mac`）。项目记忆的整理和 Agent 的配置检查没有。那一份还没准备好时不带，会话照常打开。
- **环境变量**：`CODEX_HOME` 是 Agent 的配置目录，少了它，程序启动的是用户 `~/.codex` 里的后台服务；`PATH` 的第一项是运行组件自带的 `codex` 所在的目录，程序用它读权限设置。
- **由 Codex 启动**：程序只接受 OpenAI 签名的 `codex` 作为直接的父进程，所以它不经 MCP 路由。用户自己把同一个程序加进资源库时，经路由本来就用不了；会话已经自带时不再给资源库的那一份，记为 `skipped`。
- **启动不了时**：Codex 的运行组件照常打开会话，并发来一条失败的工具调用 `mcp__computer-use__startup`，内容是原因。Janus 据此在设置里写明「上次没启动起来」。它的工具返回「Computer Use permissions are …」时写明缺 macOS 权限，调用成功时两者都清掉。
- **询问**：先问用户的权限模式下，操作一个应用前的询问和其他批准请求一样到达 Janus，见[用户请求的回复](#user_request_replies)。「完全访问」下 Codex 自己同意，不发请求。

<a id="quota_status"></a>
## 剩余额度

Claude Code 和 Codex 的运行组件声明 `agentCapabilities.quota`，ACP 里还标着不稳定。只有 `Profile::plan_pool` 写了账号自己那一池的类型才读（`janus_agents::quota::account`），显示的规则见[剩余额度和重置时间](../domains/20261031-run_lifecycle.md#quota_status)。

- **`quota/status`**：参数为空，不带会话。`session/new` 或 `session/load` 成功后发一次，最多等 30 秒，不挡住会话。Claude Code 要先有会话才有数据。
- **`quota/status_update`**：一份完整的报告，代替上一份。它说的是账号，不是会话，所以在连接上截下，不交给读会话的地方。
- **形状**：`pools[]` 每池有 `poolId`、`label` 和 `meters[]`；每个 `meter` 读 `label`、`usedPercent`、`window`（ISO 8601 时长）、`resetsAt`（带时区的时刻）和 `status`（`ok`、`warning`、`exceeded`）。账号自己的那一池是 `plan`（Claude Code）或 `codex`（Codex），别的池用自己的 `label` 作名字。没有固定长度的 `window`，或既没有用量也没有认识的状态的，跳过。
- **错误 `-32003`**：这一轮因为额度用完被拒绝，`data.resetsAt` 是什么时候可以再试，可能没有。是不是额度用完仍由错误文字判断，见[额度用完](../domains/20261031-run_lifecycle.md#quota)。

报告不写进事件日志；没有回答时日志只写是哪个 Agent，不写错误内容。

<a id="user_request_replies"></a>
## 用户请求的回复

`session/request_permission` 请求的是 Janus 自己的工具（看板 `janus` 的工具，或 `janus-tools` 只列出资源库的 `find_tools`）时，Janus 直接回复 Agent 的 `allow_once` 选项，不记事件，也不问用户（`calls::janus_own`）。这些工具是会话向 Janus 回报的通道，和 Claude Code 的 `permissions.allow`（见 [`_meta` 扩展](#session_meta)）作用相同；经 `call_tool` 或 `run_code` 调用的资源库工具照常按 Agent 的权限模式询问。Antigravity 选了会询问的权限模式时，调用 MCP 工具前也会请求批准，没有这一步，它的协作者交不了结果。OpenCode 的请求里没有工具的名字，由它自己的规则放行，见 [OpenCode 调用 Janus 的工具](#opencode_own_tools)。

其他 `session/request_permission` 和 `elicitation/create` 的处理（`user_request`）：

1. 记录 `approval.requested` 或 `input.requested` 事件，带上 Agent 给出的选项或 JSON Schema。审批另记要批准的工具调用的 `toolCallId` 和请求的 `_meta`：Agent 在 `_meta.jetbrains.air.permission`（`{version, title, description?, defaultToNo?}`，JetBrains AIR 的约定，claude-agent-acp 会带）里给的标题和说明是卡片的标题和说明，`defaultToNo` 为真时卡片建议的一项是「拒绝」。选项按 Agent 给的顺序全部显示，不合并，按钮上的字按选项的 `kind` 写（允许一次、始终允许、拒绝、始终拒绝），回复的是 Agent 自己的 `optionId`，它的含义由 Agent 决定。
2. 等待用户在应用中处理（`approve` 或 `input` 操作）。
3. 按方法回复 Agent：

| 方法 | 用户选择 | 回复 |
| --- | --- | --- |
| `session/request_permission` | 选择某个选项 | `{"outcome": {"outcome": "selected", "optionId": "<id>"}}` |
| `session/request_permission` | 只说批准或拒绝，没有选项 id | 同上，`optionId` 取 Agent 选项中 `kind` 为 `allow_once`（没有时 `allow*`，再没有时第一个）或 `reject*` 的那个；拒绝而 Agent 没给 `reject*` 选项时回复 `{"outcome": {"outcome": "cancelled"}}`，不会退成某个允许的选项 |
| `session/request_permission` | 这一轮被打断（打断、以当前结果结束、新目标），或请求在一轮之外到达 | `{"outcome": {"outcome": "cancelled"}}`；`elicitation/create` 同样情况回复 `{"action": "cancel"}` |
| `elicitation/create` | 提交、拒绝、取消 | `{"action": "accept", "content": {...}}`、`{"action": "decline"}`、`{"action": "cancel"}` |

尝试或会话结束时，未处理的请求被撤回（`decision.withdrawn`），应用里的卡片随之消失。
