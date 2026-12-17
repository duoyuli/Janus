# CI 与发布

本文说明 GitHub Actions 中的两条工作流：每次推送运行的测试，以及推送版本标签时构建并发布 macOS 安装包。打包脚本本身见[部署方案](20261031-deployment.md#macos_app)。

## 导航

- [持续集成](#ci)：修改 CI 检查时阅读。
- [Rust 版本](#rust_toolchain)：升级编译编排器的 Rust 时阅读。
- [依赖更新](#dependency_updates)：处理 Dependabot 的 Pull Request、调整它的配置时阅读。
- [发布](#release)：发布新版本时阅读。
- [发布渠道](#channels)：判断一个标签该怎样发布、两个渠道各给谁时阅读。
- [发布步骤](#release_steps)：用户让你「发布新版本」「发一个 RC」「把 RC 转正」时，照着一步步做；没说渠道时先问发稳定版还是测试版。
- [版本号](#versioning)：确定新版本号时阅读。
- [更新部分](#update_parts)：修改增量更新包时阅读。
- [签名](#signing)：修改签名证书和流程时阅读。
- [本机运行器](#local_runner)：macOS 任务在哪台机器上跑、安装或撤掉本机运行器时阅读。

<a id="ci"></a>
## 持续集成

`.github/workflows/ci.yml` 在推送到 `main`、推送到 `rc/` 开头的分支（测试版在这些分支上打标签，见[发布渠道](#channels)）和每个 Pull Request 时运行。只改了 `.claude/`（在本仓库里工作的 Claude Code 配置）的推送不跑（`paths-ignore`）；`docs/` 照跑，架构测试要核对文档。Pull Request 的新推送取消它还在跑的旧运行；推送到 `main` 和 `rc/` 分支的运行互不取消，每次运行自成一个并发组（按分支分组时，即使不取消正在跑的，第三次推送也会顶掉排着的第二次）：发布要等标签所在提交的 CI，打完标签后别人再推 main 也不会让它发不出去。

| 任务 | 运行环境 | 内容 |
| --- | --- | --- |
| Orchestrator (cargo fmt + clippy) | `ubuntu-latest` | `cargo fmt --check`（按 `backend/rustfmt.toml`，格式不一致就失败）、`cargo clippy --all-targets --locked -- -D warnings`（没有诊断才通过） |
| Orchestrator (cargo test) | `ubuntu-latest` | 先构建 Web 客户端（`npm ci --ignore-scripts`、`vite build`，约 5 秒），服务编译时把它嵌进去，和发布的服务一样，服务 Web 文件的测试（`http::web`）才有文件可查；然后 `cargo test --locked`（Rust 编排器的全部测试，含 `flow_tests`） |
| Web client | `ubuntu-latest` | Node.js 24（`actions/setup-node`，按 `frontend/web/package-lock.json` 缓存 npm 下载），`npm ci --ignore-scripts`、类型检查（`npm run check`）、单元测试（`npm test`）和打包（`vite build`），见 [Web 客户端](../architecture/20261126-web.md#build)。浏览器端到端测试要 Chrome 和服务，在 `just e2e` 里跑 |
| macOS app (local) / (hosted) | 本机运行器 / `xcode-27` | `swift build --build-tests`、`swift test --skip-build`（应用的构建和 Swift Testing 测试，只编译一次）。推送和手动运行只排本机，离线时由「CI result」另起一次托管运行，见[本机运行器](#local_runner)；Pull Request 只排托管 |
| CI result | `ubuntu-latest` | CI 的结论：Orchestrator 的两个任务和 Web client 通过，并且应用测试通过（本机的，或本机离线时另起的托管运行的）。Release 等的是它 |
| Close this run | `ubuntu-latest` | 结论已经有了、本机任务却还在等离线的本机运行器时取消这次运行（应用测试出自托管运行，或编排器、Web 的检查失败了），见[本机运行器](#local_runner) |

编排器的前两步本地用 `just lint` 执行，`just fmt` 按配置格式化；Web 的检查和测试本地用 `just test-web`。

- **编排器在 Linux 上测**：它的代码和测试不依赖 macOS（测试要 `git` 和 `python3`，运行环境自带），Linux 运行器几乎不用排队、CPU 也更多；macOS arm64 运行器紧张时一个任务要排 5 到 10 分钟，甚至排不到。产品只在 macOS 上运行，打包和发布仍在 macOS 上做，本地的 `just test` 也在 macOS 上。测试以普通用户运行（权限类测试要求文件权限生效），进程组用系统调用结束（`acp::signal_group`：Debian 的 `kill` 命令会把 `kill -TERM -<进程组>` 当成发给所有进程）。
- **编排器的检查和测试分成两个任务**：两者同时开始。编译加运行测试（约 46 秒加 60 秒）是整个 CI 最长的一段，clippy 排在它前面时又多出 19 到 76 秒。两个任务各有自己的 Rust 缓存：clippy 的 check 构建和测试构建本来就不共用产物，拆开后缓存总量差不多，只多一次启动和缓存恢复（约 10 秒），不在最长的那一段上。
- **应用只编译一次**：`swift test` 要用打开测试支持的设置编译，和普通的 `swift build` 不共用产物，先 `swift build` 再 `swift test` 会把整个应用编译两遍。
- **不缓存 SwiftPM 的 `.build`**：应用没有外部依赖，每次检出的源文件都比缓存新，缓存省不了编译，反而多花上传下载的时间。Rust 用 `Swatinem/rust-cache` 只缓存依赖。

<a id="rust_toolchain"></a>
## Rust 版本

`backend/rust-toolchain.toml` 写定编排器用哪个版本的 Rust（连同 clippy 和 rustfmt）。在 `backend/` 里运行的 `cargo`（`just lint`、`just test`、打包脚本）都用这个版本，rustup 在没有时自动装上，装在机器已有的工具链旁边，不改默认的那个。CI 的两个 Orchestrator 任务和 Release 的打包（本机和托管）都先在 `backend/` 里运行 `rustup toolchain install --no-self-update`（按这个文件安装）并打印 `rustc --version`。这样 Rust 出新的稳定版时，本地 `just lint` 通过的提交不会在 CI 上被新的 clippy 诊断挡住，安装包也不随机器上的版本变化。

升级时：

1. 把 `channel` 改成新版本号，例如 `1.101.0`。
2. 在仓库根目录运行 `just lint` 和 `just test`。新版 clippy 报的诊断照常修掉，不加 `#[allow(...)]`。
3. 升级单独一个提交，提交说明写上新旧版本。CI 的 Rust 缓存按编译器版本分开，升级后第一次运行要从头编译依赖。

<a id="dependency_updates"></a>
## 依赖更新

`.github/dependabot.yml` 让 GitHub 的 Dependabot 每周检查一次依赖，按生态和目录各开一个合并了所有更新的 Pull Request：Rust crate（`backend/`）、Web 客户端的 npm 包（`frontend/web/`）、管家 sidecar 的 npm 包（`backend/src/steward/sidecar/`，用户第一次用管家时装到他的 Mac 上）和工作流用到的 Actions，每类最多同时开 2 个。

- **按普通分支对待**：Dependabot 的分支在本仓库里，不是外部贡献者的 fork，它的 Pull Request 和其他 Pull Request 一样触发 CI（macOS 任务只排托管机器），不需要也不涉及外部贡献者工作流的审批。它的运行拿不到 Actions secrets，CI 也用不到。
- **合并前照常验证**：CI 通过只说明能编译、测试通过。管家 sidecar 的包（pi SDK）升级会改变用户装到的版本，合并前跑 `just e2e`；改了工作流 Actions 的大版本时看一眼它的发布说明。
- **漏洞检查**：`cargo audit`、`cargo deny` 要从 crates.io 下载工具和漏洞库，是新的下载来源，现在不在 CI 里跑；要加先写 ADR（合并前检查第 5 条）。

<a id="release"></a>
## 发布

`.github/workflows/release.yml` 在推送 `v*` 标签时运行两个任务：本机运行器上的 `dmg` 打包并上传为工作流产物（第 1 到 7 步），GitHub Linux 机器上的 `publish` 等这个产物和 CI，再发布（第 8 步）。等 CI 不占 Mac：CI 的应用测试也要同一台本机运行器，2026.12.02.9 时 `dmg` 在本机上等 CI，CI 又在等这台机器，两边一直等到 40 分钟上限。

推标签的运行只排本机这一个 Mac 任务，本机在线时整次运行在发布后就是成功。本机运行器离线（`dmg` 从运行开始起 10 分钟还在排队，本机又什么都没在跑；只是在忙不算，见[本机运行器](#local_runner)）时，`publish` 另起一次 Release 运行（`workflow_dispatch`，`leg=hosted`，同一个标签）在 GitHub 的 `xcode-27` 上打包，安装包从先出来的那次运行取；发布后取消推标签的这次运行，排着的本机任务不再等，这次运行显示「已取消」，备用运行显示成功。起备用运行和取消自己的运行要用 `GITHUB_TOKEN` 的 `actions: write` 权限，所以 Release 的令牌是 `contents: write` 加 `actions: write`。安装包刚上传时 GitHub 可能已经列出它、下载却返回 404，下载失败就等下一轮（20 秒）再取，不让发布失败。逻辑在 `.github/scripts/release-package.sh`，判断离线和另起运行和 CI 共用 `.github/scripts/hosted-on-demand.sh`，决策见 [ADR：托管打包按需才排](../decisions/20261203-release_hosted_on_demand.md)。

1. 判断标签属于哪个渠道、能不能发布（`.github/scripts/release-channel.sh`），不行就在打包之前失败，见[发布渠道](#channels)。
2. 安装 Rust 和 Node.js 24（Node.js 用来构建嵌进服务的 Web 客户端；本机运行器用机器自己的 Rust 和 Node.js）。托管的运行环境 `xcode-27` 是 Apple 芯片，构建出的都是 arm64。不用 Rust 缓存：标签上存的缓存只有这个标签自己能读，下一次发布用不上，main 上的缓存是 debug 的，对 release 构建没用。
3. 不在这里跑测试：测试是 CI 的，标签指向的提交推到 main 时 CI 已经在跑，和这里的打包同时进行；发布前一步等这个提交在 main 上的 CI 给出结论（任务「CI result」，见[本机运行器](#local_runner)），没通过（失败、被取消）或找不到这个提交的 CI 时不发布（`publish` 的「Wait for CI on this commit」）。找 CI 时从新到旧读 CI 工作流最多 300 次运行（3 页，每页 100），自己按提交和 `push` 挑，读失败时下一轮再找，不用 GitHub 按提交、分支或事件过滤的查询：那份索引会比新的运行落后十几分钟，2026.12.02.7 因此在 CI 已经通过时判成「找不到 CI」而没发出去。测试版的提交推到 `rc/` 分支时同样会跑 CI。
4. 有 `MACOS_SIGNING_P12` secret 时，把证书导入临时钥匙串，设置 `JANUS_SIGN_IDENTITY` 和 `JANUS_SIGN_KEYCHAIN`，见[签名](#signing)；没有时用 ad-hoc 签名。
5. 执行 `frontend/macos/scripts/package.sh --version <标签去掉 v>`（先按 lockfile 构建 Web 客户端，服务编译时把它嵌进去；服务和应用互不依赖，同时编译），得到 `dist/Janus.app`、`dist/Janus-<版本>.dmg` 和[更新部分](#update_parts)。这一步带上 Actions 密钥 `JANUS_GITHUB_CLIENT_SECRET`：它是 Janus 在 GitHub 上的 OAuth 应用的密钥，编进服务里给管家的 GitHub 连接器用（见[安全边界](20261206-security_steward.md#steward_connectors)）。打标签发布时缺这个密钥，这一步直接失败；手动跑、不打标签时可以没有。
6. 检查应用、服务和内置 Node.js 都是 arm64，校验签名；把两个更新部分重新拼装成应用再校验一次签名（更新器就是这样拼装的）；计算 SHA-256 写入 `SHA256SUMS.txt`（只写文件名，下载后在同一目录执行 `shasum -a 256 -c SHA256SUMS.txt` 即可核对）。
7. 上传为工作流产物（`Janus-<版本>`），`dmg` 到此结束，本机运行器空出来。
8. `publish` 用 `release-channel.sh` 再取一次渠道；等这次运行（或上面说的备用运行）出现 `Janus-<版本>` 产物并下载（本机的 `dmg` 失败、或备用运行没成功时停下，最多等 50 分钟），再等这个提交的 CI 通过（见第 3 步）：先等安装包，本机离线时 10 分钟一到就能起备用运行，不用先等 CI。然后创建同名的 GitHub Release（测试版是 prerelease；已存在时覆盖上传并刷新说明），附上 DMG、更新部分、`update.json` 和校验和。Release 说明由 `CHANGELOG.md` 中「`## <版本>`」一节（中英双语）加上中英文的首次打开步骤和系统权限提示组成；找不到这一节时工作流失败。首次打开的 Gatekeeper 放行与资源访问授权分别说明，升级后可在「设置 › 权限」处理后者。

发布一个稳定版本或测试版的完整操作见[发布步骤](#release_steps)。

每一版都要写 change log：小节标题是「`## <版本>`」，内容和标签里的版本一致；内容写用户能看到的变化，以及缺陷修复、性能优化和稳定性改进，内部的也写（用户看不到，但会影响他们的使用体验）；不涉及这些的纯内部重构不写。每节中英双语：先写中文条目，空一行，再写对应的英文条目；节内不用二级标题，工作流读到下一个「`## `」就停。工作流按标签取这一节作为 Release 说明，应用内更新的「更新内容」也读它，所以缺少这一节时不允许发布。

`CHANGELOG.md` 只留当月的版本，更早的按月归档在 `docs/changelog/CHANGELOG-<年>-<月>.md`。每月第一次写 change log 时，先把上个月的小节原样移进那个月的归档（开头一句写明是哪个月，链接回 `CHANGELOG.md`），再在 `CHANGELOG.md` 开头的说明里加上它的链接。工作流只读 `CHANGELOG.md`，所以要发布的版本和要合并的 RC 小节都要在这里，不在归档里。

在 GitHub 的 Actions 页面手动运行 Release 工作流（填写版本号）只构建 DMG 并作为工作流产物上传，不创建 Release，用来试打包：`leg` 选 `local`（默认）在[本机运行器](#local_runner)上打包和签名，选 `hosted` 在 GitHub 的 `xcode-27` 上（`gh workflow run release.yml -f version=0.0.0-dev -f leg=hosted`）。只有推标签的运行有 `publish`，在标签上手动运行或备用运行都不发布。

<a id="channels"></a>
## 发布渠道

发布分两个渠道，应用在「设置 › 关于 › 更新」里选跟随哪一个（见 [macOS 应用：更新渠道](../architecture/20261031-frontend.md#update_channels)），设计见 [ADR](../decisions/20261126-release_channels.md)：

| 渠道 | 标签 | 从哪里打 | GitHub Release | 谁会更新到它 |
| --- | --- | --- | --- | --- |
| 稳定版 | `v<年>.<月>.<日>[.<序号>]` | 只能是 main 上的提交 | 正式版，即 `releases/latest` | 所有应用 |
| 测试版（RC） | 稳定版的写法加 `-rc.<序号>`，例如 `v2026.11.27-rc.1` | 任意分支，约定叫 `rc/<名字>` | prerelease | 只有选了测试版渠道的应用 |

`release-channel.sh` 在打包前检查：

- 稳定版的提交必须在 `origin/main` 上，否则提示先合并到 main，或改打 RC 标签。
- RC 的版本号（去掉 `-rc.<序号>`）必须比最新的稳定版新：同一个版本号的正式版比它的 RC 新，比最新稳定版旧的 RC 没人收得到。
- RC 相对 main 改了数据迁移（`backend/src/store/migrations/`）时，必须建在最新的 main 之上，迁移的版本号才会接在 main 后面；合并回 main 时版本号也不能变，见合并前检查第 13 条。
- 标签既不是稳定版也不是 RC 的写法时失败。

测试版的发布说明同样取 `CHANGELOG.md` 里同名的一节，在 change log 之后、首次打开步骤之前，中英文各加一句「这是测试版（RC）：只有在『设置 › 关于 › 更新』里选了『测试版』渠道的 Janus 会更新到它」。发测试版、把测试版转成稳定版的操作见[发布步骤](#release_steps)。

<a id="release_steps"></a>
## 发布步骤

用户说「发稳定版」时发稳定版，说「发一个 RC」「发测试版」时发测试版，说「把 RC 转正」「合进正式版」时把测试版转成稳定版。用户只说「发布新版本」「发版」、没说哪个渠道时，**先问用户发稳定版还是测试版（RC）**，得到回答再开始。下面的步骤由 Agent 自己完成，用户不用再交代细节；推送和打标签是对外的操作，用户说了要发布才做。

### 每次发布都要做的

1. **不在用户的主工作区里改**：主工作区可能有别的会话在用。`git fetch` 后在旁边建 worktree，发布完删掉：

   ```sh
   git worktree add ../Janus-<名字> -b <分支> origin/main
   # 发布成功后
   git worktree remove ../Janus-<名字> && git branch -D <分支>
   ```

2. **提交作者用 GitHub 的 noreply 地址**：用全局配置的邮箱提交，推送会被 GitHub 拒绝（邮箱隐私限制）。每次提交前设置环境变量，不改全局配置：

   ```sh
   export GIT_AUTHOR_EMAIL=17754408+duoyuli@users.noreply.github.com GIT_COMMITTER_EMAIL=17754408+duoyuli@users.noreply.github.com
   ```

3. **审查**：对这次要发的改动（`origin/main` 之后的提交）运行 Claude Code 内置的 `/code-review medium`。它起新的子 Agent 审查，写代码的会话不审自己的代码；审什么、怎么报按仓库根目录的 [`REVIEW.md`](../../REVIEW.md)。修掉它确认的问题，再做下一步的验证。修完只看修的那几处，不再整轮重审，一轮接一轮地审下去只会在 Nit 上打转。跑不了 `/code-review` 的 Agent 照 `REVIEW.md` 自己审一遍。
4. **验证**：`just e2e` 必须通过。发布前还要按合并前检查第 12 条运行 `just e2e --packaged --real`；用户明确说不跑时不跑，并在 change log 提交的说明里写明跳过了它、之前跑过哪些检查。只在 CI 满载时偶发、单独重跑能通过的失败，对照 `LESSONS.md` 的未解决项判断，新出现的记进去。
5. **写 change log**：在 `CHANGELOG.md` 最上面写这一版的一节（规则见[发布](#release)，每月第一次时先归档上个月），单独一个提交，提交说明是 `Write the change log for <版本>`。
6. **先推提交，再打标签**：推送前再 `git fetch`，main 动过就先 rebase。标签所在提交只改了 `.claude/` 时没有 CI，Release 等不到它，不要只为这样的提交打标签。打完标签后别的会话照常可以推 main：推送到 main 的 CI 互不取消（见[持续集成](#ci)）。
7. **看到结果再收尾**：`gh run list` 找到这次的 CI 和 Release，等 Release 结束（它打包的同时等 CI 的「CI result」通过，两样都好了再发布），用 `gh release view <标签>` 确认附件齐全（5 个）。CI 的结论只看「CI result」任务：本机离线、测试出自另起的托管运行时，推送的 CI 运行显示「已取消」，结论仍在它的「CI result」里。

### 稳定版

1. 版本号用今天的日期：`2026.11.27`；同一天已经发过时加序号：`2026.11.27.2`、`.3`……用 `git ls-remote --tags origin` 看已经用过哪些，推送过的标签不再用，即使它没发布成功。
2. 在 worktree 里合并好要发的改动（从 `origin/main` 开始，或 fast-forward 已经验证过的分支），完成上面的验证和 change log。
3. 推送并打标签：

   ```sh
   git push origin <分支>:main
   git tag v2026.11.27
   git push origin v2026.11.27
   ```

### 测试版（RC）

1. 版本号用今天的日期，取比最新的稳定版新的下一个序号，再加 `-rc.<序号>`（`gh release view --json tagName` 看最新稳定版）：最新稳定版是 `2026.11.26.11` 时，今天的测试版写 `2026.11.26.12-rc.1`；今天还没有稳定版时写 `2026.11.26-rc.1`。不用还没到的日期：版本号要和发布的真实日期对得上，以后哪天发的稳定版都排在它后面。
2. 从最新的 main 开一个 `rc/<名字>` 分支（名字说明这批改动是什么），在上面做改动和验证。改了数据迁移的话，打标签前先 rebase 到最新的 main（合并前检查第 13 条，Release 工作流也会检查）。
3. 在 `CHANGELOG.md` 写一节 `## 2026.11.27-rc.1`，格式和稳定版一样。
4. 推送分支（CI 在这个提交上运行），再打标签：

   ```sh
   git push origin rc/<名字>
   git tag v2026.11.27-rc.1
   git push origin v2026.11.27-rc.1
   ```

5. Release 发布为 prerelease，确认 `gh release view <标签> --json isPrerelease` 是 `true`，`gh api repos/duoyuli/Janus/releases/latest --jq .tag_name` 仍是原来的稳定版。告诉用户：只有在「设置 › 关于 › 更新」里选了「测试版（RC）」的 Mac 会收到。
6. 再改一轮就在同一个分支上提交，写 `## 2026.11.27-rc.2` 一节，打 `v2026.11.27-rc.2`。

### 测试版转稳定版

1. 把 `rc/<名字>` 合进 main（rebase 或 fast-forward）。分支改了数据迁移时，迁移的版本号不能变；main 上在这之后又有了别的迁移时，先把测试版的迁移合进 main，别的迁移接在后面（合并前检查第 13 条）。
2. 在 `CHANGELOG.md` 里把这批改动的各个 RC 小节合并进稳定版那一节，删掉 RC 小节。稳定版的版本号照常用转正当天的日期：同一天转正时就是 RC 去掉 `-rc.<序号>` 的那个（`2026.11.26.12-rc.3` 转正为 `2026.11.26.12`），之后哪天转正都比 RC 新，装着 RC 的 Mac 都能收到。
3. 按[稳定版](#release_steps)的步骤发布。选了测试版的 Mac 也会收到它：稳定版比它的 RC 新。
4. 删掉远端和本地的 `rc/<名字>` 分支（`git push origin --delete rc/<名字>`）。RC 的标签和 prerelease 留着，是测试过的记录。

### 发布失败时

- **CI 没通过，Release 等不到它**：在 main（测试版在 `rc/` 分支）上修好再发。推送过的标签不再用，改用下一个序号；用 `gh release view <标签>` 确认那个标签没有 Release，用户同意后删掉它（`git push origin --delete <标签>`）；没发布出去的那一节 change log 并入新版本的一节，提交说明里写明原因。
- **偶发失败**：先看是不是 `LESSONS.md` 未解决项里记过的，或单独重跑能通过。重跑 CI 用 `gh run rerun <CI 的 run id> --failed`，应用测试失败时也一样，包括测试出自托管运行、推送的运行显示「已取消」的情况：失败和被取消的任务（Mac 任务、「CI result」）重新开始，本机在线就在本机测，离线就再另起一次托管运行（见[本机运行器](#local_runner)）。只在托管机器上编不过、本机能编过时（两边的 Swift 版本不同），等本机运行器上线再重跑。Release 已经因为等 CI 失败而结束时，CI 通过后再 `gh run rerun <Release 的 run id> --failed`：只重跑没成功的任务，`publish` 用的还是这次运行已经上传的安装包，不重新打包。
- **`release-channel.sh` 拒绝了标签**：按它的提示改（稳定版不在 main 上、测试版不比稳定版新、测试版改了迁移却不在最新的 main 上），用新的标签名重发。

<a id="versioning"></a>
## 版本号

- 发布版本按日期命名：标签 `v<年>.<月>.<日>`，例如 `v2026.11.01`，安装包为 `Janus-2026.11.01.dmg`。同一天再发布时加序号：`v2026.11.01.2`。测试版在后面加 `-rc.<序号>`，排在同一个版本号的正式版之前：`2026.11.27-rc.1` < `2026.11.27-rc.2` < `2026.11.27`，见[发布渠道](#channels)。
- 安装包的版本取自标签（去掉 `v`），写入 `Info.plist` 的 `CFBundleShortVersionString`；`CFBundleVersion` 是提交数，每次构建都递增。
- 本地打包不指定 `--version` 时，使用 `backend/Cargo.toml` 的版本；服务的 `janus --version` 也是它，与发布的日期版本无关。

<a id="update_parts"></a>
## 更新部分

应用内更新（见 [macOS 应用](../architecture/20261031-frontend.md#updates)）读取最新 Release 的这些附件，都由 `package.sh` 生成：

| 文件 | 内容 |
| --- | --- |
| `Janus-<版本>-app.tar.gz` | 不含 `Contents/Resources/node` 的 Janus.app，包括签名（签名覆盖 Node.js 的文件） |
| `Janus-<版本>-node.tar.gz` | `Contents/Resources/node` |
| `update.json` | `version`、`build`、`minimumSystemVersion` 和 `parts`：每个部分的 `name`（`app` / `node`）、`file`、`sha256`、`size`、`content` |

Node.js 部分的 `content` 是它所有文件内容和符号链接的哈希，同时写进应用的 `Contents/Resources/update-parts.json`。已安装应用的这个值与新版本相同时，更新器不下载 Node.js，直接复制本机的。打包时用 `COPYFILE_DISABLE=1` 和 `--no-mac-metadata`，压缩包里没有 AppleDouble 文件和扩展属性，解开后正好是签过名的文件。

<a id="signing"></a>
## 签名

`package.sh` 用 `JANUS_SIGN_IDENTITY`（钥匙串中证书的名字或 SHA-1，可用 `JANUS_SIGN_KEYCHAIN` 指定钥匙串）签名，没有设置时做 ad-hoc 签名。两者都不经过 Apple 公证。

- **固定的自签名证书**：`frontend/macos/scripts/make-signing-cert.sh` 生成一张自签名的代码签名证书，默认保存在 `~/.config/janus/signing/`（不进仓库，也不在 Janus home：它是发版者的私钥，不是 Janus 的运行数据），并打印把它存成 Actions secrets `MACOS_SIGNING_P12`、`MACOS_SIGNING_PASSWORD` 的 `gh secret set` 命令。之后所有版本的指定要求都是 `identifier "io.github.duoyuli.janus" and certificate leaf = H"<证书 SHA-1>"`：macOS 把各个版本当作同一个应用，权限不会在更新后丢失；更新器也只接受满足这个要求的新版本。证书只生成一次，换证书后已安装的应用会拒绝更新，需要手动安装一次 DMG。
- **当前状态**：2026-11-18 生成了证书（SHA-1 `8D33F46FC46CC39DF847279A275A475666365A93`，私钥只在生成它的机器上，2026-11-21 起在 `~/.config/janus/signing/`，之前在 `~/.janus/signing/`，要手动移过去），并存为 Actions secrets；此后的发布都用它签名。同一版本（2026.11.18.5）把 bundle ID 从 `local.janus.app` 换成了 `io.github.duoyuli.janus`：签名身份本来就要变一次，一起换只让用户重新授权一次。应用的偏好设置（语言、外观、上次打开的设置页等）按 bundle ID 保存，换 id 后恢复默认，不做迁移；Janus home 中的数据不受影响。工作流把证书导入临时钥匙串并加进用户的钥匙串搜索列表（不在搜索列表中时，即使指定 `--keychain`，`codesign` 也找不到私钥），再从 `security find-identity` 输出中带编号的那一行取证书的 SHA-1：自签名证书不被系统信任，会列在「Matching identities」而不是「Valid identities」中，`codesign` 仍能用它签名。
- **ad-hoc**：没有配置 secrets 时使用。指定要求是二进制的 `cdhash`，每次构建都不同。更新器无法校验签名者，只依靠 HTTPS 和 SHA-256。
- **第一次安装**：自签名证书不被 Gatekeeper 信任，从浏览器下载的 DMG 第一次打开仍要在「隐私与安全性」中允许，见[部署方案](20261031-deployment.md#macos_app)。之后在应用内更新，不再需要。

以后有了 Developer ID 证书，把 `JANUS_SIGN_IDENTITY` 换成它、加上 `--options runtime`，并在工作流中增加 `notarytool` 公证和 `stapler` 步骤。设计取舍见 [ADR：应用内增量更新](../decisions/20261102-in_app_updates.md)。

<a id="local_runner"></a>
## 本机运行器

GitHub 托管的 macOS arm64 运行器常常要排几分钟，容量不足时排约 15 分钟后被 GitHub 取消。维护者的 Mac 上常驻一个自托管运行器，几秒就能接单：CI 的应用测试和 Release 的打包都只排在它上面，它离线时才另起一次运行用托管机器。一次 CI 因此从约 7 分钟（其中 5 分钟在等托管机器）降到约 2.5 分钟。决策和取舍见 [ADR：本机运行器](../decisions/20261124-local_runner_fallback.md)、[ADR：托管打包按需才排](../decisions/20261203-release_hosted_on_demand.md)和 [ADR：CI 的托管 Mac 按需才排](../decisions/20261217-ci_hosted_on_demand.md)，风险见[安全边界：本机运行器](20261213-security_sources.md#local_runner)。

**每次运行一个 Mac 任务**：CI 的 `macos-app` 在推送（`main` 和 `rc/` 分支）和手动运行时排本机（`[self-hosted, macOS, ARM64, janus-local]`），在 Pull Request 和 `leg=hosted` 的运行里排托管机器，任务名分别是「macOS app (local)」和「macOS app (hosted)」。托管任务不预先排队：本机在线时整次运行里没有托管任务，运行结束就是成功。

**本机离线才另起托管运行**：「CI result」等 Orchestrator 和 Web client 结束后，每 20 秒看一次本次运行的 Mac 任务（逻辑在 `.github/scripts/ci-macos.sh`）：

- 它成功或失败，就是应用测试的结论。
- 它从运行开始起 10 分钟还在排队，并且本机运行器连续两轮什么都没在跑，就判定本机离线，用 `workflow_dispatch` 另起一次 CI（`leg=hosted`，`sha` 是这个提交，ref 是这个分支），只在托管机器上构建和测试应用，其余任务跳过。之后本机任务一开始（运行器回来了）就取消托管运行、只等本机的结论；否则用托管运行的结论。
- 本机在忙不算离线：从最早的一次读仓库最新 100 次运行里正在跑的任务，有任务在 `janus-local` 上运行（Release 在打包、别的提交在测试）就继续等，读不到也算在忙；判定为忙后 2 分钟内不再查。每个等着的 CI 和 Release 都在查，共用 `GITHUB_TOKEN` 每个仓库每小时 1000 次的 API 额度，所以每轮间隔 30 秒（Release 20 秒）并且限流。推送不再互相取消，连推几个提交时本机要依次测完，排得更久，但不会走到托管机器上。
- 结论出自托管运行（或另起运行失败）而本机任务还在排队时，「CI result」结束后由「Close this run」取消本次运行：排着的本机任务不再等一天，运行器回来后也不再测一遍，这次运行也才能重跑。推送的运行因此显示「已取消」，「CI result」的结论不变。
- 编排器或 Web 的检查失败时，「CI result」立刻失败，不等应用；「Close this run」接着按同样的规则看本机任务：开始了就让运行照常结束（显示失败），本机离线就取消运行。
- 本机在线却一直在忙时最多等 5 小时，没有结论就失败。新运行的 id 由 dispatch 接口直接返回（`return_run_details`）。

判断离线和另起运行写在 `.github/scripts/hosted-on-demand.sh`，Release 的 `release-package.sh` 用的是同一套（见[发布](#release)）。手动运行时 `leg` 选 `auto`（默认）和推送一样，选 `local` 只排本机、不另起托管运行，用来单独试本机运行器（`gh workflow run ci.yml -f leg=local`），选 `hosted` 只在托管机器上构建和测试应用（`gh workflow run ci.yml -f leg=hosted`，可加 `-f sha=<提交>`）。

**结论看「CI result」**：Orchestrator 的两个任务和 Web client 通过，并且应用测试通过（本机任务，或另起的托管运行）。Release 的「Wait for CI on this commit」读的是这个任务，不看整次运行的结论。Pull Request 的运行只有托管任务，排不到机器被 GitHub 取消时「CI result」失败。

**重跑**：每次运行只有一个 Mac 任务，`gh run rerun <run id> --failed` 总能走通：失败或被取消的 Mac 任务和「CI result」重新开始，照上面的规则再走一遍，见[发布失败时](#release_steps)。

**本机和托管机器的差别**：Rust 和托管的一样按 `backend/rust-toolchain.toml`（见 [Rust 版本](#rust_toolchain)，rustup 把它装在旁边，不改维护者的默认工具链），用机器上已有的 Swift、Node.js 和 `gh`；机器上只有命令行工具、没有 Xcode 时，Swift Testing 的宏插件要显式指定路径，构建和测试两步的额外参数由 `frontend/macos/scripts/swift-test-flags.sh` 给出（`just test-mac` 用的是同一个脚本，GitHub 的机器装了 Xcode，参数为空）；签名步骤改过的钥匙串搜索列表在最后一步恢复。打出的安装包用的是本机的 SDK 和 Swift 编译器，和托管机器上打出的不完全一样，最低系统版本和签名相同。

**托管机器用 `xcode-27`**：GitHub 现有最新的 Apple 芯片镜像，macOS 27 加 Xcode 27（用镜像的默认 Xcode，Swift 6.4），和本机的 Swift 版本最接近。托管机器只在本机离线时才用，编译器差一个小版本时，本机能编过的代码在托管机器上仍可能编不过（12-17 的 `TourTape.swift` 在 `macos-15` 的 Swift 6.1 上就编不过）。GitHub 出了更新的镜像时跟着换，标签和 Xcode 版本见 [runner-images](https://github.com/actions/runner-images) 的说明。

**安装**（已在维护者的机器上做过，换机器或重装时照做）：

```sh
# 外部贡献者的工作流一律先审批；先做这一步，再让运行器上线
gh api -X PUT repos/duoyuli/Janus/actions/permissions/fork-pr-contributor-approval -f approval_policy=all_external_contributors

# 装在不带用户名的路径下：工作目录会出现在公开的任务日志里
mkdir -m 700 /Users/Shared/janus-actions-runner && cd /Users/Shared/janus-actions-runner
V=2.338.2
curl -fsSL -o runner.tar.gz https://github.com/actions/runner/releases/download/v$V/actions-runner-osx-arm64-$V.tar.gz
shasum -a 256 runner.tar.gz   # 和 https://github.com/actions/runner/releases/tag/v$V 里 osx-arm64 的 SHA-256 核对
tar xzf runner.tar.gz && rm runner.tar.gz
./config.sh --url https://github.com/duoyuli/Janus --name janus-local-mac --labels janus-local --unattended --replace \
  --token "$(gh api -X POST repos/duoyuli/Janus/actions/runners/registration-token --jq .token)"
./svc.sh install                      # 登录后自动启动（LaunchAgent）
# 让任务跑在登录的图形会话里，见下文
plutil -replace SessionCreate -bool false ~/Library/LaunchAgents/actions.runner.duoyuli-Janus.janus-local-mac.plist
./svc.sh start
```

`svc.sh` 生成的 LaunchAgent 默认带 `SessionCreate`，任务跑在脱离图形登录会话的新会话里，所以要关掉它。应用测试里检查真实窗口滚动的用例（`SessionScrollTests` 的 `aConversationKeepsThePlaceThePersonScrolledTo`）在锁屏或显示器睡着时会自己跳过，因为这时窗口没有显示周期（空闲的机器先关显示器、再锁屏，只看锁屏会在中间这段误报失败）；在脱离图形会话的会话里它查不到锁屏状态，照跑并失败。2026-11-24 本机运行器第一次接手应用测试时机器正锁着屏，就是这样误报了失败；关掉 `SessionCreate` 之后同一个用例在锁屏时跳过，在两种会话里各跑一次对照过。重装服务（`svc.sh uninstall` 再 `install`）后要重新改一次。锁屏时本机这条腿不检查这个用例，和锁屏时跑 `just test-mac` 一样。

运行器启动时的 `PATH` 在 `config.sh` 运行时记进 `.path`，要包含 `cargo`、`swift`、`node`、`gh` 和 `python3`。查看状态用 `./svc.sh status` 或 `gh api repos/duoyuli/Janus/actions/runners`。

**撤掉**：`./svc.sh stop && ./svc.sh uninstall`，再用 `./config.sh remove --token <移除令牌>` 注销（令牌来自 `gh api -X POST repos/duoyuli/Janus/actions/runners/remove-token`），最后删除目录。运行器不在线时，CI 和 Release 的本机任务 10 分钟后改由另起的托管运行来做；托管机器也排不到时失败。
