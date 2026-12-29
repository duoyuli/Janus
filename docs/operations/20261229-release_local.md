# 从维护者的 Mac 发布

GitHub 托管的机器排不到或出问题时的退路：在本机打包、签名和发布，附件和工作流发的一样，用的也是同一套脚本。平时由[工作流](20261228-release_flow.md)发，为什么留这条路见[决策](../decisions/20261228-release_machines.md)。

```sh
git checkout v2026.11.27
just release-mac v2026.11.27
just release-windows v2026.11.27
```

两条各管一个平台，可以只用一条，另一个平台仍由工作流发。先发 Mac：Windows 的文件要加进 Mac 建好的 Release。

<a id="release_checks"></a>
## 打包之前核对

检出的要是标签的提交，工作区干净；渠道、更新记录和[测过的标记](20261228-release_flow.md#tested)照工作流的规则查（[`release-ready.sh`](../../.github/scripts/release-ready.sh)）；这个平台没有发过；要用的钥匙和密钥都在。缺一样就停，不等打完包才说。已经发布的不覆盖，要改就用下一个序号。

钥匙在 `~/.config/janus/signing/`。登录 GitHub 用的密钥放在那里的 `github-client-secret`，或设 `JANUS_GITHUB_CLIENT_SECRET`。

`--dry-run` 只打包、不发布，不要标签、标记和这个密钥，Windows 的也不要私钥。平时试一次，用的时候才不会缺东西。

<a id="release_mac"></a>
## Mac 版

[`release-mac.sh`](../../.github/scripts/release-mac.sh) 在本机打包，用 `janus-signing.p12` 签名：证书放进一个临时的钥匙串，用完就删。

还在排队的那次 Release 运行取消掉。忘了取消，它也只会发现已经发布而失败，不覆盖。

<a id="release_windows"></a>
## Windows 版

[`release_windows.py`](../../.github/scripts/release_windows.py) 用[跑测试的那台虚拟机](20261228-windows_vm.md#tests)，要先 `just e2e-windows setup` 过。

```mermaid
flowchart LR
  check[Mac：核对，取上一版] --> pack[虚拟机：打包] --> look[Mac：核对打出的包] --> wait[Mac：等 Mac 版] --> sign[Mac：签名、发布]
```

- **从还原过的虚拟机开始，打完再还原。** 包取回 `dist/windows/`，日志在开头写出的临时目录里。
- **只核对，不安装**：文件齐全、版本和校验值对、应用里是正式的公钥、差分拼得回完整包（[`package.py`](../../frontend/windows/scripts/package.py) 和 [`update_signing.py`](../../frontend/windows/scripts/update_signing.py)，工作流也用它们）。装不装得上、能不能更新是功能，由[测过的标记](20261228-release_flow.md#tested)保证，发布时不重做。
- **私钥只在最后一步读**，不进虚拟机。签完用应用里的公钥验过才上传。
- **Mac 版还没有时**，打好包以后等它，最多 3 小时，和工作流一样；不会先建一个只有 Windows 的 Release。
- **最后一步没成功**（等不到 Mac 版、上传断了）就加 `--packed` 再运行一次，接着发打好的那一份。不要重新打：每次打出的包都不同，发了一半的 Release 只有原来那份能补齐。只认同一个标签、同一个提交打好的。
- 默认要 16 GB 内存，可以用 `--memory` 少给。

<a id="one_at_a_time"></a>
### 不和工作流同时发

推标签就会触发工作流，两边一起传会让附件混着两次打的包。所以：

- 打包之前和上传之前各问一次 GitHub，[`release-windows.yml`](../../.github/workflows/release-windows.yml) 有这个标签的运行还没结束，就停下。先等它结束，或 `gh run cancel <run id>`。
- **本机发完之前，不要重跑那次运行。** 工作流不知道本机在发，正在上传的那一两分钟里重跑到发布那一步，仍会撞上。它不会自动重跑，只有人能触发，所以没有另加锁。
- 本机发完以后再重跑，它会发现已经发布，不覆盖。

<a id="differences"></a>
### 和工作流的差别

- C++ 编译器、Windows SDK 和 .NET SDK 是虚拟机里装的那一版，不是 GitHub 镜像里的；Rust 的版本和依赖两边一样，按仓库里写定的。
- 所以包里的文件清单一样，Janus 自己编译的那些 `.exe` 和 `.dll` 内容不同（链接器的版本、写在里面的编译目录），别的文件逐个相同。上一版是另一边打的时，差分包会大一些。
