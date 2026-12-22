# 更新记录 / Changelog

Janus 的版本按日期命名，新版本写在最上面，每节列出这一版的变化：用户能看到的变化，以及缺陷修复、性能优化和稳定性改进（包括内部的），先中文后英文。这里只留最近 10 个版本，更早的合成最后一节，逐版的原文在 [docs/changelog/](docs/changelog/)。怎样写、怎样发布见 [CI 与发布](docs/operations/20261101-ci_release.md#release)。

Janus versions are named by date, newest first. Each section lists the changes of that version: what people can see, and bug fixes, performance and stability improvements (internal ones included), in Chinese and then in English. Only the latest 10 versions are here; the earlier ones are summed up in the last section, and their own notes are in [docs/changelog/](docs/changelog/). How to write a section and release it is in [CI and releases](docs/operations/20261101-ci_release.md#release).

## 2026.12.22.1-rc.8

- 新功能：任务交付前，Janus 会请没做这件事的人来挑错，挑出的问题直接发回去改，改完换一个新会话再挑，直到挑不出新问题。连续两轮没有进展时，由负责人决定换个思路重做、问你，还是写明不改；挑满 5 轮就停下来交付。还没解决的都会列给你。
- 新功能：没解决的问题列在一个 Artifact 里。你可以逐条选「要改」或「可以不改」，写一句说明，一次发回负责人。
- 新功能：反复改都没有进展时，负责人可以让人从头另做一份，和原来的比较。在 Git 仓库里，每轮挑错前的成果都留有一个版本。
- 改进：去掉「验收」按钮。交付之后有话直接在对话里说；没有没解决的问题时照旧自动合并进你的分支，有的话先不合并，你说一声才合并，合并结果旁写着依据的是你哪句话。推送也一样，你说了才推。
- 改进：交付卡片只留结论、改动、没解决的问题和合并到了哪里，不再逐条列核对和证据。
- 改进：收件箱的「等你验收」改成「已交付」，打开看过就不再列出。
- 修复：短时间内改动很多数字员工、项目或 Agent 时，应用反复重读设置，之后的变化要过几十秒才显示。现在合并成一次读。
- 升级后：以前验收过的任务都显示为已交付，合并到哪里照样查得到。以前因为独立验证没通过而停住的后续子任务会接着做，那些意见转成没解决的问题，结果仍要你说了才合并。
- 数据升级：数据版本升到 140，升级前照常自动备份。

- New: before a task is delivered, Janus has someone who did not do the work look for problems in it. What they find goes straight back to be fixed, and a new session looks again, until nothing new turns up. After two rounds without progress, the lead decides whether to try another way, ask you, or say why an issue stays; after five rounds it is delivered. Whatever is still unresolved is listed for you.
- New: unresolved issues are listed in an artifact. For each one, choose whether to fix it or let it be, add a line if you like, and send all your answers to the lead at once.
- New: when fixing gets nowhere, the lead can have another one made from scratch and compare the two. In a Git repository, the result is kept as a version before each round of critique.
- Improved: the Accept button is gone. After a delivery, just say what you want in the conversation. A result with nothing unresolved is still merged into your branch by itself; one with unresolved issues waits until you ask for the merge, and the words of yours it went by are shown next to it. Pushing works the same way: only when you ask.
- Improved: the delivery card keeps the conclusion, the changes, the unresolved issues and where the result was merged, without a list of every check and its evidence.
- Improved: “Ready to Accept” in the inbox is now “Delivered”, and leaves the list once you have opened it.
- Fixed: when many digital employees, projects or agents changed within a short time, the app read the settings again for each one, and later changes took tens of seconds to show. They are now read once together.
- After upgrading: tasks you had accepted show as delivered, and where they were merged is still there. Subtasks that were held up because an independent verification did not pass go on; what it said becomes unresolved issues, and the result is still merged only when you ask.
- Data upgrade: the data version goes to 140, with a backup made before upgrading as usual.

## 2026.12.22.1-rc.7

- 新功能：Codex 的 Agent 现在默认能看和操作这台 Mac 上的应用。Janus 在后台从 OpenAI 下载官方程序，没装过 Codex 也能用。第一次用时，macOS 会请你打开「屏幕录制」和「辅助功能」。权限是「完全访问」时，操作应用前不会逐个问你。
- 新功能：「设置 › Agent」的 Codex 详情里多了「操作电脑」一行：能不能用、没准备好的原因和重试、是否缺 macOS 权限。
- 改进：错过或没做成的简报、回看、归纳、收集、整理和值班，下次打开 Janus 或 Mac 醒来时补一次；重启不再把每个账号重收一遍。
- 改进：Janus 自己做的事一次最多做 2 件，不会一打开就把额度占满；你要它做的仍然马上开始。
- 改进：关机几天后，到期的跟进仍会提醒一次，多条合成一条消息。
- 改进：自动更新会等管家做完手上的事；资源库的来源更新到一半中断，再更新会补齐。
- 改进：设置里每一页的标题和内容都从同一条线开始，不再有的缩进、有的不缩进。
- 改进：Codex、Claude Code、Pi、OpenCode、Antigravity 和 Grok 自己的目录，默认都不带给 Agent；以前改过「不带给 Agent 的路径」的，升级后自动补上这些目录，你去掉的敏感数据等其他默认项保持去掉。原来靠本机 `opencode auth login` 登录的 OpenCode Agent，升级后要在 Janus 里填自己的 API Key。
- 改进：`~/.janus` 始终不带给 Agent，Janus 的数据放在别处时也一样。
- 修复：整理项目记忆时不再漏掉开始得早、交付得晚的任务。
- 数据升级：数据版本升到 139，升级前照常自动备份。

- New: Codex agents can now see and operate the apps on this Mac by default. Janus downloads the official program from OpenAI in the background, so it works even if you never installed Codex. The first time it is used, macOS asks you to turn on Screen Recording and Accessibility. With full access, you are not asked app by app before it operates one.
- New: a Codex agent's details in Settings › Agents have a “Computer Use” line: whether it can operate the Mac, why it is not ready with a way to try again, and whether a macOS permission is missing.
- Improved: briefs, nightly reviews, the Steward's organizing and collecting, memory consolidations and Loops that were missed or failed are made up for once when you next open Janus or your Mac wakes. Restarting no longer collects every account again.
- Improved: Janus does at most two things on its own at a time, so opening it doesn't use up your quota. What you ask for still starts right away.
- Improved: follow-ups that came due while Janus was closed for a few days are still brought up once, several of them in one message.
- Improved: app updates wait for the Steward to finish. A library source whose update was cut off is completed by updating again.
- Improved: titles and content on every settings page now start on the same line, instead of some being indented and some not.
- Improved: the folders that Codex, Claude Code, Pi, OpenCode, Antigravity and Grok keep for themselves are not shared with agents by default. If you had changed “Paths Not Shared with Agents”, upgrading adds these folders for you; other defaults you removed, such as sensitive data, stay removed. An OpenCode agent that relied on this Mac's `opencode auth login` needs its own API key in Janus after upgrading.
- Improved: `~/.janus` is never shared with agents, even when Janus keeps its data somewhere else.
- Fixed: consolidating project memory no longer misses tasks that started early and were delivered late.
- Data upgrade: the data version goes to 139, with a backup made before upgrading as usual.

## 2026.12.22.1-rc.6

- 新功能：项目页的「管家」一节可以打开「派活不用我确认」：你对管家说了要做的事，它直接派出，不再等你点确认。默认关，打开前会说明风险。
- 改进：管家能在你的所有项目里派活、推进任务，不用再逐个打开。以前关掉过的项目，升级后它也能在那里起草和推进。
- 改进：管家始终能运行命令、用资源库，并告诉你其他任务的动静，「设置 › 管家」里不再有这几个开关；以前关掉过的，升级后会变成打开。连了微信的，其他任务的提问、失败等内容也会经过微信的服务器，连接前会写明。
- 改进：管家多久归纳一次，可以选每 24 小时。重启 Janus 不再推迟下一次归纳，关着时错过的，打开后补一次。
- 改进：代码模式始终开着，不再有开关；以前关掉过的，升级后同样变成打开。
- 改进：GitHub 来源的 Skill 有更新时，新安装的 Janus 默认只提示，由你决定要不要更新；已有的安装不变。「自动更新 GitHub 来源」的开关和「检查更新」移到了 Skill 页最上面。
- 改进：设置页重新整理。左栏分成应用、谁来做、共用三组；每一节的标题和内容分得清；「不带给 Agent 的路径」按来由分组，自带的折叠起来，只写数量；接口类型的名字显示完整。
- 改进：反馈始终附上版本和系统信息，页面上写明附了什么。
- 修复：没写字时的发送按钮，和其他暂时不能点的按钮，颜色太淡看不清。
- 数据升级：数据版本升到 138，升级前照常自动备份。

- New: turn on “Dispatch without asking me” in the Steward section of a project's page, and what you ask the Steward for is dispatched at once, with no confirmation to click. It is off by default, and the risks are explained before you turn it on.
- Improved: the Steward can hand out work and move tasks along in all your projects, with nothing to turn on first. This includes projects you had turned off before.
- Improved: the Steward can always run commands, use the library and tell you what happens in other tasks; Settings › Steward no longer has switches for these, and any you had turned off are on after upgrading. If WeChat is connected, what other tasks ask or report, such as questions and failures, also goes through WeChat's servers; this is stated before you connect.
- Improved: the Steward can organize every 24 hours. Restarting Janus no longer puts off the next time, and one missed while Janus was closed is made up for once when you open it.
- Improved: code mode is always on and has no switch; if you had turned it off, it is on after upgrading.
- Improved: when skills from a GitHub source have an update, a new installation of Janus only tells you by default, and you decide whether to take it; existing installations stay as they are. The “Auto-Update GitHub Sources” switch and Check for Updates are now at the top of the Skill page.
- Improved: Settings is tidied up. The sidebar has three groups: the app, who does the work, and what they share. Titles stand apart from what is under them; Paths Not Shared with Agents is grouped by where each path comes from, with the built-in ones folded to a count; and endpoint types show their full names.
- Improved: feedback always includes the version and system information, and the page says what is attached.
- Fixed: the send button with nothing typed, and other buttons that cannot be pressed yet, were too faint to see.
- Data upgrade: the data version goes to 138, with a backup made before upgrading as usual.

## 2026.12.22.1-rc.5

- 改进：任务中间长时间没有人干活时，时间线把这一段缩成一条窄带，写明空闲了多久，前后的活不再被挤成细条。
- 修复：服务停下时还没做完的任务，「一共做了多久」把停下以后的时间也算了进去。

- Improved: where nobody worked on a task for long, the timeline shows a narrow band saying how long it was idle, so the work before and after it is no longer squeezed.
- Fixed: for a task still unfinished when the service stopped, the total time worked also counted the time after it stopped.

## 2026.12.22.1-rc.4

- 改进：浅色外观换成更柔和的配色：暖白的底、深灰的字，按钮和选中的地方用沉一点的蓝，看久了不刺眼。深色外观不变。
- 改进：任务页上面的时间线可以收起，只留一行，每个人在做什么还能看个大概；应用会记住你的选择。
- 修复：时间线最左边的时间少显示几个字。

- Improved: softer colors for the light appearance: warm white pages, dark grey text, and a calmer blue for buttons and what is selected. The dark appearance is unchanged.
- Improved: the timeline at the top of a task folds to one line that still shows roughly who did what when; the app remembers your choice.
- Fixed: the first time on the timeline was cut off.

## 2026.12.22.1-rc.3

- 改进：浅色外观重新配色。底色是清透的蓝到青，页面是纯白，主要按钮、开关、正在写的输入框和当前页用电光蓝，每个人的颜色也更鲜亮。深色外观不变。
- 改进：侧栏里项目下面的任务和对话往里缩一级，和项目名分得开。侧栏的宽度可以拖，双击边线恢复。
- 改进：管家页和任务页的右侧面板可以铺满页面，把对话收起来：点面板右上角的按钮，或按 ⌃⌘P。
- 改进：管家的「清空对话」放到输入框左下角，不用再到菜单里找；标题栏上重复的设置入口去掉一个。
- 改进：任务的「目标」放到标题旁边，点开就能看整段或者改；点标题只改名字。
- 改进：改名时点别处就结束，改过的会先问要不要保存；以前只能按 Esc 才能放弃。
- 改进：选人的名单里有「没有合适的人？找招聘顾问」。它设计的人创建好以后，一键加进刚才的队伍，接着开始。
- 改进：每个数字员工都有头像。新建的和以前没有头像的，自动分到一张；「换头像」里有 28 张可以挑，也可以用自己的图片。
- 修复：输入法的拼音还没上屏时，输入框的提示文字和拼音叠在一起。
- 修复：任务和对话的「…」菜单里有一行是空的，它是「显示全部过程」。

- Improved: new colors for the light appearance. The window is a clear blue going into cyan, pages are white, and the main buttons, switches, the box you are typing in and the current page are an electric blue; people's colors are brighter too. The dark appearance is unchanged.
- Improved: tasks and chats in the sidebar are set in under their project's name. Drag the sidebar's edge to change its width; double-click it to put it back.
- Improved: the panel on the right of the Steward's page and of a task can fill the page, with the conversation out of the way: use the button at its top right, or ⌃⌘P.
- Improved: the Steward's Clear Conversation is now at the bottom left of the box you type in, no longer inside a menu; the title bar's second way into its settings is gone.
- Improved: a task's Goal is now next to its title, to read in full or change; clicking the title only renames it.
- Improved: clicking elsewhere ends a rename, and asks whether to keep a title you changed; Esc used to be the only way to drop it.
- Improved: the list you pick people from has “Nobody suits? Ask the Recruiter”. Once the people it designs are created, one click adds them to the team you were putting together.
- Improved: every digital employee has a face. New ones, and those that had none, are given one; Change Avatar offers 28 to pick from, or use a picture of your own.
- Fixed: a box's hint showed through what an input method was still composing.
- Fixed: one line of the “…” menu of tasks and chats was blank; it is Show Everything It Did.

## 2026.12.22.1-rc.1

- 新功能：先有项目，再选谁来做。项目就是电脑上的一个文件夹，在里面交给一个人是对话，交给几个人是团队任务，两种都列在侧栏的项目下面。新建项目可以选已有的文件夹、新建一个空文件夹，或者克隆一个 Git 仓库。不想放进项目的，开一个临时对话，之后要动手时再放进项目。
- 新功能：团队变成预设，哪个项目都能用；也可以为这一次临时拉一支队伍，直接把 Agent 放进去，不用先建数字员工。项目只记默认交给谁。
- 新功能：对话聊到一半可以拉人进来变成团队任务，原来的 Agent 接着当负责人，不用重讲一遍；任务进行中也能加人、换人。
- 新功能：记忆和共享资料跟着项目走，对话、团队和值班都读得到、记得进。记忆由谁整理默认跟着项目交给的人，可以改。
- 新功能：任何一个数字员工或 Agent 都能值班，另外选好发现了要改的交给谁：一个人、一支团队，或者只告诉你。值班页按一天的时间线列出每次看了什么、派出了什么。
- 新功能：团队里有人的 Agent 额度用完时，只停下用那个 Agent 的人，先问你换成谁，同一种 Agent 的另一个账号排在最前；也可以在「设置 › Agent」里提前定好用完时换成谁。
- 新功能：数字员工多了以后，招聘顾问可以看一遍名单，建议把职责重复的合并、把用不上的归档，每一条由你决定。归档的随时能恢复。
- 改进：窗口整个重新设计。界面只用灰阶，颜色留给人；每种 Agent 用它自己的图标；任务页的右栏是计划、时间线、文件和审计。
- 改进：管家页左边是对话，右边是今天、跟进、简报、Wiki、信息源和记录。能不能派活改成每个项目一个开关：打开了，它能往那里派活，也能照你的话推进那里的任务；你自己开的对话它只能看。
- 改进：设置铺满窗口，左上角「返回」。「数字员工」和「团队预设」合成一栏，数字员工就在名单旁边编辑。
- 去掉：手机访问和手机上的网页。升级时会删掉已配对的设备；手机上要跟进，可以把管家连到微信。
- 数据升级：数据版本升到 136。每个团队变成一个项目和一个团队预设，同一个文件夹的几个团队合成一个项目；以前在文件夹里开的对话归到那个文件夹的项目。任务、对话、值班和记忆都保留。升级前照常自动备份。

- New: projects come first, then who does the work. A project is a folder on your Mac; hand something to one person there and it is a chat, to several and it is a team task, and both are listed under the project in the sidebar. A new project can be a folder you have, a new empty one, or a Git repository to clone. For anything that belongs to no project, start a temporary chat, and move it into a project once there is work to do.
- New: teams are now presets that any project can use, and you can put a team together for one task, with agents in it directly, no digital employees needed. A project only keeps whom its work goes to by default.
- New: bring people into a chat midway and it becomes a team task; the agent you were talking to goes on as the lead, with nothing to explain again. You can add or change people while a task is running, too.
- New: memory and shared context belong to the project, and chats, teams and Loops all read and add to them. Whoever the project's work goes to tidies its memory by default; you can change that.
- New: any digital employee or agent can keep watch, and you choose separately who gets what it finds: a person, a team, or only you. The Loops page shows a day as a timeline, with what each look saw and handed out.
- New: when an agent on a team runs out of quota, only the people using it stop, and you are asked who takes over, with another account of the same agent first. You can also set who stands in ahead of time in Settings › Agents.
- New: once you have many digital employees, the recruiter can go through the list and suggest merging those with the same duty and archiving those no longer used. You decide on each, and anyone archived can be brought back.
- Improved: the whole window is redesigned. The interface is in greys and color is for people; each agent has its own logo; beside a task are its plan, timeline, files and audit.
- Improved: the Steward's page has the conversation on the left, and today, follow-ups, briefs, the wiki, sources and activity on the right. Where it may hand out work is now one switch per project: when on, it can start work there and, on your word, move its tasks along; chats you started yourself it can only read.
- Improved: Settings fills the window, with Back at the top left. Digital employees and team presets share a page, and an employee is edited right beside the list.
- Removed: phone access and the web client. Upgrading deletes the paired devices; to keep up from your phone, connect the Steward to WeChat.
- Data upgrade: the data version goes to 136. Each team becomes a project and a team preset, and several teams on one folder become one project; chats started in a folder go to that folder's project. Tasks, chats, Loops and memory are all kept, and a backup is made before upgrading as usual.

## 2026.12.22

- 改进：团队任务里的页面（Artifact）改由负责人发布。协作者不再带发布页面的工具，它把 HTML 写进工作目录，由负责人发布；你在页面上写的评论和提交的表单交给负责人，由它安排修改。协作者以前发布的页面照常能打开，之后的评论也交给负责人。
- 改进：Agent 的四个 Artifact 工具合成两个：`publish_artifact` 发布新页面，也能只改已发布页面里的几处；`read_artifact` 读一个页面，不写是哪个时列出全部。对话、值班和负责人每次开会话时读到的工具说明少了约七分之一。
- 改进：团队交付时除了发布的页面还有子任务或改动的文件，交付卡片会同时显示负责人的结论和页面；只交付一份报告时仍用报告代替结论。
- 修复：Agent 改已发布的页面时修改没有传进来，以前会悄悄发布一个和上一版一样的新版本；现在不发布，并告诉 Agent 原因。
- 修复：负责人编排子任务时写了 Janus 不认识的字段，以前会被悄悄忽略，依赖因此可能丢掉，子任务提前开始。现在整份编排不通过，并告诉负责人哪个子任务的哪个字段不认识、有哪些字段可用；编排通过后，返回里写明每个子任务由谁做、依赖哪些子任务。
- 数据升级：数据版本升到 130，以前「列出 Artifact」的调用记录改用新的工具名，会话里的统计不变。

- Improved: in a team's task, pages (Artifacts) are now published by the lead. Collaborators no longer have the tools for it: they write the HTML into the working directory and the lead publishes it. Comments and forms you send from a page go to the lead, who arranges the changes. Pages a collaborator published before still open, and new comments on them go to the lead too.
- Improved: the agents' four Artifact tools are now two. `publish_artifact` publishes a new page and can also change just a few passages of a published one; `read_artifact` reads a page, or lists them all when none is named. The tool descriptions that chats, Loops and leads read at the start of a session are about a seventh shorter.
- Improved: when a team delivers subtasks or changed files along with a published page, the delivery card shows both the lead's conclusion and the page; a round that delivers only a report still shows the report in place of the conclusion.
- Fixed: when an agent changed a published page but its change didn't come through, a new version identical to the last was published without a word. It is no longer published, and the agent is told why.
- Fixed: when a lead planned subtasks with a field Janus doesn't know, the field was silently ignored, so a dependency could be lost and a subtask start too early. The whole plan is now refused, and the lead is told which field of which subtask is unknown and which fields there are. When a plan is accepted, the answer says who does each subtask and which subtasks it depends on.
- Data upgrade: the data version goes to 130; recorded calls that listed Artifacts take the new tool's name, and the counts in a session stay the same.

## 2026.12.20.3

- 开发：Mac 应用拆完模块。除了上一版的几个底层模块，状态、会话、目标 Run、对话和值班、管家、设置、窗口骨架和端到端测试的驱动各成一个模块，可执行程序只负责装配；原来一个总的状态对象按功能拆成各自的 store，全局事件流把通知交给登记过的 store。改一处页面后带测试的构建从约 240 MiB、8 秒降到约 190 MiB、2～3 秒。
- 开发：「在 Finder 中显示」、打开日志、打开发布页、用「预览」或 Obsidian 打开文件这些操作改由应用统一的出口执行，端到端测试驱动应用时只记下，不再弹出 Finder 或浏览器；文档窗口和审阅窗口改由应用的服务持有，不再是全局变量。
- 这一版用户能看到的功能和行为没有变化。

- Development: the Mac app's split into modules is finished. Besides the lower modules of the last version, state, sessions, goal runs, chats and loops, the steward, settings, the window shell and the end-to-end test driver each have a module of their own, and the executable only puts them together; the one big state object is split into a store per feature, and the global event stream hands its notices to the stores registered with it. After editing one page, a build with tests writes about 190 MiB in 2–3 seconds instead of about 240 MiB in 8.
- Development: Show in Finder, opening the logs or the release page, and opening a file in Preview or Obsidian now all go through one exit in the app, so the end-to-end driver records them instead of bringing up Finder or the browser; the document and review windows are held by the app's services instead of global variables.
- Nothing you can see or do changes in this version.

## 2026.12.20.2

- 新功能：对话和任务可以自己起名字了。在侧栏的对话上，或团队页「待处理」和历史里的任务上点右键，选「重命名」，名字就地变成输入框：按回车或点别处保存，按 Esc 取消。名字不能为空，最多 100 个字。改了名的对话不会再被第一条消息或撤回消息改回自动的标题；任务改名只改列表和任务页上的名字，目标不变，也不会打扰负责人。值班和团队记忆的整理不能改名。
- 开发：Mac 应用按层拆成 `JanusBase`、`JanusWire`、`JanusPlatform`、`JanusDesign` 和 `JanusKit` 几个模块，由编译器守住依赖方向，端到端测试的驱动改为通过接缝接入；用户看到的功能不变。

- New: you can name chats and tasks yourself. Right-click a chat in the sidebar, or a task under Pending or in the history on a team's page, and choose Rename; the name turns into a text field in place: Return or a click elsewhere saves it, Esc cancels. A name can't be empty or longer than 100 characters. A renamed chat keeps its name: its first message, or taking a message back, no longer puts the automatic title back. Renaming a task changes only the name shown in the lists and on its page; the goal stays the same and the lead isn't disturbed. Loops and team memory consolidations can't be renamed.
- Development: the Mac app is split by layer into the modules `JanusBase`, `JanusWire`, `JanusPlatform`, `JanusDesign` and `JanusKit`, so the compiler keeps their dependencies pointing one way, and the end-to-end driver now plugs in through seams; nothing changes in what you see.

## 2026.12.20.1

- 修复：Janus 偶尔起不来，提示「另一个 Janus 正在使用」。上一个 Janus 退出时如果正好在启动 Agent，数据目录的锁会被多占一小会儿，紧接着启动的 Janus 就被拒绝（升级、重启时最容易碰到）。现在锁跟着 Janus 进程一起放开，退出后马上就能再启动。
- 改进：一轮正在进行的会话很久没有新输出时，标题下的提示改成「没有新输出 · 25 秒」这样的写法；在等你审批或填表时不再这样提示，那段时间是在等你，不是 Agent 没动静。
- 稳定性：Agent 卡片和编辑器里关于检查和登录的说明、删除 Agent 时会影响哪些数字员工、子任务的「第 N 次尝试」、团队里哪些数字员工可以选、负责人最多几个分身，改由服务统一给出，Mac 应用照着显示，说法和以前一样。「观看演示」跟着重新录制。
- 开发：新增 `just test --changed`，写代码的中途只跑改到的包的测试；提交前仍跑完整的 `just test`。
- 开发：Mac 应用的代码移进库 `JanusKit`，可执行程序只剩入口，带测试构建时应用只编译一遍；只看源码的检查放进单独的测试目标 `JanusSourceTests`。
- 测试：数据升级测试停掉旧版本后先等它的锁放开再启动新版本，并且不再把服务算出的字段当成存储的数据去比较。

- Fixed: Janus now and then failed to start, saying another Janus was using its data. When the previous Janus quit just as it was starting an agent, the lock on its data folder stayed held for a moment, and a Janus started right after was refused (most often on an update or a restart). The lock now goes with the Janus process, so it can start again as soon as the old one has quit.
- Improved: when a running turn has shown nothing new for a while, the line under the session header now reads like "No new output · 25 sec"; it no longer shows while an approval or a form waits on you, since that time is spent waiting for you, not on a silent agent.
- Stability: the Agent card's and editors' lines about checks and sign-in, which digital employees lose their Agent when it is deleted, a subtask's "Attempt N", which digital employees a team can take in, and how many clones the lead gets now come from the service, and the Mac app shows them as given; the wording is unchanged. The "Watch the Demo" recording is made again to match.
- Development: `just test --changed` runs only the tests of the packages you changed while you work; the full `just test` is still the check before a commit.
- Development: the Mac app's code moves into the library `JanusKit` and its executable is only the entry, so a build with tests compiles the app once; the checks that read the app's sources as text have a test target of their own, `JanusSourceTests`.
- Tests: the upgrade test waits for an old release's lock to go after stopping it before starting the new build, and no longer compares fields the service works out as if they were stored.

## 2026.12.20

- 改进：设置面板的关闭按钮改成和 macOS 窗口一致的红色圆点，放在面板左上角；指针移上去时才显示 ×，浅色和深色下一样。按 Esc 或点面板外面仍然可以关闭。
- 安全：Rust 依赖不再钉死在某个版本，版本由 `Cargo.lock` 锁定，有新版本时照常升级：rmcp 升到 3.16（管家用 MCP 接入的连接器，比如 Notion，OAuth 登录时会核对授权服务器的签发方，确认不了时丢掉保存的令牌；授权服务器没有写明签发方的连接器，升级后要在「上下文 › 信息源」里重新登录一次，GitHub 和 Notion 不受影响）、mail-parser 升到 1.0.6，agent-client-protocol、tokio、url、openssl、rustls 等升到最新的兼容版本；管家 sidecar 的 pi 升到 1.10，Web 客户端的 vite、@preact/signals 等也升了级。仓库打开了 GitHub 的依赖漏洞告警、恶意包告警和安全更新。
- 开发：后端拆成约 20 个独立的包（Cargo workspace），改一处代码时只重新编译那个包和依赖它的包。改目标 Run 的一行代码后，`cargo test` 写盘从上一版的约 0.9 GiB 降到约 0.53 GiB（拆分前是 1.47 GiB），`cargo build` 从 0.57 GiB 降到 0.29 GiB，Clippy 从 0.30 GiB 降到 0.15 GiB。用户看到的功能不变。
- 开发：架构测试禁止在 `Cargo.toml` 里用 `=` 把依赖钉死在一个版本。

- Improved: the settings panel now closes with a red dot like a macOS window's close button, at the panel's top left; the × shows while the pointer is on it, the same in light and dark. Esc or a click outside the panel still closes it.
- Security: Rust dependencies are no longer pinned to one version; `Cargo.lock` fixes the version each build uses, and new releases are taken as they come. rmcp goes to 3.16 (the steward's connectors that come in over MCP, such as Notion, check the issuer of the authorization server when they sign in with OAuth and drop stored tokens when it can't be confirmed; a connector whose authorization server names no issuer needs one more sign-in under Context › Sources after the update, while GitHub and Notion are not affected), mail-parser to 1.0.6, and agent-client-protocol, tokio, url, openssl, rustls and the rest to their latest compatible releases; the steward sidecar's pi goes to 1.10, and the web client's vite, @preact/signals and others are updated too. The repository now has GitHub's dependency alerts, malware alerts and security updates turned on.
- Development: the backend is split into about 20 packages (a Cargo workspace), so an edit rebuilds only its package and the ones above it. After a one-line edit to goal runs, `cargo test` writes about 0.53 GiB instead of about 0.9 GiB in the last version (1.47 GiB before the split), `cargo build` 0.29 GiB instead of 0.57 GiB, and Clippy 0.15 GiB instead of 0.30 GiB. Nothing changes in what you see.
- Development: an architecture test refuses a dependency pinned to one version with `=` in `Cargo.toml`.

## 2026.12.19.2

- 改进：负责人等协作者时不再反复空转、不再消耗 token。以前负责人没事可做时每隔一会儿就调一次等待，醒来再等，一直占着模型；现在交给 Agent 自己的等待：Claude Code 负责人用 Monitor 盯着这个任务的事件，结束这一轮；Codex 负责人用它自带的睡眠。协作者交回结果时，负责人马上被叫醒；等的这段时间不会被当成「卡住了」报给你。目标一直有效，不会被暂停或清掉。
- 改进：其他 Agent 当负责人时，一次等待能等到这个 Agent 允许的最长时间（例如 OpenCode 60 分钟），不再几十秒就回来一次；有人给负责人发消息、或你接管它的会话时，等待立即结束，负责人马上读到。
- 稳定性：资源库代码模式（MCP 路由的 `run_code`）的脚本改在单独的小程序 `janus-code-mode` 里运行，它只带脚本的运行环境，不带 Janus 服务的其他部分。它随安装包一起签名和公证。
- 开发：后端改成 Cargo workspace，架构测试和代码模式各成一个包。改一行代码后 `cargo test` 不再把服务编译两遍，写盘从约 1.47 GiB 降到约 0.9 GiB。从源码安装的要重新 `just install`，才会装上 `janus-code-mode`。
- 测试：新增 `lead_waits` 场景，核对负责人等协作者时不空转、不被报成卡住；`real` 场景核对负责人的每次等待都正常返回；测试可以用 `JANUS_STALL_AFTER_MS` 缩短判定卡住的时间。

- Improved: a lead waiting for its collaborators no longer spins or spends tokens. A lead with nothing to do used to call wait again and again, keeping the model busy; now it waits the way its agent does: a Claude Code lead watches this task's events with Monitor and ends its turn, a Codex lead uses its own sleep. When a collaborator hands back a result, the lead wakes at once, and while it waits it is not reported to you as stuck. The goal stays active the whole time; it is never paused or cleared.
- Improved: with other agents as the lead, one wait can last as long as that agent allows (OpenCode: 60 minutes) instead of coming back every few tens of seconds; a message to the lead, or you taking over its session, ends the wait at once so the lead reads it right away.
- Stability: scripts of the resource library's code mode (the MCP router's `run_code`) now run in a small program of their own, `janus-code-mode`, which holds the script runtime and nothing else of the Janus service. It is signed and notarized with the installer.
- Development: the backend is now a Cargo workspace, with the architecture checks and code mode each in a package of their own. After a one-line edit `cargo test` no longer builds the service twice, and writes about 0.9 GiB to disk instead of about 1.47 GiB. A source install needs `just install` again to get `janus-code-mode`.
- Tests: a new `lead_waits` scenario checks that a waiting lead neither spins nor is reported as stuck; the `real` scenario checks that every wait of the lead returns; tests can shorten how long a quiet session takes to count as stuck with `JANUS_STALL_AFTER_MS`.

## 2026.12.19.1

- 改进：会话的「摘要」和「详细」两档分得更开，对话和团队的会话都一样。「摘要」只看结果：每一轮（包括正在进行的）都收成 Agent 的一行，进行中时这一行接着写它此刻在做的一步（例如「正在运行 git log …」），工具调用、思考和过程中说的话都收在里面，点开才看；结束的一轮是这一行加回复，没有回复、又没说明怎样结束时写「没有回复」。「详细」看全部过程：开头注入的说明、每次调用、思考、过程中说的话，以及「正在干活」的那一行。档位里「摘要」排在前面，悬停说明写两档各看什么。
- 修复：深色模式下，「详细」档里 Agent 在调用之间说的话和回复一样亮，分不出哪段是回复。现在过程中的话明显暗一些，浅色模式不变。
- 修复：取消的对话仍然可以输入、点发送，发出去又被拒绝。现在对话一取消，输入框就写「会话已结束」，不再收消息。
- 修复：对话或任务停下（取消、为了空出名额关掉、Agent 退出）之后，Mac 应用和网页端还把它当成在运行，「继续」会被拒绝，要等它有新的动静才恢复。现在它真正退出时会通知各端，打开着的任务页会重新读取。
- 修复：Janus 重启后，你仍接管着负责人的会话，这时先发消息或设新目标（而不是交还会话），恢复提示（看板当时的情况）和这期间留给负责人的消息会丢掉。现在先发消息时，恢复提示排在你的消息前面一起发出；设新目标时，新目标单独发出，留下的消息随后送到。
- 修复：同样在重启后接管着负责人时，先发一个斜杠命令（如 `/compact`），它和恢复提示拼在一起，Agent 当成普通的话、不执行。现在命令单独发出，留给负责人的消息等你交还时一起送到。接管期间 Janus 发给负责人的话也不再让它自己开始一轮，而是等你交还。
- 修复：负责人的 Agent 正在启动时（真实的 Agent 要几秒，Janus 每次恢复任务也会这样）发给它的消息，到不了这次打开的会话。现在会话一打开就送到。
- 修复：给中断的任务设新目标时，如果重启前你接管着负责人，负责人有时会以「仍被你接管」的状态重新打开，要你再交还一次。现在新目标在负责人重开之前就留好，它重开时直接交还给它；在负责人的输入框里直接发 `/goal …` 也一样。
- 修复：你接管（或停下）的一轮还在进行时发出的消息，要等你交还会话才会发出，这一轮结束后会话还在「等你的消息」。现在这一轮一结束就发出；还没发出时可以撤回。
- 修复：管家 Wiki 同步之后，Wiki 页上「上次推送」「上次拉取」的时间有时停在之前的那一分钟，要等管家别的地方有变化才更新。现在时间跨到下一分钟就会更新。
- 修复：管家整理 Wiki 时，模型把几个要跳过的名字写在一起（用逗号、顿号或分号隔开），日志里记成一个名字，也不去重。现在拆开、去重后再记。
- 修复：Agent 边想边做时，会话偶尔会往回跳一下：刚收到的记录和它的实时预览同时画出来，下一次读取时预览消失，内容变短。现在预览和取代它的记录在同一次刷新里交接。
- 修复：放大查看大图时，⌘+ 的放大动画还没结束就双击，图会继续放大，而不是回到整张图。现在双击按动画要到的位置判断。
- 修复：数字员工编辑器关掉后马上打开另一个时，新编辑器有时读不到「能不能当负责人」的判断，一直空着。现在每个编辑器只清掉它自己的那一份。
- 稳定性：测试替身和端到端测试的几处偶发失败查清并修好（流程测试重启服务时同时停掉对话和值班的 Agent，负责人先占好名额再提交编排，真实场景的目标写明去 janus-skills 找测试约定）。
- 测试：`chats`、`sessions` 场景核对两档各显示什么，在浅色和深色下截图；`about-you`、`long-chats` 改在「详细」档核对系统层和命令输出；新增单测核对过程中的话在深色下明显比回复暗；接管、重启、留言和新目标的几处修复都补了流程测试。
- 开发：测试和编译的写盘大幅减少。新增 `just diskio` 测量一条命令写了多少磁盘；脚本里的 cargo 不再因为 xcrun 加的环境变量和终端里的 cargo 互相触发重新编译（一次 896 MiB 降到 1 MiB）；测试用的数据库不等落盘（`just test` 写盘从 1.86 GiB 降到 1.27 GiB，耗时从 103 秒降到 64 秒）；Web 客户端没变时不再重建。完整的 `just e2e` 写盘从 6.7 GiB 降到约 2.4 GiB。
- 开发：CI 和 Release 只在维护者的本机运行器上运行，不再用 GitHub 托管的机器；Pull Request（包括 Dependabot 的）不跑 CI。
- 清理：删掉误提交进仓库的一次任务输出（`outputs/`）。

- Improved: the session's Summary and Detail levels now look clearly apart, in chats and team sessions alike. Summary shows the results: every turn, a running one included, folds to the agent's line; while it runs the line goes on to name the step the agent is on (such as "Running git log …"), and its calls, thoughts and words along the way stay folded inside it. A finished turn is that line and its reply, and says "No reply" when it has none and nothing says how it ended. Detail shows the whole of the work: the instructions injected at the start, every call, thought and remark, and the working line. Summary comes first in the picker, and its tooltip says what each level shows.
- Fixed: in dark mode, at the Detail level, what the agent said between calls was as bright as its reply. It is now clearly dimmer; light mode is unchanged.
- Fixed: a cancelled chat still let you type and press Send, and the message was then refused. Once a chat is cancelled its composer says the session ended and takes no message.
- Fixed: after a chat or run stopped (cancelled, closed to free a seat, its agent gone), the Mac app and the web client kept treating it as running and "Continue" was refused until something else happened in it. Each client is now told when it really leaves, and an open run page reads it again.
- Fixed: after a Janus restart, while you still held the lead's session, sending a message or a new goal before handing the session back lost the restore prompt (the board as it stood) and the messages left for the lead meanwhile. Your first message now goes in with the restore prompt ahead of it; a new goal goes alone and the messages left meanwhile follow it.
- Fixed: in the same case, a slash command sent first (such as `/compact`) went in joined to the restore prompt, so the agent read it as words and did not run it. The command now goes alone, and the messages left for the lead go in when you hand the session back. Janus's own words to the lead while you hold it no longer start a turn either; they wait for the hand-back.
- Fixed: a message sent to the lead while its agent was starting (a few seconds for a real agent, and every time Janus brings a run back) never reached the session that opened. It now goes in as soon as the session is open.
- Fixed: a new goal for an interrupted run whose lead you held before a restart could reopen the lead as still held by you, so you had to hand it back again. The goal is now left before the lead reopens, and the lead gets it handed back as it opens; the same holds for `/goal …` typed into the lead's composer.
- Fixed: a message you sent while a turn you took over (or stopped) was still running waited for you to hand the session back, and once the turn ended the session still waited for your message. It now goes in as soon as the turn ends, and can be taken back until then.
- Fixed: after the steward's wiki synced, the wiki page's "last pushed" and "last fetched" times could stay on an earlier minute until something else in the steward changed. They now update once the minute moves.
- Fixed: when the steward tidied its wiki and the model skipped several names written together (separated by commas or semicolons), the log recorded them as one name and did not deduplicate it. They are now split and deduplicated first.
- Fixed: while an agent thought and worked in turn, the conversation could jump back a little: a record and the live preview it replaces were drawn together, and the content shrank when the next read took the preview away. A preview now gives way in the same redraw as its record.
- Fixed: double-clicking a large picture while a ⌘+ zoom was still animating zoomed further in instead of back to the whole picture. A double-click now goes by where the zoom is going.
- Fixed: closing a digital employee editor and opening another right away could leave the new one without the word on whether the employee may lead. Each editor now clears only its own.
- Stability: several intermittent test failures were tracked down and fixed (a flow test's service restart now stops chat and Loop agents too, the lead takes its seat before a flow test submits its orchestration, and the real smoke test's goal says to look for the test conventions in janus-skills).
- Tests: the `chats` and `sessions` scenarios check what each level shows, pictured in light and dark; `about-you` and `long-chats` check the system layer and a command's output at the Detail level; a new unit test checks that words along the way are clearly dimmer than the reply in dark mode; the takeover, restart, message and new-goal fixes come with flow tests.
- Development: building and testing write far less to disk. `just diskio` measures what a command writes; cargo run from scripts no longer recompiles against the terminal's cargo because of variables xcrun adds (896 MiB down to 1 MiB per switch); test databases no longer wait for the disk (`just test` writes 1.27 GiB instead of 1.86 GiB and takes 64 s instead of 103 s); the web client is rebuilt only when it changed. A full `just e2e` writes about 2.4 GiB instead of 6.7 GiB.
- Development: CI and releases run only on the maintainer's own runner, with no GitHub-hosted machines; pull requests, Dependabot's included, run no CI.
- Cleanup: a run's output committed into the repository by mistake (`outputs/`) is removed.

## 2026.12.19

- 修复：深色模式下，会话里进行中的文字（「正在工作 · 24 秒 · 运行 2 条命令」、正在运行的命令）显示成黑色，几乎看不清。现在和其他文字一样是浅色，扫过的光是白色；应用运行中切换系统外观也会跟着换色。
- 测试：新增单测，核对扫光文字在深色外观下是浅色、浅色外观下是深色。

- Fixed: in dark mode, text in progress in a session ("Working · 24s · Ran 2 commands", a command still running) showed in black and was hard to read. It is now light like the rest of the text, with a white sweep, and follows the system appearance when it changes while the app runs.
- Tests: a new unit test checks that the sweeping text is light in the dark appearance and dark in the light one.

## 2026.12.18.2

- 修复：Claude Code 的对话和任务里不再出现没换模式的「模式切换为 …」。Claude Code 每轮开头都报一次当前模式，包括 Janus 打开会话时设好的那个，有时连报两次，Janus 以前每次都记成一行，一个对话开头就会连着两行「模式切换为 Bypass permissions」。现在报来的模式和会话当前的模式相同时不记录，以前记下的这类行也不再显示；Agent 真的换了模式、你自己切换模式时照常显示。
- 测试：`sessions` 场景让替身 Agent 先连报两次当前模式再切换，核对只记下、只显示真切换的那一行。

- Fixed: Claude Code chats and runs no longer show "Mode switched to …" when the mode did not change. Claude Code reports its current mode at the start of every turn, the one Janus set when the session opened included, sometimes twice in a row, and Janus recorded each report as a line, so a chat could open with two "Mode switched to Bypass permissions" lines. A report of the mode the session already runs in is no longer recorded, and such lines recorded before are no longer shown; a real switch by the agent and your own switches show as before.
- Tests: in the `sessions` scenario the fake agent reports its current mode twice before switching, and only the real switch is recorded and shown.

## 更早的版本 / Earlier versions

2026.12.18 及以前的版本加起来做了这些，后来去掉的不列。逐版的变化见 [12 月](docs/changelog/CHANGELOG-2026-12.md)和 [11 月](docs/changelog/CHANGELOG-2026-11.md)的归档。

- **团队任务**：负责人把目标拆成带验收标准的子任务，派给协作者并行做，最后交付结果。在 Git 仓库里用副本改，交付时合回你的分支，冲突由负责人解决；没提交的改动可以选带不带上。任务能暂停、接管、插话、返工，服务重启后从断的地方继续；重开一次仍没有进展就停下等你。
- **对话**：和一个数字员工或 Agent 直接聊，可以在自己的文件夹里做，随时换模型、权限和思考级别，发出去的消息能撤回再改。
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

What 2026.12.18 and the versions before it added up to, leaving out what was later removed. The notes of each version are in the archives for [December](docs/changelog/CHANGELOG-2026-12.md) and [November](docs/changelog/CHANGELOG-2026-11.md).

- **Team tasks**: a lead splits the goal into subtasks with acceptance criteria and hands them to collaborators who work in parallel, and the result is delivered. In a Git repository the work happens in a copy and is merged back into your branch on delivery, with conflicts settled by the lead; you choose whether uncommitted changes come along. A task can be paused, taken over, steered and sent back, goes on where it broke off after a restart, and stops to wait for you when a second start gets nowhere.
- **Chats**: talk directly to one digital employee or agent, in a folder of your own if you like; change its model, permissions and thinking level at any time, and take back a sent message to edit it.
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
