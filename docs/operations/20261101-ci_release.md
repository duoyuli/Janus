# CI 与发布

推送怎样被检查，怎样发一个稳定版或测试版。Mac 的 CI 和发布只在维护者 Mac 上的[本机运行器](#local_runner)上跑，[Windows 的检查](20261227-windows.md#ci)在 GitHub 托管的机器上；为什么这样发布，见[决策：怎样发布和更新](../decisions/20261223-releases.md)。

<a id="ci"></a>
## 持续集成

[`ci.yml`](../../.github/workflows/ci.yml) 在推送到 `main` 和 `rc/` 分支时跑：编排器的格式、Clippy 和测试，应用的构建和测试。整次运行的结论就是 CI 的结论。

- Pull Request 不跑，由维护者在本机验证后合并。只改 `.claude/` 的推送也不跑，所以不要给这样的提交打标签，发布等不到它的 CI。
- 推送之间互不取消：标签所在的提交总有自己的结论。
- `just test-mac` 在本机构建应用和测试包，在[虚拟机](20261223-e2e_vm.md#vm_run)里跑全部 Swift 测试。虚拟机不可用时 CI 失败。
- 发布前在本机跑完整的 `just e2e`。

<a id="rust_toolchain"></a>
### Rust 版本

[`rust-toolchain.toml`](../../backend/rust-toolchain.toml) 写定一个版本，本地、CI 和打包都用它，新的稳定版不会让本地通过的提交在 CI 上被新的诊断挡住。升级：改 `channel`，跑 `just lint` 和 `just test`，修掉新的诊断，单独一个提交。

<a id="dependency_updates"></a>
### 依赖更新

Dependabot 每周给每类依赖开一个合并的 Pull Request，安全更新另开。

- **不用 `=` 钉死版本**，由架构测试检查。锁定靠 `Cargo.lock` 和 `--locked`，钉死只会让修复升不上来。
- **合并前在本机验证**：`just lint` 和 `just test`；动了浏览器测试的包，加跑 `just e2e-browser`；动了管家的 sidecar，加跑 `just e2e`，因为它决定用户装到的版本。
- `cargo audit` 这类工具要下载自己和漏洞库，是新的来源，加进来先写决策。

<a id="channels"></a>
## 两个渠道和版本号

| 渠道 | 标签 | 打在哪里 | 发布为 |
| --- | --- | --- | --- |
| 稳定版 | `v<年>.<月>.<日>[.<序号>]` | main 上的提交 | GitHub 的最新 Release |
| 测试版（RC） | 同上加 `-rc.<序号>` | `rc/<名字>` 分支；提交没在它或 main 上推送过就没有 CI，发布会失败 | prerelease |

- 两个渠道互不更新，用户自己换渠道才跨过去。
- 日期用发布当天的真实日期，同一天再发就加序号。推送过的标签不再用，没发布成功的也一样。
- 测试版的版本号必须比最新的稳定版新，否则换到测试版渠道的应用收不到。改了数据迁移的，还必须在最新的 main 之上。
- 标签不合规矩时，打包之前就失败（[`release-channel.sh`](../../.github/scripts/release-channel.sh)）。

<a id="release"></a>
## 更新记录

- 每一版在 [`CHANGELOG.md`](../../CHANGELOG.md) 里有一节 `## <版本>`，和标签一致。它就是 Release 的说明和应用里的「更新内容」，没有就不能发布。
- 写用户看得到的变化，和缺陷修复、性能、稳定性；纯内部的重构不写。先中文，空一行，再英文；节内不用二级标题。
- 只留最近 10 个版本，一个版本的几个 RC 算一个。写新的一节时，把第 11 个原样移到 `docs/changelog/` 里那个月的归档最上面，再把还在的新功能并进最后的「更早的版本」，改掉那里的截止版本。

<a id="release_steps"></a>
## 发布步骤

用户说了要发布才做，之后的推送、打标签由 Agent 完成。用户没说发稳定版还是测试版时，先问。

### 每次都做

1. 不在主工作区里改，建一个 worktree，发布成功后删掉：

   ```sh
   git fetch && git worktree add ../Janus-<名字> -b <分支> origin/main
   git worktree remove ../Janus-<名字> && git branch -D <分支>
   ```

2. 提交前把作者邮箱设成 GitHub 的 noreply 地址，只设环境变量；用真实邮箱，推送会被拒绝：

   ```sh
   export GIT_AUTHOR_EMAIL="$(gh api user --jq '"\(.id)+\(.login)@users.noreply.github.com"')"
   export GIT_COMMITTER_EMAIL="$GIT_AUTHOR_EMAIL"
   ```

3. 审查上次发布之后的全部改动：`/code-review medium`，照 [`REVIEW.md`](../../REVIEW.md)。修掉确认的问题，只复看修的那几处，不整轮重审。
4. 验证：`just e2e`，发布前再加 `just e2e --packaged --real`。用户说不跑时，在提交说明里写明跳过了什么。偶发失败先对照 `LESSONS.md` 的未解决项。
5. 写更新记录，单独一个提交：`Write the change log for <版本>`。
6. 先推提交，再打标签，这样 CI 排在打包前面。推之前再 `git fetch`，main 动过就 rebase。
7. 等 Release 结束，用 `gh release view <标签>` 确认 Mac 的 5 个附件和随后补上的 [Windows 文件](#windows_release)都在。运行器离线时排队，GitHub 最多等 24 小时，超过就取消，上线后要重跑。

### 稳定版

```sh
git push origin <分支>:main
git tag v2026.11.27 && git push origin v2026.11.27
```

### 测试版

1. 从最新的 main 开 `rc/<名字>`，在上面改动、验证、写 `## <版本>-rc.1` 一节。
2. 推送并打标签；再改一轮就在同一分支上打 `-rc.2`：

   ```sh
   git push origin rc/<名字>
   git tag v2026.11.27-rc.1 && git push origin v2026.11.27-rc.1
   ```

3. 确认 `gh release view <标签> --json isPrerelease` 是 `true`。告诉用户只有选了测试版渠道的应用会收到。

### 测试版转稳定版

照「每次都做」，其中：

1. 在审查和验证之前，把 `rc/<名字>` 合进从 main 开的分支，它的数据迁移版本号不能变；main 上后来加的迁移接在它后面。
2. 写更新记录时，把各个 RC 的小节合并成稳定版的一节，删掉 RC 小节，日期用当天的，按稳定版推送和打标签。
3. 告诉用户：跟随测试版的 Mac 要自己把渠道换成稳定版才会收到。
4. 删掉 `rc/<名字>` 分支，RC 的标签和发布留着。

### 失败时

- **CI 没跑完或偶发失败**：`gh run rerun <CI 的 run id> --failed`，通过后再 `gh run rerun <Release 的 run id> --failed`，用已经打好的包。
- **CI 真的没通过**：在分支上修好，用下一个序号重发，把没发出去的一节并进新的一节。旧标签确认没有 Release、用户同意后再删。

- **Windows 的任务没通过**：Mac 的已经发出去，不受影响。偶发的用同一条 `--failed` 命令重跑；试更新用的包只留一天，过后要用 `--job` 从打包重跑。真的有问题就等下一版。

手动运行 Release 工作流只打 DMG，不发布，用来试打包；试 Windows 安装包运行 [`windows-package.yml`](../../.github/workflows/windows-package.yml)。

<a id="windows_release"></a>
### Windows 安装包

打标签后不用另做什么：同一个工作流打包、真的装一遍，等 Mac 的 Release 建好，本机运行器再给更新清单签名，加上安装包、更新文件、`SHA256SUMS-windows.txt` 和安装说明。

- `releases.win.json` 最后传：应用看到它时，别的文件已经齐了；没有它的 Release，Windows 应用当作没有。
- 会多打两个带临时钥匙的包，只用来试更新，不发布。正式包不收它们签的更新，所以对它只试安装和拒绝。
- 差分是和同一渠道里上一个有 Windows 文件的版本比的，第一次没有。
- 重跑 `publish` 会写掉 Windows 的安装说明，之后把 `Publish for Windows` 也重跑一次。

<a id="windows_keys"></a>
**更新签名的钥匙**：第一次发 Windows 版之前，由维护者在自己的 Mac 上做一次。没有公钥时，打标签后 Windows 的任务在第一步就停下，Mac 版不受影响。

```sh
python3 -I frontend/windows/scripts/update_signing.py make
git add frontend/windows/update-keys.json   # 只有公钥
```

- 两把私钥写进 `~/.config/janus/signing/`：`windows-update.pem` 在用，`windows-update-spare.pem` 备用。已经有了就不覆盖。两把都丢了，装出去的应用收不到更新，可以另拷一份到别处。
- 在用的坏了或要换：把备用的拷成 `windows-update.pem`，用它签下一版；那一版的 `update-keys.json` 换成备用的和新生成的一把。

<a id="signing"></a>
## 签名和更新部分

- 每个版本用同一张自签名证书签名，由 [`make-signing-cert.sh`](../../frontend/macos/scripts/make-signing-cert.sh) 生成一次，私钥在维护者的 `~/.config/janus/signing/` 和 Actions secrets 里。换证书后，已装的应用会拒绝更新，要手动装一次。没有证书时是 ad-hoc 签名，更新器无从核对签名者。
- 应用更新时分两部分下载：不含 Node.js 的应用和 Node.js，`update.json` 写着各自的哈希，Node.js 没变就沿用本机的（[`package.sh`](../../frontend/macos/scripts/package.sh)）。
- 打标签发布时必须有 `JANUS_GITHUB_CLIENT_SECRET`，它编进服务，给管家的 GitHub 连接器用。

<a id="local_runner"></a>
## 本机运行器

风险和为什么不跑 Pull Request，见[安全边界](20261213-security_sources.md#local_runner)。换机器或重装时：

```sh
# 在仓库根目录用运行器的账号准备应用测试的虚拟机
just e2e-vm setup

# 先让外部贡献者的工作流一律先审批，再让运行器上线
gh api -X PUT repos/duoyuli/Janus/actions/permissions/fork-pr-contributor-approval -f approval_policy=all_external_contributors

# 路径会出现在公开的日志里，装在不带用户名的地方
mkdir -m 700 /Users/Shared/janus-actions-runner && cd /Users/Shared/janus-actions-runner
V=2.338.2
curl -fsSL -o runner.tar.gz https://github.com/actions/runner/releases/download/v$V/actions-runner-osx-arm64-$V.tar.gz
shasum -a 256 runner.tar.gz   # 和 https://github.com/actions/runner/releases/tag/v$V 里 osx-arm64 的核对
tar xzf runner.tar.gz && rm runner.tar.gz
./config.sh --url https://github.com/duoyuli/Janus --name janus-local-mac --labels janus-local --unattended --replace \
  --token "$(gh api -X POST repos/duoyuli/Janus/actions/runners/registration-token --jq .token)"
./svc.sh install
plutil -replace SessionCreate -bool false ~/Library/LaunchAgents/actions.runner.duoyuli-Janus.janus-local-mac.plist
./svc.sh start
```

- 关掉 `SessionCreate`，让运行器使用登录用户的会话。重装服务后要再改一次。
- 运行 `config.sh` 时的 `PATH` 会被记下来，要能找到 `just`、`cargo`、`swift`、`node`、`gh` 和 `python3`。
- 查看状态：`./svc.sh status`。撤掉：`./svc.sh stop && ./svc.sh uninstall`，再 `./config.sh remove --token <移除令牌>`。撤掉后 CI 和发布都没有机器可用。
