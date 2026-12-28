# 看 Windows 版的虚拟机

一台不开界面的 Windows 11（Arm64），在 Apple 芯片的 Mac 上用 QEMU 运行。自动检查都在 [GitHub 的机器](20261227-windows.md)上跑，这台只做那里做不了的：用真实账号跑任务、自己看界面、试中文输入法、测首次安装。x64 程序在里面靠转译运行，所以它代替不了真实的 x64 电脑。为什么这样定见[决策](../decisions/20261223-e2e_in_vm.md#windows_vm)，下载来源和风险见[安全边界](20261228-security_dev_tools.md#windows_vm)。

<a id="setup"></a>
## 准备和删除

```sh
brew install qemu swtpm
python3 -I backend/e2e/windows_vm/winvm.py build --iso-url-file <文件>
python3 -I backend/e2e/windows_vm/winvm.py remove
```

- 镜像的下载地址 24 小时内有效，要自己从微软的下载页取，存进一个文件。版本和 SHA-256 写在 [`fetch.py`](../../backend/e2e/windows_vm/fetch.py)，微软换了镜像就要跟着改。
- 下载约 10 GB，做好后共占约 21 GB，运行时占约 10 GB 内存，内存不够时不启动。中断后再运行一次 `build` 会接着来；只有安装 Windows 那一步断了接不上，要按提示重来。
- 东西都放在 `~/.local/share/janus/windows-vm/`，用 `JANUS_E2E_VM_HOME` 换地方，和[测试的虚拟机](20261223-e2e_vm.md#vm_setup)一样。`remove` 删掉整个目录，自己放进去的文件也在内。
- Windows 的许可要自备：脚本不填密钥，但会替你接受许可条款，和首次登录时的「个人数据跨境传输」。

<a id="use"></a>
## 使用

全部命令用 [`winvm.py`](../../backend/e2e/windows_vm/winvm.py) 的 `--help` 看。

- **两层磁盘。** `clean/` 是只读的干净快照，`work/` 是它上面的改动；`reset` 丢掉改动，`verify` 核对快照没有变。
- **两个用户。** 普通用户开机自动登录，日常都用它；`ssh --admin` 用管理员。经 SSH 直接启动的程序没有窗口，要用 `open`。
- **用完停掉。** 它一直占着内存。同时只有一台，别人可能正在用，先看 `status`。
- **放凭据的顺序**：`give`，用完 `take-back`，再 `stop` 和 `reset`。不能省掉 `reset`：删掉的内容还留在磁盘文件里。

改了脚本，运行 `python3 -I backend/e2e/windows_vm/test_winvm.py`，它不启动虚拟机。
