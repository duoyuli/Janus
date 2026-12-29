# 发布工作流和签名

推送标签之后发生什么：每个任务做什么，怎样算测过，排队、重跑和失败时怎么办，以及签名的证书和钥匙。GitHub 用不了时[从维护者的 Mac 发](20261229-release_local.md)。打标签之前的步骤见 [CI 与发布](20261101-ci_release.md#release_steps)，为什么这样做见[决策](../decisions/20261228-release_machines.md)。

<a id="release_flow"></a>
## 打标签之后

两个工作流各管一个平台，每个任务都在托管的机器上：Mac 是 [`release.yml`](../../.github/workflows/release.yml)，Windows 是 [`release-windows.yml`](../../.github/workflows/release-windows.yml)。

```mermaid
flowchart LR
  subgraph mac[Mac]
    check[核对标签、更新记录和测过的标记] --> build[编译 Janus.app] --> sign[签名、打 DMG] --> out[发布]
  end
  subgraph win[Windows]
    check2[同样的核对] --> pack[打安装包，核对文件] --> add[签更新清单，加进 Release]
  end
  out -. Release 出现 .-> add
```

- **只看文件对不对，不启动应用。** 能不能用、装不装得上、能不能更新，打标签之前在同一个提交上[测过](#tested)。发布用的包从提交重新编译，不用缓存，也不用 CI 编出来的。
- **编译和签名分开。** 编译会运行第三方 crate 的构建脚本，那台机器上没有证书。签名和发布的任务在 `release` 环境里，[只有 `v*` 标签进得去](20261213-security_sources.md#hosted_runner)。
- **只有编译用 Apple 芯片的 Mac**，那种机器[常常排不到](#queueing)。签名用 Intel 的，几秒就排到，它不运行包里的程序。
- **Xcode 的版本写在工作流里**，和维护者的 Mac 相同，不跟镜像的默认走。镜像去掉那个版本时，编译会直接失败，改成新的再发。
- **两个平台各走各的。** 一边排不到、失败、取消或重跑，不影响另一边。Windows 版等 Mac 版的 Release 出现才加进去，不管它是工作流发的还是[本机发的](20261229-release_local.md#release_mac)，最多等 3 小时：只有 Windows 文件的 Release 会成为最新版，Mac 用户在那里没有东西可下载。

<a id="tested"></a>
## 测过的标记

发布只认一个条件：标签所在的提交有状态 `janus/tested`，而且是 `success`（[`release-tested.sh`](../../.github/scripts/release-tested.sh)）。没有就在打包之前拒绝。

```sh
just e2e --packaged --real              # 通过时，最后写出报告在哪
just e2e-windows run                    # 同一个提交，同上
just mark-tested <Mac 的 summary.json> <Windows 的 summary.json>
```

- **凭报告打，不能空口打**（[`mark_tested.py`](../../.github/scripts/mark_tested.py)）：报告测的就是检出的提交，测之前和之后工作区都干净，每一步都通过；Mac 的要带 `--packaged` 和 `--real`。提交要先推送到任意分支。
- **[发版要跑的](20261229-release_scope.md)一个不能少**：打标记时重新算一遍，和报告里真正跑过的比，少了就拒绝，写明缺哪些场景或步骤。跑了全套的当然也算。
- **CI 也要在这个提交上真的整套跑过并通过**，Windows 的验收不重跑它查的东西。没跑完、红了、被跳过或 GitHub 查不到，都不打，也没有跳过的参数。只有[没排到 Mac](20261101-ci_release.md#ci_mac) 可以打，会说明这次 CI 没在 Mac 上测。真要绕过，由维护者自己在 GitHub 上打状态。
- Windows [还过不了的](20261227-windows.md#known_failures)不算没通过，打标记时会逐项列出来，看过再发。
- 报告在系统的临时目录里，Mac 的过一天会被下一次运行清掉，测完就打。
- 要哪些系统的报告、各要带什么参数，写在 `mark_tested.py` 的 `SYSTEMS` 里。

<a id="publish"></a>
## 重跑和覆盖

- **已经发出去的文件不改**（[`publish_release.py`](../../.github/scripts/publish_release.py)）。同样的文件再发一次，什么也不做；重新打的包和发出去的不一样，会被拒绝，要用下一个序号重发。传到一半断掉的，重跑会补齐。
- **打好的包到上传之间不能变。** 打包时把每个文件的 SHA-256 写进清单，安装包也在内；上传前逐个核对，上传后再和 GitHub 算出的比。
- 清单最后传，应用看到更新时别的文件已经齐了。
- Release 的说明每次按[更新记录](20261101-ci_release.md#release)和已有的附件重新写（[`release_page.py`](../../.github/scripts/release_page.py)）：下载表只列已经发出去的平台，重跑哪一边都不会抹掉另一边的。

<a id="files"></a>
### 附件的名字

用途写在最前面，一眼分得出哪个是人下载的（[`release_files.py`](../../.github/scripts/release_files.py)）。`<版本>` 都是发布的版本号，和包内部的版本写法无关。

| 文件 | 用途 |
| --- | --- |
| `Janus-Installer-macOS-<版本>.dmg`、`Janus-Installer-Windows-<版本>.exe` | 第一次安装 |
| `Janus-Update-macOS-<版本>-app.tar.gz`、`…-nodejs.tar.gz` | Mac 自动更新：Janus 本身，自带的 Node.js |
| `Janus-Update-Windows-<版本>-full.nupkg`、`…-delta.nupkg` | Windows 自动更新：完整包，和上一版的差别 |
| `Janus-Update-manifest.json` | 自动更新的清单，所有平台共用 |
| `update.json`、`releases.win.json`、`releases.win.json.sig` | 给 2026.12.28.1 及以前的应用看的清单，[过渡几版](#old_lists)后不再有 |

`.nupkg` 的头尾不能改：Windows 应用只收 `Janus-*.nupkg`，它和 Velopack 的更新程序按 `-full.nupkg` 找装着的那一版。

<a id="manifest"></a>
### 更新清单

- **每个平台一段，互不相干。** 应用只读自己那段，不认识的平台和文件种类都忽略，所以加平台只是加一段。
- **一段是一整块文字，签名签的就是这块文字。** Windows 应用先验签名再读内容，缺签名、签得不对都拒绝。Mac 那段还没有签名，以后加在同样的位置；Mac 更新靠应用自己的[代码签名](#signing)核对。
- **后发布的平台把自己那段加进去，不动别人的。** GitHub 不能改附件的内容，所以先用另一个名字传好新的，删掉旧的，再改名。中间那一刻没有清单，应用当作没有更新。停在哪一步都能重跑；两边同时写时，那个名字只有一方占得到，另一方等它。

<a id="old_lists"></a>
### 给旧版应用的清单

2026.12.28.1 及以前的应用只认旧的三个文件名。从第一个带新清单的稳定版算起，前 3 个稳定版两种都带，第 4 个起只留新的（`publish_release.py` 的 `with_legacy`）。

- **按已经发布的稳定版数，不用人记。** 测试版不计数，跟着它之前的稳定版。Mac 版发布时定下，补 Windows 和重跑都照它做。读不到以前的 Release 就带上。
- **代价**：到那时还没更新过的旧版收不到更新，要手动装一次。旧的 Windows 版显示「已是最新」；旧的 Mac 版显示没能检查更新，让人下载 DMG。
- 没有长期保留，是因为每个平台一份清单会越加越多，附件里分不出哪个有用。

**旧版应用显示的是新版的说明**：它们取第一行 `---` 以上的内容，HTML 原样显示，只有注释行不显示。所以折叠英文的标签夹在两个注释之间，写成一行。

<a id="queueing"></a>
## 排队、取消和失败

**排满 15 分钟还没分到机器，GitHub 就取消那个任务**，注明「not acquired by Runner」，工作流里改不了，`timeout-minutes` 只管跑起来之后。

- **Mac 排不到**：[`no-mac.yml`](../../.github/workflows/no-mac.yml) 只对这一种原因自动重新排队，最多排 10 次，约两个半小时。急着发就[在本机发](20261229-release_local.md#release_mac)，Windows 版会自己接上。
- **没有标记**：打上[标记](#tested)后，两次运行都 `gh run rerun <run id> --failed`。
- **测试真的没通过**：在分支上修好，用下一个序号重发，把没发出去的一节并进新的一节。旧标签确认没有 Release、用户同意后再删。
- **Windows 的任务没通过**：Mac 的已经发出去，不受影响。偶发的用同一条命令重跑 Release for Windows 那次运行；打好的包留 7 天，过后要用 `--job` 从打包重跑。托管的机器一直用不了，就[在本机发](20261229-release_local.md#release_windows)。真的有问题就等下一版。
- **取消了**：用 `--failed` 重跑取消掉的任务。已经发布的平台不要整次重跑，重新打的包会被拒绝。

手动运行 Release 工作流只打 Mac 的包，不发布，用来试打包；证书只在 `release` 环境里时，它是 ad-hoc 签名。试 Windows 安装包用 `just e2e-windows run --only install`。

<a id="windows_release"></a>
## Windows 安装包

打标签后不用另做什么：工作流打包、核对文件，等 Mac 的 Release 建好，再给更新清单签名，加上安装包和更新文件，把 Windows 加进下载表。

- 清单里没有 Windows 一段的 Release，Windows 应用当作没有。
- **只核对，不安装**，和[本机发](20261229-release_local.md#release_windows)同一个标准：应用在没装过别的东西的 Windows 上缺不缺文件，版本号、更新来源和公钥对不对，更新包和安装包里的文件齐不齐，差分拼不拼得回完整包（[`package.py`](../../frontend/windows/scripts/package.py)）。安装、更新和卸载是功能，打标记之前在虚拟机里试，[只在改到安装、更新、打包或依赖时才试](20261229-release_scope.md#which)；用临时钥匙的包也只在那时打。
- 差分是和同一渠道里上一个有 Windows 文件的版本比的，第一次没有。那一版只有旧清单也行。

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
- 应用更新时分两部分下载：不含 Node.js 的应用和 Node.js，清单写着各自的哈希，Node.js 没变就沿用本机的（[`sign-app.sh`](../../frontend/macos/scripts/sign-app.sh)）。
- 打标签发布时必须有 `JANUS_GITHUB_CLIENT_SECRET`，它编进服务，给管家的 GitHub 连接器用。
