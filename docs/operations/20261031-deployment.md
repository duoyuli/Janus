# 部署方案

怎样安装、运行、升级、备份和卸载 Janus，出问题去哪里看，以及 Janus home 里什么放在哪里。界面上怎样用不在这里；打包和发布的自动流程见 [CI 与发布](20261101-ci_release.md)。

用户从安装包安装，不用下面的 `just` 命令。`just` 命令给从源码运行的人，都在仓库根目录执行，不带参数时列出全部。

<a id="macos_app"></a>
## 从安装包安装

1. 在 GitHub Release 下载 `Janus-Installer-macOS-<版本>.dmg`，把 Janus 拖进「应用程序」。只支持 Apple 芯片、macOS 15 及以上。
2. 第一次打开会被拦下，因为没有用 Apple 开发者证书签名：到「系统设置 › 隐私与安全性」点「仍要打开」。之后在应用内更新，不再问。

安装包自带服务和 Node.js，Agent 的程序在第一次用到时下载。应用打开时先连接用同一个 Janus home 的服务，没有才启动自带的，退出时停掉它。

从源码打包：`just app` 得到 `dist/Janus.app`，`just dmg` 再打成 DMG，过程见 [`package.sh`](../../frontend/macos/scripts/package.sh)。

<a id="install"></a>
## 从源码安装

<a id="prerequisites"></a>
### 前置条件

- Rust（经 rustup，版本由 [`rust-toolchain.toml`](../../backend/rust-toolchain.toml) 写定，自动装上）和 `just`。
- Swift 6：Xcode 或命令行工具。
- Node.js 22.19 及以上，带 `npm`。
- Git 2.38 及以上：合并前用 `git merge-tree` 试算。

### 安装和运行

```sh
just install   # 编译，装到 ~/.janus/bin
just start     # 以服务方式运行：登录时启动，异常退出后重启；前台运行用 just run
just mac       # 从源码运行应用；开发时服务用 just dev
```

然后在应用里依次添加 Agent、新建项目、开始一件事。试用时把 `examples/calc/` 复制到仓库之外再当项目，不要让 Agent 改到仓库。

<a id="run_as_service"></a>
### 以服务方式运行

- 服务用的 `PATH` 是执行 `just start` 时终端的 `PATH`，因为 launchd 自己的太短，找不到 `node`、`git` 和各 Agent 的命令。这些工具换了位置，就再执行一次 `just start`。
- 没有 launchd 的系统用 `just run`，或交给自己的进程管理器，同样要给它完整的 `PATH`。
- `just status`、`just logs`、`just restart`、`just stop` 查看和控制服务。重启会中断进行中的任务，之后在应用里从中断处继续。

<a id="single_instance"></a>
### 一个 Janus home 只能有一个 Janus

第二个会在启动时报错退出：两个服务会驱动同一个数据库，后来的还会把前一个的任务都标成中断。服务在跑时想用开发版，先 `just stop`，或给开发版另设 `JANUS_HOME`。锁随进程消失，留下的 `janus.pid` 不碍事；为什么用记录锁、代价是什么，见 [`lock_home`](../../backend/src/start.rs)。

<a id="upgrade"></a>
## 升级和退回

- **应用**默认自动更新，也可以在「设置 › 通用」里手动更新。应用要在可写的目录里，不能直接从 DMG 里运行。
- **从源码安装的服务**：更新代码后 `just install && just restart`。
- **数据**由新版本第一次启动时升级，之前先备份到 `backups/`，留最近 2 份；升级中途失败、分几次才完成时，其中一份总是开始之前的。自己放进 `backups/` 的文件，名字不是 `janus-v*.db` 就不会被清理。想先看会改什么，执行 `janus migrate --dry-run`。
- **退回旧版本**：旧版本打不开升级过的数据，提示「这份数据来自更新的 Janus」。装回新版本就能用，什么都不丢；确实要退回时：
  1. 在「设置 › 通用」关掉自动更新，退出 Janus，停掉服务。
  2. 把整个 `data/` 另存一份：升级之后写入的数据只在这里，备份里没有。
  3. 把 `backups/` 里的 `janus-v<数据版本>-<时间>.db` 复制成 `data/janus.db`，删掉 `data/janus.db-wal` 和 `data/janus.db-shm`。选数据版本不高于提示里「只支持到」那个数的最新一份。
  4. 打开旧版本，上一个应用在 `cache/updates/previous/`。备份只有数据库，有的升级还会改写 `data/` 里的文件，跨几个版本退回时可能对不上。以后再升级时，改了名的目录里同一个对象有两份的，以退回期间用过的那份为准，另一份收在它里面的 `earlier-copy/`，随对象一起删除。

<a id="backup"></a>
## 备份、换机器和卸载

- 备份：停掉 Janus，复制 `~/.janus/data`。要保留进行中的任务，也复制 `work/`。
- 换机器：装好 Janus，把它放回同一位置。用 Claude 账号和 Google 账号登录的 Agent 要重新登录，它们的凭据在旧机器的钥匙串里。用户名不同时，旧任务的文件链接会失效。
- 卸载：应用直接删，从源码装的执行 `just uninstall`，数据都留着。要彻底删除，先在 Janus 里删掉用账号登录过的 Agent（钥匙串里的凭据才会一起去掉），再删 `~/.janus`。

<a id="layout"></a>
## Janus home

运行 Janus 产生和需要的一切都在 `JANUS_HOME`（默认 `~/.janus`），仓库里只有代码。顶层按「丢了还能不能再有」分：

| 目录 | 放什么 | 能不能删 |
| --- | --- | --- |
| `data/` | 数据库、凭据、每个对象的文件 | 不能，备份就是备份它 |
| `work/` | 任务、对话和值班的副本，临时对话的目录 | 不要手动删，删除任务或对话时 Janus 会处理 |
| `cache/` | 运行组件、价格、下载的更新 | 停止 Janus 后可以，用到时重新生成 |
| `tmp/` | 运行中的临时文件 | 每次启动时清空 |
| `logs/` | 日志 | 可以 |
| `backups/` | 升级前的数据库 | 确认新版本正常后可以 |

顶层的 `README.md` 用普通用户的话写同样的事，由 Janus 按应用语言生成，文本在 [`janus-assets/home/`](../../backend/crates/janus-assets/home/)。改了上表的规则，两份文本一起改。

每条路径都由 [`Layout`](../../backend/crates/janus-base/src/layout/mod.rs) 给出，应用那边是 [`JanusHome`](../../frontend/macos/Sources/JanusBase/JanusHome.swift)，别处不在 home 上拼名字。属于一个对象的东西放在它的 id 下，删除对象时删掉 `Layout` 列出的全部路径。

<a id="new_files"></a>
### 新文件放在哪里

按顺序问，第一个「是」决定位置：凭据放 `data/secrets/`；Agent 读写的目录放 `work/`；进程结束就没用的放 `tmp/`；能重新生成的放 `cache/`；给人排查看的放 `logs/`；其余放 `data/`。再守住四条：

- 在 `Layout` 里加一个方法，注释写明放什么、谁写、什么时候删。属于新一类对象的，同时加进它的删除清单。
- 会一直增长的，在代码里实现回收。
- 顶层不加新名字；一定要加时先写决策，再改 [`TOP`](../../backend/crates/janus-base/src/layout/mod.rs)。
- 移动已有的文件是一次数据升级，用 [`Relocation`](../../backend/crates/janus-migrations/src/relocate/mod.rs)，不在读取的代码里兼容旧位置。

<a id="troubleshooting"></a>
## 排查

日志在 `~/.janus/logs/`：`janus.log` 是 Janus 自己的，`janus.out.log` 是启动时的输出和错误，`runtimes/` 是运行组件的安装，`agents/` 是配置检查，任务、对话和值班按 id 各有目录，里面是每个 Agent 进程的 stderr。

| 现象 | 看哪里、怎么办 |
| --- | --- |
| 服务起不来，应用停在「Janus 服务没有启动」 | `janus.out.log` 的末尾。多半是另一个用同一 home 的 Janus 还在：先退出它，或 `just stop` |
| 「这份数据来自更新的 Janus」 | 打开的是旧版本，装回新版本；要退回见[升级和退回](#upgrade) |
| 提示端口被占用，已改用别的端口 | 不影响使用。想固定，在 `config.toml` 里改 `addr` |
| 配置检查停在「运行组件」 | `runtimes/<id>.log`：没有网络、Node.js 太旧或找不到 `npm` |
| 找不到 `node` 或 Agent 的命令 | 应用读登录 shell 的 `PATH`，在新终端里 `which node` 试；连着服务时重新 `just start`。也可以在 Agent 设置里填命令路径 |
| 停在「凭据」「打开会话」或「试运行」 | 提示里有缺什么，或 Agent 返回的认证错误 |
| 停在「启动 Agent」，或自动升级后 Agent 不正常 | `agents/<id>/check.log`。在 Agent 详情的「版本」里重新安装，或切回旧版本，切回后不再自动升级；Pi 只能重新安装 |
| 负责人不接受 `/goal` | Agent 太旧，或 Claude Code 关掉了 hooks |
| 任务卡在等待 | 对话里有没有等你处理的审批、表单或提问；某次尝试失败看任务日志目录里的 `<subtask>-a<n>.log` |
| 用量没有金额 | 价格没同步：在「设置 › 用量」点「同步价格」，原因在 `janus.log` |
| 管家不回答 | `steward.log`：它的组件第一次用时要从 npm 安装 |
| 界面不更新 | 按 ⌘R |
