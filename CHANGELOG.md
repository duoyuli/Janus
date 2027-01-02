# 更新记录 / Changelog

Janus 的版本按日期命名，新版本写在最上面，每节列出这一版的变化：用户能看到的变化，以及缺陷修复、性能优化和稳定性改进（包括内部的），先中文后英文。这里只留最近 10 个版本，更早的合成最后一节，逐版的原文在 [docs/changelog/](docs/changelog/)。怎样写、怎样发布见 [CI 与发布](docs/operations/20261101-ci_release.md#release)。

Janus versions are named by date, newest first. Each section lists the changes of that version: what people can see, and bug fixes, performance and stability improvements (internal ones included), in Chinese and then in English. Only the latest 10 versions are here; the earlier ones are summed up in the last section, and their own notes are in [docs/changelog/](docs/changelog/). How to write a section and release it is in [CI and releases](docs/operations/20261101-ci_release.md#release).

## 2027.01.03

**Mac**

- 修复：点开「自动更新 · 稳定版」这样的弹窗，里面的开关一打开就被选中，外面套着一个方框，用鼠标点开关也会出现。现在只有在「系统设置 › 键盘」里打开了「键盘导航」才会选中：按 Tab 走到开关，按空格切换，框贴着开关的形状。按钮、菜单和选择列表的框也贴着各自的圆角。
- 修复：刚打开任务或对话、内容还没出来时就换界面语言，页面上的文字可能停在原来的语言，要等有新内容才变。

**Mac 和 Windows**

- 修复：Claude Code 在会询问的权限模式下，到资源库里找工具（find_tools）也会来问一次。它只是查有哪些工具，现在不再问；真正调用你的工具时照旧问。
- 安全修复：在会询问的权限模式下，Agent 请求运行命令或调用你的工具时，如果在内容里写上 Janus 自己工具的名字，Janus 会不问你就同意。OpenCode 的命令、Claude Code 和 Antigravity 调用你的 MCP 工具时会这样，从 2026.12.11.3 起就有。现在 Janus 不再看这些内容，照常来问你。

**Mac**

- Fixed: in a panel such as the one behind “Automatic Updates · Stable”, the switch was picked as soon as the panel opened, with a square frame around it, and clicking it did the same. Now it is picked only with Keyboard navigation turned on in System Settings › Keyboard: Tab gets to the switch, the space bar turns it, and the frame follows its shape. The frames of buttons, menus and lists to choose from follow their rounded corners too.
- Fixed: when you changed the language just after opening a task or a chat, before it had loaded, the page could stay in the old language until something new came in.

**Mac and Windows**

- Fixed: in a permission mode that asks, Claude Code also asked before looking up tools in your library (find_tools). That only finds out which tools there are, so it no longer asks; calling one of your tools still does.
- Security: in a permission mode that asks, when an agent asked to run a command or call one of your tools and put the name of one of Janus's own tools in what it passed along, Janus agreed without asking you. This could happen with OpenCode's commands, and with Claude Code and Antigravity calling your MCP tools, since 2026.12.11.3. Janus no longer goes by any of that and asks you as usual.

## 2027.01.02

**Mac**

- 改进：在别的设备上看 Artifact 不再有开关，一直可以用。以前关掉过「在别的设备上看 Artifact」的，更新后会重新打开：局域网和 Tailscale 里的设备拿到链接就能看，不能评论，也碰不到 Janus 的其他内容。应用里不能再关掉。不想让别的设备连到这台 Mac，可以打开 macOS 的防火墙，在「系统设置 › 网络 › 防火墙 › 选项」里把 janus-server 设为阻止传入连接；列表里没有它时，用「+」加上 Janus.app 里的 Contents/MacOS/janus-server。
- 修复：换界面语言后，有些文字还是原来的语言，比如「设置 › 通用」里的时区和新对话页上写着在哪里改的那一行，要重新打开页面或 Janus 才变。现在都当场换过来。
- 修复：「设置 › 管家」等页面上下滑动时发涩、不跟手。滑动的每一步，应用都把整个窗口（包括设置下面的对话）重新核对一遍，窗口里的内容越多越慢；现在只处理正在滑动的页面。
- 修复：「看改动」滑动卡顿，打开和关闭也慢。现在改动再多，滑动都一样快。写评论、复制一行和键盘的用法不变。

**Mac 和 Windows**

- 新功能：「设置 › 通用」里有「快捷键」一段，点开「全部快捷键」能查到应用里的每个快捷键和什么时候能用；「发送消息」也移到这里。
- 改进：「设置 › 关于」并进了「设置 › 通用」。最上面一行是版本和更新，点「自动更新 · 稳定版」改自动更新和更新渠道；下面依次是偏好、快捷键和帮助，新手引导、开始使用清单和反馈问题都在帮助里。
- 改进：管家连接 Telegram 时，不扫码、直接搜到机器人点「开始」或发消息，它会回一句怎样连接：用电脑上的 Janus 里显示的二维码或链接打开对话，再点「开始」。代码过期了也一样。以前它没有反应，像是坏了。
- 修复：在应用里问管家，还没答完 Janus 就退出或崩溃了，那句话会一直没有回答。现在重新打开后它接着答，和从微信、Telegram、飞书里问的一样：只再答一次，等了超过一天的不答，不答的写明「没回答」。
- 修复：管家答到一半中断时，已经做了的事（运行过的命令、派出的活、改过的 Wiki）会写在对话里，它接着答时知道这些做过，不会再做一遍。以前从聊天应用里问的、重启后接着答时可能重做。
- 修复：管家没答上来时，你的话留在对话里，又回到输入框，容易发两遍。现在只留在对话里，下面写明没有回答；没发给管家的才放回输入框。
- 改进：到了写每日简报的时间，上一份以来没有新情况时，管家不再硬写一份，也不发到聊天应用，简报页上写着「今天 09:00 看过了，没有新情况」。跟进有变化或快到期，Wiki 有改动，任务、对话、值班有结果，有新的事等你处理，今天有日程或提醒，都照常写。你点「现在写一份」时总会写。
- 改进：每日简报现在也会看今天的日程和提醒、上一份以来有了结果的任务、对话和值班，以及新出现的等你处理的事。
- 修复：管家写每日简报的那几分钟里有了结果的任务、新记的跟进等，以前哪份简报里都没有。现在会写进下一份。
- 改进：管家替你交给 Agent 的活，每答完一轮写回对话时，标题下面多一行 Janus 从 Git 看到的：这一轮期间变了几个文件、多了几个提交，在副本里做的还有几个文件没进你的分支。Agent 说做完了却什么都没改，一眼看得出。在你的文件夹里直接做时不说是谁改的，因为你可能也在改；不是 Git 仓库的没有这一行。
- 改进：Agent 用到资源库时经过的两个入口改了名：转接你添加的 MCP 的 janus-tools 改为 janus-mcp-router，列出 Skill 的 janus-skills 改为 janus-skill-router。以前的名字容易和 Janus 自带的工具（janus）弄混，现在看名字就知道各管什么。升级前的任务和对话接着用，Skill 所在的文件夹也换成新名字；有的 Agent（例如 OpenCode）还记着旧位置，第一次再读 Skill 的文件时可能先找不到，会自己找到新的。你在 Agent 里对旧名字点过「以后都允许」的，改名后会再问一次。
- 数据版本升到 181。升级前照常自动备份。

**Mac**

- Improved: viewing Artifacts on other devices no longer has a switch and always works. If you had turned "View Artifacts on Other Devices" off, it is on again after this update: devices on your local network or Tailscale can open an Artifact with its link; they can't comment or reach anything else in Janus. It can't be turned off in the app. To keep other devices from connecting to this Mac, turn on the macOS firewall and, in System Settings > Network > Firewall > Options, set janus-server to block incoming connections; if it isn't listed, add Contents/MacOS/janus-server inside Janus.app with the + button.
- Fixed: after you changed the interface language, some text stayed in the old one until you reopened the page or Janus, such as the time zone in Settings › General and the line on the new chat page that says where changes are made. It all switches right away now.
- Fixed: scrolling Settings › Steward and other pages felt sticky. At every step of a scroll the app went over the whole window again, the chat under the settings included, and the more the window held, the slower it got. It now deals only with the page being scrolled.
- Fixed: scrolling through changes stuttered, and opening and closing them was slow. They now scroll as fast however many there are. Commenting on a line, copying it and the keyboard work as before.

**Mac and Windows**

- New: Settings › General has a Keyboard Shortcuts part. Open All Shortcuts to look up every shortcut in the app and when it works; Send Messages has moved there too.
- Improved: Settings › About is now part of Settings › General. The version and updates are in one row at the top; press "Automatic Updates · Stable" to change automatic updates and the update channel. Preferences, Keyboard Shortcuts and Help follow; the guide, the Get Started checklist and Report a Problem are all in Help.
- Improved: while the steward is being connected to Telegram, finding the bot by search and pressing Start or writing to it, without the code, now gets a reply on how to connect: open the chat with the code or link shown in Janus on your computer, then press Start. So does a code that has expired. Before, the bot said nothing and seemed broken.
- Fixed: when Janus quit or crashed before the steward had answered what you asked in the app, that message never got an answer. Now the steward goes on once Janus is open again, as it does for messages from WeChat, Telegram and Feishu: it tries once more, leaves messages that have waited over a day, and marks the ones it won't answer "Not answered".
- Fixed: when the steward is cut off partway through an answer, what it had already done (commands it ran, work it handed out, wiki pages it changed) is written in the conversation, and it knows not to do those things again when it goes on. Before, it could repeat them for messages from chat apps after a restart.
- Fixed: when the steward couldn't answer, your message stayed in the conversation and also went back into the box, so it was easy to send twice. Now it stays in the conversation only, marked as not answered; only a message that never reached the steward goes back into the box.
- Improved: when the daily brief is due and nothing is new since the last one, the steward no longer writes one just to fill the day, and nothing goes to your chat app; Briefs says "Looked today at 09:00: nothing new". It still writes when a follow-up changed or is due soon, the wiki changed, a task, chat or Loop came to something, something new waits for you, or you have events or reminders today. Write One Now always writes one.
- Improved: the daily brief now also looks at today's events and reminders, the tasks, chats and Loops that came to something since the last one, and what newly waits for you.
- Fixed: what came in during the minutes the steward was writing the daily brief, such as a task that finished or a follow-up it noted, was in no brief at all. It is now in the next one.
- Improved: when an Agent the steward handed work to ends a turn, what it said comes back to the conversation with a line under the heading that says what Janus saw in Git: how many files changed during that turn, how many commits were added and, for work done in a copy, how many files have not reached your branch. An Agent that says it is done without changing anything is easy to spot. For work done right in your folder it doesn't say who made the changes, since you may have been editing too; outside a Git repository there is no such line.
- Improved: the two entries agents go through to use your library have new names: janus-tools, which connects to the MCP servers you added, is now janus-mcp-router, and janus-skills, which lists your skills, is now janus-skill-router. The old names were easy to mistake for Janus's own tools (janus); the new ones say what each is for. Tasks and conversations from before the update go on, and the folder their skills are in takes the new name too; some agents, such as OpenCode, still remember the old place, so the first time they read a skill's file again they may miss it, then find the new one themselves. If you told an agent to always allow one of the old names, it will ask once more.
- The data version is now 181. A backup is made before the upgrade, as always.

## 2027.01.01

**Mac 和 Windows**

- 新功能：对话里可以先让 Agent 出计划，你同意了再动手。在输入框里的选项中选计划模式；计划写好后全文显示在对话里，你可以同意、写下要改什么让它改，或者不做。会这样交计划的是 Claude Code、Codex 和 Grok；OpenCode 和 Antigravity 把计划写在回复里，你接着说就行；Pi 没有计划模式。OpenCode 在计划模式里只拦编辑文件的工具，不拦 Shell 命令，仍可能改到文件，选它时会写明。团队任务和值班里没有计划模式。
- 新功能：Agent 自己派出的子 Agent 看得见了。每个占一行，写着在做什么、用时和结果，点开看全过程；要审批时写明是哪一个在要。对话、团队任务和值班里都有。Antigravity 只显示派出过，看不到过程和结果；Pi 没有子 Agent。
- 新功能：管家能连 Telegram 和飞书（Lark），在手机上和它说话、发图片，要批准的、要选的、写好的草稿点按钮就行。你们说的话会经过对方的服务器：Telegram 里和机器人的对话不是端到端加密的；用公司的飞书账号时，公司的管理员也可能看得到。这两个渠道只用模拟的服务测过，还没有用真实账号试过，遇到问题请提 issue。
- 新功能：连接在「设置 › 管家 › 聊天渠道」。Telegram：在 @BotFather 那里建一个机器人，粘贴它的令牌，用手机扫码打开和它的对话、点「开始」，再回到 Janus 确认是你的账号。飞书或 Lark：用手机扫码创建一个只属于你的机器人，或者填已有应用的 App ID 和 App Secret；公司的账号可能要管理员允许。连了几个时，可以选主动提醒发到哪一个。已经连着的微信不用重连。
- 新功能：你自己开的对话里，Agent 可以让命令在后台运行，比如开发服务器或很长的测试，这一轮先结束，你们接着聊。输入框上方写着有几个在运行，点开看最近的输出。Claude Code、Codex 和 Grok 的能单独停下，OpenCode 的不能；Antigravity 仍会等命令跑完才结束这一轮；Pi 不支持。停止这一轮不会停下它们，对话的会话关闭或 Janus 退出时才一起结束。
- 新功能：回复里的代码按语言上色，Mermaid 直接画成图。图可以切到源码，点开能看大图；画不出来时显示源码。
- 新功能：排队的消息写着什么时候送出，旁边可以「立即发送」「编辑」「删除」。「立即发送」先插进正在进行的这一轮，插不进去就打断它。
- 新功能：新对话还没开始时，也能用 @ 引用项目里的文件。@ 可以紧跟在中文后面，文件名可以带空格，项目不是 Git 仓库也行。对话在副本里进行、副本里又没有这个文件时，引用你文件夹里的原文件，列表里会注明。
- 改进：对话里进行中的一轮展开显示，答完收成一行，中途停下的不收。改文件直接显示带行号的改动；命令和输出分开写，显示最后 16 行，写明用时，失败的写退出码。团队任务和值班里，一轮仍是一行。
- 改进：在对话和值班里撤回消息后，Claude Code、Codex、Grok 和 Antigravity 会真的忘掉它，之前的内容都在。Pi 和 OpenCode 做不到，由 Janus 在你的下一条消息里告诉它撤回了什么。Agent 为这条消息改过的文件不会还原，消息下面会写明。
- 改进：重开旧对话更快。Agent 那边的会话已经没了时，会换一个新会话，带上最近的对话，并写明原因；以前大多悄悄就换了。
- 改进：Agent 等你审批时，会话照常显示它的进展；同时来的几个审批都看得到，先答哪个都行。管家发到手机上的审批也写全了：谁在要、什么命令、改什么。
- 改进：Token 用量边做边更新，Claude Code 压缩上下文用掉的也算进去；OpenCode 要等一轮结束才有，Pi 不报。Agent 压缩上下文时，会话里有一条线写明；Antigravity 和 Pi 不报告压缩，所以没有。
- 改进：指针移到回复上，显示时间和「复制」。
- 改进：能当负责人的只有 Codex 和 Claude Code，Grok 仍然可以做协作者、对话和值班。更新后，绑着 Grok 的数字员工不再带「可以担任负责人」。由 Grok 带队的预设还在，用到时写明可以换成谁，你点「设为负责人」才换。由它带队、还没做完的任务会停下来并写明原因，改过的文件和记录都留着，要接着做就换负责人重新发起。
- 修复：登录失效、超时或会话被占用时，对话会丢掉之前的内容。现在保留原来的会话并写明原因，处理好后再发一条消息就能接着聊。
- 修复：拒绝 Codex 的请求后，对话被记成失败。现在它停下来等你的消息。
- 修复：重开对话后，思考和正文的先后可能颠倒。
- 修复：Pi 忙的时候，输入框说消息会插入正在进行的这一轮，其实要等这一轮结束才发送。现在照实写。
- 修复：编辑文件失败时，仍显示「改了 1 个文件」。现在只算真正改到的，并写明失败的原因。
- 数据版本升到 179。升级前照常自动备份。

**Mac and Windows**

- New: in a chat, have the agent write a plan first and start only once you approve it. Pick the plan mode among the options in the message box. The plan is shown whole in the chat, and you can approve it, write what to change, or drop it. Claude Code, Codex and Grok hand over a plan this way; OpenCode and Antigravity write it in their reply, and you just answer; Pi has no plan mode. In its plan mode OpenCode holds back only its edit tools, not shell commands, so it may still change files; Janus says so when you pick it. Team tasks and Loops have no plan mode.
- New: you can see the subagents an agent starts by itself. Each has a line with what it is doing, how long it took and how it ended; open it to see everything it did. When one needs your approval, the request says which. They show in chats, team tasks and Loops. Antigravity only shows that one was started, not what it did or how it ended; Pi has no subagents.
- New: the steward can be reached on Telegram and Feishu (Lark). Talk to it and send pictures from your phone; approve, choose and dispatch drafts with a button. What you both say goes through their servers: chats with a Telegram bot are not end-to-end encrypted, and with a company's Feishu account its admins may be able to read them. Both have only been tested against simulated services, not with a real account yet; please open an issue if something goes wrong.
- New: connect them in Settings › Steward › Chat apps. Telegram: create a bot with @BotFather, paste its token, scan the code with your phone to open the chat with it, press Start, then confirm in Janus that the account is yours. Feishu or Lark: scan a code with your phone to create a bot of your own, or fill in the App ID and App Secret of an app you have; a company account may need an admin's approval. With several connected, you can pick which one gets reminders. WeChat stays connected if it was.
- New: in chats you start yourself, an agent can leave commands running in the background, such as a dev server or a long test, so its turn ends and you can go on talking. Above the message box you see how many are running; open it for their latest output. Those of Claude Code, Codex and Grok can be stopped one by one, OpenCode's cannot; Antigravity still ends its turn only when its commands are done; Pi does not support it. Stopping a turn leaves them running; they end when the chat's session closes or Janus quits.
- New: code in replies is colored by language, and Mermaid is drawn as a diagram. Switch a diagram to its source, or click it to see it large; if it cannot be drawn, the source is shown.
- New: a queued message says when it will be sent, with Send now, Edit and Delete beside it. Send now puts it into the turn in progress, or interrupts the turn if that is not possible.
- New: refer to a project's files with @ before a new chat has started, too. @ works right after Chinese text, with names that have spaces, and in projects that are not Git repositories. When a chat works in a copy that doesn't have the file, it refers to the one in your own folder, and the list says so.
- Improved: in a chat, the turn in progress is shown in full and folds to one line once it is answered; one that was cut short stays open. File changes show right there with line numbers. A command and its output are shown apart, with the last 16 lines, how long it took and, if it failed, its exit code. In team tasks and Loops a turn is still one line.
- Improved: when you take back a message in a chat or a Loop, Claude Code, Codex, Grok and Antigravity really forget it and keep everything before it. Pi and OpenCode cannot, so Janus tells them with your next message what was taken back. Files the agent changed for that message are not restored, and the message says so.
- Improved: going back to an earlier chat is faster. If the agent no longer has its session, a new one takes over with the recent conversation, and the chat says so and why; before, this mostly happened without a word.
- Improved: while an agent waits for your approval, its session keeps showing what it does. Requests that come together are all shown, and you can answer them in any order. Approvals the steward sends to your phone are complete as well: who asks, which command, and what it changes.
- Improved: token usage is updated while an agent works, and includes what Claude Code uses to compact its context. OpenCode reports it only at the end of a turn, and Pi not at all. When an agent compacts its context, a line in the session says so; Antigravity and Pi don't report it, so there is none.
- Improved: move the pointer over a reply to see its time and Copy.
- Improved: only Codex and Claude Code can lead; Grok still works as a collaborator, in chats and on Loops. After the update, digital employees on Grok are no longer marked Can Be Lead. Presets led by Grok stay; when you use one, it says who can lead instead, and nobody takes over until you click Make Lead. An unfinished task led by Grok stops and says why, with its changed files and history kept; to carry on, start it again with another lead.
- Fixed: an expired sign-in, a timeout or a session in use made a chat lose what was said before. The session is now kept and the chat says why; once that is settled, your next message picks it up again.
- Fixed: a chat was marked as failed after you declined a request from Codex. It now stops and waits for your message.
- Fixed: thoughts and replies could swap places after a chat was reopened.
- Fixed: while Pi was busy, the message box said your message would join the turn in progress, though it is only sent after that turn. It now says so.
- Fixed: an edit that failed was still counted as a changed file. Only files that really changed are counted now, and a failed edit says why.
- The data version is now 179. A backup is made before the upgrade, as always.

## 2026.12.31.5

**Mac 和 Windows**

- 修复：Agent 正在干活时，发消息、停止或做别的操作，有时提示「状态已变化」，要再做一次才行。现在一次就成功。

**Mac and Windows**

- Fixed: while an agent was working, sending a message, stopping it or doing anything else sometimes said the state had changed and had to be done again. It now works the first time.

## 2026.12.31.4

**Mac**

- 修复：往上滑管家的对话时，偶尔往回跳一步。
- 修复：刚打开一段长对话或刚点「显示更早的」就往上滑时，偶尔会跳到别处。

**Mac**

- Fixed: the steward's conversation sometimes jumped back a step as you scrolled up.
- Fixed: a long conversation sometimes jumped elsewhere when you scrolled up right after opening it or showing earlier messages.

## 2026.12.31.3

**Mac 和 Windows**

- 新增：侧栏里的项目可以上下拖动排序，也可以按 ⌥↑、⌥↓（Windows 是 Alt+↑、Alt+↓）或用右键菜单里的「上移」「下移」。放错了可以撤销。其他列出项目的地方也用这个顺序。
- 新增：管家的跟进可以一次处理好几条。点「选择」，再点要处理的（按住 Shift 选一段，⌘A 或 Ctrl+A 全选），一起忽略或删除。做错了点提示里的「撤销」，或按 ⌘Z（Windows 是 Ctrl+Z）。
- 改进：跟进菜单里的「不算跟进，以后不再记」改叫「忽略」，做的事不变。

**Mac and Windows**

- New: drag projects up and down in the sidebar to reorder them, or use ⌥↑ and ⌥↓ (Alt+↑ and Alt+↓ on Windows) or Move Up and Move Down in the context menu. A move can be undone, and every other list of projects follows the same order.
- New: deal with several of the steward's follow-ups at once. Click Select, then the ones you want (hold Shift for a run, ⌘A or Ctrl+A for all), and ignore or delete them together. If that was a mistake, click Undo in the notice or press ⌘Z (Ctrl+Z on Windows).
- Improved: Not a Follow-up, Don’t Note It Again in the menu of a follow-up is now called Ignore. What it does is the same.

## 2026.12.31.2

**Mac 和 Windows**

- 改进：「接口人」改名叫「项目主控」，做的事不变。升级后原来的对话、派出去的活、值班和草稿都接得上；你给它起过名字的，还用你起的。
- 改进：管家的「例行」并进了「简报」。左边列着它定期写给你的每一份，每日简报、周报、某类 issue 的回复草稿都在一起，写着什么时候写；右边是写好的内容，可以翻以前的、暂停，也可以让它现在写一份。原来的例行都在，不用重新设。
- 改进：简报里的「Wiki 的变化」收成一行，点开再看；重复的标题去掉了。
- 改进：侧栏的层次更清楚。项目名是标题，里面的对话和任务缩进一级；主控派出的活挂在对话下面的竖线上，字小一号。有几件写在对话那一行的末尾，点它展开或收起；先列最近 10 件，点「还有几件」在原处列出其余的。
- 改进：Wiki 左侧的目录分出了层次。「我」在最上面，每一类能折叠，折叠后下次还是收着，日记默认收起；管家改过、你还没看的页名加粗，每一类写着有几页是新的。
- 改进：Wiki 页底部的说明去掉了。上次和下次什么时候归纳，写在「设置 › 管家」的「多久归纳一次」下面；归纳或同步出错，仍在 Wiki 顶部提示。
- 改进：「设置 › 关于」重新排过，分成版本、更新和帮助三块。反馈平时收着，点开才写；写了没发的会留着。
- 改进：设置里的「数字员工和团队」改名叫「团队」。
- 改进：Janus 图标的菜单（Mac 在菜单栏，Windows 在任务栏右边）只留收件箱、打开 Janus、正在干活的件数、检查更新和退出，别的都在窗口里。
- 修复：管家刚收完一个信息源时，它的卡片会闪一下「没收成」。
- 修复：和管家聊得多了以后，点开它要停几秒才进得去。
- 修复：Mac 上收起一组内容时，字会叠在一起闪一下。
- 修复：Mac 上往上翻看和管家的对话时，点草稿的「看看」没有反应。

**Mac and Windows**

- Improved: the Liaison is now called the Project Hub. What it does is the same. After the update its chats, the work it handed out, its Loops and drafts all go on, and a name you gave it stays.
- Improved: the steward's Routines are now part of Briefs. On the left is everything it writes for you regularly, the daily brief, a weekly report or draft replies to some issues, each with when it is written. On the right is what it wrote: look through earlier ones, pause it, or have one written now. The routines you had are all there, with nothing to set up again.
- Improved: what changed in the wiki takes one line in a brief, and opens when you click it. The heading that was there twice is gone.
- Improved: the sidebar shows more clearly what belongs to what. A project's name is a heading with its chats and tasks set in under it, and the work the project hub handed out hangs on a line below its chat in smaller type. The end of the chat's row says how many there are; click that to show or hide them. The latest ten come first, and the rest are listed right there when you ask for them.
- Improved: the list of pages in the wiki has levels too. Me is at the top, and every kind of page can be folded and stays that way, with the journal folded to start with. Pages the Steward changed and you haven't seen are in bold, and each kind says how many are new.
- Improved: the notes at the bottom of the wiki are gone. When the Steward last went over what came in, and when it will next, is under how often it does so in Settings › Steward. If that or syncing fails, the top of the wiki still says so.
- Improved: Settings › About is laid out anew in three parts: the version, updates and help. The feedback box stays closed until you open it, and keeps what you wrote but didn't send.
- Improved: People & Teams in Settings is now called Team.
- Improved: the menu of the Janus icon (in the menu bar on a Mac, at the right of the taskbar on Windows) only has the inbox, Open Janus, how many things are at work, checking for updates and quitting. Everything else is in the window.
- Fixed: the card of a source could show for a moment that collecting failed, right after it had gone well.
- Fixed: with a long conversation, the steward took seconds to open.
- Fixed: on a Mac, folding a group drew its rows over the ones below for a moment.
- Fixed: on a Mac, Review on a draft did nothing while you were reading further up in the conversation with the steward.

## 2026.12.31.1

**Mac 和 Windows**

- 新功能：Artifact 的评论有来有回。在页面上点一处、框一块，或者对整个页面写，可以立刻发，也可以攒着一起发；Agent 在每条下面回答，改好的能标为已解决，你再回复就重新打开。哪条在等、正在处理、没处理成，页面上都写着；没处理成或没得到回答的，可以再发一次。
- 新功能：Artifact 页面占满整个窗口，操作都在右下角的工具条里，挡住内容时可以收起；评论在右侧的抽屉里，能搜索，也能翻看已解决的和其他版本的。
- 新功能：在工具条的「更多」里，可以切换浅色和深色、换窗口宽度看效果、看源代码、逐行对比两个版本、在页面里查找、打印，也可以导出 HTML 或 ZIP。
- 新功能：图表、流程图、公式、代码高亮等常用的库随 Janus 带着，用它们做的页面不联网也能显示；导出时一起带走，断网也能打开。以前发布的页面不变。
- 新功能：Agent 写页面时有指南可以查，也可以从报告、幻灯片、看板、对比、图解和表单的模板起步。发布后，Janus 把检查出的问题告诉它，例如缺了图片、标签没有闭合，由它改好再发一版。
- 改进：评论存在 Janus 里，在这台电脑上换个浏览器也看得到；删除任务或对话时一起删掉。升级前写了没发的，用原来的浏览器打开那个页面时会自动搬过来。
- 改进：Agent 发布新版时，正开着的最新一版在原地更新，不再另开标签页；滚动到的位置、没写完的评论和填了一半的表单都留着。你在看旧版时不会跳走，只提示有新版。
- 修复：Agent 忙的时候，应用里的变化越来越晚才显示，刚发布的页面有时要过半分钟才打开。
- 修复：管家用的网络组件 ws 升到 8.23.4，补上几个漏洞：它连接的服务器如果有恶意，可能让管家卡死或占满内存。

**Windows**

- 修复：Agent 发布页面后，浏览器没有自动打开，要自己点卡片上的按钮。现在和 Mac 版一样自动打开。

**Mac and Windows**

- New: comments on an Artifact get answers. Click a spot, drag out an area or write about the whole page, and send each comment right away or several together. The agent answers under each one and can mark it as resolved; reply, and it is open again. The page shows which comments are waiting, being worked on or could not be done, and you can send again one that failed or got no answer.
- New: an Artifact's page fills the whole window. Everything you can do with it is in a small bar at the bottom right, which you can hide when it is in the way. Comments are in a drawer on the right, where you can search them and look through the resolved ones and those of other versions.
- New: under More in the bar, switch between light and dark, try the page at other window widths, view its source, compare two versions line by line, find words in the page, print it, or export it as HTML or a ZIP.
- New: common libraries for charts, diagrams, formulas and code highlighting come with Janus, so pages made with them show without a network. They go along when you export a page, which then opens offline too. Pages published before stay as they are.
- New: agents have a guide to writing pages, and templates to start from: a report, slides, a dashboard, a comparison, a diagram and a form. After a page is published, Janus tells the agent what it found wrong, such as a missing picture or a tag that is not closed, so that it can publish a corrected version.
- Improved: comments are kept in Janus, so you see them in any browser on this computer; they are deleted together with the task or chat. Comments you wrote before the update and did not send are brought over when you open the page in the browser you wrote them in.
- Improved: when an agent publishes a new version, the newest version you have open is updated in place instead of opening another tab. Your place on the page, a comment you are writing and a half-filled form all stay. If you are looking at an older version, it stays, and only says that there is a newer one.
- Fixed: while agents were busy, changes showed up in the app later and later, and a page just published sometimes took half a minute to open.
- Fixed: ws, a network component the steward uses, is now 8.23.4, which closes several holes: a malicious server it connects to could hang the steward or use up memory.

**Windows**

- Fixed: the browser did not open when an agent published a page, and you had to press the button on its card. It now opens by itself, as in the Mac version.

## 2026.12.31

**Mac 和 Windows**

- 改进：Agent 之间的每一步协作，在对话里都写得清：谁派的、谁问的、谁批准的、谁停下的、为什么。管家看了几次进展、什么没做成，也写在它的回答下面；值班派出去的活交回来时，在值班的对话里各有一行。
- 改进：命令等批准时写「要运行 …，等谁审批」，不再写成正在运行。被拒绝的写「没有运行 …」，也不算运行过。
- 改进：提问和审批只有一张卡片，转给别人后只留最新的一张，不再在几处重复。还在等接口人或负责人决定的，不催你；轮到你了才停在输入框上方。
- 改进：管家替你转达的话写明是管家说的，你的原话另起一段。以前的对话更新后也会改过来。
- 改进：一轮很长时，页底也写着正在做什么，不用翻回开头。
- 改进：协作者自己的对话里，能看到它依赖的子任务正在返工，或结论改了。
- 改进：团队任务里只在等负责人的，不再用红色；红色只留给等你处理的。用量里等你和等负责人的时间也分开算。
- 修复：命令批准以后，卡片上的命令少了星号和下划线，例如 `*_old*.csv` 写成 `_old.csv`。批准时看到的、实际运行的一直是对的。
- 修复：管家停掉一个 Agent 后，又把它停下之前的半句话当成回复发给你，也发到微信。
- 修复：换人重做以后，之前的开工和结果改写成新的人。现在仍写当时的人。
- 修复：做完的一轮又变回「正在工作」，或用时突然变短。
- 修复：没做成的事被后来别的成功盖住，看不出来。
- 修复：Agent 自己收回的提问，写成是你回复了。更新前的记录不变。
- 修复：对话里露出工具名、内部编号和 Janus 写给 Agent 的说明。
- 修复：值班或对话删掉以后，它派出的活开头写成是你说的。
- 修复：中文名字旁边多出空格、英文名字旁边缺空格，以及几处不通顺的英文。
- 数据版本升到 172。升级前照常自动备份。

**Mac and Windows**

- Improved: a conversation now says each step agents take together: who handed the work out, who asked, who approved, who stopped it and why. Under the steward's answers you see how often it checked progress and what it could not do, and work a Loop handed out comes back as a line each in the Loop's conversation.
- Improved: a command waiting for approval says so, and who it waits for, instead of looking as if it were running. A command that was refused reads "Did not run" and no longer counts as run.
- Improved: a question or an approval has one card. When it is passed on, only the newest stays, and it is no longer repeated in several places. While the liaison or the lead is still deciding, you are not asked; it stops above the message box once it is yours to answer.
- Improved: what the steward passes on for you is shown as the steward's, with your own words set apart. Earlier conversations change too after the update.
- Improved: in a long turn, the end of the page also says what is going on, so you don't have to scroll back up.
- Improved: a collaborator's own conversation shows when a subtask it builds on is being redone or its conclusion was revised.
- Improved: in a team task, what only waits for the lead is no longer red. Red is kept for what waits for you. The usage panel also counts the time spent waiting for you and for the lead apart.
- Fixed: once a command was approved, its card lost asterisks and underscores, so `*_old*.csv` read `_old.csv`. What you saw when approving, and what ran, was always right.
- Fixed: after the steward stopped an agent, it sent you the half sentence from before the stop as a reply, on WeChat too.
- Fixed: when a subtask was given to someone else, its earlier starts and results changed to the new name. They now keep who it was then.
- Fixed: a finished turn went back to "Working", or its time suddenly got shorter.
- Fixed: something that could not be done was hidden when something else later succeeded.
- Fixed: a question the agent took back itself said that you had replied. Records from before the update stay as they are.
- Fixed: conversations showed tool names, internal ids and Janus's notes to agents.
- Fixed: once a Loop or a chat was deleted, the work it had handed out opened with its words as if you had said them.
- Fixed: extra spaces beside Chinese names, missing ones beside English names, and some English that read badly.
- The data version is now 172. A backup is made before the upgrade, as always.

## 2026.12.30.1

**Mac 和 Windows**

- 新功能：在管家里点名 Codex 或某个团队，它就直接开工，不再经过接口人；没点名的照旧交给接口人。结果送回管家，要补充、返工、停下或合并，跟管家说就行。
- 新功能：管家派出去的事有问题要问你时，在管家的对话里点选项就能回答。
- 新功能：对话里看得清 Agent 之间怎样协作：派给了谁、问了谁、谁答的、改动进了哪个分支、怎么撤回。任务名都能点开。
- 改进：值班就是按时间表醒来的接口人。它自己派活、核对，一个 Agent 做的小改动核对过就能合进本机分支，并告诉你怎么撤回；拿不准的来问你。值班都用接口人的 Agent，接口人用不了时，值班会停下，并写明原因。
- 改进：值班不用再选谁来值班、交给谁。原来指定了交给某个人、预设或团队的，更新后由接口人判断交给谁；想固定，在提示里写明。只想听汇报，也写在提示里，原来选了「只告诉我」的，提示末尾已经加上这句。
- 改进：派出去的活要审批时，先由接口人、值班或负责人决定，没决定的才来问你。想每条命令都自己批的，自己开对话去做。
- 改进：有遗留问题的结果，你在那个任务里说合并，负责人就把它合进本机分支，并告诉你怎么撤回。
- 改进：任务失败或中断后，说一句话就能接着做。
- 修复：管家或值班派出的团队任务，交付后又在返工时，在任务页点「停止」现在能停下这一轮，之前交付的结果保留。
- 修复：Agent 要批准时给出两个都叫「始终允许」的选项，现在标明各自是哪一个。用文字回答对得上不止一个时，不会替你选，会请你说清楚。
- 修复：任务交付后你接着跟负责人说话，这一轮出错、额度用完或被 Janus 重启打断时，现在写明原因，再说一句就接着做。派活的接口人、值班和管家也会收到，不会一直等着。管家直接派给 Agent 的活也一样，做到一半出错、额度用完或被重启打断时，管家的对话里会写明原因和怎么接着做。
- 数据版本升到 169。升级前照常自动备份。

**Mac and Windows**

- New: name Codex or a team when you talk to the steward, and it starts right away without going through the liaison. Work you name nobody for still goes to the liaison. The result comes back to the steward; to add something, have it redone, stop it or merge it, tell the steward.
- New: when something the steward handed out has a question for you, answer it by clicking an option in your conversation with the steward.
- New: a conversation now shows how agents work together: who was given what, who was asked, who answered, which branch the changes went into and how to undo that. Every task name opens the task.
- Improved: a Loop is now the liaison waking up on a schedule. It hands out work and checks it, and can merge a small change made by one agent into your local branch once checked, telling you how to undo it; when unsure, it asks you. All Loops use the liaison's agent, and when the liaison can't work, they stop and say why.
- Improved: a Loop no longer asks who keeps watch or who gets the work. If yours named a person, a preset or a team, the liaison decides who gets the work after the update; to keep it fixed, say so in the prompt. To only hear about things, say that in the prompt too; Loops that were set to only tell you now have that line at the end of theirs.
- Improved: when work that was handed out needs an approval, the liaison, the Loop or the lead decides first, and only what they leave undecided comes to you. To approve every command yourself, do the work in a chat you open.
- Improved: when a result has something unresolved, say in that task to merge it, and the lead merges it into your local branch and tells you how to undo that.
- Improved: after a task fails or is interrupted, one message gets it going again.
- Fixed: when a team task handed out by the steward or a Loop is being redone after delivery, Stop on the task's page now stops that round. What was delivered before is kept.
- Fixed: when an agent asks for approval with two options both called "Always allow", each now says which one it is. If an answer you type fits more than one, Janus doesn't pick for you; it asks which you mean.
- Fixed: when you keep talking to the lead after a task is delivered and that turn fails, runs out of quota or is cut off by a Janus restart, the task now says why, and one more message gets it going again. The liaison, Loop or steward that handed out the work hears of it too, instead of waiting for good. The same goes for work the steward gives straight to an agent: when it fails, runs out of quota or is cut off by a restart, your conversation with the steward says why and how to get it going again.
- The data version is now 169. A backup is made before the upgrade, as always.

## 2026.12.30

**Mac 和 Windows**

- 改进：管家把项目里的事都交给接口人，由它弄清背景，再派给 Agent 或团队；想指定谁来做，跟管家说一声，接口人会照办。不属于任何项目的事，管家开一个临时对话，交给一个 Agent。以前管家自己选人，容易把小事派给一整支团队。打开了「让管家直接开工」的项目也一样，会直接交给接口人。
- 改进：管家起草的草稿，在项目里只改目标和项目，在临时对话里还能换 Agent。接口人接不了活时，草稿上写着原因和去哪里处理。更新前还没派出的草稿会跟着改：项目里的交给接口人，临时对话里原来交给数字员工或团队的，换成一个 Agent。
- 改进：跟进页的「交给…」选了项目时，默认交给接口人，仍可以换成任何人。
- 新功能：你问起某个项目、任务或对话时，和每天写简报时，管家能读里面的内容，不管是谁开的，也不用先加「Agent 会话」信息源。问「这个项目怎样」，它把接口人、团队任务和单人对话一起说清楚。读到的内容会发给你给管家选的模型，包括 Agent 的回答和工具记录，密钥不遮。更新后管家会在对话里说明一次。你自己开的对话，它仍然只能看，不能在里面说话。
- 修复：英文任务里，子任务和整个任务的改动说明以前是中文，现在跟随任务的语言。更新前已经存下的说明不变。
- 数据版本升到 166。升级前照常自动备份。

**Mac and Windows**

- Improved: the steward now passes all work in a project to its liaison, who finds out the background and then has an agent or a team do it. To pick who does it, tell the steward, and the liaison does as you say. Work that belongs to no project goes to a temporary chat with one agent. Before, the steward picked people itself and could put a whole team on something small. Projects with "Let the steward start work directly" on work the same way: it goes straight to the liaison.
- Improved: in a draft the steward wrote, you can change the goal and the project, and for a temporary chat the agent too. When the liaison can't take work, the draft says why and where to put it right. Drafts not sent before the update change too: those in a project go to the liaison, and those for a temporary chat with a digital employee or a team go to an agent.
- Improved: "Pass On…" on the Follow-ups page goes to the liaison by default when a project is picked. You can still choose anyone.
- New: when you ask about a project, a task or a chat, and when it writes the daily brief, the steward can read what is in it, whoever started it, without the "Agent sessions" source. Ask how a project is doing, and it covers the liaison, team tasks and one-on-one chats together. What it reads goes to the model you chose for it, including agents' answers and tool records, and keys are not masked. The steward tells you this once after the update. It still only looks at chats you started and can't speak in them.
- Fixed: in an English task, the notes on what a subtask or the whole task changed were in Chinese. They now follow the task's language. Notes saved before the update stay as they are.
- The data version is now 166. A backup is made before the upgrade, as always.

## 更早的版本 / Earlier versions

2026.12.29.3 及以前的版本加起来做了这些，后来去掉的不列。逐版的变化见 [12 月](docs/changelog/CHANGELOG-2026-12.md)和 [11 月](docs/changelog/CHANGELOG-2026-11.md)的归档。

- **项目**：项目是电脑上的一个文件夹，可以选已有的、新建，或者克隆一个 Git 仓库；在里面交给一个人是对话，交给几个人是团队任务，记忆和共享资料大家共用。
- **团队任务**：负责人把目标拆成带验收标准的子任务，派给协作者并行做；交付前请没做这件事的人挑错，最多两轮，没解决的问题逐条列给你选。Git 仓库里没有没提交的内容时直接改你的文件夹，否则用副本改，没有遗留问题时合回你的分支，冲突由负责人解决；开始前和交付时都写明在哪里改。任务能暂停、接管、插话、返工、加人换人，有一条时间线看每个人在做什么，负责人和协作者也能看到彼此的子任务做到哪了；服务重启后从断的地方继续，重开一次仍没有进展就停下等你。团队预设哪个项目都能用，也可以为一次任务临时拉一支队伍。
- **对话**：和一个数字员工或 Agent 直接聊，可以在项目里，也可以开一个临时对话；随时换模型、权限和思考级别，发出去的消息能撤回再改，聊到一半能拉人进来变成团队任务。在哪里改文件和团队任务同一个规则，你说合并才合进你的分支，还有多少文件没合并看得到。对话和任务都能自己起名字。
- **项目主控**：事情多的时候只和它聊。它问清楚要做什么，派给你接入的 Agent，大活派给团队，做完核对、合并，把结果带回同一个对话；派出去的活列在对话里，随时能看、能停、能接手，有问题先问它，它定不了的再问你。
- **值班**：按时间表，或值班的 Agent 自己约的时间，醒来看一遍项目，发现要改的交给一个人或一支团队，拿不准的问你。
- **收件箱**：审批、提问、交付和被耽搁的任务都汇总到一处，可以就地回答、推迟或忽略。
- **数字员工**：默认带一支产品研发团队，名字有中英文两种，也能自己建；指令、头像和历史版本都能改，用 Markdown 文件导入导出。给任务、对话和团队预设加人时，能把整组一次加进去。招聘顾问按你的要求提议新人，调整已有的人，也能建议合并或归档。
- **项目记忆和「关于你」**：Agent 把项目里之后用得上的事记下来，定期整理，也从 Git 提交记录里学；你的做事方式和偏好带进每个会话。
- **Agent**：接入 Codex、Claude Code、Pi、OpenCode、Antigravity 和 Grok，由 Janus 下载并核对它们的程序，可以沿用本机的配置和登录，也可以在应用里登录账号，或者填 API Key、自定义 API；程序文件坏了能重新安装；显示用量、费用和剩余额度，额度用完时先问你换成谁，也可以提前定好。Codex 能看和操作这台 Mac 上的应用。
- **资源库**：Skill 和 MCP 服务器装一次，所有数字员工都能用，按需查找；来自 GitHub 的自动更新。
- **Artifact**：Agent 发布报告、图表和能点的原型，你在页面上写评论、填表单，它照着改；页面里能切换版本，也能在手机或别的电脑上看。
- **管家**：只为你工作的助理。读你选定的文件夹、Agent 会话、系统通知、日历、提醒事项、备忘录，以及 GitHub、Gmail、Notion，整理成有出处、你能改的 Wiki，可以同步到你自己的私有 Git 仓库；记下你答应过的事、到期提醒，每天写简报，你交代过的例行的事到时候写好草稿；能在所有项目里派活、推进任务，也能按方案收拾文件夹、用资源库和命令行；对话再长，也能查回早先的原话，你和 Agent 以前的会话也查得到；知道 Janus 自己好不好，登录失效、额度快用完时告诉你；可以在微信里和它说话。
- **应用**：有 Mac 和 Windows 11 两个版本，中英文界面，应用内更新和测试版渠道，新手引导、演示和「开始使用」清单，时区、开机时打开、一键反馈；终端里的 Agent 可以用 `janus` 命令替你配好 Janus。
- **安全**：接口只在本机监听并要令牌，凭据单独存放，不进数据库和日志；Agent 的配置和你自己的分开。升级数据前自动备份，数据文件夹里有一份说明，写明每个文件夹放什么、怎样备份和恢复；用完的东西自动清掉。

What 2026.12.29.3 and the versions before it added up to, leaving out what was later removed. The notes of each version are in the archives for [December](docs/changelog/CHANGELOG-2026-12.md) and [November](docs/changelog/CHANGELOG-2026-11.md).

- **Projects**: a project is a folder on your Mac, one you have, a new one, or a Git repository to clone. Hand something to one person there and it is a chat, to several and it is a team task, and they all share the project's memory and context.
- **Team tasks**: a lead splits the goal into subtasks with acceptance criteria and hands them to collaborators who work in parallel. Before delivery, someone who did not do the work looks for problems, in at most two rounds, and what is unresolved is listed for you to decide on one by one. In a Git repository with nothing uncommitted the work happens right in your folder, otherwise in a copy that is merged back into your branch when nothing is unresolved, with conflicts settled by the lead; you are told where before the start and on delivery. A task can be paused, taken over, steered and sent back, and people added or changed; a timeline shows who is doing what, and the lead and the collaborators can see how each other's subtasks are going. It goes on where it broke off after a restart, and stops to wait for you when a second start gets nowhere. Team presets work in any project, and a team can be put together for one task.
- **Chats**: talk directly to one digital employee or agent, in a project or in a temporary chat; change its model, permissions and thinking level at any time, take back a sent message to edit it, and bring people in midway to make it a team task. Where files are changed follows the same rule as for tasks; what was done in a copy goes to your branch when you say so, and you can see how many files are not there yet. Chats and tasks can be renamed.
- **The project hub**: when there is a lot to do, talk to it alone. It works out what you need, hands the work to the agents you have connected, or to a team when it is big, checks and merges what comes back, and brings the results to the same chat. The work it handed out is listed there, to look at, stop or take over at any time; questions go to it first, and to you when it cannot decide.
- **Loops**: an agent wakes on a schedule, or when it chose to, takes a look at the project, hands what needs changing to a person or a team, and asks you when unsure.
- **Inbox**: approvals, questions, deliveries and tasks held up, all in one place, to answer there, snooze or ignore.
- **Digital employees**: a product team comes with Janus, named in both Chinese and English, and you can add your own; instructions, avatars and past versions can be edited, and employees go in and out as Markdown files. A whole group can be added to a task, a chat or a team preset at once. The recruiter proposes new people to your brief, adjusts the ones you have, and suggests whom to merge or archive.
- **Project memory and About You**: agents note what later work in a project will need, the notes are tidied regularly, and Git history is learned from too; how you like to work comes along in every session.
- **Agents**: Codex, Claude Code, Pi, OpenCode, Antigravity and Grok. Janus downloads and checks their programs; use the setup and sign-in on your Mac, sign in to an account inside Janus, or use an API key or a custom API; program files that broke can be installed again; usage, cost and remaining quota are shown. When an agent runs out of quota you are asked who takes over, or you can set that ahead of time. Codex can see and operate the apps on this Mac.
- **Library**: install a skill or an MCP server once and every digital employee can find and use it as needed; those from GitHub update themselves.
- **Artifacts**: agents publish reports, charts and clickable prototypes; you comment and fill in forms on the page, and they revise it. Switch between versions on the page, or view it on your phone or another computer.
- **The Steward**: an assistant that works only for you. It reads the folders, agent sessions, notifications, calendars, reminders and notes you choose, and GitHub, Gmail and Notion, into a wiki that cites its sources, that you can edit, and that can sync to your own private Git repository. It keeps what you promised, reminds you when it is due, writes a daily brief, and drafts what you asked for regularly when its time comes; it can hand out work and move tasks along in all your projects, tidy folders to a plan you approve, and use the library and the shell. However long the conversation, it can look up what was said earlier, word for word, and your earlier sessions with agents too. It knows how Janus itself is, and tells you when a sign-in expires or a quota is almost used up. You can talk to it in WeChat.
- **The app**: for Mac and Windows 11, in Chinese and English, with updates in the app with a preview channel, a welcome guide, a demonstration and a checklist to get started, time zones, opening at login and one-click feedback; an agent in your terminal can set Janus up for you with the `janus` command.
- **Security**: the API listens on this Mac only and asks for a token; credentials are kept apart, out of the database and the logs; agents' settings are separate from your own. Data is backed up before an upgrade; a note in the data folder says what each folder holds and how to back up and restore, and what is no longer needed is cleared away.
