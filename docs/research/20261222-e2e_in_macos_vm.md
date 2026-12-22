# 2026-12-22 在 macOS 虚拟机里跑锁屏时跑不了的界面测试

> 上级索引：[研究文档索引](index.md)

- 日期：2026-12-22。
- 状态：方案，还没有试验，也没有安装任何东西。开始前由维护者确认[待确认的事](#to_confirm)。
- 对象：产品端到端测试和 `just test-mac` 里锁屏时跑不了的检查，以及用本机虚拟机补上它们的做法。
- 信息来源：`rc/projects` 分支 8cc4c90d 的测试代码、维护者 Mac 的只读检查、Tart 和镜像仓库的文档与 issue、macOS 27 的软件许可协议，以及微软、GitHub 和 Parallels 关于 Windows 的文档。
- 范围限制：许可协议只读到搜索结果里的摘录。没有实测的内容标为「未确认」。

## 结论

- 锁屏时真正跑不了的只有 4 处检查，其余场景不用虚拟机，锁着屏也能打开应用跑。
- 用 Tart 在维护者的 Mac 上开一个不显示窗口、自动登录、不锁屏的 macOS 虚拟机，有希望补上这 4 处。
- 最关键的一点未确认：外面锁屏时，虚拟机里的滚动和动画是否照常。先做一次小试验，通过了再接进发版流程。
- 这个虚拟机解决不了 Windows：Tart 只能运行 macOS 和 Linux。Janus 也还没有 Windows 版，现在没有东西可测，以后的做法见 [Windows 怎么测](#windows)。

<a id="what_a_locked_screen_stops"></a>
## 锁屏影响哪些测试

锁屏或显示器睡着时，窗口服务器不给窗口显示周期，依赖它的滚动、弹出层和动画不会进行。应用的截图由应用自己渲染，不受影响：v2026.12.22.1-rc.6 就是锁着屏跑完整套产品场景的。

| 检查 | 位置 | 锁屏时 |
| --- | --- | --- |
| 打开长对话后马上往上滑 | `frontend/macos/e2e/scenarios/chats.py`，场景 `long-chats` | 跳过并写进报告 |
| 管家对话里点开图片看大图 | `frontend/macos/e2e/scenarios/steward.py`，场景 `steward` | 弹出层没出来时跳过并写进报告 |
| 大图的缩放（菜单、双击、⌘0、⌘-） | 同上 | 跳过并写进报告 |
| 真实窗口里会话的滚动位置 | `frontend/macos/Tests/JanusTests/SessionScrollTests.swift` | 测试停用 |

`caffeinate -d` 只能防止显示器睡着，挡不住手动锁屏，也不能解锁。

## 通行的做法

| 做法 | 优点 | 代价 | 结论 |
| --- | --- | --- | --- |
| 应用自己渲染画面，少依赖屏幕 | 锁屏也能跑，不占用屏幕 | 验证不了真实窗口的滚动、弹出层和动画 | 已经在用，继续 |
| 本机的 macOS 虚拟机 | 不买机器；有自己的桌面；每次可以从干净的系统开始 | 占约 36 GB 磁盘；多一套镜像要维护 | 先试 |
| 单独一台不锁屏的测试机 | 最接近真实使用 | 要买机器和维护；运行器要搬过去 | 虚拟机不行时再考虑 |

虚拟机还能覆盖现在没测过的两件事：在干净的系统上第一次安装，以及 Codex 第一次操作电脑时的系统授权。OpenAI 的操作电脑程序能不能在虚拟机里运行，未确认。

## 查到的事实

- **工具**：[Tart](https://github.com/openai/tart) 基于 Apple 的 Virtualization.framework，查询时的最新版本是 2.43.0。[许可证](https://raw.githubusercontent.com/openai/tart/main/LICENSE)是 FSL-1.1-ALv2，允许内部使用，只禁止拿它做竞品。
- **虚拟机数量**：[macOS 27 的许可协议](https://www.apple.com/legal/sla/docs/macOSGoldenGate.pdf)允许为开发和测试在一台 Mac 上另外运行最多 2 个 macOS 实例。
- **镜像**：[cirruslabs/macos-image-templates](https://github.com/cirruslabs/macos-image-templates) 有 macOS 27.3 的 `macos-golden-gate-vanilla`（下载约 30.7 GB，展开约 36 GB）和多带 Homebrew 等工具的 `macos-golden-gate-base`（约 33.7 GB，展开约 41 GB）。镜像已设好自动登录，关掉了锁屏、屏保、睡眠和 Gatekeeper。
- **维护者的 Mac**：M4 Max、64 GB 内存、macOS 27.3.1、磁盘剩余约 643 GB，接电源时系统不睡眠。
- **外面的登录状态**：启动 macOS 虚拟机需要登录钥匙串已解锁。维护者登录过、之后再锁屏[不影响启动](https://github.com/openai/tart/issues/1075)；重启后还没登录时启动不了。
- **动画**：虚拟机里 `CAMetalDisplayLink` 的回调[会停住](https://github.com/zed-industries/zed/pull/67490)，换成 `CVDisplayLink` 后正常。SwiftUI 的滚动和缩放动画会不会遇到同样的问题，未确认。
- **Tart 的已知问题**：在 macOS 27 上，`tart list` 每查一次磁盘镜像都会[泄漏内核对象](https://github.com/openai/tart/issues/1427)，反复调用可能让系统崩溃。脚本不轮询它；要列出时用 `tart list --source local --quiet`，并核对所用版本是否已经修复。

## 方案

### 第一步：小试验

目标是回答一个问题：外面锁屏时，虚拟机里这 4 处检查能不能通过。试验不改仓库里的代码。

1. 核对 Tart 发布包的 SHA-256 后安装，下载 `macos-golden-gate-vanilla`。`tart` 命令和镜像都放在仓库和 Janus home 之外。
2. 在本机构建服务、应用和测试，把构建结果和 `frontend/macos/e2e/` 等测试脚本以只读目录交给虚拟机。
3. 用 `tart run --no-graphics` 启动虚拟机。先在外面没锁屏时跑一遍，确认测试本身能在虚拟机里运行；再锁屏跑，连跑 10 遍。
4. 记录通过情况、用时、内存和磁盘占用。

通过的标准：锁屏时连跑 10 遍，4 处检查都实际执行并通过，没有一处被跳过。

达不到就停下，删掉虚拟机、镜像缓存（`~/.tart/`）和 Tart，把结果写进新的报告，再评估单独的测试机。

试验中要一并弄清的问题：

- 虚拟机里没有 Swift 工具链时，能不能直接运行构建好的 `SessionScrollTests`。不能的话改用 `macos-golden-gate-base`，或只在虚拟机里装命令行工具。
- `product.py` 现在总会先构建。在虚拟机里用现成的构建结果，可能要给它加一个参数。
- 测试需要的 Git、Python 3 和 Node.js，镜像里有没有，版本是否够用。

### 第二步：接进发版流程

试验通过后再做：

1. 写 ADR，更新[安全边界](../operations/20261213-security_sources.md)：新的下载来源、第三方镜像、虚拟机能读到什么。这部分单独提交。
2. 加一条 `just` 命令：从干净的镜像克隆一个虚拟机，只跑这 4 处检查，取回报告和截图，最后删掉克隆。
3. 写进[发布步骤](../operations/20261101-ci_release.md#release_steps)：本机照常跑整套，锁屏时跳过的检查由虚拟机补上。虚拟机启动不了时，照现在的做法把跳过的检查写进汇报。
4. 首次安装和 Codex 操作电脑的首次授权作为单独的任务，不和这一步一起做。

平时的测试和 CI 仍在本机跑，不搬进虚拟机。

<a id="windows"></a>
## Windows 怎么测

### 先要有 Windows 版

Janus 现在只有 macOS 版。要在 Windows 上测，得先做出 Windows 版：

- **界面**：Mac 应用用 SwiftUI 写成，有 268 个 Swift 文件，不能在 Windows 上运行，要另做一套。
- **服务**：后端有 37 个 Rust 文件（含测试）用到 Unix 专用的接口或 `/bin/sh`，涉及进程、信号、文件权限和本机通信，要逐个换成 Windows 的做法。钥匙串、开机启动和安装包也要另做。

[竞争定位报告](20261218-competitive_positioning.md)把 Windows 和 Linux 列为目前不做，先验证只支持 macOS 是不是致命的限制。已经有用户提出想要 Windows 版。维护者 2026-12-22 决定：先把 macOS 版打磨稳定，再做 Windows 版。

### 在哪里跑

| 做法 | 能测什么 | 代价和限制 |
| --- | --- | --- |
| GitHub 托管的 Windows 机器 | 编译、单元测试、不开界面的场景；有 x64 和 Arm 两种 | 公开仓库[免费、不限时长](https://docs.github.com/en/actions/reference/runners/github-hosted-runners)。要改掉「CI 只用本机运行器」的决定。能不能操作真实窗口未确认：同类的 Azure 托管机器[不支持](https://learn.microsoft.com/en-us/azure/devops/pipelines/test/ui-testing-considerations?view=azure-devops) |
| 本机的 Parallels Desktop 虚拟机 | 真实窗口的界面测试、首次安装 | Parallels 和 Windows 11 Pro 都要付费，[每个虚拟机一份 Windows 许可](https://support.microsoft.com/en-us/windows/options-for-using-windows-11-with-mac-computers-with-apple-m1-m2-and-m3-chips-cd15fd62-9b34-4b78-b0bc-121baa3c568c)。只能装 Arm 版 Windows，x64 程序靠模拟运行，里面用不了 WSL |
| 本机的 UTM 或 VMware Fusion 虚拟机 | 同上 | 能运行 Windows 11 Arm，但[不在微软的授权方案里](https://onarm.net/guides/run-windows-on-arm-on-mac)。VMware Fusion 是否已支持 macOS 27 未确认 |
| 一台 x64 的 Windows 电脑 | 最接近多数用户的环境 | 要买机器和维护 |

微软的页面写明授权的是 Parallels Desktop 18、19、20 和 M1 至 M3 芯片。维护者的 Mac 是 M4 Max，新版 Parallels 在它上面是否同样获得授权，购买前要再核对。

### 锁屏的问题一样有

Windows 的界面测试也要一个没锁屏的桌面。微软给自建测试机的[做法](https://learn.microsoft.com/en-us/azure/devops/pipelines/test/ui-testing-considerations?view=azure-devops)是：

- 设好自动登录，测试程序作为普通程序运行，不作为系统服务运行。
- 用远程桌面看过之后不直接断开，否则会锁屏；用 `tscon <会话编号> /dest:console` 把桌面交还给本机。

放在虚拟机里时照样设好，外面的 Mac 锁屏是否影响虚拟机里的画面，未确认，要像 macOS 虚拟机一样先试。

### 建议

1. macOS 版稳定之前，不为 Windows 装任何东西，先做 macOS 虚拟机的试验。
2. 开始做 Windows 版后，先用 GitHub 托管的 Windows 机器检查编译和不开界面的测试，这一步不花钱，也最早暴露移植的问题。
3. 有了界面再用 Parallels 虚拟机跑界面测试。
4. 正式发布前，在一台 x64 的 Windows 电脑上完整走一遍。

## 安全约束

- 不把维护者的账号、密钥、钥匙串、`~/.janus` 和各 Agent 的配置放进虚拟机。测试只用替身 Agent，不登录真实账号。
- 共享目录只读，只含构建结果和测试脚本。报告经 SSH 取回。
- 镜像由第三方制作，用户名和密码都是公开的 `admin`，并且关掉了 Gatekeeper。虚拟机只用默认的 NAT 网络，不开放给局域网，跑完就关。
- 镜像按摘要（digest）固定版本，不用 `latest`。
- 不想信任第三方镜像时，改用 Apple 的 IPSW 自己安装，再手动设好自动登录和不锁屏。这样更可靠，准备起来更费事。

<a id="to_confirm"></a>
## 待确认的事

1. 是否同意安装 Tart，并下载约 31 GB 的镜像来做小试验。
2. 用第三方镜像，还是用 Apple 的 IPSW 自己做。建议试验用第三方镜像，接进发版流程前再决定要不要换成自己做的。
