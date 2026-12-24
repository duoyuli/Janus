# 更新记录 / Changelog

Janus 的版本按日期命名，新版本写在最上面，每节列出这一版的变化：用户能看到的变化，以及缺陷修复、性能优化和稳定性改进（包括内部的），先中文后英文。这里只留最近 10 个版本，更早的合成最后一节，逐版的原文在 [docs/changelog/](docs/changelog/)。怎样写、怎样发布见 [CI 与发布](docs/operations/20261101-ci_release.md#release)。

Janus versions are named by date, newest first. Each section lists the changes of that version: what people can see, and bug fixes, performance and stability improvements (internal ones included), in Chinese and then in English. Only the latest 10 versions are here; the earlier ones are summed up in the last section, and their own notes are in [docs/changelog/](docs/changelog/). How to write a section and release it is in [CI and releases](docs/operations/20261101-ci_release.md#release).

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

## 2026.12.23

- 改进：负责人派完活、只是在等协作者时，不再提醒你「等你回话」。只有没有你就进行不下去时才提醒。
- 改进：你自己暂停的任务不再出现在提醒里，重启 Janus 之后也一样；什么时候继续由你决定。
- 改进：负责人空闲时也能接管。以前这时点「接管」没有反应，现在马上轮到你说话；接管期间协作者交回的结果和提问会留着，放开后由负责人接着处理。
- 改进：协作者向负责人提问时，写明在等负责人回答；负责人把问题转给你了，才写在等你。
- 修复：重启后仍处于暂停的任务，管家看不到。

- Improved: when the lead has handed out the work and is only waiting for its collaborators, you are no longer told that it is waiting for your reply. You are reminded only when nothing goes on without you.
- Improved: a task you paused yourself no longer shows up as a reminder, also after Janus restarts; when it goes on is up to you.
- Improved: you can take over a lead that is idle. The button used to do nothing then; now it is your turn at once. Results and questions from collaborators that arrive meanwhile are kept, and the lead goes on with them when you let go.
- Improved: when a collaborator asks the lead a question, it says that it is waiting for the lead's answer; it says that it is waiting for you only once the lead has passed the question on to you.
- Fixed: the Steward could not see a task that was still paused after a restart.

## 2026.12.22.2

- 改进：默认团队里的产品经理现在是「马化腾」，换了新头像。职责、指令和分组不变，已有的团队、项目和值班里也跟着换。以前的任务和对话里只换头像，名字还是当时的。你给它改过名字、换过头像的，保持你的样子。
- 改进：默认数字员工有了英文名：Yiming（张一鸣）、Robin（李彦宏）、Pony（马化腾）、Bojun（求伯君）、Junzi（雷军）、Old Friend（老友）和 Recruiter（招聘顾问）。界面是英文时显示英文名，是中文时显示中文名；搜索、让管家派活和 `janus employee bind` 两种名字都认。你起的名字在两种语言里都不变，已经开始的任务和对话保留开始时的名字。
- 改进：数字员工不用再单独设颜色和头像上的字。侧栏、时间线这些放不下头像的地方，颜色取自头像的背景，同一个任务里的人尽量不用同一种颜色。以前自己挑的颜色不再保留，想换颜色就换一张头像。

- Improved: the product manager in the default team is now Pony (马化腾), with a new picture. The duty, instructions and group stay the same, and your teams, projects and Loops follow. Earlier tasks and chats show the new picture but keep the name from that time. A name or picture you chose yourself stays.
- Improved: the default digital employees have English names: Yiming (张一鸣), Robin (李彦宏), Pony (马化腾), Bojun (求伯君), Junzi (雷军), Old Friend (老友) and Recruiter (招聘顾问). The app shows the English names in English and the Chinese ones in Chinese; search, the Steward and `janus employee bind` accept both. A name you gave stays the same in both languages, and tasks and chats already started keep the names they started with.
- Improved: digital employees no longer have a color and initials to set. Where there is no room for a picture, such as the sidebar and the timeline, the color comes from the picture's background, and people in one task get different colors where possible. A color you picked before is not kept: change the picture to change the color.

## 2026.12.22.1

- 新功能：先有项目，再选谁来做。项目就是电脑上的一个文件夹，在里面交给一个人是对话，交给几个人是团队任务，都列在侧栏的项目下面。新建项目可以选已有的文件夹、新建一个空文件夹，或者克隆一个 Git 仓库。不想放进项目的，开一个临时对话，之后再放进去。
- 新功能：任务交付前，Janus 会请没做这件事的人来挑错，挑出的问题直接发回去改，最多两轮：第一轮把问题找全，第二轮换一个新会话，确认改好了没有、有没有带来新问题。第二轮还有问题时再改一次就交付，写明还没有人再确认。没解决的问题列在一个 Artifact 里，你可以逐条选「要改」或「可以不改」，一次发回负责人。
- 新功能：团队变成预设，哪个项目都能用；也可以为这一次临时拉一支队伍，直接把 Agent 放进去，不用先建数字员工。
- 新功能：对话聊到一半可以拉人进来变成团队任务，原来的 Agent 接着当负责人，不用重讲一遍；任务进行中也能加人、换人。
- 新功能：记忆和共享资料跟着项目走，对话、团队和值班都读得到、记得进。
- 新功能：Codex 的 Agent 默认能看和操作这台 Mac 上的应用。Janus 在后台从 OpenAI 下载官方程序，没装过 Codex 也能用。第一次用时，macOS 会请你打开「屏幕录制」和「辅助功能」；权限是「完全访问」时，操作应用前不会逐个问你。
- 新功能：任何一个数字员工或 Agent 都能值班，发现了要改的交给一个人、一支团队，或者只告诉你。值班页按一天的时间线列出每次看了什么、派出了什么。
- 新功能：团队里有人的 Agent 额度用完时，只停下用那个 Agent 的人，先问你换成谁；也可以在「设置 › Agent」里提前定好。
- 新功能：任务页有一条时间线，看得到每个人什么时候在做什么，没人干活的时间缩成窄带，也可以收起成一行。
- 新功能：招聘顾问可以看一遍数字员工名单，建议把职责重复的合并、把用不上的归档，每一条由你决定。归档的随时能恢复。
- 改进：去掉「验收」按钮。交付之后有话直接在对话里说。没有没解决的问题时照旧自动合并进你的分支，有的话先不合并，你说一声才合并；推送也一样，你说了才推。交付卡片只留结论、改动、没解决的问题和合并到了哪里。
- 改进：收件箱的「等你验收」改成「已交付」，打开看过就不再列出。
- 改进：窗口整个重新设计。浅色外观换成柔和的暖白和深灰，颜色主要留给人，每种 Agent 用它自己的图标。侧栏的宽度可以拖，右侧面板可以铺满页面。
- 改进：管家能在你的所有项目里派活、推进任务，不用逐个打开；你自己开的对话它只能看。派活默认先写成草稿等你确认，在项目页打开「让管家直接开工」后，你对它说了就直接开始。
- 改进：管家页左边是对话，右边是今天、跟进、简报、Wiki、信息源和记录。归纳可以选每 24 小时一次。
- 改进：错过或没做成的简报、归纳、收集、整理和值班，下次打开 Janus 或 Mac 醒来时补一次；到期的跟进也会补提醒。Janus 自己做的事一次最多做 2 件，不会一打开就把额度占满。
- 改进：值班跟着设置走：给值班的数字员工换了 Agent、模型或指令，下一次开工就用新的，之前的对话会带上；资源库里的 Skill 和 MCP 变了也一样。
- 改进：设置铺满窗口，分成应用、谁来做、共用三组；数字员工和团队预设合成一栏，在名单旁边编辑。
- 改进：每个数字员工都有头像，「换头像」里有 28 张可以挑。选人的名单里没有合适的人时，可以直接找招聘顾问，它设计的人一键加进队伍。
- 改进：数字员工和团队预设的每一行都有「…」菜单，右键也能打开；项目、任务和对话的标题栏同样支持右键。删除还在使用的数字员工时，直接告诉你在哪里用，并带你过去处理。
- 改进：GitHub 来源的 Skill 有更新时，新安装的 Janus 默认只提示，由你决定要不要更新；已有的安装不变。
- 改进：自动更新会等管家做完手上的事。改名时点别处就结束，改过的会先问要不要保存。反馈始终附上版本和系统信息，页面上写明附了什么。
- 改进：删除项目时，里面的任务、对话、值班和记忆一起彻底删掉，删之前写明会删多少、哪些还在做、哪些还没合并。项目文件夹、分支和已经合进去的提交不动。以前移除的项目留下的记录收在侧栏最下面，可以一次全删。
- 修复：整理记忆时漏掉开始得早、交付得晚的任务。
- 修复：短时间内改动很多数字员工或 Agent 时，之后的变化要过几十秒才显示。
- 修复：资源库的来源更新到一半中断，再更新补不齐。
- 修复：右上角的提示和报错关不掉，或者关了又弹出来。在表单里保存或删除失败时，原因现在就显示在表单里。
- 修复：输入法的拼音还没上屏时，输入框的提示文字和拼音叠在一起。
- 去掉：手机访问和手机上的网页，升级时会删掉已配对的设备。手机上要跟进，可以把管家连到微信。
- 升级后要你处理的：靠本机 `opencode auth login` 登录的 OpenCode Agent，要在「设置 › Agent」里填自己的 API Key。
- 升级后要你留意的：「不带给 Agent 的路径」默认只留 Agent 自己的 8 个配置目录。`aws`、`gcloud`、`kubectl`、`gpg` 这些命令在 Agent 里会直接用你的登录和密钥；不想这样，在「设置 › 权限」里把它们的目录加进去。
- 升级后要你留意的：管家运行命令、用资源库、告诉你其他任务的动静，以及代码模式，都不再有开关，以前关掉过的会变成打开。连了微信的，其他任务的提问、失败等内容也会经过微信的服务器。
- 数据升级：数据版本升到 142，升级前照常自动备份。每个团队变成一个项目和一个团队预设，同一个文件夹的几个团队合成一个项目；以前在文件夹里开的对话归到那个文件夹的项目。任务、对话、值班和记忆都保留，以前验收过的任务显示为已交付。因为独立验证没通过而停住的后续子任务会接着做，那些意见转成没解决的问题。

- New: projects come first, then who does the work. A project is a folder on your Mac; hand something to one person there and it is a chat, to several and it is a team task, and both are listed under the project in the sidebar. A new project can be a folder you have, a new empty one, or a Git repository to clone. For anything that belongs to no project, start a temporary chat, and move it into a project later.
- New: before a task is delivered, Janus has someone who did not do the work look for problems in it, and what they find goes straight back to be fixed. There are at most two rounds: the first looks for everything; in the second, a new session checks that the fixes hold and brought nothing new. What it still finds is fixed once more and delivered as changed but not yet confirmed. Issues still unresolved are listed in an artifact, where you choose for each whether to fix it or let it be, and send all your answers to the lead at once.
- New: teams are now presets that any project can use. You can also put a team together for one task, with agents in it directly, no digital employees needed.
- New: bring people into a chat midway and it becomes a team task; the agent you were talking to goes on as the lead, with nothing to explain again. You can add or change people while a task is running, too.
- New: memory and shared context belong to the project, and chats, teams and Loops all read and add to them.
- New: Codex agents can see and operate the apps on this Mac by default. Janus downloads the official program from OpenAI in the background, so it works even if you never installed Codex. The first time it is used, macOS asks you to turn on Screen Recording and Accessibility. With full access, you are not asked app by app before it operates one.
- New: any digital employee or agent can keep watch, and what it finds goes to a person, a team, or only you. The Loops page shows a day as a timeline, with what each look saw and handed out.
- New: when an agent on a team runs out of quota, only the people using it stop, and you are asked who takes over. You can also set that ahead of time in Settings › Agents.
- New: a task has a timeline of who was doing what, and when. Time when nobody worked shrinks to a narrow band, and the whole timeline folds to one line.
- New: the recruiter can go through your digital employees and suggest merging those with the same duty and archiving those no longer used. You decide on each, and anyone archived can be brought back.
- Improved: the Accept button is gone. After a delivery, just say what you want in the conversation. A result with nothing unresolved is still merged into your branch by itself; one with unresolved issues waits until you ask. Pushing works the same way: only when you ask. The delivery card keeps the conclusion, the changes, the unresolved issues and where the result was merged.
- Improved: “Ready to Accept” in the inbox is now “Delivered”, and leaves the list once you have opened it.
- Improved: the whole window is redesigned. The light appearance is now warm white and dark grey, color is mostly for people, and each agent has its own logo. Drag the sidebar's edge to change its width; the panel on the right can fill the page.
- Improved: the Steward can hand out work and move tasks along in all your projects, with nothing to turn on first; chats you started yourself it can only read. It drafts what it hands out for you to confirm; turn on “Let the steward start work directly” on a project's page, and what you ask it for starts at once.
- Improved: the Steward's page has the conversation on the left, and today, follow-ups, briefs, the wiki, sources and activity on the right. It can organize every 24 hours.
- Improved: briefs, organizing, collecting, memory consolidations and Loops that were missed or failed are made up for once when you next open Janus or your Mac wakes, and so are follow-ups that came due. Janus does at most two things on its own at a time, so opening it doesn't use up your quota.
- Improved: Loops follow your settings: change the Agent, model or instructions of the digital employee who watches, and the next wake uses them, with the earlier conversation carried over. The same goes for skills and MCP servers changed in the library.
- Improved: Settings fills the window, in three groups: the app, who does the work, and what they share. Digital employees and team presets share a page, and an employee is edited right beside the list.
- Improved: every digital employee has a face, with 28 to pick from in Change Avatar. When nobody on the list suits, ask the recruiter from there, and one click adds the people it designs to your team.
- Improved: every digital employee and team preset has a “…” menu on its row, also on right-click, and so do the title bars of projects, tasks and chats. Deleting a digital employee still in use tells you where, with buttons that take you there.
- Improved: when skills from a GitHub source have an update, a new installation of Janus only tells you by default, and you decide whether to take it; existing installations stay as they are.
- Improved: app updates wait for the Steward to finish. Clicking elsewhere ends a rename, and asks whether to keep a title you changed. Feedback always includes the version and system information, and the page says what is attached.
- Improved: deleting a project now deletes its tasks, chats, Loops and memory for good, and says first how much goes, what is still at work and what is not merged. The project's folder, your branches and the commits already merged are not touched. What projects you removed earlier left behind is at the bottom of the sidebar, where you can delete all of it at once.
- Fixed: consolidating memory missed tasks that started early and were delivered late.
- Fixed: after many digital employees or agents changed within a short time, later changes took tens of seconds to show.
- Fixed: a library source whose update was cut off could not be completed by updating again.
- Fixed: notices and errors at the top right could not be closed, or came back once closed. When saving or deleting fails in a sheet, the reason now shows in that sheet.
- Fixed: a box's hint showed through what an input method was still composing.
- Removed: phone access and the web client. Upgrading deletes the paired devices. To keep up from your phone, connect the Steward to WeChat.
- To do after upgrading: an OpenCode agent that relied on this Mac's `opencode auth login` needs its own API key in Settings › Agents.
- To know after upgrading: “Paths Not Shared with Agents” now starts with only the eight folders where agents keep their own setup. Commands such as `aws`, `gcloud`, `kubectl` and `gpg` use your sign-ins and keys when an agent runs them; to prevent that, add their folders in Settings › Permissions.
- To know after upgrading: running commands, using the library and telling you about other tasks no longer have switches for the Steward, and neither does code mode; any you had turned off are on. If WeChat is connected, what other tasks ask or report, such as questions and failures, also goes through WeChat's servers.
- Data upgrade: the data version goes to 142, with a backup made before upgrading as usual. Each team becomes a project and a team preset, and several teams on one folder become one project; chats started in a folder go to that folder's project. Tasks, chats, Loops and memory are all kept, and tasks you had accepted show as delivered. Subtasks held up because an independent verification did not pass go on, and what it said becomes unresolved issues.

## 更早的版本 / Earlier versions

2026.12.22 及以前的版本加起来做了这些，后来去掉的不列。逐版的变化见 [12 月](docs/changelog/CHANGELOG-2026-12.md)和 [11 月](docs/changelog/CHANGELOG-2026-11.md)的归档。

- **团队任务**：负责人把目标拆成带验收标准的子任务，派给协作者并行做，最后交付结果。在 Git 仓库里用副本改，交付时合回你的分支，冲突由负责人解决；没提交的改动可以选带不带上。任务能暂停、接管、插话、返工，服务重启后从断的地方继续；重开一次仍没有进展就停下等你。
- **对话**：和一个数字员工或 Agent 直接聊，可以在自己的文件夹里做，随时换模型、权限和思考级别，发出去的消息能撤回再改。对话和任务都能自己起名字。
- **值班**：按时间表或它自己约的时间醒来看一遍，发现要改的派成任务，拿不准的问你。
- **收件箱**：审批、提问、交付和被耽搁的任务都汇总到一处，可以就地回答、推迟或忽略。
- **数字员工**：默认带一支产品研发团队，也能自己建；指令、头像和历史版本都能改，用 Markdown 文件导入导出。招聘顾问按你的要求提议新人，也能调整已有的人。
- **团队记忆和「关于你」**：Agent 把之后用得上的事记下来，定期整理，也从 Git 提交记录里学；你的做事方式和偏好带进每个会话。
- **Agent**：接入 Codex、Claude Code、Pi、OpenCode、Antigravity 和 Grok，由 Janus 下载并核对它们的程序，可以沿用本机的配置和登录，也可以填 API Key 或自定义 API；显示用量、费用和剩余额度。
- **资源库**：Skill 和 MCP 服务器装一次，所有数字员工都能用，按需查找；来自 GitHub 的自动更新。
- **Artifact**：Agent 发布报告、图表和能点的原型，你在页面上写评论、填表单，它照着改。
- **管家**：只为你工作的助理。读你选定的文件夹、Agent 会话、系统通知、日历、提醒事项、备忘录，以及 GitHub、Gmail、Notion，整理成有出处、你能改的 Wiki，可以同步到你自己的私有 Git 仓库；记下你答应过的事、到期提醒，每天写简报；能把事转交给团队或对话，也能按方案收拾文件夹、用资源库和命令行；可以在微信里和它说话。
- **应用**：中英文界面，应用内更新和测试版渠道，新手引导和演示，时区、开机时打开、一键反馈；终端里的 Agent 可以用 `janus` 命令替你配好 Janus。
- **安全**：接口只在本机监听并要令牌，凭据单独存放，不进数据库和日志；Agent 的配置和你自己的分开。升级数据前自动备份。

What 2026.12.22 and the versions before it added up to, leaving out what was later removed. The notes of each version are in the archives for [December](docs/changelog/CHANGELOG-2026-12.md) and [November](docs/changelog/CHANGELOG-2026-11.md).

- **Team tasks**: a lead splits the goal into subtasks with acceptance criteria and hands them to collaborators who work in parallel, and the result is delivered. In a Git repository the work happens in a copy and is merged back into your branch on delivery, with conflicts settled by the lead; you choose whether uncommitted changes come along. A task can be paused, taken over, steered and sent back, goes on where it broke off after a restart, and stops to wait for you when a second start gets nowhere.
- **Chats**: talk directly to one digital employee or agent, in a folder of your own if you like; change its model, permissions and thinking level at any time, and take back a sent message to edit it. Chats and tasks can be renamed.
- **Loops**: wakes on a schedule, or when it chose to, takes a look, hands out what needs changing as tasks and asks you when unsure.
- **Inbox**: approvals, questions, deliveries and tasks held up, all in one place, to answer there, snooze or ignore.
- **Digital employees**: a product team comes with Janus and you can add your own; instructions, avatars and past versions can be edited, and employees go in and out as Markdown files. The recruiter proposes new people to your brief and adjusts the ones you have.
- **Team memory and About You**: agents note what later work will need, the notes are tidied regularly, and Git history is learned from too; how you like to work comes along in every session.
- **Agents**: Codex, Claude Code, Pi, OpenCode, Antigravity and Grok. Janus downloads and checks their programs; use the setup and sign-in on your Mac, an API key or a custom API; usage, cost and remaining quota are shown.
- **Library**: install a skill or an MCP server once and every digital employee can find and use it as needed; those from GitHub update themselves.
- **Artifacts**: agents publish reports, charts and clickable prototypes; you comment and fill in forms on the page, and they revise it.
- **The Steward**: an assistant that works only for you. It reads the folders, agent sessions, notifications, calendars, reminders and notes you choose, and GitHub, Gmail and Notion, into a wiki that cites its sources, that you can edit, and that can sync to your own private Git repository. It keeps what you promised, reminds you when it is due and writes a daily brief; it can hand work to a team or a chat, tidy folders to a plan you approve, and use the library and the shell. You can talk to it in WeChat.
- **The app**: Chinese and English, updates in the app with a preview channel, a welcome guide and a demonstration, time zones, opening at login and one-click feedback; an agent in your terminal can set Janus up for you with the `janus` command.
- **Security**: the API listens on this Mac only and asks for a token; credentials are kept apart, out of the database and the logs; agents' settings are separate from your own. Data is backed up before an upgrade.
