# 招募种子用户：Janus，让你的编码 Agent 各司其职

<img src="../docs/assets/icon.png" width="96" alt="Janus 应用图标">

**对话、团队、管家：让你的编码 Agent 各司其职。**

官网：<https://janus.liduoyu.site> · 下载：<https://github.com/duoyuli/Janus/releases/latest>

你可能是这两种人之一，或者两种都是。

**已经离不开编码 Agent 的人。** 一个终端在写功能，一个在写测试，第三个你让它审查前两个的结果。审查出了问题，你得决定交给谁改，再把上下文复制过去。某个 Agent 卡在一条命令的审批上，你没看见，它就停了半小时。

**事情多到记不住的人。** 在 Agent 会话里随口说过的想法、答应别人的事、有截止时间的事，散在好几个窗口里，过两天就忘了。

**Janus** 是一个原生 macOS 应用，直接驱动你已经在用的 Codex、Claude Code 和 Pi。按你想放手的程度，它给出三种和 Agent 共事的方式：

| 方式 | 一句话 | 它做什么 |
| --- | --- | --- |
| **对话** | 你亲自带一个 Agent | 指定目录，挑一个 Agent，马上开工。原生能力和权限一样不少，Janus 只换掉终端 |
| **团队** | 你只给目标，一支 Agent 团队交付结果 | 负责人 Agent 拆解目标、分派子任务、安排独立验证，每条验收标准都要拿出证据 |
| **管家** | 你随口提过的事，它记下、派出去 | 读懂你在做什么，写成一份你随时能改的 Wiki，把该做的事派给合适的团队；微信里随时找它 |

三种可以只用一种，也可以一起用。一切都在你的 Mac 上运行，不用注册账号。

现在招募第一批种子用户。我们提供总量 100 亿 token 的 DeepSeek 4.1 Flash 模型额度，没有自己的模型接口也能直接用起来；配置也不用自己动手，**装好之后，对你电脑上的 Claude Code 或 Codex 说一句话就配好了**，见[上手](#上手一句话配好)。

---

## 一、对话：你亲自带一个 Agent

不是每件事都需要一支团队。你习惯了在终端里和 Claude Code 一对一干活，在 Janus 里照样可以。

点侧栏「对话」旁的 ＋（或按 ⌥⌘N），页面上只有一个输入框：

- **和谁聊**：点标题上的名字，选 Codex、Claude Code、Pi，或者一名带着自己指令的数字员工。
- **开始前定好**：模型、推理强度、权限模式在输入框里直接选，只对这个对话有效。
- **在哪里做**：选一个项目文件夹，它就在里面读代码、改文件、跑命令；不选，就在一个新建的目录里，删除对话时一起清掉。

用起来和终端一样顺手，还多了几样终端里没有的：计划、思考、每一次工具调用和上下文用量都摊开给你看；截图直接贴进来；好几个对话在侧栏里一个一行；要你批准的命令汇总到收件箱，不会因为没看见而一直卡着。

**你得到的**：保留一对一的习惯，同时把几个 Agent 放进同一个窗口管理。

---

## 二、团队：你只给目标，一支 Agent 团队交付结果

事情大到需要分工时，交给团队。团队由数字员工组成，每名绑定 Codex、Claude Code 或 Pi，三种可以混编；默认已经备好一支五人团队。团队进驻一个目录，你在团队首页写下目标，比如「给发票加上 CSV 导出，补上测试和接口文档」。

负责人 Agent 判断是自己做完，还是拆成子任务，写明由谁做、依赖什么、验收标准是什么。协作者交回结果时要逐条拿出证据，并说明证据从哪来：跑了测试、执行了命令、读了代码，还是只靠推断。负责人还可以让另一名数字员工拿着 diff 做独立验证。

![团队的一次交付：一名数字员工做了三个子任务，另一名做独立验证，8 条验收标准全部通过，还有两件事留给你看](../docs/assets/screenshots/delivery-zh-light.png)

交付卡片最上面是负责人的结论，接着一行数字分清哪些标准实际运行验证过、哪些只是说法，最后列出需要你过目的事：要么是负责人留给你的问题，要么是 Janus 自己查出来的，例如改了文件却没经过独立验证的子任务。你看完点「验收」，或者让它再改。

技术取舍由负责人自己定。审批、只有你能回答的问题、等验收的交付，所有团队的都汇进同一个收件箱。

![收件箱：等验收的交付、一条等批准的命令、一个只有你能回答的问题](../docs/assets/screenshots/inbox-zh-light.png)

还有这些：

- **看它干活，插话或接管。** 每名协作者的工作记录各占一个标签，点开就能看、随时插话，必要时直接接管。
- **值班。** 负责人按你定的时间表醒来，巡视一遍项目，要改的派成任务，必须你决定的才来问你。
- **独立 worktree。** 在 Git 仓库上，每个任务在自己的 worktree 里改，交付时合回你的分支，不会丢掉你没提交的改动。
- **手机上照样拍板。** 手机扫码配对，经局域网或 Tailscale 在收件箱里回答提问、批准命令、一句话新建任务。

<img src="../docs/assets/screenshots/web-zh-light.png" width="560" alt="手机上的 Janus Web 版：收件箱和任务页，提问和审批都能当场处理">

**你得到的**：不用再同时盯着几个终端，验收的是一张写明证据的清单，不用把每段 diff 从头读一遍。

---

## 三、管家：你随口提过的事，它记下、派出去

管家不属于任何团队，只为你一个人工作。它用你配置的模型接口，只读你指定的本机信息：

- **文件夹**：你选给它的目录；
- **你在各个 Agent 会话里说的话**：既有你平时在终端里用 Claude Code、Codex、Pi 的记录，也有你在 Janus 里的对话和团队任务，只取你自己说的话，不取 Agent 的回复；
- **系统通知**：你勾选的那几个应用的通知。

它能做这些事：

- **Wiki：一份关于你的知识库。** 你的偏好、项目、常打交道的人、关心的主题，写成一页页 Markdown，每条注明出处。这个文件夹既是 Git 仓库，也是 Obsidian 库，在 Janus 或 Obsidian 里改都行，每次修改都能撤销。你写的它不改，冲突时只提建议。
- **跟进：答应过的事不会忘。** 「周五前把报表发给王总」这种话，它记成跟进，认出是哪个团队的事；之后的信息表明做完了或改了时间，它自己关掉或改好，写明依据，你随时能撤销。
- **简报：每天一份。** 默认 08:30，列出 Wiki 的变化、等你决定的建议和可以派出去的跟进。每份都留档，可以按日期翻看。
- **把事交给团队。** 每个团队你选一档：不能派（默认）、先问我、直接派。你交代的事，它写成目标交给合适的团队，目标里分开写着你的原话和它补充的背景。
- **该说的才说。** 对你选定的应用，它判断哪些通知值得告诉你；安静时段来的事先替你留着。

![管家：说过的事记成跟进，每条旁有「派给团队」；每次回复列出记下的跟进和 Wiki 的修改，都能撤销](../docs/assets/screenshots/steward-zh-light.png)

### 在微信里管你的团队

用手机微信扫码，连上你自己的微信 ClawBot。微信里发的话和 Mac 上是同一段对话，简报也可以同时发到微信。不用打开电脑，就能派活、问进度、追加要求、回答团队的提问、收交付、叫停任务。一段微信里的对话大概是这样（示意）：

> **你**：把登录页的报错修一下，用户反馈手机上点登录没反应
>
> **管家**：已交给 storefront 团队，排在第 1 位。
>
> **管家**：storefront 团队 · 提问 #1 · 修复手机端登录无响应<br>
> 问题出在第三方登录的回调地址。A. 只修回调地址；B. 顺便把旧的登录方式下线。建议 A。直接回复就行。
>
> **你**：A
>
> **管家**：已转给负责人。
>
> **管家**：storefront 团队 · 已交付 · 修复手机端登录无响应<br>
> 回调地址已修正，补了两条测试，改了 3 个文件。详情在 Mac 上的任务页。

它只认你扫码的这个微信号。批准命令和验收交付仍在 Mac 或手机网页上做。

### 只读你的文件，做过的都能撤销

- 开始收集之前，它先说明信息会发给你配置的模型接口、存在本机不加密，你同意之后才开始；随时可以撤回，或者删掉它的全部数据。
- 它读你的文件夹，但从不改动；凡是读过通知或文件夹里的内容，派活只起草，等你点「派出」或在微信里回复「派1」。
- 它不能发消息、删文件或付款。这些限制写在代码里，提示词改不了。

**你得到的**：随口提过的事有人记着、能派出去，人不在电脑前，用微信也能把团队管起来。

---

## 上手：一句话配好

需要 Apple 芯片的 Mac，系统是 macOS 15 及以上。

### 1. 下载安装

从[官网](https://janus.liduoyu.site)或 [GitHub Releases](https://github.com/duoyuli/Janus/releases/latest) 下载 `Janus-<版本>.dmg`，把 Janus 拖进「应用程序」。安装包自带服务、Node.js 和各 Agent 的命令行工具，不用另装。

安装包没有用 Apple 证书签名，第一次打开时到「系统设置 › 隐私与安全性」点「仍要打开」。

### 2. 拿到 Key

私聊作者获取 Key，形如 `sk-magpie-key-…`。接口信息如下：

| 项 | 值 |
| --- | --- |
| 接口地址 | `https://magpie.liduoyu.site`（**不带** `/v1`） |
| 接口格式 | Anthropic Messages |
| 模型 | `auto/deepseek-v4.1-flash`（DeepSeek V4.1 Flash，上下文 1M，支持工具调用和图片输入） |

### 3. 对 Agent 说一句话

保持 Janus 开着。把 Key **复制到剪贴板**，然后打开终端里的 Claude Code 或 Codex，发这句话：

```text
帮我配置 Janus。先运行 `/Applications/Janus.app/Contents/MacOS/janus-server guide` 看说明，照说明做。Claude Code、Pi 和管家都用这个接口：Anthropic Messages 格式，地址 https://magpie.liduoyu.site（不带 /v1），模型 auto/deepseek-v4.1-flash，Key 已经复制在剪贴板里。
```

Janus 第一次打开时的新手引导页上也有这句话的前半句，点一下就能复制；团队页顶上的进度条和「设置 › 数字员工」里的「让 Agent 来配置」也是同一句。已经有自己的 Claude 订阅或 API、不用我们额度的，只发前半句：它会先看你本机是怎么登录的，再给出方案。

接下来它会这样做：

1. 用 Janus 自带的命令看现状，再看你本机装了哪些 Agent、怎么登录的（只看名字，不打印凭据）。
2. 列一张表给你：接入哪些 Agent、每名数字员工用哪个 Agent 和模型、谁当负责人、管家用哪个接口。**你确认之前，它不改任何设置。**
3. 你确认后，一步一条命令接入 Agent、绑定数字员工、配好管家的模型，每一步都做一次检查。
4. 告诉你配好了什么、还差什么。

Key 只经剪贴板传给命令，不会出现在命令行和输出里。Janus 把它存进本机 `~/.janus` 下的凭据文件，不改你的 `~/.claude` 和 `~/.codex`。

### 4. 剩下几件你自己点

为了让你心里有数，有几件事 Agent 不替你做：

- **开始对话**：点侧栏「对话」旁的 ＋（⌥⌘N），选一个 Agent 和一个项目文件夹，直接开口。
- **组建团队**：点侧栏「团队」旁的 ＋，选一个目录，挑好数字员工，在团队首页写下目标，点「交给负责人」。
- **启用管家**：点侧栏的「管家」，读完隐私说明点同意，再勾选它能读的文件夹、Agent 会话和应用通知。想在微信里找它，在「设置 › 管家」里扫码连上微信。

手头没有合适的项目时，可以用仓库里的示例：

```sh
git clone https://github.com/duoyuli/Janus.git /tmp/janus-src
cp -R /tmp/janus-src/examples/calc ~/calc && cd ~/calc && git init && git add -A && git commit -m init
```

### Codex 暂时用不上这份额度

Codex 的「自定义 API」目前只能填地址和 Key，没有填模型名的地方；它会用自带的 OpenAI 模型名发请求，这个接口不认识，所以会报错。修好之前，请用 Claude Code 当负责人，用 Claude Code 或 Pi 当协作者。Codex 用你自己的 ChatGPT 登录或 OpenAI Key 照常能用。

<details>
<summary><b>不用 Agent，自己动手配</b></summary>

先在终端确认 Key 可用，返回的列表中有 `auto/deepseek-v4.1-flash` 就说明有效：

```sh
curl https://magpie.liduoyu.site/v1/models -H "x-api-key: <你的 Key>"
```

| 用在哪 | 在哪里填 | 选什么 | 地址 | 模型 |
| --- | --- | --- | --- | --- |
| Claude Code | 设置 › 数字员工 › 添加 Agent | 自定义 API（环境变量） | `https://magpie.liduoyu.site` | `auto/deepseek-v4.1-flash` |
| Pi | 设置 › 数字员工 › 添加 Agent | 自定义 API，接口格式选 Anthropic Messages | `https://magpie.liduoyu.site` | 留空，自动读取 |
| 管家 | 设置 › 管家 | 接口类型选 Anthropic Messages | `https://magpie.liduoyu.site` | `auto/deepseek-v4.1-flash` |

**Claude Code**：左侧选「Claude」，「认证」选「自定义 API」，在「环境变量」框里粘贴下面这段，把 `<你的 Key>` 换成你的 Key，点「创建」。

```sh
export ANTHROPIC_BASE_URL=https://magpie.liduoyu.site
export ANTHROPIC_AUTH_TOKEN=<你的 Key>
export ANTHROPIC_DEFAULT_HAIKU_MODEL=auto/deepseek-v4.1-flash
export ANTHROPIC_DEFAULT_SONNET_MODEL=auto/deepseek-v4.1-flash
export ANTHROPIC_DEFAULT_OPUS_MODEL=auto/deepseek-v4.1-flash
export ANTHROPIC_DEFAULT_FABLE_MODEL=auto/deepseek-v4.1-flash
export ANTHROPIC_MODEL=auto/deepseek-v4.1-flash
export CLAUDE_CODE_SUBAGENT_MODEL=auto/deepseek-v4.1-flash
export CLAUDE_CODE_AUTO_COMPACT_WINDOW=786432
export CLAUDE_CODE_EFFORT_LEVEL=max
```

![Claude Code 的编辑器：认证选「自定义 API」，环境变量里填好地址、令牌和模型](assets/free-tokens-claude.png)

**Pi**：左侧选「Pi」，「认证」选「自定义 API」，接口格式选 `Anthropic Messages`，填 Base URL 和 API Key，默认模型留空，点「创建」。Pi 每次启动时从这个地址读取模型列表，留空就用 DeepSeek V4.1 Flash。

![Pi 的编辑器：接口格式选 Anthropic Messages，Base URL 不带 /v1，默认模型留空](assets/free-tokens-pi.png)

保存后 Janus 自动做一次配置检查：第一次可能要先安装运行组件，等一会儿；通过后卡片右侧显示「可用」。

![设置里的 Agent 列表：Claude Code 和 Pi 都是自定义 API，状态「可用」](assets/free-tokens-agents.png)

检查没通过时，卡片上写明哪一步失败，常见原因是 Key 抄错、多了空格，或地址多写了 `/v1`。改好后点「重新检查」。

然后在「设置 › 数字员工」里给每名数字员工选 Claude Code 或 Pi，负责人只能选 Claude Code（或 Codex）。

**管家**：在「设置 › 管家」的模型一节填好接口类型、地址、模型和 Key，点「试连」看模型能不能回话。

</details>

---

## 我们在找这样的你

两类人都欢迎，符合一类就行：

**程序员**
- 已经在用 Claude Code、Codex 或 Pi，每周用得不少；
- 同时推进不止一个项目，或者经常同时开好几个 Agent；
- 想让 Agent 分工协作，结果又要能核对。

**想有人替你记着事的人**
- 常常同时跟进好几件事，担心漏掉答应别人的事；
- 想让一个 Agent 慢慢了解你在做什么、在意什么；
- 想在微信里就把事情派出去、跟进到交付。

另外需要一台 Apple 芯片的 Mac，系统是 macOS 15 及以上；愿意在真实的工作里用它，并且告诉我们哪里好用、哪里别扭。

## 种子用户能得到什么

- **免费的模型额度。** 总量 100 亿 token 的 DeepSeek 4.1 Flash，能接在 Claude Code、Pi 和管家上：对话、团队（Claude Code 当负责人，Claude Code 或 Pi 当协作者）、管家都能直接跑起来，不用先去申请 API。
- **直接和开发者对话。** 你的问题和建议直接到写代码的人手上。我们发版很快，很多反馈当天就能进新版。
- **先用上还在测试的功能。** 在「设置 › 通用 › 更新」把更新渠道切到「测试版（RC）」，新功能会先给你。
- **影响产品往哪走。** 接下来先做什么，种子用户的使用情况是最重要的依据。

## 我们希望你做什么

1. 装上 Janus，按上面一句话配好，选一种方式走一遍：
   - 开一个对话，或者在真实项目上交出一个目标，走完从派活到验收；
   - 打开管家，选一两个文件夹和 Agent 会话，第二天早上看它的简报。
2. 用一两周，遇到卡住、看不懂、不顺手的地方，在「设置 › 反馈」（或「帮助 › 反馈问题…」）写几句，截个图、说一句就够。
3. 愿意的话，留出半小时和我们聊一次，说说你平时怎么用 Agent、怎么记事。

## 先说清楚的几件事

- Janus 是单机、单用户的工具，数据都在本机 `~/.janus`，不用注册账号。我们提供的 DeepSeek 额度之外，模型费用走你自己的订阅或 API。
- 你发给 Agent 和管家的内容会经过你配置的模型接口；用我们的额度时，经过 `magpie.liduoyu.site`。连上微信时，你在微信里说的话经过微信的服务器。
- 团队和对话里的 Agent 没有操作系统级沙箱。按默认权限，任务执行中不会停下来等审批；想让某名数字员工先问你，给它换一个更严格的权限模式。
- 安装包没有用 Apple 证书签名，第一次打开要到「系统设置 › 隐私与安全性」点「仍要打开」。

---

## 怎么加入

1. 下载安装：<https://janus.liduoyu.site>
2. 报名种子用户、领取 Key：联系作者即可。
3. 对 Claude Code 或 Codex 说[那一句话](#3-对-agent-说一句话)。

官网：<https://janus.liduoyu.site> · 项目地址：<https://github.com/duoyuli/Janus>

Janus 自己的代码也是由编码 Agent 编写、审查和合并的：一个多月，将近 1000 个提交。我们每天都在用它，也想知道它在你手上会遇到什么。
