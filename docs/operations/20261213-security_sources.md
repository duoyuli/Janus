# 安全边界：运行组件与外部来源

本文是[安全边界](20261031-security.md)的一部分，说明 Janus 从外部取来、在用户或维护者的机器上运行的东西有哪些限制：Agent 的运行组件（npm 包、Pi、OpenCode、Antigravity、Grok）、Codex 操作电脑的程序、测试用的 npm 包和虚拟机、应用更新、维护者的本机运行器、模型价格，以及用户新建项目时克隆的仓库。Agent 运行环境隔离、凭据保存、工作目录访问、资源库和数字员工文件见[安全边界](20261031-security.md)，网络暴露和本机令牌见[安全边界：网络](20261206-security_network.md)，管家的 sidecar 见[安全边界：管家](20261206-security_steward.md)。

## 导航

- [运行组件安装](#adapter_install)：修改运行组件下载来源时阅读。
- [Pi 的启动方式](#pi_runtime)：修改 Pi 的启动器、扩展、锁定的版本，或评估 Pi 能做什么时阅读。
- [OpenCode 和 Antigravity 的启动方式](#opencode_antigravity)：修改它们的下载来源、登录方式或系统层文件，或评估它们能做什么时阅读。
- [Grok 的启动方式](#grok)：修改 Grok 的解压和签名校验、登录或开场，或评估它能做什么时阅读。
- [Codex 操作电脑](#computer_use)：修改 Codex Computer Use 的下载、校验或启动，或评估它能做什么时阅读。
- [测试用的 npm 包](#test_npm)：修改 `backend/e2e/browser/` 的 npm 依赖或安装方式时阅读。
- [测试用的虚拟机](#test_vm)：修改虚拟机的镜像、里面装的工具，或要往虚拟机里放东西时阅读。
- [应用更新的来源](#app_updates)：修改更新来源和签名时阅读。
- [本机运行器](#local_runner)：修改工作流的运行环境、处理 Pull Request 前阅读。
- [模型价格的来源](#model_prices)：修改价格来源时阅读。
- [克隆用户的仓库](#project_clone)：修改接受哪些仓库地址、克隆的方式或失败后的清理时阅读。

<a id="adapter_install"></a>
## 运行组件安装

- 运行组件来自 npm（`@agentclientprotocol/codex-acp`、`@agentclientprotocol/claude-agent-acp`、`@opencode/cli`、`@xai-official/grok`，Pi 的是锁定版本的 `pi-acp@0.0.35` 和 `@earendil-works/pi-coding-agent@1.7.0`）。Janus 不校验包的签名，信任边界与手动执行 `npm install` 相同。Antigravity 的 `agy` 来自 Google 的发布服务器，见 [OpenCode 和 Antigravity 的启动方式](#opencode_antigravity)；Grok 的程序由 Janus 从 npm 包里解压，并核对 xAI 的签名，见 [Grok 的启动方式](#grok)。
- npm 安装带 `--ignore-scripts`，不执行包自带的安装和生命周期脚本。
- 安装命令在 Janus 进程自己的环境中运行（`PATH`、npm 配置、代理），不是 Agent 的隔离环境。
- 服务启动后和之后每 6 小时，Janus 对已安装、没有锁定版本的运行组件自动查询最新版本：npm 上的执行 `npm view <包> version`，向 npm（或用户 npm 配置里的 registry）查询，Antigravity 读发布清单；查到比当前新的版本时，**不需要用户确认，直接安装并切换**，这扩大了信任边界，见 [ADR：自动接受并安装运行组件的新版本](../decisions/20261223-agent_runtimes.md#on_demand)和[自动检查与升级](../architecture/20261031-runtimes.md#update_check)。
- 自动接受的代价由以下限制控制：安装仍带 `--ignore-scripts`，只执行运行组件进程本身；每个版本装在自己的目录，切换前的版本保留，用户可以从「历史版本」切回并固定（固定后不再自动升级），坏版本不会删掉能用的旧版本；安装和升级的版本、命令和输出记在 `~/.janus/logs/runtimes/<id>.log`。Janus 不校验包的签名，也不做安装后的启动探测或自动回滚，坏版本要由用户切回。
- 来源写在代码中，应用和接口不能指定其他来源。
- Pi 的运行组件版本锁定在代码里（[锁定版本的运行组件](../architecture/20261031-runtimes.md#catalog)），不自动检查 npm 上的新版本，也不能切换；只在 Janus 升级、锁定的版本变了时安装新的组合。

<a id="pi_runtime"></a>
## Pi 的启动方式

Pi 扩大了信任边界，见 [ADR：加入 Pi 作为第三种内置 Agent](../decisions/20261223-agent_runtimes.md#pi)：

- **新的下载来源**：npm 上的 `pi-acp`（MIT）和 `@earendil-works/pi-coding-agent`（MIT），版本锁定，安装同样带 `--ignore-scripts`。
- **Janus 自己的启动器和扩展**：`backend/crates/janus-assets/pi/` 中的 `janus-pi`、`janus-pi.mjs`、`janus-pi-ext.mjs` 和 `janus-pi-gateway.mjs` 编译进 Janus，安装时写进 Pi 的版本目录，由 `pi-acp` 经 `PI_ACP_PI_COMMAND` 运行。它们只读启动环境里的 `JANUS_PI_LAUNCH`（会话的开场：MCP 服务器、Skill 和系统提示）、`JANUS_PI_PROVIDER`（自定义 API）和找 Node 用的 `JANUS_NODE`，不读写文件。唯一的网络访问是自定义 API 的模型列表：在 Pi 进程里请求用户填的 Base URL，带用户填的 Key，和 Pi 之后的模型请求是同一个地址、同一个 Key，见 [Pi 的自定义 API](../interfaces/20261031-acp_integration.md#pi_gateway)。Janus 服务本身不访问这个地址。
- **看板令牌和自定义 API 的 Key 在启动环境里**：会话的 MCP 服务器（看板和 `janus-tools` 的地址，地址里带这个会话的令牌）和自定义 API 的 Key 放在 `pi-acp` 和启动器进程的启动环境中，同一用户的其他进程可以读到。启动器在 Pi 启动前删除这两个变量，Pi 和它运行的命令看不到；令牌和 Key 不进命令行参数和文件，令牌也不进模型请求。这是明确接受的风险。
- **仓库里的 Pi 配置不加载**：启动器总带 `--no-approve`，工作目录里 `.pi` 的扩展、设置、MCP 服务器和 Skill 不加载；`AGENTS.md` 这类上下文文件照常读取。隔离 HOME 里默认没有用户的 `~/.pi`，见[本机环境](20261031-security.md#host_env)。
- **没有审批**：Pi 没有权限模式，命令和改文件都不经确认，和 Codex、Claude Code 的默认模式一样不受限，但没有可以改选的模式。需要审批的工作用 Codex、Claude Code、Antigravity 或 Grok，并给它选一个会询问的模式。
- **`pi-acp` 自己运行的命令**：`PATH` 里有 `pi` 时，`pi-acp` 在会话开始时运行 `pi --version` 和 `npm view` 查询更新，结果只进它的启动信息，Janus 丢掉这段文字。

<a id="opencode_antigravity"></a>
## OpenCode 和 Antigravity 的启动方式

两种 Agent 扩大了信任边界，见 [ADR：加入 OpenCode 和 Antigravity](../decisions/20261223-agent_runtimes.md#own_programs)：

- **新的下载来源**：OpenCode 来自 npm 的 `@opencode/cli`（MIT），原生程序在按平台分的可选依赖里，安装同样带 `--ignore-scripts`。Antigravity 的 `agy` 不是开源软件，来自 Google 的发布服务器：Janus 读 Google 自动更新服务上的发布清单，从 `storage.googleapis.com` 下载压缩包，整个文件的 SHA-512 与清单一致才解开，只取出程序本身。清单和压缩包来自同一方，校验只防传输损坏和半截文件，不防发布方本身。官方安装脚本（会改 shell 配置）不执行。地址写在代码里，见[从发布服务器下载的运行组件](../architecture/20261031-runtimes.md#catalog)。
- **自动更新交给 Janus**：Janus 启动它们时设 `OPENCODE_DISABLE_AUTOUPDATE=1` 和 `AGY_CLI_DISABLE_AUTO_UPDATE=1`，它们不替换版本目录里的程序；新版本照[运行组件安装](#adapter_install)的规则自动安装。
- **共用本机的 Google 登录**：Antigravity Agent 用的是这台 Mac 上 `agy` 在钥匙串里的 Google 登录，所有 Antigravity Agent 共用一个账号，用量记在这个账号上。在应用里可以登录或换这个账号，要先确认，见[登录账号](20261031-security.md#account_login)。Janus 不读这份凭据，见[本机环境](20261031-security.md#host_env)。
- **OpenCode 的系统层文件**：OpenCode 的指令只接受文件路径，Janus 把会话的系统层（Janus 的说明和用户的长期要求）写进 Agent 临时目录 `~/.janus/tmp/agents/<id>/janus-opencode/`，经进程环境变量 `OPENCODE_CONFIG_CONTENT` 引用，不写进 Agent 的配置目录；临时目录在每次启动 Janus 时清空。见 [OpenCode 的启动](../interfaces/20261031-acp_integration.md#opencode_launch)。
- **Janus 自己工具的请求直接放行**：Antigravity 选了会询问的权限模式时，调用 MCP 工具前也请求批准。请求的是看板工具或 `find_tools` 时 Janus 直接允许一次，资源库的其他工具照常问用户，见[用户请求的回复](../interfaces/20261031-acp_integration.md#user_request_replies)。`agy` 把会话里 MCP 工具的说明缓存在它的配置目录（`antigravity-cli/mcp/`），里面没有地址和令牌。
- **权限**：OpenCode 默认允许全部工具（读 `.env` 一类的文件除外），没有更细的权限模式，和 Codex、Claude Code 的默认模式一样不受限。Antigravity 默认也不受限：没有选权限模式的数字员工和直接用 Agent 的对话，以 `--dangerously-skip-permissions` 启动，不经确认就能修改任意文件、执行命令、访问网络和调用资源库的工具。选了 Default、Accept edits 或 Auto 的不带这个参数，恢复会话和值班再次开工也不带；打开着的会话不能在两者之间切换。需要审批时在数字员工的「权限」里改选。见 [ADR：Antigravity 默认不请求批准](../decisions/20261223-antigravity_skips_permissions.md)。

<a id="grok"></a>
## Grok 的启动方式

Grok 扩大了信任边界，见 [ADR：重新加入 Grok](../decisions/20261223-agent_runtimes.md#own_programs)：

- **Janus 解压并运行 xAI 的程序**：来源是 npm 的 `@xai-official/grok`（Apache-2.0），本平台的包里是 brotli 压缩的程序。Janus 不执行包的安装脚本（它会写 `~/.grok/bin` 和 shell 配置），用自己的 Node 解压到版本目录，`codesign --verify --strict` 确认签名属于 X.AI Corporation 的 Developer ID（团队 `5Y6N3AJ54S`）后才保留。官方不公布校验值，签名能发现传输损坏和被替换的程序，不能发现发布方本身的问题。见 [npm 里压缩的程序](../architecture/20261031-runtimes.md#catalog)。
- **自动更新交给 Janus**：启动时设 `GROK_DISABLE_AUTOUPDATER=1` 并带 `--no-auto-update`；带 `--no-leader`，每个 Agent 的进程只服务自己的会话，不连到别的 Grok 进程。
- **配置和登录在隔离目录**：`GROK_HOME` 指向 Agent 自己的配置目录，`auth.json`（复制来的或[在应用里登录](20261031-security.md#account_login)的）、会话和缓存都在里面；隔离 HOME 里默认没有用户的 `~/.grok`。复制本机配置时，自定义模型的 Key 随 `config.toml` 进入这个目录，见[复制本机配置](20261031-security.md#local_config_import)。
- **默认不询问，也不问用户问题**：每个会话默认以 `_meta.yoloMode` 运行（工具调用不询问），和 Codex、Claude Code 的默认模式一样不受限；数字员工可以改成 Ask 或 Auto-review，见[会话控制项与权限模式](../domains/20261031-agents_and_employees.md#permission_modes)。它问用户问题的工具用 `_meta.askUserQuestion: false` 关掉。
- **项目的文件夹信任**：没有终端时 Grok 默认不信任带 `AGENTS.md`、`.grok/` 等文件的项目，会跳过其中的指令、Skill 和 MCP。Janus 设 `GROK_FOLDER_TRUST=0`，项目自己的配置和其他 Agent 一样生效。
- **兼容目录**：Grok 默认读 `~/.claude`、`~/.cursor`、`~/.agents` 中的 Skill、MCP 和指令。`~/.claude` 和 `~/.agents` 默认在「不带给 Agent 的路径」里，用户移出去时 Grok 会用上，其中 `~/.claude/settings.json` 的 `permissions.defaultMode` 为 `auto` 时，选了 Ask 的会话也不再询问；`~/.cursor` 始终不链接进 Grok 的隔离 HOME，见[各 Agent 在本机的位置](20261031-security.md#agent_paths)。

<a id="computer_use"></a>
## Codex 操作电脑

每个 Codex 的 Agent 默认带着 OpenAI 的程序 Codex Computer Use，这扩大了信任边界，见 [ADR：Codex 的 Agent 默认能操作电脑](../decisions/20261223-agent_runtimes.md#computer_use)：

- **能做什么**：列出这台 Mac 上的应用，读窗口的内容和截图，点击、滚动、拖动、输入文字和按键。经它能碰到的东西和坐在电脑前的用户一样多，不受 Agent 的隔离目录和工作目录限制。官方文档写明它不操作终端应用和 ChatGPT 自己，也不替用户通过管理员认证和系统的安全提示。
- **谁有**：Codex 的 Agent 开的对话、值班，以及任务里的负责人和协作者。项目记忆的整理和配置检查没有，其他种类的 Agent 没有。
- **新的下载来源**：`https://persistent.oaistatic.com/codex-app-prod/`，ChatGPT 桌面应用的更新源，只取其中这个程序。压缩包的地址必须在同一个目录下，两处都不跟随重定向。请求不带用户的信息。下载在后台进行，新版本不需要用户确认就安装，和[运行组件](#adapter_install)一样。
- **核对什么**：`codesign` 确认程序和它里面的代码完整，签名属于 OpenAI 的 Developer ID（团队 `2DC432GLL2`），标识是 `com.openai.sky.CUAService`（客户端是 `com.openai.sky.CUAService.cli`），并且经过 Apple 公证。下载后核对一次，放进每个 Agent 之前再核对一次；不符就删掉，不使用。更新源的整包签名没有核对，因为只取了其中一段。签名和公证能发现被替换或损坏的程序，不能发现发布方本身的问题。
- **两道系统权限**：macOS 要用户给「Codex Computer Use」打开「屏幕录制」和「辅助功能」，它才能用。给过一次，这台 Mac 上所有签名相同的副本都有，包括用户自己装的 ChatGPT 里的那一份；反过来，用户以前给 ChatGPT 开过，Janus 的 Codex 就直接能用。Janus 不代替用户授权，也不读系统的授权记录。
- **没有防住的**：
  - Codex 的「完全访问」是默认的权限模式，这时它操作应用前**不会逐个询问**。想先问的，把数字员工或对话的权限换成会询问的模式。无人值守的值班也一样。
  - 屏幕上的内容会进入模型，里面的文字可能是别人写给 Agent 的指令。
  - 程序的「始终允许」记在它自己的用户级目录里，对 Janus 和用户自己的 Codex 都生效，不在 Janus 里显示和撤回。
  - 后台服务整台 Mac 只有一个，和用户自己的 Codex 共用。两边同时操作同一个应用时，界面变了以后用旧的元素编号会点到别的按钮，程序不报错。
  - 放进 Agent 目录之后，启动会话时不再核对签名：能改那个目录的进程已经有用户的全部权限。
- **不改变的**：不读也不改用户的 `~/.codex`；不写进任何 Agent 的配置文件；程序原样使用。

<a id="test_npm"></a>
## 测试用的 npm 包

[Artifact 页面测试](20261206-e2e_tests.md#browser_e2e)（`backend/e2e/browser/`）用 Playwright 驱动浏览器，它的 npm 包是一个下载来源，只在开发机上跑测试时下载：

- 依赖和版本锁在 `backend/e2e/browser/package-lock.json`，lockfile 带每个包的 `resolved` 地址和 `integrity` 哈希，`npm ci` 按它安装，哈希对不上就失败。新增依赖要能说明为什么需要，并选发布满两周的版本。
- 安装带 `--ignore-scripts`，不执行包的安装和生命周期脚本；Playwright 不下载浏览器，用[虚拟机](#test_vm)里写死版本的 Chrome，`--this-mac` 时用本机已装的。
- 这些包不进 `janus` 二进制和安装包，构建和发布都不用它们，用户机器上不安装。
- 信任边界与在开发机上执行 `npm ci` 相同：被篡改的新版本进不来（版本和哈希都锁定），已锁定版本本身的问题要靠升级前审查。

<a id="test_vm"></a>
## 测试用的虚拟机

有页面操作的端到端测试在一台 macOS 虚拟机里跑（[端到端测试的虚拟机](20261223-e2e_vm.md)、[ADR](../decisions/20261223-e2e_in_vm.md)）。它只在开发机上用，不进 `janus` 二进制和安装包，用户的机器上没有。

- **来源**：四样东西都在 `backend/e2e/vm_setup.py` 里写死版本和 SHA-256，核对不上就删掉并停下，不用 `latest`。

  | 东西 | 从哪里来 | 核对 |
  | --- | --- | --- |
  | Tart（运行虚拟机的程序） | `github.com/openai/tart` 的发布包 | SHA-256，再由 macOS 核对开发者签名和公证（`spctl`） |
  | macOS 镜像 `cirruslabs/macos-golden-gate-vanilla` | `ghcr.io`，第三方制作 | 按摘要取镜像的清单，每一层核对 SHA-256，Tart 导入时再核对一遍 |
  | Node.js | `nodejs.org`，和 `Janus.app` 内置的同一个版本 | SHA-256 |
  | Chrome for Testing | Google 的 `storage.googleapis.com/chrome-for-testing-public`，不会自己更新 | SHA-256 |

  Git 和 Python 从本机的命令行工具复制进去，不另外下载。
- **以谁的身份运行**：Tart 以维护者自己的账户运行，不用管理员权限，也不装系统组件；都放在 `~/.local/share/janus-e2e-vm/`，不改用户的配置。镜像里的程序只在虚拟机里运行。
- **虚拟机里有什么**：检出的文件（Git 跟踪的和没有被忽略的）、构建出的服务和应用、浏览器测试的 npm 包和替身 Agent。**账号、密钥、钥匙串、`~/.janus` 和各 Agent 的配置都不放进去**，要用真实 Agent 的 `--real` 场景因此留在本机。`.gitignore` 忽略的文件（如 `.env`）不会传进去；新建又没有忽略的文件会，所以密钥不要放在检出目录里。
- **虚拟机够得着什么**：没有共享目录、剪贴板、声音和 USB，文件只经 SSH 传进和取出。取出时由 `tar` 解包，写不到目标目录之外。网络是默认的 NAT：虚拟机能访问外网，局域网里的其他机器连不到它。NAT 不挡虚拟机访问本机和局域网，本机监听在所有网卡上的服务它连得到，这是接受的风险：里面跑的是我们自己的代码和写死版本的镜像。
- **谁能进虚拟机**：镜像的用户名和密码是公开的 `admin`。准备时换成只认密钥登录，密钥为这台 Mac 单独生成，放在 `~/.local/share/janus-e2e-vm/ssh/`；连接时核对虚拟机的主机密钥。准备过程中有几十秒仍能用公开的密码登录，那时只有本机连得到它。
- **留下多久**：每次运行用一个克隆，结束后删掉，测试里发生的事不会带到下一次。基础镜像做好后不再改动。
- **剩下的风险**：镜像由第三方制作，并且关掉了 Gatekeeper。摘要保证每次用的是同一份，不能证明里面没有问题。它能影响的是测试结果和一台没有密钥的虚拟机。取回的报告和截图是虚拟机里的程序写的，按数据看待，不执行。

<a id="app_updates"></a>
## 应用更新的来源

- 更新只来自 Info.plist 中 `JanusUpdateRepo` 指定的 GitHub 仓库的发布（只有 CI 带版本号打包的发布写入它，本地打包不写，不会更新自己）：稳定版渠道取 GitHub 的最新 Release，测试版渠道取最新的预发布，两个渠道互不更新，见[发布渠道](20261101-ci_release.md#channels)。通过 HTTPS 下载，每个部分都核对 `update.json` 中的 SHA-256。
- 当前应用用固定证书签名时，新版本必须满足当前应用的指定要求（同一个 bundle ID、同一张证书），否则拒绝安装。这挡住了被篡改的 Release 附件；能签出被接受的更新的只有持有签名证书的人，证书的 `.p12` 和 Actions secrets 要妥善保管。
- 发布用固定证书签名，私钥只在生成它的机器的 `~/.config/janus/signing/` 和仓库的 Actions secrets 中，不在 Janus home。当前应用是 ad-hoc 签名（2026.11.18.5 之前的发布）时没有签名者可以要求，只依靠 HTTPS 和 SHA-256，信任程度与手动下载 DMG 相同；更新到固定证书签名的版本之后，只接受同一张证书签名的版本。
- 替换脚本只移动应用包、打开新应用，不使用管理员权限；应用所在目录不可写时放弃更新。
- 自动更新（默认打开，「设置 › 关于 › 更新」可以关掉）不经用户点击就安装新版本，安装前的来源、SHA-256 和签名者校验与手动更新完全相同，没通过就不装；它只在没有任务和对话在进行时重开应用，不打断进行中的工作。信任的仍是持有签名证书的人：证书泄露时，攻击者签出的版本在打开自动更新的机器上会被自动装上，而不是等用户点击，这是明确接受的风险，见 [ADR：自动更新](../decisions/20261123-automatic_updates.md)。

<a id="local_runner"></a>
## 本机运行器

维护者的 Mac 上常驻一个 GitHub Actions 自托管运行器（标签 `janus-local`），CI 和 Release 的所有任务都只排在它上面，不用 GitHub 托管的运行器，见 [CI 与发布：本机运行器](20261101-ci_release.md#local_runner)、[ADR：本机运行器](../decisions/20261124-local_runner_fallback.md)和 [ADR：只用本机运行器](../decisions/20261219-local_runner_only.md)。这只涉及维护者的机器，使用 Janus 的人不受影响。

- 运行器以维护者自己的账户执行工作流，能读写这个账户能读写的一切，任务里还带着仓库的 Actions secrets（签名证书）。所以能让任务跑到它上面的人，等于能在这台机器上运行任意代码。
- 推送到 `main`、`rc/` 分支和标签的只有维护者（测试版在 `rc/` 分支上打标签，推送这些分支同样会跑 CI，见[发布渠道](20261101-ci_release.md#channels)）。工作流只由推送和手动运行（`workflow_dispatch`）触发，Pull Request 不触发任何工作流，Dependabot 的也一样：在本机跑 Pull Request 等于在维护者的机器上执行别人的代码，合并前由维护者在本机自己验证。
- 仓库是公开的，Pull Request 可以改工作流文件，自己加上 `pull_request` 触发，再把任务指向自托管运行器。挡住它的是仓库设置：外部贡献者的工作流一律先审批（`all_external_contributors`），不批准就不会运行。**Agent 不批准外部贡献者的工作流运行**，也不把这项设置改松；需要运行外部 PR 的检查时，由人看过它对 `.github/` 的改动再决定。这是明确接受的风险：一次误批准就是在维护者的机器上执行别人的代码。
- 工作流的 `GITHUB_TOKEN` 不起也不取消运行：CI 只有 `contents: read`；Release 有 `contents: write`（创建 GitHub Release）和 `actions: read`（读这个提交的 CI 结论）。
- 运行器从 `github.com/actions/runner` 的发布页下载，锁定版本并核对发布说明里的 SHA-256；它之后会自己更新（GitHub 要求运行器保持较新的版本）。
- 签名步骤在本机会新建临时钥匙串并改用户的钥匙串搜索列表，工作流的最后一步恢复列表并删除临时钥匙串。证书的 `.p12` 本来就在这台机器的 `~/.config/janus/signing/`，没有多出存放位置。
- 公开的任务日志带着运行器的工作目录，所以它装在 `/Users/Shared/janus-actions-runner`，路径里没有用户名；工具报错时打印的其他路径（例如 `~/.cargo`）仍可能出现在日志里。

<a id="model_prices"></a>
## 模型价格的来源

- 价格只来自 `https://models.dev/api.json`，来源写在代码中（`backend/crates/janus-agents/src/usage/prices.rs`），接口不能指定其他地址。
- 下载用后端的 HTTP 客户端（`reqwest`），只允许 HTTPS（重定向也只能去 HTTPS 地址）、TLS 1.2 以上，限时 120 秒、限 64 MB；代理取进程的环境变量和 macOS 的系统设置，证书用系统的信任库。内容只当 JSON 数据解析，不执行任何部分；每个价格必须是非负的有限数。
- 解析后的表写到 `~/.janus/cache/prices.json`，整体替换；下载或解析失败时保留原来的表。
- 价格只用于时间段用量里的估算，标明仅供参考；不写进事件，不影响调度、交付或 Agent 的会话。被篡改的价格最多让估算不对。
- 同一份数据里每个模型的思考信息（`reasoning`、`reasoning_options`）也存进这张表，用来列出管家的模型支持哪些思考级别，前提是模型服务自己的模型列表没写；按它请模型思考。被篡改的条目最多让管家按错的级别请模型思考，设置里写明级别来自 models.dev，用户可以改选，见 [ADR：管家的思考级别先按模型服务的模型列表，再按 models.dev](../decisions/20261215-steward_thinking_levels_sources.md)。决策见 [ADR：按 models.dev 的价格估算用量](../decisions/20261115-model_prices.md) 和 [ADR：模型价格改用后端已有的 HTTP 客户端下载](../decisions/20261202-prices_over_reqwest.md)。

<a id="project_clone"></a>
## 克隆用户的仓库

用户新建项目时可以填一个 Git 仓库，Janus 把它克隆到用户选的文件夹下。决策见 [ADR：新建项目时 Janus 可以建文件夹、克隆仓库](../decisions/20261222-new_project_folders.md)，行为见[新项目的文件夹从哪里来](../domains/20261031-agents_and_employees.md#project_from)。

- **只认 https 和 SSH**（`git::address`，和[管家的 Wiki 同步](20261206-security_steward.md#steward_wiki_remote)同一份检查）：不接受 `http://`、`file:`、本机路径、`ext::`、以 `-` 开头的地址或主机，也不接受空白和控制字符。运行时另设 `GIT_ALLOW_PROTOCOL=https:ssh`，它盖过用户 Git 配置里的 `protocol.*`，所以地址改写（`insteadOf`）和重定向也走不到别的传输上。地址放在 `--` 之后。本机文件夹只在 `JANUS_LOCAL_REMOTES=1`（测试用）时放开。
- **凭据**：带用户名或密码的 https 地址和带密码的 SSH 地址直接拒绝，拒绝的原因里不重复地址。登录用这台 Mac 上 Git 已有的凭据助手和 SSH 密钥，不能提示输入（`GIT_TERMINAL_PROMPT=0`，SSH 用 `BatchMode=yes`）。Git 的报错存进数据库并显示给用户之前，去掉其中地址里的用户名和密码（用户的 `insteadOf` 可能写了令牌），最多 400 字。
- **不执行仓库里的东西**：关掉钩子（`core.hooksPath=/dev/null`），不拉子模块。用户 Git 配置里的过滤器照常运行，装了 Git LFS 时会从仓库指定的 LFS 服务器下载大文件，和用户自己克隆一样。仓库的内容之后由 Agent 读取和运行，这和用户选一个已有的文件夹相同。
- **只写自己建的文件夹**：克隆在目标旁边由 Janus 新建的 `.<名字>.janus-<id>` 里进行，成功后改名到目标；目标有文件时改名会失败，不会覆盖。没成功、取消、超过 30 分钟，或服务退出后再启动时，只删这一个文件夹。
- **结束 Git**：Git 在自己的进程组里运行，取消和超时时整组结束，包括它启动的 ssh 和下载程序。服务突然退出时 Git 可能还会写一会儿，下次启动时一起删掉。
