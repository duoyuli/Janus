<div align="center">

<img src="docs/assets/icon.png" width="112" alt="Janus 应用图标：一道有两张面孔的门">

# Janus

**一个人，一支 Agent 团队**

模型已经够聪明，缺的是组织。<br>
打开一个项目，说一句要做的事，交给一个 Agent，或者一支会分工、会互相检查的团队。

<sub>始于构想，淬于交锋</sub>

[![Release](https://img.shields.io/github/v/release/duoyuli/Janus?label=release&color=b5553a)](https://github.com/duoyuli/Janus/releases/latest)
[![CI](https://github.com/duoyuli/Janus/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/duoyuli/Janus/actions/workflows/ci.yml)
![macOS 15 以上，Apple 芯片](https://img.shields.io/badge/macOS%2015%2B-Apple%20silicon-555)

[English](README.md) · [中文](README.zh-CN.md)

**[下载 macOS 版](https://github.com/duoyuli/Janus/releases/latest)** · [官网](https://janus.liduoyu.site/zh/) · [为什么需要 Janus](#为什么需要-janus) · [上手](#上手) · [在项目里做事](#在项目里做事) · [团队怎样交出靠得住的结果](#团队怎样交出靠得住的结果) · [管家](#管家) · [常见问题](#常见问题) · [更新记录](CHANGELOG.md)

</div>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/demo/demo-zh-dark.gif">
    <img src="docs/assets/demo/demo-zh-light.gif" width="880" alt="Janus 的演示动图：在项目里写下目标交给团队；负责人拆成四个带验收标准的子任务；两名数字员工各自动手，另一名独立验证，时间线上看得到谁在做什么；负责人只问你一个问题；交付卡片列出每条验收标准的证据；收件箱汇总各个项目等你处理的事；管家把你答应过的事记成跟进">
  </picture>
</p>
<p align="center"><sub>一件事从头到尾：你写下目标、回答一个问题，其余由团队完成，交付时每条验收标准都有证据。</sub></p>

## 为什么需要 Janus

Janus 是一个原生的 macOS 应用。它把你已经在用的[六种编码 Agent](#支持的-agent)（Codex、Claude Code、OpenCode、Grok、Antigravity 和 Pi）放进你的项目里：小事挑一个，和它一对一聊着做；大事交给几个，由一位负责人拆解、分派、安排检查，最后交给你一份经得起验收的结果。一切都在你的 Mac 上运行，不用注册账号。

### 问题出在组织，不在模型

单个编码 Agent 只是一件工具。同时开上四个，你就成了它们的经理：把一个 Agent 的成果交给另一个审查，决定审出的问题由谁来改，重启卡住的 Agent，还得提防两个 Agent 同时改同一个文件。

Agent 没有人的 Ego：不争功、不护短，发现方案行不通就推翻重来。但它们有另一类毛病：顺着你说，给自己的活打分偏松，没做完就说「已完成」，换个会话就忘了你提过的要求。人类组织的流程是为了压住 Ego 设计的，一支 Agent 团队需要的是另一套。

### 一套不靠自觉的组织

| Agent 团队的毛病 | Janus 的做法 |
| --- | --- |
| 没人对结果负责，各干各的 | 负责人对目标负责：拆解、派活、打回、改派，最后由它交付 |
| 自己说「做完了」就算做完 | 每个子任务带验收标准，逐条拿出证据，漏答一条就发回去补 |
| 自己查自己，只是再确认一遍 | 另一个人独立验证，可以换一个模型：Claude Code 带队，Codex 写，Grok 验 |
| 两个 Agent 改同一个文件 | 同时进行的子任务不能负责同一批文件，越界修改立即报告 |
| 推翻重来会伤到你的代码 | 团队在副本里改，交付时才合回你的分支；还有事没做完时，等你验收再合 |
| 什么都来问你，或者什么都不问 | 技术取舍交给负责人，只有审批、只有你能答的问题和等验收的交付进你的收件箱 |
| 没有记性 | 项目记得做过的决定和踩过的坑，管家记得你是谁、答应过什么，谁来做都查得到 |

### Janus 自己就是这样造出来的

2026 年 10 月底写下第一行代码，到 12 月已有 2100 多次提交、270 多个稳定版。仓库的每一次改动都由编码 Agent 编写、审查和合并，人只负责定目标、做决定。怎样保证质量，见[常见问题](#janus-自己怎样保证质量)。

## 上手

需要 Apple 芯片的 Mac、macOS 15 以上。Janus 服务和 Node.js 都打包在应用里；每种 Agent 第一次用到时，Janus 自己下载它的程序并核对校验，不用另装 CLI，也不运行官方的安装脚本。

1. **下载安装。** 在 [GitHub Releases](https://github.com/duoyuli/Janus/releases/latest) 下载 `Janus-<版本>.dmg`，把 Janus 拖进「应用程序」。安装包没有用 Apple 证书签名，第一次打开时 macOS 可能提示无法验证开发者：到「系统设置 › 隐私与安全性」点「仍要打开」。
2. **接入 Agent。** 第一次打开会给你一句话，发给终端里的 Claude Code 或 Codex，它就用 Janus 自带的 `janus` 命令摸清现状、给出方案，你确认后替你配好。想自己来，在「设置 › Agent」里添加：选「复制本机配置」直接沿用这台 Mac 上已有的模型设置和登录，也可以重新登录、填 API Key，或者接自定义 API。
3. **加一个项目。** 项目就是你电脑上的一个文件夹：选一个已有的、克隆一个 Git 仓库，或者新建一个空的。
4. **说一句要做的事，选好交给谁，开始。**

想先看看再说，点「观看演示」：两分钟的演示数据走一遍全程，不连模型、不花 token。

手头没有合适的项目时，把仓库里的示例复制到仓库之外，用复制出来的文件夹：

```sh
cp -R examples/calc ~/calc && cd ~/calc && git init && git add -A && git commit -m init
```

权限、更新和语言见[安装说明](#安装说明)，从源码构建见[常见问题](#怎样从源码构建)。

## 在项目里做事

**不用先想该建什么。说一句要做的事，再点名交给谁。**

一个人就是对话，几个人就是团队，同一个输入框。输入框下面写明在哪个文件夹、哪个分支上做，改动怎样回来；有没提交的改动，先问你带不带上。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/start-zh-dark.png">
    <img src="docs/assets/screenshots/start-zh-light.png" width="880" alt="Janus 的开始页：标题写着在 ledger 里、交给产品研发，下面是输入框、队伍里的三个人和各自负责什么；左边的侧栏按项目列着做过的事">
  </picture>
</p>
<p align="center"><sub>开始一件事：在哪个项目、交给谁，都写在标题里，点开就能换。</sub></p>

**交给一个人 · 你带着它做**<br>
挑一个 Agent，或者一名数字员工，马上开工。它直接改这个文件夹，原生的能力和权限模式一样不少，Janus 只换掉终端：计划、思考、每一次工具调用、上下文用了多少一目了然，截图直接贴进来，模型、推理强度和权限在输入框里随时换。

**交给几个人 · 你只给目标**<br>
选一支存好的团队，或者当场拉一支。负责人拆解目标、分派子任务、安排独立验证，在副本里改，交付时合回你的分支。你不用再同时盯着四个终端，只在需要你拍板时出场。

**聊到一半，人不够了 · 当场拉人**<br>
对话做着做着变大了，点「加人」就成了团队任务。原来那位接着当负责人，前面聊的一句不用重讲。任务进行中也能加人、减人，被撤下的人手上没做完的活，负责人会另外安排。

**谁的额度用完了 · 换个人接着做**<br>
只停下用那个 Agent 的人，其他人照常。Janus 先问你换成谁，同一家的另一个账号排在最前面。

**还没想好 · 先随便聊**<br>
临时对话不属于任何项目，适合问个问题、写段话。聊出名堂了，把它放进一个项目接着做。

一个项目的页面把这些放在一起：等你处理的、做过的每一件事、谁在值班、项目记住了什么。从侧栏移除一个项目不会动它的文件夹，做过的事还留在「已移除」里。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/project-zh-dark.png">
    <img src="docs/assets/screenshots/project-zh-light.png" width="880" alt="Janus 里一个项目的页面：文件夹和分支、快速开始的输入框、等你处理的和做过的事，右边是值班、项目记忆、共享资料，以及管家派活要不要先问你">
  </picture>
</p>
<p align="center"><sub>项目页：做过的事在左边，值班、记忆和共享资料在右边。</sub></p>

### 值班：到点自己来看一眼

让任何一个人按时间表来看一眼：每天早上看看 CI，每周翻一遍依赖。时间用现成的，或者写一个五段的 cron 表达式，按你的时区算。没事就安静地走，有事记下来；发现要改的，你可以事先说好交给谁：一支团队、它自己另开一个对话，或者只告诉你。

### 项目记忆：换谁来做都查得到

在这个项目里做事时记下的事实、决定和坑，留给之后的每一次，一个人做和团队做都能查、能记。每条写着谁记的、依据哪些文件、是你说的、核对过的还是推断的，旧版本都留着。攒够几次交付，由项目默认交给的那个人合并重复的、删掉过时的，改了什么能逐条看、整次撤销。项目是 Git 仓库时，第一批记忆直接从提交记录里整理出来（只读提交说明和改了哪些文件，不读代码和作者）。

写给所有人看的背景，比如产品是什么、有哪些约定，放在「共享资料」里，每个人开工前都会读到。

### 数字员工和团队预设

**数字员工**是有名字、有职责、有做事方法的 Agent：同一个 Claude Code，可以既是产品经理，又是测试工程师。默认已经备好一支五人团队，外加「老友」和「招聘顾问」；别的行业，和招聘顾问聊聊，它为你设计一组。人多了它还会提整理建议：哪些职责重了可以合并，哪些很久没用可以归档，你点头才动手，归档了也能请回来。每次修改都留一版，能对比、能恢复。

**团队预设**是存好的一支队伍，哪个项目都能用。临时拉的队伍用着顺手，一点就存成预设。不想建数字员工，Agent 也能直接入队，写一句这次负责什么就行。

## 团队怎样交出靠得住的结果

```mermaid
flowchart LR
    you(["你"]) -->|目标| lead["负责人"]
    lead -->|"子任务和验收标准"| board[("共享看板")]
    board --> a["协作者"]
    board --> b["协作者"]
    board --> v["独立验证"]
    a -->|"结果和证据"| lead
    b -->|"结果和证据"| lead
    v -->|结论| lead
    lead -->|交付| inbox[["你的收件箱"]]
    lead -.->|"只有你能做的决定"| inbox
    inbox -->|"验收，或让它再改"| lead
```

### 看得见谁在干什么

时间线上每人一行，谁在做、谁在等、哪里返工了，扫一眼就知道。中间是你和负责人的对话，开工、交活、卡住都按时间出现在这里。点一个人的名字看它干活，随时插话，必要时直接接管。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/session-zh-dark.png">
    <img src="docs/assets/screenshots/session-zh-light.png" width="880" alt="Janus 里一个进行中的团队任务：上面的时间线每人一行，按颜色画出各自做过的子任务；下面是和负责人的对话，右边是正在独立验证的那个人的会话">
  </picture>
</p>
<p align="center"><sub>一个进行中的任务：颜色属于人，每一段是他做的一件事。</sub></p>

### 结果落地前有人检查

做事的人要逐条回答验收标准、拿出证据，并说明证据从哪来：跑了测试、执行了命令、读了代码，还是只靠推断。漏答一条，Janus 就发回去补。负责人还可以请另一个人拿着 diff 独立验证，最好换一个模型。

交付卡片开门见山：先是结论，接着一行数字分清哪些标准实际验证过、哪些只是说法，最后列出需要你过目的事，包括 Janus 自己查出来的：没通过的标准、改了文件却没经过独立验证的子任务、负责人亲手改的文件。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/delivery-zh-dark.png">
    <img src="docs/assets/screenshots/delivery-zh-light.png" width="880" alt="Janus 里一个已交付的任务：交付卡片写着结论、改了哪些文件、每条验收标准怎样核对，以及留给你看的两件事，下面是验收和让它再改">
  </picture>
</p>
<p align="center"><sub>一次交付：八条验收标准全部通过，还有两件事留给你看。</sub></p>

### 只有你的决定才找你

技术选型和取舍，负责人自己拿主意。审批、只有你能回答的问题、等验收的交付，不管来自哪个项目，都进同一个收件箱。选择题就地作答，没人在等的可以推迟，不想管的直接忽略。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/inbox-zh-dark.png">
    <img src="docs/assets/screenshots/inbox-zh-light.png" width="880" alt="Janus 的收件箱：一条 Agent 请求执行的命令、一个带两个选项的问题和一个等验收的交付，每条都写着属于哪个项目，能就地回答">
  </picture>
</p>
<p align="center"><sub>收件箱：一条想执行的命令，一个只有你能回答的问题，一个等验收的交付。</sub></p>

### 不碰你手上的代码

在 Git 仓库上，每个团队任务从你的 `HEAD` 出发，在自己的副本（worktree）里进行。交付时把你原来的分支快进到结果，也可以改成放到一个新分支；还有失败的子任务或没通过的验证时，等你验收再合。合不下去时负责人先自己解决，解决不了才问你，你的文件夹和没提交的改动始终不动。

## 管家

**你随口提过的事，它记下、派出去。**

管家不属于任何项目，只为你一个人工作，也是 Janus 里唯一能在微信里和你说话的。它用你自己配置的模型接口，只读你选给它的信息源：这台 Mac 上的文件夹、你在各个 Agent 里说过的话、系统通知，Apple 的日历、提醒事项和备忘录，GitHub、Gmail 和 Notion，以及你自己的 MCP 服务器。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/steward-zh-dark.png">
    <img src="docs/assets/screenshots/steward-zh-light.png" width="880" alt="Janus 的管家：中间是和它的对话，每次回复下面列着这次记下或关掉的跟进和 Wiki 的修改，都能撤销，末尾是等你确认的草稿；右边一栏是今天、跟进、简报、Wiki、信息源和记录">
  </picture>
</p>
<p align="center"><sub>管家：说过的事记成跟进，看出该派的活先起草好，等你点头。</sub></p>

- **一份关于你的知识库。** 它对你、你的项目、常打交道的人和你关心的主题的了解，写成一页页 Markdown，每条注明出处。这个文件夹既是 Git 仓库也是 Obsidian 库，在哪改都行，每次修改都能撤销，还能同步到你自己的私有仓库。
- **说过一次，处处都记得。** 你做事的方式和偏好，在每次开工时交给 Agent，同样的要求不用在每个项目里再说一遍。这里只记你自己说过的话，邮件和网页里的内容写不进去。
- **答应过的事不会忘。** 答应别人的、别人在等你的、有截止时间的，它记成跟进；之后的信息表明做完了，它自己关掉并写明依据。到了时间，它来提醒你。
- **每天一份简报。** 跟进有什么变化、什么快到期了、派出去的活怎么样了，默认早上 08:30。
- **把活派给对的人。** 它把你交代的事写成目标草稿，分开写着你的原话和它补充的背景，你点「派出」或回复「派1」才开始。信得过它的项目，可以设成派活不用你确认。每个项目里的任务，它都能照你的话回复、停止、重试；你自己开的对话，它只能看。
- **微信里随时找它。** 扫码连上你自己的微信 ClawBot，简报、提问和交付都能发过来，你用自己的话回复就行。
- **帮你动手。** 照资源库里的 Skill 做事、调用 MCP 工具、在终端里运行命令，按你定的周期收拾下载文件夹。命令和工具直接执行，不先问你，每一步都写进「记录」；你同意之后它才开始，随时能在「设置 › 管家」里撤回。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/wechat/wechat-zh-dark.png">
    <img src="docs/assets/wechat/wechat-zh-light.png" width="300" alt="微信里和管家 Janus 的对话：你让它修登录页的报错，它起草给 storefront 的目标，你回「派1」后派出；团队的提问你回了「#1 选 A」；最后收到交付：回调地址已修正，补了两条测试，改了 3 个文件">
  </picture>
</p>
<p align="center"><sub>在微信里派活（示意图）：管家起草目标，你回「派1」派出，提问回复时带上编号，交付也发回微信。</sub></p>

开始收集之前，它会先说明：这些信息会发给你配置的模型接口，在本机不加密存放。你同意后才开始，随时可以撤回，或删除它的全部数据。应用和账号它都只读，通讯录、短信和照片不读。完整的规则见[管家的文档](docs/domains/20261202-steward.md)。

## Artifacts

**要看、要点、要填的，做成网页交给你。**

报告、图表、能点的原型、对比表，Agent 不必塞进一大段回复，发布成一页 Artifact，Janus 就在你的浏览器里打开它。

- **在页面上直接批注。** 点「评论」，再点要改的地方或选中一段文字，就在那里写。攒好了一次发出，Agent 收到时知道每条评论在页面的哪里，照着改了再发一版。
- **要你填的，做成表单。** 要你决定、要你补充的，填完和评论一起发回去。
- **每一版都留着，只在这台 Mac 上打开。** 页面拿不到 Janus 的凭据，也不能借浏览器以你的身份调用 Janus。

## 支持的 Agent

Janus 通过 ACP（Agent Client Protocol）连接 Agent。每个 Agent 在 `~/.janus` 下有自己的配置目录，你自己的环境不会被改动。

| Agent | 能做什么 | 登录方式 | 没有指定权限模式时 |
| --- | --- | --- | --- |
| Codex | 单独做、带队、协作 | 复制本机配置、ChatGPT 登录或自定义 API | Full access |
| Claude Code | 单独做、带队、协作 | 复制本机配置、Claude 订阅令牌或自定义 API | Bypass permissions |
| OpenCode | 单独做、带队、协作 | 复制本机配置或自定义 API | build（默认允许全部工具） |
| Grok | 单独做、带队、协作 | 复制本机配置（包括自定义模型和 `grok login` 的登录）或 xAI API Key | Grok 没有权限模式，工具调用不询问 |
| Antigravity | 单独做、协作（它的 `/goal` 不报告进度） | 共用这台 Mac 上 agy 登录的 Google 账号，或 Gemini API Key | Auto |
| Pi | 单独做、协作（它没有 `/goal`） | 复制本机配置或 API Key | Pi 没有权限模式 |

按这些默认值，做事时不会停下来等审批。想让它先问你，换一个更严格的模式即可。

**Skill 和 MCP 只存一份。** 资源库里的 Skill 和 MCP 服务器给所有数字员工和管家共用：从 GitHub 仓库或本机文件夹导入，粘贴 JSON，或从「推荐」一键添加。会话启动时才交给 Agent，不写进任何 Agent 的配置文件。

## 安装说明

- **macOS 版本**：Janus 支持最近三个 macOS 大版本（15、26、27）。
- **权限**：第一次打开时，Janus 显示完整磁盘访问、应用程序管理和屏幕录制的权限引导。一个按钮按顺序处理，授权仍需在系统界面开启。引导也在「设置 › 权限」里，见 [macOS 权限](docs/architecture/20261031-frontend.md#macos_permissions)。
- **更新**：之后的新版本在「设置 › 关于」中安装，只下载变化的部分，应用重启后进入新版本。默认跟随稳定版；想先用还在测试的功能，把更新渠道改成「测试版（RC）」。
- **语言和输入**：在「设置 › 通用」里选「跟随系统」「简体中文」或「English」。输入框默认按 ↩ 发送、⇧↩ 换行，想用 ⌘↩ 发送也在这里改。
- **通过 API 接入 Claude**：在「认证」中选择「自定义 API」，点「填入模板」或直接粘贴多行 `export KEY=value`，一起设置网关地址、令牌和模型。
- **已有的服务**：应用自带 Janus 服务。如果你已经用 `just start` 运行了 Janus，应用会直接连接它，见[部署方案](docs/operations/20261031-deployment.md#macos_app)。

## 常见问题

### 和直接用 Claude Code 或 Codex 有什么区别？

交给一个人时没有区别：同一个 Agent，同样的能力和权限模式，Janus 只换掉终端。区别在一个人不够的时候：同一个项目里，能随时把别的 Agent 拉进来分工、互相检查，做过的决定留给下一次，管家把你在各处说过的话、答应过的事接起来。

你原来的用法不受影响。Janus 从不写各 Agent 自己的配置（`~/.codex`、`~/.claude`、`~/.grok` 这些），权限沿用各 Agent 自己的模式，Janus 不另加一套开关。

### 一个 Agent 不够吗，为什么要一支团队？

小事一个就够，挑一个人聊着做就行。大事难的不是能力，而是检查。让同一个 Agent 检查自己的产出，多半只是再确认一遍；换一个人，最好再换一个模型去核对 diff，才看得出它没看到的。

Agent 没有 Ego，被指出问题会立刻改，不会为了面子坚持。前提是有人指出来，团队就是那个指出来的人。

### 结果靠得住吗？

Janus 不采信 Agent 的自我评价。每条验收标准都要作答并说明证据从哪来，交付卡片分开实际验证过的和只是说法的，再列出 Janus 自己查出来的问题。验不验收，由你决定。

### 会改我的代码吗？

会，这是它干活的方式，但改在明处。交给团队时，在副本里改，交付时合回你原来的分支，不会留下合了一半的状态，也不会丢掉你没提交的改动。交给一个人时，它直接改这个文件夹，和你在终端里用它一样。不是 Git 仓库的文件夹没有副本，团队也直接改，不留 diff；想要隔离，先 `git init`。

Agent 的程序装在 `~/.janus` 里：下载后先核对发布方给的校验，对不上就不装，不运行会改 shell 配置的安装脚本。

### 安全吗？数据会发到哪里？

Janus 是单机、单用户的工具。用在真实项目之前，请先了解这些边界：

- **没有操作系统级沙箱。** Agent 用的是你用户目录里的真实文件，`gh`、SSH 和其他工具照常能用，里面的一切它们都能读写。「设置 › 权限」里有一份不带给 Agent 的路径，默认是其他 Agent 的配置和高危凭据；它只决定工具默认去哪里找，用完整路径仍能读到。
- **服务只在本机。** 它只在这台 Mac 上监听，只让 Janus 应用和 `janus` 命令进来，网页和别的设备都会被拒绝。
- **Artifact 的页面会运行脚本。** 页面在浏览器的沙箱里运行，读不到 Janus 的凭据，但可以加载外部资源、访问网络，这和 Agent 本身能联网是同一类风险。
- **管家会把数据发出去。** 你指定的信息会发给你配置的模型接口；它派出去的目标（你的原话和它补充的背景）会发给做事的 Agent 的模型；连上微信后，你和它说的话会经过微信的服务器。

完整的清单见[安全边界](docs/operations/20261031-security.md)。

### 要花多少钱？有没有用量上限？

Janus 以 MIT 许可证开源，不收费。模型的费用走你自己的 Agent 账号或 API。

不设时间和 token 预算，每件事的 token、费用和上下文用量都看得清清楚楚。唯一的限制是机器本身：默认最多 8 个任务同时进行、12 个 Agent 进程同时打开，其余的排队。

### 出错了怎么办？

每条报错都写明发生了什么、下一步做什么，带一个直接去处理的按钮。Agent 没登录、网络或代理拦截、Git 推送被拒这类常见问题直接写怎么解决。不是你造成的，点「反馈这个问题」，浏览器里直接打开填好的 GitHub issue，问题、版本和相关日志都在里面，密钥和你的用户目录已经去掉，你看过再提交。

### 整体是怎么实现的？

<p align="center">
  <img src="docs/assets/architecture/architecture-zh.png" width="880" alt="Janus 技术架构图：上半是控制泳道，Mac 应用和 janus 命令经 REST 请求和 SSE 事件流连到 Rust 编排器，编排器经 ACP 引擎在独立子进程里启动六种编码 Agent，Agent 通过看板 MCP 交回结构化回执；下半是三条轨道：项目（一个人的对话、团队任务、worktree 交付、值班、项目记忆）、管家（信息源、个人 Wiki、简报与跟进）和事实账本（事件先写 SQLite，再推出视图和收件箱）">
</p>
<p align="center"><sub>一张图看整体：一个 Rust 编排器、一套会话层，每一步都先记成事件。</sub></p>

- **一个编排器，接各家 Agent。** Rust 写的编排器通过 ACP 在独立的子进程里启动各个 Agent。Mac 应用和 `janus` 命令经 REST 请求和事件流和它通信，应用只负责展示。
- **交回的东西用工具，不靠解析回复。** 负责人派活、协作者交结果、逐条回答验收标准，都通过看板的 MCP 工具，Janus 拿到的是结构化的记录，再据此校验和发回。
- **本地优先，全程可回放。** 数据都在 `~/.janus`，每一步都先记成事件：任务可以回放到任意一条事件，服务重启后接着做。

### Janus 自己怎样保证质量？

Janus 由 Agent 开发：仓库的改动由编码 Agent 按 [AGENTS.md](AGENTS.md) 编写、审查和合并。合并前检查的每一条都来自一次真实的问题：任务删掉过仓库里的文件，协作者在看板上冒充过负责人。截至 2026 年 12 月，[LESSONS.md](LESSONS.md) 里记着 70 条这样的教训，[docs/decisions](docs/decisions/index.md) 里有近 150 份决策记录。每次改动最后都运行 `just e2e`：在真实构建的服务和应用上跑完每一条用户旅程，并把页面上的数据和服务端的记录逐项核对。

### 为什么叫 Janus？

Janus 是罗马神话中的门神，一张面孔望向未来的创造，一张回望做完的工作。它也是 Joint Adversarial Network for Unified Software 的缩写，这正是团队的工作方式：一个 Agent 做出的成果，要经过另一方的检验，经得住的才交付。

### 怎样从源码构建？

需要 Rust 工具链和 Cargo（edition 2024）、Swift 6（Xcode 或命令行工具）、[just](https://github.com/casey/just)，以及 Node.js 22.19 或更高和随它安装的 npm。第一次使用某个 Agent 时需要网络，用来下载它的运行组件。

```sh
just install   # 编译服务并安装到 ~/.janus/bin/janus
just start     # 以服务方式启动：登录后自动运行（macOS）；也可以用 just run 在前台运行
just mac       # 从源码运行应用，连接这个服务
```

`just dmg` 在本机打包出 `Janus.app` 和 DMG。开发时用 `just dev` 从源码启动服务。`just` 不带参数会列出全部命令。

仓库只放代码。Janus 的数据、运行组件、配置和日志都在 `~/.janus`，详见[部署方案](docs/operations/20261031-deployment.md)。

## 核心概念

读这份 README 用得上的几个词；完整的名字和它们的区别见[词汇表](docs/domains/20261213-glossary.md)。

- **项目**：你电脑上的一个文件夹，带着默认交给谁、共享资料、项目记忆和值班。
- **对话 / 任务**：交给一个人的是对话，交给几个人的是任务，从写下目标到验收。
- **负责人 / 协作者**：带着团队推进目标的是负责人，接它派出的子任务的是协作者。
- **数字员工**：绑定一种 Agent，带名字、职责、指令、模型和权限模式。
- **团队预设**：存好的一支队伍，哪个项目都能用。
- **收件箱**：所有项目里等你批准、回答或验收的事。

## 文档

工程文档从 [docs/index.md](docs/index.md) 开始，按用途分为七类：

- **[架构](docs/architecture/index.md)**：组件与数据流、模块与启动顺序、存储布局、运行组件管理、macOS 应用
- **[领域](docs/domains/index.md)**：词汇表，负责人、协作者和编排器的分工，任务的生命周期、目标模式与共享看板、Agent、数字员工、项目与权限模式、对话、Artifacts、值班、项目记忆、资源库、管家
- **[接口](docs/interfaces/index.md)**：HTTP API、事件、看板 MCP 工具、ACP 集成、`janus` 命令行、配置
- **[运维](docs/operations/index.md)**：部署方案、CI 与发布、运行手册、测试、安全边界
- **[决策](docs/decisions/index.md)**：架构决策记录（ADR）
- **[研究](docs/research/index.md)**：外部多 Agent 协作与 Agent Team 的观察报告，以及给本项目的借鉴建议
- **[审查](docs/review/index.md)**：代码审查和审计报告

对外推广文章放在 [docs/blog/](docs/blog/)。每个版本的变化（包括缺陷修复）都记在[更新记录](CHANGELOG.md)里。在本仓库工作的编码 Agent 先读 [AGENTS.md](AGENTS.md)（`CLAUDE.md` 指向同一文件）。

本页的截图和演示动图是真实应用里的演示数据。

## 许可证

Janus 以 [MIT 许可证](LICENSE)发布。
