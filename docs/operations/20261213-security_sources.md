# 安全边界：运行组件与外部来源

本文是[安全边界](20261031-security.md)的一部分，说明 Janus 从外部取来、在用户或维护者的机器上运行的东西有哪些限制：Agent 的运行组件（npm 包、Pi、OpenCode、Antigravity、Grok）、Web 客户端的构建依赖、应用更新、维护者的本机运行器和模型价格。Agent 运行环境隔离、凭据保存、工作目录访问、资源库和数字员工文件见[安全边界](20261031-security.md)，网络暴露、配对的设备和本机令牌见[安全边界：网络与设备](20261206-security_network.md)，管家的 sidecar 见[安全边界：管家](20261206-security_steward.md)。

## 导航

- [运行组件安装](#adapter_install)：修改运行组件下载来源时阅读。
- [Pi 的启动方式](#pi_runtime)：修改 Pi 的启动器、扩展、锁定的版本，或评估 Pi 能做什么时阅读。
- [OpenCode 和 Antigravity 的启动方式](#opencode_antigravity)：修改它们的下载来源、登录方式或系统层文件，或评估它们能做什么时阅读。
- [Grok 的启动方式](#grok)：修改 Grok 的解压和签名校验、登录或开场，或评估它能做什么时阅读。
- [Web 客户端的构建依赖](#web_build)：修改 `frontend/web/` 的 npm 依赖或安装方式时阅读。
- [应用更新的来源](#app_updates)：修改更新来源和签名时阅读。
- [本机运行器](#local_runner)：修改工作流里 macOS 任务的运行环境、处理外部 Pull Request 前阅读。
- [模型价格的来源](#model_prices)：修改价格来源时阅读。

<a id="adapter_install"></a>
## 运行组件安装

- 运行组件来自 npm（`@agentclientprotocol/codex-acp`、`@agentclientprotocol/claude-agent-acp`、`@opencode/cli`、`@xai-official/grok`，Pi 的是锁定版本的 `pi-acp@0.0.35` 和 `@earendil-works/pi-coding-agent@1.7.0`）。Janus 不校验包的签名，信任边界与手动执行 `npm install` 相同。Antigravity 的 `agy` 来自 Google 的发布服务器，见 [OpenCode 和 Antigravity 的启动方式](#opencode_antigravity)；Grok 的程序由 Janus 从 npm 包里解压，并核对 xAI 的签名，见 [Grok 的启动方式](#grok)。
- npm 安装带 `--ignore-scripts`，不执行包自带的安装和生命周期脚本。
- 安装命令在 Janus 进程自己的环境中运行（`PATH`、npm 配置、代理），不是 Agent 的隔离环境。
- 服务启动后和之后每 6 小时，Janus 对已安装、没有锁定版本的运行组件自动查询最新版本：npm 上的执行 `npm view <包> version`，向 npm（或用户 npm 配置里的 registry）查询，Antigravity 读发布清单；查到比当前新的版本时，**不需要用户确认，直接安装并切换**，这扩大了信任边界，见 [ADR：自动接受并安装运行组件的新版本](../decisions/20261124-automatic_adapter_updates.md)和[自动检查与升级](../architecture/20261031-runtimes.md#update_check)。
- 自动接受的代价由以下限制控制：安装仍带 `--ignore-scripts`，只执行运行组件进程本身；每个版本装在自己的目录，切换前的版本保留，用户可以从「切回历史版本」切回并固定（固定后不再自动升级），坏版本不会删掉能用的旧版本；安装和升级的版本、命令和输出记在 `~/.janus/logs/runtimes/<id>.log`。Janus 不校验包的签名，也不做安装后的启动探测或自动回滚，坏版本要由用户切回。
- 来源写在代码中，应用和接口不能指定其他来源。
- Pi 的运行组件版本锁定在代码里（[锁定版本的运行组件](../architecture/20261031-runtimes.md#fixed_versions)），不自动检查 npm 上的新版本，也不能切换；只在 Janus 升级、锁定的版本变了时安装新的组合。

<a id="pi_runtime"></a>
## Pi 的启动方式

Pi 扩大了信任边界，见 [ADR：加入 Pi 作为第三种内置 Agent](../decisions/20261202-pi_runtime.md)：

- **新的下载来源**：npm 上的 `pi-acp`（MIT）和 `@earendil-works/pi-coding-agent`（MIT），版本锁定，安装同样带 `--ignore-scripts`。
- **Janus 自己的启动器和扩展**：`backend/src/agents/kinds/pi/` 中的 `janus-pi`、`janus-pi.mjs`、`janus-pi-ext.mjs` 和 `janus-pi-gateway.mjs` 编译进 Janus，安装时写进 Pi 的版本目录，由 `pi-acp` 经 `PI_ACP_PI_COMMAND` 运行。它们只读启动环境里的 `JANUS_PI_LAUNCH`（会话的开场：MCP 服务器、Skill 和系统提示）、`JANUS_PI_PROVIDER`（自定义 API）和找 Node 用的 `JANUS_NODE`，不读写文件。唯一的网络访问是自定义 API 的模型列表：在 Pi 进程里请求用户填的 Base URL，带用户填的 Key，和 Pi 之后的模型请求是同一个地址、同一个 Key，见 [Pi 的自定义 API](../interfaces/20261031-acp_integration.md#pi_gateway)。Janus 服务本身不访问这个地址。
- **看板令牌和自定义 API 的 Key 在启动环境里**：会话的 MCP 服务器（看板和 `janus-tools` 的地址，地址里带这个会话的令牌）和自定义 API 的 Key 放在 `pi-acp` 和启动器进程的启动环境中，同一用户的其他进程可以读到。启动器在 Pi 启动前删除这两个变量，Pi 和它运行的命令看不到；令牌和 Key 不进命令行参数和文件，令牌也不进模型请求。这是明确接受的风险。
- **仓库里的 Pi 配置不加载**：启动器总带 `--no-approve`，工作目录里 `.pi` 的扩展、设置、MCP 服务器和 Skill 不加载；`AGENTS.md` 这类上下文文件照常读取。隔离 HOME 默认挡住用户的 `~/.pi`，见[本机环境](20261031-security.md#host_env)。
- **没有审批**：Pi 没有权限模式，命令和改文件都不经确认，和 Codex、Claude Code 的默认模式一样不受限，但没有可以改选的模式。需要审批的工作用 Codex、Claude Code 或 Antigravity。
- **`pi-acp` 自己运行的命令**：`PATH` 里有 `pi` 时，`pi-acp` 在会话开始时运行 `pi --version` 和 `npm view` 查询更新，结果只进它的启动信息，Janus 丢掉这段文字。

<a id="opencode_antigravity"></a>
## OpenCode 和 Antigravity 的启动方式

两种 Agent 扩大了信任边界，见 [ADR：加入 OpenCode 和 Antigravity](../decisions/20261211-opencode_and_antigravity.md)：

- **新的下载来源**：OpenCode 来自 npm 的 `@opencode/cli`（MIT），原生程序在按平台分的可选依赖里，安装同样带 `--ignore-scripts`。Antigravity 的 `agy` 不是开源软件，来自 Google 的发布服务器：Janus 读 Google 自动更新服务上的发布清单，从 `storage.googleapis.com` 下载压缩包，整个文件的 SHA-512 与清单一致才解开，只取出程序本身。清单和压缩包来自同一方，校验只防传输损坏和半截文件，不防发布方本身。官方安装脚本（会改 shell 配置）不执行。地址写在代码里，见[从发布服务器下载的运行组件](../architecture/20261031-runtimes.md#release_runtimes)。
- **自动更新交给 Janus**：Janus 启动它们时设 `OPENCODE_DISABLE_AUTOUPDATE=1` 和 `AGY_CLI_DISABLE_AUTO_UPDATE=1`，它们不替换版本目录里的程序；新版本照[运行组件安装](#adapter_install)的规则自动安装。
- **共用本机的 Google 登录**：Antigravity Agent 用的是这台 Mac 上 `agy` 在钥匙串里的 Google 登录，所有 Antigravity Agent 共用一个账号，用量记在这个账号上。Janus 不读这份凭据，见[本机环境](20261031-security.md#host_env)。
- **OpenCode 的系统层文件**：OpenCode 的指令只接受文件路径，Janus 把会话的系统层（Janus 的说明和用户的长期要求）写进 Agent 临时目录 `~/.janus/tmp/agents/<id>/janus-opencode/`，经进程环境变量 `OPENCODE_CONFIG_CONTENT` 引用，不写进 Agent 的配置目录；临时目录在每次启动 Janus 时清空。见 [OpenCode 的启动](../interfaces/20261031-acp_integration.md#opencode_launch)。
- **Janus 自己工具的请求直接放行**：Antigravity 在 `auto` 模式下调用 MCP 工具前也请求批准。请求的是看板工具或 `find_tools` 时 Janus 直接允许一次，资源库的其他工具照常问用户，见[用户请求的回复](../interfaces/20261031-acp_integration.md#user_request_replies)。`agy` 把会话里 MCP 工具的说明缓存在它的配置目录（`antigravity-cli/mcp/`），里面没有地址和令牌。
- **权限**：OpenCode 默认允许全部工具（读 `.env` 一类的文件除外），没有更细的权限模式，和 Codex、Claude Code 的默认模式一样不受限。Antigravity 默认 Auto：工作区内的编辑和沙箱里的命令不询问，其他操作先由它自己审查。

<a id="grok"></a>
## Grok 的启动方式

Grok 扩大了信任边界，见 [ADR：重新加入 Grok](../decisions/20261211-grok.md)：

- **Janus 解压并运行 xAI 的程序**：来源是 npm 的 `@xai-official/grok`（Apache-2.0），本平台的包里是 brotli 压缩的程序。Janus 不执行包的安装脚本（它会写 `~/.grok/bin` 和 shell 配置），用自己的 Node 解压到版本目录，`codesign --verify --strict` 确认签名属于 X.AI Corporation 的 Developer ID（团队 `5Y6N3AJ54S`）后才保留。官方不公布校验值，签名能发现传输损坏和被替换的程序，不能发现发布方本身的问题。见 [npm 里压缩的程序](../architecture/20261031-runtimes.md#packed_programs)。
- **自动更新交给 Janus**：启动时设 `GROK_DISABLE_AUTOUPDATER=1` 并带 `--no-auto-update`；带 `--no-leader`，每个 Agent 的进程只服务自己的会话，不连到别的 Grok 进程。
- **配置和登录在隔离目录**：`GROK_HOME` 指向 Agent 自己的配置目录，`auth.json`、会话和缓存都在里面；`~/.grok` 默认被隔离 HOME 挡住。复制本机配置时，自定义模型的 Key 随 `config.toml` 进入这个目录，见[复制本机配置](20261031-security.md#local_config_import)。
- **不询问，也不问用户问题**：Grok 在 ACP 里没有权限模式，每个会话以 `_meta.yoloMode` 运行（工具调用不询问），和 Codex、Claude Code 的默认模式一样不受限；它问用户问题的工具用 `_meta.askUserQuestion: false` 关掉。
- **项目的文件夹信任**：没有终端时 Grok 默认不信任带 `AGENTS.md`、`.grok/` 等文件的项目，会跳过其中的指令、Skill 和 MCP。Janus 设 `GROK_FOLDER_TRUST=0`，项目自己的配置和其他 Agent 一样生效。
- **兼容目录**：Grok 默认读 `~/.claude`、`~/.cursor`、`~/.agents` 中的 Skill、MCP 和指令，这些都在隐藏列表里；用户把它们移出隐藏列表时，Grok 会用上。

<a id="web_build"></a>
## Web 客户端的构建依赖

Web 客户端（`frontend/web/`，见 [ADR：Web 客户端](../decisions/20261126-web_client.md)）的 npm 依赖是一个下载来源，只在构建时下载：

- 依赖和版本锁在 `frontend/web/package-lock.json`：`package.json` 写确切版本，lockfile 带每个包的 `resolved` 地址和 `integrity` 哈希，`npm ci` 按它安装，哈希对不上就失败。新增依赖要能说明为什么需要，并选发布满两周的版本。
- 安装一律带 `--ignore-scripts`（`just web`、CI 的 Web 任务、`frontend/macos/scripts/package.sh`），不执行包的安装和生命周期脚本；原生部分（Vite 的打包器和 CSS 处理）来自按平台区分的预编译包。
- 运行时只有 `preact` 和 `@preact/signals` 打进页面；其余（`vite`、`typescript`、`@types/node`、`@playwright/test`）只在开发、测试和打包时运行，不进安装包。
- 构建结果嵌进 `janus` 二进制；Janus 运行时不访问 npm，用户机器上不安装这些包。
- 浏览器端到端测试用本机已装的 Chrome（Playwright 的 `channel: "chrome"`），不下载浏览器。
- 信任边界与在构建机上执行 `npm ci` 相同：被篡改的新版本进不来（版本和哈希都锁定），已锁定版本本身的问题要靠升级前审查。

<a id="app_updates"></a>
## 应用更新的来源

- 更新只来自 Info.plist 中 `JanusUpdateRepo` 指定的 GitHub 仓库的发布（只有 CI 带版本号打包的发布写入它，本地打包不写，不会更新自己）：稳定版渠道取 GitHub 的最新 Release，测试版渠道取最近 20 个发布中版本最新的（含预发布），见[发布渠道](20261101-ci_release.md#channels)。通过 HTTPS 下载，每个部分都核对 `update.json` 中的 SHA-256。
- 当前应用用固定证书签名时，新版本必须满足当前应用的指定要求（同一个 bundle ID、同一张证书），否则拒绝安装。这挡住了被篡改的 Release 附件；能签出被接受的更新的只有持有签名证书的人，证书的 `.p12` 和 Actions secrets 要妥善保管。
- 发布用固定证书签名，私钥只在生成它的机器的 `~/.config/janus/signing/` 和仓库的 Actions secrets 中，不在 Janus home。当前应用是 ad-hoc 签名（2026.11.18.5 之前的发布）时没有签名者可以要求，只依靠 HTTPS 和 SHA-256，信任程度与手动下载 DMG 相同；更新到固定证书签名的版本之后，只接受同一张证书签名的版本。
- 替换脚本只移动应用包、打开新应用，不使用管理员权限；应用所在目录不可写时放弃更新。
- 自动更新（默认打开，「设置 › 关于 › 更新」可以关掉）不经用户点击就安装新版本，安装前的来源、SHA-256 和签名者校验与手动更新完全相同，没通过就不装；它只在没有任务和对话在进行时重开应用，不打断进行中的工作。信任的仍是持有签名证书的人：证书泄露时，攻击者签出的版本在打开自动更新的机器上会被自动装上，而不是等用户点击，这是明确接受的风险，见 [ADR：自动更新](../decisions/20261123-automatic_updates.md)。

<a id="local_runner"></a>
## 本机运行器

维护者的 Mac 上常驻一个 GitHub Actions 自托管运行器（标签 `janus-local`），CI 的应用测试和 Release 的打包只排在它上面，它离线时才另起一次运行用 GitHub 的 macOS 运行器，见 [CI 与发布：本机运行器](20261101-ci_release.md#local_runner)、[ADR：本机运行器](../decisions/20261124-local_runner_fallback.md)、[ADR：托管打包按需才排](../decisions/20261203-release_hosted_on_demand.md)和 [ADR：CI 的托管 Mac 按需才排](../decisions/20261217-ci_hosted_on_demand.md)。这只涉及维护者的机器，使用 Janus 的人不受影响。

- 运行器以维护者自己的账户执行工作流，能读写这个账户能读写的一切，任务里还带着仓库的 Actions secrets（签名证书）。所以能让任务跑到它上面的人，等于能在这台机器上运行任意代码。
- 推送到 `main`、`rc/` 分支和标签的只有维护者（测试版在 `rc/` 分支上打标签，推送这些分支同样会跑 CI，见[发布渠道](20261101-ci_release.md#channels)）；工作流里只有推送和手动运行（`workflow_dispatch`，`leg=hosted` 除外）的 Mac 任务排在本机，Pull Request 触发的运行只用 GitHub 的运行器。
- 仓库是公开的，Pull Request 可以改工作流文件、把任务指向自托管运行器。挡住它的是仓库设置：外部贡献者的工作流一律先审批（`all_external_contributors`），不批准就不会运行。**Agent 不批准外部贡献者的工作流运行**，也不把这项设置改松；需要运行外部 PR 的检查时，由人看过它对 `.github/` 的改动再决定。这是明确接受的风险：一次误批准就是在维护者的机器上执行别人的代码。
- Release 的 `GITHUB_TOKEN` 有 `actions: write`：本机离线时用它在同一个仓库里另起一次托管打包的 Release 运行，发布后取消推标签的那次运行。能推标签、手动运行工作流的只有维护者；起的运行只打包，不发布（`publish` 只在推标签时运行）。
- CI 的「CI result」和「Close this run」两个任务的 `GITHUB_TOKEN` 有 `actions: write`，其余任务只读：本机离线时用它另起一次 `leg=hosted` 的 CI 运行（只在 GitHub 的机器上构建和测试应用），并取消本次运行。推送 `main` 和 `rc/` 分支的只有维护者；Pull Request 的运行从不另起，来自 fork 的 Pull Request 拿到的令牌无论怎么写都是只读。
- 运行器从 `github.com/actions/runner` 的发布页下载，锁定版本并核对发布说明里的 SHA-256；它之后会自己更新（GitHub 要求运行器保持较新的版本）。
- 签名步骤在本机会新建临时钥匙串并改用户的钥匙串搜索列表，工作流的最后一步恢复列表并删除临时钥匙串。证书的 `.p12` 本来就在这台机器的 `~/.config/janus/signing/`，没有多出存放位置。
- 公开的任务日志带着运行器的工作目录，所以它装在 `/Users/Shared/janus-actions-runner`，路径里没有用户名；工具报错时打印的其他路径（例如 `~/.cargo`）仍可能出现在日志里。

<a id="model_prices"></a>
## 模型价格的来源

- 价格只来自 `https://models.dev/api.json`，来源写在代码中（`backend/src/usage/prices.rs`），接口不能指定其他地址。
- 下载用后端的 HTTP 客户端（`reqwest`），只允许 HTTPS（重定向也只能去 HTTPS 地址）、TLS 1.2 以上，限时 120 秒、限 64 MB；代理取进程的环境变量和 macOS 的系统设置，证书用系统的信任库。内容只当 JSON 数据解析，不执行任何部分；每个价格必须是非负的有限数。
- 解析后的表写到 `~/.janus/cache/prices.json`，整体替换；下载或解析失败时保留原来的表。
- 价格只用于时间段用量里的估算，标明仅供参考；不写进事件，不影响调度、交付或 Agent 的会话。被篡改的价格最多让估算不对。
- 同一份数据里每个模型的思考信息（`reasoning`、`reasoning_options`）也存进这张表，用来列出管家的模型支持哪些思考级别，前提是模型服务自己的模型列表没写；按它请模型思考。被篡改的条目最多让管家按错的级别请模型思考，设置里写明级别来自 models.dev，用户可以改选，见 [ADR：管家的思考级别先按模型服务的模型列表，再按 models.dev](../decisions/20261215-steward_thinking_levels_sources.md)。决策见 [ADR：按 models.dev 的价格估算用量](../decisions/20261115-model_prices.md) 和 [ADR：模型价格改用后端已有的 HTTP 客户端下载](../decisions/20261202-prices_over_reqwest.md)。
