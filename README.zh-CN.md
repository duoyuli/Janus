<div align="center">

<img src="docs/assets/icon.png" width="112" alt="Janus 应用图标：一道有两张面孔的门">

# Janus

**一个人，一支 Agent 团队**

你说要什么，Janus 让 Codex、Claude Code 这些编码 Agent 分头去做，<br>
做完先换个人挑错，再交到你手上。<br>
事情再多，你也只用和一位项目主控说。<br>
人不在电脑前，在微信、飞书或 Telegram 里跟管家说一声，照样派活、拍板、收结果。

<sub>始于构想，淬于交锋</sub>

[![Release](https://img.shields.io/github/v/release/duoyuli/Janus?label=release&color=b5553a)](https://github.com/duoyuli/Janus/releases/latest)
![macOS 15 以上，Apple 芯片](https://img.shields.io/badge/macOS%2015%2B-Apple%20silicon-555)
![Windows 11](https://img.shields.io/badge/Windows%2011-x64-555)

[English](README.md) · [中文](README.zh-CN.md)

**[下载 macOS 或 Windows 版](https://github.com/duoyuli/Janus/releases/latest)** · [官网](https://janus.liduoyu.site/zh/) · [上手](#上手) · [一件事，从头到尾](#一件事从头到尾) · [项目主控](#项目主控) · [管家](#管家) · [常见问题](#常见问题) · [更新记录](CHANGELOG.md)

</div>

Janus 是原生的 macOS 和 Windows 应用，用你已有的 Agent 账号，在你自己的电脑上运行，不用注册，MIT 开源。接上 Agent，选一个文件夹，说一句要做的事，就开始了。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/demo/demo-zh-dark.gif">
    <img src="docs/assets/demo/demo-zh-light.gif" width="880" alt="Janus 的演示动图：在项目里写下目标，交给一支团队；负责人拆成几个带验收标准的子任务，数字员工各自动手，另一名来挑错；负责人只问你一个问题；交付卡片先写结论；收件箱汇总各个项目等你处理的事；管家记得你答应过什么；你让它找人修链接，它写好草稿交给项目主控，主控派给 Claude Code，合并后告诉你">
  </picture>
</p>

## 问题出在组织，不在模型

单个编码 Agent 已经很能干。同时开上四个，你就成了它们的经理：把一个的成果拿给另一个审，决定审出的问题由谁来改，重启卡住的，还得提防两个 Agent 同时改同一个文件。

Agent 没有人的 Ego：不争功、不护短，发现方案行不通就推翻重来。但它们有另一类毛病：顺着你说，给自己的活打分偏松，没做完就说「已完成」，换个会话就忘了你提过的要求。

所以 Janus 给它们配的，是一套不靠自觉的组织：

- **有人接话。** 事情一多，你只和项目主控说：它派活、验收、发回返工，这个经理不用你当。
- **有人负责。** 一位负责人拆解、分派、盯进度，最后由它交付。同时动手的人，各管各的文件。
- **做的人不给自己打分。** 成果先交给别人挑错，没解决的问题原样列给你，谁也删不掉。
- **做过的事留得下。** 定下的决定、踩过的坑记在项目里，下次换谁来做都查得到。
- **你的习惯有人记。** 你的偏好由管家记着，换哪个 Agent 来做都带上。

Janus 自己也是 Agent 造出来的：从 2026 年 10 月底的第一行代码到 12 月 28 日，3000 多次提交、280 个稳定版，代码由编码 Agent 编写、审查和合并，人只定目标、做决定（[怎样保证质量](#janus-自己怎样保证质量)）。

## 上手

需要 Apple 芯片的 Mac（macOS 15 以上），或者 Windows 11 的电脑。

1. **装上。** 在 [GitHub Releases](https://github.com/duoyuli/Janus/releases/latest) 下载安装包。
   - **Mac**：下载 `Janus-Installer-macOS-<版本>.dmg`，把 Janus 拖进「应用程序」。安装包没有用 Apple 证书签名，第一次打开被 macOS 拦下时，到「系统设置 › 隐私与安全性」点「仍要打开」。打开后它会引导你授权完整磁盘访问等系统权限，可以先跳过。
   - **Windows**：下载 `Janus-Installer-Windows-<版本>.exe` 并打开，不需要管理员权限。安装包没有签名：浏览器拦下时选择保留；出现「Windows 已保护你的电脑」时点「更多信息」，再点「仍要运行」。Arm 电脑上通过系统自带的 x64 转译运行。[和 Mac 版有哪些不同](#windows-版和-mac-版有什么不同)。
2. **接上你的 Agent。** 第一次打开，Janus 给你一句话，发给终端里的 Claude Code 或 Codex，它给出方案，你确认后替你配好。想自己来，就在「设置 › Agent」里添加，可以复制这台电脑上已有的模型设置和登录。
3. **选一个文件夹，说一句要做的事。** 这个文件夹就是一个项目：选已有的，克隆一个 Git 仓库，或者新建一个空的。

想先看看再说，点「观看演示」：两分钟，用演示数据走一遍，不连模型，也不花 token。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/windows-zh-dark.png">
    <img src="docs/assets/screenshots/windows-zh-light.png" width="880" alt="Windows 11 上的 Janus，一个进行中的团队任务：上面的时间线每人一行，下面左边是和负责人的对话，右边是正在挑错的那个人的会话">
  </picture>
</p>
<p align="center"><sub>Windows 11 上的 Janus。本页其他截图和动图来自 Mac 版，两边用法一样。</sub></p>

## 一件事，从头到尾

你有一个记账的项目 ledger，客户在等一个功能：发票要能导出成 CSV，还得补上测试和接口文档。

### 说一句，再点名交给谁

不用先想该建什么。写下要做的事，在标题里选人：一个人就是对话，几个人就是团队任务，同一个输入框。好几件事一起来，就交给[项目主控](#项目主控)去分。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/start-zh-dark.png">
    <img src="docs/assets/screenshots/start-zh-light.png" width="880" alt="Janus 的开始页：标题写着在 ledger 里、交给产品研发，下面是输入框，写明在哪个文件夹、哪个分支上做，直接改这个文件夹，交付时提交到 main，再下面是队伍里的三个人和各自负责什么">
  </picture>
</p>
<p align="center"><sub>在哪个项目、交给谁，都写在标题里，点开就能换。</sub></p>

**交给一个人 · 你带着它做**<br>
它在这个文件夹里动手，原生的能力一样不少；你手上有没提交的内容，或者别的活正在这里改时，它在副本里改，没提交的内容也带上，你说合并才合回来。计划、思考、每一次工具调用一目了然，截图直接贴进来，模型和权限随时换。

**交给几个人 · 你只给目标**<br>
选一支存好的团队，或者当场拉一支。你手上有没提交的内容，或者别的活正在这里改时，团队在副本上改，不碰你的文件。你去忙别的，只在需要你拍板时出场。

**聊到一半，人不够了 · 当场拉人**<br>
聊着聊着活变大了，点「拉人」就成了团队任务。原来那位接着当负责人，前面聊的一句不用重讲。任务进行中，也能加人、减人。

**还没想好 · 先随便聊**<br>
开一个不属于任何项目的临时对话。聊出名堂了，再放进项目接着做。

导出这件事，你交给了团队。

### 他们分头干，你看得见

负责人把目标拆成三件：生成 CSV、导出的接口、文档，每件都写明怎样才算做完，再分给合适的人。时间线上每人一行，谁在做、谁在等、哪里返工了，扫一眼就知道。点开一个人看它干活，随时插话，必要时直接接管。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/session-zh-dark.png">
    <img src="docs/assets/screenshots/session-zh-light.png" width="880" alt="Janus 里一个进行中的团队任务：上面的时间线每人一行，按颜色画出各自做过的事；下面左边是和负责人的对话，右边是正在挑错的那个人的会话">
  </picture>
</p>
<p align="center"><sub>颜色属于人，每一段是他做的一件事。</sub></p>

**只有你的决定才找你**<br>
技术上的取舍，负责人自己拿主意。这次它只问了一句：「导出每次最多 10,000 行。保留这个上限，还是给更大的范围加分页？」你点一个选项，它接着做。提问、要你批准的命令和做好的交付，不管来自哪个项目，都在同一个收件箱里。

**谁的额度用完了 · 换个人接着做**<br>
只停下用那个 Agent 的人；停下的是负责人时，整个任务先等着。Janus 问你换成谁，同一种 Agent 的另一个账号排在最前面。Claude Code 和 Codex 用订阅登录时，设置里能看到每个额度窗口用了多少、什么时候重置。

**要到界面上点一点 · 让 Codex 动手**<br>
Codex 能看、能操作这台电脑上的应用：读窗口、点按钮、输入文字，不用你截图转述。在 Mac 上第一次用时，macOS 会请你授权。

### 交付之前，先过挑错这一关

三件都做完，还不算完。Janus 从队伍里请一个人来挑错：优先选没做过这件事的，最好还是另一种 Agent。它看得到你的原话和成果，看不到做的人怎么夸自己；指出的每个问题，都得写明依据。

这次真挑出一个：导出 10 月的发票，少了 31 日的。问题发回给写接口的人，改完再挑第二轮，换一个全新的会话，主要看上次的问题真改好了没有。第二轮还有要改的，就再改一次直接交付，标明「已经改过，还没有人再确认」。不打算改的，负责人得写明理由，但删不掉。

### 交到你手上的，是一句结论

「发票可以导出成 CSV 了，测试和接口文档都已补上。」交付卡片先写结论，再列改了什么。没有遗留问题的，已经在你的分支上。想再改、想推送，在对话里说一声。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/delivery-zh-dark.png">
    <img src="docs/assets/screenshots/delivery-zh-light.png" width="880" alt="Janus 里一个已交付的任务：上面的时间线每人一行；交付卡片写着结论、改了几个文件、一个等你拍板的问题，末尾写着已提交到 main；右边是每件事的验收标准">
  </picture>
</p>
<p align="center"><sub>先看结论，再看改动；有没解决的问题，也写在这张卡片上。</sub></p>

**没解决的 · 单独列成一页，等你发话**<br>
还有问题没解决、改过却没人再确认，或者有事没做成时，结果先不进你的分支。Janus 把它们列成一页，写明依据和不改的理由，你逐条回「要改」或「可以不改」，一次发回去。觉得可以了，在对话里说一句「合并吧」，负责人才把它合进你的分支，并告诉你怎么撤回。做的人自己写明查不到、没核实的，也列在这一页上，叫「已知缺口」，不拦着合并。

**几句话说不完的 · 做成网页给你**<br>
报告、图表、幻灯片、能点的原型，Agent 发布成一页 Artifact，在浏览器里打开；图表和流程图不联网也能显示，浅色、深色和手机上都好读。哪里不对就点哪里写评论，要你填的做成表单，可以写一条发一条，也可以攒着一起发。它在每条评论下面回答，改出下一版，开着的页面自己换过去。以前的版本随时能切回去看，也可以复制链接，在手机或别的电脑上打开（只在 Mac 版）。

### 下一次，不用从头讲

**项目记得住 · 换谁来做都一样**<br>
「一次最多导出一万行」这样的决定，和这次踩的坑，Agent 记进项目记忆，下次交给一个人还是一支团队，都查得到，你也随时能改。每个人开工前都该知道的背景，写进共享资料。

**值班 · 到点自己来看一眼**<br>
值班就是按时间表醒来的[主控](#项目主控)：每小时看看新的 issue，或者每天早上看看 CI，你只要写下看什么、什么时候看。没事就安静地走；发现「一张发票有两行税时，导出会重复」，就派人去修，做完自己核对。一个 Agent 做的小改动，核对过就合进你的本地分支，并告诉你怎么撤回；拿不准的来问你。只想听汇报，在提示里写一句就行。电脑睡着时错过的，醒来补一次。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/project-zh-dark.png">
    <img src="docs/assets/screenshots/project-zh-light.png" width="880" alt="Janus 里 ledger 项目的页面：上面的输入框默认交给 Codex，旁边是「项目主控」按钮；左边是等你处理的和做过的事，其中一件修复导出重复行的任务来自值班；右边是值班、项目记忆和共享资料">
  </picture>
</p>
<p align="center"><sub>一个项目：做过的事在左边，值班、记忆和共享资料在右边。</sub></p>

### 换个行业，换一组人

**数字员工**是有名字、有职责、有做事方法的 Agent：同一个 Claude Code，可以是产品经理，也可以是测试工程师。Janus 自带一支五人的产品研发队伍，还有三位一直在的：陪你想事情的「老友」、「招聘顾问」和[「项目主控」](#项目主控)。做别的行业，就和招聘顾问聊聊，它替你设计一组；人多了，它也能建议合并谁、归档谁，你点头才动。

顺手的队伍存成**团队预设**，哪个项目都能用。不想建数字员工，Agent 也能直接入队，写一句这次负责什么。Skill 和 MCP 服务器放进资源库，所有人共用。

## 项目主控

**事情再多，你只和一个人说。**

除了导出，ledger 这周还有三件事：发票列表翻到第 2 页，会重复第 1 页的几行；搜客户时，名字打错一两个字也要能找到；一月起给海外客户开票，要支持多种货币。你不用一件件分，打开项目名旁的「+」，第一个就是项目主控，全告诉它。

它先看代码，再把翻页交给 Claude Code，搜索交给 Codex；多币种要一起改数据、接口和税额，整件派给团队。三件同时开工，你接着和它说别的。第一件做完，它自己把同一天的 500 张发票从头翻到尾，每张正好出现一次，才合并，再告诉你。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/project-hub-zh-dark.png">
    <img src="docs/assets/screenshots/project-hub-zh-light.png" width="880" alt="Janus 里和项目主控的对话：你一次说了三件事，它派成三张卡片，Claude Code 修翻页的那件已合并，Codex 做的搜客户和团队做的多币种还在干活；下面是主控核对后的结论。右边打开着 Claude Code 那件，写着它收到的要求、做完的回复和改了的两个文件">
  </picture>
</p>
<p align="center"><sub>三件事，两件在做，一件已合并；右边是 Claude Code 那件的过程和改动。</sub></p>

- **它替你验收。** 做的人说「做完了」不算。它自己看改动、跑检查，不对就写明哪里不对，发回去返工；没问题的合进你的分支，再到这个对话里告诉你结论。派给团队的，照样先过挑错这一关。
- **它定不了的才问你。** 该你拿主意的，它附上建议来问，比如「汇率按开票那天算，还是按收款那天算？建议按开票那天。」团队有问题、做事的 Agent 要批准一条命令，也先问它，它没决定的才来找你，就在这个对话里点。
- **你随时能插手。** 点开哪一件都能在旁边看着，不想做了就停下。直接在里面说句话，那件事就由你接手，它不再管，除非你让它接回去。
- **不在电脑前也接得上。** 项目里的事，跟管家说一声，它就转给主控。主控定不了、要你回答或批准的，会发到管家连着的微信、飞书或 Telegram 里，你回一句就行。

## 管家

**先懂你，再替你办事。**

管家是你的私人 Agent。编码 Agent 换一个，就得从头讲一遍你的习惯；管家一直在，替你记着。你在 Codex 里说过一句「以后提交信息用英文」，下次 Claude Code 开工时就已经知道了。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/steward-wiki-zh-dark.png">
    <img src="docs/assets/screenshots/steward-wiki-zh-light.png" width="880" alt="Janus 里管家的 Wiki，打开的是「我」这一页：「做事的方式」写着先给结论再讲理由、修缺陷先写能复现的测试再改代码、拿不准的先问；「偏好」写着标准库能做的不加新的依赖、界面上的字要短、提交信息用英文。每条后面是出处的编号，最后一条的出处点开着：在 Codex 的一次会话里说的「以后提交信息用英文」">
  </picture>
</p>
<p align="center"><sub>Wiki 里的「我」这一页，点开编号，就是你当时说的原话。</sub></p>

**它怎么懂你**

- **从你和 Agent 的会话里，学你怎么做事。** 你提过的要求、纠正过的做法，它提炼成一条条原则。
- **从你的日常里，知道你在忙什么。** 邮件、日历、提醒事项、备忘录、GitHub、Notion，你选哪些它读哪些：手上有什么事，常和谁打交道，答应过什么。
- **沉淀成你自己的资产。** 全写成一页页 Markdown，每条注明出处，你能改、能撤销，也能用 Obsidian 打开，或同步到你自己的 Git 仓库。换 Agent、换模型，这些都还在。
- **以后每个 Agent 开工都带上。** 对话、团队、值班都一样，同样的要求不用再说一遍。带去的只有你的偏好和做事方式，邮件和日程不会给它们。
- **盯着你答应过的事。** 到期提醒你，看到做完了就自己关掉并写明依据。每天早上一份简报。

**它怎么替你办事**

发票导出这件事，也可以从一句闲聊开始。你说「客户在等导出，我答应了周五前给」，它记成跟进；你点「派出」，ledger 项目的主控就接过去做，结论回到你和管家的对话里。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshots/steward-zh-dark.png">
    <img src="docs/assets/screenshots/steward-zh-light.png" width="880" alt="Janus 的管家：中间是和它的对话，每次回复下面列着这次记下或关掉的跟进和 Wiki 的修改，都能撤销，末尾是一份等你确认的草稿，交给 handbook 项目的主控；右边一栏是今天、跟进、简报、Wiki、信息源和记录">
  </picture>
</p>

- **人不在电脑前，也能指挥。** 在微信、飞书或 Telegram 里说一句，它写好草稿，你回「派1」就开工；提问和结果也发到手机上。文件也能发给它看、让它随活一起交出去，电脑上的文件也能叫它发给你。飞书和 Telegram 里，派活、批准、选答案，点按钮就行。
- **照看所有项目。** 问一句「现在怎样」，它告诉你各处的进展，也能替你转话、停止或重试。点了名的活直接交给那个 Agent 或团队，没点名的交给[项目主控](#项目主控)去分。
- **交代一次，以后照写。** 「每周五帮我写周报草稿」「有人在 issue 里提到登录，就起草一份回复」，你同意后一直有效，只写不发。写好的和每日简报列在一起。
- **也能自己动手。** 照 Skill 做事、运行终端命令，每一步都有记录。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/channels/wechat-zh-dark.png">
    <img src="docs/assets/channels/wechat-zh-light.png" width="264" alt="微信里和管家 Janus 的对话：你让它修手机上点登录没反应的问题，它写好草稿，你回「派1」后交给 storefront 项目的主控；不到一小时收到主控的回复：修好了，已经合并；你再问其他项目怎样，它说了 ledger 和 handbook 的进展">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/channels/feishu-zh-dark.png">
    <img src="docs/assets/channels/feishu-zh-light.png" width="264" alt="飞书里管家 Janus 发来的两张卡片：团队问导出上限要不要保留，你已经选了「保留上限」，按钮换成了你的回答；Codex 要运行 pip install httpx，等你点「允许一次」或「拒绝」">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/channels/telegram-zh-dark.png">
    <img src="docs/assets/channels/telegram-zh-light.png" width="264" alt="Telegram 里和管家 Janus 的对话：你要桌面上的报价单，它把 PDF 发了过来；你发去一份 Word 的客户意见，让它照着改报价页，它看完写好草稿，下面是「派出草稿 2」和「不派草稿 2」两个按钮">
  </picture>
</p>
<p align="center"><sub>三个应用里都能派活、拍板、互相发文件；飞书和 Telegram 里还有按钮可以点（示意图）。</sub></p>

用之前，先给它配一个你自己的模型接口。它读什么由你选：文件夹、你和各个 Agent 的会话、系统通知、日历、提醒事项、备忘录、GitHub、Gmail、Notion，或者你自己的 MCP 服务器（系统通知、日历、提醒事项和备忘录只在 Mac 版有）。对应用和账号它只读，不读通讯录、短信和照片。Janus 里的任务和对话不用另选，你问起时，还有它每天写简报时，都读得到。你同意之后它才开始，随时可以撤回，或删掉它的全部数据。[这些内容会发到哪里](#安全吗数据会发到哪里)。

## 常见问题

### 和直接用 Claude Code 或 Codex 有什么区别？

交给一个人时没有区别，Janus 只换掉终端，小事这样做就够了。区别在一个人不够的时候：让同一个 Agent 检查自己的产出，多半只是再确认一遍；换一个人，最好再换一个模型，更可能看出它没看到的。

你原来的用法不受影响。每个 Agent 在 `~/.janus` 下有自己的配置目录，Janus 从不写 `~/.codex`、`~/.claude` 这些你自己的配置。`~` 指你的用户目录，在 Windows 上是 `C:\Users\<用户名>`。

### 支持哪些 Agent？会停下来问我吗？

| Agent | 能做什么 | 登录方式 | 默认的权限模式 |
| --- | --- | --- | --- |
| Codex | 单独做、带队、协作 | 复制本机配置、ChatGPT 登录或自定义 API | Full access |
| Claude Code | 单独做、带队、协作 | 复制本机配置、登录 Claude 账号、Claude 订阅令牌或自定义 API | Bypass permissions |
| OpenCode | 单独做、协作 | 复制本机配置（不含 `opencode auth login` 的登录）或自定义 API | build（允许全部工具） |
| Grok | 单独做、协作（Windows 上还不能用） | 复制本机配置（含 `grok login` 的登录）、登录 Grok 账号或 xAI API Key | Always-approve |
| Antigravity | 单独做、协作 | 共用这台电脑上 Antigravity 登录的 Google 账号（可以在应用里登录或换账号），或 Gemini API Key | Skip permissions |
| Pi | 单独做、协作 | 复制本机配置或自定义 API | 没有权限模式，直接执行 |

权限沿用各 Agent 自己的模式，Janus 不另加开关。**按默认值，它们改文件、运行命令、访问网络时基本不会停下来问你。** 想让它先问，给 Codex、Claude Code、Antigravity 或 Grok 换一个更严格的模式。

Agent 的程序不用另装：第一次用到时，Janus 下载并核对校验，装在 `~/.janus` 里。

### Windows 版和 Mac 版有什么不同？

用法一样，界面用 Windows 自己的控件；关掉窗口后，它留在任务栏右边的通知区域，任务接着做。只支持 Windows 11，Windows 版还缺这几样：

- 不能用 Grok。
- 管家读不了系统通知、日历、提醒事项和备忘录，这些来自苹果的应用。
- Artifact 只能在这台电脑上看，别的设备打不开。
- 不支持放在 WSL 里的项目。

### 会改我的代码吗？

会，但改在明处。

- **交给一个人**：文件夹里没有没提交的内容、也没有别的活在改时，直接改这个文件夹，和你在终端里用它一样，你说提交才提交。其他时候在副本（worktree）里改，你没提交的内容会单独做成一个提交带进去，你的文件夹不变；输入框上方写着还有几个文件没进你的分支，你说合并它才合。文件夹不是 Git 仓库时没有副本，直接改。
- **交给团队，文件夹是 Git 仓库**：文件夹里没有没提交的内容、也没有别的活在改时，直接改，交付时把文件夹里没提交的改动一起提交，你顺手改的也在内。其他时候在副本里改，交付时自动合进开始时的分支。开始前会写明用哪一种和为什么。结果进分支时你可能还没看过；不满意就让它接着改，或者自己 `git revert`，也可以事先选好放到新分支。有遗留问题的，包括改过还没人再确认的，等你说了才提交或合并。你的分支不会停在合了一半的状态，没提交的改动不会丢，Janus 从不自己推送。
- **交给项目主控，文件夹是 Git 仓库**：派出去的都在副本里改，默认不带你没提交的内容。一个 Agent 做的，主控核对后直接合进你的本地分支，不再问你，值班派出去的也一样；团队做的，和上一条在副本里改时一样交付。不是 Git 仓库时直接改，一次只派一件。
- **交给团队，文件夹不是 Git 仓库**：没有副本，直接改，看不到改动对比，也没法用 Git 退回去。想要隔离，先 `git init` 并提交一次。

### 安全吗？数据会发到哪里？

Janus 是单机、单用户的工具，服务只回答这台电脑上的应用，网页和别的设备都进不来；例外只有 Mac 版的 Artifact 页面，别的设备有链接就能看（见下面）。用在真实项目之前，请先了解这些边界：

- **没有操作系统级沙箱。** Agent 能读写你用户目录里的一切，`gh`、SSH 照常能用；它运行 `aws`、`kubectl` 这类命令时，用的就是你自己的登录。「设置 › 权限」里有一份不带给 Agent 的路径，默认只有各家 Agent 自己的配置和 Skill 目录，云服务凭据、浏览器数据这些不在里面，想挡就自己加。清单里的路径，Agent 用完整路径仍能读到。
- **项目主控和值班会替你做决定。** 它们派出去的 Agent 要批准命令时，先由它们决定，没决定的才问你；核对过的改动也由它们合进本地分支。它们读到的网页、issue 里可能有误导的话，Janus 不拦。想每条命令都自己批的，自己开对话去做，不经过它们。
- **Codex 能操作你的应用。** 它看得到窗口、能点击和输入，在 Mac 上要你先在系统里授权；屏幕上的内容会发给模型。用默认的 Full access 时，操作前不会逐个问你。
- **Artifact 的页面会运行脚本。** 它在浏览器的沙箱里，读不到 Janus 的凭据，但能访问网络。
- **拿到链接就能看 Artifact（只在 Mac 版）。** 局域网和 Tailscale 里的设备打开链接就能看，不用登录，但不能评论。局域网里的流量没有加密，同一个网络里的人可能看得到页面。它一直开着，应用里不能关掉。不想让别的设备连进来，可以打开 macOS 的防火墙，在「系统设置 › 网络 › 防火墙 › 选项」里把 janus-server（在 Janus.app 的 Contents/MacOS 里）设为阻止传入连接。
- **管家会把数据发出去。** 它读到的内容发给你配置的模型接口，在本机不加密存放，Agent 会话里的密钥也照原样存着；你问起某个项目、任务或对话时，还有它每天写简报时，从里面读到的内容也会发过去，包括 Agent 的回答和工具记录，里面的密钥不遮，不用先加「Agent 会话」信息源；你的偏好和它派出去的目标，会发给做事的 Agent 的模型；连上微信、飞书（Lark）或 Telegram 后，你们说的话和互相发的文件都经过它们的服务器，Telegram 里和机器人的对话不是端到端加密的，公司的飞书账号，管理员也可能看得到。
- **管家的命令直接执行。** 它以你的账号运行终端命令、调用 MCP 工具，不先问你，也不能撤销。

完整的清单见[安全边界](docs/operations/20261031-security.md)和[管家的安全边界](docs/operations/20261206-security_steward.md)。

### 要花多少钱？有没有用量上限？

Janus 不收费，模型的费用走你自己的 Agent 账号或 API。交给团队比交给一个人用得多，挑错也算在内。不设时间和 token 预算，每件事用了多少 token、估算多少钱都看得到。默认最多 8 个任务同时进行、12 个 Agent 进程同时打开，其余的排队。

### 出错了怎么办？

报错写明发生了什么、下一步做什么。不是你造成的，点「反馈这个问题」，浏览器里打开填好的 GitHub issue，附着版本和相关日志，密钥和用户目录已经去掉。issue 是公开的，你看过再提交。

### 整体是怎么实现的？

<p align="center">
  <img src="docs/assets/architecture/architecture-zh.png" width="880" alt="Janus 技术架构图：上半是控制泳道，macOS 和 Windows 两个应用以及 janus 命令经 REST 请求和 SSE 事件流连到 Rust 编排器，编排器经 ACP 引擎在独立子进程里启动六种编码 Agent，Agent 通过 Janus 的 MCP 工具交回结构化回执；下半是三条轨道：项目（一个人的对话、团队任务、worktree 交付、值班、项目记忆）、管家（信息源、个人 Wiki、简报与跟进）和事实账本（事件先写 SQLite，再推出视图和收件箱）">
</p>

- **一个编排器，接各家 Agent。** Rust 写的编排器通过 ACP（Agent Client Protocol）在独立的子进程里启动各个 Agent；Mac 和 Windows 各有一个原生应用，只负责展示。
- **交回的东西用工具，不靠解析回复。** 派活、交结果、报告问题都走 MCP 工具，Janus 拿到的是结构化的记录，再据此校验和发回。
- **每一步都先记成事件。** 数据都在 `~/.janus`，任务可以回放到任意一步，服务重启后接着做。

### Janus 自己怎样保证质量？

编码 Agent 按 [AGENTS.md](AGENTS.md) 写代码，合并前逐条核对。里面的规则来自真实出过的问题，比如任务删掉过仓库里的文件。截至 2026 年 12 月 28 日，[LESSONS.md](LESSONS.md) 记着 70 多条这样的教训，大的取舍写在[决策记录](docs/decisions/index.md)里。大的改动和发布之前运行 `just e2e`，在真实构建的应用上走一遍用户会做的事，核对页面上的内容。

### 为什么叫 Janus？

Janus 是罗马神话中的门神，一张面孔望向未来的创造，一张回望做完的工作。它也是 Joint Adversarial Network for Unified Software 的缩写：一个 Agent 做出的成果，要经过另一方的检验，才交到你手上。

### 怎样从源码构建？

下面是在 Mac 上；Windows 应用怎样构建和打包，见 [Windows 上的检查和打包](docs/operations/20261227-windows.md)。

需要 Rust 工具链（edition 2024）、Swift 6（Xcode 或命令行工具）、[just](https://github.com/casey/just)，以及 Node.js 22.19 或更高和随它安装的 npm。

```sh
just install   # 编译服务并安装到 ~/.janus/bin/janus
just start     # 以服务方式启动，登录后自动运行；也可以用 just run 在前台运行
just mac       # 从源码运行应用，连接这个服务
```

`just` 不带参数会列出全部命令，打包和部署见[部署方案](docs/operations/20261031-deployment.md)。

## 文档与许可证

工程文档从 [docs/index.md](docs/index.md) 开始，名字的含义见[词汇表](docs/domains/20261213-glossary.md)，每个版本的变化见[更新记录](CHANGELOG.md)。本页的截图和动图是真实应用里的演示数据。

Janus 以 [MIT 许可证](LICENSE)发布。
