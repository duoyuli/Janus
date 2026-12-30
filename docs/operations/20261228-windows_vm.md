# 看 Windows 版的虚拟机

一台不开界面的 Windows 11（Arm64），在 Apple 芯片的 Mac 上用 QEMU 运行。它有三个用处：给一个提交，[编译并跑 Windows 的测试](#tests)，用来排查，或在 GitHub 用不了时代替它的[验收](20261227-windows.md#acceptance)；GitHub 用不了时[打包要发布的 Windows 版](20261229-release_local.md#release_windows)；用真实账号跑任务、自己看界面、试中文输入法、测首次安装。x64 程序在里面靠转译运行，所以它代替不了真实的 x64 电脑。为什么这样定见[决策](../decisions/20261223-e2e_in_vm.md#windows_vm)，下载来源和风险见[安全边界](20261228-security_dev_tools.md#windows_vm)。

<a id="setup"></a>
## 准备和删除

```sh
brew install qemu swtpm
python3 -I backend/e2e/windows_vm/winvm.py build --iso-url-file <文件>
python3 -I backend/e2e/windows_vm/winvm.py remove
```

- 镜像的下载地址 24 小时内有效，要自己从微软的下载页取，存进一个文件。版本和 SHA-256 写在 [`fetch.py`](../../backend/e2e/windows_vm/fetch.py)，微软换了镜像就要跟着改。
- 下载约 10 GB，做好后共占约 21 GB，运行时占约 10 GB 内存，内存不够时不启动。中断后再运行一次 `build` 会接着来；只有安装 Windows 那一步断了接不上，要按提示重来。
- 东西默认放在 `~/.local/share/janus/windows-vm/`，换地方的办法和[测试的虚拟机](20261223-e2e_vm.md#vm_place)一样。`remove` 删掉整个目录，自己放进去的文件也在内。
- Windows 的许可要自备：脚本不填密钥，但会替你接受许可条款，和首次登录时的「个人数据跨境传输」。

<a id="use"></a>
## 使用

全部命令用 [`winvm.py`](../../backend/e2e/windows_vm/winvm.py) 的 `--help` 看。

- **两层磁盘。** `clean/` 是只读的干净快照，`work/` 是它上面的改动；`reset` 丢掉改动，`verify` 核对快照没有变。
- **两个用户。** 普通用户开机自动登录，日常都用它；`ssh --admin` 用管理员。经 SSH 直接启动的程序没有窗口，要用 `open`。`start` 会关掉系统登录后弹出的「入门」窗口。
- **用完停掉。** 它一直占着内存。同时只有一台在运行，`status` 写着谁在用，`start --wait` 排队。
- **装自己的工具用副本。** `--copy <名字> new` 从干净快照分出一份，装好后 `stop`、`save`，以后 `reset` 回到装好的样子。干净的那份和别人的副本都不受影响；正在运行的不是自己选的那份时，`stop`、`ssh` 等命令会拒绝。
- **放凭据的顺序**：`give`，用完 `take-back`，再 `stop` 和 `reset`。不能省掉 `reset`：删掉的内容还留在磁盘文件里。

改了脚本，运行 `python3 -I backend/e2e/windows_vm/test_winvm.py` 和 `python3 -I backend/e2e/test_janus_tests.py`，它们不启动虚拟机。

<a id="tests"></a>
## 跑 Windows 的测试

```sh
just e2e-windows setup           # 第一次，或改了工具的版本：在副本 `janus` 里装好工具，预先编译依赖
just e2e-windows run [提交]      # 默认是当前提交，没提交的改动不带进去
just e2e-windows run --all       # 场景全跑，也试安装、更新和卸载
just e2e-windows run --only window --only scenarios:service-restart   # 只跑几组，冒号后面只跑一项
just e2e-windows run --only install                      # 只试安装、更新和卸载
just e2e-windows run --only lint --only app --only backend   # CI 查的，平时不跑
```

[`janus_tests.py`](../../backend/e2e/windows_vm/janus_tests.py) 把提交的文件传进去，编译服务和应用，再同时跑不开界面的场景和界面场景，用[真实的 Agent](20261227-windows.md#real_agents) 走一遍；改到安装、更新、打包或依赖时，还[打安装包](20261227-windows.md#install_check)试安装、更新和卸载。跑哪些场景[由脚本定](20261229-release_scope.md)，开始时写明。测完取回每步的日志、报告、截图和 Janus 崩溃时的内存转储（`dumps/`），停掉并还原虚拟机；`summary.md` 写着各步的结果和用时，GitHub 用不了时，`summary.json` 代替它的验收报告去[打「测过」的标记](20261228-release_flow.md#tested)。没过的界面场景[单独再跑一次](20261227-windows.md#acceptance)。前面的步骤没通过，靠它的就标「没跑」，不算通过。

- 默认要 16 GB 内存，另给本机留 6 GB；本机忙时用 `--memory` 少给一点，会慢。
- 测试开在虚拟机的桌面上，由普通用户跑。系统是中文的，和 GitHub 上英文的机器不同，所以[读系统文字的改动要在这里跑后端测试](20261227-windows.md#ci)。界面场景跑之前，中文输入法换成美式键盘，不然模拟的按键会先被它收走。
- 界面场景会真的按键，窗口必须在最前面，所以一个一个跑；只有标着 `beside` 的（不用真键盘鼠标和剪贴板）先几个同时跑。会打开菜单的标 `menus`：别的窗口一到前面，Windows 就收起菜单，所以同一组的窗口都开好才一起往下跑。见 [`scenario`](../../frontend/windows/e2e/scenarios.py)。Windows 默认不让后台启动的程序抢前台，这一步开始时先放开，只在这次登录里有效。
- **会打开窗口的几步轮流跑**：界面场景、试安装、真实的 Agent（它核对没有窗口弹出）。前一个没通过，后面的照样跑。
- **真实 Agent 的 npm 包有缓存**，存在下载目录的 `janus-npm-cache.tar`，还原虚拟机不影响它。安装照样走一遍、照样装 npm 上的最新版，包按 npm 给的校验值取用，删掉它只是下次慢一点。
- **转译偶尔会让应用崩溃，不是产品的问题。** .NET 释放了一段临时生成的代码，又在同一地址写上新的，转译却还在执行旧的，应用就带着一个从 `Application.Start` 抛出、前面没有 Janus 代码的 `IndexOutOfRangeException` 退出。x64 处理器自己保证代码和内存一致，不会这样；Arm 电脑上的用户有可能遇到。要认定是它，得在转储里看到：抛出异常的返回地址落在已经释放的代码里，再上一层正要调用的是同一段内存里新写的代码。只凭日志相像不算。
- 测不到的写在[接受的缺口](20261227-windows.md#gaps)。
