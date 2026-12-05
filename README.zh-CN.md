<div align="center">

<img src="docs/assets/icon.png" width="112" alt="Janus 应用图标：一道有两张面孔的门">

# Janus

**你的 Agent 团队和个人助理，都在你的 Mac 上**

负责人 Agent 带着 Codex、Claude Code 和 Pi 干活，结果落地前有人检查；<br>
个人助理读你指定的信息，把对你的了解写成你能改的 Wiki，把要跟进的事交给团队。<br>
只有该你拍板的事才找你。

<sub>始于构想，淬于交锋</sub>

[![Release](https://img.shields.io/github/v/release/duoyuli/Janus?label=release&color=b5553a)](https://github.com/duoyuli/Janus/releases/latest)
[![CI](https://github.com/duoyuli/Janus/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/duoyuli/Janus/actions/workflows/ci.yml)
![macOS 15 以上，Apple 芯片](https://img.shields.io/badge/macOS%2015%2B-Apple%20silicon-555)

[English](README.md) · [中文](README.zh-CN.md)

**[下载 macOS 版](https://github.com/duoyuli/Janus/releases/latest)** · [上手](#上手) · [怎样工作](#怎样工作) · [功能](#功能) · [文档](docs/index.md) · [更新记录](CHANGELOG.md)

</div>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/delivery-zh-dark.png">
    <img src="docs/assets/screenshots/delivery-zh-light.png" width="880" alt="Janus 里一个已交付的任务：负责人在对话里 @你 验收，交付卡片写着改了什么、每个子任务的验收标准怎样核对，右边列着 4 个已完成的子任务">
  </picture>
</p>
<p align="center"><sub>一个目标，一次交付：一名数字员工做了三个子任务，另一名做独立验证，8 条验收标准全部通过，还有两件事留给你看。</sub></p>

Janus 是一个原生的 macOS 应用，把你已经在用的编码 Agent 组织成一支团队。你把目标交给负责人 Agent，它自己动手，或者把工作分给数字员工，检查交回来的结果，然后交付。团队之外，还有一个只为你工作的个人助理，你在 Mac 或微信里说一句，它能把事交给团队。一切都在你的机器上运行，每一次会话、子任务、审批和交付都记成事件，可以回放。

## 亮点

**团队**：替你做项目。

- **负责人 Agent 对目标负责。** 它决定哪些自己做、哪些派出去，打回返工、改派，最后交付。你不用再同时盯着四个终端。
- **一支团队，三种 Agent。** 每名数字员工绑定 Codex、Claude Code 或 Pi，各有自己的模型、指令和权限模式，同一支团队里可以混用。
- **[结果落地前有人检查。](#结果落地前有人检查)** 每个子任务都带验收标准，交回时逐条给出证据。另一名数字员工可以拿着 diff 独立验证，Janus 再补上它自己查出来的事。
- **[一个收件箱，只放该你处理的事。](#只有你的决定才找你)** 审批、只有你能回答的问题、等验收的交付，从各个工作区汇总到一处。技术上的取舍由负责人 Agent 自己定。
- **[值班。](#从任务到值班)** 让工作区的负责人 Agent 按时间表醒来：看一眼，把要改的派成任务，只有必须你决定的才问你。
- **[离开电脑也能解卡。](#离开电脑也能解卡)** 手机扫码配对，经局域网或 Tailscale 回答让任务停下来的请求。

**[助理](#个人助理预览)**：只为你一个人工作（预览）。

- **读你指定的信息。** 文件夹、你在 Agent 会话里说的话、你勾选的应用的通知，用的是你自己配置的模型接口。
- **简报、跟进和关于你的 Wiki。** 每天一份简报；你答应别人的事记成跟进，一键派给团队；它对你的了解写成 Wiki（「另一个我」），在这里或 Obsidian 里都能改，每条都写明来自哪里。
- **主动告诉你，也在微信里回答你。** 它判断哪些通知值得告诉你；你可以在手机微信里和它说话。
- **把事交给团队。** 你说一句，它把事写成目标交给你允许的工作区；团队的提问和交付回到你们的对话里。
- **只提方案，不擅自动手。** 你同意之前它什么都不收集；改文件夹要你逐项批准；只把事交给你允许的工作区，每个都可以设成先问你。

**底座**

- **本地优先，可回放。** 一台 Mac，不用注册账号。数据都在 `~/.janus`，每一步都是事件：任务可以回放到任意一步，服务重启后接着做。
- **不动你的环境。** 每个任务在自己的 Git worktree 里进行，交付时合回你的分支。Janus 从不写 `~/.codex` 和 `~/.claude`。
- **[由 Agent 开发。](#janus-也是这样造出来的)** Janus 自己的改动由编码 Agent 编写、审查和合并，每条规则都来自一次真实的问题。

## 上手

需要 Apple 芯片的 Mac、macOS 15 以上。安装包自带 Janus 服务和 Node.js，各 Agent 的适配器自带对应的 CLI，不用另装别的东西。

1. **下载**：在 [GitHub Releases](https://github.com/duoyuli/Janus/releases/latest) 下载 `Janus-<版本>.dmg`，把 Janus 拖进「应用程序」。第一次打开时，macOS 可能提示无法验证开发者（安装包没有用 Apple 证书签名）：到「系统设置 › 隐私与安全性」点「仍要打开」。打开后有一段新手引导，带你走完下面几步，之后在「设置 › 通用 › 新手引导」可以重新看。
2. **添加 Agent**：在「设置 › 数字员工」中添加，并运行配置检查。选「复制本机配置」可以沿用这台 Mac 上已有的模型设置和登录，也可以重新登录，或者用自定义 API。
3. **给数字员工绑定 Agent**：选择模型和权限模式，需要它带队时开启「可以担任负责人」。默认已有一支五人团队。
4. **新建工作区**：选一个目录，挑好团队，指定负责人 Agent。
5. **输入目标**：在工作区首页输入，点「交给负责人」。

第 2、3 步也可以交给你终端里的 Claude Code 或 Codex：点「让 Agent 来配置」（在工作区页顶上的进度条和「设置 › 数字员工」），把复制的那段话发给它。它用 Janus 自带的 `janus` 命令看现状、出方案，你确认后再接入 Agent、绑定数字员工、配个人助理的模型；凭据只经剪贴板或环境变量传给命令，不出现在命令行和输出里。

手头没有合适的项目时，把仓库里的示例复制到仓库之外，用复制出来的目录建工作区：

```sh
cp -R examples/calc ~/calc && cd ~/calc && git init && git add -A && git commit -m init
```

权限、更新、示例项目和从源码构建见[安装说明](#安装说明)。

## 为什么是 Janus

一个编码 Agent 只是一件工具。同时开四个，你就成了它们的经理。你要把一个 Agent 的结果交给另一个审查，决定审查出的问题由谁来改，重启卡住的 Agent，还要避免两个 Agent 同时改一个文件。

模型已经够聪明了，缺的是围绕它们的组织。目标要有人负责，工作和问题要有地方摆出来，哪些事该找你要有规矩，结果落地前要有人检查。Janus 就是这个组织。

Janus 是罗马神话中的门神，一张面孔朝向未来的创造，一张回望做完的工作。它也是 Joint Adversarial Network for Unified Software 的缩写，这正是 Janus 的工作方式：一个 Agent 做出的成果，要经过另一方的检查，经得住的才交付。

## 怎样工作

```mermaid
flowchart LR
    you(["你"]) -->|目标| lead["负责人 Agent"]
    lead -->|"子任务和验收标准"| board[("共享看板")]
    board --> a["协作者 Agent"]
    board --> b["协作者 Agent"]
    board --> v["独立验证"]
    a -->|"结果和证据"| lead
    b -->|"结果和证据"| lead
    v -->|结论| lead
    lead -->|交付| inbox[["你的收件箱"]]
    lead -.->|"只有你能做的决定"| inbox
    inbox -->|"验收，或让它再改"| lead
```

1. **你提出目标**。目标提在工作区里：一个本机目录，加上一支数字员工团队，其中一名是负责人 Agent。
2. **负责人 Agent 推进目标**。它用 `/goal` 推进：目标小，在自己的会话里直接做完；目标大，就提交子任务，写明由谁做、依赖和验收标准，Janus 先校验再执行。
3. **协作者 Agent 做子任务**，每个子任务一个会话。进展、阻塞和提问写在共享看板上。协作者 Agent 之间不直接通讯，一切都经过负责人 Agent。派出子任务后，负责人 Agent 只做调度：打回返工、改派，或者检查结果，不再自己接手。
4. **负责人 Agent 交付**。你验收结果，或者让它再改，改完再交付一次。

## 功能

### 结果落地前有人检查

每个子任务都带验收标准。做子任务的 Agent 逐条回答，给出证据，并说明证据是怎么来的：跑了测试、执行了命令、读了代码，还是只靠推断。漏答标准的结果，Janus 会发回去补。负责人 Agent 还可以安排独立验证：由另一名数字员工拿着 diff 核对，给出结论。

交付卡片（见页首的截图）最上面是负责人 Agent 的结论，接着是一行数字，写明哪些标准是运行验证的、哪些只是说法，然后列出需要你看的事。每一条都标明来源：负责人 Agent 留给你的问题，或者 Janus 自己查出来的事，例如没通过的标准、改了文件却没有独立验证、负责人 Agent 自己改的文件。

### 只有你的决定才找你

技术选型和取舍由负责人 Agent 自己定。审批、负责人 Agent 交给你的决定、等验收的交付，都从各个工作区汇总到一个收件箱。选择题直接在收件箱里回答，没有人在等的可以稍后再看，不想管的可以忽略。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/inbox-zh-dark.png">
    <img src="docs/assets/screenshots/inbox-zh-light.png" width="880" alt="Janus 的收件箱，列着三个工作区的四件事：两个等验收的交付，一条 Agent 请求执行的命令，一个负责人 Agent 提出、带两个选项的问题">
  </picture>
</p>
<p align="center"><sub>收件箱：一个等验收的交付，一条 Agent 想执行的命令，一个只有你能回答的问题。</sub></p>

### 看它干活，插话或接管

每个任务的中间是你和负责人的对话。谁开了工、交了什么、哪里返工、哪里卡住，都按时间出现在这段对话里，等你处理的事会 @你。每名协作者的工作记录各占一个标签，里面有它的计划、思考、每一次工具调用和上下文用了多少。点一下就能看它干活、插话或接管。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/session-zh-dark.png">
    <img src="docs/assets/screenshots/session-zh-light.png" width="880" alt="Janus 里一个任务，打开了雷军的标签，中间是它的工作记录：计划完成了三分之二，测试正在运行，下方是插话和接管的按钮；右边是这个子任务的话题，写着负责人派的活和验收标准">
  </picture>
</p>
<p align="center"><sub>点开一名协作者的标签看它的工作记录：它正在做独立验证。</sub></p>

### 从任务到值班

任务是一个目标，从开始到交付。值班让工作区的负责人 Agent 按你定的时间表醒来，时间表可以用预设，也可以写五段 cron 表达式。它看一眼，一两句话能答的直接答，要改东西的派成新任务。任务结束时，值班再醒来看结果。只有你能决定的才问你，它做的事都到收件箱。

没有时间和 token 预算。每个任务和子任务的 token、费用和上下文用量都看得到，但不设上限。唯一的限制是机器本身：默认最多 8 个任务同时进行、最多 12 个 Agent 进程同时打开，其余的排队。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/workspace-zh-dark.png">
    <img src="docs/assets/screenshots/workspace-zh-light.png" width="880" alt="Janus 的一个工作区：团队、共享资料和团队记忆，目标输入框，一个等验收的交付，两个按时间表运行的值班，以及任务记录">
  </picture>
</p>
<p align="center"><sub>一个工作区：团队、目标输入框、待处理的事、值班和任务记录。</sub></p>

### 离开电脑也能解卡

在 Mac 上打开「设置 › 手机访问」，同一局域网或同一 Tailscale 里的手机扫二维码配对。Web 版由 Janus 服务直接提供，手机上不用装任何东西。它只做离开电脑时要做的事：在收件箱里点选回答，看每个子任务由谁在做、到了哪一步，处理让任务停下来的审批和提问，给负责人发一句话，或者一句话新建任务。验收、diff、设置和值班回到 Mac 上做。

每台配对的设备都列在 Mac 的设置里，取消配对后立即失效。局域网里是明文 HTTP，只在可信的网络上打开。在外面经 Tailscale 连回来，不要把端口转发到外网。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/web-zh-dark.png">
    <img src="docs/assets/screenshots/web-zh-light.png" width="560" alt="手机上的 Janus Web 版：左边是收件箱，列着等验收的交付、一条等批准的命令和负责人的一个选择题；右边是一个任务页，负责人的提问和协作者的审批都能当场处理">
  </picture>
</p>
<p align="center"><sub>手机上的 Web 版：收件箱里直接点选回答，任务页上当场处理提问和审批。</sub></p>

### 个人助理（预览）

「助理」不属于任何团队，只为你工作。它用你自己配置的模型接口（OpenAI Chat Completions、OpenAI Responses 或 Anthropic Messages 格式）读你指定的本机信息：文件夹、你在 Claude Code、Codex 和 Pi 会话里说的话（不取 Agent 的回复）、你勾选的应用的系统通知。

- **简报**：每天写一份，默认 08:30。每份都留着，可以按日期翻看那天读了什么、记了什么、之后做成了什么。
- **另一个我**：它对你、你的项目、常打交道的人和关心的主题的了解写成一页页 Markdown，每条写明来自哪里。这个文件夹是一个 Git 仓库，也是一个 Obsidian 库：在这里或 Obsidian 里改都行，看得到谁改了什么，每次修改都能撤销。你写的它不改，新信息和它冲突时只提建议，等你决定；标成私有的页它读不到。
- **跟进**：它记下你要跟进的事（答应别人的、别人在等你的、有截止时间的），认出是哪个团队的事。你看过 Janus 写好的目标，一键派给这个团队，之后跟进上写着它做到哪了。简报下面列出 Wiki 的变化、等你决定的建议和可以派出去的跟进。
- **主动告诉你**：对你选定的应用，它判断哪些通知值得告诉你；安静时段来的事先留着。
- **在微信里和它说话**：用手机微信扫码，连上你自己的微信 ClawBot。在微信里发的话就是同一段对话，简报也可以选择同时发到微信。只认你扫码的这个微信号，批准和改设置仍在 Mac 上。
- **把事交给团队**：在助理的「与团队协作」页上给每个工作区选一档：不能派（默认）、先问我、直接派。你说的事它写成目标交给合适的团队，目标里分开写着你的原话和它补充的背景。它读过通知或文件夹里的内容时只起草，等你点「派出」或回复「派1」。团队的提问和交付由 Janus 写进你们的对话（从微信说的也发回微信），你直接回复，它就转给负责人；批准和验收仍在 Mac 或手机网页上。
- **只提方案，不擅自动手**：改文件夹时它只能提方案，逐项列出。你可以只批准其中几项，做完的还能撤销。它不能发消息、删除文件或付款。

开始收集之前，它先说明这些信息会发给你配置的模型接口、存在本机不加密，你同意之后才开始；随时可以撤回，或删除它的全部数据。助理的接口只回答这台 Mac 上的应用，配对的手机读不到。连上微信时，你和它在微信里说的话经过微信的服务器。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/assistant-zh-dark.png">
    <img src="docs/assets/screenshots/assistant-zh-light.png" width="880" alt="Janus 的个人助理：工具栏里是它的三页（对话、简报、上下文）；对话卡片的开头是等你批准的整理方案和跟进，下面是三轮对话，每次回复下面列出记下的跟进、整理方案和 Wiki 的修改">
  </picture>
</p>
<p align="center"><sub>个人助理：回复下面列出这次记下的东西；整理下载文件夹的方案在对话开头等你批准。</sub></p>

### 其他

- **worktree，交付时合回。** 在 Git 仓库上，每个任务从你的 `HEAD` 开始，在自己的 worktree 里进行；目录里有没提交的改动时，会问你带不带上。每次交付把你原来所在的分支快进到结果，也可以改成放到任务自己的新分支。Janus 不会在你的目录里留下做了一半的合并，也不会丢掉你没提交的改动；合不下去时，负责人 Agent 会问你。
- **文件有归属。** 可能同时执行的子任务不能负责同一批文件，否则整份编排被拒绝。Agent 改了别的子任务负责的文件，会立即被报告。
- **回放和审计。** 每一次会话、编排、审批、产物和交付都是事件。审计日志可以把任务回放到任意一条事件。
- **原生权限。** 每个 Agent 保留自己的权限模式，Janus 不再叠加一套开关。
- **越用越懂项目的团队。** 工作区有共享资料，每个任务都从它开始；还有团队记忆：Agent 为之后的任务记下的笔记，每条记着是谁写的、依据哪些文件，每个旧版本都留着。
- **Skill 和 MCP 只保存一份。** 资源库里的 Skill 和 MCP 服务器给所有数字员工，每个会话只经一个 Skill 和一个 MCP 服务器拿到它们，不写任何 Agent 的配置文件。
- **聊着天招人。** 请招聘顾问在对话里为你的行业设计一组数字员工，改好它的提议再创建。分组可以导出成 Markdown 文件。
- **对话。** 在工作区之外和一个 Agent（Codex、Claude Code、Pi）或一名数字员工一对一聊，可以选一个项目文件夹让它直接在里面改，会话视图和任务相同。
- **就地更新。** 新版本在设置里安装，只下载变化的部分。界面有简体中文和 English。
- **一键反馈。** 侧栏底部的反馈按钮（或「帮助 › 反馈问题…」）把你写的几句话填成一个 GitHub issue，你点提交就行。

## 支持的 Agent

Janus 通过 ACP（Agent Client Protocol）连接 Agent。每个 Agent 在 `~/.janus` 下有自己的配置目录，你自己的环境不会被改动。

| Agent | 在团队里 | 登录方式 | 没有指定权限模式时 |
| --- | --- | --- | --- |
| Codex | 负责人或协作者 | 复制本机配置、ChatGPT 登录或自定义 API | Full access |
| Claude Code | 负责人或协作者 | 复制本机配置、Claude 订阅令牌或自定义 API | Bypass permissions |
| Pi | 协作者和对话（它没有 `/goal`） | 复制本机配置或 API Key | Pi 没有权限模式 |

按这些默认值，目标执行中不会停下来等审批。想让它先问你，就给那名数字员工选一个更严格的模式。

## 适用范围与安全

Janus 是单机、单用户的工具。投入真实项目前，先了解这些限制：

- **没有操作系统级沙箱。** Agent 看到的是你用户目录的镜像，`gh`、SSH 和其他工具照常能用。除了你挡住的路径，里面的一切它们都能读写。默认挡住的是其他 Agent 的配置和高危凭据。
- **任务会修改你的目录。** 在 Git 仓库上，改在 worktree 里，交付时合回；不是 Git 仓库时直接修改这个目录，不留 diff。
- **服务只在本机。** 它只让本机的 Janus 应用和在 Mac 上扫码配对过的手机、浏览器进来，局域网里是明文 HTTP。
- **助理会把数据发出去。** 你指定的信息会发给你配置的模型接口；它派给团队的目标（你的原话和它补充的背景）会发给团队 Agent 的模型。

完整的清单见[安全边界](docs/operations/20261031-security.md)。

## Janus 也是这样造出来的

Janus 由 Agent 开发：仓库的改动由编码 Agent 按 [AGENTS.md](AGENTS.md) 编写、审查和合并。合并前检查的每一条都来自一次真实的问题：任务删掉过仓库里的文件，协作者 Agent 在看板上冒充过负责人 Agent。[LESSONS.md](LESSONS.md) 里记着 50 多条这样的教训，[docs/decisions](docs/decisions/index.md) 里有 80 多份决策记录。每次改动最后都运行 `just e2e`：在真实构建的服务和应用上跑完每条用户旅程，并把页面上的数据和服务端的记录逐项核对。

## 安装说明

- **macOS 版本**：Janus 支持最近三个 macOS 大版本（15、26、27）。
- **权限**：第一次打开时，Janus 显示完整磁盘访问、应用程序管理和屏幕录制的权限引导。一个按钮按顺序处理，授权仍需在系统界面开启。引导也在「设置 › 通用 › macOS 权限」里，见 [macOS 权限](docs/architecture/20261031-frontend.md#macos_permissions)。
- **更新**：之后的新版本在「设置 › 通用 › 更新」中安装，应用重启后进入新版本。默认跟随稳定版；想先用还在测试的功能，把更新渠道改成「测试版（RC）」。
- **语言**：按 ⌘, 打开设置，在「通用 › 语言」中选择「跟随系统」「简体中文」或「English」。
- **通过 API 接入 Claude**：在「认证」中选择「自定义 API」，点「填入模板」或直接粘贴多行 `export KEY=value`，一起设置网关地址、令牌和模型。
- **已有的服务**：应用自带 Janus 服务。如果你已经用 `just start` 运行了 Janus，应用会直接连接它，见[部署方案](docs/operations/20261031-deployment.md#macos_app)。
- **示例项目**：`examples/calc/` 用作工作区前必须先复制到仓库之外。建成 Git 仓库并提交一次后，每个任务在自己的 worktree 里进行，留下 diff。不是 Git 仓库时 Agent 直接修改这个目录；同一个目录上已有进行中的任务时，Janus 只提醒、不阻止。可以用 `python3 -m unittest discover -s ~/calc` 验证结果。

<details>
<summary><b>从源码构建</b></summary>

需要 Rust 工具链和 Cargo（edition 2024）、Swift 6（Xcode 或命令行工具）、[just](https://github.com/casey/just)，以及 Node.js 22.19 或更高和随它安装的 npm。第一次使用某个 Agent 时需要网络，用来下载它的 ACP 适配器。

```sh
just install   # 先构建 Web 版，再编译服务（Web 版嵌在里面）并安装到 ~/.janus/bin/janus
just start     # 以服务方式启动：登录后自动运行（macOS）；也可以用 just run 在前台运行
just mac       # 从源码运行应用，连接这个服务
```

`just dmg` 在本机打包出 `Janus.app` 和 DMG。开发时用 `just dev` 从源码启动服务。`just` 不带参数会列出全部命令。

仓库只放代码。Janus 的数据、适配器、配置和日志都在 `~/.janus`，详见[部署方案](docs/operations/20261031-deployment.md)。

</details>

## 核心概念

| 概念 | 说明 |
| --- | --- |
| Agent | 一个可启动的编码 Agent（Codex、Claude Code 或 Pi），有独立的配置目录和凭据。 |
| 数字员工 | 绑定一个 Agent，指定名字、头像、职责、指令、模型、推理强度和权限模式。默认有一支五人团队（负责人、产品、研发、质量、市场运营），还有「老友」和「招聘顾问」。 |
| 负责人 Agent | 一名开启「可以担任负责人」的数字员工，绑定 Codex 或 Claude Code。它用 `/goal` 推进目标，派出子任务，检查结果后交付。值班也由它执行。 |
| 协作者 Agent | 团队里负责人 Agent 以外的数字员工，接负责人 Agent 派出的子任务。 |
| 工作区 | 一个本机目录，加上一支数字员工团队（其中一名是负责人 Agent）和共享资料。每个任务和值班都从共享资料开始。 |
| 任务 | 在工作区中提交的一个目标，从创建到交付、验收的全过程。 |
| 子任务与看板 | 负责人 Agent 派出的工作，每项写明由谁做、依赖和验收标准。进展、阻塞和提问写在共享看板上。 |
| 值班 | 按时间表醒来的负责人 Agent，时间按本机时区。它派出的任务和提给你的问题都到收件箱。 |
| 收件箱 | 所有工作区里等你处理的事。 |
| 团队记忆 | 工作区里 Agent 在任务中记下、之后的任务会读到的笔记。攒够几个交付的任务后，负责人 Agent 会合并重复的、删掉过时的，改了什么可以逐条看，也可以撤销。 |
| 资源库 | Skill 和 MCP 服务器只保存一份，给所有数字员工。Skill 可以从 GitHub 仓库或本机文件夹导入，或在应用中写；MCP 服务器填写表单、粘贴 JSON，或从「推荐」一键添加。 |
| 对话 | 和一个 Agent 或一名数字员工一对一对话，不属于任何工作区。没选项目时在新建的目录里工作，删除对话时目录一起删除；选了项目时直接改那个文件夹，删除对话不影响它。 |
| 手机访问 | 在 Mac 上扫码配对的手机和浏览器，用的是 Web 版。 |
| 助理 | 只为你工作的个人助理（预览），能把你说的事交给你允许的工作区。 |

## 文档

工程文档从 [docs/index.md](docs/index.md) 开始，按用途分为七类：

| 分类 | 内容 |
| --- | --- |
| [架构](docs/architecture/index.md) | 组件与数据流、模块与启动顺序、存储布局、ACP 适配器管理、macOS 应用、Web 客户端 |
| [领域](docs/domains/index.md) | 负责人、协作者和编排器的分工，任务（Run）的生命周期、目标模式与共享看板、Agent / 数字员工 / 工作区与权限模式、对话、值班、团队记忆、资源库、个人助理 |
| [接口](docs/interfaces/index.md) | HTTP API、事件、看板 MCP 工具、ACP 集成、配置 |
| [运维](docs/operations/index.md) | 部署方案、CI 与发布、运行手册、测试、安全边界 |
| [决策](docs/decisions/index.md) | 架构决策记录（ADR） |
| [研究](docs/research/index.md) | 外部多 Agent 协作与 Agent Team 的观察报告，以及给本项目的借鉴建议 |
| [审查](docs/review/index.md) | 代码审查和审计报告 |

每个版本的变化（包括缺陷修复）都记在[更新记录](CHANGELOG.md)里。在本仓库工作的编码 Agent 先读 [AGENTS.md](AGENTS.md)（`CLAUDE.md` 指向同一文件）。

本页的截图是真实应用里的演示数据。

## 许可证

Janus 以 [MIT 许可证](LICENSE)发布。
