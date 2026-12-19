# ADR：CI 和 Release 只在本机运行器上跑，Pull Request 不跑 CI

- 状态：已采纳（accepted），记录于 2026-12-19。取代 [ADR：托管打包按需才排](20261203-release_hosted_on_demand.md)和 [ADR：CI 的托管 Mac 按需才排](20261217-ci_hosted_on_demand.md)，以及 [ADR：本机运行器](20261124-local_runner_fallback.md)中除第 1 条（注册本机运行器）和第 5 条（外部贡献者的工作流先审批）以外的各条。
- 相关文档：[CI 与发布](../operations/20261101-ci_release.md)、[安全边界：本机运行器](../operations/20261213-security_sources.md#local_runner)。

## 背景

到 2026-12-18，CI 和 Release 用两种机器：

- 编排器的检查和测试、Web 客户端的检查跑在 GitHub 的 `ubuntu-latest` 上，「CI result」「Close this run」和 Release 的 `publish` 也在 Linux 上。
- 应用测试和打包排在维护者 Mac 上的本机运行器（`janus-local`），本机离线 10 分钟后另起一次运行用 GitHub 的 `xcode-27`；Pull Request 的应用测试只用 `xcode-27`。

为了这条托管兜底，工作流里有 `leg` 输入、两个轮询本机状态的脚本（`ci-macos.sh`、`release-package.sh`）和它们共用的 `hosted-on-demand.sh`、一个在结论出来后取消自己运行的任务，以及按运行环境分支的步骤。托管机器上的 Swift 版本和本机不同，本机能编过的代码在那里可能编不过（12-17 的 `TourTape.swift`）；兜底一旦触发，运行页显示「已取消」，结论要去「CI result」里找。

用户 2026-12-19 要求去掉所有 GitHub 托管的运行器，只用本机运行器。

## 决策

1. **所有任务只排本机运行器**（`[self-hosted, macOS, ARM64, janus-local]`）：CI 的四个任务（编排器的 lint 和测试、Web 客户端、应用），Release 的 `dmg` 和 `publish`。本机离线时运行就在队列里等，不另起运行，也没有离线判断。
2. **Pull Request 不跑 CI**，Dependabot 的也一样（用户 2026-12-19 确认）。去掉 `pull_request` 触发和只为它存在的并发组。维护者合并前在本机自己验证。
3. **CI 的结论就是整次运行的结论**：去掉「CI result」和「Close this run」。四个任务互不依赖，推送时一起排进本机的队列。
4. **`publish` 排在 `dmg` 之后，只读一次 CI 的结论**：它在同一台本机运行器上，等 CI 会占住 CI 要用的机器（2026.12.02.9 的教训）。CI 的任务在推送提交时就已排队，早于标签触发的 `dmg`，轮到 `publish` 时通常已经跑完；没跑完就失败，提示 CI 通过后 `gh run rerun <Release 的 run id> --failed`。安装包从同一次运行的产物取。
5. **用本机已有的工具链**：Rust 按 `backend/rust-toolchain.toml`，rustup 只在缺这个版本时把它装在旁边，不改默认工具链；Cargo 经过本机的 mbx shim，复用上一次的编译产物。Node.js、Swift 和 `gh` 用机器上的。不再用 `Swatinem/rust-cache`、`actions/setup-node` 这类给托管机器准备的缓存和安装。

## 取舍

- **本机离线时 CI 和发布都停下**：以前离线 10 分钟后改用托管机器，现在等维护者的 Mac 回来。换来的是一种机器、一个 Swift 版本、运行页的状态就是结论，工作流和脚本少了 350 多行。
- **Pull Request 没有自动检查**：在本机跑 Pull Request 等于让别人的代码在维护者的机器上执行，是扩大信任边界，这次不做；在托管机器上跑又回到两种机器。现在的 Pull Request 几乎都来自 Dependabot，维护者合并前本来就要在本机验证（`just test`、`just e2e`）。以后要给 Pull Request 跑检查时，另写 ADR。
- **编排器改在 macOS 上测**：以前放在 Linux 上，是因为 Linux 运行器不用排队、核数更多。现在所有任务在一台机器上依次跑，一次 CI 比以前长；编排器的测试本来就在 macOS 上跑（`just test`），产品也只在 macOS 上运行。
- **`publish` 不等 CI**：只有一台运行器时，等待只会占住 CI 需要的机器。标签和提交一起推送、GitHub 没按排队顺序派任务时，`publish` 会失败一次，要手动重跑。

## 后果

- 两个工作流里没有 GitHub 托管的运行器，也没有 `leg` 输入和另起运行的逻辑；Release 的令牌从 `actions: write` 降为 `actions: read`。
- 维护者的 Mac 除了应用测试和打包，还要跑编排器和 Web 客户端的检查，都是维护者自己推送的代码。
- Pull Request 不在任何机器上跑工作流；外部贡献者的工作流先审批这项仓库设置不变，它挡的是在 Pull Request 里自己加上触发条件的工作流。
