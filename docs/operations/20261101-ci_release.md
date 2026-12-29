# CI 与发布

推送后自动检查什么，怎样发一个稳定版或测试版。检查、发布前的验收和发布各管什么，见[三关](20261031-testing.md#where_tests_run)；为什么这样发布，见[决策：怎样发布和更新](../decisions/20261223-releases.md)。

<a id="ci"></a>
## 检查

[`ci.yml`](../../.github/workflows/ci.yml) 在推送到 `main` 和 `ci/` 开头的分支时跑，不启动整个产品：

```mermaid
flowchart LR
  repo[Ubuntu：文档库、格式、架构测试、脚本的测试]
  clippy[Windows：Clippy]
  build[Windows：编译服务和测试] --> tests[后端测试，分 4 份]
  app[Windows：编译应用，单元测试和源码测试]
```

- **每个提交都跑全部**，不按改了哪些文件挑：挑错了就漏测。
- 合并前想先看结果，推到 `ci/<名字>` 分支；再推一次，旧的一轮自动取消。`main` 上的每一轮都跑完。
- **同一个提交在 `ci/` 分支上整套通过，快进到 `main` 时不再跑**（[`ci_passed.py`](../../.github/scripts/ci_passed.py)）。跳过的运行也显示成功，但不算证据：每个任务都真的跑过才算。查不到就照常跑。要再跑一遍，点「Re-run all jobs」。
- **红了就发不了版**：[测过的标记](20261228-release_flow.md#tested)要它在同一个提交上整套通过，Windows 的验收不重跑它查的东西。
- 别人的 crate 编译出来的留到下一轮用，只有 `main` 写得进去。所以改了依赖或编译器后，`main` 上即使跳过测试，也会编译一次把缓存填上。Janus 自己的每次重新编译。
- Pull Request 不触发，由维护者在本机验证后合并。

<a id="ci_mac"></a>
### Mac 的检查

[`ci-mac.yml`](../../.github/workflows/ci-mac.yml) 和上面同时开始，单独一个工作流，Windows 和 Ubuntu 的结论不等它。只有一个任务，排到一次就跑完：Clippy、后端测试、编译应用和它的测试、只有 Mac 能跑的脚本测试。机器和 Xcode 跟打正式包的一样。

**这种机器不一定排得到。** 约 15 分钟没排到，GitHub 就取消任务。[`no-mac.yml`](../../.github/workflows/no-mac.yml) 随后重跑一次，这次不再排队，直接通过：

- **绿色不等于在 Mac 上测过。** 没排到时，运行里有一个成功的「No Mac was free」，摘要写着「没排到 Mac，这次没测」。`just mark-tested` 也会说。
- **应用测试只编译，不运行。** 在这种机器上，主线程上的测试偶尔一直停着，没有输出，原因还没查明。**明确接受**：应用测试弄坏了，推送后看不出来，要等本机的 `just test-mac` 或发布前的 `just e2e`。
- **只有没排到机器才这样。** 排到以后编译失败、测试失败或超时，都是红的。
- 不自动再排。想再排一次，点「Re-run all jobs」。
- 漏掉的由发布前的 `just e2e` 补：它在本机把这里查的都跑一遍，还运行应用测试，不论这里排到没有。
- 不用 Intel 的机器，[为什么](../decisions/20261228-release_machines.md#mac_checks)。

<a id="rust_toolchain"></a>
### Rust 版本

[`rust-toolchain.toml`](../../backend/rust-toolchain.toml) 写定一个版本，本地、托管机器和打包都用它，新的稳定版不会让本地通过的提交在别处被新的诊断挡住。升级：改 `channel`，跑 `just lint` 和 `just test`，修掉新的诊断，单独一个提交。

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
| 测试版（RC） | 同上加 `-rc.<序号>` | `rc/<名字>` 分支 | prerelease |

- 两个渠道互不更新，用户自己换渠道才跨过去。
- 日期用发布当天的真实日期，同一天再发就加序号。推送过的标签不再用，没发布成功的也一样。
- 测试版的版本号必须比最新的稳定版新，否则换到测试版渠道的应用收不到。改了数据迁移的，还必须在最新的 main 之上。
- 标签不合规矩、缺更新记录、提交没有[测过的标记](20261228-release_flow.md#tested)时，打包之前就失败（[`release-channel.sh`](../../.github/scripts/release-channel.sh)）。

<a id="release"></a>
## 更新记录

- 每一版在 [`CHANGELOG.md`](../../CHANGELOG.md) 里有一节 `## <版本>`，和标签一致。没有就不能发布。
- Release 的说明和两端应用里的「更新内容」都由它生成，不另写（[`release_notes.py`](../../.github/scripts/release_notes.py)），所以分组、顺序、平台和文字到处一样。应用只显示界面语言的那一份，GitHub 上中文展开、英文折叠。
- 写用户看得到的变化，和缺陷修复、性能、稳定性；纯内部的重构不写。

写法，不合的在打包之前就被拦下，报错写明是哪一行：

- **先写完中文，空一行，再写英文。** 两边的小节标题和各类条目的数量要一样。
- **条目按开头的词分组**：「新功能：」「改进：」「修复：」（New、Improved、Fixed），别的归「其他」，开头的词留着。一条就是一段，照原文显示，第一句写清变了什么。
- **只在一个平台上有的，放在单独一行的 `**Mac**` 或 `**Windows**` 下面**，会标在条目上；两边都有的放在 `**Mac 和 Windows**`（`**Mac and Windows**`）下面，或不写标题。标题里可以用括号加注。别的小节标题不能用。

保留几版：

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
4. 写更新记录，单独一个提交：`Write the change log for <版本>`。
5. 验证：`just e2e --packaged --real` 和 `just e2e-windows run`，测同一个提交，中间不改工作区。跑哪些场景[由脚本定](20261229-release_scope.md)，先 `git fetch --tags`；改动大时两条都加 `--all`。先把它推到 `ci/<名字>`，CI 和它们同时跑。两个参数都不能省，少一个就打不了标记。偶发失败先对照 `LESSONS.md` 的未解决项。
6. 推提交，[打测过的标记](20261228-release_flow.md#tested)，再打标签。推之前再 `git fetch`，main 动过就 rebase，换了提交要重新测。
7. 等 Release 结束，用 `gh release view <标签>` 确认 Mac 的 5 个附件和随后补上的 [Windows 文件](20261228-release_flow.md#windows_release)都在。GitHub 一直排不到或用不了时，[在本机发](20261229-release_local.md)。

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

打标签之后的事由工作流做：怎样算测过，排队、重跑和失败时怎么办，见[发布工作流和签名](20261228-release_flow.md)；GitHub 用不了时，见[从维护者的 Mac 发布](20261229-release_local.md)。
