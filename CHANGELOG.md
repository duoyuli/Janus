# 更新记录 / Changelog

Janus 的版本按日期命名，新版本写在最上面，每节列出这一版的变化：用户能看到的变化，以及缺陷修复、性能优化和稳定性改进（包括内部的），先中文后英文。这里只留最近 10 个版本，更早的合成最后一节，逐版的原文在 [docs/changelog/](docs/changelog/)。怎样写、怎样发布见 [CI 与发布](docs/operations/20261101-ci_release.md#release)。

Janus versions are named by date, newest first. Each section lists the changes of that version: what people can see, and bug fixes, performance and stability improvements (internal ones included), in Chinese and then in English. Only the latest 10 versions are here; the earlier ones are summed up in the last section, and their own notes are in [docs/changelog/](docs/changelog/). How to write a section and release it is in [CI and releases](docs/operations/20261101-ci_release.md#release).

## 2026.12.25.1

- 改进：Agent 的回复、管家的简报、交付报告和文档更好读了。你的话和 Agent 的回复用同一种字体和字号，行距更宽；标题紧跟它下面的内容，和上一段拉开；一行文字不再太长，表格、代码和图片仍然用满宽度。正在写的回复和写完后的排版一致，写完那一刻不会跳。
- 改进：界面里的字号和图标大小统一成几档。浅色外观下，次要的文字和更次要的文字现在分得清了。
- 新增：团队任务里，负责人和协作者能看到别人的子任务正在怎样做：最近说了什么、跑了什么命令、哪些失败了，再展开看某一条。方向偏了能早点发现，也能用上别人做到一半的发现，不用等他交结果。交付前挑错的人看不到这些，判断不受影响。

- Improved: replies, the Steward's briefs, delivery reports and documents are easier to read. Your words and the agent's share one typeface and size, with more space between lines; a heading stays close to what it heads and apart from what came before; lines of text no longer run too long, while tables, code and pictures still use the full width. A reply looks the same while it is being written and once it is done, so nothing jumps at the end.
- Improved: text and symbols across the app now come in a few set sizes, and in the light appearance the two shades of secondary text can be told apart.
- New: in a team task, the lead and the collaborators can see how someone else's subtask is being done: what was said lately, which commands ran and which failed, with any one of them opened in full. Work going the wrong way is noticed sooner, and something found midway can be used without waiting for the result. Whoever looks for problems before delivery does not see any of this, so their judgment stays their own.

## 2026.12.25

- 修复：发给管家的话里带有一种特殊的换行（从微信粘贴的文字里常有）时，管家 5 分钟没有反应，然后提示模型没有回应，之后的每一句也都失败。现在能正常回答，以前卡住的对话不用清空，再发一句就行。
- 修复：同样的换行出现在回复里时，Mac 应用可能不会马上显示那条回复，要等下一条消息来了才补上；Pi 的回复里有它时可能丢掉一段。现在都完整显示。更新后，Pi 的运行组件会自动重新安装一次。
- 改进：管家的进程读不懂收到的内容时马上说明，不再让你等 5 分钟。
- 稳定性：Janus 同时启动几个程序时，极少数情况下其中一个可能会一直等另一个结束。现在一个一个启动，不会再互相等。

- Fixed: when a message to the Steward held a special kind of line break, common in text pasted from WeChat, the Steward went quiet for 5 minutes, said the model had not responded, and failed on every message after it. It now answers as usual. A conversation that got stuck this way does not need clearing: just send another message.
- Fixed: when the same line break was in a reply, the Mac app might not show that reply until the next message came, and part of a reply from Pi could be lost. Both are now shown in full. After the update, Pi's runtime installs itself again once.
- Improved: when the Steward's process cannot read what it was sent, it says so at once instead of leaving you waiting for 5 minutes.
- Stability: when Janus started several programs at once, in rare cases one of them could be left waiting for another to end. They now start one after another, so none waits on another.

## 2026.12.24

- 修复：填在 Codex、Grok 和 Antigravity 的环境变量里的密钥，以前和普通设置一起存在数据库里。现在和其他密钥一样单独存放，文件只有你自己能读；升级时自动搬过去，不用重新填。
- 升级后要知道：升级前自动留下的旧备份里仍有这些密钥的明文，Janus 不会改动它们。在意的话，确认新版本用着正常后，在 Finder 里前往 `~/.janus/backups`，把文件名里 `janus-v` 后面的数字小于 152 的删掉；自己另存过的副本也一样。或者到服务商那里换一个密钥。没在这三种 Agent 的环境变量里填过密钥的，不用处理。
- 改进：「设置 › Agent」里的「历史版本」改名「版本」，最后多了一项「重新安装」：Agent 的程序文件坏了时，点它重新下载一份换上。有会话正在用时先不换，会告诉你等会话结束再试。
- 修复：Agent 的程序不见了时，点「检查」会自动重新装上。以前重新安装同一个版本时，留下的还是原来那份坏的。
- 改进：管家从 GitHub 通知里收集的 PR、issue 和提交，现在带着能打开的网页链接。发布新版本的通知仍然没有链接。
- 修复：管家收集信息时，只保留真的读到过的链接，不再存下 AI 编出来的；Wiki 里引用的原话，也必须在原文里找得到。
- 修复：删除项目或任务时，没合并的改动会先存成补丁。以前中途没删完，就没有地方告诉你补丁存在哪；现在侧栏下方会写明，点一下在 Finder 里显示，直到你关掉。
- 修复：对话拉人进来变成团队任务后，之前打开的 Artifact 页面仍然能刷新、切换版本和发评论。以前会提示找不到页面。
- 修复：审计日志里，拉人进来、请求合并、额度用完等 13 种记录以前都归在「子任务」下，用别的筛选看不到；现在各归各类。
- 改进：让终端里的 Agent 用 `janus` 命令配置 Janus 时，它读到的说明现在覆盖全部六种 Agent，以前只写了 Codex、Claude Code 和 Pi。
- 数据升级：数据版本升到 152，升级前照常自动备份。

- Fixed: keys you put in the environment variables of a Codex, Grok or Antigravity agent used to be stored in the database with ordinary settings. They are now kept apart like every other key, in a file only you can read. Upgrading moves them for you, with nothing to enter again.
- To know after upgrading: the backups made automatically before this upgrade still hold those keys in plain text, and Janus does not change them. If that matters to you, once the new version works well, go to `~/.janus/backups` in Finder and delete the files whose number after `janus-v` is below 152, along with any copies you made yourself. Or replace the key with your provider. If you never put a key in the environment variables of these three kinds of agent, there is nothing to do.
- Improved: "History" in Settings › Agents is now "Version", and ends with a new item, Reinstall: when an agent's program files are broken, it downloads a fresh copy and puts it in place. While a session is using the program it is left alone, and you are told to try again once the session ends.
- Fixed: when an agent's program is missing, Check installs it again. Installing the same version again used to keep the broken copy.
- Improved: pull requests, issues and commits the Steward collects from GitHub notifications now have links that open their pages. Notifications of new releases still have no link.
- Fixed: when the Steward collects information, it keeps only links it really read, and no longer stores ones the AI made up. Words quoted in the wiki must be found in the original, too.
- Fixed: when you delete a project or a task, changes not merged yet are saved as a patch first. If the deletion could not finish, nothing told you where the patch was. The foot of the sidebar now says so and shows it in Finder with a click, until you close it.
- Fixed: after you bring people into a chat and it becomes a team task, artifact pages you opened before can still be reloaded, switched between versions and commented on. They used to say the page was not found.
- Fixed: 13 kinds of entries in the audit log, such as people brought in, a merge asked for or an agent out of quota, were all filed under Subtasks and missing from the other filters. Each is now under its own.
- Improved: when an agent in your terminal sets Janus up with the `janus` command, the guide it reads now covers all six kinds of agent. It used to name only Codex, Claude Code and Pi.
- Data upgrade: the data version goes to 152, with a backup made before upgrading as usual.

## 2026.12.23.8

- 修复：Agent 从「复制本机配置」换成别的方式（API Key、token 或登录账号）后，复制来的设置不再留着。以前可能还在用复制来的模型服务商、环境变量、模型或登录。你自己加的设置保留；保存没成功时，一切回到保存前的样子。
- 升级后要知道：以前已经从「复制本机配置」换过方式的 Agent，不会自动清理。要清理的话，在「设置 › Agent」把它换回「复制本机配置」保存一次，再换成要用的方式；或者删掉它重新添加。
- 修复：额度用完、审批、填表这些卡片，窗口很矮时也一直看得到按钮。以前要在卡片里往下滚才看得到。
- 改进：额度用完时，按钮上直接写明点下去由谁接着做，例如「换成 Codex 工作号 接着做」或「还用 Codex 接着做」。待处理里的按钮也是同一句。
- 修复：Claude Code 当负责人、交付之后你再让它做事时，如果它没等协作者做完就先停下，Janus 会等结果出来，让它看过再交付。以前会把「还在等结果」这类话当成交付报告。它的程序中途退出，或者 Janus 重启，也一样会接着做完。
- 修复：项目要求 OpenCode 每次用工具都先问你时，它交结果、提问这些 Janus 自己的操作不再问你。其他工具照旧先问。
- 修复：OpenCode 的值班多用几次 Janus 自己的工具，不再误报原地打转。
- 修复：界面用英文时，添加和编辑 Agent 的页面里不再夹着几处中文说明。

- Fixed: when an agent moves from Copy Local Settings to another way of signing in (an API key, a token or an account), the copied settings no longer stay behind. It could go on using the copied model provider, environment variables, model or sign-in. Settings you added yourself are kept, and if saving fails, everything goes back to how it was.
- To know after upgrading: agents that already moved away from Copy Local Settings are not cleaned up automatically. To clean one up, switch it back to Copy Local Settings in Settings › Agents, save, then switch to the way you want; or delete the agent and add it again.
- Fixed: the cards for running out of quota, approvals and forms keep their buttons in view even in a very low window. You used to have to scroll down inside the card to reach them.
- Improved: when an agent runs out of quota, the button says who goes on if you click it, such as "Switch to Codex Work and Go On" or "Stay with Codex and Go On". The button in the inbox says the same.
- Fixed: with Claude Code as the lead, when you ask for more after a delivery and it stops before its collaborators are done, Janus now waits for the results and has it read them before delivering. Words like "still waiting for the result" used to be taken for the delivery report. The work also goes on to the end if the lead's program exits or Janus restarts midway.
- Fixed: in a project that has OpenCode ask before every tool, it no longer asks you about Janus's own steps, such as handing in a result or asking a question. Every other tool still asks first.
- Fixed: a Loop on OpenCode that uses Janus's own tools a few times is no longer wrongly reported as going in circles.
- Fixed: with the interface in English, a few descriptions on the pages for adding and editing an agent no longer show in Chinese.

## 2026.12.23.7

- 新功能：可以在 Janus 里登录 Claude 和 Grok 账号了。在「设置 › Agent」添加时选「Claude 账号」或「Grok 账号」，创建后在浏览器里登录，不用再打开终端。登录只给这个 Agent 用，不影响你平时用的 Claude Code 和 Grok；添加两个同类的 Agent，可以各用各的账号。
- 新功能：可以在 Janus 里登录 Antigravity 的 Google 账号了，没登录过或想换账号时都可以用。它会改变这台 Mac 上 Antigravity 当前的账号，所有用这个账号的 Antigravity Agent 一起变，所以登录前会先问你。
- 这三种登录还没有用真实账号试过。登录不了时，可以先用原来的方式，并告诉我们。原来的方式都保留：复制本机配置、Claude 订阅的 token，以及 API Key 或自定义 API。
- 改进：登录可以取消了，Codex 的 ChatGPT 登录也一样。没有登录成功时，会写明是取消、超时还是失败，可以马上再试；浏览器没有自动打开时，Codex、Grok 和 Antigravity 会给出登录页的链接。
- 修复：正在登录时退出 Janus，登录也跟着结束。以前登录程序会留在后台。

- New: sign in to your Claude or Grok account inside Janus. When you add an agent in Settings › Agents, choose Claude Account or Grok Account, then sign in through the browser once it is created; no terminal needed. The sign-in is for that agent alone and doesn't affect the Claude Code or Grok you use yourself. Two agents of the same kind can use different accounts.
- New: sign in to Antigravity's Google account inside Janus, for the first time or to switch accounts. This changes the account Antigravity uses on this Mac, for every Antigravity agent on that account, so Janus asks you first.
- These three sign-ins have not been tried with real accounts yet. If one doesn't work for you, use one of the earlier ways for now and let us know. They are all still there: copying the setup on your Mac, a Claude subscription token, and an API key or custom API.
- Improved: a sign-in can be cancelled, including Codex's ChatGPT sign-in. If it doesn't go through, Janus says whether it was cancelled, timed out or failed, and you can try again right away. If the browser doesn't open by itself, Codex, Grok and Antigravity give you a link to the sign-in page.
- Fixed: quitting Janus during a sign-in now ends the sign-in too. Its program used to stay behind in the background.

## 2026.12.23.6

- 改进：Antigravity 改文件、运行命令时，默认不再停下来问你。以前没给它选过权限的，升级后都是这样，已有的对话、任务和值班也一样，和 Codex、Claude Code 的默认一致。想让它先问：在「设置 › 数字员工和团队」里点开这位数字员工，把「由谁来做」下面的「Skip permissions」换成 Default、Accept edits 或 Auto，从新开的会话起生效；直接和 Antigravity 聊时，在新对话的输入框里选。以前选过这三种之一的，照你选的来。
- 新功能：看得到 Claude Code 和 Codex 的额度用了多少。用订阅登录时，「设置 › Agent」里这个 Agent 的「额度」一栏列出 5 小时、每周等每个窗口用了多少、什么时候重置，以及这是什么时候读到的。每次打开会话时更新，也可以点「检查」来更新。用 API Key 的账号没有这一栏。
- 新功能：Grok 的数字员工可以选权限了。可以先问你（Ask）、自己审查拿不准的才问（Auto-review），或者直接执行（Always-approve）。默认仍是直接执行，已有的数字员工不变；改了以后从新开的会话起生效。
- 新功能：Grok 用了多少 token、花了多少钱，现在计入用量。
- 新功能：Codex 请求模型失败、自己在重试时，会话里写明正在重试和原因。接上以后不再显示。
- 新功能：Antigravity 做事时列的步骤，显示成输入框上方的计划。跳过和失败的步骤也写出来。
- 改进：OpenCode 不再能当负责人，仍然可以做协作者、对话和值班。它调用工具的方式让 Janus 看不出负责人在做什么，会误报原地打转。能当负责人的是 Codex、Claude Code 和 Grok；选了当不了的 Agent 时，提示会写明可以换成哪几种。
- 改进：额度用完、问你换成谁的卡片上，会写出什么时候重置。Agent 给了时间才有，帮你决定是等还是换。
- 改进：OpenCode、Antigravity 和 Grok 的值班换了模型或推理强度后，接着原来的会话做。以前要从头开始。
- 改进：Grok 当负责人时，等协作者期间少用很多 token。以前每 50 秒醒来一次，现在一次最多等 30 分钟；你发消息，它照样马上停止等待。
- 修复：Antigravity 的账号需要验证时，会告诉你原因和去哪里处理。以前把那句提示当成了它的回复。

- Improved: Antigravity no longer stops to ask before it changes files or runs commands, by default. This applies wherever you never chose a permission for it, including the chats, tasks and Loops you already have, and matches the defaults of Codex and Claude Code. To be asked first, open the digital employee in Settings › People & Teams and, under Agent & Model, change "Skip permissions" to Default, Accept edits or Auto; it applies to new sessions. When you chat with Antigravity directly, choose it in the message box of a new chat. If you had chosen one of those three, your choice stays.
- New: see how much of your Claude Code or Codex quota is used. If you sign in with a subscription, the agent's Quota row in Settings › Agents lists how much of each window (5 hours, weekly and so on) is used, when it resets, and when the numbers were read. It updates whenever a session opens, or when you check the agent. Accounts that use an API key don't have this row.
- New: choose what a digital employee on Grok may do. It can ask you first (Ask), review its own actions and ask only when unsure (Auto-review), or act right away (Always-approve). Acting right away is still the default, and existing employees stay as they are; a change applies to new sessions.
- New: the tokens Grok uses, and what they cost, now count in your usage.
- New: when a model request fails and Codex is trying it again, the session says so and why. The line goes away once it gets through.
- New: the steps Antigravity lists as it works show as a plan above the message box. Steps it skipped or failed are shown too.
- Improved: OpenCode can no longer lead a team; it still works as a collaborator, in chats and on Loops. The way it calls tools kept Janus from seeing what a lead was doing, so it could be wrongly reported as going in circles. Codex, Claude Code and Grok can lead, and if you pick an agent that can't, the message says which ones can.
- Improved: when an agent runs out of quota and Janus asks who should take over, the card says when the quota resets. It does so if the agent gave a time, so you can decide whether to wait or switch.
- Improved: after you change the model or reasoning effort of a Loop on OpenCode, Antigravity or Grok, it goes on in the same session. It used to start over.
- Improved: a Grok lead uses far fewer tokens while it waits for collaborators. It used to wake every 50 seconds and now waits up to 30 minutes at a time; a message from you still ends the wait at once.
- Fixed: when an Antigravity account needs to be verified, Janus tells you why and where to do it. It used to show the notice as a reply.

## 2026.12.23.5

- 修复：Claude Code 当负责人时，交付之后你再让它做事，它会等协作者做完、看过结果再交付。以前它派完活就结束这一轮，还没看到结果就算交付了。

- Fixed: with Claude Code as the lead, when you ask for more after a delivery, it now waits for its collaborators to finish and reads their results before delivering again. It used to end its turn right after handing out the work, which counted as a delivery before any result was in.

## 2026.12.23.4

- 修复：Codex 负责人自己睡下后，协作者完成时也会被叫醒，任务不再停在那里。

- Fixed: a Codex lead that goes to sleep on its own is now woken when a collaborator finishes, so the task no longer stands still.

## 2026.12.23.3

- 新功能：在页面里切换 Artifact 的版本。点页面上方的版本号，列出每一版的时间和说明，点一下就切过去。从对话的卡片打开总是最新一版；看旧版时上面会提示，一下就能回到最新。没发出的评论按版本各自留着；页面开着时又出了新版，回到这个标签页就看得到。
- 新功能：用手机或别的电脑看 Artifact。点卡片上的手机图标，或页面上方的「在别的设备上打开」，复制局域网或 Tailscale 的链接，在那台设备的浏览器里打开就能看，不用登录。别的设备只能看，不能评论，也打不开 Janus 的其他内容。默认打开，不需要就在「设置 › 通用」里关掉。macOS 问是否允许传入连接时选「允许」。链接没有加密，拿到链接的人能看这个 Artifact 的每一版，别发给不该看的人。
- 改进：更新内容不再占着「设置 › 关于」的页面。点「更新内容」弹出一页，新功能、改进和修复分开列，每条先写重点，细节在下面。

- New: switch between the versions of an Artifact on its page. Press the version number at the top to list every version with its time and description, and pick one. Opening it from a card always shows the latest; an older version says so at the top and is one click from the latest. Comments not sent yet stay with their version, and a version published while the page is open shows when you come back to its tab.
- New: view an Artifact on your phone or another computer. Press the phone icon on its card, or "Open on another device" on the page, copy the link for your local network or Tailscale, and open it in a browser there. No sign-in. Other devices can only view: they cannot comment or reach anything else in Janus. It is on by default; turn it off in Settings › General. If macOS asks whether to accept incoming connections, choose Allow. The link is not encrypted, and anyone who has it can view every version of that Artifact, so be careful whom you send it to.
- Improved: what changed no longer fills the Settings › About page. Press "What's New" to open it on its own, with new features, improvements and fixes apart, and the main point of each change ahead of its details.

## 2026.12.23.2

- 改进：团队任务少返工。以前做的人如实写明的缺口（查不到、没核实、估算的）也会一条条发回去改，几个子任务常常整个重做两遍。现在由挑错的人判断：补得上、不补又会影响结论的才发回，其余作为「已知缺口」告诉你，不返工，也不拦着合并。真正的错误照样发回、改好、再核对。
- 改进：挑错之后只重开要改的子任务，能同时改的同时改；第二轮只核对第一轮要求改的，和改动带来的新问题。看板和记录写明每一条是谁提的、为什么发回。
- 改进：负责人安排的规模和你的要求相称，不再加你没要的检查和演练，也不再派只检查别人成果的子任务，交付前 Janus 总会找人挑错。
- 改进：重做了「设置 › 关于」里的更新。下载时有进度条，写着已下载多少、一共多少；下载好后按钮是「重启并更新」，进行中的任务重开后接着做。更新内容一条条列出来，升级之后也能看这一版改了什么。关着自动更新时，先点「下载更新」，再点「重启并更新」。
- 改进：稳定版和测试版的更新完全分开。稳定版只更新到稳定版，测试版只更新到测试版，在「设置 › 关于」里切换渠道才会换过去。已经装着旧测试版的，会按原来的规则最后换一次更新的稳定版，之后要接着用测试版，切换一下渠道。
- 修复：负责人说已经做完，任务有时还停在那里等，最长的一次等了一个多小时，直到 Janus 重启才交付。现在说完成就往下走。

- Improved: team tasks redo less. Gaps that whoever did the work reported honestly (not to be found, not checked, estimated) used to go back to be fixed one by one, so subtasks were often redone twice over. Now whoever critiques the work decides: only what can be closed, and would affect the conclusion if left, goes back. The rest is told to you as known gaps, which are not reworked and do not hold the merge. Real errors still go back, get fixed and are checked again.
- Improved: after a critique only the subtasks with something to fix are reopened, at the same time where they can be; the second round checks only what the first asked for and what those changes brought. The board and the log say who raised each issue and why it went back.
- Improved: the lead keeps the work in proportion to what you asked, adds no checks or rehearsals you did not ask for, and hands out no subtask that only checks others' work: Janus always has the result critiqued before delivery.
- Improved: updates in Settings › About are redone. A download shows its progress, how much of how much; once it is there the button is "Restart and Update", and tasks under way go on after the restart. What changed is listed item by item, and you can still read it for the version you run after updating. With automatic updates off, choose "Download Update" first, then "Restart and Update".
- Improved: updates of stable and preview versions are kept apart. A stable version updates only to stable ones and a preview only to previews, until you switch the channel in Settings › About. An older preview already installed still follows the old rule and moves to a newer stable version one last time; to go on with previews after that, switch the channel.
- Fixed: a task could sit waiting after its lead said it was done, in one case for more than an hour, until Janus restarted. It now goes on as soon as the lead says so.

## 更早的版本 / Earlier versions

2026.12.23 及以前的版本加起来做了这些，后来去掉的不列。逐版的变化见 [12 月](docs/changelog/CHANGELOG-2026-12.md)和 [11 月](docs/changelog/CHANGELOG-2026-11.md)的归档。

- **项目**：项目是电脑上的一个文件夹，可以选已有的、新建，或者克隆一个 Git 仓库；在里面交给一个人是对话，交给几个人是团队任务，记忆和共享资料大家共用。
- **团队任务**：负责人把目标拆成带验收标准的子任务，派给协作者并行做；交付前请没做这件事的人挑错，最多两轮，没解决的问题逐条列给你选。在 Git 仓库里用副本改，没有遗留问题时合回你的分支，冲突由负责人解决；没提交的改动可以选带不带上。任务能暂停、接管、插话、返工、加人换人，有一条时间线看每个人在做什么；服务重启后从断的地方继续，重开一次仍没有进展就停下等你。团队预设哪个项目都能用，也可以为一次任务临时拉一支队伍。
- **对话**：和一个数字员工或 Agent 直接聊，可以在项目里，也可以开一个临时对话；随时换模型、权限和思考级别，发出去的消息能撤回再改，聊到一半能拉人进来变成团队任务。对话和任务都能自己起名字。
- **值班**：任何一个数字员工或 Agent 都能值班，按时间表或它自己约的时间醒来看一遍，发现要改的交给一个人或一支团队，拿不准的问你。
- **收件箱**：审批、提问、交付和被耽搁的任务都汇总到一处，可以就地回答、推迟或忽略。
- **数字员工**：默认带一支产品研发团队，名字有中英文两种，也能自己建；指令、头像和历史版本都能改，用 Markdown 文件导入导出。招聘顾问按你的要求提议新人，调整已有的人，也能建议合并或归档。
- **项目记忆和「关于你」**：Agent 把项目里之后用得上的事记下来，定期整理，也从 Git 提交记录里学；你的做事方式和偏好带进每个会话。
- **Agent**：接入 Codex、Claude Code、Pi、OpenCode、Antigravity 和 Grok，由 Janus 下载并核对它们的程序，可以沿用本机的配置和登录，也可以填 API Key 或自定义 API；显示用量、费用和剩余额度，额度用完时先问你换成谁，也可以提前定好。Codex 能看和操作这台 Mac 上的应用。
- **资源库**：Skill 和 MCP 服务器装一次，所有数字员工都能用，按需查找；来自 GitHub 的自动更新。
- **Artifact**：Agent 发布报告、图表和能点的原型，你在页面上写评论、填表单，它照着改。
- **管家**：只为你工作的助理。读你选定的文件夹、Agent 会话、系统通知、日历、提醒事项、备忘录，以及 GitHub、Gmail、Notion，整理成有出处、你能改的 Wiki，可以同步到你自己的私有 Git 仓库；记下你答应过的事、到期提醒，每天写简报；能在所有项目里派活、推进任务，也能按方案收拾文件夹、用资源库和命令行；可以在微信里和它说话。
- **应用**：中英文界面，应用内更新和测试版渠道，新手引导和演示，时区、开机时打开、一键反馈；终端里的 Agent 可以用 `janus` 命令替你配好 Janus。
- **安全**：接口只在本机监听并要令牌，凭据单独存放，不进数据库和日志；Agent 的配置和你自己的分开。升级数据前自动备份。

What 2026.12.23 and the versions before it added up to, leaving out what was later removed. The notes of each version are in the archives for [December](docs/changelog/CHANGELOG-2026-12.md) and [November](docs/changelog/CHANGELOG-2026-11.md).

- **Projects**: a project is a folder on your Mac, one you have, a new one, or a Git repository to clone. Hand something to one person there and it is a chat, to several and it is a team task, and they all share the project's memory and context.
- **Team tasks**: a lead splits the goal into subtasks with acceptance criteria and hands them to collaborators who work in parallel. Before delivery, someone who did not do the work looks for problems, in at most two rounds, and what is unresolved is listed for you to decide on one by one. In a Git repository the work happens in a copy and is merged back into your branch when nothing is unresolved, with conflicts settled by the lead; you choose whether uncommitted changes come along. A task can be paused, taken over, steered and sent back, and people added or changed; a timeline shows who is doing what. It goes on where it broke off after a restart, and stops to wait for you when a second start gets nowhere. Team presets work in any project, and a team can be put together for one task.
- **Chats**: talk directly to one digital employee or agent, in a project or in a temporary chat; change its model, permissions and thinking level at any time, take back a sent message to edit it, and bring people in midway to make it a team task. Chats and tasks can be renamed.
- **Loops**: any digital employee or agent can keep watch. It wakes on a schedule, or when it chose to, takes a look, hands what needs changing to a person or a team, and asks you when unsure.
- **Inbox**: approvals, questions, deliveries and tasks held up, all in one place, to answer there, snooze or ignore.
- **Digital employees**: a product team comes with Janus, named in both Chinese and English, and you can add your own; instructions, avatars and past versions can be edited, and employees go in and out as Markdown files. The recruiter proposes new people to your brief, adjusts the ones you have, and suggests whom to merge or archive.
- **Project memory and About You**: agents note what later work in a project will need, the notes are tidied regularly, and Git history is learned from too; how you like to work comes along in every session.
- **Agents**: Codex, Claude Code, Pi, OpenCode, Antigravity and Grok. Janus downloads and checks their programs; use the setup and sign-in on your Mac, an API key or a custom API; usage, cost and remaining quota are shown. When an agent runs out of quota you are asked who takes over, or you can set that ahead of time. Codex can see and operate the apps on this Mac.
- **Library**: install a skill or an MCP server once and every digital employee can find and use it as needed; those from GitHub update themselves.
- **Artifacts**: agents publish reports, charts and clickable prototypes; you comment and fill in forms on the page, and they revise it.
- **The Steward**: an assistant that works only for you. It reads the folders, agent sessions, notifications, calendars, reminders and notes you choose, and GitHub, Gmail and Notion, into a wiki that cites its sources, that you can edit, and that can sync to your own private Git repository. It keeps what you promised, reminds you when it is due and writes a daily brief; it can hand out work and move tasks along in all your projects, tidy folders to a plan you approve, and use the library and the shell. You can talk to it in WeChat.
- **The app**: Chinese and English, updates in the app with a preview channel, a welcome guide and a demonstration, time zones, opening at login and one-click feedback; an agent in your terminal can set Janus up for you with the `janus` command.
- **Security**: the API listens on this Mac only and asks for a token; credentials are kept apart, out of the database and the logs; agents' settings are separate from your own. Data is backed up before an upgrade.
