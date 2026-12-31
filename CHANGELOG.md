# 更新记录 / Changelog

Janus 的版本按日期命名，新版本写在最上面，每节列出这一版的变化：用户能看到的变化，以及缺陷修复、性能优化和稳定性改进（包括内部的），先中文后英文。这里只留最近 10 个版本，更早的合成最后一节，逐版的原文在 [docs/changelog/](docs/changelog/)。怎样写、怎样发布见 [CI 与发布](docs/operations/20261101-ci_release.md#release)。

Janus versions are named by date, newest first. Each section lists the changes of that version: what people can see, and bug fixes, performance and stability improvements (internal ones included), in Chinese and then in English. Only the latest 10 versions are here; the earlier ones are summed up in the last section, and their own notes are in [docs/changelog/](docs/changelog/). How to write a section and release it is in [CI and releases](docs/operations/20261101-ci_release.md#release).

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

## 2026.12.28.1

**Mac 和 Windows**

- 新功能：第一次用时，首页有一份「开始使用 Janus」清单：接入一个 Agent、打开一个项目、交代第一件事、看第一个结果。点一步就到要去的地方，做完自动打勾；有了项目后，它移到侧栏底部。可以关掉，需要时从「帮助 › 开始使用清单」（Windows 在窗口菜单里）再打开。以前用过 Janus 的不会看到它。
- 新功能：管家能记住例行的事。对它说一次「每周五帮我写一份周报草稿」「有新的 GitHub issue 提到登录就起草一份回复」，它先说清什么时候做、看什么、交什么，你同意后一直有效。到时间或收进符合的内容时，它写好草稿放进对话，从微信交代的也发到微信。它只写草稿，不发送，也不派活；没有值得写的就不打扰你。
- 新功能：管家页多了「例行」，列着每一条下次什么时候做、上次做出了什么，能看以前的草稿，也能修改、暂停、删除，或者现在做一次。
- 新功能：管家知道 Janus 自己好不好。问它「Janus 正常吗」「Codex 为什么用不了」「还剩多少额度」，它会说明各个 Agent、信息源、Wiki 同步和微信的状况，以及去哪里处理。
- 新功能：Agent 登录失效、信息源连不上、Wiki 同步停了，或者 Agent 的额度快用完、用完了，Janus 会在管家的对话里告诉你，连着微信时也发过去。同一件事只说一次。
- 新功能：管家能查你以前和 Agent 的会话。问它「上次那个登录问题怎么修的」，它先找到是哪个会话，再看当时你说了什么、每轮做成了什么，需要时翻到某一条的全文。范围是你在「Agent 会话」信息源里选的目录和 Janus 自己的对话、任务。
- 新功能：在信息源的「Agent 会话」里能看到存下了哪些会话，可以搜索，也可以逐个删除。删掉的不会再读回来，Agent 自己的会话文件不受影响。
- 改进：「Agent 会话」现在读整个会话，以前只读你说的话。Agent 的回答、调用过的工具和失败的结果都存在这台电脑上，里面的密钥不遮；管家查到的内容会发给你为它选的模型。更新前已经在用「Agent 会话」的，Janus 会先在管家的对话里说明一次，再自动读一遍；不想让它读的，在信息源里去掉那个目录，或者移除「Agent 会话」。归纳成跟进和 Wiki 的，仍然只有你自己说的话。
- 改进：Agent 做事时发现登录已经失效，「设置 › Agent」会标出「登录失效」和处理办法。以前仍显示可用。
- 改进：资源库和管家能连接只支持新版 MCP 协议（2026-07-28）的服务器，旧版的照常能用。用哪一版由 Janus 自己判断，不用设置；连不上是因为没有共同的版本时，会写明原因。
- 修复：Agent 在交付报告、公告和管家回复里写的文件链接点得开，带行号的也行。以前在 Windows 上点不了，在 Mac 上有的点了没有反应。
- 修复：连接器点「重新登录…」后，不再关掉你这时打开的编辑窗口，写的内容还在。
- 修复：启动慢时点「重试」，会接着等正在启动的服务，不再把它结束掉重来。
- 修复：值班开工后，几秒内就能看到「正在看…」，以前要等它看完。
- 修复：对话刚放进项目时，不再误写「Janus 服务重启，任务中断了」。
- 修复：审计日志写协作者的名字，以前有的地方写成 T1 这样的编号。更新前的记录不变。
- 修复：子任务第一次执行还没有结果时，结果页写明「还没有结果。」，以前是空白。
- 修复：在资源库重复点导入，不再多出一份同样的 Skill。
- 修复：窄窗口里刚进管家页就打开「今天」，面板不再自己关上。
- 修复：任务或对话因为 Agent 没登录而失败时，写明去「设置 › Agent」里打开哪个 Agent。以前写的是「负责人」或数字员工的名字，设置里找不到。
- 修复：还没检查过、没登录的 Agent，在首页、数字员工和队伍的提示里照实写「还没检查过」「还没登录」，以前都写成「还没通过检查」。
- 修复：英文界面里，句子中间的日期写成小写的 today、yesterday、tomorrow，例如值班的 “wakes tomorrow at 09:00”。
- 修复：收拾文件夹时有很多文件没能移动，提示里只列前三个和还有几个，不再盖住半个窗口。
- 修复：删除 Pi 和 Grok 的对话后，不再留下空文件夹和会话文件。
- 修复：删除对话、任务或项目后，管家不再搜得到你在里面说过的话。以前删掉的还能搜到；更新前已经删掉的，不会补着清理。管家已经写进 Wiki、跟进和简报的内容不变，出处照样能看。
- 修复：管家读 Agent 的会话文件时，遇到读不出的字节只跳过那一行，以前整个会话都收不到；读很大的会话也不再占用大量内存。
- 数据升级：数据版本升到 159。升级前照常自动备份。

**Windows**

- 新功能：在「开始」页能临时拉一支队伍，不用先建预设：加人、选负责人、设分身、写这次负责什么。改过的预设可以更新、另存或还原。
- 改进：「开始」页写明为什么还不能开始，旁边有按钮直接打开对应的设置。
- 改进：路径写成 Windows 的完整写法，放不下时省略中间、留着末尾的名字。项目的路径可以从右键菜单或项目操作里复制。
- 改进：标题栏的三个按钮跟着 Janus 的浅色和深色走，等宽字体的输入框文字上下居中。
- 修复：用 `npx` 这类命令启动的 MCP 服务器能启动了，包括推荐目录里的 Chrome DevTools、Firecrawl 和 Tavily。以前一添加就写「启动失败」。
- 修复：写了一半的内容不再丢：对话变成任务时的答复，提议的数字员工里改过的地方，信息源里还没保存的「想收什么」。
- 修复：正在写答复时，上方的内容出现或消失不再让输入框失去焦点；答复在别处答掉后，接着打的字也不会进到消息框里。
- 修复：以管理员身份运行时能选文件；没有程序能打开链接时，应用不再退出，会写明原因。
- 修复：环境变量里有只差大小写的重名时，应用能打开。
- 修复：设置没存成时，开关回到存着的位置，连着点几次也一样；用量和运行组件没读到时写明原因，可以重试。
- 修复：一段 JSON 里有几个 MCP 服务器时，切到「表单」后仍能添加。
- 修复：几个下拉菜单同时在页面上时，每个都标出当前选项，「换 Agent」卡片的菜单也跟着选的变；「正在工作」的秒数不再停住。
- 修复：窄窗口里管家的侧面板能再打开；「找人」里用输入法选字时，向下键不再跳走。
- 修复：收拾文件夹时有很多文件被占用，会等到做完并列出没移动的，不再误报没做成。
- 修复：在收件箱里用键盘答完一条，键盘不再停到下一条的批准按钮上，接着按空格不会误批。
- 修复：连上服务、再做成了之后，「没有开始」这类提示会自己消失；服务断开时点保存，按钮不再长时间停在「正在保存…」。
- 修复：标题栏按钮的名字和提示跟着 Janus 的语言，以前英文界面里仍是中文；用 Tab 键时不再多停一次。
- 修复：没打开管家页时，侧栏也显示你给管家起的名字和待处理的数字。
- 修复：Artifact 卡片上不再有用不了的「在别的设备上打开」。
- 修复：复制后马上退出 Janus，刚复制的内容还能粘贴。
- 修复：给数字员工换头像时，Janus 不再自己退出。以前第二次打开头像列表就会这样。
- 修复：开着两个以上文档窗口时退出，Janus 不再留在后台运行。
- 修复：打开的 Markdown 文件已经不在了时，写明它可能被移走或删除了，以前是一句英文报错。
- 安全：打开任务时，不再去查 Agent 提到的网络路径上的文档，以前这会向那台电脑发出登录信息。

**Mac**

- 修复：对话的额度用完时，会显示「换 Agent」卡片，换了就能接着说。以前可能只有失败说明。
- 修复：在「开始」页临时改了预设里的人，仍能更新或还原这个预设；选过的「额度用完也照用」不再因为别的改动被清掉。
- 修复：Janus 意外退出后再打开，会接着用留下的服务，退出时一起停掉。以前它会一直在后台运行。
- 修复：英文界面的窄窗口里，管家侧面板的页签放不下时换到第二行，全都看得到。以前有的会滚到外面。

**Mac and Windows**

- New: the first time you use Janus, the home page has a "Get Started with Janus" checklist: connect an agent, open a project, hand over a first task, see its result. Clicking a step takes you there, and it is ticked once done; when you have a project, the list moves to the foot of the sidebar. You can close it and bring it back from Help › Get Started Checklist (on Windows, from the window's menu). If you already used Janus, it does not appear.
- New: the Steward keeps routines. Tell it once, "every Friday, draft my weekly report" or "when a new GitHub issue mentions signing in, draft a reply", and it says back when it will do it, what it looks at and what it writes. Once you agree, that holds from then on. When the time comes, or something that fits comes in, it puts a draft into the conversation, and into WeChat for one you asked for there. It only drafts: it sends nothing and dispatches nothing, and with nothing worth writing it leaves you alone.
- New: the Steward's page has Routines, with when each is done next and what came of the last time. You can read its earlier drafts, change, pause or delete it, or have it done now.
- New: the Steward knows how Janus itself is. Ask "Is Janus all right?", "Why doesn't Codex work?" or "How much quota is left?", and it tells you how each agent, source, wiki sync and WeChat stand, and where to fix what is wrong.
- New: when an agent's sign-in expires, a source can't be reached, wiki sync stops, or an agent's quota is almost or all used up, Janus tells you in the Steward's conversation, and in WeChat while it is connected. Each is said once.
- New: the Steward can look up your earlier sessions with agents. Ask it how that login problem was fixed last time, and it finds the session, reads what you said and what each turn came to, and opens an entry in full when it needs to. It covers the folders you picked in the Agent sessions source, and Janus's own chats and tasks.
- New: the Agent sessions source shows which sessions are kept. You can search them and delete them one by one. A deleted one is not read again, and the agent's own file is not touched.
- Improved: Agent sessions now reads whole sessions, where it used to read only what you said. Agents' answers, the tools they called and what failed are kept on this computer, with keys in them not masked, and what the Steward finds goes to the model you chose for it. If you already used Agent sessions, Janus tells you so once in the Steward's conversation after the update, then reads them all by itself; to keep it from a folder, take the folder out of the source, or remove Agent sessions. What goes into follow-ups and the Wiki is still only what you said.
- Improved: when an agent finds its sign-in expired while working, Settings › Agents shows "Sign-in expired" and what to do. It used to stay marked as available.
- Improved: the library and the Steward can connect to servers that speak only the new MCP version (2026-07-28), and older ones work as before. Janus finds out which to use by itself, with nothing to set, and says so when a server shares no version with it.
- Fixed: links to files in agents' deliveries, announcements and the Steward's answers open, with a line number too. On Windows they could not be clicked, and on the Mac some did nothing.
- Fixed: Sign In Again on a connector no longer closes an editor you opened meanwhile, and what you wrote stays.
- Fixed: Retry after a slow start goes on waiting for the service that is starting, instead of ending it and beginning again.
- Fixed: a Loop shows that it is looking within seconds of starting. It used to show only when it was done.
- Fixed: a chat just put into a project no longer says that the Janus service restarted and the task was interrupted.
- Fixed: the audit log names collaborators, where some entries used to show a number such as T1. Entries from before the update stay as they are.
- Fixed: the result page of a subtask in its first try says there is no result yet. It used to be blank.
- Fixed: clicking import again in the library no longer adds a second copy of the same Skill.
- Fixed: opening Today right after entering the Steward's page in a narrow window no longer closes by itself.
- Fixed: when a task or chat fails because its agent is signed out, it names the agent to open in Settings › Agents. It used to name "The lead" or the digital employee, which is not listed there.
- Fixed: an agent never checked, or not signed in, is said to be just that on the home page, on digital employees and where a team can't start. It used to say that it hadn't passed its check.
- Fixed: in English, dates inside a sentence read today, yesterday and tomorrow in lower case, as in a Loop's "wakes tomorrow at 09:00".
- Fixed: deleting a chat with Pi or Grok no longer leaves empty folders and session files behind.
- Fixed: once you delete a chat, task or project, the Steward no longer finds what you said in it. It used to; what was deleted before this update is not cleaned up. What the Steward already wrote in the wiki, follow-ups and briefs stays, and its sources can still be read.
- Fixed: when an agent's session file has bytes that can't be read, the Steward skips only that line, where it used to miss the whole session. Reading a very large session no longer takes a lot of memory either.
- Fixed: when many files could not be moved while tidying a folder, the message names the first three and how many more there are, instead of covering half the window.
- Data upgrade: the data version is now 159. A backup is made before upgrading, as always.

**Windows**

- New: put a team together right on the start page, without a preset first: add people, choose who leads, set clones, and write what each is there for. A preset you changed can be updated, saved as another or put back.
- Improved: the start page says what keeps work from starting, with a button that opens the right settings.
- Improved: paths are written in full, as Windows writes them, and are shortened in the middle so that the name at the end stays. Copy a project's path from its right-click menu or the project's actions.
- Improved: the three title bar buttons follow Janus's light and dark look, and text in monospaced fields sits in the middle.
- Fixed: MCP servers started by a command such as `npx` now start, the recommended Chrome DevTools, Firecrawl and Tavily among them. They used to fail as soon as they were added.
- Fixed: half-finished writing is no longer lost: answers when a chat becomes a task, your changes to proposed digital employees, and an unsaved "What to collect" of a source.
- Fixed: rows that come and go above an answer you are writing no longer take the focus away, and when it is answered elsewhere, what you go on typing no longer lands in the message box.
- Fixed: you can pick files while running as administrator, and when no program can open a link, the app says so instead of quitting.
- Fixed: the app opens when two environment variables differ only in case.
- Fixed: when a setting could not be saved, its switch goes back to what is saved, however often you clicked it, and usage or runtimes that could not be read say why and can be retried.
- Fixed: JSON with several MCP servers can still be added after you switch to the form.
- Fixed: with several menus on a page, each marks its current choice, and so does the menu of the card for changing the agent, and the seconds of "Working" no longer stop.
- Fixed: the Steward's side panel opens again in a narrow window, and Down no longer jumps away while you choose characters of an input method in the search for people.
- Fixed: tidying a folder with many files in use waits until it is done and lists what was not moved, instead of saying it failed.
- Fixed: when you answer an item in the inbox with the keyboard, the keyboard no longer lands on the next item's approve button, where Space would have approved it.
- Fixed: messages such as "Not started" go away once Janus is reachable and the same thing worked, and a save made while the service is away no longer stays on "Saving…" for long.
- Fixed: the title bar buttons' names and tips follow Janus's language instead of staying Chinese in the English app, and Tab no longer stops there once too often.
- Fixed: the sidebar shows the name you gave the Steward and how many things wait before you open its page.
- Fixed: Artifact cards no longer offer to open on other devices, which did not work.
- Fixed: what you copied can still be pasted after quitting Janus right away.
- Fixed: Janus no longer quits by itself when you change a digital employee's avatar. It used to the second time you opened the list.
- Fixed: quitting with two or more document windows open no longer leaves Janus running in the background.
- Fixed: when a Markdown file you open is gone, Janus says that it may have been moved or deleted, instead of showing an error from the system.
- Security: opening a task no longer looks for documents an agent names on other computers, which sent your sign-in to that computer.

**Mac**

- Fixed: a chat out of quota shows the card for changing its agent, and goes on once you do. It could show only that it failed.
- Fixed: after you change the people of a preset on the start page, you can still update it or put it back, and other changes no longer clear your choice to stay on an agent out of quota.
- Fixed: opened again after quitting unexpectedly, Janus takes over the service that was left and stops it when you quit. It used to go on running in the background.
- Fixed: in a narrow window in English, the tabs of the Steward's side panel that don't fit go on a second row, so all are in sight. Some used to be scrolled away.

## 2026.12.28

**Windows（第一次发布）**

- 新功能：Janus 有 Windows 版了，支持 Windows 11。项目、团队任务、对话、值班、收件箱、管家、资源库和设置都能用，界面用 Windows 自己的控件做成。
- 新功能：下载一个安装包就能装，不需要管理员权限，也不用另装 Node.js 或 .NET。卸载时你的数据（用户目录下的 `.janus` 文件夹）会留下。
- 新功能：能在应用里更新。新版本要有 Janus 的签名才会装；有任务或对话在进行时，自动更新会等它们结束。
- 新功能：关掉窗口后，Janus 留在任务栏右边的通知区域，任务接着做。
- 新功能：点 Agent 给的 PDF 和图片链接，会用默认应用打开；程序、脚本、网页和 Office 等其他文件只在文件资源管理器里显示，不会运行。
- 已知：安装包没有代码签名，浏览器和 Windows 会提醒，按安装说明继续即可。Arm 电脑通过系统的转译运行。Windows 上还不能用 Grok，管家读不了系统通知、日历、提醒事项和备忘录，Artifact 页面不能从别的设备打开，也不支持 WSL 里的项目。

**Mac 和 Windows**

- 改进：退出 Janus 时，如果只剩它自己发起的项目记忆整理，不再询问。
- 改进：项目里有成百上千个还没提交的新文件时，交付更快。
- 改进：你纠正某个数字员工的做法时，招聘顾问会提出修改这个人的指令。以前遇到对大家都适用的要求，它常常只建议写进共享资料。你自己改过招聘顾问指令的，保留你的，可以选择换成新的。
- 修复：Wiki 页面被 Windows 上的编辑器保存过以后，可能整页被当成你写的，或者设为私密的页面被管家读到。私密页面的名字也不再出现在简报里。
- 修复：Wiki 同步时，只有换行方式不同的内容不再算冲突；遇到这台电脑存不了的文件名，会在写入之前停下，并说明是哪个。
- 修复：简报和跟进里点「查看」，能打开放在文件夹里的 Wiki 页面，以前没有反应。
- 修复：Janus 重启时打断的那次尝试，不再算进子任务的重试次数。以前重启后再失败一次，子任务就直接算失败。
- 修复：收回同意后，管家刚启动的命令会马上停下，以前可能接着跑到超时。
- 修复：管家的进程意外退出时，报错写出真实的原因，以前可能说成网络问题。
- 修复：改动的行数和 Git 算的一致，以前常常多算一行。

**Windows (first release)**

- New: Janus runs on Windows 11, with projects, team tasks, chats, Loops, the inbox, the Steward, the library and settings, built with Windows' own controls.
- New: one installer, no administrator rights, and no Node.js or .NET to install first. Uninstalling keeps your data (the `.janus` folder in your user folder).
- New: updates inside the app. A new version is installed only if Janus signed it, and automatic updates wait for running tasks and chats to end.
- New: Janus stays in the taskbar's notification area when you close its window, and tasks go on.
- New: clicking a link to a PDF or a picture from an agent opens it in your default app. Other files, such as programs, scripts, web pages and Office files, are only shown in File Explorer and never run.
- Known: the installer has no code signature, so the browser and Windows warn about it; follow the installation notes to go on. Arm PCs run it through Windows' own translation. On Windows, Grok isn't available yet, the Steward can't read system notifications, Calendar, Reminders or Notes, Artifact pages can't be opened from other devices, and projects inside WSL aren't supported.

**Mac and Windows**

- Improved: quitting no longer asks when all that is running is a tidying of project memory Janus started by itself.
- Improved: deliveries are faster when a project has hundreds or thousands of new files that aren't committed yet.
- Improved: when you correct how a digital employee works, the recruiter proposes a change to that employee's instructions. For a rule that suits everyone, it often only suggested adding it to the shared context. If you edited the recruiter's instructions, yours are kept and you can choose to take the new ones.
- Fixed: after an editor on Windows saved a Wiki page, the whole page could count as written by you, or a private page could be read by the Steward. Private pages are no longer named in briefs either.
- Fixed: lines that differ only in how they end no longer conflict when the Wiki syncs. File names this computer can't store stop the sync before anything is written, and are named.
- Fixed: View in briefs and follow-ups opens Wiki pages kept in folders; it used to do nothing.
- Fixed: an attempt cut off by restarting Janus no longer counts toward a subtask's retries. One more failure after a restart used to fail the subtask for good.
- Fixed: when you withdraw consent, a command the Steward has just started stops at once. It could run on until its time was up.
- Fixed: when the Steward's process ends unexpectedly, the error gives the real reason. It could be put down to the network.
- Fixed: changed lines are counted as Git counts them; there was often one too many.

## 更早的版本 / Earlier versions

2026.12.27 及以前的版本加起来做了这些，后来去掉的不列。逐版的变化见 [12 月](docs/changelog/CHANGELOG-2026-12.md)和 [11 月](docs/changelog/CHANGELOG-2026-11.md)的归档。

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
- **管家**：只为你工作的助理。读你选定的文件夹、Agent 会话、系统通知、日历、提醒事项、备忘录，以及 GitHub、Gmail、Notion，整理成有出处、你能改的 Wiki，可以同步到你自己的私有 Git 仓库；记下你答应过的事、到期提醒，每天写简报；能在所有项目里派活、推进任务，也能按方案收拾文件夹、用资源库和命令行；对话再长，也能查回早先的原话；可以在微信里和它说话。
- **应用**：中英文界面，应用内更新和测试版渠道，新手引导和演示，时区、开机时打开、一键反馈；终端里的 Agent 可以用 `janus` 命令替你配好 Janus。
- **安全**：接口只在本机监听并要令牌，凭据单独存放，不进数据库和日志；Agent 的配置和你自己的分开。升级数据前自动备份，数据文件夹里有一份说明，写明每个文件夹放什么、怎样备份和恢复；用完的东西自动清掉。

What 2026.12.27 and the versions before it added up to, leaving out what was later removed. The notes of each version are in the archives for [December](docs/changelog/CHANGELOG-2026-12.md) and [November](docs/changelog/CHANGELOG-2026-11.md).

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
- **The Steward**: an assistant that works only for you. It reads the folders, agent sessions, notifications, calendars, reminders and notes you choose, and GitHub, Gmail and Notion, into a wiki that cites its sources, that you can edit, and that can sync to your own private Git repository. It keeps what you promised, reminds you when it is due and writes a daily brief; it can hand out work and move tasks along in all your projects, tidy folders to a plan you approve, and use the library and the shell. However long the conversation, it can look up what was said earlier, word for word. You can talk to it in WeChat.
- **The app**: Chinese and English, updates in the app with a preview channel, a welcome guide and a demonstration, time zones, opening at login and one-click feedback; an agent in your terminal can set Janus up for you with the `janus` command.
- **Security**: the API listens on this Mac only and asks for a token; credentials are kept apart, out of the database and the logs; agents' settings are separate from your own. Data is backed up before an upgrade; a note in the data folder says what each folder holds and how to back up and restore, and what is no longer needed is cleared away.
