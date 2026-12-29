这一版要先备份。

**Windows / macOS** · 第二次

### 新功能

- **时间线**，看得到谁在做什么
- **Windows** · 装得上了  
  升级到 v2.1 更快（不用等。真的）。以前要等「下载好。」才行。
  - 小的也快

### 改进

- （内部）少读一次盘
- **Windows** · `janus employee bind` 认 Pony、Robin、Yiming 这些英文名

### 修复

- 几处错误：
  - 小的一处

  还有一段。
- **macOS** · Pi、Grok 和 Codex CLI 的 MCP server 都能 reload

### 其他

- 开发：换了 `a. B`
- **Windows** · 安全：不再去查 `\\host\share` 上的文档  
  以前会。

<!-- --><details><summary>English</summary><!-- -->

Back up first.

**Windows / macOS** · second time

### New

- A **timeline** of who is doing what
- **Windows** · It installs  
  Faster to v2.1, e.g. at night (no wait. Really). It used to wait.
  - The small ones too

### Improved

- (internal) One read less
- **Windows** · `janus employee bind` takes Pony (马化腾) and Yiming (张一鸣)

### Fixed

- A few mistakes:
  - a small one

  And a paragraph.
- **macOS** · macOS asked twice

### Other

- Development: `a. B` instead of `b`
- **Windows** · Security: documents on `\\host\share` are no longer looked for  
  They were.

<!-- --></details><!-- -->

---

## 下载 / Download

第一次安装用下面的 Installer。已经装了 Janus 的，在应用里更新。<br>To install Janus for the first time, use the Installer below. If you already have Janus, update inside the app.

| 平台 / Platform | 系统要求 / Requirements | 第一次安装用这个 / First installation |
| --- | --- | --- |
| macOS | macOS 15 以上，Apple 芯片（M 系列）<br>macOS 15 or later, Apple silicon (M series) | [Janus-Installer-macOS-2099.01.02.dmg](https://github.com/duoyuli/Janus/releases/download/v2099.01.02/Janus-Installer-macOS-2099.01.02.dmg) |
| Windows | Windows 11；Arm 电脑经系统自带的 x64 转译运行<br>Windows 11; Arm PCs run it through Windows' own x64 translation | [Janus-Installer-Windows-2099.01.02.exe](https://github.com/duoyuli/Janus/releases/download/v2099.01.02/Janus-Installer-Windows-2099.01.02.exe) |

名字以 Janus-Update 开头的附件都由应用自动下载，不用手动下。<br>Janus downloads the files whose names start with Janus-Update by itself; you don't need them.

<details><summary>安装说明和附件用途 / Installation and files</summary>

Node.js 已经打包在应用里，各种 Agent 的程序由 Janus 在用到时下载，不用另装。

Node.js comes with the app, and Janus downloads each agent when it is first used, so there is nothing else to install.

**macOS**

打开下载的 DMG，把 Janus 拖进「应用程序」。安装包没有用 Apple 开发者证书签名，第一次打开时需要在「系统设置 › 隐私与安全性」中点「仍要打开」；之后可在应用内一键更新。macOS 的资源访问权限仍可能需要重新授权，可在「设置 › 权限」逐项处理。

Open the DMG and drag Janus into Applications. The package is not signed with an Apple developer certificate, so on first launch choose Open Anyway under System Settings › Privacy & Security; later versions update inside the app. macOS resource permissions may still need renewed authorization; use Settings › Permissions to review them.

**Windows**

打开下载的安装程序，不需要管理员权限。安装包没有签名：浏览器拦下时选择保留；出现「Windows 已保护你的电脑」时点「更多信息」，再点「仍要运行」。之后可在应用内更新。

Open the installer; no administrator rights are needed. It is not signed: if the browser holds it back, choose to keep it; if “Windows protected your PC” appears, choose More info, then Run anyway. Later versions update inside the app.

**附件 / Files**

| 附件 / File | 用途 / What it is for |
| --- | --- |
| `Janus-Installer-macOS-2099.01.02.dmg` | 第一次安装<br>First installation |
| `Janus-Update-macOS-2099.01.02-app.tar.gz` | 自动更新：Janus 本身<br>Automatic update: Janus itself |
| `Janus-Update-macOS-2099.01.02-nodejs.tar.gz` | 自动更新：自带的 Node.js，变了才下载<br>Automatic update: the Node.js inside, downloaded only when it changed |
| `Janus-Installer-Windows-2099.01.02.exe` | 第一次安装<br>First installation |
| `Janus-Update-Windows-2099.01.02-full.nupkg` | 自动更新：完整的 Janus<br>Automatic update: all of Janus |
| `Janus-Update-Windows-2099.01.02-delta.nupkg` | 自动更新：和上一版的差别<br>Automatic update: what differs from the version before |
| `Janus-Update-manifest.json` | 自动更新：更新清单<br>Automatic update: the list of update files |

每个附件的 SHA256 显示在下方附件列表里。<br>The SHA256 of every file is shown in the list of assets below.

</details>
