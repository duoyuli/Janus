# 安全边界：外部来源

Janus 从外面取来、在用户或维护者的机器上运行的东西：从哪里来，怎样校验，谁来更新。加一个来源，或放宽一处校验，都是扩大信任边界，先写决策。只在开发机上用的（测试的依赖和虚拟机）另有[一篇](20261228-security_dev_tools.md)，别的边界见[安全边界](20261031-security.md)。为什么这样定，见决策：[支持哪些 Agent，程序从哪来](../decisions/20261223-agent_runtimes.md)、[怎样发布和更新](../decisions/20261223-releases.md)、[在哪台机器上发布，密钥交给谁](../decisions/20261228-release_machines.md)、[应用测试和有页面操作的端到端测试在虚拟机里跑](../decisions/20261223-e2e_in_vm.md)。

共同的规则：

- 地址写在代码里，接口不能指定别的；用户填的只有要克隆的仓库、[Wiki 同步](20261206-security_steward.md#steward_wiki_remote)的仓库、资源库、模型服务，和自己加给管家的 [MCP 连接器](20261206-security_steward.md#steward_connectors)的地址。
- 不运行包和官方的安装脚本：它们会改用户的 shell 配置和目录。
- 校验值和文件来自同一方时，只能发现传输损坏和被替换的文件，发现不了发布方本身的问题。**明确接受**。

<a id="adapter_install"></a>
## 运行组件

| 组件 | 来源 | 校验 | 更新 |
| --- | --- | --- | --- |
| Codex、Claude Code、OpenCode | npm | npm 自己的 | 自动 |
| Pi | npm，版本锁定在代码里 | npm 自己的 | 随 Janus |
| Grok | npm 包里压缩的程序 | `codesign`，xAI 的团队（[`XAI_TEAM`](../../backend/crates/janus-agents/src/kinds/grok.rs)） | 自动 |
| Antigravity | Google 的发布服务器 | SHA-512（[`release.rs`](../../backend/crates/janus-agents/src/runtimes/release.rs)） | 自动 |
| 管家的 sidecar（pi SDK） | npm，每个包的版本锁定在 [`package-lock.json`](../../backend/crates/janus-assets/sidecar/package-lock.json) | npm 按锁定文件里的哈希 | 随 Janus |

- **自动更新不问用户**：有新版本就装上并切换。**明确接受**：信任边界和用户手动 `npm install` 最新版相同，被篡改的新版本会直接装上。各 Agent 自带的更新都关掉，只由 Janus 换版本。
- 安装在 Janus 自己的环境里跑（`PATH`、npm 配置、代理），不是 Agent 的隔离环境。
- **Pi 没有权限模式**，一切不经确认，不能换模式。仓库里 `.pi` 的扩展和设置不加载。**明确接受**：会话令牌和自定义 API 的 Key 在 `pi-acp` 和启动器的环境变量里，同一用户的其他进程读得到；启动器在 Pi 启动前去掉它们（[`janus-pi.mjs`](../../backend/crates/janus-assets/pi/janus-pi.mjs)）。
- **Grok 会读别家的配置**：用户把 `~/.claude` 移出「不带的路径」后，那里的 `permissions.defaultMode` 为 `auto` 时，选了 Ask 的会话也不再询问。项目自己的 Grok 配置照常生效，不问文件夹是否可信。
- **OpenCode 默认不经确认就能用全部工具**，只有读 `.env` 一类的文件会问，没有会询问的模式；要每次都问，在项目的 `opencode.json` 里设 `permission`。它的系统层写在 Agent 的临时目录里，不进配置目录。
- Claude Code 和 Antigravity 会询问时，只有 Janus 的看板工具和 `find_tools` 不问。

<a id="page_libraries"></a>
## 页面用的库

Agent 发布的页面能加载 Janus 带着的库和字体（[为什么带](../decisions/20261223-artifacts.md#page_kit)）。编在程序里，用户的电脑不下载。

- 由维护者运行 [`build.mjs`](../../backend/crates/janus-artifact-kit/libs/build.mjs) 从 npm 取，每个包写死版本和 SHA-512，对不上就停；不运行包里的脚本。换版本前先看改动，发布满两周再换。
- 只在页面的沙箱里运行，最坏和 Agent 写的脚本一样：能改这一页、能联网，碰不到 Janus。应用[画图](20261206-security_network.md#diagrams)也用。
- **Markdown 按不可信的文字处理**：Marked 放过 HTML 标签和 `javascript:` 链接，带着的这份拦下，测试在 [`marked.test.mjs`](../../backend/crates/janus-artifact-kit/libs/marked.test.mjs)。页面写渲染函数时由页面负责。
- 许可证在 [`LICENSES.txt`](../../backend/crates/janus-artifact-kit/libs/LICENSES.txt)，由它生成。

<a id="computer_use"></a>
## Codex 操作电脑

每个 Codex 的 Agent 默认带着 OpenAI 操作电脑的程序，能看见和操作这台电脑上的应用，不受隔离目录和工作目录限制。项目记忆的整理没有它。

- 来自 ChatGPT 桌面应用的更新源，不跟随重定向（[`OFFICIAL`](../../backend/crates/janus-agents/src/computer_use/feed.rs)）。
- **明确接受**：
  - 许可没有写明可以这样接入，[用户知情后接受](../decisions/20261223-agent_runtimes.md#computer_use)。只给 Codex，只由用户的电脑从 OpenAI 下载，不随 Janus 分发。
  - Codex 默认的「完全访问」下，操作应用前不逐个询问，值班也一样；要先问就换权限模式。
  - 屏幕上的文字会进模型，可能是别人写给 Agent 的指令。
  - 几个会话或用户自己的 Codex 同时操作时，可能点错。

**macOS**

- 自动更新。下载后和放进每个 Agent 之前，都核对完整性、OpenAI 的签名和 Apple 公证（[`verified`](../../backend/crates/janus-agents/src/computer_use/mod.rs)）。
- 要用户给它「屏幕录制」和「辅助功能」。授权按签名认，用户给过 ChatGPT 的，这里直接能用，反过来也一样。
- **明确接受**：「始终允许」记在它自己的用户级目录里，对用户自己的 Codex 也生效，Janus 里看不到也撤不回；开会话时不再核对签名，能改那个目录的进程已经有用户的全部权限。

<a id="computer_use_windows"></a>
**Windows**：Janus 自己起 MCP 服务（[`relay`](../../backend/crates/janus-agents/src/computer_use/relay/mod.rs)），转给那个程序，[为什么](../decisions/20261223-agent_runtimes.md#computer_use_windows)。

- **只运行写在代码里的那一份**（[`pinned.rs`](../../backend/crates/janus-agents/src/computer_use/pinned.rs)）：文件名、SHA-256、Windows 认可的签名、证书里 OpenAI 的标识都要对上。下载后、放进每个 Agent 之前和每次启动之前都核对。标识是微软给签名者的固定编号，证书本身几天一换，不能用来认。
- **Janus 不替用户同意。** 程序每次要碰一个应用时，都把它的请求原样交给 Codex，由权限模式决定放行、询问还是拒绝。用户选了「本次会话允许」才在这个会话里不再问同一个应用。没有「始终允许」。
- **按 Esc 就停到这一轮结束。** 每个请求带着 Codex 的会话和轮次编号；没有编号的请求不转。
- **只写隔离目录。** 没有 `CODEX_HOME` 时程序会改用户自己的 `~/.codex`，所以缺了就不启动。
- 终端由程序自己拒绝。浏览器里的网页要先向 ChatGPT 查过才能看，没登录 ChatGPT 的 Agent 看不了，Janus 不绕过。
- **明确接受**：操作时占用用户的鼠标和前台窗口；锁屏后仍能看到窗口里的内容，只是不能操作。

<a id="app_updates"></a>
## 应用更新

- 只从写在应用里的 GitHub 仓库取，两个渠道互不更新。每个部分核对 SHA-256，新版本还必须满足当前应用的签名要求（同一个 bundle ID、同一张证书），否则不装（[`Updater`](../../frontend/macos/Sources/JanusPlatform/Updater.swift)）。能签出更新的只有持有证书的人。
- 不用管理员权限。本地打包的应用不写更新来源，不会更新自己；ad-hoc 签名的没有签名者可以核对，只靠 HTTPS 和 SHA-256。
- **明确接受**：自动更新默认打开，证书泄露时，攻击者签的版本会被自动装上。私钥只在维护者的机器和 GitHub 的 secrets 里，工作流里只有[签名的任务](#hosted_runner)拿得到。

<a id="windows_updates"></a>
**Windows**：同样只从写在应用里的仓库取，两个渠道互不更新（[`Releases`](../../frontend/windows/src/Janus.Platform/Releases.cs)）。换文件的是随应用装上的 Velopack 更新程序，它自己也随更新替换。

- **先验签，再读更新清单。** 清单写着每个文件的版本、大小和 SHA-256，签名要对得上应用里两把公钥（在用、备用）中的一把（[`UpdateKeys`](../../frontend/windows/src/Janus.Platform/UpdateKeys.cs)），版本要和标签一致，否则不下载，旧版照常用。只拿到发布令牌的人发不出能装上的版本，也不能拿旧版冒充。
- **在用的私钥由 GitHub 保管**，在 [`release` 环境](#hosted_runner)里，只给签名那一步，从标准输入交给 `openssl`，不写成文件。维护者的 Mac 上留着一份（`~/.config/janus/signing/`，只有本人可读），[从这台 Mac 发 Windows 版](../decisions/20261228-release_machines.md#windows_from_the_mac)时用它签，不进打包的虚拟机。**备用的只在那台 Mac 上**：GitHub 那边泄露时换它签。签之前核对文件和公钥，应用要带正式公钥（[`update_signing.py`](../../frontend/windows/scripts/update_signing.py)）。
- 公钥打包时编进应用，启动后换不掉；测试另打带临时钥匙的包。
- **明确接受**：[私钥交给 GitHub](../decisions/20261228-release_machines.md#windows_update_signature)，能推送 `v*` 标签的人就能签出应用会接受的更新；打包的托管机器或虚拟机被攻破，照样会签；本机的其他程序读得到私钥；更新说明不在签名里；差分合成的新包不再核对。

<a id="model_prices"></a>
## 模型价格

只来自 `models.dev`（[`SOURCE`](../../backend/crates/janus-agents/src/usage/prices.rs)），走 HTTPS，限大小，只当数据解析。被篡改时最多让用量的估算和管家的思考级别不对，不影响调度和交付。

<a id="project_clone"></a>
## 克隆用户的仓库

新建项目时克隆，和管家的 Wiki 同步用同一套检查。

- 只接受 https 和 SSH 地址，带密码的直接拒绝（[`address`](../../backend/crates/janus-base/src/git/remote.rs)）；Git 的配置改写和重定向也走不到别的传输上。登录用用户已有的凭据助手和 SSH 密钥，不弹出输入；报错里的凭据先去掉再保存。
- 不跑钩子，不拉子模块，只写自己新建的文件夹，失败时只删它（[`clone`](../../backend/crates/janus-base/src/git/remote.rs)）。**明确接受**：用户的过滤器和 LFS 照常运行，和自己克隆一样。

<a id="local_runner"></a>
## 维护者的 Mac 不接工作流的任务

维护者的 Mac 上有签名的证书和私钥。仓库是公开的，那里有一个运行器，能让任务跑上去的人就能执行任意代码。所以**不给仓库登记自己的运行器**，工作流只用托管的机器，由 Windows 应用的源码测试检查。

- 工作流只由推送、手动运行和定时触发，能推送的只有维护者。Pull Request 不触发，Dependabot 的也一样；合并前由维护者在本机验证，运行之前先看它改了什么。
- Pull Request 能自己给工作流加上触发，挡住它的是仓库设置「外部贡献者的工作流先审批」。**不批准，也不放松这项设置。**

<a id="hosted_runner"></a>
## GitHub 托管的机器

[`release.yml`](../../.github/workflows/release.yml) 和 [`release-windows.yml`](../../.github/workflows/release-windows.yml) 在 GitHub 的机器上打包、签名和发布，推送后的检查（[`ci.yml`](../../.github/workflows/ci.yml)）和 Windows 的验收（[`windows-acceptance.yml`](../../.github/workflows/windows-acceptance.yml)）也在那里。那些机器不归我们管：

- **能签名、能发布的任务都在 `release` 环境里。** 环境只让 `v*` 标签进，分支和手动运行拿不到里面的密钥。这些任务只运行仓库自己的脚本和 GitHub 官方的 action，不编译，也不用第三方的 action；签名的密钥只给签名那一步。
- **编译的任务只读仓库。** 它们会运行第三方依赖的构建脚本，所以只在编译正式包的那一步拿到管家登录 GitHub 用的密钥，它本来就随安装包公开，[为什么](../decisions/20261228-release_machines.md#windows_secret)。编译的机器被攻破时，偷不走签名的密钥，也写不了仓库，但能让我们给它改过的程序签名。
- **别的工作流没有密钥，也不能写仓库**，[查提交测过没有](20261101-ci_release.md#carried)的任务另外能读运行记录和缓存的名字。测试只用替身，验收试的安装包用当次生成的临时钥匙。再加密钥先写决策。
- 签名和发布只收同一次运行打的包。附件任何人都能下载，里面只有公开的代码编出来的程序和测试编的内容。
- **缓存只放依赖，发布不用。** 第三方 crate 的源码包和编译结果下一轮 CI 直接用，不重新核对；写进去的只有推到 `main` 的运行。发布的工作流不读缓存，也不取别的运行的附件，由源码测试检查。
- **Pull Request 不触发任何工作流**，也同样不批准外部贡献者的工作流。
- 日志是公开的：不打印环境变量和密钥，测试里不写真实的账号和路径。
- **明确接受**：
  - Mac 的签名证书和 Windows 在用的更新私钥由 GitHub 保管。GitHub 被攻破，或能推送 `v*` 标签的令牌泄露，对方就能让已装的应用装上他的程序。
  - 镜像里的编译器、Git、Node.js 和 Python 由 GitHub 提供和更新，Rust 由 `rustup` 按写定的版本下载，都不另外校验，发布用的包也由它们编出来。GitHub 官方的 action 按大版本引用，不钉死提交。

<a id="nuget"></a>
## Windows 应用的 NuGet 包

编进应用的有 .NET 和 Windows App SDK（都来自微软），读 Markdown 的 Markdig，以及安装和更新用的 [Velopack](#windows_package)，后两个没有依赖；测试用 xUnit。

- 只从 `nuget.org` 取（[`nuget.config`](../../frontend/windows/nuget.config)），版本写在 [`Directory.Packages.props`](../../frontend/windows/Directory.Packages.props)，选发布满两周的。每个项目的锁定文件记着直接和间接依赖的哈希，CI 里对不上就停。
- **明确接受**：包能在构建时运行自己的程序，被篡改的版本会在编译它的机器上执行。编译应用的是托管机器和开发者自己的机器，和 Cargo、npm 的依赖一样信任。

<a id="windows_package"></a>
## Windows 安装包里别人的程序

[`package.py`](../../frontend/windows/scripts/package.py) 打包时下载两样东西，版本和 SHA-256 都写在里面，每次使用前核对，对不上就停：

- **Node.js**：来自 `nodejs.org`，和 Mac 版同一个版本，随应用装到用户的电脑上。
- **Velopack 的打包工具 `vpk`**：来自 `nuget.org`。安装程序、更新程序和卸载程序都是它带的，在用户的电脑上以用户的权限运行；应用里链接的库是同一个版本，哈希在锁定文件里。

- 安装、更新和卸载都不要管理员权限，也不改 `.janus`。
- **明确接受**：
  - 安装包没有代码签名。第一次下载时被换掉认不出来，只能靠 HTTPS 和发布页上的 SHA-256。
  - 程序装在用户能写的目录里，同一用户的其他程序能改它；它们本来就有用户的全部权限。
