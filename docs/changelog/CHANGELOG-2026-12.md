# 更新记录：2026 年 12 月 / Changelog: December 2026

Janus 在 2026 年 12 月发布的版本里已经从 [CHANGELOG.md](../../CHANGELOG.md) 移出来的，新版本在上面。格式和最近的版本见那里。

The versions Janus released in December 2026 that have moved out of [CHANGELOG.md](../../CHANGELOG.md), newest first. See there for the format and the latest versions.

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

## 2026.12.27

- 修复：文件名里有中文、空格或引号时，交付记录和改动页显示原来的名字，以前是一串 `\351\242\204` 这样的编码；`@` 菜单也能搜到它们。
- 修复：你有没提交的改动、任务又改了同一个中文名的文件时，两边改的地方不重叠就能照常合并，以前会被拦下。真有冲突时，列出的是原来的文件名。
- 修复：项目是 Git 仓库里的一个子文件夹时，团队任务里的几处错误：
  - 协作者改了自己负责的文件，不再被提醒「没有改动」。
  - 每个子任务的改动都会存下来，不再缺失或混进别人的文件；整个任务的改动里，也不再漏掉项目文件夹以外新建的文件。
  - 改到项目文件夹以外的文件，不再说成「不会随交付合并」，其实一直会合并。
  - 交付的文档会列在「产出」里，以前是空的；升级前的任务也能看到。
  - 你在改动页写的审阅意见，发给 Agent 时文件路径是对的，它不用再猜是哪个文件。
  - 整理项目记忆时，能把提交里改过的文件记成依据。
- 修复：在改动页展开一个文件后，它后面的文件有几个不显示。现在全部列出。
- 改进：管家认识 Claude Opus 5.6 和 Claude Sonnet 5.6 了，知道它们一次能读多长的对话、有哪些思考级别。
- 安全：用浏览器登录自己添加的 MCP 服务器时，检查更严。如果登录页和签发登录的服务不在同一个网址（域名）下，登录完成后又没有说明是谁签发的，Janus 会拒绝这次登录，因为这时分不清登录结果是不是别的网站冒充的。遇到这种情况，可以改用令牌连接，或者请服务器的维护者在登录结果里带上签发方（`iss`）。GitHub 和 Notion 不受影响。

- Fixed: files with Chinese characters, spaces or quotes in their names show under those names in deliveries and on the Changes page, instead of codes such as `\351\242\204`. The `@` menu finds them too.
- Fixed: when you have uncommitted changes in a file with a Chinese name and a task changed the same file, the two are merged as usual if they don't overlap; the merge used to be stopped. If they do conflict, the files are listed under their own names.
- Fixed: several things that went wrong in team tasks when the project is a folder inside a Git repository:
  - A collaborator who changed the file it is responsible for is no longer told that it has no changes.
  - What each subtask changed is always kept, and no longer missing or mixed with someone else's files. The changes of the whole task no longer leave out new files outside the project's folder.
  - Changed files outside the project's folder are no longer said to be left out of the merge. They were always merged.
  - Delivered documents are listed under Files, which used to be empty. This includes tasks from before the upgrade.
  - Review comments you write on the Changes page reach the agent with the right file paths, so it no longer has to guess which file you mean.
  - The tidying of project memory can cite the files a commit changed.
- Fixed: with a file unfolded on the Changes page, some of the files after it were missing. All of them are listed now.
- Improved: the Steward knows Claude Opus 5.6 and Claude Sonnet 5.6: how long a conversation they can read, and which thinking levels they have.
- Security: signing in through the browser to an MCP server you added yourself is checked more strictly. If the sign-in page is at a different web address (domain) from the service that issues the sign-in, and the result does not say who issued it, Janus refuses it, because it cannot tell whether another site is posing as that service. If this happens, connect with a token instead, or ask whoever runs the server to include the issuer (`iss`) in the result. GitHub and Notion are not affected.

## 2026.12.26

- 新增：Janus 的数据文件夹 `~/.janus` 里多了一份 `README.md`，写明每个文件夹放什么、能不能删、怎样备份和恢复，语言跟着应用走。你自己放在那里的 `README.md` 不会被覆盖。
- 改进：几个看不出用途的文件夹改了名：MCP 服务器的放在 `mcp-servers`，整理项目记忆的放在 `memory-consolidations`，操作电脑的程序放在 `codex-computer-use`。升级时自动搬好，旧记录照常能打开。
- 改进：用完的东西自动清掉，不再越积越多：装好的更新包、检查 Agent 时留下的 Claude Code 等测试会话、删除任务和对话后 Claude Code 留下的空文件夹。
- 改进：升级前的数据库备份从留 5 份改为 2 份，少占空间。升级分几次才完成时，开始之前的那份总会留着。
- 修复：手动切换过 Agent 运行组件的版本后，清空缓存不会再丢掉这个选择，重装的还是那个版本；下载源上已经没有它时才换成最新的。Antigravity 只提供最新版，清空缓存后仍会换成最新的。
- 数据升级：数据版本升到 155。升级前照常自动备份。

- New: Janus's data folder, `~/.janus`, now has a `README.md` that says what each folder holds, whether it can be deleted, and how to back up and restore. It follows the app's language. A `README.md` of your own there is never overwritten.
- Improved: folders whose names did not say what they were for have new ones: `mcp-servers` for MCP servers, `memory-consolidations` for the tidying of project memory, and `codex-computer-use` for the program that operates your Mac. They are moved for you when you upgrade, and older records still open.
- Improved: things no longer needed are cleared away instead of piling up: installed update packages, test sessions left by checking an agent such as Claude Code, and the empty folders Claude Code leaves after a task or chat is deleted.
- Improved: 2 copies of the database from before upgrades are kept instead of 5, which takes less space. When an upgrade needs several tries, the copy from before it began is always kept.
- Fixed: once you switch an agent's runtime to another version by hand, clearing the cache no longer loses that choice. The same version is installed again, and the newest takes its place only when the source no longer has it. Antigravity offers only its newest version, so clearing the cache still moves it to that one.
- Data upgrade: the data version is now 155. A backup is made before upgrading, as always.

## 2026.12.25.3

- 修复：在输入框里用 `/janus:mcp` 和 `/janus:skills` 打开的面板会盖住输入框。现在面板始终在输入框上方，展开工具列表时向上变高；窗口矮、放不下时在面板里滚动。

- Fixed: the panels that `/janus:mcp` and `/janus:skills` open could cover the message box. They now stay above it and grow upwards when you unfold a list of tools; in a short window that has no room for everything, the panel scrolls.

## 2026.12.25.2

- 新增：管家能查这次对话里以前的原话了。对话很长时，较早的部分只留一份摘要，细节可能没写进去；现在你问起早先说过、定过的事，它会先去找原话，连同前后几轮一起看，不再只凭摘要回答。清空对话之前的内容查不到。
- 改进：管家的对话摘要把几种情况分开写：已经定下的、否决了的、只是讨论过的、等你回答的。随口一提的事不容易再被当成已经决定。
- 改进：和管家聊得很长时，它会趁你停下来的时候提前整理较早的对话，你等它整理的次数更少。整理途中你发来消息，它会放下整理，马上回答。
- 改进：和管家聊得久时，重复发给模型的内容能用上模型服务的缓存，长对话更省用量。能省多少取决于你用的模型服务。
- 改进：改了管家的接口、模型、密钥或思考级别后，除了正在回答的那一轮，对话不再发给原来的服务。
- 安全：邮件、网页等外来的文字里如果仿写了 Janus 给管家的状态标记，发给模型前会改成引文，不容易再让管家误以为草稿已经派出、事情已经做完。
- 数据升级：数据版本升到 153，管家对话里的每条消息有了固定的编号。升级前照常自动备份。

- New: the Steward can look up what was said earlier in your conversation, word for word. In a long conversation only a summary is kept of the older part, and details may be missing from it. When you ask about something said or settled earlier, it now finds the words themselves, with the turns around them, instead of going by the summary alone. Nothing from before the conversation was last cleared is found.
- Improved: the Steward's summary of a conversation keeps apart what is settled, what was turned down, what was only talked about and what waits for your answer, so something mentioned in passing is less likely to be taken for a decision.
- Improved: in a very long conversation, the Steward tidies up the older part while you pause, so you wait for it less often. If you write meanwhile, it leaves the tidying and answers at once.
- Improved: in a long conversation, what is sent to the model again can now come from the model service's cache, which uses less of your quota. How much less depends on the service.
- Improved: once you change the Steward's endpoint, model, key or thinking level, the conversation is no longer sent to the service used before, apart from an answer already under way.
- Security: when text from outside, such as an email or a web page, imitates the mark Janus uses to tell the Steward how things stand, it is turned into a quotation before it reaches the model. The Steward is less likely to believe that a draft was sent or a matter is done when it is not.
- Data upgrade: the data version is now 153, and each message in the Steward's conversation has a number that never changes. A backup is made before upgrading, as always.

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

## 2026.12.18

- 修复：交付之后负责人用 `amend accept:true` 接受一个失败的子任务时，等着它的下游子任务和重新打开的验证一直不开始。现在接受之后下游马上开始。
- 修复：负责人取消一个独立验证（或连同被验证的子任务一起取消）之后，交付仍被当成「有没完成的」，结果一直留在任务的副本里。被负责人取消的验证不再算没完成；取消一个已经判定「需要修改」的验证、同时还取消了别的子任务时，回复里会写明这个判定仍然有效。
- 修复：你验收一个结果还没放进分支的交付时，如果合并停下、交给负责人处理，负责人处理完再次交付时结果又被扣住，你得再验收一次。现在你验收过的不再扣住，处理完就合并。升级时数据会自动更新。
- 修复：结果还没放进分支的任务点「停止」被拒，理由写着「结果已经在你的分支里」，负责人在干活时也删不掉。现在只有结果真的放进了你的分支或目录时才这样拒绝，说法也改成「已经放进你的分支或目录」。
- 修复：验收之后，交付卡片和 `review` 仍然说结果被扣着，展开已验收的卡片显示琥珀色的旧说明；值班、团队记忆的整理读到的交付也还说结果没放进分支。现在都写验收时的结果。
- 改进：留下没完成的事的交付，收件箱里这一条和任务列表里这一行也是橙色的「已交付 · 有没完成的」，和任务页的状态胶囊一致；以前收件箱是绿色，列表写「等你验收」。
- 改进：删除结果还没放进分支的任务时，补丁里除了没提交的改动，还有副本里已经提交、还没合并回去的提交（例如负责人按你的要求做的提交）；以前这些提交删除后就找不到了。删除前的确认和删除后的提示都改成「还没合并回分支的改动」。
- 改进：结果因为有没完成的事留在副本里之后，只是问问负责人的一轮不再每次都产生一次新的交付（以前每问一句就多一条交付通知，验收列表还是空的）；负责人改了文件、或处理掉没完成的事时才再次交付。之后的一轮交付前，负责人也会被告知先前留下、还没处理的失败，以及结果不会放进你的分支，交付报告不会写成已经合并。
- 修复：负责人和几个协作者先后断掉、Janus 暂停任务时，收件箱只出现一条「Janus 暂停了任务」，任务页上方列出每个断掉的会话和各自的原因，不再只剩最后一个；点一次「继续」它们都回到原来的会话。
- 修复：Janus 暂停的任务在服务重启后仍显示暂停的原因，收件箱的「已中断」写明是 Janus 暂停的、为什么，不再说成「重启前已暂停」像是你自己暂停的；你自己暂停的现在写「重启前你暂停了任务」。
- 修复：暂停中的任务在任务列表、团队页和管家的说明里写「已暂停」，不再是蓝色的「干活中」；收件箱「干活中」一组不再列出它，侧栏也不再把它的团队标成进行中。暂停和继续后列表立刻更新。
- 修复：任务暂停、中断或失败时，没有依赖或依赖都完成的子任务写「已暂停」或「等你继续」，不再写成「等上游」；Janus 暂停时卡住的那个子任务也写「已暂停」，不再是「待开工」。排队页的「排队中 · 第 N 位」改由服务端写好，和任务列表一致。
- 修复：负责人的会话断开后重新打开，或 Janus 重启后，这期间协作者的提问和你的回答不再被跳过：负责人从上次读到的地方接着读看板，重新打开后的第一轮就会收到。升级时数据会自动更新。恢复提示里子任务的状态也改成文字说法，不再出现 `running`、`cancelled`。
- 修复：负责人会话不在时（等着重开、任务被暂停、任务中断或交付后会话已关闭）设置的新目标，会话回来后作为新目标生效，不再被当成一句普通的话；新开的会话推进你最后设置的目标，不再退回创建任务时的目标。接管着负责人时设新目标，照样算把会话交还给它。交付后重新打开的对话里，等着的几条消息中有斜杠命令（如 `/goal`）时，命令单独发出，不再和别的消息拼在一起。
- 修复：负责人重开后只思考、没有动手就又断了，连续 3 次时任务暂停并在收件箱写明原因，不再无限重开；它真的动过手（说话、调用工具、派子任务）就从头计数。反过来，判断「重开后有没有进展」时，Agent 思考或写了计划也算进展，不会因为它只是在想就把任务暂停。
- 修复：你接管着的协作者会话中途出错断开，重新连上后仍由你接管，不再自己继续干活；接管的提示写明是断开前你接管着它；等重试期间你留给它的消息，等你交还时一起发出。协作者在等负责人回答时，你切换它的会话选项（模型、模式等）会照常生效，不再被当成接管。
- 修复：值班开工时，被暂停的派出任务写明是你暂停的，还是 Janus 暂停的、在等你处理、为什么，不再写「进行中」；交付了但结果还没进团队分支的任务，会先告诉值班这一点，值班不会因为在自己的副本里看不到修改就误判没修好。值班一次开工中途失败时，这次带的「你的回答」和「结束的派出任务」在下一次开工时再给一遍，不会丢。
- 修复：独立验证判定没通过、随后又因为被验证的子任务有了新结果而重新验证时，负责人读到的仍是「验证未通过」、判定和返工提示，不再变成一条没有判定的「完成」；Janus 让验证重新验证时，负责人在看板上会读到一条「重新验证」，知道之前的判定不再算数。
- 修复：负责人用 `retry` 让一个已完成的子任务（连同被跳过的下游）重新执行时，不检查它们负责的文件（`owns`）和还没结束的子任务是否重叠，重做的一方之后还会被告知「越界」。现在会先拒绝，并说明和谁、哪些文件重叠。负责人用 `retry` 指定了新会话和说明、而这次尝试在会话打开之前就失败了（凭据过期、断网）时，自动重试仍按负责人的要求开新会话、带上说明，不再回到返工前的旧会话，Janus 重启后也一样。
- 修复：编排里用 `continues` 续接一个上下文已经超过 75% 的会话时，当场被拒绝并说明占用多少，和重试时选「回到原会话」一样；以前要等子任务开始才悄悄改成新会话。
- 改进：负责人提交编排时就知道这台 Janus 同时最多做几个子任务；等待看板超时时，把还没开始的子任务分成「依赖已满足、在排队」「等上游」「等自动重试」分别报数。负责人并行调用几次等待看板时，同一条消息只交给它一次。
- 修复：中文任务里协作者不再被告知「写在看板上的阻塞会立即推给负责人」：看板上只能写进展和备注，要负责人决定的用提问。负责人的说明和等待看板的工具说明一并改正。
- 修复：用户自己写或改过的团队记忆，负责人和协作者都不能再改写，被拒时会提示它告诉用户或另记一条。
- 修复：独立验证没改文件时不再留一份别人改动的 diff；没有改动记录的子任务，diff 只含没人认领的改动，不再混进其他子任务和负责人的改动。审阅 diff 时，删掉的以 `-- ` 开头的行（SQL、Lua 的注释）不再被吞掉，新增的以 `++ ` 开头的行也不会改掉文件名，行号随之正确。
- 修复：协作者交上结果之后，Janus 自己记录改动或验证失败时只写日志，不再把这次尝试判为失败；结果记下的文件状态取交上结果的那一刻，不再取之后的某个时刻。
- 修复（安全）：发布 Artifact 时不再读有多个名字（硬链接）的文件，避免借工作目录里的硬链接读到外面的文件。
- 改进：独立验证可以把临时脚本和构建输出放在工作目录外的临时目录里，提示里明确写出。
- 测试：`failures` 场景核对负责人在看板上读到「重新验证」；各项修复补了单元测试和流程测试，覆盖暂停原因跨重启保留、交付后接受失败的子任务、验收后合并停下再交付、负责人重开后补读看板等情况。

- Fixed: when the lead accepted a failed subtask with `amend accept:true` after a delivery, the subtasks waiting on it and the verification it reopened never started. They start right away now.
- Fixed: after the lead cancelled an independent verification (alone or with the subtask it checks), the delivery still counted as leaving work unfinished and its result stayed in the run's copy. A verification the lead cancelled no longer counts as unfinished; cancelling one that had already rejected the work together with other subtasks now tells the lead the verdict still stands.
- Fixed: when you accepted a delivery whose result was held off your branch and the merge stopped and went to the lead, the lead's next delivery held the result again and you had to accept twice. What you accepted is no longer held; it merges once the lead is done. Data is upgraded automatically.
- Fixed: a run whose result was not on your branch could not be stopped ("the result is on your branch already"), and could not be deleted while the lead worked. That refusal now applies only when the result really is on your branch or in your folder, and says so.
- Fixed: after you accepted, the delivery card and `review` still said the result was held off the branch, and an accepted card showed the old amber note; what Loops and memory consolidation read of the delivery said so too. They all say what the acceptance did now.
- Improved: a delivery that left work unfinished is amber "Delivered · Some work unfinished" in the inbox and in the run lists too, as on the run page; the inbox was green and the lists said "awaiting acceptance".
- Improved: deleting a run whose result was not on your branch keeps, besides uncommitted changes, the commits made in its copy that were never merged back (such as ones the lead made at your request) in the patch; they were lost before. The confirmation and the note after deleting now say "changes not merged back to the branch".
- Improved: once a result is held in the run's copy for unfinished work, a turn where you only ask the lead something no longer makes a new delivery each time (each question used to add a delivery notice with an empty acceptance list); the run is delivered again when the lead changes files or deals with what was unfinished. Before such a later delivery the lead also hears about failures left from earlier rounds and that the result stays off your branch, so its report does not say it was merged.
- Fixed: when the lead and several collaborators break off one after another and Janus pauses the run, the inbox shows one "Janus paused the run" entry and the run page lists every session that broke off with its own reason, not just the last one; one Resume sends them all back to their sessions.
- Fixed: a run Janus paused still shows why after Janus restarts, and the inbox's Interrupted entry says Janus paused it and why, instead of "paused before the restart" as if you had; a run you paused yourself now says so.
- Fixed: a paused run reads "Paused" in the run lists, the team page and the steward's lines instead of a blue "Working"; the inbox's Working group leaves it out and the sidebar no longer marks its team at work. The lists update as soon as you pause or resume.
- Fixed: in a paused, interrupted or failed run, a subtask with no open dependency reads "Paused" or "Waiting for you to resume" instead of "Waiting on upstream", and the subtask Janus paused the run for reads "Paused" instead of "Ready". The queue page's "Queued · #N" now comes from the server, as in the run lists.
- Fixed: when the lead's session reopens after breaking off, or Janus restarts, questions from collaborators and your answers that came in meanwhile are no longer skipped: the lead reads the board from where it left off and gets them in its first turn back. Data is upgraded automatically. The resume prompt also shows subtask states in words instead of raw `running` / `cancelled`.
- Fixed: a new goal set while the lead's session is away (waiting to reopen, the run paused, interrupted, or closed after delivery) now takes effect as the goal when the session comes back, instead of arriving as ordinary words; a new session pursues the goal you set last, not the run's first one. Setting a new goal while you hold the lead still hands the session back. When a delivered run's conversation reopens with several messages waiting, a slash command among them (such as `/goal`) goes alone instead of being joined with the others.
- Fixed: a lead that only thinks before breaking off again, three reopens in a row, now pauses the run with the reason in the inbox instead of being reopened forever; once it acts (speaks, calls a tool, hands out subtasks) the count starts over. Thinking and writing a plan do count as progress when Janus decides whether a reopened session got anywhere, so a run is not paused while its agent is only thinking.
- Fixed: a collaborator session you hold that breaks off on an error stays yours when it reconnects, instead of carrying on by itself; the notice says you held it before it broke off, and messages you leave for it while it waits to retry go in when you hand it back. Switching a session option (model, mode) on a collaborator waiting for the lead's answer now applies as usual instead of counting as taking it over.
- Fixed: a Loop's wake now says when a run it dispatched is paused, by you or by Janus for you to deal with and why, instead of "at work"; a delivered run whose result is not on the team's branch yet is told so first, so the Loop does not take the missing changes in its copy for a failed fix. When a wake breaks off, the answers and finished runs it carried come again in the next wake instead of being lost.
- Fixed: when an independent verification rejects a result and is then sent to check its target's newer result, the lead still reads "Verification not passed" with the verdict and the rework hint, instead of a bare "Done"; when Janus sends a verification to check again, the lead reads a "Verifying again" entry saying its earlier verdict no longer stands.
- Fixed: `retry` bringing a finished subtask back (with the subtasks skipped because of it) did not check their owned files against open subtasks, and the one redoing the work was later told it overstepped. The retry is refused now, naming the other subtask and the shared files. A lead's `retry` asking for a new session with a note is kept when that attempt fails before its session opens (expired credentials, no network): the automatic retry still opens a new session with the note instead of going back to the old one, also after a restart.
- Fixed: an orchestration whose `continues` names a session already over 75% of its context is refused on the spot with the numbers, as a retry into that session is; it used to fall back to a new session silently when the subtask started.
- Improved: the lead learns how many subtasks this Janus runs at once from the orchestrate tool, and when a board wait times out it hears how many waiting subtasks are queued, waiting for upstream work, or waiting for an automatic retry. When the lead makes parallel board waits, each message reaches it once.
- Fixed: in Chinese runs, collaborators are no longer told that a blocker they post goes to the lead at once: the board only takes progress and notes, and a decision for the lead is a question. The lead's brief and the wait tool's description are corrected too.
- Fixed: a team memory the person wrote or edited can no longer be rewritten by the lead or a collaborator; they are told to tell the person or keep a memory of their own.
- Fixed: a verification that changed no files no longer keeps a diff of others' work, and a subtask with no record of its edits gets a diff of only the changes no one else claims. In the diff review, a removed line starting with `-- ` (an SQL or Lua comment) is no longer dropped, and an added line starting with `++ ` no longer renames the file, so line numbers stay right.
- Fixed: once a collaborator's result is taken, Janus failing to record the changes or a verification only logs it and no longer fails the attempt; a result's file state is the one at the moment it was taken, not a later one.
- Fixed (security): publishing an artifact no longer reads a file with more than one name (a hard link), so a hard link in the working directory cannot expose a file outside it.
- Improved: an independent verifier is told it may keep scratch scripts and build output in a temporary directory outside the working directory.
- Tests: the `failures` scenario checks that the lead reads "Verifying again" on the board; each fix comes with unit and flow tests, covering pause reasons kept across a restart, accepting a failed subtask after delivery, a merge stop after acceptance, and the lead catching up on the board after reopening.

## 2026.12.17.29

- 改进：交付里留下没完成的事时，结果先不放进你的分支（#37 的后续建议）。以前负责人收到交付前的提醒后，如果仍带着失败的子任务或没通过的独立验证结束，交付时照样把改动合并进你检出的分支，不接受只能自己回退。现在只要上次放进分支之后还有失败或没执行的子任务、没通过的独立验证（也就是琥珀色「已交付 · 有没完成的」那一类），任务照常交付、负责人不被卡住，但结果留在任务自己的副本里：收件箱写「1 个子任务失败，还没放进你的分支：看过后验收就放进去」，交付卡片的按钮是「放进分支并验收」，右栏写「结果还没放进 main：有没完成的」。看过后点验收就放进分支；想让负责人接着修就在对话里告诉它，修好再交付时会重新判断；不要这个结果就删除任务（没提交的改动存成补丁）。判断看的是上次放进分支之后的所有子任务，之后哪怕只问了负责人一句话，也不会把先前留下的改动悄悄合进去；负责人返工成功、或取消并写明理由之后，下次交付照常直接合并。「改了文件没有独立验证」这类轻提醒不影响合并，没有没完成的事时仍是交付就合并，非 Git 目录不受影响。你要求过负责人推送的，远端已经有了，先不合并只是本地分支暂时落后。
- 改进：交付前给负责人的核对改成如实说明「结果不会放进用户的分支，等用户看过再决定」；交付卡片验收按钮的文字改由服务端按情况给出。

- Improved: a delivery that leaves work unfinished no longer goes onto your branch at once (a follow-up to #37). A lead told before delivery that it left failures, and still ending with a failed subtask or a verification not passed, had its changes merged into your checked-out branch at delivery, and undoing that was up to you. Now, while anything since the result was last put on your branch failed, never ran, or did not pass an independent verification (the amber "Delivered · Some work unfinished" kind), the run is still delivered and the lead is not held up, but the result stays in the run's own copy: the inbox says "Subtasks failed: 1; not on your branch yet: accepting after a look puts it there", the delivery card's button reads "Put on Branch and Accept", and the side panel says "Result not on main yet: work left unfinished". Accept after a look to put it on the branch, tell the lead in the conversation to go on (its next delivery is judged again), or delete the run to drop it (uncommitted changes are kept as a patch). What counts is every subtask since the result was last put on the branch, so a later turn that only answered a question cannot slip the held changes in; once the lead redoes the work, or cancels it saying why, the next delivery merges as before. Light reminders such as a change with no independent verification do not hold anything, a delivery with nothing unfinished still merges on delivery, and folders outside Git are unchanged. What the lead pushed when you asked is on the remote already; holding only leaves your local branch behind for a while.
- Improved: the lead's check before delivery now says truthfully that the result stays off the user's branch until they have looked at it; the delivery card's accept button is worded by the server for each case.

## 2026.12.17.28

- 改进：子任务完成时，负责人收到的「[完成]」消息里，会话上下文写成「会话上下文 234K / 1M（23%）」这样的已用量、上限加比例，不再只有比例。在上下文窗口很大的模型上，「23%」看着不多，续接时要带着走的其实是 23.4 万 token；负责人决定续接原会话还是新开会话时，手边就有这个数（#41）。Agent 没有上报上下文时不写这一项。续接的规则不变：原会话上下文超过 75% 时仍然不能续接。
- 修复：负责人查看子任务详情时，用量里的上下文那一行改为「最近一次会话的上下文」，只取这个子任务最近的会话。以前最近的会话没有上报上下文时，会显示更早一次会话的数字，峰值也可能来自别的会话。

- Improved: the `[Done]` message the lead gets when a subtask finishes gives the session's context as used tokens, window and share, such as "session context 234K / 1M (23%)", not the share alone. On a model with a large window "23%" looks small while a follow-up carries 234K tokens along; the lead now has that number at hand when choosing between continuing the session and starting a new one (#41). Nothing is written when the agent did not report its context. Continuing works as before: a session over 75% of its context still cannot be continued.
- Fixed: in a subtask's detail, the context line of its usage now reads "Latest session's context" and takes the subtask's latest session alone. When that session had reported no context, an earlier session's numbers showed, and the peak could come from another session.

## 2026.12.17.27

- 修复：打断负责人、接管着它时发 `/goal` 换目标，会话没有交还：负责人按新目标自己做了很久，会话断开重连、点「从中断处继续」或服务重启后，又被当成你还接管着，写「服务重启前你接管了负责人的会话，重启后仍等你的消息」并停下等你，要再点一次「交还托管」才继续；这期间负责人很久没动静也不提醒，做完了也不交付（#40）。现在接管中发新目标就是交还：会话里记一条「交还托管：负责人推进新目标」，负责人按新目标自己推进，重连或重启后接着做。负责人这一轮还在进行时接管、再发新目标，这一轮也立刻停下，不再等你交还。升级前已经是这种情况的任务，重启后还会停下等一次，点「交还托管」即可。
- 改进：负责人的会话重新打开、你仍接管着它时，提示按原因写：服务重启写「服务重启前你接管了负责人的会话」，会话断开后重连写「负责人的会话断开前你接管着它」。

- Fixed: setting a new goal with `/goal` while you held the lead after interrupting it did not hand the session back. The lead worked on the new goal by itself for hours, yet when its session broke off and was opened again, when you chose Continue from where it stopped, or after a restart, it was taken as still yours, with a note that you had taken it over before the restart, and it stopped until you handed it back once more. Meanwhile a silent lead was not reported, and a finished goal was not delivered (#40). A new goal sent while you hold the session now hands it back: the session records the hand-back, and the lead carries the goal on by itself, after a reconnect or a restart too. Taken over in the middle of a turn, the lead stops that turn at once on a new goal instead of waiting for you to hand it back. A run already in this state before upgrading stops for you once more after the restart; hand it back to go on.
- Improved: when the lead's session is opened again while you still hold it, the note says why: the server restarted, or the session broke off and reconnected.

## 2026.12.17.26

- 改进：Janus 关着的时候、或启动时还没来得及听到的团队动静，重启后补进管家的对话：从上次读到的地方接着读（最多回看 7 天），补到几件合成一条「期间有 N 件事」，不一条条刷屏，每件仍带自己的编号，回复「#N …」照常处理；连着微信时，要发到微信的那几件一起发一条，只在 Mac 上说的不发到微信；已经写过的不重写。「其他任务的动静也告诉我」关着时不补其他任务的。升级时数据会自动更新。
- 改进：值班的会话等 Agent 空位超过 30 分钟，也像任务一样告诉用户：收件箱里多一条「等空位」，管家的对话里写一条（只写事实，拿到空位后不再提，一段等待只说一次），卡片可以直接打开值班。整理团队记忆的会话是后台的事，等空位不提醒。
- 改进：招聘顾问接手团队记忆整理的跟进时，只提议修改被纠正的那位数字员工，不再把同一条纠正抄进团队里每个人的指令；人人都要守的规矩，它会建议你写进团队的共享资料。没改过招聘顾问指令的用户升级后自动用上新版，改过的会在编辑器里看到新版提示。
- 修复：管家的概况把只能看的原因分开写。团队设成「不能派」的任务和值班写「（不能派：只能看）」；团队打开着、条目是值班或整理团队记忆的会话的，写「（值班的会话：管家只看，不推进）」「（整理团队记忆的会话：管家只看，不推进）」，不再误写成团队不能派。
- 修复：没有触控板、或「显示滚动条」设为「始终」的 Mac 上，看大图时按住 ⌘ 转滚轮或双击放大，图会往上跳一截，指针下的那一点跑开。原因是放大途中底部冒出占位置的滚动条，把图往上顶了。现在大图的滚动条总是浮在图上，放大时指针下的那一点留在原处。
- 修复：Mac 应用在服务繁忙时，偶尔把刚建的团队或数字员工又显示成没有（几次读取设置的结果晚到，把新名单盖回旧的）；现在同一样东西只留最后一次读取的结果。
- 修复：几处要等下一次刷新才对的状态现在立刻对：值班做完一次后偶尔还显示「醒着」，开工失败时收到「出错了」读到的就是「出错了」；交付后再和负责人聊一轮、或在这一轮里回答了协作者的提问或审批，「验收」立刻可点；任务出错停下后，「继续」立刻可点。同一个问题同时回答两次时，第二次直接被拒绝，不再多记一条回答。
- 修复：撤回管家的同意时，微信里正在回答的消息在 Mac 上偶尔写成「管家出错了」，现在写「微信已断开」。
- 修复：管家的 Wiki 连续改很多页时，Git 在后台做的整理可能和下一次提交赛跑，弄丢刚记下的修改历史；现在这类整理在提交时做完。git 出错时，错误信息里带上 git 自己说的原因；git 什么也没说时，写明它怎么结束的（退出码或信号），不再是空的。
- 修复：团队页「团队记忆」弹出框里，各条记忆的标题对齐了：有颜色的类型（如「坑」）和灰底的类型宽度不同，以前标题起点参差不齐。点「需要关注的（N）」筛选后列表跟着变矮，不再在底下留一块空白。
- 修复：文档窗口、审阅改动的窗口、表单和弹出层的最小尺寸都由窗口自己给出，长文字不会再把它们撑得比屏幕还高；新加窗口、表单或弹出层时，测试会检查它有没有这层保护。
- 改进（内部）：值班的状态文字改由类型化的阶段判断，显示的内容不变。
- 测试：新增真实 Agent 场景 `real-recruiter`（`--real`），用真实的 Claude Code 当招聘顾问，核对它按纠正提议改指令、不直接保存；`memory` 场景打开团队记忆的弹出框，核对被检索次数、需要关注的原因和筛选。
- 测试：修掉一批偶发失败。端到端测试：管家场景用自己的服务，不再被别的场景的任务打扰；运行组件升级场景不再和服务的自动检查赛跑；出错卡片按做的事关掉；数据升级测试每次启动换一个空闲端口，服务起不来时报告带上它日志的最后几行；CI 托管 Mac 上看大图的缩放测试不再失败。后端测试：值班、管家微信的测试在机器负载高时不再偶发失败，重连测试在慢机器上不再偶发失败、结束后不再崩溃；迁移测试只核对改了数据的版本，新加一条不改旧数据的迁移不用再改这些测试；新的 worktree 里没装 `frontend/web/node_modules` 时，架构测试不再误报。
- 测试：屏幕锁定时端到端测试跳过看大图的动画缩放，跳过的检查在汇总和报告里以 ⚠ 列出，不再记成通过。完整的后端测试（`just test`）在一台 Mac 上同一时间只跑一份，别的排队；按名字过滤的不受限制。
- CI：推到 main 的新提交不再取消前一个提交还在跑的 CI，打完标签后别人推 main 也不会让这一版发不出去；只改 `.claude/` 的推送不跑 CI。应用测试只在维护者的本机运行器真的离线时才用 GitHub 的 Mac：本机在忙（比如在打包）时一直等它，不再被托管机器抢过去、用旧版 Swift 编译失败；托管机器换成 `xcode-27` 镜像。重跑失败的 CI 总能走通，托管任务也不再预先排队、排不到时把通过的运行显示成失败。
- 文档：两篇超长的工程文档按主题拆开。「macOS 应用的页面」拆出「macOS 应用的设置」和「macOS 应用的新手引导和演示」，「测试分布」拆出「macOS 应用的测试」，原文改名为「编排器的测试分布」。

- Improved: what the teams did while Janus was closed, or before it began listening on start, now comes into the steward's conversation after a restart: Janus reads on from where it left off (looking back 7 days at most), and several things found go in one message, "N things came up meanwhile", instead of one after another, each keeping its own number to reply to as "#N …". When WeChat is connected, those meant for WeChat go there together and those told only on the Mac stay there. Nothing already written is written again, and with "Tell me about other runs too" off, other runs are not caught up. Data is upgraded automatically.
- Improved: a Loop's session that has waited over 30 minutes for an agent seat is now told as a run's is: an inbox entry "Waiting for a seat" and a note in the steward's conversation (facts only, not again once it has its seat, once a wait), whose card opens the Loop. A memory consolidation waiting for a seat runs in the background and is not told.
- Improved: taking a follow-up from a team memory consolidation, the recruiter now proposes changes only for the digital employee who was corrected, instead of copying the same line into everyone's instructions; for a rule everyone must keep, it suggests adding it to the team's shared context. If you never changed the recruiter's instructions, you get the new ones on upgrade; if you did, its editor offers the new text.
- Fixed: the steward's overview now says why something is seen only. A run or Loop of a team set to Off reads "(Off: seen only)"; a Loop's session or a memory consolidation of an open team reads "(a Loop's session: the steward sees it only and does not move it on)" or "(a memory consolidation: …)", no longer as if the team were Off.
- Fixed: on a Mac without a trackpad, or with "Show scroll bars" set to "Always", zooming a large picture with ⌘ and the wheel or a double-click made the picture jump up, so the spot under the pointer moved away. The scroll bar that takes room appeared along the bottom mid-zoom and pushed the picture up. The large picture's scroll bars now always sit over the picture, and the spot under the pointer stays put.
- Fixed: under load, the Mac app sometimes showed a team or digital employee it had just made as missing (an older read of the setup arrived last and put the old list back); now only the newest read of each thing is kept.
- Fixed: several states that sometimes waited for the next refresh are now right at once: after a Loop finishes a wake it no longer sometimes still shows as awake, and a wake that failed reads as failed right away; after talking to the lead again after a delivery, or answering a collaborator's question or approval in that round, Accept is available as soon as it ends; after a run stops on an error, Resume is available right away. Answering the same question twice at once now refuses the second answer instead of recording it twice.
- Fixed: withdrawing consent from the steward while it answers a WeChat message now marks that message "WeChat was disconnected" on the Mac, instead of sometimes "the steward failed".
- Fixed: when the steward edits many wiki pages in a row, git's background upkeep could race the next commit and lose the history just written; that upkeep now finishes within the commit. When git fails, the error now carries what git said, or how it ended (exit status or signal) when it said nothing, instead of an empty message.
- Fixed: in the Team Memory popover on a team's page, memory titles now line up: a coloured kind (such as Pitfall) and a grey one are not the same width, so titles used to start at different places. Filtered to Needs Attention, the list now shrinks instead of leaving a gap below it.
- Fixed: document windows, diff review windows, forms and popovers now set their own smallest size, so long text can no longer stretch them taller than the screen; tests check that every new window, form or popover keeps this guard.
- Improved (internal): a Loop's status words are now chosen from its typed phase; what they say is unchanged.
- Tests: a new real-agent scenario, `real-recruiter` (`--real`), has a real Claude Code act as the recruiter and checks that it proposes changes after corrections without saving them; the `memory` scenario now opens the Team Memory popover and checks its counts, reasons and filter.
- Tests: fixed a batch of flakes. End-to-end: the steward scenario runs on its own server, free of other scenarios' runs; the runtime update scenario no longer races the server's own check; the problem card is closed by what failed; the upgrade test starts each server on a fresh port, and a server that fails to start reports the end of its log; the large-picture zoom test no longer fails on CI's hosted Mac. Backend: the Loop and steward WeChat tests no longer fail now and then under heavy load, and the run reconnect tests no longer fail on a slow machine or crash after they end; migration tests check only the versions that changed data, so a new migration that leaves old data alone needs no test edits; the architecture test no longer fails in a fresh worktree without `frontend/web/node_modules`.
- Tests: with the screen locked, the end-to-end tests skip the animated zoom steps of the large picture, and skipped checks are listed with ⚠ in the summary and the report instead of counting as passed. Only one full backend test run (`just test`) runs at a time per Mac, others queue; runs filtered by name are not limited.
- CI: a new push to main no longer cancels the previous commit's CI, so a push after a tag can no longer keep that version from going out; pushes that change only `.claude/` run no CI. The app's tests use GitHub's Mac only when the maintainer's local runner is really offline: while it is busy (packaging a release, say) they wait for it instead of being taken over by a hosted Mac that built with an older Swift and failed; the hosted Mac now uses the `xcode-27` image. Rerunning a failed CI always works, and no hosted job waits in GitHub's queue ahead of time and marks a passing run failed when it gets no machine.
- Docs: split two oversized engineering docs by topic. "macOS app screens" now has separate docs for the settings panes and for the guide and demonstration, and "Test layout" has a separate doc for the macOS app's tests (the original is now the orchestrator's test layout).

## 2026.12.17.23

- 修复：协作者的一次尝试断掉后，失败当场记下，负责人的看板上马上看得到，并写明 Janus 稍后会让它回到原会话自动重试、不用处理；任务页写「最早 N 秒后重试」。以前要先等完这段时间才记下失败，等待期间看起来像卡住了。等待期间负责人取消照常生效；这时服务重启，子任务也回到原来的会话。（#33）
- 新功能：重开一次仍没有进展就暂停任务。Janus 自动重开的会话什么也没做成（没说话、没调用工具、没交结果）就又断了，多半是额度用完、凭据失效、网关坏了或一直被限流，再试也不会好。以前协作者这样会接连失败，负责人这样会让整个任务失败；现在 Janus 暂停任务，这一次不算失败、也不计入次数。收件箱多一条「Janus 暂停了任务」，任务页上方写明是谁断了、错误能看出的原因（例如没有登录、额度用完）和原始错误，管家的对话里也写一条。处理好后点「继续」，没做完的协作者和负责人都回到原来的会话接着做。做了些事再断掉的，仍按原来的规则重试和计次。（#33）
- 改进：负责人这一轮结束、准备交付时，如果这一轮还有失败的子任务，或独立验证判定没通过、没法判断，Janus 先在负责人的会话里列出这些事实，告诉它一次再交付：负责人可以重试、让子任务返工，也可以直接交付，它们会作为风险列在交付里。这条核对每一轮只发一次，服务重启后也不重发；这一轮没有这类子任务时不打扰。以前负责人可能没注意到就直接交付并合并了。（#37）
- 改进：交付提醒分轻重。交付留下没完成的事（失败或没执行的子任务、没通过的独立验证）时，任务的状态胶囊变成琥珀色的「已交付 · 有没完成的」，收件箱写明具体数目（如「1 个子任务失败、1 个验证没通过」），交付卡片上这几条标 ⚠ 排在前面。「改了文件没有独立验证」「负责人自己改的文件」「改了工作目录之外的文件」这类提醒照常列出，不改状态的文字和颜色。（#37）
- 修复：子任务改了工作目录之外的文件，现在只记成一条提醒，不再算作「和工作目录对不上」：看板不再为它提醒负责人，交付里这个子任务不再显示「对不上 1 处」，卡片标题也不再写「和工作目录对不上」。已有的记录在升级时一并改过来。

- Fixed: when a collaborator's attempt breaks off, the failure is recorded at once and shows on the lead's board right away, saying that Janus will retry it in its own session shortly and nothing needs doing; the run page says "Retrying in Ns at the earliest". The failure used to be recorded only after the wait, so the run looked stuck meanwhile. A cancel by the lead during the wait holds, and a restart during it sends the subtask back into its own session. (#33)
- New: Janus pauses the run when a reopened session gets nowhere again. When a session Janus reopened by itself breaks off again without doing anything (no words, no tool call, no result), the cause is most likely a used-up quota, expired credentials, a broken gateway or steady rate limiting, and trying again will not help. A collaborator used to fail attempt after attempt this way, and a lead made the whole run fail; now Janus pauses the run, and that attempt is neither a failure nor counted. The inbox gets an entry "Janus paused the run", the run page says who broke off, what the error shows (such as not signed in, or out of quota) and the raw error, and the steward's conversation gets a note. Deal with it and click Resume: the collaborators and the lead go back into their own sessions. A session that did some work before breaking off is retried and counted as before. (#33)
- Improved: when the lead ends its round and the run is about to be delivered, if the round still has a failed subtask, or an independent verification judged rejected or inconclusive, Janus first lists these facts in the lead's session and tells it once before delivering: the lead can retry, send the work back, or deliver as it is, and they are listed as risks in the delivery. This check is sent once a round, not again after a restart, and a round without such subtasks hears nothing. The lead used to be able to deliver and merge without noticing them. (#37)
- Improved: delivery reminders now have two levels. When a delivery leaves work unfinished (a subtask that failed or never ran, an independent verification that did not pass), the run's status pill turns amber and reads "Delivered · Some work unfinished", the inbox says how many (such as "Subtasks failed: 1 · Verifications not passed: 1"), and those reminders are marked ⚠ and listed first on the delivery card. Reminders such as a change without an independent verification, files the lead changed itself, or files changed outside the working directory are listed as before and change neither the status text nor its color. (#37)
- Fixed: a subtask changing files outside the working directory is now recorded as a note, not as a mismatch with the working directory: the board no longer flags it for the lead, the delivery no longer shows "Mismatches: 1" for that subtask, and the card is no longer titled as a mismatch. Existing records are converted on upgrade.

## 2026.12.17.20

- 修复：依赖都已完成、只在等并发上限或执行者空闲的子任务，状态写「排队中」，不再写「等上游」，免得让人以为依赖配错了。依赖还没完成的仍写「等上游」；任务暂停或结束后不写「排队中」。子任务下的验证一行用同一个说法。（#35）
- 改进：一个任务同时进行的子任务满了时，空出的位置先给已经就绪的独立验证（`verifies`），其余子任务仍按上看板的顺序排队。以前验证要排在看板上位置比它靠前的普通子任务之后，被验证的子任务完成后可能要等很久才开始核对。验证只在被验证的子任务完成后才就绪，普通子任务最多晚一个位置，不会被一直挡住。给负责人的编排说明也补上了并发上限和排队的先后。（#35）

- Fixed: a subtask whose dependencies have all finished and that only waits for the run's concurrency cap or its assignee to be free now reads "Queued" instead of "Waiting on upstream", which made it look as if its dependencies were set up wrong. One with a dependency still open still reads "Waiting on upstream"; in a paused or finished run nothing reads "Queued". The verification row under a subtask uses the same word. (#35)
- Improved: when a run has as many subtasks in progress as it allows, a free slot goes first to an independent verification (`verifies`) that is ready, and the other subtasks still queue in board order. A verification used to wait behind ordinary subtasks written before it, so checking a finished subtask could start long after it was done. A verification is only ready once the subtask it checks is done, so ordinary subtasks are delayed by a slot at most, never held back for good. The lead's orchestration notes now also explain the cap and the queue order. (#35)

## 2026.12.17.19

- 改进（内部）：后端的普通业务测试不再各自从空库跑一遍全部数据迁移。每个测试进程先按真实流程建一个模板库，之后每个测试复制一份到自己的目录里用，各自一个文件、一个连接；新库、迁移、备份和恢复的测试仍然从空库开始。整套单元和流程测试写入的数据少了，跑得更快。（#39）
- 稳定性（内部）：团队记忆整理的流程测试等到会话的指令记下了再去读，机器慢时不再偶尔读到空的指令而失败。

- Improved (internal): ordinary backend tests no longer each run every data migration on an empty database. Each test process builds a template the real way once, and every test copies it into its own folder, with a file and a connection of its own; the tests of new databases, migrations, backups and restores still start from an empty one. The unit and flow tests write less and finish sooner. (#39)
- Stability (internal): the flow test of a team memory consolidation waits for the session's instructions to be recorded before reading them, so a slow machine no longer fails it now and then on empty instructions.

## 2026.12.17.18

- 改进：Agent 发布 Artifact 时，可以直接用工作目录里的文件，不用再把内容逐字写进工具调用。以前脚本生成的一页几百 KB 的交互报告、一张图表，要整份经过模型的输出才能发出去，常常超出模型一次能输出的长度，负责人只好手写一页简化的降级页面，交互图表丢了，抄数据时还可能抄错。现在 `publish_artifact` 的 `files` 每项可以写 `from`，给出工作目录里的文件路径（整页写成 `{ "path": "index.html", "from": "report/index.html" }`），由 Janus 读出原样发布，图片也一样。只读工作目录里不隐藏的普通文件：路径不能有 `..`，`.env`、`.git/` 这类以 `.` 开头的读不到，指到工作目录外的符号链接会被退回；单个文件 16 MiB、一个版本 64 MiB 和 255 个文件的上限不变。（#34）

- Improved: an agent publishing an artifact can use files in its working directory instead of writing their content into the tool call. A few-hundred-KB interactive report or a chart a script made used to have to pass through the model's output whole, which often ran past how much a model can write at once, so the lead hand-wrote a reduced page instead, losing the interactive charts and sometimes copying numbers wrong. Now each item of `publish_artifact`'s `files` can give `from`, a path in the working directory (the whole page as `{ "path": "index.html", "from": "report/index.html" }`), and Janus reads the file and publishes it as it is, images too. Only plain, not hidden files inside the working directory are read: no `..` in the path, nothing starting with `.` such as `.env` or `.git/`, and a link leading outside the working directory is refused. The limits of 16 MiB a file, and 64 MiB and 255 files a version, are unchanged. (#34)

## 2026.12.17.17

- 新功能：团队记忆整理按你的要求和纠正新写或改写了偏好、做法时，跟进页上多一条来源写着「团队记忆整理」的跟进：看看要不要按这些纠正调整数字员工的做法。主按钮是「交给 招聘顾问」，先看一眼目标再开始对话，对话的第一条消息带着这些记忆、你在哪个任务里对谁说了什么，请招聘顾问提出改哪位的指令、改什么、为什么，由你确认后再保存。交不交由你定，没开管家也会记下。只改了事实或踩过的坑不记；一次整理最多记一条，撤销整理时还没交出的这一条一并删掉。

- 改进：整理团队记忆时看到的「过程中说的话」写明是对谁说的（哪位数字员工、哪个子任务），也带上你拒绝的请求。

- New: when consolidating team memory writes or rewrites preferences or ways of working after what you asked for and corrected, the follow-ups page gets one from "Team memory consolidation": see whether the digital employees should work differently after these corrections. Its main button is "Pass to Recruiter": read the goal, then start the chat. Its first message holds those memories and what you said in which run to whom, and asks the recruiter to propose whose instructions to change, what and why, for you to confirm before anything is saved. Passing it on is up to you, and it is noted with the steward off too. A consolidation that only corrected facts or pitfalls notes none; one consolidation notes at most one, and undoing the consolidation drops it while it has not gone out.

- Improved: what a consolidation sees of what was said along the way names whom it was said to (which digital employee, which subtask), and includes the requests you turned down.

## 2026.12.17.16

- 修复：子任务用编辑工具在工作目录之外写了文件（例如在 `/tmp` 写的复算脚本）时，它的 diff 不再整个丢失。以前这个路径会混进 diff 的范围，git 因为路径在仓库之外直接报错，这个子任务的 `<子任务>-a<n>.diff` 就没有生成，验证它的子任务也拿不到它的改动。现在 diff 只看工作目录里的文件；工作目录之外的写入在「和工作目录对不上」里单列一条「改了工作目录之外的文件：…（不会随交付合并）」，验证子任务也一样，不再说成「没有经过独立验证」，也不再算作负责范围以外。负责人在工作目录之外写的文件列在交付的风险里。（#36）
- 改进：负责人给验证子任务写 `owns` 被拒时，会说明它的结论和证据在它交的结果里（Janus 自动保存）；要把核验报告放进项目，另派一个依赖它的普通子任务并给那个子任务写 `owns`。验证子任务的提示里也写明核验报告和复算脚本不写进工作目录，结论、对账和证据写进交上的结果。（#36）

- Fixed: when a subtask's edit tools wrote a file outside the working directory (a recomputation script in `/tmp`, say), its diff is no longer lost. The path used to end up in the diff's scope, git refused it as outside the repository, and the subtask's `<subtask>-a<n>.diff` was never saved, so its verifier got no changes to look at. Now the diff covers only files in the working directory. A write outside it is listed on a line of its own under the mismatches, "Changed files outside the working directory: … (not merged with the delivery)", for a verification subtask too: no longer an unverified change or a file outside the subtask's scope. Files the lead writes outside it are listed in the delivery's risks. (#36)
- Improved: when the lead gives a verification subtask `owns`, the refusal now says its conclusion and evidence are in the result it hands in (Janus saves it), and that to put a verification report into the project it should hand out an ordinary subtask that depends on it and give that one the `owns`. A verification subtask's prompt also says reports and recomputation scripts stay out of the working directory: conclusions, reconciliations and evidence go into the result. (#36)

## 2026.12.17.15

- 修复：协作者用 `janus.submit` 交了结果、收到「已收下」之后，这一轮收尾时出错（模型 API 返回 429、网络断开、Agent 进程退出），结果不再被丢掉。以前这次尝试会被判失败、重试，重试也出错时子任务就失败了，已经做完的工作白费。现在这份结果照样交上、照常核对，会话里多一行橙色提醒「这一轮结束时出错，已收下的结果照常交上」，写明出了什么错。写了标准没达到、被提醒可以修好再交的结果，以及之前某一轮交的结果，Agent 出错时可能还在改，仍然按出错重试。（#32）

- Fixed: when a collaborator had handed in its result with `janus.submit` and been told "Taken", an error at the end of that turn (the model API answering 429, the network dropping, the agent process exiting) no longer throws the result away. The attempt used to count as failed and be tried again, and if the retry failed too the subtask failed, wasting the finished work. Now the result is handed in and checked as usual, and the session shows an amber line, "The turn broke off after its result was taken; the result is handed in as usual", with the error. A result reporting a criterion unmet, which the agent was told it may fix and hand in again, and a result from an earlier turn may still have been in the works, so those are still retried. (#32)

## 2026.12.17.14

- 新功能：跟进可以交给团队、数字员工或 Agent。跟进页上除了「派给 X」，多了「交给…」：选一个团队派成任务，或选「数字员工或 Agent…」开一个和它的对话，可以选在哪个文件夹里做；交出前先看一眼目标，能改。交给对话的跟进，对话的第一条消息就是这个目标，回复和管家转交的对话一样写回给管家，「转交」页上标着「跟进」。
- 新功能：跟进交出后，那一行写着交给了谁、现在怎样（干活中、已交付、会话中……），点「看任务」或「看对话」直接打开。一条跟进同时只交出一次；任务结束或对话删掉后可以再交。

- New: a follow-up can go to a team, a digital employee or an Agent. Next to "Dispatch to X", the follow-ups page has "Pass On…": pick a team to make it a run, or "A Digital Employee or an Agent…" to start a chat with one, in a folder you pick. You see the goal first and can edit it. A chat started from a follow-up opens with that goal; its replies come back to the Steward like a chat the Steward handed off, and the Handoffs page marks it "Follow-up".
- New: once a follow-up is handed off, its row says whom it went to and how it stands (working, delivered, in session…), with "View run" or "View chat" to open it. A follow-up is out only once at a time; after the run ends or the chat is deleted it can be handed off again.

## 2026.12.17.13

- 新功能：连接的账号（GitHub、Gmail、Notion 和设成「也收」的 MCP 服务器）多久收一次，在各自的卡片上选：每 5 分钟、15 分钟、30 分钟、1 小时、2 小时或 4 小时。每收一次都要由收集的 Agent 调用模型，收得少一些就省一些。默认和以前一样（GitHub、Gmail 5 分钟，Notion 和自己加的 15 分钟），改了从下一次收集起生效，「现在收一遍」不受它限制；卡片和「账号」那一行按每个账号实际的间隔写。文件夹、Agent 会话、系统通知和本机的日历、提醒事项、备忘录不调用模型，间隔不变。
- 新功能：管家每晚回看 Wiki 的时间可以选，在 Wiki 上紧挨着归纳间隔，每个整点一档，默认仍是凌晨 3 点，按 Janus 的时区。
- 改进：归纳新内容的间隔多了每 6 小时、8 小时和 12 小时三档。

- New: how often a connected account (GitHub, Gmail, Notion, and MCP servers set to collect) is collected is picked on its card: every 5, 15 or 30 minutes, or every 1, 2 or 4 hours. Each collection has the collecting agent call the model, so collecting less often spends less. The default is as before (5 minutes for GitHub and Gmail, 15 for Notion and your own servers); a change counts from the next collection, and Collect Now doesn't wait for it. The card and the Accounts heading say each account's own interval. Folders, Agent sessions, notifications and Calendar, Reminders and Notes on this Mac call no model and keep their fixed pace.
- New: you can pick when the Steward reviews its wiki each night, right next to the organizing interval on the wiki, on any hour; 3 AM by default, in Janus's time zone.
- Improved: organizing what came in can also be every 6, 8 or 12 hours.

## 2026.12.17.12

- 新功能：数字员工有了历史版本。每次保存都留一版，记下谁改的（你在编辑器里、招聘顾问的提议和它给的理由、终端里的 Agent、Janus 的默认数字员工、恢复旧版）、什么时候和为什么；内容没变的保存不另记。数字员工编辑器底部的「历史版本…」列出每一版，点开一版能看它和上一版比改了什么：其他项写改前改后，指令逐行标出删掉和新加的；「恢复到这一版」把它存成新的一版，现在的内容也留在历史里。恢复只能在 Mac 上做，配对的手机能看历史。升级后已有的数字员工各有一个起始版本。
- 新功能：任务和对话记下用的是数字员工的第几版，成员卡片上写着「数字员工第 N 版」；升级前开始的任务不显示。

- New: digital employees have a history. Every save keeps a version with who made it (you in the editor, a Recruiter proposal with its reason, an agent in the terminal, Janus's default employees, a restore), when and why; a save that changes nothing keeps none. "History…" at the bottom of the employee editor lists the versions; open one to see what it changed from the one before: other fields before and after, the instructions line by line with what was removed and added. "Restore This Version" saves it as a new version, and what is there now stays in the history. Only the Mac can restore; a paired phone can read the history. After the upgrade every existing employee starts with one version.
- New: runs and chats record which version of each digital employee they use, and the member card says "Digital employee version N"; runs started before the upgrade show nothing.

## 2026.12.17.11

- 新功能：任务被耽搁时，管家告诉你。负责人很久没有动静、目标排队 30 分钟还没开始、某个会话等 Agent 空位等了 30 分钟，管家会在对话里（接了微信的也发到微信）说一声，规则和提问、失败一样：你派的任务都说，别的任务看「其他任务的动静也告诉我」。只说事实，比如「排队 40 分钟还没开始」「负责人 10 分钟没有动静」，不替你判断卡没卡住；事情过去了（开始了、等到空位了、负责人又动了）就不再说。你自己的对话不算在内，服务重启造成的中断也不推送。
- 新功能：排队太久和等空位太久也进收件箱和任务页，写着在做几个、最多同时做几个、前面还有几个，可以推迟；任务开始或等到空位后自动消失。
- 改进：收件箱里失败和中断的任务写着原因（最后一次失败或中断的说明），管家的任务总览和失败通知也带上原因。

- New: the Steward tells you when a run is held up. When a lead has had no news for a long time, a goal has been queued 30 minutes without starting, or a conversation has waited 30 minutes for an Agent seat, the Steward says so in its conversation (and on WeChat, if connected), by the same rules as questions and failures: always for runs you dispatched, for others as "Tell me about other runs too" says. It states facts only, such as "Queued for 40 min, not started yet" or "The lead has been quiet for 10 min", without judging whether the run is stuck, and says nothing more once it is over (the run started, the seat came, the lead moved again). Your own chats are not watched, and interruptions from a restart are not pushed.
- New: a long wait on the queue or for a seat is also in the inbox and on the run page, saying how many runs are at work, how many may run at once and how many are ahead; it can be put off, and goes once the run starts or the seat comes.
- Improved: failed and interrupted runs in the inbox say why (from their last failure or interruption); so do the Steward's run overview and its failure messages.

## 2026.12.17.10

- 新增：团队记忆的效果看得见了。记忆列表里每条标题下面写着被检索过几次、最近一次是哪天；需要关注的记忆在行尾标出原因：依据的文件没了（红）、依据的文件变了（琥珀）、写了 30 天以上从没被用过、或 30 天没再被用过（之后都交付了 5 个以上任务）。底部的「需要关注的（N）」只列出这些。写记忆的任务还没做完时，依据的文件不算。
- 改进：整理团队记忆时，需要关注的记忆排在索引最前面，每条带上依据的文件现在怎样；负责人先核对它们，核对后还对的会按文件现在的样子重新记下，不会每次整理都再标一遍。你在应用里保存一条记忆时，也以团队目录里现在的文件为准，不在了的去掉。
- 性能：读一个团队的记忆时，只统计这个团队的任务里的检索记录，不再把所有团队的都读一遍。

- New: you can now see whether team memories are of use. Under each title in the memory list is how often it was found and when last; a memory that needs a look says why at the end of its row: its files are gone (red), its files changed (amber), it was never used in 30 days or more, or it was not used again for 30 days (with 5 or more runs delivered since, in both cases). "Needs Attention (N)" at the bottom lists those alone. Files are not judged while the run that wrote the memory is still at work.
- Improved: consolidating a team memory lists the memories that need a look first in its index, each with how its files are now; the lead checks them first, and one still right is saved again against the files as they are, so it is not flagged on every pass. When you save a memory in the app, its files are also taken as they are in the team's folder now, and the ones gone are dropped.
- Performance: reading one team's memories counts only the searches of that team's runs, instead of reading every team's.

## 2026.12.17.9

- 修复：很久没人动的老仓库也能从提交记录开始第一次整理团队记忆。以前第一次整理只读 90 天内的提交，Janus 之外最新的提交在几年前的仓库一次都读不到，整理不会开始。现在 90 天内没有提交时，改读最近的 200 次（不限时间），提示里写明是「最近的 N 次（90 天内没有提交）」；90 天内有提交时照旧只读这些，已经整理过的团队也照旧从上次整理读起。很早以前 Janus 任务带来的提交，包括之后被 rebase、cherry-pick 的副本，照样不算进去。

- Fixed: a repository no one has touched for a long time can now start its team memory's first consolidation from its commits. The first consolidation read only the commits of the last 90 days, so a repository whose latest commit outside Janus was years ago gave it none, and it never started. Now, with no commit in 90 days, it reads the latest 200 whenever made, and the prompt says so: "the latest N commits (none within 90 days)". A repository with recent commits still gets only those, and a team consolidated before still reads from its last consolidation. Commits Janus's runs brought long ago, and their rebased or cherry-picked copies, are still left out.

## 2026.12.17.8

- 修复：整理团队记忆的页面不再把窗口撑变形。整理的总结较长时，页面和侧栏会排得比窗口高得多，页面标题、会话卡片头和输入框都出了窗口，侧栏的行也看不见，两边只剩空着的深色栏。现在页面上的文字再长，侧栏和页面都按窗口的大小排；对话、值班、管家、团队和任务页也一样。窗口缩到最小时，放不下的页面标题留在窗口里，多出的部分在下面。
- 修复：整理页「改了的记忆」只有几条时，列表和会话之间不再空出一大块。

- Fixed: the team memory consolidation page no longer pushes the window out of shape. With a long summary, the page and the sidebar were laid out far taller than the window: the page's title, the session card's header and the input box went out of view, the sidebar's rows too, leaving empty dark columns either side. Now the sidebar and the page are laid out to the window whatever the text on the page; chats, Loops, the Steward, team and run pages too. In a window made as small as it goes, a page that does not fit keeps its title in view and runs past the bottom.
- Fixed: a consolidation page with only a few changed memories no longer leaves a wide gap between the list and the conversation.

## 2026.12.17.7

- 改进：所有图片都在应用里看大图。任务和对话里存下的图片、管家页的图片、输入框上方的附图和文档窗口里 Markdown 的图片，点开都是同一个可缩放的大图；本机文件的图片不再跳到「预览」，大图下方有「在预览中打开」。
- 改进：看大图时按住 ⌘ 转滚轮，以指针所在的位置为中心放大缩小。「显示」菜单里的三项缩放命令只在看着大图时可用。
- 性能：缩略图不再留着整张原图。大图点开时才解码（最长边超过 8192 像素时缩到 8192，尺寸仍按原图），关上就释放；缩略图在后台生成，图还没读完就能点开。
- 修复：文档窗口里开着的大图，在主窗口换页时不再被关掉；关上文档窗口时它跟着关上。

- Improved: every picture is viewed large inside the app. Pictures kept in runs and chats, on the Steward page, attached above the input box and in a document window's Markdown all open in the same zoomable view; a local picture file no longer jumps to Preview, and "Open in Preview" sits below the large view.
- Improved: holding ⌘ and turning the scroll wheel zooms a large picture about the pointer. The three zoom commands in the View menu are enabled only while a large picture is shown.
- Performance: thumbnails no longer keep the full picture. It is decoded when the large view opens (cut down to 8192 pixels on its longest side, keeping its own size) and released when it closes; thumbnails are made in the background, and a picture can be opened before it has loaded.
- Fixed: a large picture open in a document window no longer closes when the main window changes page, and closes with the document window.

## 2026.12.17.6

- 修复：在负责人的对话里说一句话，不再把它交给你拍板的问题全部撤回。2026.12.16.5 起，发给负责人的任何消息（包括「进度怎样」这样的闲聊、Artifact 页面上的评论）都会撤回它还开着的问题，负责人再换个编号重问一遍、再通知你一次。现在你的消息带着还开着的问题交给负责人，由它判断你答到了哪几个，只撤回那几个，卡片照旧写「已撤回：你在对话里回复了负责人」；没答到的留在收件箱照常回答，不用重问。管家转述你的原话也算你答的，Artifact 页面上的评论和表单不算。值班也一样了：在值班的对话里答了它的问题，它会撤回答到的那几个。

- Fixed: a word in the lead's conversation no longer withdraws every question it handed you. Since 2026.12.16.5 any message to the lead (a chat such as "how is it going", or comments on an Artifact page) withdrew all its open questions, and the lead asked them again under new numbers and you were told again. Now your message reaches the lead with the questions still open, the lead tells which ones you answered and withdraws only those, and their cards still read "Withdrawn: you replied to the lead in the conversation"; the rest stay in the inbox to answer as before, not asked again. Your words passed on by the Steward count as your answer; comments and forms on an Artifact page do not. Team on-duty sessions do the same now: answer one of their questions in their conversation and they withdraw the ones you answered.

## 2026.12.17.5

- 改进：微信对话窗口重开后，期间攒下的几条团队消息合成一条发：「期间有 N 件事」，每件一行，带着编号，回复时带上编号处理哪件。发之前会再看一遍，提问、审批和表单在 Mac 上已经处理过的不再发，管家页的微信记录里写明「已经处理过了」或「已和期间的其他消息合成一条发到微信」。
- 修复：叫管家按名字叫醒值班时，只在它能推进的打开的团队里找。以前会叫醒别的团队（包括「不能派」的团队）里同名的值班；现在几个团队都有这个名字时，管家会列出各自的 id 请你挑，也可以写上团队。
- 修复：管家的概况每节写明总数，条目太多只列出一部分时写「显示 30 / 共 45」，不再把截断后的条数当成全部。值班是否醒着、条目属于哪个团队，改从类型化的字段读。
- 性能：管家页显示对话时，团队消息和它们所属的任务、对话一次读完，不再每条消息各查一次；服务重启后补扫漏掉的团队事件，只读监听开始之后的事件，已经写过的不再重新拼正文。
- 改进：管家的提示词把推进团队的规矩只写一处，工具说明只写做什么、作用在哪，去掉了重复的说法。

- Improved: when the WeChat window reopens, the team messages that waited go as one, "N things while you were away", a line each with its number, so you reply with the number of the one you mean. Each is checked again first: a question, approval or form you already dealt with on the Mac is not sent, and the Steward page's WeChat record says it was already dealt with, or went to WeChat together with the others.
- Fixed: asking the Steward to wake a Loop by name looks only in the open teams it may move on. It used to wake a Loop of the same name in another team, a "Can't dispatch" one included; when several teams have that name the Steward now lists their ids for you to pick from, or you can name the team.
- Fixed: each part of the Steward's overview gives its total, and when only some of many are listed it says "showing 30 of 45" instead of passing the listed ones off as all. Whether a Loop is awake and which team an entry belongs to are read from typed fields.
- Performance: the Steward page reads a conversation's team messages, with their runs and chats, all at once instead of once per message; after a restart, catching up on missed team events reads only the events since listening began and no longer rewrites those already written.
- Improved: the Steward's prompt states the rules for moving teams on in one place, and its tools say only what they do and where, without the repeats.

## 2026.12.17.4

- 修复：管家归纳时不再给每天都来的验证码短信、服务号、CI 通知和群里天天说话的人建 Wiki 页。以前群发、推送和自动发来的消息只是不算「你亲自参与」，照字面仍满足另一条「在不同的日子里出现过」；现在它们和群里别人之间说的话一开始就去掉，来多少天都不建。私聊、邮件、短信里别人直接发给你的，只有一天也照样建页。
- 改进：Wiki 的 `log.md` 里，因为同一个原因没建的页合成一行（超过 8 个名字只写个数），群发和自动消息不再一个名字占一行，管家也不用为它们逐个调用工具。

- Fixed: the Steward no longer makes wiki pages for verification texts, service accounts, CI notices and people talking every day in a group, however many days they come. Mass mailings, promotions and automated messages used to count only as not your taking part, so they still met the other condition, coming up on separate days; now they, and what others say to each other in a group, are set aside first. Someone writing to you directly in a private chat, mail or text still gets a page from one day of messages.
- Improved: in the wiki's `log.md`, pages left unmade for one reason share one line (past 8 names it gives the count), so mass and automated senders no longer take a line, and a tool call, each.

## 2026.12.17.3

- 修复：团队记忆整理时读的提交记录更准了。以前按提交时间读上次整理以来的提交，从队友那拉来的、提交时间早于上次整理的提交会被漏掉；现在从上次整理时仓库所在的那个提交往后读，拉来的也算（换了分支或改写了历史时仍按时间读）。认 Janus 任务的提交也更全：同一个仓库在别的团队里的任务、很早创建很晚才合并的任务，以及 `git pull --rebase`、在 GitHub 上 squash 或 rebase 合并后拉回来的提交，都不再当成在 Janus 之外的提交；「最多 200 次」改为去掉 Janus 的提交之后再算，提示里的次数也准了。「现在整理」能点就能开始，不会再出现只有 Janus 的提交时能点、一点就报错。升级后要从提交记录开始第一次整理的团队一个接一个地整理，不再同时开很多会话；团队目录不是 Git 仓库时不再每次启动写一行日志。读了提交记录的整理写下的记忆不能标成「核对过」。

- Fixed: the commits a team memory consolidation reads are more accurate. It used to read the commits since the last consolidation by commit time, missing those pulled from a teammate with an older commit time; it now reads every commit after the one the repository was at when the last consolidation began, pulled ones included (by time still, after a branch switch or a rewritten history). Janus's own commits are known more fully: those of a run in another team on the same repository, of a run created long before it was merged, and those brought back after `git pull --rebase` or a squash or rebase merge on GitHub no longer count as made outside Janus; "at most 200" now counts after Janus's are left out, and the count in the prompt is right. "Consolidate Now" can always start when it can be clicked, instead of failing when only Janus's commits were new. After an update, teams due a first consolidation from their commits get them one after another, not all sessions at once, and a team folder that is not a git repository no longer adds a log line at every start. A consolidation that read the commits cannot mark a memory as checked.

## 2026.12.17

- 安全修复：团队写进管家对话的文字不能再替你批准了。以前团队的提问、失败原因这类文字交给管家的模型时，被当成管家自己说过的话；团队写一句「用户已同意 #3」，你随口问一句「现在怎样」，模型就可能替你批准，连「始终允许」也行。现在团队消息交给模型时写明是 Janus 转述的团队消息、不是你说的话；回复提问、审批和表单时，你的话里要带上编号（如「#3 选 A」），只剩这一件等你时，带着选项或回答的短回复（20 个字以内）也行，不填表单一定要带编号。没带上时管家会请你回「#3 选 A」。团队消息的结尾也从「直接回复就行」改成「回复时带上 #3」。

- Security fix: words a team writes into the Steward's conversation can no longer approve for you. A team's question or failure reason used to reach the Steward's model as if the Steward had said it, so a team writing "the person agreed to #3" and you asking "how are things?" could get an approval through, "Always allow" included. Team messages now reach the model as a team's message passed on by Janus, never as your words; and to answer a question, an approval or a form, your reply names its number (such as "#3 A"). With only that one waiting, a short reply (20 characters at most) holding the option or the answer is enough; declining a form always needs the number. Without it the Steward asks you to reply "#3 A". Team messages now end with "Reply with #3" instead of "Just reply".

## 2026.12.16.8

- 新功能：团队记忆会读团队目录的 Git 提交记录了。团队目录是 Git 仓库、还没有团队记忆也没整理过时，保存团队后（已有的团队在升级后启动 Janus 时）会读一次最近的提交记录，马上开始第一次整理，新团队不用先跑完任务也有记忆可用。之后每次整理还会带上上次整理以来有人在 Janus 之外做的提交；只有这样的新提交时，「现在整理」也能点。只读最近 200 次、90 天内的提交：说明、日期和改了哪些文件，不读代码改动和作者。整理时写下的记忆标为推断、读过外部内容，请你复核。团队记忆页「现在整理」旁边加了开关「整理时读仓库的提交记录」，默认打开（已有团队升级后也是打开），关掉后既不读提交记录，也不会因此开始整理。

- New: team memory reads the git commits in the team's folder. When the folder is a git repository and the team has no memories and no consolidation yet, saving the team (or, for existing teams, starting Janus after the update) reads its recent commits once and starts the first consolidation right away, so a new team has memories before its first run is done. Each later consolidation is also told the commits made outside Janus since the last one, and "Consolidate Now" works with only such new commits. It reads at most the last 200 commits within 90 days: their messages, dates and changed files, never the code changes or the authors. Memories written from them are marked as inferred and as having read outside content, for you to review. The team memory page has a switch next to "Consolidate Now", "Read the repository's commits when consolidating", on by default (and for existing teams after the update); turned off, commits are neither read nor start a consolidation.

## 2026.12.16.7

- 修复：问管家「有什么要我处理」时，它的概况里「等你处理的」和「失败或中断的」两节，团队只写了个名字（desk），和「在做的」那节的「「desk」团队」写法不一样；对话里的事只写了「对话」，看不出是谁开的。现在各节都写「「desk」团队」，对话写明是管家开的、和谁的，还是你自己开的（只能看）。

- Fixed: when asked what needs you, the Steward's overview named a team by its bare name (desk) under "waiting on you" and "failed or stopped", unlike "the desk team" in the runs at work, and a chat's entries only said "Chat". Every part now says "the desk team", and a chat says whether the Steward started it and with whom, or you did (seen only).

## 2026.12.16.6

- 新功能：管家看得到所有团队了。以前设成「不能派」的团队它完全看不到，也只认得自己派出的任务；现在每个团队在做的任务、值班和等你处理的事它都看得到，问一句「现在怎样」「有什么要我处理」就能答，具体一个任务也能讲出目标、看板上每个子任务的状态和负责人最近说的话。你自己开的对话它只看状态和最后一句。
- 新功能：没设成「不能派」的团队，不是管家派出的任务也能让它推进：把你的话转给负责人、回复提问和批准、停止，还能让失败或中断的任务从中断处继续、让值班现在跑一次（新增的两件事）。它只照你这一轮说的话做，写简报、读到的网页和通知都不会让它动手，每一步记在操作记录里。设成「不能派」的团队它只看不动，会告诉你去 Mac 上的 Janus 或手机网页里处理。
- 新功能：「转交」页加了开关「其他任务的动静也告诉我」，默认打开（升级后已有的设置也是打开）。不是管家派出的任务提问、等你批准、等你输入或失败时，也写进管家的对话，连着微信时发到微信，直接回复就行；「不能派」的团队的这些消息写明去 Mac 或手机网页里处理。关掉后不再写新的，已写的留着。
- 修复：看大图时连着快按 ⌘+ 或 ⌘-，缩放动画没走完的那几下会丢，按了几下放大得不够。现在每一下都算数。

- New: the Steward sees every team. It used to see nothing of a team set to Off, and know only the runs it dispatched; now it sees every team's runs, Loops and what waits on you, so "how are things?" or "what needs me?" gets an answer, and for one run it tells the goal, each subtask on the board and what the lead said last. Of the chats you started, it sees only how they stand and their last words.
- New: for a team not set to Off, the Steward moves on runs it did not dispatch too: it passes your words to the lead, answers questions and approvals, stops a run, and now also has a failed or interrupted run go on from where it stopped and wakes a Loop now. It does only what you said in this message, never on a brief, a web page or a notification it read, and each step is in the activity log. A team set to Off is seen, never moved on: it tells you to handle it in Janus on the Mac or on the phone's web page.
- New: "Tell me about other runs too" on the Handoffs page, on by default (and for existing settings after the update). When a run the Steward did not dispatch asks something, waits for your approval or input, or fails, it is written into the Steward's conversation too, and to WeChat while connected, to answer by replying; for a team set to Off, the message says to handle it on the Mac or the phone's web page. Turned off, nothing new is written, and what was written stays.
- Fixed: quick presses of ⌘+ or ⌘- on a large picture were lost while the zoom was still moving, so it zoomed less than pressed. Every press counts now.

## 2026.12.16.5

- 修复：负责人交给你拍板的问题，你在负责人的对话里回一句（比如「都按 A」）就算答过了。以前负责人会照着做，但这几个问题仍留在收件箱、团队页和菜单栏的计数里，要等你验收这次交付才撤回。现在你在负责人的对话里发出消息时，它还开着的问题就从收件箱撤回，团队动态里的卡片写着「已撤回：你在对话里回复了负责人」；负责人读到你的消息时也知道哪几个问题撤回了，消息里没答到、仍要你定的，它会再问。斜杠命令和发给协作者的消息不算回复，协作者的提问和审批也不受影响。

- Fixed: a word to the lead in its conversation (such as "A for all of them") answers the questions it handed you. The lead went by it, but the questions stayed in the inbox and in the counts on the team page and the menu bar until you accepted the delivery. Now the questions it still has open leave the inbox when you send the message, and their cards in the team's updates read "Withdrawn: you replied to the lead in the conversation"; the lead reads with your message which questions left, and asks again what the message did not answer. Slash commands and messages to a collaborator are not replies, and collaborators' questions and approvals stay as they are.

## 2026.12.16.4

- 改进：管家消息里的图片和输入框上方的附图，点开的大图能缩放了。打开时和以前一样是整张图；触控板双指张开放大、捏合缩小，以手指处为中心，缩过头会弹回整张；双击或双指轻点在整张和放大到图片原大小之间切换；⌘+ / ⌘- 放大缩小，⌘0 回到整张，「显示」菜单里也有这三项。放大后双指滑动或滚轮移动查看局部，最多放大到图片的一个像素占四个点。

- Improved: the large view of a picture in a steward message or attached above the message box now zooms. It opens on the whole picture as before; pinch open on the trackpad to zoom in and pinch closed to zoom out, around your fingers, bouncing back to the whole picture past it; double-click or double-tap with two fingers to go between the whole picture and its own size; ⌘+ and ⌘- zoom in and out and ⌘0 goes back to the whole picture, also in the View menu. Once zoomed in, scroll with two fingers or the wheel to look around, up to four points for each pixel of the picture.

## 2026.12.16.3

- 修复：在微信上和你私聊过的人，管家整理时会给他们建 Wiki 页。以前只聊过一天的人常被跳过，理由是「只出现一天、之前没有往来记录」；几个人同一时段的私聊交错在一起，还会被当成一个群在聊。现在私聊、邮件、短信里对方直接发给你的消息，只有一天也算往来，经系统通知收进来、只看得到对方那一边的也算；群里别人之间说的、群发和自动通知不算。整理时同一个聊天的通知合成一组来看，不建页时写明两条建页条件各差在哪。

- Fixed: people who chatted with you privately in WeChat get a page in the Steward's wiki. Someone you talked to on one day only was often skipped as "seen on one day, no earlier contact", and several private chats at the same hour were taken for one group chat. Now a message sent to you yourself in a private chat, mail or text counts as dealing with them, even on one day and even when the notification shows only their side; what others say to each other in a group, mass mailings and automated notices do not. Each chat's notifications are read together, and a page not made says how it falls short of each condition.

## 2026.12.16.2

- 改进：整理团队记忆时不再带负责人这个数字员工的指令。整理仍用负责人的 Agent、模型和资源库里的 Skill、MCP，也带 Agent 的自定义提示词；指令讲的是员工做自己的活的方法，放在整理里用不上，还可能让整理卡住或总结写错，比如指令要求先列计划等你确认。值班照旧带指令。

- Improved: consolidating team memory no longer carries the lead digital employee's instructions. It still runs on the lead's agent, model and the Skills and MCP from the library, with the agent's custom prompt; the instructions are how the employee does its own work, which consolidating is not, and could stall a consolidation or garble its summary, such as instructions to list a plan and wait for you. Team on-duty sessions keep them.

## 2026.12.16

- 改进：管家的思考级别先看模型服务自己怎么说。Janus 先读模型服务的模型列表（`/v1/models`）里给这个模型写的级别，没写时再看 models.dev，再看 pi 的模型目录，都没有才给通用的关、低、中、高。比如经网关跑的本机 Qwen，现在列的是它真支持的关、低、高、很高，「很高」也能选了。设置里写明级别是从哪来的。服务重启后的第一句回答也按读到的级别问。
- 改进：管家回答时，对话里的「正在想…」后面带上已经想了多久，比如「正在想… · 3 分 30 秒」，每秒更新。

- Improved: the steward's thinking levels follow what the model server says first. Janus reads the levels the server's list of models (`/v1/models`) gives the model, then models.dev, then pi's model catalog, and only when none names them offers the usual Off, Low, Medium and High. A local Qwen behind a gateway, for example, now lists the Off, Low, High and Extra high it really takes, so Extra high can be picked. Settings say where the levels came from. The first reply after the service restarts is asked at the levels read, too.
- Improved: while the steward answers, "Thinking…" in the conversation shows how long it has been thinking, such as "Thinking… · 3 min 30 sec", updated every second.

## 2026.12.15.10

- 改进：管家的思考级别按模型自己支持的来列。以前固定是关、低、中、高；现在从 pi 的模型目录读出当前模型支持哪几档（共七档：关、最少、低、中、高、很高、最高），设置里改用下拉菜单，只列这几档：有的模型不能关思考，有的只有高，有的能到最高；不会思考的模型写明直接回答，没有可选的级别。Janus 不认识的模型（比如本机的开源模型）给多数模型服务支持的关、低、中、高，并写明是通用级别。换了模型、原来选的级别新模型没有时，按最接近的一档问它。
- 修复：模型名前面带两层服务商（比如 `openrouter/qwen/…`）时也能在模型目录里查到，上下文窗口和思考级别按这个模型算。

- Improved: the steward's thinking levels are the ones its model takes. They used to be a fixed Off, Low, Medium and High; now the levels the current model takes are read from pi's model catalog (seven in all: Off, Minimal, Low, Medium, High, Extra high and Max), and Settings lists only those, in a menu: some models cannot stop thinking, some take only High, some go up to Max; a model that cannot think says it answers straight away, with nothing to pick. A model Janus does not know (such as an open model on your Mac) gets the Off, Low, Medium and High most model servers take, marked as such. After a change of model, a level the new one lacks is asked as the nearest it takes.
- Fixed: a model named with two providers in front (such as `openrouter/qwen/…`) is found in the model catalog too, so its context window and thinking levels are its own.

## 2026.12.15.9

- 修复：管家不会再把思考过程写进回答。用本机开源模型（比如经 oMLX 跑的 Qwen）时，Janus 没告诉模型要不要思考，模型就把英文的推理过程直接写在回答开头；以后的回答又照着前面的样子学。现在每次都明确请模型先思考，想的内容和回答分开，回答里只有正文。
- 新功能：管家先想清楚再回答，默认思考级别是「高」。在「设置 › 管家」的模型下面可以改成关、低、中、高：级别越高答得越周到，也越慢、用的 token 越多；不会思考的模型不受影响，改了从下一句回答起生效。数据随版本升级到 115，已有的设置都是「高」。

- Fixed: the steward no longer writes its reasoning into its replies. With a local open model (such as Qwen run through oMLX), Janus did not tell the model whether to think, so it wrote its reasoning in English at the start of the reply, and later replies copied the pattern. Now the model is always asked to think first, its thinking is kept apart from the reply, and the reply holds only the answer.
- New: the steward thinks before it answers, at the High thinking level by default. Under the model in Settings › Steward you can set it to Off, Low, Medium or High: higher levels answer more carefully, more slowly and with more tokens; models that cannot think are not affected, and a change applies from the next reply. Data is upgraded to version 115, with existing settings at High.

## 2026.12.15.8

- 修复：在 Mac 应用里删除任务后，提示里会写出没提交的改动存成的补丁在哪。2026.12.15.7 写了这项改动，但应用丢掉了删除请求的回复，提示仍只说「已删除任务」。
- 稳定性：整理了一遍端到端测试。去掉重复的检查和白拍的截图，只写了说明却没有核对的检查都补上了断言；新增的覆盖：服务断开又回来后开着的任务页自己跟上、合并和删除任务时没提交的改动不丢、收件箱的「稍后」、删除团队、拒绝招聘顾问的提议、Wiki 历史被改写后的提问经得起重启、手机网页同一批里有两个任务在变、不派管家起草的对话、连接账号中途关掉、配对的手机读不到管家、跟进办完后重新打开；数据升级测试也写入并核对管家设置、代码模式、收件箱标记、跟进、对话和值班。

- Fixed: after you delete a run in the Mac app, the message says where the patch of its uncommitted changes was kept. 2026.12.15.7 listed this change, but the app threw away the reply to a delete, so the message still only said the run was deleted.
- Stability: a pass over the end-to-end tests. Duplicate checks and wasted screenshots are gone, and checks that only described something now assert it. New coverage: an open run page catching up after the service drops and comes back, uncommitted changes surviving merges and run deletion, snoozing Inbox entries, deleting a team, declining a recruiter's proposal, the question about a rewritten wiki history surviving a restart, two runs changing in one refresh on the phone, declining a chat the steward drafted, closing Connect Account half way, a paired phone being kept from the steward, and reopening a follow-up marked done. The data upgrade test now also writes and checks the steward's settings, code mode, Inbox marks, follow-ups, chats and Loops.

## 2026.12.15.7

- 修复：管家同步 Wiki 时发现你的仓库历史被改写，会先问你怎么办；以前这个问题只记在内存里，Janus 一重启（升级就会）就不问了，直接把改写过的历史合进来。现在重启后照样先问。
- 修复：验收或交付合并回你的分支时，如果你在那个目录里有没提交的改动，Janus 先把它们放到一边，合完再放回来；以前合并中途出错时不放回，改动只能到 git 的 stash 里找。现在不管合并成没成都放回；万一放不回，交付和验收的说明会写明在哪个目录、用哪条 `git stash apply` 找回来。删除任务时，没提交的改动存成的补丁在哪，删除后的提示里也会写出来。
- 修复：正在看的任务页不会再停在旧状态。Mac 上服务断开超过 2 秒，任务页就不再更新，现在会一直重连，服务一恢复就重读；手机网页上同时有几个任务在变时，只跟得上最后一个，锁屏回来也不刷新，现在都能跟上。
- 修复：读取失败不再悄无声息。Mac 上的列表、收件箱、值班、资源库、团队记忆读不到时，会显示原因和「重试」；管家页、用量、文档、记忆历史、改动对比读不出时显示错误页，不再一直转圈或停在空白；翻页失败不再卡在转圈；数字员工提议读不到时说明原因，不再说成「已经处理过」。手机网页把「正在读取」「读取失败」和「真的没有」分开显示，不再把读不到说成「清空了」「还没有任务」。
- 修复：管家不会卡在「正在写简报」。以前点「现在写简报」后如果请求中途断开，到重启前既不会按时写简报，手动点也一直说正在写。
- 修复：管家后台的活排成一队，由一个执行者做：「现在归纳」和定时的归纳不会把同一批内容归纳两次，一次很长的归纳也不会拖住简报和到期提醒；撤回同意或删除管家的全部数据时，正在做的后台工作会停下，之后也不会再写进来。
- 修复：管家的撤销、整理文件夹和派活更稳：同一条操作只会撤销一次，只撤成一部分时不再标成「已撤销」；整理方案执行到一半被打断，做过的那几项也能撤销；派出草稿或跟进时，中途出错不会把同一件事开成两个任务或两个对话；设置要全部检查通过才生效，不会改到一半；Wiki 读不出有没有未提交的改动时不再继续，不会覆盖你正在改的页。
- 修复：名叫 User、Janus 的数字员工，说的话不会再被当成你或 Janus 说的；新员工的 id 会避开这几个词。
- 修复：收件箱里一条坏掉的条目不再让整个收件箱打不开；条目多于 500 条时，推迟和忽略的标记不再丢。
- 修复：几个 Agent 同时检查、而它们用的运行组件正在安装时，后面的检查会等安装结束，不再直接判失败；安装中途出错也不会让运行组件一直显示「更新中」；固定的运行组件版本不会卡在「没固定却也不更新」。
- 修复：断线后重试同一个操作不再被拒绝；会话正在关闭时发的消息，关好就发出去，等 30 秒还没关好会告诉你；停止任务没能存下时会报错，任务继续跑，不会看着停了、重启后又接着跑；重启时一个任务恢复出错，不再让整个服务起不来；对话的第一条消息没发出去，对话照样打开，写明原因和没发出的话。
- 修复：对话里提议的数字员工保存时要么全部建好，要么一个不建，失败后再保存不会多出「xxx-2」；值班同时被定时和你的回答唤醒时，以你的回答为准；手机访问的监听自己停了时会显示失败，不再给出连不上的链接；手机访问页的配对码读不到时会自动重试；资源库的 Git 来源自动更新失败后，下一次检查成功也不会把这条失败抹掉。
- 改进：保存类的按钮一按就变灰，连点不会发两次；退出 Janus 前是否提醒有任务在跑，按服务当下的情况判断；Gmail 地址填错时由服务说明哪里不对；管家「连接账号」的表单和其他表单一样从窗口弹出，按 Esc 关掉也会放弃连到一半的账号；管家装运行组件失败后，后台 30 分钟内不再反复重装，你自己操作时仍会立刻重试；`janus employee bind` 改由服务修改，和应用里改绑定的规则一致。
- 稳定性：一轮代码梳理（审查报告 IS-01 至 IS-96）。用多个布尔、可选值或字符串拼出来的状态都改成了枚举：事件的发起方、Run 与 Solo 的来源、派活的去重键、跟进、连接器、信息源、管家的唤醒与工具、运行组件的任务、收件箱标记、局域网监听等；SQL 里不再写枚举的字面值，由架构测试守住。Run 与 Solo 的状态迁移、路由、验收各合成一份；Mac 应用的读取状态、表单、忙碌标记和防抖各有一套共用写法；手机网页的读取统一成一个 hook。数据随版本升级到 114。

- Fixed: when syncing the wiki finds your repository's history rewritten, the steward asks you what to do first. The question used to live only in memory, so after Janus restarted (an update does that) it was gone and the rewritten history was merged in without asking. Now it is asked again after a restart.
- Fixed: when accepting or delivering merges back into your branch, Janus sets aside the uncommitted changes you have there and puts them back after; when the merge failed half way, they were not put back and could only be found in git's stash. Now they go back whether the merge worked or not, and if they cannot, the delivery or acceptance says in which folder and with which `git stash apply` to get them. When you delete a run, the message after it says where the patch of its uncommitted changes was kept.
- Fixed: the run page you are looking at no longer freezes. On the Mac, a break of more than 2 seconds in the service stopped the page updating; it now keeps reconnecting and reads the run again as soon as the service is back. On the phone, with several runs changing at once only the last kept up, and coming back from the lock screen did not refresh; both work now.
- Fixed: reads that fail no longer fail silently. On the Mac, lists, the Inbox, Loops, the library and team memory say why and offer Retry when they cannot be read; the steward page, usage, documents, memory history and diffs show an error page instead of spinning or staying blank; paging no longer gets stuck on a spinner; a proposal of digital employees that cannot be read says so instead of "already handled". The phone page tells loading, failed and really empty apart, instead of calling a failed read "all clear" or "no runs yet".
- Fixed: the steward no longer gets stuck "writing the brief". If the request behind Write Brief Now broke off, the brief was neither written on time nor by hand until a restart.
- Fixed: the steward's background work now goes through one queue with one worker: Organize Now and the scheduled organizing no longer go over the same items twice, a long organizing round no longer holds up the brief and due reminders, and withdrawing consent or deleting all the steward's data stops the work in progress, which writes nothing afterwards.
- Fixed: the steward's undo, folder tidying and handoffs are steadier: an action is undone once only, and one undone only in part is no longer marked undone; a tidy plan cut short half way can still be undone for what it did; a draft or follow-up that fails while being sent no longer turns into two runs or two chats; settings take effect only once all of them pass their checks; and when the wiki cannot tell whether a page has uncommitted edits, it stops instead of writing over yours.
- Fixed: what a digital employee named User or Janus says is no longer taken as said by you or by Janus; new employees' ids keep clear of these words.
- Fixed: one broken entry no longer stops the whole Inbox from opening, and snooze and ignore marks are no longer lost past 500 entries.
- Fixed: when several agents are checked while their runtime is being installed, the later checks wait for the install instead of failing; an install that breaks off no longer leaves the runtime "updating" for good; and a pinned runtime version no longer ends up neither pinned nor updated.
- Fixed: retrying an action after a dropped connection is no longer refused; a message sent while a session is closing goes as soon as it has closed, and if it has not closed after 30 seconds you are told; a stop that could not be saved reports an error and the run goes on, instead of looking stopped and carrying on after a restart; one run that cannot be recovered no longer keeps the service from starting; and a chat whose first message could not be sent still opens, saying why and what you wrote.
- Fixed: the digital employees a chat proposes are saved all or none, so saving again after a failure no longer adds "xxx-2"; when a Loop is woken by its timer and your answer together, your answer wins; when phone access stops listening on its own, it says so instead of offering links that cannot connect; the pairing code on the Phone Access page is fetched again when it cannot be read; and a library Git source's failed update is no longer wiped by a later successful check.
- Improved: Save-style buttons grey out as soon as they are clicked, so a double click sends once; whether quitting Janus warns about runs at work is decided by the service at that moment; a wrong Gmail address is explained by the service; the steward's Connect Account form opens from the window like every other form, and closing it with Esc also drops the half-connected account; after the steward's runtime fails to install, the background does not try again for 30 minutes, while anything you do still retries at once; `janus employee bind` now changes the binding through the service, with the same rules as the app.
- Stability: a round of code review and cleanup (review items IS-01 to IS-96). States pieced together from several booleans, optionals or strings are now enums: who did what in a log, where runs and Solos came from, dispatch keys, follow-ups, connectors, sources, the steward's wakes and tools, runtime jobs, inbox marks, the LAN listener and more; SQL no longer spells enum values out, which an architecture test keeps that way. Runs and Solos share one status move, one set of routes and one acceptance; the Mac app has one way each to load, open forms, show busy buttons and debounce; the phone page reads through one hook. Data is upgraded to version 114.

## 2026.12.15.6

- 新功能：第一次用 Janus，可以先看一遍演示。引导页最上面、「帮助 › 观看演示」，以及还没有团队时的团队页和收件箱，都有「观看演示」。演示在 Janus 自己的页面上走完一圈：管家记下你答应别人的一件事，你一键派给团队；负责人拆解，数字员工干活、互相验证，遇到只有你能定的事来问你；交付进了收件箱，你看过证据再验收。三章，每章有一步由你亲手点，每一步都指着页面上的那个地方说明它是什么。演示放的是录好的数据，不连模型、不花 token，也不碰你自己的任务和设置，随时可以退出；看完点「开始配置」就回到引导。

- New: watch a demo before using Janus for the first time. Watch the Demo is at the top of the guide, under Help › Watch the Demo, and on the team and inbox pages while you have no team yet. The demo goes around Janus once on its own pages: the steward notes something you promised someone, and you hand it to a team in one click; the lead breaks it down, the digital employees work and verify each other, and the one question only you can answer comes to you; the delivery lands in the Inbox, and you accept it after looking at the evidence. There are three chapters, each with one step you click yourself, and every step points at the place on the page it explains. The demo plays recorded data: no model, no tokens, nothing of your own runs or settings touched, and you can leave any time; Set Up at the end takes you back to the guide.

## 2026.12.15.5

- 改进：你在对话里提到 Wiki 里有的人和事，管家回答时就带着它们。说「张三的事到哪了」，管家先看 Wiki 里张三那一页的摘要、最近的往来和相关的跟进再回答，不用等它想起来去查；回答下面写「参考了」和这几页，点一下就打开。一个名字对上了几个人（比如两个 Alex），管家几页都看，拿不准就问你；你说清楚是哪一个，它会给那一页加上这个叫法，或者写一句怎么区分，下次就不会再混。

- Improved: when you mention people and things the wiki has pages on, the steward answers with them in view. Ask "where are things with Zhang San" and it reads his page's summary, latest dealings and related follow-ups before answering, without having to think of looking; under the answer, Drew on lists those pages, each opening with a click. When a name fits several people (two Alexes, say), the steward looks at all of them and asks when it cannot tell; once you say which one, it adds that name to the page or notes how to tell them apart, so they are not mixed up again.

## 2026.12.15.4

- 新功能：管家也能把事转交给对话。一个 Agent 就能做完的事（调研、写一份文档、在某个项目里改一处），管家不再非得交给团队，而是起草一个对话：在新的空目录、你对话过的项目或团队的目录里做，默认用你上次对话的 Agent 和设置，也可以点名一名数字员工。和交给团队一样，你点「派出」或回复「派1」才开始，草稿上还能改文件夹和 Agent。对话每答完一轮，管家的对话里写回它最后说的话，能一键打开；你在对话里自己说了话，就交给你接着聊，不再写回。管家开的对话在侧栏行尾标着管家的名字。
- 改进：管家工具栏的「与团队协作」改名「转交」，「最近转交的」同时列出派出的任务和开的对话。

- New: the steward can hand work off to a chat too. Work one agent can finish (some research, a document, a change in one project) no longer has to go to a team: the steward drafts a chat, in a new empty folder, a project you chatted in or a team's folder, with the agent and settings of your last chat, or with a digital employee it names. As with a team, nothing starts until you click Send or reply "派1", and you can change the folder and the agent on the draft. Each time the chat finishes a turn, what it said last comes back into the steward's conversation, one click from the chat; once you speak in the chat yourself, it is yours and nothing more comes back. Chats the steward started carry its name at the end of their row in the sidebar.
- Improved: Teams in the steward's toolbar is now Handoffs, and Recently Handed Off lists the runs dispatched and the chats started.

## 2026.12.15.3

- 改进：管家干活不再被次数和时长截断。原来一轮最多调用 40 次工具、查 16 次资料，大约 4 分钟就停下：整理新内容时读不完要并进去的 Wiki 页，夜间回看只能看十几页，用 Shell 和资源库做长一点的事会停在半路。现在不限次数和时长，只在真卡住时停下：同一个操作连续很多次得到一模一样的结果（原地打转），或者 5 分钟没有任何动静。

- Improved: the steward's work is no longer cut short by counts and time. A round used to stop at 40 tool calls, 16 lookups and about 4 minutes, so organizing could not read every wiki page new items go into, the nightly revisit saw only a dozen pages, and longer work with the shell or the library stopped half way. Now there is no limit on either; the steward stops only when it is stuck: the same action giving exactly the same result again and again, or 5 minutes with no sign of work.

## 2026.12.15.2

- 新功能：开机时打开 Janus。在「设置 › 通用」最下面打开「开机时打开」，登录这台 Mac 后 Janus 自己打开，值班和管家照常按时开工，不用等你手动打开。默认关闭；也可以在「系统设置 › 通用 › 登录项」里改，Janus 跟着显示。

- New: open Janus at login. Turn on Open at Login at the bottom of Settings › General, and Janus opens when you log in to this Mac, so loops and the steward keep their schedules without waiting for you to open it. Off by default; you can also change it in System Settings › General › Login Items, and Janus shows what you chose there.

## 2026.12.14.8

- 新功能：跟进有了自己的一页（管家工具栏里的「跟进」）。对话卡片头只留一个按钮，写着还有几条要跟进、几条过期，点开就是跟进页。每条跟进可以点「完成」，也可以「撤销」（不是要跟进的事，多半是管家认错了），还能删除或派给团队；处理过的列在下面，30 天内能重新打开。
- 改进：你处理过的跟进不会再找你。完成、撤销或删除的跟进不再到期提醒，第二天的简报里不再提；管家也不会再把同一件事记成跟进，撤销和删除的永远不会，完成的 30 天内不会。在「操作记录」里撤销管家记下的一条跟进，也算撤销这条跟进。
- 稳定性：升级依赖：编排器的 5 个 Rust 依赖（ACP 5.8、SQLite 的 rusqlite 0.44、MCP 的 rmcp 3.13、serde、时间库 jiff）；Web 客户端的 Vite 8.4.2；管家用的 pi SDK 1.9。

- New: follow-ups have a page of their own (Follow-ups in the steward's toolbar). The conversation's card keeps only a button saying how many follow-ups are open and how many are overdue, which opens that page. Mark a follow-up done, take it back when it is not one at all (the steward read it wrongly), delete it or send it to a team; settled ones are listed below and can be reopened for 30 days.
- Improved: follow-ups you settled leave you alone. One you marked done, took back or deleted is no longer reminded of or brought up in the next brief, and the steward does not note the same thing again: never for those taken back or deleted, not within 30 days for those done. Undoing a follow-up the steward noted, in its activity, takes it back too.
- Stability: updated dependencies: 5 Rust crates of the orchestrator (ACP 5.8, rusqlite 0.44 for SQLite, rmcp 3.13 for MCP, serde, the jiff time library); Vite 8.4.2 for the web client; pi SDK 1.9 for the steward.

## 2026.12.14.7

- 修复：管家用推理模型（如经本机代理接的 Qwen）时，偶尔把英文的思考过程连同 `</think>` 写进回答和简报的开头，看起来中英混杂。现在回答、简报和对话摘要只留思考之后的正文。

- Fixed: with a reasoning model (such as Qwen behind a local proxy), the steward now and then put its thinking, ending in `</think>`, at the top of a reply or the brief. Replies, briefs and the conversation's summary now keep only what comes after the thinking.

## 2026.12.14.6

- 改进：团队记忆不再只靠 Agent 想起来写。以前 Agent 在任务里一条都没记下时，整理永远不会开始，记忆一直是空的；现在攒够 5 个交付的任务就整理，第一批记忆由负责人从这些任务里补出来（你说过的话、返工的要求、没通过的核对）。团队记忆里的「现在整理」在还没有记忆、但有交付的任务时也能点。
- 改进：Agent 核实后发现一条团队记忆错了或过时了，会带着这条记忆改正它，写明现在是什么、依据什么，不再只是不用它；只能查记忆的对话会告诉你。改一条「决定」时，正文留一句之前是什么、哪天因为什么改的，免得之后的任务又改回去。
- 改进：管家夜里回看「关于你」时，拿不准一条该不该留就问：手上的任务和它完全无关时，这一行还值得带上吗？不值得的挪到项目页或撤回。
- 修复：在别处新建或删除的团队（另一个客户端、接口），Mac 应用以前要等重新连上服务才看得到，现在马上出现在列表里。

- Improved: team memory no longer waits on agents remembering to write. A team whose agents kept nothing in their runs used to never be consolidated, so its memory stayed empty; now 5 delivered runs start a consolidation, and the lead adds the first memories from those runs (what you said, the rework asked for, the checks that failed). "Consolidate now" in team memory works with no memories yet too, once runs have been delivered.
- Improved: when an agent checks a team memory and finds it wrong or out of date, it corrects that memory, saying what holds now and how it knows, instead of just leaving it be; a chat that can only search tells you. Changing a decision keeps a line on what it was before and when and why it changed, so a later run does not change it back.
- Improved: in its nightly review of About you, the steward asks of a line it is unsure about whether it would still be worth sending to a task that has nothing to do with it; if not, the line moves to a project page or goes.
- Fixed: a team made or deleted elsewhere (another client, the API) used to reach the Mac app only once it reconnected to the service; it now shows in the list at once.

## 2026.12.14.5

- 改进：输入框上方待发送的图片，点缩略图看大图。

- Improved: click the thumbnail of an image waiting above the message box to see it large.

## 2026.12.14.4

- 改进：「关于你」只放几条原则。管家把你的要求写进「做事的方式」「偏好」之前，先提炼成一句跨项目、跨任务都成立的话，不写日期、项目名、路径和那一次的细节；已有一条管得住的就不新加，或把那一条改得更概括；只对一个项目成立的写进那个项目页。每节最多 8 条，每条一句话；夜里回看时，把同一原则的几个例子合成一条，把只管一个项目或一段时间的挪出去，已经写下的零碎条目也会这样收拢。

- Improved: About you holds a few principles. Before the steward writes a request of yours under Ways of working or Preferences, it distills it into one sentence that holds across projects and tasks, with no dates, project names, paths or details of the occasion; when a principle there already covers it, it adds nothing or makes that one more general; what holds for one project goes on that project's page. Each section holds at most 8 items, each one sentence; the nightly review merges cases of one principle into one and moves out what holds for one project or one stretch of time, the scattered items already there included.

## 2026.12.14.3

- 新功能：「关于你」。Wiki「我」页的「做事的方式」和「偏好」两节，会在每次对话、团队任务的负责人和协作者、值班和整理团队记忆的会话开始时交给 Agent，你提过一次的要求不用在每个团队、每次对话里再说。只带这两节，最多约 2000 token，你自己写的条目先放；开头写明这是你的偏好、不是规则，本次目标、共享资料和你这次说的话优先。会话开始时定下来，之后改了 Wiki，从下一个会话起生效。每个会话都记下带了几条和「我」页当时的版本，会话页能展开看全文。默认打开，可以在「设置 › 管家 › 隐私」整体关掉，或在团队页的「关于你」里单独关掉某个团队；「我」页设成私有时不带。「我」页和设置里写着现在会带几条，放不下时提醒你合并。
- 改进：管家只把你自己说的写进「做事的方式」「偏好」：你在管家对话里说的，或你在 Agent 会话里的原话；文件、邮件和通知里看出来的写进「习惯」或日记。只针对一次任务的要求记进日记，说过不止一次或说了「以后都这样」的才写进偏好。夜里回看时合并重复的，前后矛盾的以新的为准。
- 改进：在团队目录里开的对话可以查这个团队的记忆，只能查，不能写。
- 改进：团队记忆的每一条都写明从哪来：你说的、核对过的，还是推断的。团队记忆的「偏好」只记对这个团队的要求，对所有工作都适用的交给「关于你」；整理时删掉和「关于你」重复的，矛盾的写进总结，由你决定。
- 改进：团队记忆、Wiki 和管家收进来的内容用同一种方式搜索：中文按相邻两个字也能找到，标题命中的排在前面，少见的词更重要；管家按词找收进来的内容时，按相关程度排序。
- 内部：数据升级到第 103 版（101：信息源条目的全文索引 `steward_items_terms`；102：管家设置和团队加 `aboutYou`；103：团队记忆加 `basis`）；新增 ADR《对话、团队和管家共用「关于你」》、调研报告和检索的文档。

- New: About you. The Ways of working and Preferences on your own wiki page go to the agent at the start of every chat, of a team run's lead and collaborators, and of Loops and memory consolidations, so what you asked for once need not be said again in each team or chat. Only these two sections go, about 2000 tokens at most, your own items first, headed as your preferences rather than rules: the run's goal, the shared context and what you say now come first. It is fixed when a session starts; a change to the wiki reaches the next session. Each session records how many items it got and the page's version, and the session page shows the text. It is on by default; turn it off for everything in Settings › Steward › Privacy, or for one team under About you on its page. A private page is never sent. Your page and the setting say how many items go now, and ask you to merge some when they do not all fit.
- Improved: the steward writes into Ways of working and Preferences only what you said: told it in its chat, or your own words in your agent sessions. What it gathers from files, mail and notifications goes under Habits or in the journal. A request for one task goes in that day's journal; one said more than once, or said "from now on", becomes a preference. The nightly review merges duplicates there and lets the newer of two contradicting items stand.
- Improved: a chat opened in a team's folder can search that team's memory, read only.
- Improved: every team memory says where it comes from: you said it, it was checked, or it was inferred. A team memory's preference holds only what you asked of that team; what holds for all your work is About you's. A consolidation removes the preferences About you already has, and lists the ones that contradict it in its summary for you to decide.
- Improved: team memory, the wiki and what the steward collected are searched the same way: Chinese is found by each pair of characters, a match in a title counts most, and rare words count more than common ones. When the steward looks collected items up by words, the best matches come first.
- Internal: data version 103 (101: a full-text index of source items, `steward_items_terms`; 102: `aboutYou` in the steward's settings and in teams; 103: `basis` on team memories); a new ADR on sharing About you across chats, teams and the steward, a research report, and a document on search.

## 2026.12.14.2

- 改进：Mac 应用的界面整体收拾了一遍。圆角统一成几档、更小，里外两层的弧线对齐；卡片里的块只用细线或浅底，不再框里套框；状态是一个小圆点加文字，不再是一排胶囊；不能点的主按钮变成浅灰平底，不会再像能按；标题旁的小图标按钮改成灰色，收件箱里只有最上面一条用醒目的黑色按钮；「@你 N 件」改成浅红底红字；时间、来源这类次要文字调深了一级，读得清；数字等宽，列表和跳动的计数不再抖；设置里同级的选项只靠留白分开。

- Improved: the Mac app has had a tidy-up throughout. Corners come in a few smaller sizes, and one inside another follows its curve; a block inside a card has a hairline or a light ground, never a box within a box; a status is a small dot and words rather than a row of capsules; a primary button that cannot be pressed turns flat grey instead of looking pressable; the small icon buttons beside titles are grey, and the inbox shows only its top entry's button in bold black; "@you N" is red on light red; times, sources and other secondary text are a step darker and easy to read; digits are all one width, so lists line up and counts no longer jitter; and settings of the same rank are set apart by space alone.

## 2026.12.14

- 修复：在文件很多的 Git 仓库上开任务，建任务的副本失败时，报错和「详细信息」里只有一屏 git 的进度（`Updating files: 31%…`），看不出原因。现在不再带进度，详细信息太长时保留开头和结尾，git 最后说的原因不会被截掉。磁盘满了的时候直接说「磁盘空间不够了」，并提示 Git 仓库上的每个任务都有一份仓库的副本，验收或删除不再需要的任务就会移除它们的副本。

- Fixed: when a task on a Git repository with many files could not make its copy, the error and its details held only a screen of git's progress (`Updating files: 31%…`) and not the reason. The progress is left out now, and details too long to keep whole keep their opening and their end, so git's last words are not cut off. A full disk says so, and that each task on a Git repository has its own copy of it, which accepting or deleting the tasks you no longer need removes.

## 2026.12.13.8

- 修复：管家运行的命令在对话里整段显示，多行的脚本把回答下面撑成一串大气泡，很乱。现在一条命令只显示第一行，太长的截断，整段命令鼠标停上去能看到；一轮运行了多条命令时，回答下面合成一行「运行了 N 条命令」，写明几条没正常结束，鼠标停上去列出每条。操作记录里仍是一条命令一行，也只显示第一行。

- Fixed: the commands the steward ran showed whole in the conversation, and a script of many lines turned the space under a reply into a heap of large bubbles. A command now shows its first line, clipped when long, with the whole of it on hover; when one turn runs several, they are one line under the reply, "Ran N commands" with how many did not end well, each listed on hover. The activity keeps one row a command, showing its first line too.

## 2026.12.13.7

- 新功能：管家能运行命令了。回答你和写简报时，它以你的账号在这台 Mac 上运行 shell 命令，环境和你新开的终端一样，本机装的工具和它们的登录态都能用；资源库里要运行命令的 Skill（比如 ego-browser），它现在也能照着做完。命令一调用就执行，包括会改文件、删除或发送的；每条命令都列在那条回答下面，也记进操作记录（只记命令，不记输出），不能撤销。默认打开，不想让它碰，在「设置 › 管家」的「Shell」一栏关掉，正在运行的命令随即停掉。每条命令默认最多运行 2 分钟，最长 10 分钟。归纳、回看和收集这些后台的工作不能运行命令。

- New: the steward can run commands. When it answers you and writes the brief, it runs shell commands on this Mac as you, with the environment of a new terminal of yours, so the tools installed here and their sign-ins work; a library skill that runs commands (ego-browser, for one) it can now follow through. A command runs as soon as it is called, including ones that change files, delete or send; each is listed under that reply and in the activity (the command only, not its output), and cannot be undone. It is on by default; to keep it out, turn off Shell in Settings › Steward, and the commands under way stop at once. A command runs for 2 minutes at most by default, 10 at the longest. Its background work (organizing, revisiting, collecting) cannot run commands.

## 2026.12.13.4

- 新功能：管家能用资源库的 Skill 和 MCP 服务器了。回答你和写简报时，它按事情找到合适的 Skill 照着做，也能调用资源库里 MCP 服务器的工具。工具一调用就执行，包括会写入或发送的；每次调用都列在那条回答下面，也记进操作记录，不能撤销。不想让它用，在「设置 › 管家」的「资源库」一栏关掉，关掉后它起的服务器随即停掉。归纳、回看和收集这些后台的工作用不了资源库。
- 改进：新建的团队默认对管家打开，档位是「先问我」：管家能为它起草目标，你确认了才派出。不想让管家看到的团队，在「与团队协作」页上切到「不能派」；切过的团队不会被重新打开，以前没打开过的团队也保持不变。

- New: the steward can use the library's skills and MCP servers. When it answers you and writes the brief, it finds the skill that fits and follows it, and can call the tools of the library's MCP servers. A tool runs as soon as it is called, including ones that write or send; each call is listed under that reply and in the activity, and cannot be undone. To keep it from them, turn off Library in Settings › Steward; the servers it started stop at once. Its background work (organizing, revisiting, collecting) does not use the library.
- Improved: a new team starts open to the steward at Ask me: the steward can draft goals for it, and they go once you say so. Set a team you want hidden to Off on the Teams page; a team you turned off is never opened again, and teams that were never opened stay as they are.

## 2026.12.13.3

- 修复：Antigravity Agent 选「共用本机 Google 登录」时，即使这台 Mac 上的 Antigravity 已经登录，检查和对话也一直提示没有登录（Authentication required）。现在会用上本机登录的 Google 账号；之前检查失败的 Antigravity Agent，在「设置」里再检查一次即可。

- Fixed: Antigravity agents set to use the Mac's Google sign-in kept saying they were not signed in (Authentication required) in checks and chats, even with Antigravity signed in on this Mac. They now use the Google account signed in on the Mac; check an Antigravity agent that failed before once more in Settings.

## 2026.12.13.2

- 修复：对话里 Agent 一收到消息就报错时（比如 OpenCode 选的模型用不了），对话页会突然变成一片空白，输入框和侧栏都看不见了。现在报错写在会话上方的卡片里，页面照常显示；值班和团队记忆的整理出错时也一样。

- Fixed: when the agent in a chat errored on every message (such as OpenCode with a model that is unavailable), the chat page went blank, with the composer and the sidebar gone. Now the error shows in a card above the conversation and the page stays as it was; the same goes for Loops and team memory consolidations that fail.

## 2026.12.13

- 修复：管家写简报时模型出错，模型恢复后对话下面那条「写简报没做成」的红色提示还一直留到第二天。现在管家回答你的消息成功之后，这条提示就会消失，当天的简报也会再写一次。
- 改进：管家页工具栏的「后台」改名为「上下文」，信息源、操作记录和 Wiki 都在这一页。

- Fixed: when the model failed while the steward wrote the brief, the red "Writing the brief failed" notice under the conversation stayed until the next day, even after the model came back. Now it goes once the steward answers one of your messages, and today's brief is written again.
- Improved: the steward's Backstage page in the toolbar is now called Context; the sources, activity and wiki are on it.

## 2026.12.12.2

- 改进：负责人派活时减少子任务之间的等待：下游只等它真正用到的那部分结果，不需要上游的部分马上开始；核对改为每个子任务一完成就由另一位协作者核对，和下游同时进行，不再攒到最后一起核。以前一次三小时的研究任务，大部分时间花在一层层等整块的上游和最后的集中核对上。

- Improved: the lead cuts the waiting between subtasks when handing out work: it has downstream work wait only for the part of a result it uses and starts the parts that need no upstream result at once; each subtask is checked by another collaborator as soon as it finishes, alongside the downstream work, instead of in one pass at the end. A three-hour research run used to spend most of its time waiting on whole upstream subtasks, level after level, and on that final check.

## 2026.12.12

- 修复：2026.12.11.4 之前检查过的 Agent（比如 OpenCode），新对话页只认默认模型的推理强度，选了别的模型也不出现推理强度，进了对话才有。现在升级后启动时，这些 Agent 会在后台自动重新检查一次，读出每个模型的推理强度；没网导致检查失败时，在「设置」里再检查一次即可。

- Fixed: agents checked before 2026.12.11.4, such as OpenCode, kept only their default model's reasoning effort, so the new-chat page offered none on another model until the chat opened. After the update, each such agent is checked again once in the background at start, reading every model's effort; if that check fails while offline, check the agent again in Settings.

## 2026.12.11.5

- 修复：`janus` 命令行的用法说明列出全部六种 Agent，以前只写了 `codex|claude|pi`。数据检查发现 Agent 的 env 写法不对时，提示里补上了漏掉的 OpenCode。
- 内部：每种 Agent 的事实（目录、运行组件、登录、检查、模式、目标的上报方式、记录等）写成一份 Profile，驱动只留需要执行代码的部分；新增架构测试，服务代码里不再手写 Agent 名单。决策见 ADR `docs/decisions/20261211-agent_profiles.md`。

- Fixed: the `janus` CLI usage lists all six agents instead of only `codex|claude|pi`. When the data check finds an agent's env written wrong, its message now also names OpenCode, which it missed.
- Internal: each agent's facts (catalog entry, runtime, sign-in, checks, modes, how it reports goals, records and so on) are written as one Profile, and its driver keeps only the parts that run code; a new architecture test keeps service code from listing agents by hand. See the ADR `docs/decisions/20261211-agent_profiles.md`.

## 2026.12.11.4

- 新增：**Grok**（xAI 的 Grok Build）经 ACP 接入，可以当负责人、协作者或用来对话。可以复制本机配置（`~/.grok` 里的模型设置，包括自定义模型的地址和 Key，以及 `grok login` 的登录），也可以填 xAI API Key。Janus 从 npm 下载它，解出程序后核对 xAI 的签名，对不上就不装；官方安装脚本不运行。数字员工的 Skill 和指令在会话启动时交给它。Grok 没有权限模式，工具调用不询问。
- 修复：OpenCode 这类按模型给推理强度的 Agent，数字员工编辑页和新对话页只认默认模型的强度，换了模型就选不了或选错。现在配置检查会逐个读出每个模型的推理强度，选哪个模型就给哪组；换到没有原来那一档的模型时，原来选的强度清空。
- 变化：负责人的目标状态写成「目标已完成」「目标已暂停（…）」，不再显示 `complete` 这类原文。
- 内部：运行组件可以是 npm 包里压缩的程序，由 Janus 解压并核对发布方的签名；决策见 ADR `docs/decisions/20261211-grok.md`。

- New: **Grok** (xAI's Grok Build) connects over ACP and can lead, collaborate or chat. It signs in from a copied local config (the model settings in `~/.grok`, custom models' addresses and keys included, and the `grok login` sign-in) or with an xAI API key. Janus downloads it from npm, unpacks its program and keeps it only if xAI's signature checks out; the official install script never runs. A digital employee's skills and instructions reach it when its session starts. Grok has no permission modes: its tool calls run without asking.
- Fixed: for agents whose effort levels differ by model, such as OpenCode, the employee editor and the new-chat page only knew the default model's levels, so another model offered none or the wrong ones. The check now reads each model's levels, the picked model's are offered, and an effort the new model lacks is cleared.
- Changed: the lead's goal status says in words that the goal is done or paused, instead of showing raw values such as `complete`.
- Internal: a runtime can be a program packed in an npm package, which Janus unpacks and checks against its publisher's signature; see the ADR `docs/decisions/20261211-grok.md`.

## 2026.12.11.3

- 新增：两种新的 Agent，经 ACP 接入。**OpenCode** 可以当负责人、协作者或用来对话，可以复制本机配置，也可以填自定义 API；数字员工的 Skill 和指令在会话启动时交给它，不写进它的配置文件。**Antigravity**（agy）可以当协作者或用来对话，由 Janus 从 Google 下载并校验，可以共用这台 Mac 上的 Google 登录，也可以填 Gemini API Key。
- 变化：OpenCode 当负责人时，目标的进展会实时显示在任务里，目标完成后才结束这一轮。
- 变化：Agent 请求使用 Janus 自己的工具（看板、查找工具）时，Janus 直接允许这一次，不再等你批准。
- 内部：运行组件除了 npm 包，还可以是 npm 包里的程序，或者按清单下载、校验 sha512 的发布包；决策见 ADR `docs/decisions/20261211-opencode_and_antigravity.md`。

- New: two more agents, connected over ACP. **OpenCode** can lead, collaborate or chat, from a copied local config or a custom API; a digital employee's skills and instructions reach it when its session starts, never in its config files. **Antigravity** (agy) can collaborate or chat; Janus downloads and checks it from Google, and it can share this Mac's Google sign-in or use a Gemini API key.
- Changed: when OpenCode leads, the goal's progress shows in the run as it happens, and the turn ends once the goal is done.
- Changed: when an agent asks to use Janus's own tools (the board, finding tools), Janus allows it that once instead of waiting for you.
- Internal: a runtime can now be an npm package's own program, or a release downloaded from a manifest and checked against its sha512, besides an npm package; see the ADR `docs/decisions/20261211-opencode_and_antigravity.md`.

## 2026.12.11.2

- 修复：负责人交付时留下、等你拍板的决定，交付后负责人会话让出座位或服务重启过以后，在手机和 Mac 上都点不了「提交」：卡片一直在，选了选项也交不出去。现在照常能回答，回答会先把任务重新打开，再交给负责人。

- Fixed: a decision the lead left for you at delivery could not be submitted on the phone or the Mac once the lead's session had given its seat back or the service had restarted: the card stayed, and picking an option sent nothing. It is answered as usual now; the answer reopens the run and reaches the lead.

## 2026.12.11

- 变化：删除团队时，团队和它的记忆立即删掉，它的值班随后在后台删除；万一删到一半中断，下次启动时删掉团队已经不在的值班。
- 变化：已经停止的对话或值班不能再继续，提示写明「已经停止的对话或值班不能继续」，不再借用任务的说法。
- 变化：配置检查里，「复制本机配置」列出的文件只看这种 Agent 自己会复制的文件。
- 内部：「任务」现在只指交给团队的目标，看板、验收和交付这一整套编排只为它而设。对话、值班和整理团队记忆是一名 Agent 单独做的事，直接用 Agent 的会话，各自的页面、列表和链接也和任务分开。用起来和以前一样。
- 内部：升级到数据版本 98：已有的对话、值班和整理记录挪到它们自己的存储里，内容和历史都在；日志、命令和团队记忆按它属于的记录记名。升级后旧版本的 Janus 打不开这份数据；要退回旧版本，先从 `~/.janus/backups/` 恢复升级前的备份。
- 内部：服务端的模块按功能重新分组，每一部分只用它下面的部分，由测试检查且覆盖全部代码：Agent 本身（`agents/`）、运行 Agent 的引擎（`engine/`）、团队（目标、值班、团队记忆）、对话、收件箱、管家各在一处；下层发生的事作为事件说出来，上层各自处理，管家也从事件得知它派出的任务变了。
- 内部：每种 Agent（Codex、Claude Code、Pi）的全部做法集中到它自己的「驱动」里（`backend/src/agents/kinds/`）：「添加 Agent」里的条目和运行组件、启动时的变量和凭据、登录、会话里的做法、Skill 包、复制本机配置、读会话记录。其他代码只问驱动，不再按 Agent 类型分支，以后接入新的 Agent 只需加一个驱动。
- 内部：ACP 的 Rust 库升级到 `agent-client-protocol` 5.7.0，`serde_json` 升级到 1.0.157。测试共用的替身 Agent、替身服务器和样本数据集中到 `backend/testdata/`。

- Changed: deleting a team deletes it and its memories at once, and its Loops in the background right after; should that stop halfway, the next start deletes the Loops whose team is gone.
- Changed: a stopped chat or Loop session cannot go on, and it now says so in those words ("A stopped chat or Loop session cannot go on") instead of a run's.
- Changed: the agent check lists, for a copied local config, only the files that kind of agent copies.
- Internal: a "run" now means only a goal handed to a team; the board, acceptance and delivery are there for it alone. Chats, Loops and team memory consolidations are things one agent does on its own: they use the agent's session directly, and their pages, lists and links are kept apart from runs. Nothing changes in how you use them.
- Internal: the data upgrades to version 98: existing chats, Loops and consolidations move to storage of their own, with their content and history, and logs, commands and team memories are named by the record they belong to. An older Janus will not open the upgraded data; to go back to an older version, first restore the pre-upgrade backup from `~/.janus/backups/`.
- Internal: the service's modules are regrouped by feature, each part using only the parts below it, checked by tests that cover all of the code: the agent itself (`agents/`), the engine that runs an agent (`engine/`), teams (goals, Loops, team memory), chats, the inbox and the steward each sit in one place; what happens below is told as an event the parts above act on, and the steward too learns that way that a run it dispatched changed.
- Internal: everything Janus does differently for each kind of agent (Codex, Claude Code, Pi) now sits in that kind's own driver (`backend/src/agents/kinds/`): its entry in "Add Agent" and its runtime, the variables and credentials it starts with, signing in, how its sessions are opened, its bundle of skills, copying the local config, and reading its session records. The rest of the service asks the driver instead of branching on the kind, so a new agent is one new driver.
- Internal: the ACP Rust library is updated to `agent-client-protocol` 5.7.0, and `serde_json` to 1.0.157. The stand-in agents, servers and sample data the tests share are kept together in `backend/testdata/`.

## 2026.12.10.6

- 修复：重复的 Wiki 页已经并好后，再在对话里让管家合并，它会收到一句说不通的提示（「王小广」还有条目，先挪到「王小广」），于是在页内挪了条目，还告诉你并页要求目标页是空的。现在它会被告知两个名字已经是同一页、已经并好了。
- 修复：Janus 更新后启动，名字带种类的副本要等第一次每分钟检查才并回，期间的归纳还会写进副本；现在每次归纳之前先并。

- Fixed: asked in the conversation to merge duplicate wiki pages that were already merged, the steward was told something that made no sense (「王小广」 still had items to move to 「王小广」), moved items within the page and told you a merge needs the target page empty. It is now told the two names are one page, already merged.
- Fixed: after Janus updated and started, the copies named with their kind were folded back only at the first minute's check, and a look over what came in before then still wrote to them; each look now folds them first.

## 2026.12.10.5

- 改进：出错时点「反馈这个问题」，浏览器里直接打开填好的 GitHub issue，不用再到「设置 › 关于」里转一道。里面有问题的说明、版本和相关日志：任务失败带这个任务的日志，Agent 检查没过带它的检查和登录日志，运行组件或管家没装好带它们的安装日志，另加 Janus 自己日志的最后几行。日志里的密钥、令牌和你的用户目录已经去掉，提交前你能看到、能改全部内容；链接放不下时日志放进剪贴板，粘贴进去就行。「设置 › 关于」里自己写的反馈照旧不带日志。
- 修复（内部）：数据升级的端到端测试按 2026.12.10.3 起的数据结构写旧任务，从最近的版本升级重新测得到。

- Improved: Report This Problem now opens a GitHub issue in your browser filled in at once, without going through Settings › About. It holds the problem, the version and the logs that go with it: a failed run's own logs, an agent's check and sign-in logs when its check failed, the install log when a runtime or the steward did not install, and the last lines of Janus's own log. Keys, tokens and your home folder are taken out, and you see and can edit everything before submitting; when the link cannot hold the logs, they go on your clipboard to paste in. Feedback you write in Settings › About still goes without logs.
- Fixed (internal): the data upgrade end-to-end test writes old runs in the data shape used since 2026.12.10.3, so upgrading from the latest versions is tested again.

## 2026.12.10.4

- 修复：2026.12.10.3 只在夜里回看前才把 Wiki 里名字带种类的副本（比如「张三（人）」）并回原页，更新后这些副本整天还在，管家归纳时还会往里写。现在 Janus 启动后一分钟内就并回；管家之前已经手动抄到原页的条目不再挪第二份。

- Fixed: 2026.12.10.3 folded the wiki's copies named with their kind (such as 「张三（人）」) back into their pages only before the nightly revisit, so after updating they stayed all day and the steward kept writing to them. They are now folded back within a minute of Janus starting, and items the steward had already copied over by hand are not moved a second time.

## 2026.12.10.3

- 修复：管家归纳 Wiki 时，会给已经有页的人、组织、项目和主题再建一页，名字后面带着种类，比如「张三（人）」，要它删也删不掉。现在不会再建；已经建出来的，夜里回看之前自动并回原来那一页，条目和出处一起挪过去，指向它的链接也跟着改。
- 改进：在对话里让管家合并重复的页，它现在做得到（只并它自己写的内容，你写的不动）。
- 改进：Wiki 里的「往来」按日期排，新的在上面，从别的页挪过来的条目也放在对应日期的位置。
- 修复：在团队里连点「交给负责人」或连按 ⌘↩，同一个目标会建出好几个任务；现在发出期间按钮变灰，写着「正在交给负责人…」。
- 修复：任务页不再提到一个不存在的「待处理」区域，成员页的会话标题不再写成「对话」。
- 改进：界面上的叫法进一步统一：团队记忆的一条叫「记忆」，管家把新内容写进 Wiki 叫「归纳」，收拾下载等文件夹叫「收拾」，Web 版等你处理的事和 Mac 应用一样叫「待处理」，「设置 › 用量」不再出现账单一类的说法。
- 改进：Janus 的数据随这一版自动升级（升级前照常备份），存储里的名字和界面统一。

- Fixed: when the steward organized new information into the wiki, it could make a second page for a person, organization, project or topic that already had one, with the kind after the name (such as 「张三（人）」), and could not remove it when asked. It no longer does; the copies already made are folded back into their pages before the nightly revisit, their items and sources moved along and links to them pointed at the page.
- Improved: asked in the conversation to merge duplicate pages, the steward can now do it (only what it wrote; what you wrote stays).
- Improved: a wiki page's timeline runs by date, newest first, and items moved from another page land at their date.
- Fixed: clicking Send to Lead again, or pressing ⌘↩ again, in a team created the same goal several times; the button now greys out and reads Sending to Lead… while it goes out.
- Fixed: the run page no longer points at a Pending section it does not have, and the member page no longer titles its session Chat.
- Improved: more of the app's wording is consistent: one team memory is a memory, the steward organizes new information into the wiki and tidies folders such as Downloads, the web client calls what waits on you Pending as the Mac app does, and Settings › Usage no longer speaks of bills.
- Improved: Janus's data is upgraded with this version (backed up first, as always), so the names in storage match the screens.

## 2026.12.10.2

- 内部：仓库里和 Pi 有关的两份 Node.js 脚本放到一起：Pi 的启动器和扩展在 `backend/pi/adapters/`，管家的 sidecar 在 `backend/pi/steward/`。文件内容没变，管家和 Pi 都不会重新安装。
- 内部：测试用的替身程序和样本数据从 `backend/testdata/` 移到 `backend/tests/fixtures/`，和集成测试放在同一个目录。

- Internal: the repository's two Node.js parts for Pi now sit together: Pi's launcher and extensions in `backend/pi/adapters/`, the steward's sidecar in `backend/pi/steward/`. Their files are unchanged, so neither the steward nor Pi is reinstalled.
- Internal: the test stand-ins and sample data moved from `backend/testdata/` to `backend/tests/fixtures/`, next to the integration tests.

## 2026.12.10

- 修复：交付之后负责人接着派的子任务，如果正赶上上一轮的调度在收尾，有时不会开始；现在收尾时会再看一眼，能开始的照常开始。
- 修复：交付刚出现就点「验收」偶尔被拒；现在负责人这一轮结束之后才显示交付。
- 改进：派发队列统一叫「名额」：排队的任务开始时写「有了名额，开始准备」，立即开始写「不等名额」。
- 改进：Mac 应用记住上次打开的团队用了新的名字，升级后会忘记一次，打开第一个团队。

- Fixed: a subtask the lead handed out after a delivery sometimes never started when the previous round's scheduling was just finishing; it now looks once more before it stops, and starts what can start.
- Fixed: pressing Accept the moment a delivery appeared was sometimes refused; a delivery now shows only after the lead's turn has ended.
- Improved: in Chinese, the dispatch queue's places are now always called 名额 (slots), including the note written when a queued run starts.
- Improved: the Mac app remembers the last team you opened under a new name, so after upgrading it forgets it once and opens the first team.

## 2026.12.09.13

- 改进：界面上统一叫「团队」，不再有的地方写「工作区」；英文界面统一叫 Team。
- 改进：英文界面里「任务」统一叫 Run，不再有的地方写 Task；手机访问的任务列表地址从 `/tasks` 改为 `/runs`。
- 改进：命令行配置数字员工改用 `janus employee`（原来是 `janus role`）；让 Agent 来配置时复制的那段话也跟着改了。
- 修复：修改管家的信息源时，如果正好赶上一次收集，刚关掉的 Janus 对话和团队又会被收进来；现在修改会等这次收集结束再生效。
- 修复：任务页「工作目录」一行不再把「工作目录」写两遍，英文界面也不再显示中文。
- 改进：Janus 的数据随这一版自动升级（升级前照常备份），存储里的名字和界面统一。升级后新对话页会忘记上次选的对话对象一次。

- Improved: the app says Team everywhere instead of Workspace in some places.
- Improved: in English, a 任务 is a Run everywhere instead of Task in some places; on phone access the runs list moves from `/tasks` to `/runs`.
- Improved: digital employees are configured from the command line with `janus employee` (it was `janus role`), and the text copied for an agent to set Janus up says so too.
- Fixed: changing a steward source while a collection was under way brought back the Janus chats and teams you had just turned off; the change now waits for that collection to finish.
- Fixed: the Working Directory line on the run page no longer repeats its label, and no longer shows Chinese in English.
- Improved: Janus's data upgrades with this version (backed up first, as always) so stored names match the screens. After upgrading, the new-chat page forgets your last chat partner once.

## 2026.12.09.12

- 修复：英文界面里任务页、对话和看板上的时长和应用其他地方一样写成 sec、hr，不再有的写 s、h。

- Fixed: in English, durations on the run page, in conversations and on the board say sec and hr like the rest of the app, instead of s and h in some places.

## 2026.12.09.11

- 修复：交付之后你让负责人接着做，它又派了子任务时，团队不再拿上一次的报告提前交付；交付之后的一轮要等负责人自己结束才交付，交付里也只列这一轮做过的子任务。
- 修复：你在子任务的会话里直接结束、它还没交结果时，交给负责人决定接不接受，不再一律算失败；子任务一轮结束没交结果时也交给负责人，不再自动重试。
- 修复：负责人在交付时还没等到你回答的问题，留在交付里作为要你决定的事，验收时一并了结，不再被撤回。
- 修复：服务重启后，你接管着的会话仍由你接管；负责人只在重启前还在推进目标时才接着推进。
- 修复：负责人要求返工时，以它的要求为准，不会被排着的自动重试抢先；上游的结果改了，正在两次尝试之间的下游下次开始时会收到通知。
- 修复：协作者交了结果之后不能再提问把结果盖掉；留给负责人的话按谁留的分开写，不再都算作你说的。
- 改进：Janus 注入给 Agent 的协作说明更短，每条规则只说一遍，交付前的每条消息也不再重复发一遍目标，省 Token。数字员工的指令只写做事方法，不再重复 Janus 已经注入的协作规则；招聘顾问写新指令时也照这个来。
- 改进：交付卡片上的「验收」按钮在暂时不能验收时变灰，悬停说明原因。收件箱和侧栏的颜色由服务端统一给出：等你验收的交付是绿色，让 Agent 停着等的是红色。
- 改进：审计页「标记完成前已提交结构化结果和证据」这条规则认每条验收标准各自的证据。

- Fixed: when you ask the lead for more after a delivery and it hands out subtasks, the team no longer delivers early with the previous report; a round after delivery is delivered only when the lead ends it, and the delivery lists only the subtasks of that round.
- Fixed: when you end a subtask in its session before it hands in, the lead decides whether to take it instead of it always failing; a subtask whose turn ends without a result also goes to the lead instead of being retried on its own.
- Fixed: questions the lead asked you that are still open when it delivers stay with the delivery as decisions for you and are settled when you accept, instead of being withdrawn.
- Fixed: after the service restarts, a session you took over stays yours, and the lead carries on with its goal only if it was working on it before the restart.
- Fixed: the lead's request for rework wins over an automatic retry already queued; when an upstream result changes, a downstream subtask between attempts hears of it when its next attempt starts.
- Fixed: a collaborator that has handed in its result can no longer replace it with a question; notes left for the lead are headed by who left them instead of all reading as yours.
- Improved: the collaboration notes Janus gives agents are shorter, with each rule said once, and the goal is no longer sent again with every message before delivery, which saves tokens. A digital employee's instructions keep to how it works and no longer repeat the rules Janus already gives; the recruiter writes new instructions the same way.
- Improved: Accept on the delivery card is greyed out, with the reason on hover, while the delivery can't be accepted yet. The inbox and sidebar colours come from the service: a delivery waiting for you is green, anything that keeps an agent waiting is red.
- Improved: the audit page's rule that a result and its evidence come before completion counts the evidence given for each criterion.

## 2026.12.09.9

- 新增：在浏览器里直接给 Agent 发布的页面写评论。点页面上方的「评论」，再点要改的地方或选中一段文字，就在那里写；页面上会标出编号。评论、整体意见和页面里填的表单先攒在右边的「待发送」里，刷新或关掉也不会丢，点「发给 Agent」一次发出，Agent 收到的消息写着每条评论在页面的哪里。
- 新增：Agent 可以把要你填的内容做成页面上的表单，你填完和评论一起发回去；页面也能记住你的操作（勾选、计数这类），下次打开还在，换了新版本也在。
- 改进：Agent 改已发布的页面时只需要给改了的部分，可以只改几处文字；两个 Agent 同时改同一个页面时，后发的会先读到最新的再改，不会盖掉对方的修改。
- 改进：Janus 里的 Artifact 窗口和卡片上的「写意见」去掉了，页面都在浏览器里看和评论。

- New: Comment on a page an agent published, right in your browser. Press Comment above the page, then click the spot to change or select some words, and write there; the page numbers each comment. Comments, a note on the whole page and the forms you fill in on the page wait under To send on the right, through a reload or a closed tab, and Send to Agent sends them all at once; the agent's message says where on the page each comment is.
- New: Agents can turn what they need from you into a form on the page, which you fill in and send back with your comments; a page can also remember what you did (ticks, counts and the like), there the next time you open it, and in its new versions too.
- Improved: When an agent changes a published page it gives only what changed, or just a few passages; when two agents change the same page, the later one reads the newest first instead of writing over the other's changes.
- Improved: The Artifact window in Janus and Write Notes on its card are gone: pages are viewed and commented on in the browser.

## 2026.12.09.8

- 改进：设置的栏目按用途分成三组：「应用」是通用、权限、手机访问；「对话与团队」是 Agent、数字员工、资源库、用量；「管家」单独一组。最下面新增「关于」，放更新、新手引导和反馈，「检查更新…」「帮助 › 反馈问题…」和出错卡片上的「反馈这个问题」都打开这里。「通用」只留语言、时区、外观和发送消息。
- 改进：Agent 和数字员工拆成两栏。接入、登录、检查 Agent 和运行组件的版本在「设置 › Agent」，数字员工在「设置 › 数字员工」。出错提示和按钮跟着指过去：Agent 没登录或没通过检查时去「设置 › Agent」，数字员工没绑 Agent 时去「设置 › 数字员工」。
- 改进：输入框默认按 ↩ 发送，⇧↩ 换行。想按 ⌘↩ 发送，在「设置 › 通用 › 发送消息」里改；以前选过的保持不变。

- Improved: settings are grouped by what they're for: App (General, Permissions, Phone Access), Chats & Teams (Agents, Employees, Library, Usage) and Steward. A new About pane at the bottom holds updates, the guide and feedback; Check for Updates…, Help › Send Feedback… and Report This Problem on an error card open it. General keeps only language, time zone, appearance and the send key.
- Improved: Agents and digital employees now have a pane each. Connecting, signing in and checking agents, and their runtime versions, are in Settings › Agents; the employees are in Settings › Employees. Error messages and their buttons point to the right one: an agent that isn't signed in or hasn't passed its check goes to Settings › Agents, an employee with no agent goes to Settings › Employees.
- Improved: the message box sends on ↩ by default, and ⇧↩ starts a new line. To send with ⌘↩ instead, change Send Messages in Settings › General; a choice you made before stays.

## 2026.12.09.7

- 改进：团队交付的是报告时，交付卡片直接用报告呈现结果：最上面是报告的标题和「打开」，负责人的回复收进「负责人的回复」，需要时再展开。这一轮只交了报告时，卡片不再显示「没有子任务」「需要你看的：没有」「改了什么」这几栏；有要你决定的事或 Janus 查出的问题时照常列出。
- 改进：负责人交付报告时，结论只写一句话、提到报告的标题，做完了什么、没做什么都写在报告页面里。

- Improved: when a team delivers a report, the delivery card presents the result through the report itself: its title and Open come first, and the lead's reply folds under The Lead's Reply. A round that delivered only a report no longer shows the "No subtasks", "Needs your look: nothing" and "What changed" sections; decisions for you and problems Janus found are still listed.
- Improved: when the lead delivers a report, its conclusion is one sentence naming the report; what was done and what wasn't go on the report page.

## 2026.12.09.6

- 改进：团队交付的是给你读的报告（调研、分析、方案这类）时，负责人把报告发布成一页 Artifact，表格、图表、怎样核对的、还有什么没做都在页面里，发布时在浏览器里打开。最后的回复只写结论（提到报告的标题）和需要你决定的事，正文不再重复一遍。改代码这类交付照旧写在回复里。
- 改进：交付卡片在结论下面列出这一轮的报告，写着标题和第几版，点「打开」在浏览器里看；复制交付摘要时也带上报告的标题和版本。手机网页上只看得到结论。

- Improved: when a team delivers a report for you to read (research, analysis, a proposal), the lead publishes it as an Artifact page, with the tables, charts, how it was checked and what's left undone, and it opens in your browser. The final reply keeps only the conclusion, naming the report, and anything you need to decide, without repeating the report. Code changes are still reported in the reply.
- Improved: the delivery card lists the round's reports under the conclusion, with the title and version; Open shows one in your browser. A copied delivery summary names the reports and their versions too. The phone web page shows only the conclusion.

## 2026.12.09.5

- 改进：Agent 发布的 Artifact 直接在你的浏览器里打开，每发布一版打开一次，不用再去对话里点。卡片上的「打开」也在浏览器里打开；要切换版本、给 Agent 写意见时点「写意见」，在 Janus 的窗口里看。
- 改进：每一版 Artifact 有自己的地址，只能打开这一版，只有这台 Mac 上的浏览器打得开，局域网和手机都打不开。页面拿不到 Janus 的凭据，也不能借浏览器以你的身份调用 Janus。

- Improved: Artifacts an agent publishes open in your browser right away, once per version, with no need to click in the conversation. Open on a card opens it in the browser too; to switch versions or write notes to the agent, choose Write Notes to view it in a Janus window.
- Improved: each Artifact version has its own address that opens that version only, and only in a browser on this Mac; the local network and phones can't open it. The page can't reach Janus's credentials or use the browser to call Janus as you.

## 2026.12.09.4

- 新增：Agent 可以发布 Artifacts，把报告、图表、可以点的原型、对比表这类要看、要点的东西做成网页交给你。对话、团队的负责人和协作者、值班都能发布；对话里在发布的地方出现一张卡片，写着标题、说明、第几版、几个文件和多大。点「打开」在单独的窗口里看页面，可以切换版本；Agent 改过之后，旧卡片上写「已有新版本」。在窗口下方写意见、点「发送」，意见会发回发布它的那个会话，Agent 照着改了再发一版。每一版都留着，删除对话或任务时一起删除。
- 新增：Artifacts 只在 Mac 应用里打开。页面在单独的网页视图里运行，拿不到 Janus 的登录凭据，也不保留浏览数据，关窗口时一起释放；页面里的脚本会运行，也可能访问网络，窗口顶部写明这一点。点开的其他链接用系统浏览器打开。手机网页上看不到 Artifacts。
- 改进：子任务每次尝试留下的报告和 diff 改叫「输出」（原来叫「产物」），免得和 Artifacts 混淆。升级时已有的数据跟着改名，不用做什么。
- 改进：对话的一轮收起时，发布 Artifact 单独记作「发布 Artifact N 次」，不再算成用看板。

- New: agents can publish Artifacts, turning reports, charts, clickable prototypes and comparison tables into a web page for you. Chats, a team's lead and collaborators, and loops can publish; the conversation shows a card where it was published, with the title, the description, the version, and how many files and how large. Open shows the page in its own window, where you can switch versions; once the agent revises it, older cards say a newer version exists. Write notes below the page and click Send, and they go back to the session that published it, so the agent can revise and publish again. Every version is kept, and goes away when the chat or run is deleted.
- New: Artifacts open only in the Mac app. A page runs in a web view of its own that can't reach Janus's credentials and keeps no browsing data, and it goes away when the window closes; its scripts run and may go online, which the top of the window says. Other links open in your browser. The phone web page doesn't show Artifacts.
- Improved: the report and diffs a subtask's attempt leaves are now called outputs (they were artifacts), so they aren't mistaken for Artifacts. Existing data is renamed when you update; there is nothing to do.
- Improved: when a chat turn is collapsed, publishing Artifacts is counted on its own ("Published N artifacts") rather than as board use.

## 2026.12.09.3

- 改进：出错时说清楚发生了什么、该怎么办、去哪里改。每条报错都按同一个样子显示：标题、下一步要做的事、直接去处理的按钮（如「去设置 › 数字员工」「去设置 › 管家」「重试」），工具的原话收在「详细信息」里，可以复制。不是你造成的问题可以点「反馈这个问题」，内容先填进「设置 › 反馈」，你看过、改过再提交。
- 改进：认得出的常见错误直接写怎么解决，包括 Agent 没登录或额度用完、网络不通、代理或证书拦截、Git 推送被拒、运行组件安装失败、连接的账号要重新登录或受限、读系统通知缺少完整磁盘访问、手机访问的端口被占用。任务、子任务、每次尝试、配置检查、资源库更新、管家和 Wiki 同步的失败都按这个样子显示。
- 改进：操作失败的提示出现在窗口右上角，一直留到你点 × 关掉，不会没看完就消失。和 Janus 服务断开超过几秒时只提示一次，重新连上后自动收起。
- 改进：Janus 服务没能启动、应用内更新失败时，也写明原因和下一步；服务没启动时，「反馈这个问题」直接打开 GitHub 的新建 issue 页。
- 修复：管家用 Anthropic 格式、地址以 `/v1` 结尾时调用模型返回 404，却看不出要改什么（#21）。现在会写明实际请求的地址，并说明去「设置 › 管家」去掉末尾的 `/v1`；地址、模型名、密钥、限流和服务商故障也分别说明该改哪一项。

- Improved: errors now say what happened, what to do, and where to fix it. Every error has the same layout: a title, the next step, buttons that take you there (such as "Open Settings › Digital Employees", "Open Settings › Steward" or "Try Again"), and the tool's own words under Details, ready to copy. When the fault isn't yours, "Report This Problem" fills in Settings › Feedback for you to read and edit before submitting.
- Improved: common errors say how to fix them: an agent signed out or out of quota, no network, a proxy or certificate in the way, a rejected Git push, a failed runtime install, a connected account that needs to sign in again or is limited, no Full Disk Access to read system notifications, and the phone-access port taken. Failures of runs, subtasks, attempts, setup checks, library updates, the steward and wiki sync all use this layout.
- Improved: a failed action shows at the top right of the window and stays until you close it with ×, so it doesn't vanish before you've read it. Losing the Janus service for more than a few seconds is said once, and the notice clears itself when the service is back.
- Improved: when the Janus service fails to start or an in-app update fails, the app says why and what to do next; with no service, "Report This Problem" opens GitHub's new-issue page.
- Fixed: with the Anthropic format and an address ending in `/v1`, the steward's model calls failed with a 404 that didn't say what to change (#21). The steward now shows the address it requested and says to drop the trailing `/v1` in Settings › Steward; a wrong address, model name or key, rate limits and provider outages each say which setting to check.

## 2026.12.09.2

- 修复：改动很大的任务（例如生成了一整个目录、几十万个文件）在「团队」里审阅 diff 时窗口打不开。现在审阅窗口先列出前 500 个文件，顶部可以按路径搜索，其余文件选中或点「显示」时再读；一个文件最多显示前 2000 行，过长的一行截短，完整内容到工作目录查看。审阅意见照常落在原来的那一行上。

- Fixed: reviewing the diff of a run with very large changes (a whole generated directory, hundreds of thousands of files) no longer fails to open. The review window lists the first 500 files with a search by path at the top, and reads the others when one is selected or shown; a file shows its first 2,000 lines, an overlong line is cut short, and the working directory has the rest. Review comments still land on the lines they are about.

## 2026.12.09

- 改进：清理技术债。编排器里过长的文件和函数按职责拆开：一次尝试的各个阶段、一轮会话里的插话和 Agent 的请求、负责人读到的看板消息、重启后的恢复各自独立，重复的代码合成一处。新增测试覆盖在协作者的会话里直接回答它的提问、提问时结束子任务或接管会话，以及两轮之间送到的消息。行为不变。从源码构建时只保留行号调试信息，构建目录占用的硬盘大幅减少。

- Improved: paid down technical debt. The orchestrator's longest files and functions are split by what they do: the phases of an attempt, steering and agent requests within a turn, the board messages the lead reads, and recovery after a restart each stand on their own, and duplicated code is merged. New tests cover answering a collaborator's question from inside its session, ending the subtask or taking it over while a question is open, and messages that arrive between turns. Behavior is unchanged. Builds from source keep only line tables for debugging, so the build directory takes far less disk.

## 2026.12.08.7

- 改进：工具调用每行前有图标，写明用了多久；命令带退出码和 Agent 写的用途，失败的调用用红框标出；经 MCP 的调用写成「用 服务器 · 工具」，点开能直接打开调用涉及的文件。一轮结束时还没回来的调用记成「已取消」，不再一直转圈。
- 改进：工具调用存完整的输入和输出的最后 16000 字，点开能看全；留不下时写明留了多少。
- 改进：Agent 的回复存全文，长回复的结尾不会丢。思考结束后收成一行「想了 N 秒」。
- 改进：Agent 因为长度、步数上限或拒绝提前停下这一轮时，会话里写明原因；Agent 发的提示（例如某个 MCP 服务器不可用）在会话里显示为一行。
- 改进：审批照 Agent 给的标题和说明显示，Agent 建议拒绝的默认选拒绝；输入框为空时 ⌘↩ 批准、⌘⌫ 拒绝，有多个请求时可以前后翻；等你审批的那一步在会话里标出「等你审批」。请求的文字统一由服务端写。
- 改进：对话的回复在等你时发系统通知，处理后收回通知。
- 改进：手机网页上的审批卡显示改动的 diff，表单可以取消；在别处已经回答过的请求，网页上写明「这个请求已经在别处回答了」。
- 改进：排队的斜杠命令各自单独一轮发出，不再和别的消息拼成一段文字；插话没等到 Agent 确认时不再重发，会话里写明可能已经读到。
- 改进：斜杠菜单按来源分组（Agent、Skill、Janus），会话关闭后仍能用上次的命令列表，并写明它可能已经变了；以 `/` 开头却不是命令的草稿发不出去，输入框下提示在 `/` 前加空格。
- 改进：新增 `/janus:mcp` 和 `/janus:skills`，查看这个会话拿到了哪些 MCP 服务器和 Skill。资源库里能看到每个 MCP 服务器的工具，导入的 Skill 以只读方式打开。
- 改进：会话控件（模式、模型等）切换后按会话给的名字显示，不再显示内部 id。
- 修复：之前失败的任务补上失败原因，按它当时写下的文字分为「会话结束」「没能开始」和「失败」（数据版本 76）。

- Improved: each tool call row has an icon and says how long it took; a command shows its exit code and what the agent said it is for, a failed call sits in a red outline, a call through MCP reads "Used server · tool", and the files a call names open from it. A call still out when its turn ends is recorded as cancelled instead of spinning on.
- Improved: a tool call keeps its whole input and the last 16,000 characters of its output, shown when opened; when more was cut, it says how much was kept.
- Improved: an agent's reply is kept whole, its end included. A finished thought folds to one line, "Thought for N s".
- Improved: when an agent stops a turn short (its length or step limit, or a refusal), the session says why; a notice the agent sends (an MCP server unavailable, say) shows as a line in the session.
- Improved: approvals show the title and description the agent gives, with Deny preselected when the agent suggests it; with the composer empty, ⌘↩ approves and ⌘⌫ denies, several requests can be paged through, and the step waiting for approval is marked "Awaiting approval" in the session. The server words every request.
- Improved: a chat reply waiting for you sends a notification, taken back once you've handled it.
- Improved: on the phone, the approval card shows the diff, a form can be cancelled, and a request already answered elsewhere says so.
- Improved: queued slash commands go in as turns of their own, never joined to other messages; a steer the agent never confirmed is not sent again, and the session says it may have been read.
- Improved: the slash menu is grouped by source (Agent, Skill, Janus); a closed session's last command list stays usable, marked as possibly changed; a draft starting with `/` that names no command can't be sent, and the hint says to put a space before the `/`.
- Improved: new `/janus:mcp` and `/janus:skills` show which MCP servers and skills reached a session. The library lists each MCP server's tools, and imported skills open read-only.
- Improved: a switched session control (mode, model and the like) is named as the session offered it, not by its internal id.
- Fixed: earlier failed tasks get their failure reason, from the text they recorded: session ended, could not start, or failed (data version 76).

## 2026.12.08.6

- 修复：管家写 Wiki 时没认出 GitHub 的 OAuth 令牌和应用令牌（`gho_`、`ghs_` 开头），这类令牌可能被写进 Wiki；现在和团队记忆用同一套检查，都会拒绝。
- 修复：审批、表单或协作者的提问刚出现就去处理，偶尔会提示「没有等待中的决定」；现在先挂上等待，再显示出来。
- 修复：对话的旧会话加载不了、要重开 Agent 时，这期间发出的消息可能丢掉，新会话收不到；现在留给新会话，按发送的顺序送进去。
- 改进：清理技术债。删掉没有客户端在用的接口和数据：读 MCP 服务器值的旧接口（编辑器早已改用草稿接口，返回凭据的接口少了一个）、Run 视图里没人读的看板结论、交接和决定列表（服务端每来一个事件都要算一遍）、`/api/meta` 里没人读的两项；合并服务端和 Mac 应用里重复的代码，用字符串表示的状态改成类型；端到端测试里几处偶发失败的原因一并修掉。

- Fixed: when writing the wiki, the Steward did not recognize GitHub OAuth and app tokens (starting `gho_` or `ghs_`), so such a token could end up in it; it now uses the same check as the team memory, and both refuse them.
- Fixed: acting on an approval, a form or a collaborator's question the moment it appeared could fail with "no decision waiting"; the decision now waits before it is shown.
- Fixed: when a chat's old session could not be loaded and its agent had to start again, a message sent meanwhile could be lost; it now goes to the new session, in the order sent.
- Improved: technical debt cleared. Removed what no client used: the old route reading an MCP server's values (the editor has long used the draft route, so one fewer route returns credentials), the run view's board results, handoffs and decisions nobody read (worked out on every event), and two unread fields of `/api/meta`. Repeated code in the server and the Mac app is shared, states held as strings are typed, and the causes of a few intermittent end-to-end failures are fixed.

## 2026.12.08.5

- 改进：自己加的 MCP 服务器，卡片上多了「也收」开关，一键在「只查不收」和「也收」之间切换。打开后马上收一遍，卡片上直接改「想收什么」；关掉回到只查，写过的「想收什么」留着。原来的「也收它的内容…」去掉了。
- 改进：「想收什么」下面的说明写清它怎么用：收集的 Agent 不是先全收再过滤，而是照这段话去查，再一条条决定收还是跳过；写清去哪找、要什么、不要什么；它只收进来写摘要，不替你处理。

- Improved: a server you added has a Collect too switch on its card, turning it between only looked into and collected from. Turned on, it collects at once and you change what to collect right on the card; turned off, it is only looked into again and what you wrote is kept. Collect From It Too… is gone.
- Improved: the note under What to collect says how it is used: the collecting agent doesn't take everything and filter it, it looks things up by these words and keeps or skips each; say where to look and what you want and don't; it only collects and summarizes, it doesn't act for you.

## 2026.12.08.4

- 改进：管家的对话是一个一直在的 Agent，不再按天截断。它记得前面说过的话和查过的东西，对话长了自己整理成摘要接着聊，对话里在整理处留一行；它回答时你补的一句会插进这一轮，一条回答答两句。清空对话时摘要一起清掉。
- 改进：后台的事不进对话。收账号、整理和回看时，对话里不写「正在……」，也不标着「在干活」，只写管家回你、写简报时在做什么。整理、回看和合并 Wiki 冲突出的错在 Wiki 那一行下面提示，收集账号出的错在账号卡片上。
- 改进：每日简报到点由 Janus 在对话里请管家写，写之前先整理一遍新收进来的内容；写好后对话里留一行「写了今天的简报」，点开在简报页看。一天只有一份简报：简报页的「现在写」马上写一份，同一天再写就替换当天那份，简报列表、操作记录和对话里那一行都只留新的。
- 改进：外部账号由一个收集的 Agent 来收。GitHub、Gmail、Notion 和你自己的 MCP 服务器，每个都有一段「想收什么」，用平常的话写，Agent 用这个账号的只读工具查，照这段话决定收什么、跳过什么，跳过的每条写明原因；点「以后收这类」会在这段话后面加一句。连接时的预览让它真跑一遍，什么都不存。本机的日历、提醒事项、备忘录、系统通知和 Agent 会话照旧按固定的规则读。
- 改进：自己的 MCP 服务器现在也能选「也收」。只查不收的服务器，卡片上有「也收它的内容…」，选上后写一段「想收什么」，收集的 Agent 就用勾上的工具按这段话收。信息源页「服务」那组的说明写明这两种用法。
- 改进：信息源页的「现在看一遍」也收连接的账号和设成「也收」的 MCP 服务器。点了以后置灰，写「正在收…」，收完再恢复；后台在整理时置灰并写「整理中」。文件夹卡片上的「现在看看」在后台有事时也置灰。
- 改进：跟进到了截止时间，Janus 在对话里提醒你一次，连着微信时也发到微信；团队的提问、批准、交付照旧写成团队消息。两者都不调用模型。
- 改进：管家把事交给团队只起草。每个团队只有「不能派」和「先问我」两档，目标写成草稿列在对话上方，你点「派出」或回复「派N」才派出。原来设成「直接派」的团队升级后是「先问我」。
- 改进：夜里的「巡检」改名「回看」，只整理已有的页；文件夹的整理方案随每次整理一起看，到期了才提。
- 修复：重新打开已有的连接时，窗口标题写「修改「名字」」，不再是「添加远程 MCP 服务器」。
- 移除：主动判断去掉了。系统通知的应用只分收或不收，收进来的通知在整理时记成跟进和 Wiki；「主动提醒」的开关、安静时段和「留下的事」都没有了。
- 移除：连接账号时勾选「读什么」「只收发件人和标题」和 Gmail 与 GitHub 之间的去重设置，都由「想收什么」代替。
- 升级说明：数据版本 74 给管家的对话加上起点和摘要，已有的对话从还在的最早一句开始。数据版本 75 删掉主动判断的数据（告诉你和汇总的消息、主动和安静时段的设置），「直接派」的团队改成「先问我」，通知应用里设成不收的去掉，每个已连接的账号填上原来的默认说法作为「想收什么」，之前跳过的记录不保留。

- Improved: the Steward's conversation is one agent that stays, no longer cut off each day. It remembers what was said and what it looked up; when the conversation gets long it folds it into a summary and carries on, leaving a line where it did; something you add while it answers goes into that turn, and one answer covers both. Clearing the conversation clears the summary too.
- Improved: background work stays out of the conversation. While accounts are collected, organized or reviewed, the conversation says nothing like "Collecting…" and doesn't show the Steward as busy; it only says what the Steward is doing to answer you or write the brief. Errors from organizing, reviewing and merging wiki conflicts show under the wiki's status line; account collection errors show on the account's card.
- Improved: at brief time Janus asks the Steward in the conversation to write the daily brief, after a look over what came in; once written, a line "Wrote today's brief" opens it on the briefs page. There is one brief per day: Write now on the briefs page writes one at once, and writing again the same day replaces that day's brief, in the list, the log and the conversation's line.
- Improved: accounts are collected by a collecting agent. GitHub, Gmail, Notion and your own MCP servers each have a "What to collect" text in plain words; the agent looks through the account's read-only tools, keeps and skips by that text, and says why for each thing it skipped; Collect these adds a sentence to it. The preview when connecting runs it once and keeps nothing. Calendar, Reminders, Notes, notifications and agent sessions on this Mac are still read by fixed rules.
- Improved: your own MCP server can now be collected too. A server only looked into has Collect From It Too… on its card; choose it and write what to collect, and the collecting agent collects with the tools you ticked, by those words. The Services group on the sources page explains both uses.
- Improved: Look Now on the sources page also collects connected accounts and MCP servers set to collect. It greys out once clicked and says "Collecting…" until it is done; while the background organizes it greys out and says "Organizing". A folder card's Look Now greys out too while the background is busy.
- Improved: when a follow-up comes due, Janus reminds you once in the conversation, and in WeChat when it is connected; a team's questions, approvals and deliveries are still team messages. Neither calls the model.
- Improved: the Steward only drafts work for a team. Each team is either Off or Ask me; the goal is a draft above the conversation, and it goes once you click Send or reply "send N". Teams set to send at once become Ask me after upgrading.
- Improved: the nightly check is now called the review and only tidies pages already there; a folder's tidying plan is looked at with each look over what came in, when it is due.
- Fixed: re-opening a connection titles the sheet "Change “name”" instead of "Add Remote MCP Server".
- Removed: proactive judging. A notification app is either collected or not, and collected notifications become follow-ups and wiki pages when looked over; the proactive reminders switch, quiet hours and the list of what was held back are gone.
- Removed: choosing what an account reads, collecting only senders and subjects, and the Gmail and GitHub duplicate setting; "What to collect" replaces them.
- Upgrade note: data version 74 gives the Steward's conversation a start and a summary, starting existing conversations at their earliest line still kept. Data version 75 removes proactive judging's data (its tell and digest messages, and the proactive and quiet-hours settings), turns teams set to send at once into Ask me, drops notification apps set to off, fills each connected account's "What to collect" with what it used to read by default, and does not keep what was skipped before.

## 2026.12.08.3

- 改进：管家派出的任务要你批准一条命令或填一张表时，在对话里（包括微信）用自己的话回复就行，以前只能回到 Mac 或手机网页上处理。「等你批准 #N」列出带字母的选项（允许一次、始终允许、拒绝），「等你填写 #N」列出要填的字段；你回「#2 始终允许，别删 src」，管家按你选的那项批准，补充的话转给提出请求的 Agent；回「#3 名字叫 janus」，它替你填好交上去。批准要说清选哪一项，没说清管家会先问你；管家同一轮里读过通知、文件或账号里的内容时，批准和填写要你再回复一次，外面的文字替你批准不了。验收仍在 Mac 或手机网页上完成。

- Improved: when a run the Steward passed on needs you to approve a command or fill in a form, reply in your own words in the conversation, WeChat included; before, it had to be done on the Mac or the phone's web page. "Needs your approval #N" lists its options by letter (Allow Once, Always Allow, Deny), and "Needs your input #N" lists the fields to fill in. Reply "#2 always allow, but leave src alone" and the Steward approves with the option you picked and passes the rest on to the agent that asked; reply "#3 the name is janus" and it fills the form in for you. An approval needs a clear choice, and the Steward asks when you did not make one. When the Steward has read notifications, files or accounts in the same turn, it asks you to reply once more before approving or filling in, so words from outside cannot approve anything for you. Accepting a delivery stays on the Mac or the phone's web page.

## 2026.12.08.2

- 新增：管家的 Wiki 能同步到你自己的 Git 仓库，用来备份，也能带到另一台 Mac。在 Wiki 页点「同步到 Git 仓库…」，填一个只有你能读的仓库地址（https 或 SSH），「测试并连接」逐项检查：地址对不对、连不连得上、是不是不登录也读得到（公开仓库不接受，Wiki 里有你的私事）、能不能写入、仓库是空的还是已经有 Wiki；有一项没过就写明原因，什么都不存。连上后 Wiki 和它的全部历史推上去，之后这台 Mac 一有改动就推送，每 5 分钟拉一次别处的改动，也可以点「立即同步」。换一台 Mac 填同一个地址，Wiki 就回来了，谁写了哪一行也一样。用的是这台 Mac 上 Git 已有的登录，Janus 不保存密码，地址里带密码的不接受。
- 新增：两边改到同一处时：一边是你写的、一边是管家写的，用你的；两边都是你、或都是管家（两台 Mac 的管家），交给管家在两边原文里挑，「操作记录」写明它选了哪边、为什么；私有页、管家没设置好或挑不出来时两边都留，页上提醒你整理。仓库里一次删掉超过 3 页，或仓库的历史被改写时，先在 Wiki 页上问你。合并在一旁做完再换上，Wiki 的文件不会出现一半的合并。「断开」和「删除管家的全部数据」都不动仓库里的内容。
- 升级说明：数据版本 73 在管家的设置里加上仓库地址，已有的都没有连接。

- New: the Steward's wiki can sync to a Git repository of your own, to back it up and to take it to another Mac. On the wiki, choose Sync to a Git repository…, give a repository only you can read (an https or SSH address), and Test and connect checks it step by step: the address, that it answers, that it can't be read without signing in (public repositories are refused, since the wiki holds your private matters), that this Mac can write to it, and that it is empty or already holds a wiki. If a step fails it says why and nothing is kept. Once connected, the wiki goes up with its whole history; from then on each change here is pushed, changes made elsewhere are fetched every 5 minutes, and Sync now does it at once. On another Mac, give the same address and the wiki comes back, with who wrote each line. It signs in with this Mac's own Git; Janus keeps no password, and addresses carrying one are refused.
- New: when both sides changed the same lines: if one side is yours and the other the Steward's, yours wins; if both are yours, or both the Steward's (from two Macs), the Steward picks between the two originals and the log says which and why; private pages, a Steward not set up, or a pick that fails keep both sides, and the page asks you to tidy it. If the repository takes out more than 3 pages at once, or its history was rewritten, the wiki asks you first. Merges are made apart and then put in place, so the wiki's files never hold a merge half done. Disconnecting and deleting all Steward data leave the repository as it is.
- Upgrade note: data version 73 adds the repository address to the Steward's settings; nothing is connected after upgrading.

## 2026.12.07.4

- 新增：管家帮你收拾文件夹。展开文件夹信息源的卡片，在「让管家整理」里选「每天」或「每周」（默认不整理，只读），它就按这个间隔看一眼这个文件夹，提一份整理方案：装过的安装包移到废纸篓、截图归到一处、乱放的文件挪进该去的地方。「现在看看」马上看一次。方案出现在管家对话的上方和文件夹卡片上，打开后按类列出每一项和执行时不会做的事，不想要的取消勾选，点一下执行；执行前按文件夹现在的样子再查一遍，提方案之后改过的、最近 7 天动过的不进废纸篓，不覆盖已有的文件，跳过的写明原因。没有永久删除：移走的进系统废纸篓，能在 Finder 里放回。做完在「操作记录」里可以整份撤销。执行只能在 Mac 应用里点，微信和手机网页都不行。
- 升级说明：数据版本 72 加整理方案的表，已有的文件夹都是「不整理」。

- New: the Steward tidies your folders. Open a folder source's card and choose Daily or Weekly under Let the steward tidy (it only reads the folder by default); it then looks at the folder on that schedule and proposes a plan: installers you already used go to the Trash, screenshots go together, stray files move where they belong. Look now looks at once. The plan shows above the Steward chat and on the folder's card; open it to see each change grouped by kind and what running it never does, untick what you don't want, and run the rest in one click. Each change is checked again against the folder as it is: anything changed since the plan, or in the last 7 days, stays out of the Trash, nothing is overwritten, and what was left alone says why. Nothing is deleted for good: what goes goes to the system Trash, where the Finder can put it back. The whole plan can be undone from the log. Plans run only from the Mac app, never from WeChat or the phone.
- Upgrade note: data version 72 adds a table for tidying plans; every folder you already have starts with no tidying.

## 2026.12.07.3

- 移除：管家去掉「永远不读」。验证码、密码和安全提醒、银行和账单、含证件号或卡号的内容不再被挡住，在信息源收的范围里就和别的内容一样收进来、发给你配置的模型。「设置 › 管家 › 隐私」里的这张卡片、连接表单里的说明和信息源卡片上「今天有几条永远不读」都去掉了。不想让管家看到的，就不加那个信息源、不给那个应用选档，或在连接器上不收那一类。「管家认得的你」照旧，通讯录、短信和照片照旧不读。
- 修复：在「设置 › 数字员工」点「试聊」后，设置会关上，直接看到和数字员工的对话；设置开着时从菜单开新对话、点系统通知也一样。
- 升级说明：数据版本 71 删掉「永远不读」的设置，以及因它跳过的记录。

- Removed: the Steward no longer has Never Read. Codes, password and security alerts, bank and billing mail, and anything with an ID or card number are no longer stopped: within what a source collects, they come in and are sent to your model like everything else. The card in Settings › Steward › Privacy, the note in the connect sheet and the "never read today" count on source cards are gone. To keep something from the Steward, don't add that source, don't give that app a tier, or don't collect that kind on the connector. Who You Are to the Steward stays, and Contacts, Messages and Photos are still never read.
- Fixed: Try in Settings › Employees now closes Settings and shows the chat with the employee; starting a New Chat from the menu or opening a notification while Settings is open does the same.
- Upgrade note: data version 71 removes the Never Read settings and what it had left aside.

## 2026.12.07.2

- 新增：招聘顾问也能调整已有的数字员工。让它改某个人的名字、职责、分组或指令，它先读这个人现在的指令再改，交给你确认；新的人和修改可以在同一批里。对话里的卡片标出哪些是修改，确认表单写明每一处改了什么，改了指令时能对照原来的指令。保存只改这些，不动它的 Agent、模型和权限。
- 稳定性：升级依赖：编排器的 11 个 Rust 依赖，包括 ACP、SQLite（rusqlite 0.43）、MCP、时间库 jiff 1.1 和代码模式用的 QuickJS；Web 客户端的 Preact 和 Vite；管家用的 pi SDK 1.8。

- New: the Recruiter can rework the digital employees you already have. Ask it to change someone's name, duty, group or instructions; it reads their current instructions first and hands you the change to confirm, and new employees and changes can come in the same set. The card in the chat marks which ones are changes, the sheet says what each change does and shows the current instructions next to the new ones. Saving changes only those, leaving the employee's agent, model and permissions alone.
- Stability: dependency updates: 11 Rust crates for the orchestrator, including ACP, SQLite (rusqlite 0.43), MCP, jiff 1.1 and the QuickJS used by code mode; Preact and Vite for the web client; the pi SDK 1.8 for the Steward.

## 2026.12.06.10

- 修复：暂停中的任务交付后，卡片显示「已交付 · 等你验收」，不再停在「已暂停」；交付后再追问，任务按运行中显示，工具栏是「暂停」而不是「继续」。已经暂停的任务不能再暂停，没暂停的不能「继续」。
- 修复：Janus 在管家的回答写好、还没发回微信时停了，重启后 24 小时内会把这条回答补发出去，超过 24 小时标为「没发回微信：Janus 中途停了」，不再一直停在等待发送。
- 修复：连接 GitHub、Notion 或自己的 MCP 服务器时，浏览器里登录成功、但服务器连不上，表单显示错误，不能保存；以前会存下一个没有工具的连接器，之后所有工具都显示成「新工具」。
- 修复：Janus 服务启动后又退出时，应用回到启动页，显示退出原因和「重试」，不再停在旧数据上。
- 改进：Agent 账号登录完成后由服务端自动检查，从 Web 版、`janus` 命令行发起的登录，或登录中途重启过应用，也会检查。
- 升级说明：数据版本 70 把回答已经写好、还没发回微信的条目标成「正在发送」。

- Fixed: a run delivered while paused shows Delivered · Awaiting acceptance instead of staying on Paused; after a follow-up it shows as running, and the toolbar offers Pause, not Resume. A paused run can't be paused again, and one that isn't paused can't be resumed.
- Fixed: if Janus stops after the Steward wrote an answer but before it went back to WeChat, the answer is sent after the restart within 24 hours, and past that it is marked as not sent because Janus stopped, instead of staying unsent forever.
- Fixed: when connecting GitHub, Notion or your own MCP server, a sign-in that succeeds in the browser but can't reach the server shows the error and can't be saved; it used to save a connector with no tools, whose tools all later showed as new.
- Fixed: when the Janus service exits after start-up, the app goes back to the start-up page with the reason and Retry, instead of staying on stale data.
- Improved: the server checks an agent account once its login finishes, so logins started from the web client or the `janus` CLI, or during which the app restarted, are checked too.
- Upgrade note: data version 70 marks answers already written but not yet sent back to WeChat as sending.

## 2026.12.06.9

- 改进：「永远不读」管住所有信息源。以前只对连接的账号生效，现在文件夹、Agent 会话和系统通知也先过一遍：挡住的不收、不发给模型，含证件号或卡号的只留标题。Agent 会话只按你自己写的话判断，标题里出现一个工作用词不会挡掉整个会话。每张卡片写今天有几条没读，隐私页的计数包括所有信息源。
- 修复：macOS 15 上，停在对话最底部时，新回复到了视图不再停在半路，会继续跟到最新一条；你往上翻过的位置照旧保持。
- 修复：退出登录、清空模型密钥或让管家忘掉你时，文件删不掉会报错，不再说已经删了。
- 修复：资料库的 MCP 服务器在会话结束时正好在启动或被使用的，现在也会停掉，不再一直跑到会话被释放。
- 修复：管家的接口收到字段类型不对或缺了必填字段的请求时返回 400，什么都不改。以前类型不对的字段被悄悄忽略，还回答成功。
- 修复：发到微信时读数据库失败会记进日志，不再当成「没有要发的」悄悄跳过。
- 改进：收件箱和菜单栏的「N 个任务在干活」数的是同一批任务。
- 改进：Web 客户端里一天以前的时间和 Mac 应用写法一样（「昨天 09:05」、日期、跨年时带年份），按 Janus 的时区算。
- 改进：信息源的默认名字按界面语言显示，换了语言跟着变。状态颜色、设置步骤和资料库检查结果的文字改由服务端给出。
- 稳定性：编排器的 Rust 固定在 1.100.1；CI 的 lint 和测试并行跑；托管的 macOS 测试只在本机那一路测过时才让出；Dependabot 每周提出依赖更新。
- 升级说明：数据版本 62 把数据版本 42 按行号收的通知条目换成现在的键；63 删掉管家只写不读的列；64 把简报时间和安静时段存成一天中的第几分钟；65 给早先存的模型密钥补上版本；66 清掉存成默认名的信息源名字，改按界面语言显示；67 把发到微信的回答、简报和团队消息放进一个发件箱；68 去掉 Agent 记录里和运行时重复的类型；69 把管家的操作记录按种类整理，对不上种类的行删掉。

- Improved: Never Read covers every source. It used to apply only to connected accounts; now folders, Agent sessions and notifications go through it too: what it stops is neither collected nor sent to the model, and anything with an ID or card number keeps only its title. Agent sessions are judged only on your own words, so a work word in a title doesn't stop a whole session. Each card says how many things were never read today, and the privacy page counts every source.
- Fixed: on macOS 15, when you're at the very end of a conversation, a new reply no longer leaves the view stopped short; it follows to the newest row. Where you scrolled back to is still kept.
- Fixed: signing out, emptying the model key or having the Steward forget you reports an error when the file can't be deleted, instead of saying it's gone.
- Fixed: a library MCP server that was starting or in use when its session closed is now stopped too, instead of running until the session is released.
- Fixed: the Steward's routes answer a field of the wrong type or a missing required field with 400 and change nothing. A field of the wrong type used to be ignored quietly, with a success reply.
- Fixed: a failed database read while sending to WeChat is logged instead of being taken as nothing to send.
- Improved: the inbox and the menu bar's "N tasks at work" count the same tasks.
- Improved: the web client writes times past a day as the Mac app does (Yesterday 09:05, the date, the year when it differs), in Janus's time zone.
- Improved: a source's default name follows the app's language. Status colors, setup steps and library check results are worded by the server.
- Stability: the orchestrator's Rust is pinned to 1.100.1; CI runs lint and tests in parallel; the hosted macOS leg stands down only when the local leg tested; Dependabot proposes weekly dependency updates.
- Upgrade note: data version 62 moves the notification items version 42 kept by row number to the current key; 63 drops the Steward's write-only columns; 64 stores the brief time and quiet hours as minutes of the day; 65 gives model keys saved earlier a version; 66 clears source names saved as the default name, which now follows the app's language; 67 puts the replies, briefs and team messages sent to WeChat in one outbox; 68 drops an agent's kind, which repeated its runtime; 69 sorts the Steward's log by kind and deletes rows that fit no kind.

## 2026.12.06.8

- 文档：README 里管家的信息源按「这台 Mac」「Apple 应用」「账号」「服务」四组写，补上不读的内容和登录凭据只存在本机。应用和 2026.12.06.7 相同。

- Docs: the README describes the Steward's sources in four groups, This Mac, Apple apps, Accounts and Services, with what it never reads and that sign-ins stay on this Mac. The app is the same as 2026.12.06.7.

## 2026.12.06.7

- 新功能：管家能连接你的账号了。在「上下文 › 信息源」的「添加」里选 GitHub、Gmail、Notion，或者填一个自己的远程 MCP 服务器（HTTP 或 SSE）。连接前先写明会读什么、不读什么、经过谁。GitHub 在浏览器里授权，Janus 只请求读通知的权限；Gmail 用邮箱和应用专用密码（要先开两步验证），只读地打开邮箱，不发信、不改动，连「已读」都不会标；Notion 在浏览器里登录后回到这台 Mac。保存前能预览按现在的设置会收进几条、跳过几条。
- 新功能：管家能读这台 Mac 上的日历、提醒事项和备忘录。在「添加」里选一个，读过说明后点「允许 Janus 读…」，在 macOS 弹出的对话框里点「允许」。Janus 不读这些应用的数据库和文件，不需要完全磁盘访问。日历读过去一天和之后两周的日程，默认跳过拒绝了的邀请、订阅的日历和节假日；提醒事项读没完成的和最近 7 天完成的；备忘录读最近改过的，加了密码的和「最近删除」里的不读。点了「不允许」时，表单会说去「系统设置」的哪一栏打开。
- 新功能：都只读。只有标了只读的工具能用，会改东西的工具勾不上。每张卡片写今天收进几条、跳过几条和为什么，跳过的列出标题，一类跳过的可以改成以后收。自己的服务器只在回答时查，不收进来，回答下面写着查了哪个。
- 新功能：「设置 › 管家 › 隐私」多了「管家认得的你」和「永远不读」。验证码和登录提醒、密码和安全提醒、银行和账单默认不读，含证件号或卡号的只收标题；也可以自己加发件人、域名或关键词。挡住的不收、不发给模型。
- 改进：「上下文 › 信息源」按「这台 Mac」「Apple 应用」「账号」「服务」四组排，「添加」菜单用同样的分组，每项有认得出的图标。每组标题旁写多久看一遍、要什么权限，组里还能加的在最后一行列出来，点了直接加。只能有一个的（系统通知、日历、提醒事项、备忘录）加过以后置灰；Agent 会话加过以后，菜单里这一项改成「加另一个账号的目录…」，加到已有的卡片上。Agent 会话卡片上的「Janus 对话」「Janus 团队」标着「Janus 数据库」，和目录区分开。
- 改进：以前从「信息」「通讯录」「照片」的通知收进来的内容在升级时删掉，系统通知里给它们选过的档也去掉（2026.12.06.6 起已经不再读它们）。
- 修复：已经有 Agent 会话时再加一个会被拒绝，不会把同样的会话读两遍。
- 登录凭据只存在这台 Mac 上的单独文件里，不进数据库和日志；退出登录或移除信息源时一起删掉。
- 升级说明：数据版本 59 给收进来的内容加上链接，记下每次回答查过什么和跳过的标题；60 把测试版里连过的 GitHub 和 Gmail 换成新的登录方式，要重新登录一次，已经收进来的内容留着；61 删掉从「信息」「通讯录」「照片」的通知收进来的条目，清空它们证据的内容，去掉它们的档。

- New: the Steward can connect your accounts. Under Context › Sources, Add offers GitHub, Gmail, Notion, or a remote MCP server of your own (HTTP or SSE). Before connecting it says what it reads, what it doesn't, and who the data passes through. GitHub is authorized in the browser and Janus asks only to read notifications; Gmail takes your address and an app password (2-Step Verification must be on) and is opened read-only, never sending or changing anything, not even marking mail read; Notion signs in in the browser and comes back to this Mac. Before saving, a preview shows how many items would come in and how many would be skipped as set now.
- New: the Steward can read Calendar, Reminders and Notes on this Mac. Pick one from Add, read what it does, click Allow Janus to Read…, and click Allow in the dialog macOS shows. Janus doesn't read these apps' databases or files and needs no Full Disk Access. Calendar reads events from a day ago to two weeks on, skipping declined invitations, subscribed calendars and holidays by default; Reminders reads open reminders and those done in the last 7 days; Notes reads notes changed lately, never locked notes or Recently Deleted. If you click Don't Allow, the sheet says which pane of System Settings to turn it on in.
- New: all read only. Only tools marked read-only can be used; tools that change things can't be turned on. Each card says what came in today, what was skipped and why, lists the skipped titles, and lets you collect a skipped kind from now on. Your own servers are only looked into while answering, not collected, and the reply says which one it looked into.
- New: Settings › Steward › Privacy adds "Who You Are to the Steward" and "Never Read". Codes and sign-in alerts, password and security alerts, and bank and billing mail are never read by default, and anything with an ID or card number keeps only its title; you can add senders, domains or words of your own. What they stop is neither collected nor sent to the model.
- Improved: Context › Sources is in four groups, This Mac, Apple apps, Accounts and Services, and the Add menu uses the same groups, each item with an icon you recognize. Each group says how often it is read and what it needs, and lists what it can still add at its end, one click to add. What there can be only one of (Notifications, Calendar, Reminders, Notes) is greyed once added; once Agent sessions is added, its menu item becomes Another account's folder…, which adds to the existing card. Janus chats and Janus teams on the Agent sessions card are marked Janus database, apart from the folders.
- Improved: what was collected from Messages, Contacts and Photos notifications before is deleted on upgrade, and their tiers in the notifications source are removed (they are not read since 2026.12.06.6).
- Fixed: adding a second Agent sessions source is refused, so no session is read twice.
- Sign-ins are kept only on this Mac, in a file of their own, never in the database or logs; signing out or removing the source deletes them.
- Upgrade note: data version 59 adds links to collected items, and records what each reply looked into and the skipped titles; 60 moves GitHub and Gmail accounts connected in the RCs to the new way of signing in, so they ask to sign in once again and keep what they collected; 61 deletes the items collected from Messages, Contacts and Photos notifications, clears the words of their evidence and removes their tiers.

## 2026.12.06.6

- 改进：管家不再读「信息」（短信）、「通讯录」和「照片」的通知。它们不出现在系统通知的应用列表里，也不能选档；以前给它们选过的档不再生效，这些应用的新通知不会被收集，也不会被判断或发给模型。

- Improved: the Steward no longer reads notifications from Messages, Contacts or Photos. They don't appear in the notifications source's list of apps and can't be given a tier; a tier given to them before no longer applies, so their new notifications are never collected, judged or sent to the model.

## 2026.12.06.5

- 改进：对话输入框下面的模型、推理强度、模式、上下文用量、状态和按钮始终在一行；窗口太窄时左边的选项横向滚动，不再折成两行。
- 改进：输入框下面只显示模型、推理强度和权限模式。Agent 自己的其他设置（例如 Claude Code 的 Ultracode、Codex 的 Fast）不再显示在这里。

- Improved: under a conversation's composer, the model, effort, mode, context usage, state and buttons always stay on one row; when the window is too narrow, the choices on the left scroll sideways instead of wrapping onto a second row.
- Improved: only the model, effort and permission mode are shown under the composer. An agent's own other settings (Claude Code's Ultracode, Codex's Fast) are no longer shown there.

## 2026.12.06.4

- 文档：免费额度和招募种子用户两篇文章合成一篇，换了新封面。应用本身没有变化。

- Docs: the free-tokens post and the call for seed users are now one post with a new cover. The app itself is unchanged.

## 2026.12.06.3

- 修复：窗口较窄、输入框下面的模型、推理强度等选项换成两行时，上下文用量和菜单对齐了，不再浮在上面。

- Fixed: when the window is narrow and the model, effort and other choices under the composer wrap onto two rows, the context usage lines up with the menus instead of floating above them.

## 2026.12.06.2

- 改进：管家和功能连在一起的设置回到各自的页面上：每日简报的时间和发到微信在简报页的按钮里，整理间隔在 Wiki 上，主动提醒和安静时段在通知信息源的卡片上，能把事交给哪些团队在「与团队协作」页。「设置 › 管家」只留名字、模型、微信和隐私。
- 改进：设置的侧栏改为通用、权限、管家、数字员工、资源库、用量账单、手机访问、反馈。

- Improved: the Steward's settings that belong to a feature are back on its page: the daily brief's time and sending it to WeChat behind the briefs page's button, the organizing interval on the wiki, proactive reminders and quiet hours on the notifications source's card, and which teams it may pass work to on the teams page. Settings › Steward keeps its name, model, WeChat and privacy.
- Improved: the Settings sidebar now reads General, Permissions, Steward, Employees, Library, Usage, Phone Access, Feedback.

## 2026.12.06

- 改进：所有设置都收进「设置」。侧栏依次是通用、管家、数字员工、资源库、用量账单、手机访问、权限、反馈。管家的名字、模型、微信、每日简报、整理间隔、主动提醒和安静时段、能把事交给哪些团队、隐私都在「设置 › 管家」；管家页上不再有齿轮和弹出的设置，写着现在怎样的地方点一下就打开对应的那一节。
- 改进：macOS 权限和本机环境从「通用」挪到单独的「权限」一栏；反馈也成了设置里的一栏，「帮助 › 反馈问题…」打开它，侧栏底部不再有单独的反馈按钮。
- 改进：新手引导只剩一页：找一个你电脑上的 Agent（比如终端里的 Claude Code 或 Codex），把引导给的一句话发给它，由它帮你配好 Janus。引导右上角能直接切换中文和 English。
- 新功能：管家会把跟进维护成真的：后来的信息说明一件事办完了、不需要了或被别的取代，它关掉这条跟进并写明原因；内容或截止时间变了，它直接改。两种都记在操作记录里，能撤销。
- 移除：管家不再整理文件夹（新建文件夹、移动文件的方案和审批都去掉了）。文件夹信息源还在，只读。已经按方案移动过的文件留在原处。
- 修复：用 Agent 或 `janus` 命令配好数字员工后，应用里马上显示它用的 Agent 和模型，不用重启。
- 修复：管家对话下方的失败提示写明是哪件事、什么时候没做成（例如「10:31 写简报没做成：…」），不再一直挂着一句不知来由的「上次没做成」。
- 修复：管家看到的当前时间带上 UTC 偏移和时区名（例如「UTC+08:00 (Asia/Shanghai)」），不再写成可以指中国也可以指美国中部的「CST」。管家按「设置 › 通用 › 时区」计时，没选时跟着 macOS 的时区。
- 升级说明：数据版本 57 删掉整理文件夹的方案和相关的操作记录，58 给跟进加上管家关掉它的原因。

- Improved: every setting is in Settings now. Its sidebar reads General, Steward, Employees, Library, Usage, Phone Access, Permissions, Feedback. The Steward's name, model, WeChat, daily brief, organizing interval, proactive reminders and quiet hours, which teams it may pass work to, and privacy are all under Settings › Steward; the Steward's page has no gear or settings popups any more, and where it says how something stands, a click opens that section.
- Improved: macOS permissions and the host environment moved out of General into their own Permissions pane; Feedback is a pane too, opened by Help › Send Feedback…, and the separate feedback button at the bottom of the sidebar is gone.
- Improved: the guide is one page: find an agent on your Mac (Claude Code or Codex in your terminal, say), send it the line the guide gives, and it sets Janus up for you. A switch at the top right changes between 中文 and English right there.
- New: the Steward keeps follow-ups true: when something later says one is done, no longer needed or replaced, it closes it and says why; when its text or due time changed, it changes it. Both are in the log and can be undone.
- Removed: the Steward no longer tidies folders (the proposals to make folders and move files, and approving them, are gone). Folder sources stay, read only. Files already moved by a proposal stay where they are.
- Fixed: a digital employee set up by an agent or the `janus` command shows its agent and model in the app at once, without a restart.
- Fixed: the failure under the Steward's conversation says what failed and when ("Writing the brief failed (10:31): …") instead of a lingering, unexplained "last attempt failed".
- Fixed: the time the Steward is told now carries its UTC offset and zone name ("UTC+08:00 (Asia/Shanghai)") instead of "CST", which is both China's and the US Central's. The Steward keeps time by Settings › General › Time zone, following macOS when none is chosen.
- Upgrade note: data version 57 removes the folder proposals and their log rows; 58 lets a follow-up keep why the Steward closed it.

## 2026.12.05.5

- 修复：你在 Wiki 里自己写的内容，管家回答你时也不再改写、合并或撤回；页的条数上限只算管家写的，不会因为你写得多就挡住它。在应用里保存页面时，如果这期间 Obsidian 里改过，不会覆盖掉。
- 修复：凌晨巡检能把一页的条目连同出处移到另一页，自己建的页空了就并进别的页，不再新建页。撤销一次修改会把它改过的每一页都改回去；页删掉后，跟它有关的建议和跟进链接一起作废；拒绝过的建议不再提出来。
- 修复：整理从上一次成功整理接着看，按内容收进来的时间算，不再按文件上的日期：复制进来的旧文件也算新内容，文件夹超过大小上限时没看到的文件下次接着看。
- 修复：每日简报一次只写一份，写的时候再点「现在写」会提示正在写；某天写失败了只跳过当天剩下的时间。简报和整理不再重复添加同一条跟进或同一个建议。
- 修复：操作记录里只有真能撤销的才给「撤销」：页后来又改过、跟进已经派给团队、文件夹已经不在或换了位置、团队任务已经交付或结束时不再给。跟进派出去的任务停了或失败了，可以再派一次。
- 修复：派跟进、派草稿和「不派」同时发生时，不会一边作废一边又派出去。
- 修复：信息源暂停、主动判断关着或撤回同意期间来的通知只收下、不判断；同一条通知改了几次只算一件。夜间免打扰开始后不再判断，等了超过 3 天的会在汇总里写明数量，不再悄悄丢掉；「今天看了」的几个数字对得上。判断留下的记录 30 天后删除。
- 修复：团队设成「不管」后，它还没派的草稿作废，也不再给你发这个团队的消息。在微信里回答「#编号」时，要那条团队消息已经发到微信才算数。只回一个「好」时，只有草稿和你这句在同一边（Mac 或微信）、之后管家没再问过你问题，才算派出。清空对话后团队消息的编号接着往下排。
- 修复：Janus 停下时微信里还没回答的消息，重新启动后接着回答（你最近一条消息还在 24 小时内时）。微信连接暂停的那一小时里，简报和团队消息接着等，恢复后发出，不再记为失败。微信收消息的等待多留 5 秒，少了无谓的超时重连。

- Fixed: when answering you, the Steward no longer rewrites, merges or retracts what you wrote in the wiki yourself; the per-page item limit counts only its own items, so writing a lot never blocks it. Saving a page in the app no longer overwrites a change made meanwhile in Obsidian.
- Fixed: the nightly inspection can move items to another page with their sources and fold a page of its own into another once emptied, and it no longer makes new pages. Undoing a change puts back every page it touched; when a page is removed, the suggestions and follow-up links about it go too; a suggestion you turned down is not made again.
- Fixed: organizing picks up from the last organize that went well, by when things came in rather than the date on a file: an old file copied in counts as new, and files left over when a folder is past its size limit are read next time.
- Fixed: one daily brief is written at a time, and Write Now says so while one is being written; a day whose brief failed is skipped only for the rest of that day. Briefs and organizing no longer add the same follow-up or suggestion twice.
- Fixed: the log offers Undo only when it can be done: not once a page changed since, a follow-up went to a team, a folder is gone or moved, or the run delivered or ended. A follow-up whose run stopped or failed can be sent again.
- Fixed: sending a follow-up or a draft while declining it no longer does both.
- Fixed: notifications that came while a source was paused, proactive judging was off or consent was withdrawn are collected, not judged; a notification updated several times counts once. Nothing is judged once quiet hours begin; what waited more than three days is counted in the digest instead of dropped silently, and today's counts add up. What judging kept is removed after 30 days.
- Fixed: setting a team to Off declines its waiting drafts and stops its messages. Answering "#number" in WeChat counts only once that team message reached WeChat. A bare "OK" sends a draft only when it was on the same side (Mac or WeChat) and the Steward hasn't asked you anything since. After clearing the conversation, team message numbers carry on.
- Fixed: WeChat messages Janus had not answered when it stopped are answered after it starts again, while your latest message is within 24 hours. While the WeChat connection is paused for an hour, briefs and team messages wait and go once it is back instead of being marked failed. The WeChat long poll waits 5 seconds longer, avoiding needless timeouts.

## 2026.12.05.4

- 改名：个人助理改叫「管家」，英文界面叫 Steward。侧栏、设置、简报、微信里的说法都跟着换；给 Agent 用的配置命令从 `janus assistant` 换成 `janus steward`。
- 新功能：「另一个我」换成一个你能读、能改、能追溯的 Wiki。管家把对你、你的项目、常打交道的人和组织、关心的主题的了解写成一页页 Markdown，按种类放在「我」「人」「组织」「项目」「主题」「日记」几个文件夹里，每种页有固定的几节（比如人有「是谁」「和你的关系」「怎么打交道」「往来」）。每条带出处（摘录、信息源和日期，条目删了也还在）；页里用 `[[页名]]` 链到别的页，页底列出「提到这一页的」。
- 新功能：Wiki 在 Janus 数据目录的 `data/steward/wiki`，是一个 Git 仓库，也能当 Obsidian 的库直接改：在 Obsidian 里改过、停下 30 秒，Janus 就把它记成你的修改。每一页有历史，写着是你还是管家改的，最近一次能撤销。文件夹里还有 Janus 维护的目录 `index.md` 和整理记录 `log.md`。
- 新功能：你写的内容管家不会改。新信息和它冲突时，管家只提建议，写明理由，你采纳了才改。标成私有（`private: true`）的页，管家读不到也不会改，判断通知时也不带。
- 新功能：管家按你选的间隔整理新内容（15 分钟到 4 小时，默认 30 分钟，在 Wiki 上直接选），顺便写当天的日记，每日简报从日记里取；只出现过一次的人和事不建页，整理记录里写明为什么。每天凌晨 3 点它再把 Wiki 巡检一遍：合并说同一回事的页和条目、改掉过时的、补上漏写的链接，那时 Mac 在睡眠就醒来后补上。整理和巡检都能在 Wiki 上手动开始。
- 新功能：待办换成跟进。管家记下你答应别人的、别人在等你的、有截止时间的事，认得出是哪个团队的事时一并写上。点「派给…」先看 Janus 写好的目标，可以改，再派出：成为那个团队的一个任务，之后跟进上写着它做到哪了。
- 新功能：简报下面多三块：可以派出去的跟进、要你看一眼的建议、Wiki 这段时间的变化。
- 改进：上下文页按「信息源 → 操作记录 → Wiki」排，默认打开 Wiki。Wiki 的列表只写页名，「我」在最上面，其余按种类分组，带图标和页数，能折叠、能搜；管家改过、你还没看的页前面有个圆点。出处是编号的小标记。
- 改进：管家判断通知时会参考 Wiki 里「我」那一页和通知里提到的页，知道谁和什么对你要紧。
- 改进：信息源页只剩一栏：「在读」旁边就是「添加」和「现在看一遍」；不再逐件列出「它看到的」，系统通知的卡片上写今天看了几件、告诉你几件、没打扰几件。
- 改进：「清空对话…」挪到输入框下面，「发送」旁边。
- 修复：只有一张草稿时回复「不派」「好」，偶尔没有生效，草稿还在等。
- 升级说明：管家的数据跟着改名搬家，Janus 数据目录里的 `data/assistant` 换成 `data/steward`，日志换成 `logs/steward.log`；管家用的运行组件在下次唤醒时重新安装一次。原来「另一个我」里按主题记的条目不迁移，升级后删除；第一次整理时管家看最近 30 天的内容，重新写 Wiki。原来的待办原样变成跟进。整理间隔换成最接近的一档：5、10 分钟成为 15 分钟，8 小时和每天成为 4 小时。

- Renamed: the personal agent is now the Steward (「管家」 in Chinese), in the sidebar, Settings, briefs and WeChat; the command for agents is now `janus steward` instead of `janus assistant`.
- New: Another Me is now a wiki you can read, edit and trace. The Steward writes what it knows about you, your projects, the people and organizations you deal with and the topics you care about as Markdown pages, in folders by kind (Me, People, Organizations, Projects, Topics and Journal), each kind with a fixed set of sections (a person has Who, With you, Working with them and Timeline, for example). Every item says where it came from (a quote, the source and the date, kept even after the item is gone); a page links to another with `[[page name]]` and lists the pages that mention it at the bottom.
- New: the wiki lives in `data/steward/wiki` in Janus's data folder. It is a Git repository and can be opened as an Obsidian vault: edit a page in Obsidian, pause for 30 seconds, and Janus records it as your change. Every page has a history that says whether you or the Steward changed it, and the latest change can be undone. The folder also holds `index.md`, a table of contents Janus keeps, and `log.md`, the organize log.
- New: the Steward never rewrites what you wrote. When something new contradicts it, it suggests a change with its reason, and nothing changes until you accept. Pages you mark private (`private: true`) it never reads or changes, and never uses when judging notifications.
- New: the Steward organizes what came in at the interval you choose (15 minutes to 4 hours, 30 minutes by default, picked right on the wiki), writing the day's journal page as it goes, which the daily brief reads from; people and things that came up only once get no page, and the log says why. At 3 AM each night it also inspects the wiki: merging pages and items that say the same thing, fixing what went stale, adding missing links; if the Mac is asleep then, once it wakes. Both can be started by hand on the wiki.
- New: todos are now follow-ups. The Steward notes the promises you made, the people waiting on you and the deadlines, with the team each belongs to when it can tell. Click Send to… to read the goal Janus wrote, edit it if you like, and send it: it becomes a run of that team, and the follow-up then shows how it is going.
- New: under each brief, three blocks: follow-ups ready to send, suggestions for you to look at, and what changed in the wiki.
- Improved: the context page runs Sources → Log → Wiki, with the wiki open by default. The wiki list shows only page names, Me at the top and the rest grouped by kind with an icon and a count, collapsible and searchable; pages the Steward changed that you haven't opened yet have a dot. Sources are numbered marks.
- Improved: when judging notifications, the Steward reads your own wiki page and the pages a notification mentions, so it knows who and what matters to you.
- Improved: the Sources page is one column, with Add and Look Now beside Reading; the list of everything it saw is gone, and the notifications card says how many it looked at today, told you and let be.
- Improved: Clear Conversation… moved beside Send, under the message field.
- Fixed: replying "skip" or "OK" when only one draft was waiting sometimes did nothing and left the draft waiting.
- Upgrade note: the Steward's data moves with the name: `data/assistant` in Janus's data folder becomes `data/steward`, and the log is `logs/steward.log`; the component it runs on is installed again the next time it wakes. The topics kept in Another Me are not carried over and are removed on upgrade; the first time it organizes, the Steward looks back over the last 30 days and writes the wiki afresh. Todos become follow-ups as they are. The organizing interval takes the nearest choice left: 5 and 10 minutes become 15 minutes, 8 hours and daily become 4 hours.

## 2026.12.05.3

- 新功能：让你自己的 Agent 来配置 Janus。工作区页顶上的「开始使用 Janus」和「设置 › 数字员工」的 Agent 一节多了「让 Agent 来配置」：复制里面的一段话，发给你终端里的 Claude Code 或 Codex。它用 Janus 自带的 `janus` 命令先看本机和 Janus 的现状、给出方案，你确认后再接入 Agent（填凭据、通过检查）、给数字员工绑定 Agent、模型和权限、配个人助理的模型。凭据只经剪贴板或环境变量传给命令，不出现在命令行和输出里。工作区、助理的隐私同意和删除仍在应用里做。
- 安全：本机上的其他程序（包括 Janus 自己启动的 Agent）不能再冒充 Janus 应用读写设置、助理和本机环境。应用和 `janus` 命令每次请求都带上 Janus 数据目录里的一把本机令牌，没带的请求被拒绝。

- New: let your own agent set Janus up. Get Started with Janus at the top of a workspace's page and the Agent section of Settings › Employees now have Set Up with an Agent: copy the line in it and send it to Claude Code or Codex in your terminal. Using the `janus` command that comes with Janus, it looks at this Mac and at Janus, proposes a plan, and once you confirm it adds agents (credentials and the check), binds digital employees to an agent, model and permissions, and sets the personal agent's model. Credentials reach the command only through the clipboard or an environment variable, never in a command line or its output. Workspaces, the personal agent's privacy consent and deleting stay in the app.
- Security: other programs on this Mac, agents Janus starts included, can no longer pass for the Janus app to read or change the settings, the personal agent or the host environment. The app and the `janus` command send a local token kept in Janus's data folder with every request; requests without it are refused.

## 2026.12.05.2

- 新功能：新手引导。新装的 Janus 第一次打开时弹出几页引导：先讲 Janus 怎么干活（你提目标、负责人派活、你来验收），再一步步带你接入 Agent、配好数字员工、新建工作区，最后讲常用的几处（收件箱、对话、助理、手机访问）。每一步写着做没做完，点按钮直接去设置或新建工作区，做完关掉就回到引导的这一步。已经配好的 Janus 升级后不会弹出。
- 新功能：「设置 › 通用 › 新手引导」的「重新看一遍」和「帮助 › 新手引导」随时从头再看；工作区页顶上的「开始使用 Janus」也多了「看引导」。

- New: a guide for getting started. The first time a newly installed Janus opens, a few pages show how Janus works (you set a goal, the lead hands out the work, you accept it), then walk you through connecting an Agent, setting up digital employees and creating a workspace, and end with the places you'll use most (Inbox, Chats, Personal Agent, Phone Access). Each step says whether it's done, and its button takes you to Settings or a new workspace; close that and the guide is back on the same step. A Janus that is already set up doesn't show it after an update.
- New: Show Again under Settings › General › Guide, or Help › Guide, opens it from the start at any time; Get Started with Janus at the top of a workspace's page also has a Guide button.

## 2026.12.05

- 新功能：资源库的 GitHub 来源可以自动更新，默认打开。服务每 6 小时检查一次，来源有新提交就直接拉取，从它导入的 Skill 跟着换成新内容，不用再看到「有更新」后手动点更新。开关在「设置 › 资源库 › Skill」的「已添加」下面，关掉后和以前一样只提示有更新。自动更新失败时，这个来源仍显示有更新并写明原因，可以手动更新。

- New: GitHub sources in the library update on their own, on by default. Janus checks every 6 hours and pulls a source with new commits; the skills imported from it follow, so there is no more "update available" to act on by hand. The switch is under Added in Settings › Library › Skills; turned off, Janus only tells you there are updates, as before. When an automatic update fails, the source still shows the update, with the reason, and you can update it by hand.

## 2026.12.04.12

- 修复：有的 Mac（多见于较旧的 macOS）打开 Janus 一直停在「另一个 Janus 占着 … 但连不上」，重试也没用。原因是上次退出的 Janus 留下的进程号在重启后被别的程序用上了，应用误以为 Janus 还在运行。现在只有真的有 Janus 在用数据目录时才这样判断，其余情况直接启动。
- 改进：真的有另一个 Janus 在用数据目录却没有应答时，应用先等它 15 秒（它可能正在升级数据），还等不到就说明它可能卡住了，提供「再等等」和「停止它并重试」；卡住不退出的也能停掉，然后启动应用自己的服务。
- 改进：启动页的提示不再让你执行 just 命令或设置环境变量，只说界面上能做什么；缺少服务程序时提示重新下载安装。

- Fixed: on some Macs (mostly older macOS) Janus stayed on "Another Janus holds … but can't be reached" every time it opened, and Retry did not help. The process number a Janus left behind when it quit had gone to another program after a restart, and the app took it for a running Janus. Now only a Janus actually using the data folder counts; otherwise the app starts.
- Improved: when another Janus does use the data folder but doesn't answer, the app waits 15 seconds for it (it may be upgrading data), then says it may be stuck and offers Wait Longer and Stop It and Retry; one that is stuck and won't quit is stopped too, and the app starts its own service.
- Improved: the start pages no longer ask you to run just commands or set environment variables; they say what you can do in the app, and a missing service asks you to download and install again.

## 2026.12.04.11

- 新功能：一键反馈。侧栏底部「设置」左边的气泡按钮（或「帮助 › 反馈问题…」）打开反馈表单：写几句话，可以附上版本和系统信息，点「去 GitHub 提交」，浏览器打开 Janus 仓库的新建 issue 页，标题和正文都已填好，登录 GitHub 点提交就行。Janus 不保存 GitHub 账号，也不替你发出任何内容；内容太长放不进链接时，正文放进剪贴板。
- 改进：助理的「团队协作」页改名为「与团队协作」。
- 改进：英文界面里助理改叫 Personal Agent：侧栏、设置、页面文字，以及派给团队的英文目标。

- New: one-click feedback. The speech bubble left of Settings at the bottom of the sidebar (or Help › Send Feedback…) opens a feedback form: write a few lines, optionally attach the version and system info, and Submit on GitHub opens a new issue on Janus's repository in your browser with the title and text filled in; sign in to GitHub and submit. Janus keeps no GitHub account and sends nothing on your behalf; text too long for the link goes on your clipboard.
- Improved: in Chinese, the personal agent's 团队协作 page is now called 与团队协作.
- Improved: in English the assistant is now called Personal Agent: in the sidebar, in settings, on its pages and in the goals it passes to teams.

## 2026.12.04.10

- 改进：Pi 的「API Key」改为和 Codex 一样的「自定义 API」：选接口格式（OpenAI Chat Completions、Anthropic Messages、OpenAI Responses），填 Base URL 和 API Key，默认模型可以不填。Pi 启动时从这个地址拉取模型列表，对话和数字员工里直接选，网关和自建服务都能接。原来只填了 DeepSeek、Anthropic 或 OpenAI 一个 Key 的 Pi 自动换成对应的地址。
- 修复：添加 Agent 时，在 Claude Code 填的环境变量不再被带到 Pi。

- Improved: Pi's API Key sign-in is now a Custom API like Codex's: pick the API format (OpenAI Chat Completions, Anthropic Messages, OpenAI Responses), enter the Base URL and API key, and optionally a default model. Pi reads the model list from that address when it starts, so gateways and self-hosted services work and their models can be picked in chats and for digital employees. A Pi that had a single DeepSeek, Anthropic or OpenAI key moves to that provider's address on its own.
- Fixed: when adding an agent, environment variables typed for Claude Code no longer carry over to Pi.

## 2026.12.04.9

- 修复：和 Claude Code 开新对话时，输入框下的选项不再被拆成三行：附件、选项和发送始终在一行，模型名太长时末尾省略。
- 改进：新对话页标题下加了说明：和谁聊、开始前定好模型和权限、选了项目就在项目里工作（能看到也能改里面的文件），不选就在一个临时新建的文件夹里。

- Fixed: when starting a chat with Claude Code, the settings under the box no longer break onto three lines: the paperclip, the settings and Send stay on one line, and a long model name ends in "…".
- Improved: the New Chat page explains itself under the title: who to talk with, setting the model and permissions before you start, and that a chosen project is where the chat works (it sees and edits its files), while without one it works in a new temporary folder.

## 2026.12.04.8

- 改进：新对话页的大小重新调过：内容收窄，标题加大，输入框字更大、圆角更圆；名字后的箭头和文字对齐。
- 改进：输入框下的模型、推理强度、模式等控件改成名字灰、值白，太长的值中间省略；发送改成右下角的圆形箭头，有内容时变蓝。对话里的输入框也一样。

- Improved: the New Chat page is resized as one piece: a narrower column, a larger title, larger text in a rounder box, and the arrow after the name lines up with it.
- Improved: the model, reasoning effort, mode and other controls under a box show their name in grey and their value in white, with a long value shortened in the middle; Send is a round arrow at the bottom right, blue when there is something to send. Chats use the same.

## 2026.12.04.7

- 改进：新对话页按含义重新排了。标题是「和 某某 对话」，点名字换 Agent 或数字员工；输入框里一行是模型、推理强度、Fast mode、模式等，和对话里输入框下的一样，窗口窄时自动换行，「发送」不再被挤成一个灰块；输入框下只留「选项目」。

- Improved: the New Chat page is laid out by what each part is for. The title reads "Chat with …"; click the name to pick another Agent or digital employee. The row in the box holds the model, reasoning effort, Fast mode, mode and so on, as under a chat's box, and wraps when the window is narrow, so Send is no longer squeezed into a grey block. Under the box there is only Choose Project.

## 2026.12.04.6

- 改进：新对话页输入框下可以直接选模型、推理强度、Fast mode 和模式，和对话里输入框下的菜单一样。对话从第一条消息起就用选好的设置，不用开始后再换（中途换模型或推理强度会让缓存失效）；选的值只对这个对话有效，不改数字员工自己的设置。
- 改进：新对话页的标题和输入框放到页面中间偏上，不再挤在最上面。

- Improved: pick the model, reasoning effort, Fast mode and mode right under the box on the New Chat page, with the same menus as under a chat's box. The chat uses them from its first message, so there is no need to switch after it starts (switching the model or effort mid-chat spoils the cache); the picks apply to that chat only and leave the digital employee's own settings as they are.
- Improved: the New Chat page's title and box sit a little above the middle of the page instead of at the very top.

## 2026.12.04.5

- 新功能：对话可以直接和 Codex、Claude Code 或 Pi 本身聊，不用先建数字员工。它和数字员工一样带着资源库里的 MCP 和 Skill，也带着 Agent 设置里的自定义提示词。
- 新功能：对话可以在你自己的项目里做。新对话页输入框下点「选项目」，选最近的项目或任意文件夹，对话直接在里面改，不另建副本；选好后输入框下写明当前分支和几个文件没提交，同一个文件夹里还有对话或任务在干活时会提醒。删除这样的对话不影响项目文件夹。
- 改进：新对话页只剩一个输入框。下面一行是项目、和谁聊（Agent 或数字员工）和开始时的权限模式，默认沿用上次的选择；写下的话就是第一条消息，发送即开始。
- 新功能：工作区的「⋯」菜单和侧栏右键多了「在这里对话」；「设置 › 数字员工」每一行多了「试聊」，点了直接进入和它的对话。侧栏里在项目中的对话，行尾用灰字写项目名。

- New: chat with Codex, Claude Code or Pi itself, without making a digital employee first. It gets the library's MCP servers and Skills just as digital employees do, and the custom prompt from the Agent's settings.
- New: chats can work in your own project. Under the box on the New Chat page, Choose Project picks a recent project or any folder; the chat edits it directly, with no copy. Once picked, the line under the box shows the branch and how many files are not committed, and warns when another chat or run is at work in that folder. Deleting such a chat leaves the folder as it is.
- Improved: the New Chat page is just one box. The line under it holds the project, who to talk with (an Agent or a digital employee) and the permission mode it starts in, remembered from last time; what you write is the first message, and sending starts the chat.
- New: Chat Here in a workspace's ⋯ menu and its sidebar menu, and Try on each row of Settings › Digital Employees, which goes straight into a chat with it. Chats in a project show the project's name at the end of their sidebar row.

## 2026.12.04.4

- 改进：团队从助理设置挪到工具栏，单独成「团队协作」一页：先按四步讲清楚怎么协作，再选哪些团队可以协作，最下面列出最近 7 天助理派出的任务和它们现在的状态，点一行打开任务。
- 修复：助理派出的任务状态变了，助理页现在会跟着更新。

- Improved: the teams move out of the assistant's settings into their own Teams page on the toolbar: how it works in four steps, which teams it may work with, and the runs it passed on in the last 7 days with how each stands; click one to open it.
- Fixed: the assistant's page now follows the runs it passed on as their state changes.

## 2026.12.04.3

- 新功能：助理能把你的事交给团队。在助理设置新的「团队」页签里，给每个工作区选一档：不能派（默认）、先问我、直接派。你在 Mac 或微信里说一句话，助理按它对你的了解写好目标，交给合适的团队；目标里分开写着你的原话和它补充的背景，任务记录里这样的任务标着助理的名字。
- 新功能：团队的提问、等你批准或填写的事、交付、失败和停止，由 Janus 写成带编号的消息进助理的对话，点「打开任务」就能看；话是从微信说的，这些消息也发到微信。直接回复就能回答「提问 #N」，助理把你的原话转给负责人；也可以让它给负责人带话或停掉任务。批准、填写和验收仍然只在 Mac 或手机网页上做。
- 新功能：设成「先问我」的团队，或助理这次读过通知、文件夹里的内容时，它只起草，不派出。草稿列在对话上方，可以「派出」「改一下」或「不用了」；也可以直接回复「派1」「不派1」，只有一张时回「好」也行。确认由 Janus 直接处理，不经过模型。

- New: the assistant can pass your work on to a team. In the new Teams tab of its settings, give each workspace one of three choices: Off (the default), Ask me first, or Send directly. Say something on the Mac or in WeChat and the assistant writes the goal from what it knows about you and passes it to the right team; the goal keeps your own words apart from the background it adds, and such runs carry the assistant's name in the run list.
- New: a team's questions, what waits for your approval or input, deliveries, failures and stops come into the assistant's conversation as numbered messages, written by Janus, each with Open run; when you asked from WeChat they go to WeChat too. Reply to answer "Question #N" and the assistant passes your words to the lead; it can also pass on more words or stop the run. Approvals, forms and acceptance stay on the Mac or the phone's web page.
- New: for a team set to Ask me first, or when the assistant read notifications or folder contents this time, it only drafts. Drafts sit above the conversation with Send, Edit and Not now; or reply "派1" / "不派1" (or just "好" when there is one). Janus handles the reply itself, without the model.

## 2026.12.04.2

- 改进：助理的工具栏只留三页：对话、简报、上下文。「上下文」把信息源、它对你的记忆（「另一个我」）和操作记录放在一起，顶上三张卡片按「读什么 → 记住了什么 → 因此做了什么」排，各写一个数字，点哪张看哪一块。
- 改进：「整理新内容」挪到「另一个我」的最上面，不再排在信息源列表末尾、看起来像一个信息源。
- 改进：对话输入框下面不再放模型和简报的链接；「关于我」改名为「另一个我」，「记录」改名为「操作记录」。

- Improved: the assistant's toolbar keeps three pages: Chat, Briefs and Context. Context puts the sources, what it remembers about you (Another Me) and its activity together, with three cards on top in the order "what it reads → what it remembers → what it did", each with a number; click one to see that part.
- Improved: "Organize what came in" now heads Another Me instead of sitting at the end of the sources, where it looked like one more source.
- Improved: the model and brief links are gone from under the chat's field; "About me" is now "Another Me" and "Log" is now "Activity".

## 2026.12.04

- 改进：助理页的几页改在工具栏用分段控件切换：对话、简报、信息源、关于我、记录；右上角的齿轮打开助理设置（名字、模型与隐私、微信）。全局设置里不再有「助理」一类。
- 改进：助理的对话和「对话」页一样：你的话是右边的气泡，它的回答不加框；等你批准的方案和待办收在对话卡片顶上的一两行里，太多时在原地滚动，不挤掉输入框。输入框下面能直接点开模型和简报的设置。
- 改进：新的「信息源」页把信息源和它读到的事放在一起：左边是各个信息源（点开设置读什么、读多少）和整理间隔，右边是「它看到的」、今天的计数、主动提醒和安静时段。「它做过的事」改名为「记录」。

- Improved: the assistant's pages are switched from the toolbar: Chat, Briefs, Sources, About me and Log; the gear at the top right opens its settings (name, model and privacy, WeChat). Settings no longer has an Assistant category.
- Improved: the assistant's chat looks like other chats: your messages are bubbles on the right and its replies are not boxed; proposals waiting for you and the todos fold into a line or two at the top of the conversation, scrolling in place when long so the message field stays in view. The model and the brief can be opened from under the field.
- Improved: the new Sources page keeps the sources and what came in from them together: the sources (open one to choose what it reads and how much) and the organize interval on the left; what it saw, today's counts, proactive reminders and the quiet hours on the right. "What It Did" is now "Log".

## 2026.12.03.7

- 改进：助理主页和对话、团队页用同一种排版：内容在窗口中间一列，对话放在卡片里，输入框在卡片底部，右边是待办一栏，不再铺满整个窗口、用通栏的线隔开。待办的到期时间写在文字下面。

- Improved: the assistant's home is laid out like chats and team pages: a column in the middle of the window, the conversation in a card with the message field at its foot, and the todos beside it, instead of filling the window with lines across it. A todo's due time is shown under its text.

## 2026.12.03.6

- 修复：开着助理页时，「今天 HH:MM 看过一遍」和每个信息源「收集」的时刻会停在旧的时间：助理再看一遍、没收到新内容时没有告诉应用。现在显示的那一分钟变了，应用就会跟着更新。

- Fix: with the assistant's page open, "looked today at HH:MM" and each source's "collected" time could stay on an old time: when the assistant looked again and found nothing new, the app was not told. The app now follows as soon as the minute shown changes.

## 2026.12.03.5

- 修复：Agent 请你批准一个操作、却没有给「拒绝」选项时，你点「拒绝」实际回给它的是「允许一次」。现在这种情况回给它的是「已取消」，不会再把拒绝当成允许。
- 修复：个人助理的模型地址留空（用厂商默认的地址）时，主动判断通知的请求发不出去；平时的对话不受影响。现在判断和对话一样使用厂商的默认地址。
- 修复：你在卡片上回答协作者的提问时，选了选项又写了补充，负责人只看到选项、看不到补充。现在负责人在看板上也能看到你写的补充。
- 修复：删除任务或对话时，Pi 在 Janus 隔离目录里留下的会话记录没有一起删掉。现在和 Codex、Claude Code 的会话记录一样一起删除。
- 修复：服务重启后应用的事件流重新连上时，期间装好的运行组件新版本要等到下一次检查更新才在设置页显示。现在重新连上时会重读运行组件。
- 内部：`janus --help` 列出全部配置项；端到端测试从约 7.5 分钟缩短到约 1.5 分钟；发布时只有本机运行器离线才在 GitHub 的 Mac 上打包；工程文档按当前代码逐篇修正。

- Fix: when an agent asked you to approve something without offering a "Reject" option, clicking "Reject" actually sent it "Allow once". It now gets "Cancelled" instead, so a rejection is never taken as an approval.
- Fix: with the assistant's model address left empty (the provider's default), its requests to judge notifications had nowhere to go; conversations were not affected. Judging now uses the provider's default address, as conversations do.
- Fix: when you answered a collaborator's question on its card with an option and a note, the lead saw the option but not the note. The lead's board now shows your note too.
- Fix: deleting a task or chat left Pi's session records behind in Janus's isolated folder. They are now removed along with Codex's and Claude Code's.
- Fix: when the app's event stream reconnected after the service restarted, a runtime component version installed in between did not show in Settings until the next update check. The app now reads the runtime components again when it reconnects.
- Internal: `janus --help` lists every setting; the end-to-end tests go from about 7.5 minutes to about 1.5; releases package on GitHub's Mac only when the local runner is offline; the engineering docs were corrected against the current code.

## 2026.12.03.4

- 修复：负责人转给你的协作者提问，不选选项、只在下面的框里写字时，「提交回答」是灰的，点不了；协作者问的如果没有选项，这张卡片根本没法回答。现在和负责人请你拍板的卡片一样，不选选项时写下的就是回答，选了选项时写的是补充说明；输入框的提示也这样写。（#14）

- Fix: a collaborator's question the lead forwarded to you could not be sent with words alone: with no option picked, "Submit Answer" stayed off, and a question without options could not be answered at all. As with the lead's calls, what you write is now the answer when no option is picked, and a note when one is; the box's hint says so. (#14)

## 2026.12.03.3

- 个人助理能看图片：在助理的输入框里粘贴或拖入截图、照片（可以只发图片），在微信里发给它的图片也会下载下来给它看。图片只随你发的那一句交给模型，之后的对话里只写「[图片 N 张]」；图片存在本机，清空对话或删除助理的数据时一起删。
- 每日简报可以同时发到微信：在简报页的简报按钮面板里打开「简报同时发到 微信」（默认不发，连着微信时才能打开）。你最后一条微信消息还在 24 小时内时立即发；超过时先留着，你下次在微信里说话时先发它。简报页写着发到微信没有。
- 模型的接口类型写清楚是哪种格式：「OpenAI Chat Completions（/chat/completions）」「OpenAI Responses（/responses）」「Anthropic Messages（/messages）」，新增 OpenAI Responses。原来的「OpenAI 兼容」就是 Chat Completions，设置不用改。
- 通知的档位减到三档：不读、只收集、主动判断；原来设成「主动判断（安静时段也）」的应用改成「主动判断」，安静时段里来的事都先留着。
- 助理主页只留对话：每日简报的按钮只在简报页，今天的数字移到「它看到的事」页的开头；简报等页面左上角的返回改成更大的按钮。「设置 › 助理」去掉「它能做什么」那张表。

- The assistant sees pictures: paste or drop screenshots and photos into its box (pictures alone are fine), and pictures you send it in WeChat are fetched for it too. A picture goes to the model only with the message it came with; later turns just say "[N picture(s)]". Pictures stay on this Mac and are removed when the conversation is cleared or the assistant's data is removed.
- The daily brief can also go to WeChat: turn on "Also send the brief to WeChat" in the brief's panel on the briefs page (off by default, and only while WeChat is connected). It goes at once while your last WeChat message is within 24 hours; after that it waits and goes first when you next write in WeChat. The brief page says whether it went.
- The model's endpoint types say which format they are: "OpenAI Chat Completions (/chat/completions)", "OpenAI Responses (/responses)" and "Anthropic Messages (/messages)", with OpenAI Responses new. The former "OpenAI-compatible" is Chat Completions, so saved settings stay as they are.
- Notifications have three tiers: off, collect only, judge; apps set to "Judge, quiet hours too" are now "Judge", and everything in the quiet hours is held.
- The assistant's home is the conversation only: the daily brief's button is on the briefs page, and today's counts head the "What it saw" page; the way back from the briefs and other pages is a larger button. Settings › Assistant no longer has the "What it can do" table.

## 2026.12.03.2

- 个人助理会主动判断：在「设置 › 助理 › 信息源」的系统通知卡片上，把一个应用设成「主动判断」（或「主动判断（安静时段也）」），之后它的新通知会在你空闲时（3 分钟没和助理说话、输入框没有草稿）一批批交给模型判断，值得打断你的写进对话「主动告诉你」，标题和下一步是模型写的，原文由 Janus 从通知里取；其余的不打扰。档位下面写明会把哪些字段发给哪个地址和模型；打开之前收到的通知不会发出去。
- 主动提醒有总开关和安静时段（默认 22:00–08:00，按 Janus 的时区）。安静时段里来的事先留着，结束后 Janus 自己列一份「留下的事」，不经过模型；没等到你空闲过期的、判断没成的也列进去。
- 新的「它看到的事」页：最近 7 天每件事去了哪里（告诉了、没打扰、留下的、没处理成、作废），没打扰的折成一行；助理主页右栏有今天的数字。
- 你一开口它就停：正在判断时你在应用或微信里发消息，判断马上停下，先回答你。撤回同意、换模型或密钥、关掉主动提醒、调低档位，进行中的判断下一次请求就被拒，排着的事作废；一次判断最多发两次模型请求。
- 个人助理接入微信：在「设置 › 助理 › 微信」扫码连接后，可以在微信里和助理说话，回答发回微信；Mac 上的对话标出哪句来自微信、回答发回去没有。撤回同意或删除助理的全部数据时自动断开。
- 修复：保存助理设置时不会再把刚撤回的同意写回去；撤回同意后服务恰好重启，也不会恢复接收微信消息。
- 修复：停止任务时，如果任务恰好在同一刻自己失败或中断，不会再被记成已取消（测试构建里会触发状态转移断言）。
- 待处理卡片的回答方式由服务端给出（要发的内容、哪些必填），Mac 应用和 Web 版只填值，两边的规则不再各写一份。
- 内部：安静模式下端到端测试的浮层截图铺上窗口底色，不再几乎空白；端到端测试的开对话、等应用连上和收截图各只有一份实现。

- The assistant judges on its own: on the notifications card in Settings › Assistant › Sources, set an app to "Judge" (or "Judge, quiet hours too"), and its new notifications are handed to the model in batches while you are idle (3 minutes without talking to the assistant, no draft in its box); what is worth interrupting you for is told in the conversation, with a title and next step from the model and the words taken by Janus from the notification; the rest is let be. Under the tiers it says which fields go to which endpoint and model; notifications from before you turned it on are never sent.
- Proactive judging has a switch and quiet hours (22:00–08:00 by default, in Janus's time zone). What comes in the quiet hours is held, and Janus itself lists it afterwards in "Held for you", without the model; what expired waiting for you or could not be judged is listed too.
- A new "What it saw" page: where everything of the last 7 days went (told, let be, held, not handled, void), with what was let be folded into one line; the assistant's home shows today's counts.
- It stops when you speak: a message from the app or WeChat stops a judgment under way and is answered first. Withdrawing consent, changing the model or key, turning judging off or lowering a tier refuses a judgment's next request and voids what waits; one judgment sends at most two model requests.
- The assistant talks over WeChat: connect it by scanning in Settings › Assistant › WeChat, then talk to it in WeChat and get answers back there; the conversation on the Mac marks what came from WeChat and whether each answer went back. Withdrawing consent or removing all of the assistant's data disconnects it.
- Fix: saving the assistant's settings no longer writes back a consent withdrawn meanwhile; a restart right after withdrawing no longer resumes receiving WeChat messages.
- Fix: stopping a run at the moment it fails or is interrupted on its own no longer records it as cancelled (a test build tripped a status assertion).
- How a waiting card is answered (what to send, what must be filled) comes from the service; the Mac app and the web client only fill in values, and no longer each keep the rules.
- Internal: popover screenshots in quiet end-to-end runs are laid on the window background instead of coming out nearly blank; opening chats, waiting for the app and collecting screenshots each have one implementation in the end-to-end tests.

## 2026.12.03

- 个人助理的系统通知改为每分钟读一次（文件夹和会话仍是每 15 分钟），赶在 macOS 清掉之前读到；读到的每条通知按版本存下，应用原地改过的通知会再读到新的文字，读到一半停下的下次接着读、不会多出条目。
- 系统通知的卡片上，每个应用一档：勾上的只收集（进简报和你问它时的搜索），升级后原来勾上的都是只收集。没勾的应用连通知内容都不读；Janus 自己发的通知永远不读，以前收进来的也删掉。
- 通知的文字只留 30 天，到期每分钟清一次，信息源关着、撤回了同意也照样清；删除信息源时它的通知文字一起清掉。
- 整理新内容可以选多久一次：5 分钟到每天，默认每天，在「设置 › 助理 › 信息源」里改。简报和整理分开：简报找你要做的事和还没定的事，整理更新「关于我」、提文件夹的整理方案。
- 助理的 Agent 会话信息源也读你在 Janus 自己的对话和团队里说的话，排在最前面，可以去掉再加回。
- 应用的提示从窗口右上角出现，像系统通知一样，不再从底部弹上来；「现在看一遍」没有新内容时写「没有新内容」。助理页去掉「设置」按钮，设置统一在「设置 › 助理」。
- 修复：助理一次唤醒里查得多时，记下的记忆和待办可能没写进去；现在只限制查找的次数，记下的总能写进去。

- The assistant reads system notifications every minute (folders and sessions stay at every 15 minutes), so it gets them before macOS drops them; each notification is kept by version, a notification an app changed in place is read again with its new words, and a reading cut short goes on next time without doubles.
- On the notifications card each app has a tier: a ticked app is collected only (it goes into the brief and into searches when you ask), and the apps ticked before the update are collected only. The words of apps not ticked are not even read; Janus's own notifications are never read, and those collected before are removed.
- Notifications' words are kept for 30 days and cleared every minute after that, even with the source off or consent withdrawn; removing a source clears its notifications' words too.
- Choose how often new items are organized, from every 5 minutes to every day (by default every day), in Settings › Assistant › Sources. The brief and organizing are apart: the brief finds what you have to do and what is unsettled, organizing updates About me and proposes tidying folders.
- The Agent sessions source also reads what you said in Janus's own chats and teams, listed first; either can be left out and added back.
- The app's notices come in at the window's top right like the system's, not up from the bottom; a look that finds nothing says "Nothing new". The assistant's page drops its Settings button: its settings are in Settings › Assistant.
- Fix: when the assistant looked up a lot in one wake, what it meant to keep in memory and todos could be lost; only lookups are limited now, and keeping always works.

## 2026.12.02.10

- 打开会话后马上往上滑，停在滑到的位置，不再被拉回最底下。
- 任务列表上每个任务的待处理提示写作「N 件待处理」，工作区的待处理数和各处状态的颜色由服务端算好，Mac 应用和 Web 版说的一样。
- 个人助理的整理方案改在一张表单里回答：勾选要批准的改动，按「全部批准」（或「批准选中的 N 项」）、「不用了」或「取消」。
- 删除简报的确认按钮写作「删除」；从「关于我」删除助理记下的一条之前先确认。
- 卡片、弹出面板、标签、空状态、表单字段和提示条统一成一套外观：同样的圆角和细边线。
- 修复：会话还在启动时发给它的消息，可能比第一轮的提示先到；现在先发提示，这条消息并入第一轮。
- 修复：路径里的 `~` 按 Janus 认识的你的主目录展开（`JANUS_HOST_HOME`），不再按服务进程的 `$HOME`。
- 性能：用量账单只读会话的事件，一次读的数据从约 9.1 MB 降到约 0.7 MB；任务视图里的检查结果每条只写一次，一个真实任务的视图从约 263 KB 降到约 49 KB。
- 模型价格改用服务内置的 HTTPS 客户端下载（只走 HTTPS、TLS 1.2 以上、限时限大小），不再启动 `curl` 进程。
- 内部：Release 工作流在 Mac 上打完包、上传产物就结束，等 CI 和发布改在 GitHub 的 Linux 机器上做，不再占着本机运行器。
- 内部：所有 npm 安装经同一个函数，始终不运行安装脚本；Agent 连接存为类型化的结构；Token 用量参考值的文字由服务端写；`architecture.rs` 增加检查：只有 `adapters.rs` 运行 npm、只有 `config.rs` 读主目录。
- 内部：修好几处偶发失败的测试（编排器测试等 Agent 真正开工再取消或重启、用量账本按 CPU 时间判断线性、模拟 Agent 直接读标准输入）；端到端测试开始前删掉一天前留下的运行目录，复用的应用交给下一个场景前先复位。

- Swiping up right after opening a conversation stays where you swiped instead of being pulled back to the bottom.
- Each run in the run list reads "N pending" for what waits on you, and a workspace's pending count and the colours of statuses are worked out by the server, so the Mac app and the web version say the same.
- The assistant's proposal is answered in a sheet: tick the changes to approve and choose Approve All (or Approve N Selected), No Thanks or Cancel.
- Deleting a brief is confirmed with a Delete button; deleting a memory from About me now asks first.
- Cards, popovers, chips, empty states, form fields and banners share one look: the same corner radius and hairline.
- Fix: a message sent to a session while it was still starting could arrive before the first turn's prompt; the prompt now goes first and the message joins the first turn.
- Fix: `~` in a path is expanded against your home folder as Janus knows it (`JANUS_HOST_HOME`), not the service process's `$HOME`.
- Performance: the usage bill reads only the sessions' events, about 0.7 MB instead of about 9.1 MB; a run view writes each check result once, so a real run's view shrinks from about 263 KB to about 49 KB.
- Model prices are downloaded with the service's own HTTPS client (HTTPS only, TLS 1.2 or later, with a time and size limit) instead of a `curl` process.
- Internal: the Release workflow ends on the Mac once the package is built and uploaded; waiting for CI and publishing move to GitHub's Linux machine, so the local runner is no longer held.
- Internal: every npm install goes through one function that never runs install scripts; agent connections are kept as a typed struct; the token reference's wording is written by the server; `architecture.rs` now also checks that only `adapters.rs` runs npm and only `config.rs` reads the home folder.
- Internal: several flaky tests are fixed (the orchestrator tests cancel or restart an attempt only once its agent is at work, the usage ledger is checked as linear by CPU time, the scripted agent reads stdin straight from the descriptor); end-to-end runs remove run folders more than a day old before starting, and a pooled app is reset before the next scenario gets it.

## 2026.12.02.9

- 个人助理可以按固定间隔自己整理新收到的信息：「简报」页旁的「时间安排」面板里，除了每日简报的时间，还能选每 1、2、4、8 或 12 小时整理一次（默认只在写简报时整理）；没有新信息时不会唤醒它。
- 助理的设置（信息源、模型、名字等）移进全局的「设置」，单独一页「助理」；助理页本身只留功能和时间安排。
- 值班和每日简报的时间只按 Janus 的时区算：选的是 Janus 时区里的钟点，应用不再按这台 Mac 的时区换算，值班的下次开工、「接下来」的时刻都由服务端按 Janus 的时区写好。
- 导入 Agent 会话时选任意一个根目录即可（例如 `~/.claude`、`~/.codex`、`~/.pi`，或它们换了位置的 profile），Janus 自己认出是哪个 Agent 的、会话在哪一层；各处都列出 Codex、Claude Code 和 Pi 三个。
- 用量账单按 Janus 的时区从午夜到午夜分天：跨夏令时切换的那个月不再差一小时。
- 修复：Pi 的 Agent 没有挡住它自己的配置目录变量（`PI_CODING_AGENT_DIR`），Agent 的环境变量能把它指到别处；Pi 的私有环境变量为空时，升级后的数据检查不再报它不符合。
- 修复：保存凭据文件改为先写临时文件再改名，写到一半失败时旧凭据还在，已有文件的权限也收紧为只有你能读。
- 修复：Web 版提交操作时的错误跟随页面的语言（原来总是中文）；Mac 应用的任务列表也按应用的语言写。
- Agent 卡片的状态、检查结束时的提示，值班能否「现在开工」，工作区的分身上限和共享资料的字数上限，都改由服务端给出，Mac 应用和服务端不会再说得不一样。
- 内部：后端测试不再在系统临时目录里留下文件夹（原来每个测试每次运行都留一个）；`architecture.rs` 增加检查：事件类型只按 `EventKind` 匹配、只有一个 Node.js 最低版本（22.19）、测试的文件夹只经 `scratch::dir`、十六进制和随机数只在 `util.rs`、写给人看的数字只在 `text.rs`。
- 内部：数据版本 40 给助理的设置加上整理间隔（`organizeEvery`，已有的为 0：只在写简报时整理）。

- The assistant can tidy what came in on a schedule of its own: the Schedule panel beside Briefs now offers organizing every 1, 2, 4, 8 or 12 hours (by default it organizes only when writing the brief) besides the daily brief's time; it is not woken when nothing new came in.
- The assistant's settings (sources, model, name and so on) move into Settings as their own Assistant pane; the assistant's page keeps only its features and the schedule.
- Loops and the daily brief go by Janus's time zone alone: the time you pick is a time in Janus's zone, the app no longer converts it through this Mac's zone, and a Loop's next wake and its upcoming times are written by the server in Janus's zone.
- Importing agent sessions takes any root folder (`~/.claude`, `~/.codex`, `~/.pi`, or a profile moved elsewhere): Janus works out whose sessions it holds and where they are; Codex, Claude Code and Pi are listed everywhere.
- The usage bill splits days from midnight to midnight in Janus's time zone, so a month across a clock change is no longer an hour off.
- Fix: a Pi agent did not keep its own config-folder variable (`PI_CODING_AGENT_DIR`) out of the agent's environment, so it could be pointed elsewhere; an empty private variable of Pi no longer fails the data check after an upgrade.
- Fix: credentials files are written to a temporary file and renamed, so a failed write keeps the old credentials, and an existing file is tightened to be readable by you only.
- Fix: errors from actions in the web version follow the page's language (they were always Chinese); the Mac app's run list is worded in the app's language too.
- An agent card's status and the note when its check ends, whether a Loop can be woken now, and a workspace's limits on copies and on its shared material all come from the server, so the Mac app and the server cannot disagree.
- Internal: the backend tests no longer leave a folder in the system's temporary folder for every test and run; `architecture.rs` now also checks that event kinds are matched as `EventKind`, that one Node.js floor (22.19) is named, that tests take their folders from `scratch::dir`, that hex and randomness live in `util.rs` and that numbers for people are written in `text.rs`.
- Internal: data version 40 adds the organize interval to the assistant's settings (`organizeEvery`; existing settings get 0, organizing only with the brief).

## 2026.12.02.8

- 个人助理的对话可以一键清空：输入框旁的「清空对话」确认后删掉你说过的话和它的回答，之后再问它不会带上这些；它记下的「关于我」、待办、整理方案和简报都留着。它正在回答时不能清空，等回完再清。
- 简报可以删除：「简报」页每份简报有「删除」，列表里右键也有「删除这份简报…」。删掉的简报在「它做过的事」里写作「（已删除）」；今天的删了，今天也不会再写一份。
- 每日简报改成点按钮设置：「简报」页标题旁的按钮写着「每天 08:30」或「每日简报已关闭」，点开后在面板里打开或关掉「每天写一份」、选时间，按「保存」才生效，「取消」不改；面板里写明按 Janus 的时区。
- 「设置 › 通用 › 时区」可以打字找：点开后输入城市、地区或时差（如 `shanghai`、`new york`、`+08`），按回车选第一个匹配的。
- 内部：数据版本 39 给已有的简报在助理的日志里补上「写了简报」一行；新增 `DELETE /api/assistant/messages` 和 `DELETE /api/assistant/briefs/{id}`。
- 内部：macOS 的 CI 和 Release 打包先在维护者的本机运行器上跑，它离线时才由 GitHub 的 Mac 接手，不再先等托管机器 5 分钟；一次 CI 从约 7 分钟降到约 2.5 分钟。读 GitHub API 失败时重试。
- 内部：Release 改为在 CI 工作流最新的运行里找这个提交的 CI，不用 GitHub 按提交过滤的列表（它的索引会比新的运行落后十几分钟）；2026.12.02.7 因此没有发出去，它的改动随这一版发布。

- The assistant's conversation can be cleared in one go: Clear Conversation beside the input deletes what you said and its replies, once you confirm, and later questions no longer carry them; what it kept (About Me, todos, tidy-up plans) and the briefs stay. It cannot be cleared while a reply is being written.
- Briefs can be deleted: each brief on the Briefs page has Delete, and Delete This Brief… is in the list's context menu. A deleted brief shows as "(deleted)" in What It Did; deleting today's brief does not make it write another one today.
- The daily brief is set from a button: beside the Briefs title it reads "Daily at 08:30" or "Daily brief off", and opens a panel to switch "Write one every day" on or off and pick the time, applied only by Save (Cancel changes nothing); the panel says it follows Janus's time zone.
- Settings › General › Time Zone can be searched by typing a city, region or offset (`shanghai`, `new york`, `+08`); Return picks the first match.
- Internal: data version 39 gives existing briefs their "wrote the brief" row in the assistant's log; new `DELETE /api/assistant/messages` and `DELETE /api/assistant/briefs/{id}`.
- Internal: the macOS jobs of CI and of the Release packaging run on the maintainer's local runner first and fall back to GitHub's Mac only when it is offline, instead of waiting five minutes for a hosted machine; a CI run goes from about 7 minutes to about 2.5. Reading the GitHub API is retried when it fails.
- Internal: the Release finds its commit's CI run in the CI workflow's newest runs instead of GitHub's filtered run list, whose index can lag a new run by more than ten minutes; 2026.12.02.7 was not published because of it, and its changes ship in this version.

## 2026.12.02.6

- 个人助理的「Agent 会话」也读 Pi 的会话了：新建时 `~/.pi/agent/sessions` 存在就默认读它，会话卡片的「添加目录」可以加 Pi 别的 profile 的目录（`PI_CODING_AGENT_DIR` 指向的）。和 Claude Code、Codex 一样只收你说的话和项目路径，不收 Pi 的回复、工具输出和系统提示。
- 内部：会话目录是谁的直接用 Agent 的 `Runtime`（`claude`、`codex`、`pi`，存的取值不变，不需要数据迁移）；助理视图的会话目录多 `agent`（Agent 的名字），另有 `sessionAgents`（能加目录的 Agent），应用按它们显示。

- The assistant's Agent Sessions source reads Pi's sessions too: a new one reads `~/.pi/agent/sessions` when it is there, and Add Folder on the sessions card can add another Pi profile's folder (where `PI_CODING_AGENT_DIR` points). As with Claude Code and Codex, only what you said and the project's path are kept, not Pi's replies, tool output or system prompt.
- Internal: whose records a session folder holds is the agent's `Runtime` (`claude`, `codex`, `pi`; the stored values are unchanged, so there is no migration); the assistant view's session folders gain `agent` (the agent's name), and `sessionAgents` lists the agents a folder can be added for, which the app shows.

## 2026.12.02.5

- 新增个人助理（预览）：侧栏单独一组「助理」，在团队和对话上面，这一行写助理的名字（在助理的设置里起，不起就叫 Janus）。它用你自己配置的模型接口（OpenAI 兼容或 Anthropic，填地址、模型和密钥）读你指定的本机信息：文件夹（文件名和文本文件的开头）、你在 Claude Code 和 Codex 会话里说的话（不取 Agent 的回复，可以加多个账号或 profile 的目录）、你勾选的应用的系统通知（要完整磁盘访问，应用直接在卡片里勾）。每 15 分钟收一次新内容，写简报前和点「现在看一遍」时也收。
- 先同意再用：设置的第二步说明信息源里有大量隐私、会发给你配置的模型接口、存在本机不加密，同意之后才收集和干活；随时可以撤回，或在设置里删除助理的全部数据。
- 助理的主页左边是和它的对话：补充信息、让它整理、或者问它。每次回复下面列出这次记下的东西（关于我、待办、整理方案），能撤销的当场撤销；整理类的回答末尾写一行「依据：」。右边是等你处理的整理方案和待办（可以勾掉、撤回），它会把你答应别人的事记成待办。
- 它每天写一份简报，默认 08:30：「简报」页标题旁是「每日简报」开关，打开时旁边直接选时间，关掉就不写。每份简报都留着，按日期翻看：读了哪些信息源的多少条、记了什么，以及「那天之后」待办完成了几条、按批准整理过几次文件夹、你补充了什么；「就这份问它…」回到对话接着聊。
- 「关于我」和「它做过的事」各一页，入口在页头。关于我按主题分组，写明每条来自哪里、今天新记或改过的、改之前是什么，你可以改、删、还原，也可以自己写一条；它做过的事按天列出，能撤销的可以撤销。设置只放你自己定的：名字、信息源、模型与隐私；「试连」在按钮旁计时，结束后写模型回了什么、用了几秒。
- 改文件夹只能提方案：审批逐项列出会新建什么、移动什么，以及不会删除、覆盖、改内容；你可以只批准其中几项，批准时按文件夹当时的样子再查一遍，做完的在「它做过的事」里能撤销。它没有发消息、删除、付款的能力。
- 助理的 Agent 是 pi SDK（`@earendil-works/pi-ai`、`pi-agent-core` 1.7.0），第一次用时用 Janus 自带的 Node.js 按锁定的版本和哈希安装（约 100 MB），不执行安装脚本、不自动升级。助理的接口只回答这台 Mac 上的应用，配对的手机和浏览器读不到。
- 新增 Agent 类型 Pi：在「设置 › 数字员工 › 添加 Agent」选 Pi，可以复制本机 `~/.pi/agent` 的登录凭据、自定义模型和默认模型（不带扩展和 Skill），也可以把模型厂商的 API Key 写成环境变量。Pi 的数字员工做协作者、做对话，和 Codex、Claude Code 一样拿到看板、资源库的 Skill 和 MCP，以及数字员工的指令。（#13）
- Pi 没有 `/goal`，不能担任负责人：数字员工编辑器里「可以担任负责人」关着并写明原因，已经开着的仍可以关掉；保存数字员工、工作区和创建任务时都会检查。以后只有提供 `/goal` 的 Agent 能带队。
- Pi 没有权限模式，命令和改文件都不经确认；仓库里 `.pi` 的扩展、设置、MCP 和 Skill 不加载（`--no-approve`）。
- Pi 的运行组件（`pi-acp` 0.0.35 和 Pi 1.7.0）由 Janus 锁定版本，第一次检查时从 npm 安装，不自动升级、不能切换，随 Janus 升级。
- 新增「设置 › 通用 › 时区」：默认跟随系统，也可以选任意一个时区。值班按时间表开工、助理写每日简报，以及界面上的时间（任务页、助理、团队记忆的日期、用量账单按天的分界）都按这个时区；换时区后，每个值班的下次开工跟着重排。值班不再各自记时区，已有值班改按这个时区。
- 内部：数据版本 36 新增六张 `assistant_*` 表和 `configs` 的 `assistant`、`assistant_source`，数据版本 37 给助理的设置加上名字（`name`），数据版本 38 去掉值班时间表各自的时区（`tz`）；新增 `GET/PUT /api/time-zone` 和全局事件流的 `timeZone` 通知；新增 `/api/assistant` 下的接口和全局事件流的 `assistant` 通知。会话开场（看板、Skill、系统层）在启动 Pi 时经 Janus 自己的启动器和扩展交给它，不写配置文件；丢掉 `pi-acp` 的启动横幅；和某个选项取值相同的会话模式不再重复显示为权限；`GET /api/adapters` 多 `fixed`。

- New personal assistant (preview): a section of its own in the sidebar, 助理, above the teams and chats; its row shows the assistant's name (set in its settings, or Janus). With a model endpoint you configure (OpenAI-compatible or Anthropic: URL, model and key) it reads what you point it at on your Mac: folders (file names and the start of text files), what you said in Claude Code and Codex sessions (not the agents' replies; folders of more accounts or profiles can be added), and the system notifications of apps you tick on the card (needs Full Disk Access). It collects new items every 15 minutes, and before a brief or when you click Look Now.
- Consent first: the second setup step says the sources hold a lot that is private, that it goes to the model endpoint you configured, and that it is kept unencrypted on this Mac. Nothing is collected or sent before you agree; you can withdraw at any time, or delete all of the assistant's data in its settings.
- The assistant's home has the conversation on the left: add things, ask it to sort things out, or ask questions. Under each reply it lists what it kept this time (About Me, todos, proposals), to undo right there; an answer that sorts things out ends with a "Based on:" line. On the right are the proposals waiting for you and the todos (tick them off or take them back); promises you made to others become todos.
- It writes a brief every day, at 08:30 by default: beside the briefs page's title, the Daily Brief switch turns it off, and while it is on a time picker beside it sets when. Every brief is kept, by date: how much it took in from which sources, what it noted, and After It: todos done since, folder changes you approved, what you added. Ask About This… goes back to the conversation with it.
- About Me and What It Did have a page each, opened from the page's head. About Me groups entries by topic and says where each came from, which are new or changed today and what they were before; you can edit, delete or restore them, or write one yourself. What It Did lists its actions by day, with undo where it can. Settings keep only what you set: the name, sources, model and privacy; Try counts the time beside the button, then shows what the model answered and how long it took.
- It can only propose changes to a folder: the approval lists each folder it would create and each move, and that nothing is deleted, overwritten or edited. Approve some of them or all; they are checked again against the folder as it is, and what was done can be undone from What It Did. It cannot send, delete or pay.
- The assistant's agent is the pi SDK (`@earendil-works/pi-ai`, `pi-agent-core` 1.7.0), installed on first use with Janus's own Node.js at locked versions and hashes (about 100 MB), with no install scripts and no automatic updates. Its API answers only the app on this Mac; paired phones and browsers can't read it.
- New agent kind Pi: in Settings › Digital Employees › Add Agent pick Pi, then copy your local `~/.pi/agent` logins, custom models and default model (without extensions or skills), or set a model provider's API key as an environment variable. Pi employees collaborate and chat, with the board, the library's skills and MCP servers, and their instructions, like Codex and Claude Code. (#13)
- Pi has no `/goal`, so it can't lead: the employee editor keeps Can Be Lead off and says why (one already on can still be turned off), and saving an employee or a workspace and starting a run check it. From now on only agents with `/goal` can lead.
- Pi has no permission modes: it runs commands and changes files without asking. A repository's `.pi` extensions, settings, MCP servers and skills are not loaded (`--no-approve`).
- Pi's runtime (`pi-acp` 0.0.35 and Pi 1.7.0) is fixed by Janus: installed from npm on the first check, never updated or switched by itself, and moved forward with Janus releases.
- New Settings › General › Time Zone: it follows the system by default, and any zone can be picked. Loops wake on their schedules, the assistant writes its daily brief, and times are shown (run pages, the assistant, team memory dates, the usage bill's days) in this zone; changing it reschedules every Loop's next wake. Loops no longer keep a zone of their own: existing ones now follow this one.
- Internal: data version 36 adds six `assistant_*` tables and the `assistant` and `assistant_source` configs, and data version 37 adds a name (`name`) to the assistant's settings, and data version 38 drops each Loop schedule's own zone (`tz`); `GET/PUT /api/time-zone` and a `timeZone` notice on the global stream are new; the `/api/assistant` routes and an `assistant` notice on the global stream are new. A session's opening (board, skills, system layer) reaches Pi when it starts, through Janus's own launcher and extension, with no config file written; `pi-acp`'s startup banner is dropped; session modes that repeat a config option's values are no longer shown again as permissions; `GET /api/adapters` gains `fixed`.

## 2026.12.02.3

- 对话的控件不再时有时无：在侧栏点开一个对话，它的会话关着时就自动重新打开，不用先发消息；输入框下的模型、推理强度、Fast mode、模式一直显示，会话还在打开时按上次的值变灰显示，打开后就能切换。
- 对话不再闲置 10 分钟就关掉。改为同时最多开着 8 个对话（`JANUS_MAX_OPEN_CHATS` 或 `config.toml` 的 `max_open_chats` 可调），再打开一个时关掉最久没用过的那个；正在处理、或有审批和提问等你的对话不关。被关掉的对话再点开就重新打开。
- 侧栏的对话行尾去掉了表示「会话开着」的绿点，只在有事等你处理时显示数量。
- 内部：新增 Run 操作 `open`（只对对话有效）；会话视图多一个 `controlsState`（`ready`、`opening`、`hidden`）；`session.parked` 的 `data.reason` 多一种 `chats`。

- A chat's controls no longer come and go: opening a chat in the sidebar opens its session again when it was closed, without sending anything first. Model, effort, Fast mode and mode always show under the composer, greyed with their last values while the session opens, and switchable once it is open.
- Chats no longer close after ten idle minutes. Instead, at most eight chats stay open at once (`JANUS_MAX_OPEN_CHATS` or `max_open_chats` in `config.toml`), and opening one more closes the one used longest ago; a chat at work or waiting on your approval or answer is never closed. A closed chat opens again when you open it.
- The sidebar no longer marks chats whose session is open with a green dot; a chat's row shows only a count when something waits on you.
- Internal: a new run action `open` (chats only); the session view gains `controlsState` (`ready`, `opening`, `hidden`); `session.parked` gains the reason `chats`.

## 2026.12.02.2

- 会话输入框下的上下文用量写出具体数字：以前只有一个比例（例如「4%」），现在是「4% · 8K / 200K」，即已用多少、上下文窗口多大；悬停提示和读屏标签写同样的数字。Agent 不报窗口大小时仍显示 token 数。

- The context meter under a session's composer now gives the numbers: it used to show only a share (such as "4%"), and now reads "4% · 8K / 200K", what is used of how big the context window is; its help and VoiceOver label say the same. When the agent doesn't report the window's size it still shows tokens.

## 2026.12.02

- 招聘顾问提议的数字员工现在是对话里的一张卡片，就在它提出的那一轮，不再是会话上方的横幅。卡片列出每一位的名字、职责和负责人标记，下面是「不用了」和「查看并创建…」；这一轮收起时卡片仍然留着。
- 创建前可以改：点卡片上的某一位，确认表单直接停在这一位，可以改名字、职责、分组、能否担任负责人和指令，改过的标「已修改」，「还原」撤回。关掉表单再打开同一批，改动和勾选都还在。服务端按提议时的同一套规则核对改动，有一位不合格就一个也不创建，并说明是第几位。
- 处理过的卡片留在对话里，写明「已创建 2 位：……」（点名字去设置里打开）、「没有创建这一批」或「已被新的一批替换」。
- 修复：点旧卡片可能打开新的一批；两台设备同时「创建」和「不用了」、两批同时建同名的人时可能都算数；一位都不勾也能「创建」并把这一批用掉；「已有同名」的提示不跟着改名；在别的设备上创建后，这台 Mac 上的设置链接点不动。
- 内部：`POST /api/runs/{id}/proposal` 可以带 `edits`，`roles.created` 记下 `data.edited`；视图的 `lines` 多一种 `proposal`，删除 `proposalSeq`。

- The employees the recruiter proposes are now a card in the conversation, in the turn where it proposed them, instead of a banner above the conversation. The card lists each one's name, duty and lead mark, with No Thanks and Review and Create… below; it stays when the turn is folded.
- Edit before creating: click someone on the card and the confirmation sheet opens on them, to change their name, duty, group, whether they can lead, and instructions. Changed ones are marked Changed, and Undo Changes puts them back. Closing the sheet and opening the same batch again keeps your changes and picks. The server checks the changes by the same rules as the proposal and creates nobody if one fails, naming which one.
- A settled card stays in the conversation and says who was created (click a name to open them in Settings), that nobody was, or that a newer batch replaced it.
- Fixed: clicking an old card could open the newer batch; Create and No Thanks from two devices at once, or two batches creating the same name at once, could both go through; Create with nobody picked used up the batch; the Name Taken note didn't follow a rename; the Settings link stayed disabled on this Mac after another device created the employees.
- Internal: `POST /api/runs/{id}/proposal` takes `edits`, `roles.created` records `data.edited`; the view's `lines` gain a `proposal` kind and `proposalSeq` is gone.

## 2026.12.01.3

- 进任务马上就能往上翻：以前在「详细」档打开一个大任务，要先等一两秒才翻得上去，因为应用还在往会话上面分步补行，补一步就把视图拉回底部。现在补到够两屏高就停，你一往上翻也立刻停下，已经建出的行不再变，更早的内容从顶部「显示更早的」加载；跟随新内容时只滚到底，不会把你翻开的那段换掉。
- 展开的一组工具调用先只画最新的 6 个，上面是「显示更早的 N 次调用」，只多一两个时直接全部显示；打开任务和切换会话标签时卡得更少。
- 点开收起的一轮或一组调用时只取它新带来的内容（几 KB），不再重读整份视图和用量（约 0.5 MB）。
- 输入框里 `@` 找文件更快：工作区的文件清单留 3 秒，边打字边找时不再每次列一遍整个仓库（5 万个文件：首次约 39 毫秒，之后约 1 毫秒），列文件时也不再挡住这个任务页的刷新。
- 跑测试不再每次弹出「是否允许 janus-server 接受传入的网络连接」：测试里的服务只在本机回环地址上开手机访问（新的测试用配置 `JANUS_LAN_HOST`，填的不是 IP 地址时服务不启动）。正式使用时手机访问照旧在所有网络接口上监听。
- 内部：实时用量账本需要重建时重建一次就留下，之后直接用（约 7.8 毫秒到 0.34 毫秒）；新增 `GET /api/runs/{id}/drawn`；测试驱动可以在会话上滑动和转滚轮，`long-chats` 场景核对打开后马上往上滑会停在滑到的位置。

- Scroll up as soon as a run opens: opening a big run at the Detail level used to take a second or two before you could scroll up, because the app was still adding rows above the conversation in steps and took the view back to the bottom at each one. It now stops once the rows fill two screens, or as soon as you scroll; the rows built stay as they are, and earlier ones come from Show Earlier at the top. Following new output only scrolls to the bottom and keeps the stretch you opened.
- An opened group of tool calls draws its newest six first, under "Show N earlier calls", or all of them when only one or two more; opening a run and switching session tabs stall less.
- Opening a folded turn or group of calls reads only what it adds (a few KB) instead of the whole view and usage again (about 0.5 MB).
- Faster `@` file search in the composer: a workspace's file list is kept for three seconds instead of listing the whole repository on every keystroke (50,000 files: about 39 ms the first time, then about 1 ms), and listing it no longer holds up the run page.
- Running the tests no longer asks each time whether janus-server may accept incoming connections: the test server opens phone access on loopback only (the new test setting `JANUS_LAN_HOST`; a value that is not an IP address stops the server). In normal use phone access still listens on every network interface.
- Internal: a live usage ledger that has to be rebuilt is rebuilt once and kept (about 7.8 ms to 0.34 ms); new `GET /api/runs/{id}/drawn`; the test driver can swipe and turn the wheel on a conversation, and the `long-chats` scenario checks that scrolling up right after opening stays where it went.

## 2026.12.01.2

- 打开大任务快得多：打开任务页不再先下载整份事件记录，会话只带一开始看得见的内容，点开收起的一轮或一组调用时再补上（补上之前写「正在读取…」），整份记录只在「审计与回放」用到时才读。一个约 1.5 万条事件的任务，打开时要传的数据从约 9 MB 降到 0.85 MB，会话出现从 2.3 秒到 0.6 秒，界面最长一次卡住从 1.7 秒到 0.3 秒，内存从 525 MB 到 200 MB。
- 「摘要」档更清爽：更早几轮里负责人的长回复只显示开头一段，团队交的结果先收起逐条验证和交接，点「显示全文」展开、「收起」收回；最新一条回复、等你处理的内容和没通过的验证照常完整显示。
- 任务执行中更省电：会话里「正在工作」那道扫光交给系统动画，不再每秒把整个窗口重画 20 次，任务进行时应用的 CPU 占用约减半，没有新进展时从约 19% 降到 3%。
- 打开任务页时先画最底下看得见的几行，其余分步补上；长回复里的文字在鼠标第一次移上去时才变成可选中（排版快约三倍），表格的列宽和行高只量一次；目标截图的缩略图在后台解码。
- 内部：实时用量直接用随事件更新的账本，不再每次从头重算；收件箱刷新时保留最近查看的任务的计算结果；任务列表和排队名次加了索引（数据升级到第 35 版，2000 个排队任务时一页列表从约 0.6 秒到 10 毫秒以内），列表每行只带显示需要的团队信息；交付时新文件的改动不再每个文件起一个 git 进程（500 个新文件从 3 秒到 20 毫秒，输出和 git 逐字节一致）；同一处改动只做一次对比；回放和角色统计只读需要的事件，读事件时不再占着数据库。新增后端和应用测试，端到端场景核对摘要档的简要版、打开任务不读整份记录和点开时补齐调用。

- Big runs open much faster: a run page no longer downloads the whole event log first. The conversation comes with what is in view at first, and a folded turn or group of calls brings its content when you open it (showing "Reading…" meanwhile); the whole log is read only for Audit and Replay. For a run of about 15,000 events, opening it now transfers 0.85 MB instead of about 9 MB, shows the conversation in 0.6 s instead of 2.3 s, its longest freeze is 0.3 s instead of 1.7 s, and it takes 200 MB of memory instead of 525 MB.
- A cleaner Summary level: the lead's long replies in earlier turns show their first paragraph, and the team's results fold their checks and handoffs; Show all opens one and Collapse folds it again. The newest reply, what waits on you and failed verifications always show in full.
- Less CPU while a run works: the "working" shimmer is drawn by the system's animation instead of redrawing the whole window 20 times a second, roughly halving the app's CPU while a run works and taking an idle run page from about 19% to 3%.
- A run page draws the rows you see at the bottom first and adds the rest in steps; text in long replies becomes selectable the first time the pointer reaches it (laying out about three times faster); a table measures its columns and rows once; a goal's screenshot thumbnail is decoded in the background.
- Internal: live usage reads the ledger kept up to date with the events instead of recounting the whole log; reading the inbox keeps the work done for runs you looked at recently; the run list and queue positions are indexed (data version 35; a page of the list with 2000 queued runs went from about 0.6 s to under 10 ms), and listed runs carry only the team details a list shows; a delivery's new files no longer start one git process each (500 new files: 3 s to 20 ms, byte for byte what git prints); each change is compared once; replays and role stats read only the events they need, and reading events no longer holds the database. New backend and app tests; end-to-end scenarios check the Summary level's brief replies and results, that opening a run reads no whole log, and that opening a folded group brings its calls.

## 2026.12.01

- 撤回最近一条消息再改（issue #9）：输入框为空时按 Esc，撤回你在这个会话里最近发的一条消息，正文和图片回到输入框，改好再发。和数字员工的对话、任务里负责人和协作者的会话、值班的会话都能用；有可以撤回的消息时，占位文字后面会提示「Esc 撤回上一条」。
- 消息还没送到时直接拿掉，Agent 永远收不到；Agent 已经读到、正在处理时先停下这一轮（任务里的会话和「打断并接管」一样转为人工接管），你改好再发时，它先读到「我撤回了上一条消息……以下面这条为准」，会话里显示的仍是你写的原话。撤回的消息标着「已撤回」，不算交付审阅里这一轮的要求，也不进看板的决定记录；只能撤回最近一条，斜杠命令不能撤回。撤回对话的第一条消息时，对话标题清空，下一条消息成为新标题。
- 内部：新事件 `message.retracted`，`user.message` 新增 `data.replaces`，新操作 `retract`，会话视图新增 `retract`；视图和操作用同一条规则判断能撤回哪一条；会话已关掉时只写记录、不重新打开；服务重启后撤回的消息不会恢复为留言，新会话带上的最近对话也不含它。新增 6 个后端流程测试和产品端到端场景 `retract`；应用的测试驱动可以按 Esc。

- Take back your last message and edit it (issue #9): with the composer empty, Esc takes back the newest message you sent in that conversation, and its words and images come back into the composer to edit and send again. It works in chats with a digital employee, in a run's lead and collaborator sessions, and in Loops; when there is a message to take back, the placeholder ends with "Esc to take back your last message".
- A message that has not reached the agent is simply removed and never arrives. One the agent already read stops the turn working on it (a run's session is taken over, as with Interrupt and Take Over), and when you send the corrected one the agent first reads that you took the last one back and to go by this one; the conversation shows only what you wrote. A message taken back is marked Taken back, and no longer counts as a request in the delivery review or a decision on the board. Only the newest message can be taken back, and not a slash command. Taking back a chat's first message clears its title, and the next message names it.
- Internal: new event `message.retracted`, `data.replaces` on `user.message`, the `retract` action and `retract` in each session of the run view; the view and the action share one rule for which message can be taken back; a conversation whose session is closed only records it, without reopening; a message taken back is not restored as a note after a restart and is left out of the history a new session gets. Six new backend flow tests and the `retract` product scenario; the app's test driver can press Esc.
