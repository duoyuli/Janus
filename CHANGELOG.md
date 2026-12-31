# 更新记录 / Changelog

Janus 的版本按日期命名，新版本写在最上面，每节列出这一版的变化：用户能看到的变化，以及缺陷修复、性能优化和稳定性改进（包括内部的），先中文后英文。这里只留最近 10 个版本，更早的合成最后一节，逐版的原文在 [docs/changelog/](docs/changelog/)。怎样写、怎样发布见 [CI 与发布](docs/operations/20261101-ci_release.md#release)。

Janus versions are named by date, newest first. Each section lists the changes of that version: what people can see, and bug fixes, performance and stability improvements (internal ones included), in Chinese and then in English. Only the latest 10 versions are here; the earlier ones are summed up in the last section, and their own notes are in [docs/changelog/](docs/changelog/). How to write a section and release it is in [CI and releases](docs/operations/20261101-ci_release.md#release).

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

## 2026.12.29.3

**Mac 和 Windows**

- 新功能：给团队任务、对话或团队预设加人时，按分组列出数字员工，点组名旁边的「全选」一次加进整组，再点「取消全选」移掉；搜组名也能列出整组。还没绑定 Agent 的人会跳过。
- 改进：项目的「默认交给谁」只选一个 Agent，数字员工和团队在每次开始前再选。已有的项目更新后会自动换成原来那个数字员工、或团队负责人用的 Agent。
- 改进：「对话」分组里的数字员工（老友、招聘顾问、接口人）只用来单独聊，不再出现在加人的列表里。你自己建的员工放在这个分组里也一样，换个分组就能加。以前的队伍不受影响，只是再次保存团队预设时要先移掉他们。
- 数据版本升到 165。升级前照常自动备份。

**Mac and Windows**

- New: when you add people to a team task, a chat or a team preset, digital employees are listed by group. "Select All" beside a group's name adds the whole group at once, and "Deselect All" takes it out again; searching for a group's name lists everyone in it. Anyone without an agent is skipped.
- Improved: a project's work goes to one agent by default; pick a digital employee or a team each time you start. After the update, existing projects switch to the agent that their digital employee, or their team's lead, was using.
- Improved: digital employees in the "Chats" group (the friend, the recruiter and the liaison) are for one-on-one chats and no longer appear when you add people. The same goes for your own employees in that group; move them to another group to add them. Existing teams are not affected, except that these people have to be taken out before a team preset is saved again.
- The data version is now 165. A backup is made before the upgrade, as always.

## 2026.12.29.2

**Mac 和 Windows**

- 改进：提议新的数字员工只找招聘顾问，把活派出去只找接口人，各找各的人，不用再设置。数字员工的编辑页去掉了「可以在对话里提议数字员工」和「可以派活」两个开关。以前给别人打开过的，更新后不再有这项能力；给招聘顾问或接口人关掉过的，更新后会重新有。
- 改进：和接口人的对话不能再拉人进来，要别人做的事由它派出去。开始页选了接口人时，也不再有「拉人一起做」和「临时拉一支队伍」。以前要等它派出去的活都结束才能拉人。
- 数据版本升到 164。升级前照常自动备份。

**Mac and Windows**

- Improved: only the recruiter proposes new digital employees, and only the liaison hands work out, so it is clear whom to ask and there is nothing to set up. The editor of a digital employee no longer has the switches "Can propose digital employees in a chat" and "Can hand out work". Anyone else you had turned them on for can no longer do it after the update, and the recruiter and the liaison can again if you had turned them off.
- Improved: you can no longer bring people into a chat with the liaison, who hands out whatever others should do. With the liaison picked on the start page, "Bring People In" and "Put a Team Together" are gone too. Before, you could bring people in once everything the liaison had handed out was over.
- The data version is now 164. A backup is made before the upgrade, as always.

## 2026.12.29.1

**Mac 和 Windows**

- 新功能：从项目直接找接口人。点项目旁边的「+」，第一行就是接口人，点一下进入和它的新对话，直接打字就能发；项目页的输入框旁边、对话的菜单里也有。
- 改进：Janus 自带的老友、招聘顾问和接口人固定在数字员工列表的最上面，不能删除或归档，免得误删后找不回来。名字、头像、指令和 Agent 照样能改；以前归档的保持归档，可以恢复。
- 改进：更新内容每条连成一段，不再把第一句单独断成一行。

**Windows**

- 改进：点项目旁边的「+」弹出接口人、对话或团队任务、值班三项，和 Mac 一样。以前只能直接新建对话。

**Mac and Windows**

- New: go straight to the liaison from a project. They come first behind the "+" beside a project: one click opens a new chat with them, ready to type in. They are also beside the box on the project's page and in the menus of chats.
- Improved: the friend, the recruiter and the liaison that come with Janus stay at the top of the digital employees and cannot be deleted or archived, so they are never lost by mistake. Their names, pictures, instructions and agents can still be changed, and those you archived before stay archived and can be restored.
- Improved: each change of a version is one paragraph, no longer broken after its first sentence.

**Windows**

- Improved: the "+" beside a project offers the liaison, a chat or team task, and a Loop, as on the Mac. It used to open a new chat right away.

## 2026.12.29

**Mac 和 Windows**

- 新功能：事情多的时候，只和一位「接口人」聊。它先问清楚要做什么，再派给你接入的 Agent（Claude Code、Codex 等），大活才派给团队，做完核对、合并，把结果带回同一个对话。更新后，数字员工里会多出这位接口人，给它选一个 Agent 就能用；别的数字员工打开「可以派活」也能这样做。
- 新功能：派出去的活列在接口人的对话里：谁在做、做到哪、哪件等你，点开就在旁边看，随时能停。你在那件活里直接说了话，就由你接手，接口人不再管它，除非你让它再派一次。
- 新功能：派出去的活有问题，先问接口人，它定不了的再问你；它没回答的，会回到你的收件箱。审批只由你处理，就在接口人的对话里点。
- 新功能：管家也能把事情交给接口人，在微信里回答它的问题。
- 新功能：团队任务会自己选在哪里改文件。项目是 Git 仓库、没有未提交的内容、也没有别的活在直接改时，直接改你的文件夹，交付时把文件夹里没提交的一起提交到当前分支，包括你这期间顺手改的；否则照旧在副本里改，不碰你手上的内容。提交只在本地，不推送。值班派出的任务和从对话接着做的任务始终用副本。
- 新功能：和一个人的对话也按这个规则选地方。文件夹里有没提交的内容，或者别的活正在直接改时，对话在副本里改，你没提交的内容会一起带进去。以前对话总是直接改你的文件夹。更新前已有的对话不变。
- 新功能：对话在副本里做完，你说「合并」才合进你的分支；直接改文件夹的，你说提交才提交。合并和解决冲突都由 Agent 用 Git 完成。
- 新功能：副本里还有多少文件没进你的分支，看得到。输入框上方写着个数，点「看改动」逐个审阅，你原来没提交的单独列一组；侧栏的对话旁边也有这个数字。你在终端里合并后，回到 Janus 会自动更新。
- 新功能：值班派给一个人的活有改动没合并时，收件箱会提醒你。
- 改进：不是 Git 仓库的文件夹不再运行任何 Git 命令，也不建副本。
- 改进：开始前和交付时都写明在哪里改、为什么；结果没进分支时，写明原因和怎么处理。
- 改进：删除对话时，副本里还没合并的改动先存成补丁。
- 改进：更新内容按新功能、改进、修复分组，只有一个平台有的变化标出 macOS 或 Windows。应用里和 GitHub 上是同一份，应用里只显示你选的语言。
- 改进：下载的文件名写明用途。第一次安装用 `Janus-Installer` 开头的，`Janus-Update` 开头的由应用自动更新时使用，不用手动下载。
- 修复：对话里的一轮失败后，原因和怎么处理会一直留着，直到下一轮成功。以前离开再回来，或者重启 Janus 之后就看不到了。
- 修复：Pi 的模型接口报错时，写明原因，例如登录失效或额度用完。以前只写「没有回复」。
- 修复：你正在回答的问题已经在别处答掉时，写了一半的字移到输入框，不再丢掉，也不会误填进下一个问题。
- 修复：回复里的文件链接，文件名带空格的也点得开。
- 修复：用网址连接的 MCP 服务器中途断开时，写明这次调用可能已经执行，不再显示一段英文报错；旧版协议的服务器断开时马上结束，不再等到超时。
- 升级了服务和管家用到的几个依赖。
- 数据版本升到 163。升级前照常自动备份。

**Mac and Windows**

- New: when there is a lot to do, talk to just one person, the liaison. They work out what you need, hand the work to the agents you have connected (Claude Code, Codex and others), or to a team when it is a big job, check and merge what comes back, and bring the results to the same chat. After the update the liaison is among your digital employees; choose an agent for them to start. Any other digital employee can do the same once you turn on "Can hand out work".
- New: the liaison's chat lists the work it handed out: who does it, how far it is and what waits for you. Open any of it beside the chat, and stop it at any time. When you speak in a piece of work yourself, it is yours from then on, and the liaison leaves it alone unless you have them hand it out again.
- New: questions from work handed out go to the liaison first, and to you when they cannot decide; what they leave unanswered comes back to your inbox. Approvals are always yours, and you give them right in the liaison's chat.
- New: the Steward can hand work to the liaison too, and you can answer the liaison's questions in WeChat.
- New: a team's task chooses where to change files. When the project is a Git repository with nothing uncommitted and nothing else is changing it directly, the task works in your folder and, on delivery, commits everything uncommitted there to the current branch, including what you changed meanwhile; otherwise it works in a copy as before and leaves what you have at hand alone. Commits stay local and are not pushed. Tasks a Loop dispatches and tasks that go on from a chat always use a copy.
- New: a chat with one person follows the same rule. When the folder has uncommitted changes, or something else is changing it directly, the chat works in a copy, and your uncommitted changes come along. Chats used to change your folder directly every time. Chats from before the update stay as they are.
- New: what a chat did in a copy goes to your branch when you say "merge"; one that works in your folder commits when you say so. The agent merges and resolves conflicts with Git.
- New: you can see how many files in a copy are not on your branch yet. The number is over the composer, where "Changes" lets you review each file, with what you had not committed in a group of its own; the chat's row in the sidebar has the number too. After you merge in a terminal, it updates when you come back to Janus.
- New: the inbox tells you when work a Loop gave to one person has changes that are not merged.
- Improved: in a folder that is not a Git repository, Janus no longer runs any Git command or makes a copy.
- Improved: before a start and on delivery, Janus says where files are changed and why; when a result is not on your branch, it says why and what to do.
- Improved: when you delete a chat, changes in its copy that are not merged are saved as a patch first.
- Improved: what's new is grouped into new, improved and fixed, and a change on one platform only is marked macOS or Windows. The app and GitHub show the same notes, and the app shows only the language you chose.
- Improved: the names of the downloads say what they are for. Files starting with `Janus-Installer` are for a first install; those starting with `Janus-Update` are used by the app to update itself, so you do not need to download them.
- Fixed: after a turn in a chat fails, why it failed and what to do stay there until a turn succeeds. They used to disappear when you left the chat and came back, or restarted Janus.
- Fixed: when Pi's model cannot be reached, Janus says why, such as an expired sign-in or no quota left, instead of only "no reply".
- Fixed: when a question you are answering is answered elsewhere, what you had written moves to the message box. It is no longer lost, or typed into the next question.
- Fixed: links to files in replies open when the file name has spaces.
- Fixed: when an MCP server reached by URL drops the connection halfway, Janus says the call may have run instead of showing a raw error; with a server on the older protocol, the call ends at once instead of waiting until it times out.
- Several dependencies of the service and the steward are upgraded.
- The data version is now 163. A backup is made before the upgrade, as always.

## 更早的版本 / Earlier versions

2026.12.28.1 及以前的版本加起来做了这些，后来去掉的不列。逐版的变化见 [12 月](docs/changelog/CHANGELOG-2026-12.md)和 [11 月](docs/changelog/CHANGELOG-2026-11.md)的归档。

- **项目**：项目是电脑上的一个文件夹，可以选已有的、新建，或者克隆一个 Git 仓库；在里面交给一个人是对话，交给几个人是团队任务，记忆和共享资料大家共用。
- **团队任务**：负责人把目标拆成带验收标准的子任务，派给协作者并行做；交付前请没做这件事的人挑错，最多两轮，没解决的问题逐条列给你选。在 Git 仓库里用副本改，没有遗留问题时合回你的分支，冲突由负责人解决；没提交的改动可以选带不带上。任务能暂停、接管、插话、返工、加人换人，有一条时间线看每个人在做什么，负责人和协作者也能看到彼此的子任务做到哪了；服务重启后从断的地方继续，重开一次仍没有进展就停下等你。团队预设哪个项目都能用，也可以为一次任务临时拉一支队伍。
- **对话**：和一个数字员工或 Agent 直接聊，可以在项目里，也可以开一个临时对话；随时换模型、权限和思考级别，发出去的消息能撤回再改，聊到一半能拉人进来变成团队任务。对话和任务都能自己起名字。
- **值班**：按时间表，或值班的 Agent 自己约的时间，醒来看一遍项目，发现要改的交给一个人或一支团队，拿不准的问你。
- **收件箱**：审批、提问、交付和被耽搁的任务都汇总到一处，可以就地回答、推迟或忽略。
- **数字员工**：默认带一支产品研发团队，名字有中英文两种，也能自己建；指令、头像和历史版本都能改，用 Markdown 文件导入导出。招聘顾问按你的要求提议新人，调整已有的人，也能建议合并或归档。
- **项目记忆和「关于你」**：Agent 把项目里之后用得上的事记下来，定期整理，也从 Git 提交记录里学；你的做事方式和偏好带进每个会话。
- **Agent**：接入 Codex、Claude Code、Pi、OpenCode、Antigravity 和 Grok，由 Janus 下载并核对它们的程序，可以沿用本机的配置和登录，也可以在应用里登录账号，或者填 API Key、自定义 API；程序文件坏了能重新安装；显示用量、费用和剩余额度，额度用完时先问你换成谁，也可以提前定好。Codex 能看和操作这台 Mac 上的应用。
- **资源库**：Skill 和 MCP 服务器装一次，所有数字员工都能用，按需查找；来自 GitHub 的自动更新。
- **Artifact**：Agent 发布报告、图表和能点的原型，你在页面上写评论、填表单，它照着改；页面里能切换版本，也能在手机或别的电脑上看。
- **管家**：只为你工作的助理。读你选定的文件夹、Agent 会话、系统通知、日历、提醒事项、备忘录，以及 GitHub、Gmail、Notion，整理成有出处、你能改的 Wiki，可以同步到你自己的私有 Git 仓库；记下你答应过的事、到期提醒，每天写简报，你交代过的例行的事到时候写好草稿；能在所有项目里派活、推进任务，也能按方案收拾文件夹、用资源库和命令行；对话再长，也能查回早先的原话，你和 Agent 以前的会话也查得到；知道 Janus 自己好不好，登录失效、额度快用完时告诉你；可以在微信里和它说话。
- **应用**：有 Mac 和 Windows 11 两个版本，中英文界面，应用内更新和测试版渠道，新手引导、演示和「开始使用」清单，时区、开机时打开、一键反馈；终端里的 Agent 可以用 `janus` 命令替你配好 Janus。
- **安全**：接口只在本机监听并要令牌，凭据单独存放，不进数据库和日志；Agent 的配置和你自己的分开。升级数据前自动备份，数据文件夹里有一份说明，写明每个文件夹放什么、怎样备份和恢复；用完的东西自动清掉。

What 2026.12.28.1 and the versions before it added up to, leaving out what was later removed. The notes of each version are in the archives for [December](docs/changelog/CHANGELOG-2026-12.md) and [November](docs/changelog/CHANGELOG-2026-11.md).

- **Projects**: a project is a folder on your Mac, one you have, a new one, or a Git repository to clone. Hand something to one person there and it is a chat, to several and it is a team task, and they all share the project's memory and context.
- **Team tasks**: a lead splits the goal into subtasks with acceptance criteria and hands them to collaborators who work in parallel. Before delivery, someone who did not do the work looks for problems, in at most two rounds, and what is unresolved is listed for you to decide on one by one. In a Git repository the work happens in a copy and is merged back into your branch when nothing is unresolved, with conflicts settled by the lead; you choose whether uncommitted changes come along. A task can be paused, taken over, steered and sent back, and people added or changed; a timeline shows who is doing what, and the lead and the collaborators can see how each other's subtasks are going. It goes on where it broke off after a restart, and stops to wait for you when a second start gets nowhere. Team presets work in any project, and a team can be put together for one task.
- **Chats**: talk directly to one digital employee or agent, in a project or in a temporary chat; change its model, permissions and thinking level at any time, take back a sent message to edit it, and bring people in midway to make it a team task. Chats and tasks can be renamed.
- **Loops**: an agent wakes on a schedule, or when it chose to, takes a look at the project, hands what needs changing to a person or a team, and asks you when unsure.
- **Inbox**: approvals, questions, deliveries and tasks held up, all in one place, to answer there, snooze or ignore.
- **Digital employees**: a product team comes with Janus, named in both Chinese and English, and you can add your own; instructions, avatars and past versions can be edited, and employees go in and out as Markdown files. The recruiter proposes new people to your brief, adjusts the ones you have, and suggests whom to merge or archive.
- **Project memory and About You**: agents note what later work in a project will need, the notes are tidied regularly, and Git history is learned from too; how you like to work comes along in every session.
- **Agents**: Codex, Claude Code, Pi, OpenCode, Antigravity and Grok. Janus downloads and checks their programs; use the setup and sign-in on your Mac, sign in to an account inside Janus, or use an API key or a custom API; program files that broke can be installed again; usage, cost and remaining quota are shown. When an agent runs out of quota you are asked who takes over, or you can set that ahead of time. Codex can see and operate the apps on this Mac.
- **Library**: install a skill or an MCP server once and every digital employee can find and use it as needed; those from GitHub update themselves.
- **Artifacts**: agents publish reports, charts and clickable prototypes; you comment and fill in forms on the page, and they revise it. Switch between versions on the page, or view it on your phone or another computer.
- **The Steward**: an assistant that works only for you. It reads the folders, agent sessions, notifications, calendars, reminders and notes you choose, and GitHub, Gmail and Notion, into a wiki that cites its sources, that you can edit, and that can sync to your own private Git repository. It keeps what you promised, reminds you when it is due, writes a daily brief, and drafts what you asked for regularly when its time comes; it can hand out work and move tasks along in all your projects, tidy folders to a plan you approve, and use the library and the shell. However long the conversation, it can look up what was said earlier, word for word, and your earlier sessions with agents too. It knows how Janus itself is, and tells you when a sign-in expires or a quota is almost used up. You can talk to it in WeChat.
- **The app**: for Mac and Windows 11, in Chinese and English, with updates in the app with a preview channel, a welcome guide, a demonstration and a checklist to get started, time zones, opening at login and one-click feedback; an agent in your terminal can set Janus up for you with the `janus` command.
- **Security**: the API listens on this Mac only and asks for a token; credentials are kept apart, out of the database and the logs; agents' settings are separate from your own. Data is backed up before an upgrade; a note in the data folder says what each folder holds and how to back up and restore, and what is no longer needed is cleared away.
