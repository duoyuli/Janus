# Agent、数字员工、项目与团队

本文说明几类设置对象之间的关系和规则：Agent、数字员工、项目和团队预设，以及权限模式怎样进入一次会话。数字员工选择的 Skill 和 MCP 来自[资源库](20261116-resource_library.md)。运行环境的隔离方式见[安全边界](../operations/20261031-security.md#agent_isolation)，设置接口见 [HTTP API](../interfaces/20261031-http_api.md#setup)。

关系：项目是在哪做，`Who` 是谁来做：一个人（数字员工或 Agent 本身），或者几个人（团队预设或临时队伍）。数字员工绑定一个 Agent。开始时把项目和这些人的设置合并成快照，之后修改设置不影响已经开始的事。为什么这样分见 [ADR：先有项目，再选一个人或几个人来做](../decisions/20261222-projects.md)。

## 导航

- [Agent 类型](#providers)：加一种 Agent 或改它的登录方式时阅读。
- [能担任负责人的 Agent](#lead_capable)：判断哪些 Agent 能带队，或接入新 Agent 时阅读。
- [配置检查](#agent_check)：排查 Agent 检查不通过时阅读。
- [登录账号](#account_login)：修改在应用里登录账号的流程，或给一种 Agent 加上账号登录时阅读。
- [会话控制项与权限模式](#permission_modes)：修改模型、权限模式等会话选项时阅读。
- [各模型的推理强度](#effort_by_model)：修改推理强度的读取或选择时阅读。
- [数字员工](#employees)：修改数字员工的字段和默认数字员工时阅读。
- [中英文名字](#employee_names)：显示、保存数字员工的名字，或按名字找人时阅读。
- [分组](#employee_groups)：修改数字员工的分组或整组操作时阅读。
- [数字员工文件](#employee_files)：修改导出或默认数字员工的文件格式时阅读。招聘顾问在对话里交出数字员工见[对话里提议的数字员工](20261120-chats.md#proposed_employees)。
- [头像](#avatars)：修改数字员工的头像、默认头像或头像的显示时阅读。
- [颜色](#employee_hue)：修改放不下头像的地方怎样认出一个人，或让几个人不撞色时阅读。
- [历史版本](#employee_history)：修改数字员工的保存入口、历史版本的记录、对比或恢复时阅读。
- [归档](#archived_employees)：修改归档和恢复，或新增一处选人、开始的入口时阅读。
- [用量](#employee_usage)、[职责相近的人](#similar_duty)：修改闲着的判断或新建时的提醒时阅读。
- [整理名单](#tidy)：修改招聘顾问的合并、归档建议或接受后的处理时阅读。
- [项目](#projects)：修改项目的字段和保存，或共享资料时阅读。
- [删除项目](#project_delete)：修改删除项目的范围、确认框、中断后接着删，或新增一种按项目存的东西时阅读。
- [谁来做](#teams)：修改团队、团队预设、临时队伍或负责人的规则时阅读。
- [数字员工的执行统计](#employee_stats)：修改数字员工的执行统计时阅读。
- [成员快照](#member_snapshot)：修改 Run 创建时固定的成员信息时阅读。

<a id="providers"></a>
## Agent 类型

`agents::kinds()` 定义了可创建的 Agent 类型（类型化的目录在 `agents/catalog.rs`，`AgentKind` 的每个取值一项）。Agent 的记录存它的类型 `kind`，创建后不能改：

| 类型 | 运行组件 | 认证方式 | 配置目录变量 |
| --- | --- | --- | --- |
| `codex` | `codex` | 复制本机配置、ChatGPT 登录、自定义 API（OpenAI 或兼容 Responses API 的网关） | `CODEX_HOME` |
| `claude` | `claude` | 复制本机配置、Claude 账号登录、Claude 订阅 OAuth Token、自定义 API（Anthropic API 或兼容的网关，用环境变量设置） | `CLAUDE_CONFIG_DIR` |
| `pi` | `pi` | 复制本机配置（`~/.pi/agent`）、自定义 API（接口格式、Base URL、API Key 和可选的默认模型，模型列表由 Pi 启动时从地址拉取） | `PI_CODING_AGENT_DIR` |
| `opencode` | `opencode` | 复制本机配置（`~/.config/opencode`）、自定义 API（用环境变量设置厂商的 Key，例如 `DEEPSEEK_API_KEY`） | `OPENCODE_CONFIG_DIR` |
| `antigravity` | `antigravity` | 共用这台 Mac 上 `agy` 登录的 Google 账号（并复制 `~/.gemini` 里的默认模型）、Google 账号登录（登录的也是这一份）、Gemini API Key | 启动参数 `--gemini-dir`（`agy` 没有对应的环境变量） |
| `grok` | `grok` | 复制本机配置（`~/.grok` 的模型设置，包括自定义模型的地址和 Key，以及 `grok login` 的登录）、Grok 账号登录、xAI API Key | `GROK_HOME` |

只有这六种：不能用启动命令接入其他 ACP Agent，见 [ADR：去掉「自定义命令」](../decisions/20261120-codex_and_claude_code_only.md)。OpenCode 和 Antigravity 的取舍见 [ADR：加入 OpenCode 和 Antigravity](../decisions/20261211-opencode_and_antigravity.md)，Grok 的见 [ADR：重新加入 Grok](../decisions/20261211-grok.md)。OpenCode 和 Antigravity 不能担任负责人，Agent 编辑器顶部写着这一点；Antigravity 的 Google 登录共用的是钥匙串里的凭据，Janus 不读也不复制它。Pi 不能担任负责人，也没有权限模式（命令和改文件都不经确认），Agent 编辑器顶部写着这两点（类型的 `note`）；它怎样拿到看板、Skill 和系统层见 [Pi 的启动](../interfaces/20261031-acp_integration.md#pi_launch)，取舍见 [ADR：加入 Pi](../decisions/20261202-pi_runtime.md)。

规则：

- Agent ID 由名字生成（小写字母和 `-`），可以手动指定，不能重复。已有 Agent 不能修改类型。Agent、数字员工、项目和团队预设的 id 都只能用小写字母、数字和 `-`，以字母或数字开头，最长 40 个字符（`check_id`）：它们是 Janus home 中目录和文件的名字，保存和删除时都会校验。
- 每种 Agent 通过自己的运行组件（ACP 适配器）启动。运行组件在第一次检查用到它的 Agent 时自动安装，见[运行组件管理](../architecture/20261031-runtimes.md#on_demand)。
- 有正在运行的任务使用某个 Agent 时，不能删除它。
- 「复制本机配置」只复制与模型接入有关的配置项和凭据，见[安全边界](../operations/20261031-security.md#local_config_import)。
- Pi 的运行组件版本由 Janus 锁定，Agent 上不能另指 Pi 的命令路径（`Profile::command_var` 为空），见[锁定版本的运行组件](../architecture/20261031-runtimes.md#fixed_versions)。OpenCode、Antigravity 和 Grok 的运行组件就是它们自己的程序，同样不能另指命令路径。
- 通过 Anthropic API 或兼容网关接入 Claude Code 时，选择「自定义 API」（`apikey`），在环境变量中整段粘贴服务地址、凭据和模型设置；「填入模板」把 catalog 中这种认证方式的模板（`template`）里还没有填写的变量加到末尾，已填写的不变。网关可使用 `ANTHROPIC_AUTH_TOKEN`，Anthropic API 可使用 `ANTHROPIC_API_KEY`。旧 Agent 中单独填写的 API Key 在数据版本 13 升级为该 Agent 的 `ANTHROPIC_API_KEY`。环境变量框里的灰色示例是这种认证方式的 `placeholder`；编辑器里每种 Agent 的环境变量各存各的，切换类型不带过去。
- Pi 的「自定义 API」（`apikey`）和 Codex 一样填 Base URL 和 API Key，另选接口格式（OpenAI Chat Completions、Anthropic Messages、OpenAI Responses，`ModelApi`），默认模型可以不填。Pi 启动时从这个地址拉取模型列表，见 [Pi 的自定义 API](../interfaces/20261031-acp_integration.md#pi_gateway)。厂商的 Key 变量（如 `DEEPSEEK_API_KEY`）仍可写在高级设置的环境变量里，但不能再写 `ANTHROPIC_API_KEY`：它和自定义 API 的 Key 共用凭据文件里的同一个位置，保存时拒绝。取舍见 [ADR：Pi 的自定义 API](../decisions/20261204-pi_custom_api.md)。

<a id="lead_capable"></a>
### 能担任负责人的 Agent

负责人用 Agent 自己的 `/goal` 推进目标，Janus 要能跟上它，所以能担任负责人的 Agent（`Profile::can_lead`，看类型的 `goal` 有没有填）要做到两点：通过 ACP 报告 `/goal` 的状态；工具调用里写明 MCP 的服务器和工具，Janus 才认得出它在调用看板。现在是 Codex、Claude Code 和 Grok，其余三种不能：

- Pi 没有 `/goal`。
- Antigravity 的 `/goal` 只在回复正文里写完成标记，不报告状态。
- OpenCode 用自己的脚本调用 MCP 工具，报给 Janus 的只有运行脚本这一步，见 [ADR：OpenCode 不当负责人](../decisions/20261223-opencode_does_not_lead.md)。

以后接入的 Agent 同样按这两点判断。

- 数字员工编辑器读 `POST /api/employees/draft` 的 `canLead` 和 `leadNote`：Agent 不能担任负责人时「可以担任负责人」关掉，下面写明原因；已经开启的仍可以关掉。
- 保存数字员工（`save_employee`）、保存团队预设或项目、创建任务（`checked_team`、`members_for`）时都检查（`cannot_lead`），换了 Agent 后还开着「可以担任负责人」的数字员工在这些地方被拒绝，提示写明它的 Agent 是哪一种、能担任负责人的是哪几种。
- 这样的数字员工照常做协作者，也可以[对话](20261120-chats.md)和[值班](20261121-loops.md)：都不要求「可以担任负责人」。

<a id="agent_env"></a>
### 环境变量

每行可写 `KEY=value` 或 `export KEY=value`。空行和以 `#` 开头的行会跳过，值两端配对的引号会去掉。Janus 按文本读取这些赋值。保存时，普通服务地址、模型和常用运行参数存进设置，令牌等私有值存进 Agent 的凭据文件，设置里只记名字。编辑时应用从本机服务读回全部值（`GET /api/agents/{id}/env`），输入框显示完整的 `KEY=value`，令牌也在，改哪行就改哪行，删除整行可移除；读不到值时只显示名字，名字单独一行表示沿用已保存的值。取舍见 [ADR：Claude Code 的自定义 API 用环境变量设置](../decisions/20261120-claude_env_auth.md) 和 [ADR：Agent 的环境变量在编辑器里全部显示](../decisions/20261121-agent_env_visible.md)。

Agent 进程不继承 Janus 自己的环境（见[安全边界](../operations/20261031-security.md)），它看到的变量按以下顺序叠加，同名时后面的覆盖前面的：

1. 沙箱变量：`HOME` 和 XDG 目录指向 `~/.janus/data/agents/<id>/home`，`TMPDIR` 指向 `~/.janus/tmp/agents/<id>`。
2. 这种 Agent 的默认值：Claude Code 的 `API_TIMEOUT_MS=120000`，原因见[模型请求的超时](../interfaces/20261031-acp_integration.md#request_timeout)。
3. 用户在 Agent 上填写的环境变量，以及「复制本机配置」带来的变量。值为空（`KEY=`）表示去掉这个变量，第 2 步的默认值也可以这样改写或去掉。沙箱变量和每一种 Agent 的隔离目录变量（`CODEX_HOME`、`CLAUDE_CONFIG_DIR`、`PI_CODING_AGENT_DIR`、`OPENCODE_CONFIG_DIR`、`GROK_HOME`，取自 `Profile::config_dir`）以及 `CLAUDE_SECURESTORAGE_CONFIG_DIR` 不能在这里改写，填了也不带进任何 Agent 的进程。
4. 隔离目录变量（这种 Agent 自己的，如 `CLAUDE_CONFIG_DIR`、`CODEX_HOME`、`PI_CODING_AGENT_DIR`、`OPENCODE_CONFIG_DIR`、`GROK_HOME`；Antigravity 改为在启动参数后加 `--gemini-dir <隔离目录>`）、命令路径（Agent 的 `commandPath`）、所选登录方式的凭据（如 Claude 订阅的 `CLAUDE_CODE_OAUTH_TOKEN`、Antigravity 的 `GEMINI_API_KEY`、Grok 的 `XAI_API_KEY`）和关掉 Agent 自动更新的变量（OpenCode 的 `OPENCODE_DISABLE_AUTOUPDATE=1`、Antigravity 的 `AGY_CLI_DISABLE_AUTO_UPDATE=1`、Grok 的 `GROK_DISABLE_AUTOUPDATER=1`，版本由 Janus 管理）。Grok 另有 `GROK_FOLDER_TRUST=0`，见 [Grok 的启动方式](../operations/20261213-security_sources.md#grok)。Claude 的「自定义 API」使用第 3 步填写的变量。Claude Code 还有两项默认值 `CLAUDE_CODE_DISABLE_BACKGROUND_TASKS=1` 和 `CLAUDE_CODE_DISABLE_AUTO_MEMORY=1`，原因见 [Claude Code 会话的环境默认值](../interfaces/20261031-acp_integration.md#background_tasks)。

<a id="agent_check"></a>
## 配置检查

`run_check` 按顺序执行以下步骤，结果在应用中逐步显示：

1. **运行组件**：Agent 需要的运行组件没有安装时当场安装：Codex 和 Claude Code 的装最新版本，Pi 装 Janus 锁定的版本（见[锁定版本的运行组件](../architecture/20261031-runtimes.md#fixed_versions)）。
2. **启动命令**：找到 CLI 和运行组件的入口。
3. **凭据**：检查所选认证方式需要的凭据是否齐全。Claude 的「自定义 API」由 Claude Code 在后续的试运行中验证，网关可以使用自己的变量名。Pi 的「自定义 API」要有 Base URL 和 API Key；地址能不能拉到模型，看下一步打开会话报的模型数。
4. **启动 Agent**：启动子进程并完成 ACP `initialize`，60 秒超时。
5. **打开会话**：`session/new`，读取 Agent 声明的模型、推理强度和会话控制项，保存到 Agent 的 `options`。
6. **试运行**：发送一句测试消息，确认有回复。之后在同一个会话里逐个切换模型，记下每个模型的推理强度（见[各模型的推理强度](#effort_by_model)）。

第 5 步读到的控制项是数字员工编辑器的选项来源。Agent 升级后控制项变化时，重新检查即可刷新。

一个 Agent 同一时间只记录一次检查的结果。检查开始时把 `status` 写成 `checking`，`checkStartedAt` 写成开始时间；服务在内存中记着每个 Agent 正在跑的检查（`App.checks`）。检查进行中再次发起，返回正在跑的这一次；记录还是 `checking` 但这次检查已经不在跑（检查中途 panic），就开始新的一次。每一步和最终结果只在记录的 `checkStartedAt` 仍是自己的开始时间时写入：保存 Agent 会写入不带开始时间的新记录，新检查会写入自己的开始时间，被取代的旧检查跑完后什么也不写，不会用旧配置的结果覆盖新的。应用收到这个 Agent 的 `agents` 通知、读到检查从 `checking` 变为 `unchecked`（被保存取代或服务重启）时，提示检查没有完成，而不是「检查未通过」。

`GET /api/setup` 的 `agents` 为每个 Agent 额外返回 `phase`，应用只按这一个值显示状态，不再自己组合 `status`、`login.state` 和 `loggedIn`。取值依次为 `logging_in`（正在[登录账号](#account_login)）、`logged_out`（需要账号登录但还没有登录）、`checking`、`ok`、`error`、`unchecked`。`GET /api/setup` 的 Agent 另有 `pill`：`phase` 按 `lang` 写的文字和色调（`{text, tone}`，`AgentPhase::pill`），Agent 卡片照着画。

Agent 另有两个和额度有关的字段：`standIn` 是额度用完时直接换成哪个 Agent（空为先问用户；要是另一个现有的 Agent，它被删掉时改回空），`outOfQuotaAt` 是上次发现额度用完的时刻，没有用完时为 `null`。`outOfQuotaAt` 由服务记，保存 Agent 时保持不变；有它时，通过了检查的 Agent 的 `pill` 是「额度用完了」。规则见[额度用完](20261031-run_lifecycle.md#quota)。

<a id="account_login"></a>
## 登录账号

有的认证方式是登录厂商的账号（`Profile::account_login`）：Codex 的 ChatGPT、Claude 账号和 Grok 账号（[ADR](../decisions/20261223-claude_and_grok_sign_in.md)），以及 Antigravity 的 Google 账号（[ADR](../decisions/20261223-antigravity_sign_in.md)）。登录由运行组件自带的官方程序做：它自己打开浏览器，在本机等浏览器回来，把凭据存在只属于这个 Agent 的地方，所以同一种的两个 Agent 可以登录不同的账号；Antigravity 例外，见下面的「整台 Mac 共用的账号」。Janus 只启动它、停下它、记下怎样结束（`backend/crates/janus-session/src/login.rs`），流程对每一种都一样：

- **开始**：`POST /api/agents/{id}/login` 或 `janus agent login`。运行组件还没装的先装。一个 Agent 同一时间只有一次登录，进行中再点什么也不发生。
- **等待**：最多 10 分钟（`LOGIN_WAIT`），记录的 `login.state` 是 `running`。应用写明在浏览器里完成；能给出登录页地址的（Codex、Grok 和 Antigravity），另有一个链接，供浏览器没有打开时用；Claude 的登录页要把授权码粘贴回程序，不给链接，取消后再试。
- **结束**：`done`（成功）、`failed`（失败，`login.error` 是 Janus 写的原因）、`timeout`（超时）、`cancelled`（用户取消，`POST /api/agents/{id}/login/cancel`）。没有成功的写明怎样结束，可以再登录一次；原来登录着的照旧能用，这句话写在它的状态下面（`loginNote`）。取消、超时和删除 Agent 时，登录程序连同它启动的进程一起结束；停下时登录程序已经成功结束的，仍算成功。
- **之后**：登录结束时检查改回 `unchecked`，本机有账号的凭据时服务接着开始一次[配置检查](#agent_check)，不论登录从哪里发起、发起的客户端还在不在。取消不改动检查的结果。
- **中途保存或重启**：登录中保存 Agent，认证方式没变时登录继续，换了认证方式就停下；保存被拒绝时什么都不变，登录继续。服务退出时登录程序跟着结束，不管是正常退出还是被强行结束；下次启动时记录改为 `failed`（`reset_stale_checks`）。
- **整台 Mac 共用的账号**（`Account::Shared`）：Antigravity 的 Google 登录在钥匙串里只有一份。登录会改变所有 Antigravity Agent 的账号（用 API Key 的除外），所以先写明这一点，用户确认了才开始（请求里的 `confirmed`），没有确认时服务端拒绝；同一时间只有一个 Antigravity Agent 在登录。成功后 Janus 记下登录过（`Layout::shared_sign_in`），共用这个账号的 Agent 都重新检查，进行中的检查和各自上次登录的提示作废。用户自己登录过的（`~/.gemini` 里有标记）不用再登录。
- **不再用这个账号**：Claude 和 Grok 换成别的认证方式或删除时，这次登录留下的凭据一起去掉（`AccountLogin::keeps`），否则会抢在新的认证方式前面。Codex 的 `auth.json` 留着，换回 ChatGPT 时接着用；Antigravity 的登录属于整台 Mac，不动。
- **不再用复制来的设置**：从「复制本机配置」换成别的认证方式时，复制来的接入点、Key 和模型设置从这个 Agent 的配置目录里去掉（`Profile::copied`，每种 Agent 都一样），否则请求仍发到原来的地址；同一个设置文件里的其他内容留着（OpenCode 带注释的配置改写成普通 JSON），已经读不出来的设置文件整个删掉，并记进服务日志。复制来的登录按上一条处理：换成同一种账号的登录时照旧能用，要换账号就重新登录；换成 Key 或 token 时，Claude 和 Grok 的去掉，Codex 的 `auth.json` 留着。Antigravity 换成账号登录用的还是同一个 Google 账号，复制来的默认模型不动。没有换认证方式时什么都不去掉，换回「复制本机配置」会重新复制。保存失败时全部还原，两个方向都一样：换成「复制本机配置」没成功的，原来的登录也还在。

登录程序打印的内容怎样处理、凭据存在哪里，见[安全边界](../operations/20261031-security.md#account_login)。

<a id="permission_modes"></a>
## 会话控制项与权限模式

Janus 不定义自己的权限模型，而是使用每个 Agent 在 ACP 会话中声明的控制项（`session_options`）：

- `category` 为 `model` 的控制项是模型，`thought_level` 是推理强度。
- 其余 `select` 和 `boolean` 类型的控制项都是会话控制项（`controls`）。
- 用 ACP session modes 报告模式的 Agent，模式转换成 id 为 `mode` 的控制项。
- Agent 不在 ACP 里声明、但打开会话时能指定的权限模式（`Profile::opening_modes`），由 Janus 加进来：Grok 自己不列模式，加成 id 为 `mode`、`via` 为 `opening` 的控制项；Antigravity 自己列了几种（`Profile::lists_modes`），「不请求批准」的一种加在它们旁边（`offer_opening_modes`）。以这种模式打开的会话，它的 `mode` 控制项 `via` 为 `opening`，打开以后不能切换（`add_opening_mode`）。

一个控制项满足以下任一条件时，被视为权限模式（`permission: true`），在数字员工编辑器的「权限」区域显示：

- `category` 是 `mode` 或 `_permission`。
- id（`-` 视为 `_`）是 `mode`、`permission_mode`、`plan_mode`、`approval_policy` 或 `sandbox`。

各 Agent 声明的典型权限模式：Codex 的沙箱预设（Read-only / Agent / Full access 等）、Claude Code 的权限模式（Manual / Accept edits / Auto / Bypass 等）、Antigravity 的 Default / Accept edits / Auto（`agy` 只对一部分账号提供 Auto），加上 Janus 补的 Skip permissions（不请求批准）。Grok 是 Ask（运行工具前先请求批准，它认为安全的命令除外）/ Auto-review（自己审查，拿不准的才请求批准）/ Always-approve（不询问），名字用 Grok 自己的，说明由服务端写。OpenCode 只有 `build` 和 `plan` 两种模式，`plan` 被去掉（见[不使用 Plan 模式](#no_plan_mode)）后只剩 `build`，它默认允许全部工具。Pi 没有权限模式：它的运行组件把思考强度同时报成 `thought_level` 选项和 session modes，模式的取值和某个选项的取值完全相同时不再转换成 `mode` 控制项，所以 Pi 的「权限」区域是空的。具体选项以 Agent 实际声明为准。

数字员工没有选择权限模式时，Codex 默认用 Full access（`agent-full-access`），Claude Code 默认用 Bypass permissions（`bypassPermissions`），OpenCode 用 `build`，Antigravity 用 Skip permissions（`skip-permissions`），Grok 用 Always-approve（`always-approve`），由 `Profile::default_mode` 指定；Agent 不提供这个选项时，沿用 Agent 自己的当前模式（`control_default`）。默认值不写进数字员工：创建 Run 时 `member_session` 把它补进成员的 `session`，设置接口返回的 Agent 给每个控制项带上 `default`，数字员工编辑器按它选中并标注「默认」，选回默认值时去掉数字员工中的这一项。设计取舍见 [ADR：Codex 和 Claude Code 默认不受限运行](../decisions/20261118-unrestricted_default_mode.md)和 [ADR：Antigravity 默认不请求批准](../decisions/20261223-antigravity_skips_permissions.md)。

模式还要在 Agent 启动时给一次（`Profile::mode_settings`，`member_spec` 合并进运行组件进程的 `CODEX_CONFIG`）：Codex 的运行组件只把会话模式带进它自己发出的每一轮提示，`/goal` 和 Codex 接着推进目标的各轮用的是线程自己的审批和沙箱设置，这些设置在线程创建时取自配置，没有时是「需要时询问」加「只能写工作目录」的沙箱。所以负责人显示 Full access，`/goal` 里却会弹审批、访问钥匙串和工作目录外的文件失败。Janus 按成员的模式把线程的设置一起给上：Read-only 是 `on-request` 加 `read-only`，Workspace access 是 `on-request` 加 `workspace-write`，Auto review 再加 `approvals_reviewer = auto_review`，Full access 是 `never` 加 `danger-full-access`；Janus 不认识的模式（例如 Codex 的权限配置文件）不给，由 Agent 自己的配置决定。会话中途切换模式时，之后的普通提示照新模式，已经在跑的目标仍按启动时的设置，要整个目标换模式就在下一个会话生效。Claude Code 的运行组件把模式设在整个会话上（`setPermissionMode`），`/goal` 也照它执行，不需要这一步。

Antigravity 的 Skip permissions 是启动参数（见[权限参数](../interfaces/20261031-acp_integration.md#antigravity_permissions)），带了它，会话里选什么模式都不再询问。所以：

- 只有成员快照里明写 `skip-permissions` 时才带；选了 Default、Accept edits 或 Auto 的不带，快照里没有模式的也不带。恢复会话和值班再次开工按同一份快照决定，会询问的不会变成不询问。
- 跳过批准的会话不提供权限切换，服务端也拒绝；会询问的会话只能在 `agy` 自己的模式之间切换，中途的切换只管到这个进程结束，恢复时回到快照里的模式。改数字员工的权限从新开的会话起生效，值班从下次开工起生效。
- 选过的模式 `agy` 现在不提供时，用 `agy` 当前的模式，不落回默认；保存数字员工的其他设置时留着这个选择（`member_session`、`saved_session`）。

Grok 的权限只在打开会话时给（`_meta`，见[ACP 集成](../interfaces/20261031-acp_integration.md#session_meta)）：改了数字员工的权限，从新开的会话起生效，已经打开的不变，编辑器在权限下面写明；会话里不提供切换，开始页在对话开始前可以选。Grok 还会读隔离 HOME 里 `~/.claude/settings.json` 的 `permissions.defaultMode`。`~/.claude` 默认不带给 Agent，这时 Ask 确实会问；用户把它移出「不带给 Agent 的路径」、而 `defaultMode` 是 `auto` 时，Ask 的会话实际按 Auto-review 运行，同一条命令不再问；是 `bypassPermissions` 时照样问（2026-12-23 用 Grok 1.0.116 在 Janus 启动的环境里试过）。

<a id="effort_by_model"></a>
### 各模型的推理强度

推理强度可以随模型不同：OpenCode 有的模型没有推理强度，有的只有其中几档。打开会话读到的 `effort` 只是默认模型的，所以检查在试运行之后把同一个会话逐个切换到每个模型（`session/set_config_option`），把切换后报出的推理强度存进 `options.effortByModel`，键是模型，值为 null 表示这个模型没有推理强度。切换失败或没有返回控制项的模型不记，按默认模型的算（`effort_on`）。在检查会读它之前通过检查的 Agent，数据版本 109 给它记一个空的 `effortByModel`，状态改为 `outdated`：照常算通过，启动时在后台重新检查一次（`check_outdated_agents`），否则开始页只有默认模型的推理强度。以后检查多读了什么，也这样把旧的 Agent 标成 `outdated`，不按选项里缺不缺某个键来认。

设置接口返回的 Agent 带 `options.effortFor`：每个模型的推理强度，默认模型在 `""` 下（`efforts_for`）。数字员工编辑器按选中的模型取，换模型时，新模型没有原来选的那一档就清空。开始页（`chat_options`）和对话的选择（`with_picks`）先定模型，再按这个模型的推理强度核对。`janus status` 的 Agent 另给 `effortsByModel`。会话打开时先切模型，再按切换后的选项设推理强度（`configure_session`），模型没有这一档时沿用它的当前值。

<a id="no_plan_mode"></a>
### 不使用 Plan 模式

Janus 不让任何 Agent 进入 Plan 模式。Plan 模式只出方案、不执行，而 Janus 的任务要真正完成；Codex 负责人在 Plan 模式下还会跳过 `/goal` 的自动推进（日志为 `skipping goal continuation ... reason=PlanMode`），Run 会一直停在「目标进行中」。

- `session_options` 把 id 含 `plan` 的控制项（`is_plan_toggle`，例如 Codex 的 `plan-mode` 是 on / off 下拉，也可能是布尔开关）从 `controls` 中移到 `planToggles`，并从所有下拉控制项中去掉值为 `plan` 的选项（`is_plan_value`，例如 Claude Code 的 Plan 权限模式和旧版 Agent 的 `plan` session mode）。Agent 检查保存的就是过滤后的选项，数字员工编辑器因此看不到它们，应用不再另行过滤。去掉 Plan 后只剩一个选项的下拉控制项（例如 Codex 的 Collaboration mode 只剩 Default）没有可选的，数字员工编辑器（`employee_draft`）和会话卡片都不显示它，但它仍留在 `controls` 中，会话以 Plan 开始时照样改成剩下的那个选项。
- `employee_session` 丢弃数字员工中与 Plan 有关的值：保存数字员工时清掉，启动会话时也不使用。
- 打开会话时，`configure_session` 把仍处于开启状态的 Plan 控制项设为关闭值（`plan_off_value`：布尔为 `false`，下拉为 `off` 一类的选项）；下拉控制项的当前值是 `plan` 且数字员工没有指定时，改为第一个其他选项。以 Skip permissions 打开的 Antigravity 会话也一样：`agy` 自己处在 `plan` 时先改掉，否则界面上看不出来，也切换不了。关闭失败时会话以错误结束，不会带着 Plan 模式运行。

Janus 不从权限模式推导成员「会修改文件 / 只读」：应用只显示 Agent 自己的权限模式名，负责人收到的协作者名单不含权限模式；实际能做什么由 Agent 按自己的模式执行，Janus 不做额外校验。设计取舍见 [ADR：权限交给 Agent 原生模式](../decisions/20261031-agent_native_permissions.md)。

<a id="employees"></a>
## 数字员工

| 字段 | 说明 |
| --- | --- |
| `name`、`duty` | 名字和职责。负责人只凭这两项认识协作者，按职责派子任务，见[负责人知道什么](20261031-goal_mode.md#lead_brief) |
| `group` | 分组名，空表示不分组；只给应用管理用，不进任何会话，见[分组](#employee_groups) |
| `agent` | 绑定的 Agent ID |
| `model`、`effort` | 模型和推理强度；留空表示使用 Agent 默认值 |
| `session` | 选定的会话控制项值，`{控制项 id: 值}`；没有选择的控制项用它的默认值，见[会话控制项与权限模式](#permission_modes) |
| `prompt` | 数字员工的指令，作为用户的长期要求注入：Claude Code 和 Pi 是系统提示，Codex 是开发者指令，见 [ACP 集成](../interfaces/20261031-acp_integration.md#standing_instructions) |
| `lead` | 是否可以担任负责人 |
| `proposeEmployees` | 是否可以在对话里提议数字员工：打开时，和它的[对话](20261120-chats.md#proposed_employees)有 `list_employees`、`propose_employees` 和 `propose_tidy` 工具，能提议新的人、提议修改已有的人，也能建议[整理名单](#tidy)。只由用户在编辑器里打开，对话提议的人不带它；默认数字员工里只有招聘顾问打开（数据版本 27） |
| `seed` | 只有默认数字员工有：来自哪个默认数字员工（`id`），以及用户最后拿到的默认职责和指令的哈希（`duty`、`prompt`，SHA-256 前 16 位）。由 Janus 维护，保存数字员工时沿用已存的值，编辑器传来的不生效 |
| `avatar` | 头像图片的哈希，由 Janus 维护，见[头像](#avatars)。人的颜色从头像推出来，不是字段，见[颜色](#employee_hue) |
| `archivedAt` | 归档的时间，没归档时没有这一项。只由归档和恢复改，编辑器保存时沿用已存的值，见[归档](#archived_employees) |

规则：

- 保存时，`session` 中只保留与 Agent 声明的控制项匹配的值（`employee_session`）。Agent 还没检查过、没有控制项时，先保留字符串和布尔值。
- 团队预设、项目或值班直接用着的 Agent（不经数字员工）不能删除，提示里写明是哪个，和数字员工一样（`Library::used_by`）。删除 Agent 时，绑定它的数字员工变成未绑定：`agent`、`model`、`effort` 清空，`session` 变为 `{}`，和不选 Agent 保存的数字员工相同。
- 数字员工不选资源：资源库里的每项资源都给所有数字员工，见 [Run 和会话怎样拿到资源](20261116-resource_library.md#delivery)。
- 团队预设里有、项目默认交给它或由它整理记忆、值班的人是它或发现之后交给它的数字员工不能删除，也不能归档，提示里写明是哪个预设、项目或值班（`Library::used_by`）。正在克隆的项目也算；接受合并建议时，克隆里记着的人一起换掉，克隆完建成的项目用的是新的人。
- 首次启动时写入 7 个默认数字员工，分在两个组：「产品研发」是一位负责人和 4 个专职数字员工，「对话」是「老友」和「招聘顾问」，见[默认数字员工](#product_launch_employees)。它们都还没有绑定 Agent，职责和数字员工的指令已经填写。
- 默认数字员工由 `sync_seeds` 维护：首次启动时写入（写入后记 `meta.seeded`），之后每次启动把用户没改过的职责和指令换成这个版本的默认文本，改过的保留并提示有新版，删除的不会恢复。规则见[默认数字员工](#product_launch_employees)。

<a id="product_launch_employees"></a>
### 默认数字员工：产品研发和对话两个组

「产品研发」组是能一起干活的一队人：一位负责人和 4 个专职数字员工，分别以中国企业家的名字命名，id 是中文名的拼音，另有英文名，见[中英文名字](#employee_names)。「对话」组的两位用于[对话](20261120-chats.md)。

通用数字员工（`generalist`，「通用」组）不在默认数字员工中。

「招聘顾问」（`recruiter`）也用于对话：陪用户把要做的事聊清楚，为他的行业设计一组数字员工，或者调整已有的人，用 `propose_employees` 交给用户，用户在对话里看过、勾选后保存，见[对话里提议的数字员工](20261120-chats.md#proposed_employees)。它是唯一打开了 `proposeEmployees` 的默认数字员工（默认数字员工文件写 `proposeEmployees: true`，这个键只有默认数字员工读）。它的指令写明 Janus 团队怎样运作（负责人只凭名字和职责派活、指令写做事方法而不写协作机制，并列出负责人说明和协作者约定已经写了的内容）、怎样调整已有的人和怎样交出。负责人说明或协作者约定改了内容，这份清单跟着改。入口在「设置 › 数字员工和团队」标题栏的「找招聘顾问」、新建数字员工表单的顶部，以及选人的名单最上面（见[开始页](../architecture/20261206-macos_screens.md#screens_start)），都直接开始和它的对话。

「老友」（`friend`）用于[对话](20261120-chats.md)：像老朋友一样陪用户把一件事聊透，好奇、会追问、敢说真话，不急着给建议。它不是 Agent Team 的成员设计，没有负责人能力。

专职数字员工仍然保留，需要时加进团队：它们按「一位负责人推进产品从需求到上线」设计。负责人只负责拆解、顺序、分工、跟进和汇总，不定义产品范围和成功标准：产品范围、优先级、成功标准和产品验收归写 PRD 的协作者，市场侧成功指标归做市场的协作者，技术方案归写代码的协作者，质量结论归做质量的协作者。每个默认数字员工一个文件 `backend/crates/janus-assets/employees/<id>.md`，编译时打进 Janus（`EMPLOYEE_FILES`），格式就是[数字员工文件](#employee_files)，只是 `duty` 和 `nameEn`（英文名，只有默认数字员工读这个键）必须写。id 就是文件名，改名要加一条迁移，见数据版本 17、32 和 143；`group` 是首次启动时它所在的组，之后不随版本更新。改职责或指令不需要迁移，按下面的规则随版本更新；新增一名要把文件加进 `EMPLOYEE_FILES`，再加一条迁移（照数据版本 15，用 `add_seed`），老用户升级时才会有它。

默认职责和指令随版本更新（`sync_seeds`，设计见 [ADR：数据随版本自动升级](../decisions/20261118-data_migrations.md)）：

- 每个默认数字员工的 `seed` 记录它来自哪个默认数字员工，以及用户最后拿到的职责和指令的哈希。
- 启动时逐项比较：当前文本的哈希与记录相同，说明用户没改过，换成这个版本的默认文本并更新记录；与记录不同，说明用户改过，保留用户的文本。
- 改过的项有更新的默认文本时，设置接口返回的数字员工带 `seedUpdates`（`{字段: 新文本}`），编辑器在职责或指令下方提示，用户可以「采用新版」或「保留我的」（`POST /api/employees/{id}/seed`）。两种选择都更新记录，直到下一个版本带来新的默认文本前不再提示。
- 数据版本 2 之前的默认数字员工没有 `seed`：迁移按 `SEED_HISTORY`（历次发布过的文本的哈希）判断，当前文本是发布过的某一版就算没改过，否则按改过处理。这些数据说不出用户是从哪一版默认文本改起的，所以改过的项会提示一次当前的默认文本，选「保留我的」后不再提示。

负责人只凭名称和职责认识协作者（见[负责人知道什么](20261031-goal_mode.md#lead_brief)），所以默认职责写成「什么样的子任务适合派给它」。

| id | 名字 | 英文名 | 职责 |
| --- | --- | --- | --- |
| `zhang-yiming` | 张一鸣 | Yiming | 负责人：拆目标、排顺序、派活、盯进度、合成交付；不替专业数字员工拍板 |
| `li-yanhong` | 李彦宏 | Robin | 用户研究、竞品分析、发布与增长；需要外部证据或对外内容时找它 |
| `ma-huateng` | 马化腾 | Pony | 理清需求和优先级，写带验收标准的 PRD，产品问题由它拍板 |
| `qiu-bojun` | 求伯君 | Bojun | 写方案、写代码、修 bug、补测试；改代码和配置的活儿交给它 |
| `lei-jun` | 雷军 | Junzi | 设计和跑测试、给别人的成果挑错；挑错时只看不改 |
| `friend` | 老友 | Old Friend | 陪你把一件事聊透：会追问、敢说真话，帮你看清自己真正想要什么 |
| `recruiter` | 招聘顾问 | Recruiter | 陪你把要做的事聊清楚，为你的行业设计一组数字员工或调整已有的，交给你确认后保存 |

默认分组：负责人和 4 个专职数字员工在「产品研发」，老友和招聘顾问在「对话」。

指令作为系统提示词注入。Janus 的固定约定只说明协作机制（负责人说明的派活、跟进、交付和谁来做决定，协作者约定的交结果、提问，挑错的约定，只在用户要求时 commit、push、部署），指令不重复，招聘顾问设计数字员工时也照这个分界写；怎样做事、怎样检查、怎样挑错都写在指令里，Janus 不替数字员工规定，换一个领域就是换一组数字员工，见 [ADR：Janus 只注入协作规则](../decisions/20261125-collaboration_only_injection.md)。共同约定：

- 按规模选择流程。小目标（修一个缺陷、加一个小功能、回答一个调研问题）由负责人直接派给职责最匹配的协作者，不另派核对的子任务，交付前 Janus 总会安排[挑错](20261031-run_lifecycle.md#critique)；新产品、跨模块的功能或范围不清的目标，按澄清、定义、执行、合成四个阶段推进。PRD 的篇幅也与目标规模相称。
- 负责人按协作者名单中的职责找人，不按名字；名单里没有某类职责的人时，交给职责最接近的协作者并写清要求。自己做还是派出、派出后只管理，写在负责人说明里，指令不重复。
- 澄清：产品经理对照目标、项目共享资料和已有证据，列出只有用户能回答、而且会明显改变范围、优先级或成功标准的问题（最多 5 个，带选项和建议），能推断的写成假设；负责人把问题交给用户，等回答时先做市场研究这类不依赖答案的工作。
- PRD 写成工作目录中的 Markdown 文件，功能（F-1）和验收标准（AC-1）都编号，验收标准写成可观察的行为；子任务、问题和产品验收都按编号对应。
- 执行中的提问都先到负责人（见[提问的流转](20261031-goal_mode.md#question_routing)）。产品问题 PRD 有答案的，负责人按 PRD 回复；没有答案的，由产品经理裁定并更新 PRD。市场、技术和质量问题分别由对应的数字员工决定。
- 实现完成后，负责人对照 PRD 把各部分合成完整的一份，看有没有缺的、前后是否一致，不汇总各人的证据；和 PRD 有出入又不值得再改的，由产品经理决定能否接受。研发工程师完成前看实际的 diff，运行构建、相关测试和静态检查，整套测试这类重的检查做完时跑一次。质量工程师的目标是找出成果哪里不成立，不是给质量下结论；每个问题写清怎样复现，返工过的还要看有没有影响别的部分。
- 区分事实、推断和假设；不把未运行的检查写成通过，不把未完成的工作写成完成。市场运营不能联网或找不到可靠来源时如实说明，结论标为待验证。
- 改变用户给定的范围、预算或周期时，负责人附上建议交给用户决定；市场运营对发帖、投放、发送邮件、提交应用商店审核等对外操作只准备材料和步骤。花钱、用外部资源、不可逆的操作交给用户，写在负责人说明里。
- 研发写明配置、数据迁移和部署的操作步骤和回滚方式；用户在澄清中的回答、PRD 的位置等值得长期保留的事实，由负责人建议写进共享资料，见[共享资料](#shared_context)。

<a id="employee_names"></a>
### 中英文名字

默认数字员工有两个名字：文件里的 `name` 是中文名，`nameEn` 是英文名。中文界面显示中文名，英文界面显示英文名，切换语言后跟着变；用户给它起了名字以后，两种语言都显示用户起的。职责、指令和分组只有中文，不随界面语言变。

- **谁算**：名字由服务端按读的人的语言写好（`backend/crates/janus-library/src/employee/names.rs`），应用只显示。其他包读数字员工都经 `Library` 的方法（`employee_in`、`everyone`、`employees`、`person_in`），不直接从数据库取，拿到的名字已经是对的。
- **存什么**：记录和历史版本里存中文名，另有 `defaultName: true` 表示名字还是默认的，显示时按语言换。只看名字是不是等于默认名不够：用户在英文界面里特意写成「张一鸣」，那就是他起的名字，两种语言都要显示它。
- **什么时候算用户起了名字**：保存时的名字和打开时看到的一样，就没有改名，标记保持原样，所以在英文界面里只改职责不会把英文名存下来。改了，就是用户起的名字；改成的正好是当前语言的默认名时，重新算默认名。编辑页、招聘顾问的提议、`janus employee bind`、恢复历史版本都按这条规则（`as_kept`、`takes_default_name`）。
- **按名字找人**：名字还是默认的数字员工，两个名字都能找到它：应用里选人和名单的搜索（接口给出另一个名字 `otherName`）、`janus employee bind`（`employee_named`）、管家派活（`who_named`，它的名单里写「也叫」）、招聘顾问的 `list_employees`（带 `otherName`）。几个人都叫这个名字时不猜，列出各自的 id 让对方改用 id。
- **已经开始的事**：任务和对话的成员快照用那条记录的语言取名，之后不变，切换应用语言也不变：提示词、报告和时间线里已经写着那个名字，中途换掉，同一个人在一页上就有两个叫法。后来加进任务的人也用任务的语言；值班每次开工重新做成员，按值班自己的语言取名。

<a id="employee_groups"></a>
### 分组

每个数字员工属于一个分组（`group`，最多 40 个字，保存时合成一行、去掉首尾空白），或者不分组。分组只用来管理，负责人说明、协作者名单和任何会话都不提它。归档的人不列在分组里，「整组改用 Agent」也不动他们；「重命名…」连他们一起改，恢复后还在原来的组。设计取舍见 [ADR：数字员工按分组管理，用文件导入导出](../decisions/20261125-role_files.md)（其中的导入已取消，见 [ADR：不做从文件导入数字员工](../decisions/20261126-no_role_import.md)）。

- **列表**：「设置 › 数字员工和团队」按分组列出，分组按名字排序，「未分组」在最后（服务端给出的 `employeeGroups`，`janus_library::employee::groups::employee_groups`），组里最近 30 天做事多的在前。编辑器的「分组」可以填新名字，也可以从已有的分组里选。
- **整组操作**：每组标题右边的菜单。「整组改用 Agent」把组里每个人绑到同一个 Agent（`POST /api/employee-groups/bind`，`bind_employee_group`）：原来就在这个 Agent 上的保留模型、推理强度和会话控制项，其余的取 Agent 的默认值，和在编辑器里换 Agent 一样。「重命名…」改组里每个人的 `group`（`POST /api/employee-groups/rename`）。「导出为文件…」在用户选的文件夹里新建以分组命名的文件夹，每人写一个[数字员工文件](#employee_files)，有头像的另写 `<id>.png`；文件由应用写，服务只给出内容（`GET /api/employees/{id}/file`）。未分组的不能改名和导出。

<a id="employee_files"></a>
### 数字员工文件

一个数字员工是一个 Markdown 文件 `<id>.md`，默认数字员工和导出都用这一种格式（`employee/file.rs` 的 `EmployeeFile`；元数据的读法和 Skill 的 `SKILL.md` 共用 `front_matter.rs`）。Janus 不从文件导入数字员工，见 [ADR：不做从文件导入数字员工](../decisions/20261126-no_role_import.md)。

```markdown
---
name: 合同审核员
duty: 审合同、找风险条款；需要逐条审阅合同时交给它
group: 律所
---

指令全文
```

- 只写有内容的项，没有的不写。`name` 和指令正文必须有，指令最多 256 KB；`lead: true` 只在能担任负责人时写；id 就是文件名，不写在里面。分组名最多 40 个字（`EmployeeFile::checked`）。
- Agent、模型、推理强度和会话控制项不进文件：它们是这台机器上的设置。默认数字员工的文件还可以写 `proposeEmployees: true`，只有它们读这个键。
- 导出：分组菜单的「导出为文件…」让用户选一个文件夹，在里面新建以分组命名的文件夹，每人写一个 `<id>.md`（`GET /api/employees/{id}/file`），有头像的旁边写同名 PNG。文件由应用写，服务只给出内容。

对话里提议的数字员工按同一套规则核对（`EmployeeFile::checked`），由同一个过程创建（`new_employees`：id 由名字生成，被占用或是 `user`、`janus`、`steward`、`lead` 之一时加 `-2`、`-3`，从不覆盖），见[对话里提议的数字员工](20261120-chats.md#proposed_employees)。

<a id="avatars"></a>
### 头像

每个数字员工都有一张头像图片，所有显示头像的地方都用它：项目页、设置页、选人的名单、任务的成员和看板、收件箱、对话。放不下头像的地方（侧栏行首的小方块、时间线）用他的[颜色](#employee_hue)。还没创建的提议和已经删除的人没有图片，画成他的颜色的人像剪影。

- **存放**：图片是 256×256 的 PNG，存在 `data/employees/<id>/avatar.png`，不进数据库。数字员工记录的 `avatar` 是图片内容的哈希，空字符串表示还没有图片（数据版本 16 给已有的数字员工加上这个字段，取空），下次启动时会分到一张。删除数字员工时图片一起删除。
- **更换**：在数字员工的编辑页点「换头像」，弹出的面板里挑一张默认头像、或者「选择图片…」用自己的图；也可以把图片文件直接拖到头像上；客户端把选中的图片文件原样上传，服务端从中间裁成正方形、缩到 256 像素、存成 PNG（`square_png`，用 `image` crate 解码 PNG、JPEG、GIF、WebP、BMP），每个客户端得到同样的头像；和数字员工一起保存，新建的数字员工也可以先选图。默认头像原样保存，哈希不变，分配时才数得出它被用了几次。接口是 `PUT`、`GET /api/employees/{id}/avatar`，默认头像由 `GET /api/faces` 列出，上传的文件最大 20 MB，不是这几种图片时拒绝（「这个文件不是图片」）。编辑数字员工不会改动图片：`avatar` 只由这组接口改变。
- **默认头像**：`backend/crates/janus-assets/faces/` 有 28 张（`FACES`），画的都是虚构的人，由图像模型生成。保存一个没有图片的数字员工时（`put_employee`，所以编辑器、招聘顾问的提议和 `janus` 命令都一样），服务端给他现有数字员工里用得最少的一张；以前建的、还没有图片的，启动时补上（`give_faces`）。
- **默认数字员工的头像**：每个默认数字员工在 `backend/crates/janus-assets/employees/<id>.png` 带一张拟人的头像（由 OpenAI ImageGen 生成），首次启动时写入。之后的版本换了默认头像时，按职责和指令同样的规则更新（`seed.avatar` 记录用户拿到的那一张）：用户没换过的换成新的，换成别的图的保持不变。
- **任务里的显示**：成员快照记着它来自哪个数字员工（`employee`），头像按这个数字员工现在的图片显示；数字员工被删除后是剪影。应用按哈希缓存图片，图片没变不重新读取。

<a id="employee_hue"></a>
### 颜色

放不下头像的地方（侧栏和列表行首的小方块、时间线、值班的一天、没有图片时的剪影），用颜色认人。颜色不是数字员工的属性，也不存下来：服务端从头像推出来（`Library::looks`），接口给出的字段是 `hue`，应用只决定每一种在深色和浅色下怎么画（`Hue.color`）。为什么这样做见 [ADR：数字员工的颜色从头像推出来](../decisions/20261222-employee_color_from_picture.md)。

- **自己的颜色**：头像的底色归到 7 种里最近的一种：`blue`、`green`、`orange`、`violet`、`cyan`、`pink`、`yellow`。底色取图片上部左右两边、头旁边的那两条（`ground`），过半的点归到同一种才算数。照片的背景太灰、太暗或颜色太杂，或者还没有图片时，按 id 算出一种（`Hue::of_id`）。所以重启、改名、换 Agent 都不变，换头像才会变。读过的结果按图片的哈希记在内存里，不重复读图。
- **同一条记录里不撞色**（`Hue::apart`）：负责人先，其余按 id 排；前面没人用的保留自己的颜色，撞了的换成用得最少的一种，7 种用完才会重复。时间线、成员列表、侧栏和收件箱用同一个结果。因此一个人在某个任务里的颜色可能和他自己的不同，但在这个任务出现的各处都一样。
- **队伍变了**：离开的人也算在内，有人离开时别人不变色；中途加入的人可能让撞色的人换一次。同一位数字员工的几个分身是一个人，颜色相同。
- **Agent 本身**没有颜色，是 `grey` 加它的图标。

<a id="employee_history"></a>
### 历史版本

数字员工每次保存都留一版，用户能看每一版改了什么、恢复到其中一版，Run 记下用的是哪一版。Agent 和它的凭据、管家的设置没有历史。

- **记什么**：一版是一行 `employee_revisions`（`employee_id`、`version`、`data`、`editor`、`reason`、`created_at`），`data` 是这一版的整份配置，去掉 `id`、默认数字员工的 `seed`（那是用户拿到的默认文本，不是用户改的）和 `archivedAt`（归档不改它怎样做事，不留版本）。版本号对每位数字员工从 1 开始逐个加一。`editor` 是谁改的（`history::Editor`）：用户在编辑器里（`user`，也包括整组改名、换头像和删除 Agent 后解绑）、招聘顾问的提议（`proposal`，带对话的 id；提议里每位可以带一句理由，记成 `reason`；接受合并时改了职责也记成这一种，`reason` 是建议的理由）、终端 Agent 用 `janus employee bind`（`cli`）、默认数字员工首次写入或采用新版（`default`）、恢复旧版（`restore`，带恢复的是第几版）、升级时补的起始版本（`migration`）。
- **什么时候记**：保存数字员工的入口都经 `Db::put_employee`，在一个事务里写配置和这一版。和最新一版内容相同（比较的是去掉这几项的整份配置）时不另记一版，所以只改头像以外什么都没变的保存、保留默认数字员工的旧文本都不留版本。头像图片不进历史，记录的只是它的哈希。提议保存失败撤回时，连同这次记的版本一起删掉（`Db::take_back_employee`），再保存一次版本号不跳；撤回之前这位数字员工又被保存过（例如终端里改了它）时，后来的那次保存和它的版本保留，不撤回。
- **删除**：删除数字员工时历史一起删除。数字员工的 id 由名字生成，删掉后新建的同名数字员工会拿到同一个 id，留着旧历史会被当成它的；已有的 Run 在成员快照里带着当时的整份副本，不靠历史回看。
- **对比**：`GET /api/employees/{id}/history` 列出每一版（新的在前），服务端写好标题（「第 N 版」）、时间、谁改的和改了哪些项；`GET /api/employees/{id}/history/{version}` 给出这一版和上一版的对比：除指令以外改了的字段写好改前改后（`fields`），指令按行对比（`prompt`，`history::diff::lines`：每行标出没变、新增或删除，连续的没变的行只留前后各两行，其余合成一句「…… N 行没变」）。第 1 版和空的数字员工比。
- **去掉的设置**：设置项以后可能取消，例如数据版本 145 去掉的颜色和头像字。只改过这种设置的旧版本留着，版本号不变，任务记下的「第 N 版」因此仍指向当时的那一版；它和上一版已经没有差别，列表里写「只改了现在已经没有的设置」。
- **恢复**：`POST /api/employees/{id}/history/{version}/restore` 把那一版的配置保存成新的一版，谁改的记为恢复，算在用户名下；头像保持现在的，那一版绑定的 Agent 已经删除时恢复成未绑定。
- **任务记下版本**：`employee_member` 把数字员工最新的版本号写进成员快照的 `employeeVersion`，任务页的成员卡片上显示「数字员工第 N 版」。值班拿它找到当时的那一版（`Db::employee_at`），看这个人[怎样做事改过没有](20261121-loops.md#watcher_settings)。数据版本 120 之前创建的 Run 这一项为空，不显示。

<a id="archived_employees"></a>
### 归档

用不上的数字员工可以归档（`POST /api/employees/{id}/archive`，`Library::archive_employee`），随时能恢复（`/unarchive`）。归档的人不再接新的事，记录、历史版本、头像和做过的事都留着。

- **能归档谁**：谁都可以，包括默认数字员工和招聘顾问；默认数字员工归档后，没改过的职责和指令照旧跟着新版更新，恢复时就是新的。团队预设、项目或值班里还在用的不能归档，提示里写明是哪个。
- **归档后**：选人的地方不再列出（`GET /api/setup` 里 `memberChoice` 为假，`leads`、`employeeGroups`、`getStarted` 不算它，`janus status` 和管家的 `list_people` 不列）。开始对话、开始或排队任务、保存预设和项目时点名它会被拒绝，提示先恢复：这些入口都经 `Library::person` 查人，新增入口也要经它，不直接读记录（`Library::employee` 只给看资料、编辑和写名字用）。
- **已经开始的事不受影响**：成员在开始时已经定下。还在排队、点名了它的任务，轮到时才定成员，会在开始时失败并写明原因，和删除一样。
- **招聘顾问归档后**：管家不再把改指令的跟进建议给它；「让招聘顾问看看」改由另一位能提议数字员工的人来看，一个也没有时提示怎样打开。

<a id="employee_delete"></a>
### 删除数字员工

团队预设、项目（默认交给它，或记忆由它整理；正在克隆的也算）或值班（由它看着，或把发现交给它）里还在用的不能删。拒绝有两处，查的是同样的东西：

- **删之前**：`GET /api/setup` 给每个数字员工一个 `inUse`（`Library::employees_in_use`），没人用时为 `null`，否则是一个 `Problem`：`fix` 列出所有还在用它的地方和怎样处理，按钮去其中前两处（预设的表单、项目的设置、项目的值班页；正在克隆的项目还没有页面，不给按钮）。应用在用户点「删除…」时先重读设置，有 `inUse` 就直接显示它，不弹确认框：不让人确认完才被拒。应用不自己从预设和项目里推断。
- **删的时候**：`Library::delete_employee` 再查一遍（`Library::used_by`），提示里写明是哪个，给命令行、接口和刚好在这期间被用上的情况兜底。

删除时头像和历史版本一起删，已经做过的任务和对话照旧（成员快照里有当时的整份副本）。

<a id="employee_usage"></a>
### 用量

`GET /api/setup` 给每位数字员工带上 `usage`（`Library::employee_usages`），用来看谁闲着：`runs30` 是最近 30 天里它做过事的任务、对话和值班各算一件的总数，`lastUsedAt` 是最后一次做事的时间（没用过为空），`last`（「12 天前用过」「45 天没用」「还没用过」）和 `line`（「最近 30 天 31 件活，今天用过」）是写好的文字，`idle` 是闲着：用过，但已经 30 天没用。从没用过的是新来的，不算闲着。

做过事从事件里读（`LibraryDb::employee_uses`）：接下一个任务当负责人（`run.created`）、开始一次子任务（`attempt.started`）、收到一条消息（`user.message`）、值班开工一次（`loop.woke`），按记录快照里的成员归到数字员工。整理项目记忆不算，那不是用户交给它的事。这个数和[执行统计](#employee_stats)不同：后者只看协作者的子任务做得好不好。

<a id="similar_duty"></a>
### 职责相近的人

新建或编辑数字员工时，`POST /api/employees/draft` 的 `similar` 给出职责和草稿最像的一位已有的人，提醒用户直接用他。比较不调模型（`employee::similar`）：职责拆成词（英文单词和相邻的两个汉字，和 [Skill 描述的提示](20261116-resource_library.md#skill_hints)用同一个函数），相同的词占较短那份的 40% 以上算像。职责太短（不到 3 个词）的不比，草稿自己和归档的人不算。

<a id="tidy"></a>
### 整理名单

人多了以后，招聘顾问（打开了 `proposeEmployees` 的数字员工）可以建议合并职责重复的人、归档用不上的人，由用户逐条决定，不接受就什么都不动。只有用户在「找招聘顾问」里点了「看看名单，该合并谁、归档谁」才会去看，Janus 不自己定期跑。

1. **去看**：`POST /api/employees/tidy/ask` 开一个和招聘顾问的临时对话，第一句话就是请它看名单，返回对话的 id。
2. **建议**：它用 `list_employees` 看职责、用量和各在哪些预设、项目里，再用 `propose_tidy` 交出一批建议，一次最多 20 条。一条是 `merge`（`from` 并进 `into`，可以带上 `into` 的新职责 `duty`）或 `archive`（`who`），都要带理由 `why`。服务端逐条核对（`Library::suggest_tidy`）：人要在、没有归档；不能并进自己；同一批里一个人只能走一次，也不能一边走一边接收别人；不能让它自己走；归档的人不能还在预设、项目或值班里；合并要能做成（见第 4 步）。有一条不对就整批退回，写明第几条、哪里不对。
3. **等用户决定**：建议存在 `employee_tidy`，一条一行，新的一批替换还没决定的。`GET /api/employees/tidy` 列出它们；牵涉的人后来删除或归档了的不再列出。编号不重复使用，所以在旧页面上点已经被替换的建议只会得到提示，不会改到新的一批。
4. **接受**：`POST /api/employees/tidy/{n}`，body 是 `{"accept": true}`；不要时是 `false`。合并在一个事务里做完，有一步不行就全都不改，建议也还在：
   - 团队预设、项目的默认交给谁（包括临时队伍）和整理记忆的人、值班的人和值班发现之后交给谁里，`from` 都换成 `into`；值班的会话在下次开工时换过去，见[换人和换去处](20261121-loops.md#handing_over)；
   - 换完后同一个团队里出现两次的合成一个位置，分身数相加、最多 8 个，负责人仍是一个；
   - `from` 归档；`duty` 有改动时更新 `into`，记一个历史版本。

   下面几种做不成，提交建议时和接受时都会核对，提示里写明是哪个预设、项目或值班：`from` 在带队而 `into` 不能当负责人；合并后团队只剩一个人；`into` 没有绑定 Agent，接不了有 Agent 的人的事。

<a id="projects"></a>
## 项目

一个项目（`Project`）就是一个文件夹，连同跟着这个文件夹走的东西。

| 字段 | 说明 |
| --- | --- |
| `path` | 文件夹，必须存在，保存为规范化的绝对路径；一个文件夹只有一个项目 |
| `name` | 默认取文件夹名 |
| `who` | 默认交给谁（[`Who`](#teams)）。开始一件事时可以另选，不改这里 |
| `sharedContext` | 共享资料，见[共享资料](#shared_context)；最多 8000 个字符（`SHARED_CONTEXT_LIMIT`），保存时去掉首尾空白。几个旧团队合成一个项目时可能已经超过，这时只要求比原来短 |
| `aboutYou` | 在这个项目里做的事带不带「关于你」，默认打开，见[关于你](20261206-steward_wiki.md#about_you) |
| `readCommits` | 整理项目记忆时读不读文件夹的 Git 提交记录，默认打开；保存后项目还没有记忆时可能开始第一次整理，见[读仓库的提交记录](20261123-project_memory.md#consolidation_commits) |
| `keeper` | 由谁整理记忆。没有选时是 `who` 那个人，或那个团队的负责人（`Library::keeper`）；选过之后保存时写 `null` 就回到没有选 |

规则：

- 保存项目时没有带的字段保持原值，所以客户端可以只改一项。新项目必须有 `who`，和一个文件夹（`path`）或[文件夹从哪里来](#project_from)（`from`）。
- 删除项目时，Janus 为它存的都一起删掉，文件夹不动，见[删除项目](#project_delete)。
- 项目的值班、记忆和管家派活要不要确认不存在项目里，各自按项目 id 记着：见[值班](20261121-loops.md)、[项目记忆](20261123-project_memory.md)和[让管家直接开工](20261206-steward_projects.md#auto_dispatch)。

<a id="project_from"></a>
### 新项目的文件夹从哪里来

新建项目有几种来源（`ProjectFrom`）。`path` 是已有的文件夹；`from` 让 Janus 在一个已有的文件夹 `into` 下建一个新的，两者只能写一个，`from` 只能用来新建项目。

- **空文件夹**（`{"new": {name, into}}`）：建一个叫 `name` 的空文件夹，不做成 Git 仓库。那里已经有一个空文件夹时直接用；有文件、是一个文件，或已经是别的项目时拒绝。

- **克隆 Git 仓库**（`{"git": {url, into}}`）：把整个仓库克隆成 `into` 下以仓库名命名的文件夹，用这台 Mac 上 Git 已有的登录，见[安全边界：克隆用户的仓库](../operations/20261213-security_sources.md#project_clone)。目标文件夹的要求同上。

其他字段都核对过才建文件夹，被拒绝的请求不留下东西。

克隆可能要几分钟，所以请求立即返回，克隆在后台进行（`backend/crates/janus-library/src/clone.rs`）：

- 进行中的和没成功的克隆存成 `ProjectClone`（`configs` 类型 `project_clone`），id 就是将来项目的 id。侧栏把它们列在 [`cloning`](../interfaces/20261206-http_api_runs.md#sidebar) 里，每次变化发 `projects` 通知。克隆完才有项目。
- 先克隆进目标旁边的暂存文件夹 `.<名字>.janus-<id>`，成功了再改名过去，所以目标位置不会出现半个仓库。改名之前那里有了别的文件或别的项目时不覆盖，算没成功。
- 没成功、取消或超过 30 分钟时，Janus 删掉暂存文件夹，写明原因。服务退出时还没克隆完的，下次启动时同样处理（`settle_clones`），不自动重来。
- 用户可以取消进行中的，去掉没成功的（`DELETE /api/setup/clones/{id}`）。对同一个目标再克隆一次，会代替上次没成功的那条；正在克隆的目标不能再克隆。
- 克隆期间，将要接手项目的数字员工不能删除，和已有的项目一样。有克隆在进行时，应用更新要等它结束（`/api/meta` 的 `atWork`）。

<a id="shared_context"></a>
### 共享资料

共享资料是用户为一个项目维护的长期背景：产品定位、目标用户、约定、过去的决定、重要文件的位置。它解决每件事都从零开始的问题：写进共享资料的事实，不管一个人做还是团队做，都不再重新调研，也不再问用户。

- **谁能改**：只有用户。Agent 不能直接写入，避免错误的结论一直影响之后的工作。
- **快照**：开始时写进快照（`snapshot.project.sharedContext`），之后的修改不影响已经开始的事，从中断处继续时也用快照中的版本。值班每次打开会话时读项目当时的共享资料。
- **注入**：`shared_context_section` 把它附在负责人说明（`goal_collaboration`）、每个子任务的提示（`subtask_prompt`）、对话和值班的系统层里，并写明冲突时以谁为准：任务以目标为准，子任务以描述为准，对话以用户说的为准，值班以值班的提示为准。没有共享资料时什么都不加。用户对所有工作都适用的偏好写在 Wiki 的「我」页，作为[关于你](20261206-steward_wiki.md#about_you)放在共享资料之后，冲突时以共享资料为准。
- **积累**：任务的负责人用 `remember` 写一条项目记忆时，可以再带一行 `shared_context`，建议把它写进共享资料（每件事开工时都该知道的事实，一行完整的陈述，最多 200 个字符）。只有负责人的 `remember` 有这个参数，共享资料和项目记忆的区别只写在这个参数的说明里。交付时 Janus 把这一轮（上次交付之后）的建议收进 `run.delivered` 的 `sharedContextSuggestions`，相同的一行只列一次（`shared_context_suggestions`），不从回复正文里读。
- **采纳**：应用在交付结果中显示这些条目，用户点「加入共享资料」后，条目以 `- ` 开头接在共享资料末尾，可以修改，保存后才生效。

为什么只让用户写入：任务由 Agent 自主推进，用户不一定逐条核对过程中的结论，而共享资料会进入之后的每一个会话，一条错误的结论会被反复当作事实使用。由负责人提出、用户确认，既能积累，又保留了用户的把关。Agent 自己摸清、还没到每次都要遵守的事，记在[项目记忆](20261123-project_memory.md)里：那是 Agent 写、记来源、可以推翻的记忆，用户认可的一条可以从那里加进共享资料。

<a id="project_delete"></a>
### 删除项目

删除项目时，Janus 为它存的一切都删掉：任务、对话、值班和它的会话、项目记忆和整理，连同它们的事件、输出、日志、Artifact、收件箱条目、任务的 worktree 和 Janus 建的 Git 引用。用户的项目文件夹、分支和已经合进去的提交不动，别的项目和临时对话也不动。决策见 [ADR](../decisions/20261222-delete_project_with_everything.md)。

代码在 `backend/crates/janus-holding/src/projects.rs`，顺序是：

1. **标记**（`Library::begin_deletion`）：在同一个事务里删掉项目，存下 `ProjectDeletion`（`configs` 类型 `project_deletion`）。从这时起所有列表都不列它和它的记录。写入记录时再核对一次项目还在（`in_open_project`），所以核对之后才写进来的新对话、新任务也会被拒绝。
2. **逐条删除**（`Holds::discard`）：值班在前，因为它会派出新的事；其余在后。每一条走删除单条记录的流程，没合并回去的改动先存成补丁（见[删除 Run](20261206-run_workdir.md)）。进行中的任务先停下，再等它的 Agent 退出；还在准备的等它准备好再停，最多等 30 秒。
3. **记忆**，最后**去掉标记**。

一条没删掉时（例如文件被占用），隔一会儿再试两次；仍然不行就报错，写明还剩几条，标记留着。Janus 启动时先接着删没删完的，再继续被打断的任务，之后每 10 分钟再试一次（`finish_deletions`）。

**确认框**的文字由服务端写（`Holding::deletion`）：几个任务、对话、值班和多少条记忆，不能恢复，文件夹不动。还在进行的，和成果还没合进用户分支的，各写成一条警告，带上名字。

管家的 Wiki、跟进、对话和操作记录不删。派出去的事随项目删掉后，跟进回到没交出去的样子；还没派的草稿作废；要写项目名字的地方写「已删除的项目」。

**以前移除的项目留下的记录**：v2026.12.22.1-rc.8 和更早的版本移除项目时不删做过的事。这些记录指着已经不在的项目，也没有标记，按这一点认出来（`Within::Leftovers`）。它们升级时不自动删，侧栏把它们放在最下面单独一组，用户可以一次全部删除，走同一个流程。

<a id="teams"></a>
## 谁来做

`Who`（`backend/crates/janus-model/src/who.rs`）是四种之一，存储和接口里的写法相同：

| 写法 | 含义 |
| --- | --- |
| `{"employee": id}` | 一名数字员工 |
| `{"agent": id}` | 一个 Agent 本身，没有指令，也不必写职责，模型和权限用它的默认值 |
| `{"preset": id}` | 一个团队预设，用的时候按它当时保存的人展开 |
| `{"team": {lead, seats, preset?}}` | 一支临时队伍；`preset` 是它由哪个预设改来的 |

前两种是一个人（`One`），开始后是[对话](20261120-chats.md)；后两种是团队（`Team`），开始后是任务。

- **席位**（`Seat`）是一个人在团队里的位置：谁、分身数 `clones`（1 到 8，`MAX_CLONES`，负责人固定为 1），以及这次负责什么 `job`。`job` 给 Agent 本身用，数字员工有自己的职责；没写 `job` 的 Agent，负责人看到的是「通用，各类工作都能承担」，见[负责人知道什么](20261031-goal_mode.md#lead_brief)。同一个人只占一个席位。
- **负责人**必须在席位里，并且能担任负责人（`Library::cannot_lead`）：数字员工要开启「可以担任负责人」（字段 `lead`）并绑定[能担任负责人的 Agent](#lead_capable)；Agent 本身只看类型。见[目标模式](20261031-goal_mode.md#lead_role)。
- 除负责人外至少还要有一个人，只有一个人就不是团队。
- 这些规则在保存预设、保存项目和创建任务时都检查（`checked_who`、`checked_team`）。
- **团队预设**（`Preset`）是起了名字的团队，只有人，哪个项目都能用。

  <a id="preset_delete"></a>
  预设总能删（`Library::delete_preset`）。默认交给它的项目（正在克隆的也算）、把发现交给它的值班，和还没准备好的任务（排队的、没能开始的），在同一次写入里改成直接记下它的人和负责人（`{"team": …}`，不带 `preset`），照常能开始，只是不再跟着预设变；管家等用户确认的派活草稿随后也这样改（`Happened::PresetGone`）。这些人之后仍算被项目或值班用着，不能删。确认框里的话由服务端写（设置里预设的 `deleteNote`）：谁在用它、删了以后交给谁。做过的任务里记的名字不变。
- **名字**由服务端写（`Library::who_name`）：和预设里的人一样就用预设的名字，换过人写「（改过）」，没有预设或预设已经删了写「临时队伍」。

<a id="employee_stats"></a>
## 数字员工的执行统计

`employee_stats`（`GET /api/employees/stats`）按数字员工汇总最近 50 个 Run（与 Run 列表相同的范围）中协作者子任务的结果，用来判断该换 Agent 或模型、改数字员工的指令，还是负责人的子任务写法有问题：

| 字段 | 含义 |
| --- | --- |
| `subtasks` | 结束了的子任务数（成功或失败；被重试的子任务按最后一次的结果计） |
| `succeeded` / `failed` | 成功 / 失败的子任务数 |
| `firstTry` | 第一次尝试就做成的子任务数 |
| `avgMinutes` | 成功子任务从第一次开始到完成的平均分钟数 |

子任务按 Run 快照中成员的 `employee` 归到数字员工，负责人不计入。统计按数字员工而不是按当时绑定的 Agent 归类，数字员工换过 Agent 或模型后，新旧数据会合在一起。

数字员工的编辑页显示这些数字；运行页的 Agent 面板在每个协作者的悬停提示中显示本次 Run 一次做成和已结束的子任务数。

<a id="member_snapshot"></a>
## 成员快照

`members_for` 把团队展开成任务的成员（`Member`），负责人在最前，每个人先经 `employee_member` 转成成员，[对话](20261120-chats.md)的唯一成员也由它生成。成员包括：数字员工的字段、Agent（`agent`，Agent 的 id，和它当时的名字 `agentName`）、Agent 的类型：Codex、Claude Code 还是 Pi（`kind`）、会话控制项（数字员工的选择加上没有选择的权限模式的默认值）、权限模式标签（`permission`，例如「Full access」，显示在 Run 的审计页）、数字员工的指令（`employeePrompt`）和 Agent 的自定义提示词（`prompt`）、固定下来的资源（`resources`，见 [Run 和会话怎样拿到资源](20261116-resource_library.md#delivery)）、能否在对话里提议数字员工（`proposeEmployees`）、用的是数字员工的第几版（`employeeVersion`，见[历史版本](#employee_history)）。

成员 id 的规则：

- 负责人的成员 id 是 `lead`。
- 事件的 `actor`、`to` 用 `user`、`janus`、`steward`、`lead` 指用户、Janus、管家和负责人（`Actor::RESERVED`）。成员 id 和它们或前面的人相同时，数字员工加后缀 `-employee`，Agent 本身加后缀 `-agent`，它做的事不会被当成别人做的。
- 有分身的席位展开为多个独立的成员（`<id>-1`、`<id>-2`，被占用时再加后缀），各有自己的看板身份和资源快照目录，但记着同一个 `employee`，统计仍归到原来的数字员工。见 [ADR：角色并发槽位与全局并发上限](../decisions/20261118-role_slots_and_concurrency_cap.md)。
- Agent 本身没有 `employee` 和版本，职责是席位上的 `job`。

快照写好以后，只有三件事会改成员：

- [额度用完](20261031-run_lifecycle.md#quota)时换 Agent：Agent、类型、模型、强度、控制项和自定义提示词换成新 Agent 的，这个人的名字、职责、指令和资源不变。Agent 本身换过以后，`ownAgent` 记着加入时是哪一个。
- 任务[改队伍](20261031-run_lifecycle.md#crew_change)：加上新来的人，离开的标为 `left`，其他人不变。
- [值班](20261121-loops.md#watcher_settings)的人换了，他的设置改了，或资源库变了：下次打开会话之前，按现在的重新做这个成员。任务和对话不跟着变。

这些字段同时用于：打开会话时设置控制项、负责人说明中的协作者名单、应用里成员头像的悬停提示。
