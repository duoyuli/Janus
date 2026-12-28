# 发布工作流和签名

推送标签之后发生什么：每个任务做什么，怎样算测过，排队、重跑和失败时怎么办，Mac 排不到时怎样在本机发，以及签名的证书和钥匙。打标签之前的步骤见 [CI 与发布](20261101-ci_release.md#release_steps)，为什么这样做见[决策](../decisions/20261228-release_machines.md)。

<a id="release_flow"></a>
## 打标签之后

两个工作流各管一个平台，每个任务都在托管的机器上：Mac 是 [`release.yml`](../../.github/workflows/release.yml)，Windows 是 [`release-windows.yml`](../../.github/workflows/release-windows.yml)。

```mermaid
flowchart LR
  subgraph mac[Mac]
    check[核对标签、更新记录和测过的标记] --> build[编译 Janus.app] --> sign[签名、打 DMG] --> out[发布]
  end
  subgraph win[Windows]
    check2[同样的核对] --> pack[打安装包] --> try[真的装一遍] --> add[签更新清单，加进 Release]
  end
  out -. Release 出现 .-> add
```

- **编译和签名分开。** 编译会运行第三方 crate 的构建脚本，那台机器上没有证书。签名和发布的任务在 `release` 环境里，[只有 `v*` 标签进得去](20261213-security_sources.md#hosted_runner)。
- **只有编译用 Apple 芯片的 Mac**，那种机器[常常排不到](#queueing)。签名用 Intel 的，几秒就排到，它不运行包里的程序。
- **Xcode 的版本写在工作流里**，和维护者的 Mac 相同，不跟镜像的默认走。镜像去掉那个版本时，编译会直接失败，改成新的再发。
- **两个平台各走各的。** 一边排不到、失败、取消或重跑，不影响另一边。Windows 版等 Mac 版的 Release 出现才加进去，不管它是工作流发的还是[本机发的](#release_mac)，最多等 3 小时：只有 Windows 文件的 Release 会成为最新版，Mac 用户在那里没有东西可下载。

<a id="tested"></a>
## 测过的标记

发布只认一个条件：标签所在的提交有状态 `janus/tested`，而且是 `success`（[`release-tested.sh`](../../.github/scripts/release-tested.sh)）。没有就在打包之前拒绝。

```sh
just e2e --packaged --real              # 通过时，最后写出报告在哪
just e2e-windows run                    # 同一个提交，同上
just mark-tested <Mac 的 summary.json> <Windows 的 summary.json>
```

- **凭报告打，不能空口打**（[`mark_tested.py`](../../.github/scripts/mark_tested.py)）：报告测的就是检出的提交，测之前和之后工作区都干净，没有挑着跑，每一步都通过；Mac 的要带 `--packaged` 和 `--real`。提交要先推送到任意分支。
- Windows [还过不了的](20261227-windows.md#known_failures)不算没通过，打标记时会逐项列出来，看过再发。
- 报告在系统的临时目录里，Mac 的过一天会被下一次运行清掉，测完就打。
- 要哪些系统的报告、各要带什么参数，写在 `mark_tested.py` 的 `SYSTEMS` 里。

<a id="publish"></a>
## 重跑和覆盖

- **已经发出去的文件不改**（[`publish_release.py`](../../.github/scripts/publish_release.py)）。同样的文件再发一次，什么也不做；重新打的包和发出去的不一样，会被拒绝，要用下一个序号重发。传到一半断掉的，重跑会补齐。
- 应用靠 `update.json` 和 `releases.win.json` 认出更新，它们最后传，看到时别的文件已经齐了。
- Release 的说明每次按更新记录和已有的附件重新写，重跑哪一边都不会抹掉另一边的安装说明。

<a id="queueing"></a>
## 排队、取消和失败

**排满 15 分钟还没分到机器，GitHub 就取消那个任务**，注明「not acquired by Runner」，工作流里改不了，`timeout-minutes` 只管跑起来之后。

- **Mac 排不到**：[`release-retry.yml`](../../.github/workflows/release-retry.yml) 只对这一种原因自动重新排队，最多排 10 次，约两个半小时。急着发就[在本机发](#release_mac)，Windows 版会自己接上；还在排的那次运行取消掉，忘了取消也只会发现已经发布而失败，不覆盖。
- **没有标记**：打上[标记](#tested)后，两次运行都 `gh run rerun <run id> --failed`。
- **测试真的没通过**：在分支上修好，用下一个序号重发，把没发出去的一节并进新的一节。旧标签确认没有 Release、用户同意后再删。
- **Windows 的任务没通过**：Mac 的已经发出去，不受影响。偶发的用同一条命令重跑 Release for Windows 那次运行；试更新用的包只留一天，别的包留 7 天，过后要用 `--job` 从打包重跑。真的有问题就等下一版。
- **取消了**：用 `--failed` 重跑取消掉的任务。已经发布的平台不要整次重跑，重新打的包会被拒绝。

手动运行 Release 工作流只打 Mac 的包，不发布，用来试打包；证书只在 `release` 环境里时，它是 ad-hoc 签名。试 Windows 安装包运行 [`windows-package.yml`](../../.github/workflows/windows-package.yml)。

<a id="release_mac"></a>
## 在本机发 Mac 版

托管的 Mac 排不到时用。检出标签的提交，工作区干净，一条命令打包、签名、发布，附件和工作流发的相同（[`release-mac.sh`](../../.github/scripts/release-mac.sh)）：

```sh
git checkout v2026.11.27 && just release-mac v2026.11.27
```

- 标签、更新记录、测过的标记、有没有发过，都在打包之前核对。已经发布的不覆盖。
- 用 `~/.config/janus/signing/` 里的证书，放进一个临时的钥匙串，用完就删。还要登录 GitHub 用的密钥：放在同一个目录的 `github-client-secret`，或设 `JANUS_GITHUB_CLIENT_SECRET`。
- `--dry-run` 只打包、不发布，不要标签和标记。平时试一次，用的时候才不会缺东西。

<a id="windows_release"></a>
## Windows 安装包

打标签后不用另做什么：工作流打包、真的装一遍，等 Mac 的 Release 建好，再给更新清单签名，加上安装包、更新文件、`SHA256SUMS-windows.txt` 和安装说明。

- 没有 `releases.win.json` 的 Release，Windows 应用当作没有。
- 会多打两个带临时钥匙的包，只用来试更新，不发布。正式包不收它们签的更新，所以对它只试安装和拒绝。
- 差分是和同一渠道里上一个有 Windows 文件的版本比的，第一次没有。

<a id="windows_keys"></a>
**更新签名的钥匙**：第一次发 Windows 版之前，由维护者在自己的 Mac 上做一次。没有公钥时，打标签后 Windows 的任务在第一步就停下，Mac 版不受影响。

```sh
python3 -I frontend/windows/scripts/update_signing.py make
git add frontend/windows/update-keys.json   # 只有公钥
```

- 两把私钥写进 `~/.config/janus/signing/`：`windows-update.pem` 在用，也存进 `release` 环境的 `WINDOWS_UPDATE_KEY`，发布时用它签名；`windows-update-spare.pem` 备用，只留在本机。已经有了就不覆盖。两把都丢了，装出去的应用收不到更新，可以另拷一份到别处。
- 在用的坏了或要换：把备用的拷成 `windows-update.pem`，换掉 `WINDOWS_UPDATE_KEY`，用它签下一版；那一版的 `update-keys.json` 换成备用的和新生成的一把。

<a id="signing"></a>
## 签名和更新部分

- 每个版本用同一张自签名证书签名，由 [`make-signing-cert.sh`](../../frontend/macos/scripts/make-signing-cert.sh) 生成一次，私钥在维护者的 `~/.config/janus/signing/` 和 Actions secrets 里。换证书后，已装的应用会拒绝更新，要手动装一次，所以发布前核对是不是那一张（[`check-release.sh`](../../frontend/macos/scripts/check-release.sh)）。没有证书时是 ad-hoc 签名，更新器无从核对签名者。
- 应用更新时分两部分下载：不含 Node.js 的应用和 Node.js，`update.json` 写着各自的哈希，Node.js 没变就沿用本机的（[`sign-app.sh`](../../frontend/macos/scripts/sign-app.sh)）。
- 打标签发布时必须有 `JANUS_GITHUB_CLIENT_SECRET`，它编进服务，给管家的 GitHub 连接器用。
