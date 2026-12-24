# CI 与发布

本文说明 GitHub Actions 中的两条工作流：每次推送运行的测试，以及推送版本标签时构建并发布 macOS 安装包。两条工作流的任务都只在维护者 Mac 上的[本机运行器](#local_runner)上跑。打包脚本本身见[部署方案](20261031-deployment.md#macos_app)。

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
- [本机运行器](#local_runner)：工作流的任务在哪台机器上跑、安装或撤掉本机运行器时阅读。

<a id="ci"></a>
## 持续集成

`.github/workflows/ci.yml` 在推送到 `main`、推送到 `rc/` 开头的分支（测试版在这些分支上打标签，见[发布渠道](#channels)）和手动运行时运行。只改了 `.claude/`（在本仓库里工作的 Claude Code 配置）的推送不跑（`paths-ignore`）；`docs/` 照跑，架构测试要核对文档。Pull Request 不跑 CI，原因见[本机运行器](#local_runner)。推送的运行互不取消、也不分并发组：发布要等标签所在提交的 CI，打完标签后别人再推 main 也不会让它发不出去。

三个任务都排在本机运行器上，互不依赖，推送时一起排队，由这台机器依次执行。整次运行的结论就是 CI 的结论，Release 读的也是它。

| 任务 | 内容 |
| --- | --- |
| Orchestrator (cargo fmt + clippy) | `cargo fmt --check`（按 `backend/rustfmt.toml`，格式不一致就失败）、`cargo clippy --all-targets --locked -- -D warnings`（没有诊断才通过） |
| Orchestrator (cargo test) | `cargo test --locked`（Rust 编排器的全部测试，含流程测试） |
| macOS app | `swift build --build-tests`、`swift test --skip-build`（应用的构建和 Swift Testing 测试，只编译一次） |

编排器的前两步本地用 `just lint` 执行，`just fmt` 按配置格式化。端到端测试只在本地的 `just e2e` 里跑，有页面操作的在[虚拟机](20261223-e2e_vm.md)里。

- **编排器在 macOS 上测**：和本地的 `just test` 一样。测试要 `git` 和 `python3`，用机器上的。
- **Rust 的编译产物复用本机的缓存**：两个 Orchestrator 任务和 Release 的打包经过 `.github/actions/rust`（见 [Rust 版本](#rust_toolchain)），机器上装了 mbx 时，Cargo 走它的 shim，复用之前构建的产物。每次检出都会清掉工作目录里的 `target`，但缓存在 mbx 自己的目录里。npm 包从机器上 npm 自己的下载缓存装。
- **应用只编译一次**：`swift test` 要用打开测试支持的设置编译，和普通的 `swift build` 不共用产物，先 `swift build` 再 `swift test` 会把整个应用编译两遍。应用没有外部依赖，SwiftPM 的 `.build` 随检出清掉，每次重新编译。

<a id="rust_toolchain"></a>
## Rust 版本

`backend/rust-toolchain.toml` 写定编排器用哪个版本的 Rust（连同 clippy 和 rustfmt）。在 `backend/` 里运行的 `cargo`（`just lint`、`just test`、打包脚本）都用这个版本，rustup 在没有时自动装上，装在机器已有的工具链旁边，不改默认的那个。CI 的两个 Orchestrator 任务和 Release 的打包都先经过 `.github/actions/rust`：在 `backend/` 里运行 `rustup toolchain install --no-self-update`（按这个文件安装，已经装好时什么都不做），机器上有 mbx 的 Cargo shim（`~/Library/Application Support/mbx/bin`）时把它放到 `PATH` 最前面，再打印 `rustc --version`。它只用维护者已经装好的 rustup、Cargo 和 mbx，不改它们的配置。这样 Rust 出新的稳定版时，本地 `just lint` 通过的提交不会在 CI 上被新的 clippy 诊断挡住，安装包也不随机器上的版本变化。

升级时：

1. 把 `channel` 改成新版本号，例如 `1.101.0`。
2. 在仓库根目录运行 `just lint` 和 `just test`。新版 clippy 报的诊断照常修掉，不加 `#[allow(...)]`。
3. 升级单独一个提交，提交说明写上新旧版本。编译产物按编译器版本分开，升级后第一次运行要从头编译依赖。

<a id="dependency_updates"></a>
## 依赖更新

`.github/dependabot.yml` 让 GitHub 的 Dependabot 每周检查一次依赖，按生态和目录各开一个合并了所有更新的 Pull Request：Rust crate（`backend/`）、Artifact 页面测试的 npm 包（`backend/e2e/browser/`）、管家 sidecar 的 npm 包（`backend/crates/janus-assets/sidecar/`，用户第一次用管家时装到他的 Mac 上）和工作流用到的 Actions，每类最多同时开 2 个。

- **版本由 lockfile 锁定，有新版本就升**：每次构建用的确切版本由入库的 `backend/Cargo.lock` 锁定，CI 和 `just` 都带 `--locked` 构建。`Cargo.toml` 只写版本范围（`"3.16.0"` 即 `^3.16.0`），不用 `=` 钉死某个版本：`=` 不多一层保护，只会让 Dependabot 升不上去，依赖停在旧版本、漏掉修复。供应链安全靠及时升级，加上合并前的验证。真要钉死某个版本时，在它旁边写明理由，并在架构测试的 `EXACT_ON_PURPOSE` 里按名字放行（`dependencies_are_not_pinned_to_one_version`，见[由测试守住的规则](../architecture/20261116-modules.md#enforced_rules)）；现在没有这样的依赖。npm 的两个 `package.json` 写确切版本，由 Dependabot 直接改写，不在此列。
- **安全告警和安全更新**：仓库设置里打开了 Dependency graph、Dependabot alerts、Malware alerts 和 Dependabot security updates：依赖有已公布的漏洞或恶意版本时 GitHub 发告警，并为它单独开一个升级的 Pull Request，不进上面每周的分组（Grouped security updates 关着）。Automatic dependency submission 关着，它要在 GitHub 托管的运行器上跑，和[只用本机运行器](#local_runner)冲突。安全更新的 Pull Request 和其他的一样不跑 CI，按下面的步骤在本机验证后再合。
- **不跑 CI**：Dependabot 的分支在本仓库里，但 Pull Request 不触发工作流（见[本机运行器](#local_runner)），它的分支也不是 `main` 或 `rc/`，推送不跑 CI。
- **合并前在本机验证**：在 worktree 里检出它的分支，跑 `just lint` 和 `just test`，更新了 `backend/e2e/browser/` 的包时再跑 `just e2e-browser`，合并后推到 main 的 CI 再完整跑一遍。管家 sidecar 的包（pi SDK）升级会改变用户装到的版本，合并前跑 `just e2e`；改了工作流 Actions 的大版本时看一眼它的发布说明。
- **漏洞检查**：`cargo audit`、`cargo deny` 要从 crates.io 下载工具和漏洞库，是新的下载来源，现在不在 CI 里跑；要加先写 ADR（合并前检查第 5 条）。

<a id="release"></a>
## 发布

`.github/workflows/release.yml` 在推送 `v*` 标签时运行两个任务，都排在本机运行器上：`dmg` 打包并上传为工作流产物（第 1 到 7 步），`publish` 排在它之后，读这个提交的 CI 结论，再发布（第 8 步）。本机运行器离线时两个任务都在队列里等它回来。

`publish` 不等 CI：只有一台运行器，`publish` 在上面等 CI，CI 又在等这台机器，两边会一直等下去（2026.12.02.9 的 `dmg` 就是这样等到了 40 分钟上限）。按[发布步骤](#release_steps)先推提交、再打标签时，CI 的三个任务在推送时就已排队，早于标签触发的 `dmg`，轮到 `publish` 时已经跑完；没跑完时 `publish` 失败，提示 CI 通过后重跑它。决策见 [ADR：只用本机运行器](../decisions/20261219-local_runner_only.md)。

1. 判断标签属于哪个渠道、能不能发布（`.github/scripts/release-channel.sh`），不行就在打包之前失败，见[发布渠道](#channels)。
2. 准备 Rust（`.github/actions/rust`，见 [Rust 版本](#rust_toolchain)）。本机运行器是 Apple 芯片，构建出的都是 arm64。
3. 不在这里跑测试：测试是 CI 的，标签指向的提交推到 main 时 CI 已经排队，在本机运行器上排在这里的打包前面；发布前读这个提交在 main 上的 CI 运行的结论，没通过（失败、被取消）、还没跑完或找不到这个提交的 CI 时不发布（`publish` 的「CI on this commit」）。找 CI 时从新到旧读 CI 工作流最多 300 次运行（3 页，每页 100），自己按提交和 `push` 挑，读失败时隔 20 秒再试，最多 3 次，不用 GitHub 按提交、分支或事件过滤的查询：那份索引会比新的运行落后十几分钟，2026.12.02.7 因此在 CI 已经通过时判成「找不到 CI」而没发出去。测试版的提交推到 `rc/` 分支时同样会跑 CI。
4. 有 `MACOS_SIGNING_P12` secret 时，把证书导入临时钥匙串，设置 `JANUS_SIGN_IDENTITY` 和 `JANUS_SIGN_KEYCHAIN`，见[签名](#signing)；没有时用 ad-hoc 签名。
5. 执行 `frontend/macos/scripts/package.sh --version <标签去掉 v>`（服务和应用互不依赖，同时编译），得到 `dist/Janus.app`、`dist/Janus-<版本>.dmg` 和[更新部分](#update_parts)。这一步带上 Actions 密钥 `JANUS_GITHUB_CLIENT_SECRET`：它是 Janus 在 GitHub 上的 OAuth 应用的密钥，编进服务里给管家的 GitHub 连接器用（见[安全边界](20261206-security_steward.md#steward_connectors)）。打标签发布时缺这个密钥，这一步直接失败；手动跑、不打标签时可以没有。
6. 检查应用、服务、`janus-code-mode`、`janus-apple` 和内置 Node.js 都是 arm64，校验签名；把两个更新部分重新拼装成应用再校验一次签名（更新器就是这样拼装的）；计算 SHA-256 写入 `SHA256SUMS.txt`（只写文件名，下载后在同一目录执行 `shasum -a 256 -c SHA256SUMS.txt` 即可核对）。
7. 上传为工作流产物（`Janus-<版本>`），`dmg` 到此结束。最后一步恢复签名改过的钥匙串搜索列表，失败时也执行。
8. `publish` 在 `dmg` 成功后开始，从 `dmg` 的输出取版本号和渠道，下载这次运行的 `Janus-<版本>` 产物，确认这个提交的 CI 已经通过（见第 3 步），然后创建同名的 GitHub Release（测试版是 prerelease；已存在时覆盖上传并刷新说明），附上 DMG、更新部分、`update.json` 和校验和。Release 说明由 `CHANGELOG.md` 中「`## <版本>`」一节（中英双语，`frontend/macos/scripts/release-notes.sh` 取）加上中英文的首次打开步骤和系统权限提示组成；找不到这一节时工作流失败。首次打开的 Gatekeeper 放行与资源访问授权分别说明，升级后可在「设置 › 权限」处理后者。

发布一个稳定版本或测试版的完整操作见[发布步骤](#release_steps)。

每一版都要写 change log：小节标题是「`## <版本>`」，内容和标签里的版本一致；内容写用户能看到的变化，以及缺陷修复、性能优化和稳定性改进，内部的也写（用户看不到，但会影响他们的使用体验）；不涉及这些的纯内部重构不写。每节中英双语：先写中文条目，空一行，再写对应的英文条目；节内不用二级标题，工作流读到下一个「`## `」就停。工作流按标签取这一节作为 Release 说明，应用内更新的「更新内容」也读它，所以缺少这一节时不允许发布。

`CHANGELOG.md` 只留最近 10 个版本（一个版本的几个 RC 小节合起来算一个），更早的合成最后一节「更早的版本」，按功能归纳它们加起来做了什么，不按版本列。每次写 change log 时，把第 11 个版本的小节原样移到它那个月的归档 `docs/changelog/CHANGELOG-<年>-<月>.md` 的最上面（没有这个文件就新建，开头写明是哪个月，链接回 `CHANGELOG.md`），再把其中还在的新功能并进「更早的版本」对应的那一条，改掉那一节里写的截止版本；后来去掉的功能从那一节删掉。工作流只读 `CHANGELOG.md`，所以要发布的版本和要合并的 RC 小节都要在这里，不在归档里。

在 GitHub 的 Actions 页面手动运行 Release 工作流（填写版本号，或 `gh workflow run release.yml -f version=0.0.0-dev`）只在[本机运行器](#local_runner)上构建、签名 DMG 并作为工作流产物上传，不创建 Release，用来试打包。只有推标签的运行有 `publish`，在标签上手动运行也不发布。

<a id="channels"></a>
## 发布渠道

发布分两个渠道，应用在「设置 › 关于 › 更新」里选跟随哪一个（见 [macOS 应用：更新渠道](../architecture/20261031-frontend.md#update_channels)），设计见 [ADR](../decisions/20261126-release_channels.md)：

| 渠道 | 标签 | 从哪里打 | GitHub Release | 谁会更新到它 |
| --- | --- | --- | --- | --- |
| 稳定版 | `v<年>.<月>.<日>[.<序号>]` | 只能是 main 上的提交 | 正式版，即 `releases/latest` | 选了稳定版渠道的应用（默认） |
| 测试版（RC） | 稳定版的写法加 `-rc.<序号>`，例如 `v2026.11.27-rc.1` | 任意分支，约定叫 `rc/<名字>` | prerelease | 选了测试版渠道的应用 |

两个渠道互不更新：选了测试版的应用收不到稳定版，反过来也一样，只有用户自己换渠道才跨过去（见 [ADR](../decisions/20261223-isolated_update_channels.md)）。

`release-channel.sh` 在打包前检查：

- 稳定版的提交必须在 `origin/main` 上，否则提示先合并到 main，或改打 RC 标签。
- RC 的版本号（去掉 `-rc.<序号>`）必须比最新的稳定版新：同一个版本号的正式版比它的 RC 新，比最新稳定版旧的 RC，从稳定版换过来的应用收不到。
- RC 相对 main 改了数据迁移（`backend/crates/janus-migrations/src/`）时，必须建在最新的 main 之上，迁移的版本号才会接在 main 后面；合并回 main 时版本号也不能变，见合并前检查第 13 条。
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

3. **审查**：对这次要发的改动（上一次发布之后的提交，包括别的会话已经合进 main、还没审过的）运行 Claude Code 内置的 `/code-review medium`。它起新的子 Agent 审查，写代码的会话不审自己的代码；审什么、怎么报按仓库根目录的 [`REVIEW.md`](../../REVIEW.md)。修掉它确认的问题，再做下一步的验证。修完只看修的那几处，不再整轮重审，一轮接一轮地审下去只会在 Nit 上打转。跑不了 `/code-review` 的 Agent 照 `REVIEW.md` 自己审一遍。
4. **验证**：`just e2e` 必须通过。有页面操作的在[虚拟机](20261223-e2e_vm.md)里跑，本机锁着屏、显示器睡着都不影响结果。发布前还要按合并前检查第 12 条运行 `just e2e --packaged --real`；用户明确说不跑时不跑，并在 change log 提交的说明里写明跳过了它、之前跑过哪些检查。只在 CI 满载时偶发、单独重跑能通过的失败，对照 `LESSONS.md` 的未解决项判断，新出现的记进去。
5. **写 change log**：在 `CHANGELOG.md` 最上面写这一版的一节（规则见[发布](#release)，同时把第 11 个版本归档并进「更早的版本」），单独一个提交，提交说明是 `Write the change log for <版本>`。
6. **先推提交，再打标签**：推送前再 `git fetch`，main 动过就先 rebase。标签所在提交只改了 `.claude/` 时没有 CI，Release 等不到它，不要只为这样的提交打标签。打完标签后别的会话照常可以推 main：推送到 main 的 CI 互不取消（见[持续集成](#ci)）。
7. **看到结果再收尾**：`gh run list` 找到这次的 CI 和 Release，等 Release 结束（本机运行器先跑完 CI，再打包，最后读 CI 的结论并发布），用 `gh release view <标签>` 确认附件齐全（5 个）。本机运行器离线时两条工作流都在排队，等它回来。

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
2. 在 `CHANGELOG.md` 里把这批改动的各个 RC 小节合并进稳定版那一节，删掉 RC 小节。稳定版的版本号照常用转正当天的日期：同一天转正时就是 RC 去掉 `-rc.<序号>` 的那个（`2026.11.26.12-rc.3` 转正为 `2026.11.26.12`），之后哪天转正都比 RC 新，装着 RC 的 Mac 换到稳定版渠道就能收到。
3. 按[稳定版](#release_steps)的步骤发布。选了测试版的 Mac 不会自动换到它，会留在最后一个 RC 上，更新渠道的说明里写着稳定版已经有哪个版本。告诉用户：想用转正后的版本，在「设置 › 关于」把更新渠道换成「稳定版」。
4. 删掉远端和本地的 `rc/<名字>` 分支（`git push origin --delete rc/<名字>`）。RC 的标签和 prerelease 留着，是测试过的记录。

### 发布失败时

- **CI 没通过，Release 等不到它**：在 main（测试版在 `rc/` 分支）上修好再发。推送过的标签不再用，改用下一个序号；用 `gh release view <标签>` 确认那个标签没有 Release，用户同意后删掉它（`git push origin --delete <标签>`）；没发布出去的那一节 change log 并入新版本的一节，提交说明里写明原因。
- **偶发失败**：先看是不是 `LESSONS.md` 未解决项里记过的，或单独重跑能通过。重跑 CI 用 `gh run rerun <CI 的 run id> --failed`：只重跑失败和被取消的任务。Release 的 `publish` 因为 CI 失败或还没跑完而失败时，CI 通过后再 `gh run rerun <Release 的 run id> --failed`：只重跑没成功的任务，`publish` 用的还是这次运行已经上传的安装包，不重新打包。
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

Node.js 部分的 `content` 是它所有文件内容和符号链接的哈希，同时写进应用的 `Contents/Resources/update-parts.json`。已安装应用的这个值与新版本相同时，更新器不下载 Node.js，直接复制本机的。`CHANGELOG.md` 里这个版本的一节同样由 `release-notes.sh` 取出，写进应用的 `Contents/Resources/release-notes.md`，关于页的「更新内容」据此显示[当前版本更新了什么](../architecture/20261031-frontend.md#release_notes)，不联网也有。打包时用 `COPYFILE_DISABLE=1` 和 `--no-mac-metadata`，压缩包里没有 AppleDouble 文件和扩展属性，解开后正好是签过名的文件。

<a id="signing"></a>
## 签名

`package.sh` 用 `JANUS_SIGN_IDENTITY`（钥匙串中证书的名字或 SHA-1，可用 `JANUS_SIGN_KEYCHAIN` 指定钥匙串）签名，没有设置时做 ad-hoc 签名。两者都不经过 Apple 公证。包里的程序（`janus-server`、`janus-code-mode`、`janus-apple`）先各自签名，再签整个应用，最后 `codesign --verify --deep --strict` 一起校验。

- **固定的自签名证书**：`frontend/macos/scripts/make-signing-cert.sh` 生成一张自签名的代码签名证书，默认保存在 `~/.config/janus/signing/`（不进仓库，也不在 Janus home：它是发版者的私钥，不是 Janus 的运行数据），并打印把它存成 Actions secrets `MACOS_SIGNING_P12`、`MACOS_SIGNING_PASSWORD` 的 `gh secret set` 命令。之后所有版本的指定要求都是 `identifier "io.github.duoyuli.janus" and certificate leaf = H"<证书 SHA-1>"`：macOS 把各个版本当作同一个应用，权限不会在更新后丢失；更新器也只接受满足这个要求的新版本。证书只生成一次，换证书后已安装的应用会拒绝更新，需要手动安装一次 DMG。
- **当前状态**：2026-11-18 生成了证书（SHA-1 `8D33F46FC46CC39DF847279A275A475666365A93`，私钥只在生成它的机器上，2026-11-21 起在 `~/.config/janus/signing/`，之前在 `~/.janus/signing/`，要手动移过去），并存为 Actions secrets；此后的发布都用它签名。同一版本（2026.11.18.5）把 bundle ID 从 `local.janus.app` 换成了 `io.github.duoyuli.janus`：签名身份本来就要变一次，一起换只让用户重新授权一次。应用的偏好设置（语言、外观、上次打开的设置页等）按 bundle ID 保存，换 id 后恢复默认，不做迁移；Janus home 中的数据不受影响。工作流把证书导入临时钥匙串并加进用户的钥匙串搜索列表（不在搜索列表中时，即使指定 `--keychain`，`codesign` 也找不到私钥），再从 `security find-identity` 输出中带编号的那一行取证书的 SHA-1：自签名证书不被系统信任，会列在「Matching identities」而不是「Valid identities」中，`codesign` 仍能用它签名。
- **ad-hoc**：没有配置 secrets 时使用。指定要求是二进制的 `cdhash`，每次构建都不同。更新器无法校验签名者，只依靠 HTTPS 和 SHA-256。
- **第一次安装**：自签名证书不被 Gatekeeper 信任，从浏览器下载的 DMG 第一次打开仍要在「隐私与安全性」中允许，见[部署方案](20261031-deployment.md#macos_app)。之后在应用内更新，不再需要。

以后有了 Developer ID 证书，把 `JANUS_SIGN_IDENTITY` 换成它、加上 `--options runtime`，并在工作流中增加 `notarytool` 公证和 `stapler` 步骤。设计取舍见 [ADR：应用内增量更新](../decisions/20261102-in_app_updates.md)。

<a id="local_runner"></a>
## 本机运行器

维护者的 Mac 上常驻一个自托管运行器，标签 `[self-hosted, macOS, ARM64, janus-local]`，CI 和 Release 的所有任务都只排在它上面，不用 GitHub 托管的运行器。它一次执行一个任务，通常按排队的先后；离线时任务一直排着，它回来后接着跑，没有别的机器兜底。决策和取舍见 [ADR：本机运行器](../decisions/20261124-local_runner_fallback.md)和 [ADR：只用本机运行器](../decisions/20261219-local_runner_only.md)，风险见[安全边界：本机运行器](20261213-security_sources.md#local_runner)。

**Pull Request 不跑 CI**：在本机运行器上跑 Pull Request，等于让别人的代码在维护者的机器上执行，所以工作流不监听 `pull_request`，Dependabot 的 Pull Request 也一样。合并前维护者在本机验证（见[依赖更新](#dependency_updates)），合并后推到 main 的 CI 照常运行。

**用机器上的工具**：Rust 按 `backend/rust-toolchain.toml`（见 [Rust 版本](#rust_toolchain)，rustup 把它装在旁边，不改维护者的默认工具链），Cargo 走机器上的 mbx shim；Swift、Node.js、`gh` 和 `python3` 都用机器上的。机器上只有命令行工具、没有 Xcode 时，Swift Testing 的宏插件要显式指定路径，构建和测试两步的额外参数由 `frontend/macos/scripts/swift-test-flags.sh` 给出（`just test-mac` 用的是同一个脚本，装了 Xcode 时参数为空）；签名步骤改过的钥匙串搜索列表在最后一步恢复。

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

`svc.sh` 生成的 LaunchAgent 默认带 `SessionCreate`，任务跑在脱离图形登录会话的新会话里，所以要关掉它。应用测试里检查真实窗口滚动的用例（`SessionScrollTests` 的 `aConversationKeepsThePlaceThePersonScrolledTo`）在锁屏或显示器睡着时会自己跳过，因为这时窗口没有显示周期（空闲的机器先关显示器、再锁屏，只看锁屏会在中间这段误报失败）；在脱离图形会话的会话里它查不到锁屏状态，照跑并失败。2026-11-24 本机运行器第一次接手应用测试时机器正锁着屏，就是这样误报了失败；关掉 `SessionCreate` 之后同一个用例在锁屏时跳过，在两种会话里各跑一次对照过。重装服务（`svc.sh uninstall` 再 `install`）后要重新改一次。锁屏时 CI 不检查这个用例；发布前的 `just e2e` 在虚拟机里一定会检查它，见[在虚拟机里跑的测试](20261217-macos_tests.md#mac_window_tests)。

运行器启动时的 `PATH` 在 `config.sh` 运行时记进 `.path`，要包含 `cargo`、`swift`、`node`、`gh` 和 `python3`。查看状态用 `./svc.sh status` 或 `gh api repos/duoyuli/Janus/actions/runners`。

**撤掉**：`./svc.sh stop && ./svc.sh uninstall`，再用 `./config.sh remove --token <移除令牌>` 注销（令牌来自 `gh api -X POST repos/duoyuli/Janus/actions/runners/remove-token`），最后删除目录。撤掉后 CI 和 Release 没有机器可用，任务一直排队；要恢复，换一台机器照上面的步骤装上同样的标签。
