# 更新记录 / Changelog

Janus 的版本按日期命名，新版本写在最上面，每节列出这一版的变化：用户能看到的变化，以及缺陷修复、性能优化和稳定性改进（包括内部的），先中文后英文。发布前先在 `CHANGELOG.md` 写下这一版的 change log：`Release` 工作流把对应小节作为 GitHub Release 的说明，找不到「`## <版本>`」这一节时发布失败。测试版（RC）也写一节，标题是它的版本号（`## 2026.11.27-rc.1`）；这些改动随稳定版发布时，把对应的 RC 小节合并进稳定版那一节。格式和发布步骤见 [CI 与发布](docs/operations/20261101-ci_release.md#release)。

Janus versions are named by date, newest first. Each section lists the changes of that version: what people can see, and bug fixes, performance and stability improvements (internal ones included), in Chinese and then in English. Write the section for a version in `CHANGELOG.md` before releasing it: the `Release` workflow uses that section as the GitHub Release notes and fails when there is no `## <version>` section. A release candidate (RC) gets a section too, titled with its version (`## 2026.11.27-rc.1`); when its changes ship in a stable version, merge those RC sections into the stable one. See [CI and releases](docs/operations/20261101-ci_release.md#release) for the format and the release steps.

## 2026.12.07-rc.6

- 改进（测试版）：Agent 会话卡片上的「Janus 对话」「Janus 团队」标着「Janus 数据库」，和下面的目录区分开，并写明读的是什么：你在对话里发的消息，团队的目标和你之后发的消息。

- Improved (RC): Janus chats and Janus teams on the Agent sessions card are marked Janus database, apart from the folders below, and say what is read: what you sent in chats, and team goals with what you sent after.

## 2026.12.07-rc.5

- 改进（测试版）：管家的「上下文 › 信息源」按「这台 Mac」「Apple 应用」「账号」「服务」四组排，「添加」菜单用同样的分组。每组标题旁写多久看一遍、要什么权限，替掉原来顶上那一大段说明；组里还能加的在最后一行列出来，点了直接加。
- 改进（测试版）：只能有一个的（系统通知、日历、提醒事项、备忘录）加过以后在菜单里置灰，写「已添加」。Agent 会话加过以后，菜单里这一项改成「加另一个账号的目录…」，选的目录加到已有的卡片上，卡片展开并标出新加的目录。
- 改进（测试版）：信息源用认得出的图标：文件夹、终端、日历、提醒事项、备忘录是 macOS 自己的应用图标，系统通知是红底白铃铛，GitHub、Gmail、Notion 用各自的标志。
- 修复：已经有 Agent 会话、日历、提醒事项或备忘录时再加一个会被拒绝，不会把同样的内容读两遍。

- Improved (RC): the Steward's Context › Sources is in four groups: This Mac, Apple apps, Accounts and Services, and the Add menu uses the same groups. Each group says how often it is read and what it needs, in place of the long note at the top; what a group can still add is listed at its end, one click to add.
- Improved (RC): what there can be only one of (Notifications, Calendar, Reminders, Notes) is greyed in the menu once added and says Added. Once Agent sessions is added, its menu item becomes Another account's folder…, which adds the folder to the existing card, opens it and marks the new folder.
- Improved (RC): sources have icons you recognize: the Mac's own icons for folders, Terminal, Calendar, Reminders and Notes, a red bell for notifications, and the marks of GitHub, Gmail and Notion.
- Fixed: adding a second Agent sessions, Calendar, Reminders or Notes source is refused, so nothing is read twice.

## 2026.12.07-rc.4

- 改进：这个测试版包含稳定版 2026.12.06.6，管家不再读「信息」（短信）、「通讯录」和「照片」的通知。
- 改进：以前从这三个应用的通知收进来的内容在升级时删掉，系统通知里给它们选过的档也去掉。
- 升级说明：数据版本 61 删掉从「信息」「通讯录」「照片」的通知收进来的条目，清空它们证据的内容，去掉它们的档。

- Improved: this RC includes the stable 2026.12.06.6: the Steward no longer reads notifications from Messages, Contacts or Photos.
- Improved: what was collected from those three apps' notifications before is deleted on upgrade, and the tiers given to them in the notifications source are removed.
- Upgrade note: data version 61 deletes the items collected from Messages, Contacts and Photos notifications, clears the words of their evidence and removes their tiers.

## 2026.12.07-rc.3

- 新功能（测试版）：管家能读这台 Mac 上的日历、提醒事项和备忘录了。在「上下文 › 信息源」的「添加」里选一个，读过说明后点「允许 Janus 读…」，在 macOS 弹出的对话框里点「允许」就连上了。Janus 不读这些应用的数据库和文件，不需要完全磁盘访问；只读，不建、不改、不删。
- 日历读过去一天和之后两周的日程，默认跳过拒绝了的邀请、订阅的日历和节假日；提醒事项读没完成的和最近 7 天完成的；备忘录读最近改过的，加了密码的和「最近删除」里的不读。
- 不小心点了「不允许」也没关系：表单会说去「系统设置」的哪一栏打开，打开后点「再检查一次」。之后在系统设置里收回授权，卡片会说「需要允许」，已经收进来的内容留着。
- 管家不读通讯录、短信和照片。

- New (RC): the Steward can read Calendar, Reminders and Notes on this Mac. Under Context › Sources, pick one from Add, read what it does, click Allow Janus to Read…, and click Allow in the dialog macOS shows. Janus doesn't read these apps' databases or files and needs no Full Disk Access; it only reads, and never creates, changes or deletes anything.
- Calendar reads events from a day ago to two weeks on, skipping declined invitations, subscribed calendars and holidays by default; Reminders reads open reminders and those done in the last 7 days; Notes reads notes changed lately, never locked notes or Recently Deleted.
- Clicked Don't Allow by mistake? The sheet says which pane of System Settings to turn it on in; then click Check Again. If you take the permission back in System Settings later, the card says Allow, and what it collected stays.
- The Steward never reads Contacts, Messages or Photos.

## 2026.12.07-rc.2

- 改进（测试版）：连接 GitHub 不用再建令牌了。点「在浏览器里登录 GitHub」，在 GitHub 的页面上授权，回到这台 Mac 就连上了。Janus 只请求读通知的权限。rc.1 用细粒度令牌读不到通知（GitHub 报 403），这一版修好了。
- 改进（测试版）：连接 Gmail 不用再建 Google 客户端了。在 Google 账号里生成一个应用专用密码（要先开两步验证），和邮箱一起填进来就行。Janus 用它只读地打开邮箱，不发信、不改动，连「已读」都不会标；同一封邮件的回复归在一个会话里。
- 升级说明：数据版本 60 把 rc.1 里连过的 GitHub 和 Gmail 换成新的登录方式，删掉旧的令牌和 Google 客户端。卡片会显示「需要登录」，重新登录一次即可；已经收进来的内容都留着。

- Improved (RC): connecting GitHub needs no token any more. Click Sign In to GitHub in the Browser, authorize on GitHub's page, and you're connected when it comes back to this Mac. Janus asks only to read notifications. This also fixes rc.1, where a fine-grained token could not read notifications (GitHub answered 403).
- Improved (RC): connecting Gmail needs no Google client any more. Make an app password in your Google Account (2-Step Verification must be on) and enter it with your address. Janus opens the mailbox read-only with it: it never sends or changes anything, and doesn't even mark mail read. Replies are grouped into one conversation with the mail they answer.
- Upgrade note: data version 60 moves the GitHub and Gmail accounts connected in rc.1 to the new way of signing in and deletes their old token and Google client. Their cards say Sign in; sign in once again. What they already collected stays.

## 2026.12.07-rc.1

- 新功能（测试版）：管家能连接你的账号了。在「上下文 › 信息源」的「添加 › 连接」里选 GitHub、Gmail、Notion，或者填一个自己的远程 MCP 服务器（HTTP 或 SSE）。连接前先写明会读什么、不读什么、经过谁；GitHub 用只读的令牌，Gmail 用你自己的 Google 客户端，Notion 在浏览器里登录后回到这台 Mac。保存前能预览按现在的设置会收进几条、跳过几条。
- 新功能（测试版）：只读。只有标了只读的工具能用，会改东西的工具勾不上。每张卡片写今天收进几条、跳过几条和为什么，跳过的列出标题，一类跳过的可以改成以后收。自己的服务器只在回答时查，不收进来，回答下面写着查了哪个。
- 新功能（测试版）：「设置 › 管家 › 隐私」多了「管家认得的你」和「永远不读」。验证码和登录提醒、密码和安全提醒、银行和账单默认不读，含证件号或卡号的只收标题；也可以自己加发件人、域名或关键词。挡住的不收、不发给模型。
- 登录凭据只存在这台 Mac 上的单独文件里，不进数据库和日志；退出登录或移除信息源时一起删掉。
- 升级说明：数据版本 59 给收进来的内容加上链接，记下每次回答查过什么和跳过的标题。

- New (RC): the Steward can connect your accounts. Under Context › Sources, Add › Connect offers GitHub, Gmail, Notion, or a remote MCP server of your own (HTTP or SSE). Before connecting it says what it reads, what it doesn't, and who the data passes through; GitHub takes a read-only token, Gmail your own Google client, and Notion signs in in the browser and comes back to this Mac. Before saving, a preview shows how many items would come in and how many would be skipped as set now.
- New (RC): read only. Only tools marked read-only can be used; tools that change things can't be turned on. Each card says what came in today, what was skipped and why, lists the skipped titles, and lets you collect a skipped kind from now on. Your own servers are only looked into while answering, not collected, and the reply says which one it looked into.
- New (RC): Settings › Steward › Privacy adds "Who You Are to the Steward" and "Never Read". Codes and sign-in alerts, password and security alerts, and bank and billing mail are never read by default, and anything with an ID or card number keeps only its title; you can add senders, domains or words of your own. What they stop is neither collected nor sent to the model.
- Sign-ins are kept only on this Mac, in a file of their own, never in the database or logs; signing out or removing the source deletes them.
- Upgrade note: data version 59 adds links to collected items, and records what each reply looked into and the skipped titles.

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

## 2026.11.30.2

- 团队记忆写明依据、留下每个版本：Agent 记笔记时可以写上依据的文件，之后读到这条笔记时会看到这些文件「没变」「和写下时不一样了」还是「不在了」，以及它写于哪天、之后交付了几个任务。改写前的每个版本都留着，在笔记里点「历史版本…」可以恢复其中一个；整理合并、改正之后，仍能看到最初是谁在哪个任务里写的、并进来了几条。
- 整理可以逐条看、整次撤销：整理页列出它改过的每条笔记，展开看改之前和改之后；「撤销这次整理…」把它改写的笔记改回去、删掉的恢复，之后又被改过的不动。整理删掉的笔记 30 天内可以在团队记忆的「整理删掉的」里恢复。
- 整理不再改写或删除你改过的笔记；你删掉的笔记，下一次整理会被告知不要再写回来。整理还会读每个交付的任务里你说过的话、负责人要求的返工和没通过的核对，补上漏记的。
- 新的笔记类型「偏好」：记你提过的要求和纠正，写明原话、场合和适用范围，只说过一次的不当成长期偏好。
- 每条笔记写着被检索过几次；长期没被检索的交给整理判断，不会自动删。写之前读过网页或资源库工具的笔记带地球图标，Agent 读到时会被提醒先核实。新记的笔记和已有的相近时，Agent 会被提示并进那一条。
- 内部：数据升级到第 34 版（`memories` 加 `refs`、`external`，新表 `memory_revisions`）；新事件 `memory.recalled`、`memory.undone`；`orchestrator/memory.rs` 按职责拆成 tools、dream、history、refs 四个子模块；新增 ADR 和调研报告《Agent 记忆的做法》；团队记忆的端到端场景核对依据、历史版本、恢复、合并来源、整理的逐条改动和撤销；修复整理页在撤销后仍写「之后又改过」、整理新写又并掉的笔记只显示 id。

- Team memory says what a note rests on and keeps every version: an agent can name the files a note rests on, and whoever reads it later sees whether they are unchanged, changed since or gone, along with the day it was written and how many runs were delivered since. Every earlier version is kept, and History… in a note puts one back; after a consolidation merges or corrects a note, who first wrote it in which run, and how many notes were merged into it, are still there.
- A consolidation can be looked at note by note and undone as a whole: its page lists each note it changed, before and after when opened, and Undo This Consolidation… puts back what it rewrote and brings back what it removed, leaving notes changed since. Notes a consolidation removed can be brought back for 30 days from Removed by consolidation in the team memory.
- A consolidation no longer rewrites or removes notes you changed, and is told not to write back the notes you deleted. It also reads what you said in each delivered run, the rework the lead asked for and the checks that failed, and adds what the notes missed.
- A new kind of note, Preference, keeps what you asked for or corrected, in your words, when you said it and how far it reaches; something said once is not taken as a lasting preference.
- Each note says how often it was found; notes never found for a long time are put to the consolidation to judge, never removed by themselves. A note written after reading web pages or library tools carries a globe, and agents reading it are told to verify it first. When a new note is close to one already there, the agent is pointed at that one.
- Internal: data version 34 (`memories` gains `refs` and `external`, new table `memory_revisions`); new events `memory.recalled` and `memory.undone`; `orchestrator/memory.rs` is split into tools, dream, history and refs; a new ADR and the research report on agent memory practices; the team memory end-to-end scenario checks refs, versions, restoring, merged sources and a consolidation's changes and undo; fixed the consolidation page saying "changed since" after an undo and showing only the id of a note the consolidation wrote and then merged.

## 2026.11.30

- 修复：长会话里 Agent 输出时（值班里跑长命令时最明显），滚动条一直上下跳，往上翻一点整页闪，有时界面转圈卡住一分多钟。原因是会话较早的行没建出来，高度靠估算，估得差很远，而且 Agent 一有输出就重估一次。现在会话只建最新的一段，每一行都量过真实高度；更早的点顶部的「显示更早的」一批批加上。往上翻着看的时候，新内容只加在底部，你看的地方不会被挤动。
- 内部：端到端测试新增 `long-chats` 场景：长会话里跑一个持续输出的命令，核对会话总高度只往上长、跟随时视图只往下走，以及「显示更早的」多建一批行；`chats` 场景的对话分页检查改成一直读到最后一页，不再因为别的场景同时新建对话而失败；后端测试 `a_run_that_never_got_set_up_queues_again` 在负载下偶发失败（服务重启后的继续抢在测试改坏 Agent 之前派出了 Run），改为先改坏再继续。

- Fixed: in a long conversation, while an agent wrote (most of all running a long command in a Loop), the scroll bar kept jumping up and down, scrolling up a little made the whole page flicker, and at times the app hung with a spinning cursor for over a minute. Older rows were not built and their height was estimated, far off and estimated again whenever the agent wrote. A conversation now builds only its newest part, every row measured; older rows come a batch at a time from 显示更早的 (Show earlier) at the top. While you read further up, new content is added at the bottom and does not move what you are reading.
- Internal: the end-to-end test adds a long-chats scenario (a command whose output streams in a long conversation, checking the content only grows and the view only moves down while following, and that 显示更早的 builds a batch more); the chats scenario walks the chat list's pages to the end, so chats other scenarios open at the same time no longer fail it; the backend test `a_run_that_never_got_set_up_queues_again` failed now and then under load (continuing after the restart dispatched the run before the test broke its agent), and now breaks the agent first.

## 2026.11.29.7

- 修复：Agent 干活时（值班里尤其明显），会话内容不停上下跳。正在写的回复和思考在写成记录时会先从会话里消失，等一下记录才出现，会话先变矮再变高。现在预览和取代它的记录在同一次刷新里交接；一轮进行中时，会话最后一行是一行「在干活」（转圈和最新的一行思考），不再是先长出来、再消失的三行思考。
- 修复：输入框上方等你处理的请求太高时（比如带几百行 diff 的审批），把整页撑得比窗口还高：标题、会话和输入框都出了窗口，只看到一片空白或卡片的中段（#8）。现在这类请求、计划和待发送的消息在原地滚动，会话和输入框始终留在窗口里；值班页右边一栏整栏滚动。
- 内部：Run 事件流的实时帧带上它对应的事件序号（`seq`），应用等视图覆盖了这条事件再换上预览；端到端测试的替身 Agent 新增「边想边做」和「请求批准一个长文件」两种做法，对话场景核对 Agent 边想边做时会话只往下走（变矮也算往回跳），以及长审批不把会话挤出窗口。

- Fixed: while an agent worked (most of all in a Loop), the conversation kept jumping up and down. A reply or thought being written left the conversation the moment it went on record and its record showed up a moment later, so the conversation shrank and grew back. The preview now gives way to its record in the same redraw, and while a turn runs the conversation ends in one "at work" line (a spinner and the newest line of thinking) instead of three lines of thinking that grew and then vanished.
- Fixed: a request waiting above the composer that was taller than the window (an approval with a diff of hundreds of lines, say) pushed the whole page past the window: the header, the conversation and the composer went out of view, leaving a blank area or the middle of the card (#8). Such requests, the plan and the messages not sent yet now scroll in their place, so the conversation and the composer stay in the window; the right column of a Loop's page scrolls as a whole.
- Internal: the live frames of a run's event stream carry the event they go with (`seq`), and the app puts a preview in place once its view covers that event; the end-to-end stand-in agent can work step by step and ask to approve a long file, and the chats scenario checks that the conversation only moves down while the agent works (shrinking counts as moving back) and that a long approval keeps the conversation in the window.

## 2026.11.29.6

- Web 版重做成手机上的跟进和解卡页面，不再和 Mac 应用功能对齐。现在只有：收件箱（能直接点的回答就在卡片上点，其余点「去处理」）、最新的任务、任务页（等你处理的审批、提问和表单，负责人在做什么和它最新的一条回复，每个子任务由谁在做、到哪一步，给负责人发一句话或打断它）、一句话新建任务，以及扫码配对。验收、diff、会话记录、设置和值班都回到 Mac 上做。页面一列排开，手机和电脑上一样。
- 取消配对只在 Mac 的「设置 › 手机访问」里做，浏览器不能再自己取消配对。
- 内部：Web 客户端从约 1 万行重写到约 1150 行；任务视图新增负责人最新的回复（`leadReply`）和每个成员的名字；只有旧 Web 用的服务端代码删掉了：进展时间线、`group` 参数（负责人的会话总是插进团队动态）、`/api/stream?run=`、视图顶层的 `docs`、`page.team.workspace`、数字员工草稿的 `controlsRead`，以及没人再用的翻译。

- The web version is rebuilt as a phone page for following runs and unblocking them, no longer matching the Mac app feature for feature. It has the inbox (answers you can tap right on the card, 去处理 (Handle) for the rest), the newest tasks, a task page (approvals, questions and forms waiting for you, what the lead is doing and its latest reply, who is on each subtask and how far it is, and a word to the lead or a stop), a new task in one sentence, and pairing by QR code. Acceptance, diffs, conversations, settings and Loops are back on the Mac. The page is a single column, the same on a phone and a computer.
- Unpairing is done only on the Mac under Settings › Phone Access; a browser can no longer unpair itself.
- Internal: the web client is rewritten from about 10,000 lines to about 1,150; the task view adds the lead's latest reply (`leadReply`) and each member's name; server code only the old web client used is gone: the progress timeline, the `group` parameter (the lead's conversation always carries the team's posts), `/api/stream?run=`, the view's top-level `docs`, `page.team.workspace`, the role draft's `controlsRead`, and translations nothing uses any more.

## 2026.11.29.5

- 修复：数字员工编辑器里 Codex 的「Collaboration mode」只有一个 Default 选项，看起来关不掉。Janus 不让 Agent 进入 Plan 模式，去掉 Plan 后这一项已经没有可选的，现在编辑器和会话卡片一样不再显示只剩一个选项的设置；会话以 Plan 开始时仍会切回 Default。
- 内部：端到端测试的替身 Agent 也像 Codex 一样声明带 Plan 的 Collaboration mode，设置场景核对编辑器不显示它。

- Fixed: Codex's Collaboration mode in the digital employee editor offered only Default and looked impossible to turn off. Janus never lets an agent into Plan mode, so once Plan is taken out there is nothing to choose; the editor now leaves out settings with a single option, as the session card already did, and a session that starts in Plan still moves to Default.
- Internal: the end-to-end stand-in agent declares a Codex-like Collaboration mode with Plan, and the setup scenario checks the editor leaves it out.

## 2026.11.29.4

- 修复：任务页右栏的「文件」把 Agent 读过的 Markdown 文件都列了出来。现在只列这个任务改出来的东西：交付物、改动（子任务完成后的 diff、整个任务的 diff）、子任务保存的产物，以及不在 Git 仓库时 Agent 写了、还没交付的文档；在 Git 仓库里不逐个列正在写的文件，子任务做完后看 diff。会话里点到的文件照样能打开。网页的「文档」菜单同样不再列只读过或提到的文档。
- 内部：服务端区分 Agent 写的文档（工具调用改过或新建的文件，视图 `docs` 的 `source` 为 `written`）和只提到或读过的（`mentioned`），「文件」页的清单由服务端给出（`page.inspector.written`）；后端测试等交付时同时等事件和 Run 状态，修掉 CI 上偶发失败的 `work_after_acceptance_is_delivered_again`。

- Fixed: the 文件 (Files) side panel of a run listed every Markdown file an agent had read. It now lists only what the run produced: deliverables, changes (each finished subtask's diff and the whole run's), artifacts saved for subtasks, and, outside Git, documents the agents wrote that are not delivered yet; in a Git repository files are not listed one by one while they are written, the diffs show them once a subtask is done. Files named in the conversation still open from there. The web client's 文档 menu likewise no longer lists documents only read or mentioned.
- Internal: the server tells documents the agents wrote (files a tool call edited or created, `source` `written` in the view's `docs`) from those only mentioned or read (`mentioned`), and gives the Files page its list (`page.inspector.written`); backend tests wait for both a delivery's event and the run's status, fixing the intermittent CI failure of `work_after_acceptance_is_delivered_again`.

## 2026.11.29.3

- 默认的质量工程师从张瑞敏改名雷军，头像换成按公开照片绘制的雷军卡通画像，职责和指令不变。升级后，名字还是「张瑞敏」的默认角色跟着换；自己改过名字的保留。
- 内部：这位的 id 从 `zhang-ruimin` 改成 `lei-jun`（数据版本 33），旧数据升级时角色记录、工作区的负责人和成员、历史任务和对话的成员、头像目录一起改。这一版按要求没有在本机跑测试和端到端验证，发布前由 CI 检查。

- The default QA engineer is renamed from Zhang Ruimin to Lei Jun, with a cartoon portrait drawn from public photos; duties and instructions are unchanged. On upgrade, a default role still named 张瑞敏 takes the new name, while a name the person chose stays.
- Internal: its id changes from `zhang-ruimin` to `lei-jun` (data version 33); upgrading also renames the role record, workspace leads and members, past runs' members and the portrait folder. As asked, this version skipped the local tests and end-to-end checks; CI checks it before release.

## 2026.11.29.2

- 修复：负责人正在干活时改目标，用中文输入法打字会吞字。目标面板的编辑框改用和对话输入框相同的输入控件，页面刷新不再打断正在组的字；在框里按 ⌘↩ 也能发出。面板下的说明改成实际的行为：负责人正在忙时，先打断这一轮再交给它。
- 打开目标面板的按钮从标题下的用量一行移到标题后面，是一个编辑图标。

- Fixed: typing with a Chinese input method in the goal panel while the lead was working lost characters. The panel's text box is now the same field as the conversation's, so the page redrawing no longer breaks off what is being composed; ⌘↩ in the box sends too. The note under it now says what happens: a busy lead's current turn is interrupted first.
- The button that opens the goal panel moves from the usage line to an edit icon after the title.

## 2026.11.29.1

- 默认数字员工里的五位改用中国企业家的名字：负责人张一鸣、市场运营李彦宏、产品经理张小龙、研发工程师求伯君、质量工程师张瑞敏；头像换成按公开照片绘制的卡通画像，职责和指令不变。升级后，名字仍是旧默认值的默认角色一起换成新名字；自己改过名字的保留，新 id 被自己建的角色占用时留在旧 id。「老友」和「招聘顾问」不变。
- 内部：这五位的 id 改成名字的拼音（`zhang-yiming`、`li-yanhong`、`zhang-xiaolong`、`qiu-bojun`、`zhang-ruimin`），旧数据升级时角色记录、工作区的负责人和成员、历史任务和对话的成员、头像目录一起改。

- Five of the default digital employees now carry the names of Chinese entrepreneurs: Zhang Yiming (lead), Li Yanhong (marketing), Zhang Xiaolong (product), Qiu Bojun (engineering) and Zhang Ruimin (quality), with cartoon portraits drawn from public photos; their duties and instructions are unchanged. On upgrade, default roles still carrying their old names take the new ones, while names the person chose stay, and a default whose new id is taken keeps its old id. The 老友 chat companion and the recruiter are unchanged.
- Internal: those five ids are now the pinyin of their names (`zhang-yiming`, `li-yanhong`, `zhang-xiaolong`, `qiu-bojun`, `zhang-ruimin`); upgrading also renames the role records, workspace leads and members, past runs' members and the portrait folders.

## 2026.11.29

- 内部：端到端测试不再打扰正在用这台 Mac 的人。测试启动的 Janus 不激活自己、不出 Dock 图标和菜单栏图标、不发系统通知，窗口全透明且不接收鼠标，照常排版和响应测试；截图由应用自己绘制，不再向系统请求屏幕录制。实测一轮产品端到端测试，同时带 Dock 图标的测试应用从 12 个降到 0 个，可见的测试窗口从 13 个降到 0 个。要看着测试跑时设置 `JANUS_E2E_VISIBLE=1`，拍 README 截图时自动这样运行。

- Internal: the end-to-end tests no longer get in the way of whoever is using the Mac. The Janus they start never activates itself, shows no Dock or menu bar icon and posts no notifications, and its windows are fully transparent and let the pointer through while they lay out and respond to the test as usual; pictures are drawn by the app itself, without asking for screen recording. Over a product run, test apps with a Dock icon went from 12 at once to none, and visible test windows from 13 to none. Set `JANUS_E2E_VISIBLE=1` to watch a test; the README's screenshots are taken that way.

## 2026.11.28.1

- 合并回你的分支时卡住，交给负责人处理，不再弹一句话让你自己收拾：
  - 冲突、做到一半的 Git 操作、分支被回退或强推、你没提交的改动和任务冲突、同名的没纳入版本的文件，都交给负责人在任务的副本里处理；该你决定的（保留哪边、要不要把你的改动并进结果），它在对话里问你。
  - 不再「只交一次」：负责人每一轮结束都再试一次合并，直到合进去；只有它这一轮之后情况完全没变，才停下请你在对话里说怎么做。你回一句「提交好了」，它那一轮结束就自动再合，不用再点验收。
  - 原分支被删、或者任务从 detached HEAD 开始时，结果放到新分支 `janus/<任务>`，不动你的 HEAD。
- 你没提交的改动不再挡住合并：和任务的改动不冲突时，Janus 先在内存里试算，确认干净后暂存、快进、再放回，你的改动仍是未提交的，暂存过的还是暂存状态；内容和结果一样的没纳入版本的文件也不再挡路。暂存期间改动一直登记在 `git stash list` 里，名字是「Janus：合并 … 前暂存的改动」，服务中途退出也找得回。
- 新建任务时，工作目录里有没提交的改动会问你：带上这些改动（默认）、不带（从最近的提交开始），或取消。带上时改动复制进任务的副本，你的目录不动；交付时同样的改动自然合在一起。Mac 和网页都有。
- 任务页右栏最上面写着代码从哪里来、结果到哪里去：「从分支 main 的 c91e8681 切出」「交付时合并回 main」或「结果已合并到 main（…）」；右边的「…」菜单可以改成放到任务自己的新分支，或改回来，从下一次合并起生效，负责人会收到一句说明，推送也跟着改。网页的「团队与权限」页同样可以看和改。
- 改目标时直接打断负责人正在做的这一轮，新目标立即作为下一轮发给 Claude Code 或 Codex，由它们自己的 `/goal` 换掉目标；原来要等这一轮做完，期间 Agent 还在按旧目标干活。
- 修复：在子任务的工作记录里点「@你」没有反应。现在会回到和负责人的对话，停在等你处理的那一条。
- 修复：交付前改目标时，新目标被包在「请结合这些信息继续推进目标：<旧目标>」里发出，Agent 当成一段话而不是新目标。
- 创建任务前的提醒按应用的语言显示。
- 内部：合并的停止点是类型化的 `worktrees::Stop`；新事件 `run.merge_target`，新的 Run 操作 `mergeTarget`；`GET /api/runs/preflight` 多了 `uncommitted`，`POST /api/runs` 多了 `carry`；视图的 `page.team.git` 写好来源、去向和合并目标的选项。

- When bringing the result back to your branch gets stuck, the lead handles it instead of a note telling you to clean up:
  - Conflicts, Git operations left halfway, a branch reset or force-pushed, your uncommitted changes conflicting with the run's, an untracked file of the same name: the lead deals with each in the run's copy, and asks you in the conversation where the call is yours (which side to keep, whether to fold your changes into the result).
  - No more "only once": each of the lead's turns tries the merge again until it goes in; only a turn that leaves things exactly as they were stops and asks you what to do. Reply "committed" and the merge runs again when its turn ends, no Accept needed.
  - When the original branch was deleted, or the run started on a detached HEAD, the result goes to a new branch `janus/<run>` and your HEAD stays where it is.
- Your uncommitted changes no longer block the merge: when they do not conflict with the run's, Janus checks the merge in memory first, then sets them aside, fast-forwards and puts them back, still uncommitted and staged as they were; an untracked file with the same content as the result's no longer blocks it either. While set aside they are listed in `git stash list` as "Janus：合并 … 前暂存的改动", so nothing is lost if the service stops halfway.
- Starting a run with changes not committed yet, you are asked: bring these changes (the default), start from the last commit only, or cancel. Brought changes are copied into the run's copy and your folder stays as it is; on delivery the same changes simply line up. On the Mac and on the web.
- The top of the run page's side panel says where the code came from and where the result goes: "Made from c91e8681 on branch main", "Merged back into main on delivery" or "Result merged into main (…)". The "…" menu beside it sends the result to the run's own new branch instead, or back, from the next merge on; the lead is told, and pushes follow. The web's Team page shows and changes it too.
- Changing the goal stops the lead's current turn and sends the new goal to Claude Code or Codex right away, which replace their goal with their own `/goal`; before, it waited for the turn to end while the agent worked on the old goal.
- Fix: "@You" did nothing from a subtask's work log. It now goes back to the conversation with the lead, at what waits for you.
- Fix: a goal changed before the first delivery went out wrapped in "go on with the goal: <old goal>", so the agent read it as words instead of a new goal.
- The reminders before a run starts follow the app's language.
- Internal: merge stops are a typed `worktrees::Stop`; new event `run.merge_target` and run action `mergeTarget`; `GET /api/runs/preflight` gains `uncommitted`, `POST /api/runs` gains `carry`; the view's `page.team.git` carries the origin, the destination and the merge target choices.

## 2026.11.28

- Mac 应用的任务页（工作台）重做：
  - 中间是你和负责人的对话。团队的动态，包括派工、开工和交接、交结果和验证判定、返工、冲突、可能卡住、转给你的提问和审批、交付，都按发生的先后插在里面。没有固定阶段：分批派活、返工、交付后接着改，都只是多几条记录。原来的运行卡片、待处理一节、进展时间线、检查器和「团队与权限」页去掉了。
  - 负责人派活后，对话上方出现一排会话标签：负责人在前，每个子任务一个，带头像、编号、名字和状态点。点一下就看那名协作者的工作记录，可以插话或接管；右栏同时换成它的话题，写着负责人派的活和它们之间的来回。工作记录上方有一道协作者颜色的边，不会和负责人的对话看混。
  - 负责人连续几轮只在等组员时，这几轮并成一行「等组员进展 · N 轮」，点开能看每一次调用。
  - 等你处理的消息黄底，卡片就地处理；标题旁的「@你 N 件 ↓」一次跳到一件。
  - 点标题下的「目标」，页面中间弹出目标面板，可以看全文，也可以直接改、发给负责人作为新目标。
  - 鼠标在数字员工的头像或名字上停一下，弹出它的卡片：职责、Agent 和权限。
  - 右栏是子任务和文件。「文件」页列出交付物、文档、改动和产物；「文档」是 Agent 写过或提到的 Markdown，交付之前能在这里找到负责人正在写的最终报告。
  - 输入框只发给负责人。工具栏只剩「工作台」和「审计与回放」（⌘1 / ⌘2），去掉「文档」和「分享」菜单：导出事件日志（⇧⌘E）和复制交付摘要（⇧⌘C）还在菜单栏。用量提醒放进用量那一行。
- Mac 应用全面打磨，每一页用同一套骨架：
  - 返回与前进：⌘[ / ⌘] 和窗口左上角的箭头。从收件箱点进一个任务，⌘[ 就回到收件箱；在任务里先从协作者的工作记录、子任务页回到和负责人的对话，再回到来的页面。窗口标题写着当前页面的名字。
  - 所有编辑表单（工作区、共享资料、值班、团队记忆、数字员工、Agent、Skill、MCP 服务器）一个样子：标题和一句说明，删除在左下角、红字，有没保存的修改时「取消」和 Esc 先问一句。
  - 「更多操作」菜单都是灰色的「…」，删除放在最后；弹出面板统一了边距和宽度。
  - 页面标题、段落标题和分组标签各只有一种写法；待处理的件数都用橙色数字，总数用灰色数字。设置面板不再重复侧栏的名字，开关和选项都靠右对齐，外观、发送键和更新渠道用同一种选项条。
  - 设置面板标题旁有关闭按钮，侧栏选中的样子和主窗口一致；工作区设置的名称框补上了标签；数字员工的头像颜色和图片在同一个面板里换。
  - 展开、收起、设置面板出现、收件箱里处理掉一项时有一个很短的过渡；系统开了「减弱动态效果」时不动。
- 大任务的页面更快（按一个 1.3 万事件的真实任务量过）：
  - 应用每次只向服务端要屏幕上那个会话，一次读取从 6.1 MB 降到 2.2 MB，服务端从约 34 毫秒降到约 10 毫秒。用量随事件更新，不再每次从第一条事件重算（从十几毫秒降到约 0.02 毫秒）。视图、用量和收件箱在单独的线程上算，每个任务各用一把锁，一个大任务不再挡住别的请求。
  - 同一批事件只读一次视图，两次至少相隔 0.3 秒；你滚动时先不重排，停下后一次补上。对话只整段建好最新的 60 行，一个 452 行的负责人会话打开约 0.24 秒、每次更新约 20 毫秒。
  - 打字、滚动不再让整段对话重算；Agent 正在写的长回复每帧只重新解析正在写的那一段，消息里的行内格式解析一次就记住；工具调用的完整输入和输出只在展开时处理。
- 修复：大任务的对话滚动时跳屏、闪屏，滑得快就白屏。
- 修复：在「工作台」和「审计与回放」之间切换会卡一下，回来时对话的位置也丢了。现在切到审计时工作台留着，回来就在原处；审计页一次列最新的 300 条事件，更早的点「显示更早的」再列。
- 修复：会话的控制项很多时，右栏被撑宽、超出窗口。
- 修复：英文界面里，Janus 自己写的会话状态是中文，例如交付后的「目标已完成，可以继续对话或设置新的目标」、切换会话模式的提示、值班没能开工的提示。现在按界面语言显示，Agent 自己写的状态照原文。
- 修复：找文档时，「南山铝业/FINAL_REPORT.md」这种中文目录下的路径被拆坏，指到工作目录里以前留下的同名旧文件；`cd 某目录 && …` 里的文件名也没按那个目录算。
- Token 用量提醒的默认阈值从 50 万提高到 1 亿；单个任务占比的提醒也要 Run 到 1 亿 token 才提。

- 内部：视图新增 `feed`（团队动态、话题和 @你）、`run.goalNow`、`group` 和 `session` 参数，不带时和原来一样（Web 客户端）；Run 操作新增 `goal`，服务端写成负责人的 `/goal` 命令。Janus 写的 `agent.status` 带类型化的 `data.note`，会话控制失败的原因单独记在 `data.error`。负责人只在等组员的几轮在服务端排行时合并。新增端到端场景 `navigation`；`devices` 场景改为比较同一时刻的收件箱，不再偶发失败。`LESSONS.md` 记下了大任务页面服务端还剩的开销。

- The Mac app's run page (the workbench) is rebuilt:
  - The middle is your conversation with the lead. The team's updates, such as dispatches, starts and handoffs, results and verdicts, rework, conflicts, possible stalls, questions and approvals passed to you, and deliveries, appear in it in the order they happened. No fixed phases: dispatching in batches, rework and changes after a delivery are just more entries. The run card, the pending section, the progress timeline, the inspector and the Team & Permissions page are gone.
  - Once the lead hands out work, a row of session tabs sits above the conversation: the lead first, then one per subtask with its collaborator's picture, ID, name and a status dot. One click shows that collaborator's work log, where you can cut in or take over, and the side panel shows its topic: what the lead asked for and what the two said. A work log has an edge in its collaborator's color, so it is never taken for the conversation with the lead.
  - Rounds in a row where the lead only waits on the team are one line, "Waited for the team · N rounds", which opens to every call.
  - What waits on you is highlighted and handled in place; "@You N ↓" beside the title jumps to each in turn.
  - "Goal" under the title opens the goal in a panel in the middle of the page, to read whole or change and send to the lead as its new goal.
  - Rest the pointer on a digital employee's picture or name for a card with its responsibility, agent and permissions.
  - The side panel has the subtasks and the files. Files lists deliverables, documents, changes and artifacts; Documents are the Markdown files agents wrote or named, so the lead's final report in progress can be found before a delivery.
  - The composer sends to the lead. The toolbar has Workbench and Audit & Replay (⌘1 / ⌘2); the Documents and Share menus are gone, with Export Event Log (⇧⌘E) and Copy Delivery Summary (⇧⌘C) still in the menu bar. The usage reminder is a mark in the usage line.
- Mac app polish, every page on one skeleton:
  - Back and forward: ⌘[ / ⌘] and the arrows at the window's top left. A run opened from the inbox goes back to the inbox with ⌘[; inside a run it first steps from a collaborator's work log or a subtask's page back to the conversation with the lead, then to the page you came from. The window's title names the page.
  - Every editor (workspace, shared context, Loop, team memory note, digital employee, agent, skill, MCP server) looks the same: a title and one line, delete at the bottom left in red, and Cancel or Esc asks first when there are unsaved edits.
  - "More" menus are a grey "…" with delete last; popovers share one inset and width.
  - Page titles, section titles and group labels each have one style; pending counts are amber, totals grey. Settings panes no longer repeat the sidebar's name, switches and choices line up on the right, and appearance, send key and update channel share one choice bar.
  - The settings panel has a close button beside its title and the main window's selection style; workspace settings label the name field; a digital employee's color and picture change in one popover.
  - Folding, the settings panel and dealing with an inbox entry move briefly; nothing moves with Reduce Motion on.
- Big runs' pages are faster (measured on a real run of 13,000 events):
  - The app asks the server only for the session on screen: a read went from 6.1 MB to 2.2 MB and the server's work from about 34 ms to about 10 ms. Usage is kept up to date with the events instead of worked out from the first one each time (from over ten milliseconds to about 0.02 ms). The view, usage and inbox are worked out on threads of their own with a lock per run, so a big run no longer holds up other requests.
  - A burst of events reads the view once, at least 0.3 s after the last read; while you scroll the page waits and catches up when you stop. Only the newest 60 rows of a conversation are built whole: a lead session of 452 rows opens in about 0.24 s and updates in about 20 ms.
  - Typing and scrolling no longer work the whole conversation out again; a long reply being written re-parses only its last paragraph on each frame, inline marks are parsed once and kept, and a tool call's whole input and output are worked out only when it is opened.
- Fixed: in a big run the conversation jumped and flickered while scrolling, and went blank when scrolled fast.
- Fixed: switching between Workbench and Audit & Replay stuttered, and the conversation lost its place. The workbench now stays while the audit shows and is where it was on return; the audit lists the newest 300 events, earlier ones under "Show earlier".
- Fixed: with many session controls the side panel was pushed wider than the window.
- Fixed: in the English interface, what Janus writes of a session showed in Chinese, such as "Goal done" after a delivery, a switched session mode, or a Loop that could not start. It now follows the interface language; an agent's own status keeps its words.
- Fixed: finding documents broke a path under a Chinese folder name, such as 「南山铝业/FINAL_REPORT.md」, and pointed to an older file of that name in the work folder; names in `cd folder && …` were not read from that folder.
- Token usage reminders start at 100 million tokens by default instead of 500,000; the one-task share reminder also waits for a run of 100 million.

- Internal: the view has `feed` (team updates, topics and @You), `run.goalNow`, and `group` and `session` parameters; without them it is as before (the web client). A new run action `goal`, which the server sends to the lead as its `/goal` command. `agent.status` events Janus writes carry a typed `data.note`, and a failed session switch keeps its reason in `data.error`. The lead's waiting rounds are merged where the server lays out rows. A new end-to-end scenario `navigation`; the `devices` scenario compares inbox reads of the same moment and no longer fails now and then. `LESSONS.md` lists what is left of the server-side cost of big runs' pages.

## 2026.11.27.3

- 修复：手机经局域网或 Tailscale 地址打开 Web 版时，点「发送」、快捷回答、继续等操作没有任何反应。这些地址走明文 HTTP，浏览器不提供 `crypto.randomUUID`，每个操作在发出请求前就出错了；复制到剪贴板在这些地址上也会失败。现在都改用明文 HTTP 下也有的接口。

- 修复：开着几个 Web 页面时，发消息、打开页面要等几十秒。每个页面原来占两条实时连接，浏览器对同一地址最多保持 6 个连接；现在一个页面只占一条，打开的任务的事件也走这一条。

- 手机上的 Web 版：
  - 对话和会话占满屏幕，输入框贴在底部页签上方；发出消息、回复到了以后停在最新一行，不再跳回最上面。
  - 收件箱的标题不再被按钮挤成一行两三个字。
  - 顶栏和底部页签不再透出下面的内容。
  - 值班页、Agent 编辑器、菜单和 diff 不再超出屏幕。
  - 输入框不再让 Safari 自动放大，会话的控制项菜单加大到能用手指点。

- 一轮结束后，会话头部不再挂着「N 秒没有新输出」，Mac 应用也一样。

- 事件很多的任务，审计页分批显示，打开不再白屏十几秒。

- 修复：Web 版不同页面的样式互相影响（同名的样式类），例如设置里的输入框带上了任务页的边框、diff 每行多了灰底。

- 内部：`GET /api/stream` 可以带 `run` 同时推送一个任务的事件。Web 端到端测试新增明文 HTTP 下的手机项目和手机布局检查（页面不超出屏幕、会话跟随最新一行、一个页面只有一条流）。数据升级测试修了一处只在一边去掉服务端字段的比较。合并前检查第 12 条要求改 Web 时按手机视口和明文 HTTP 测（`LESSONS.md` 的 L-49）。

- Fixed: on a phone that opens the web version at a local network or Tailscale address, Send, quick answers, Resume and other actions did nothing. Those addresses are plain HTTP, where browsers leave out `crypto.randomUUID`, so each action failed before its request went out; copying to the clipboard failed there too. Both now use what plain HTTP pages have.

- Fixed: with a few web pages open, sending a message or opening a page waited tens of seconds. Each page held two live connections and a browser keeps at most six to one address; a page now holds one, and the open run's events come on it.

- The web version on a phone:
  - Conversations fill the screen with the composer just above the tabs, and stay at the newest line after you send and when replies come, instead of jumping to the top.
  - Inbox titles are no longer squeezed to two or three characters a line by the buttons.
  - The top bar and the tabs no longer show what is behind them.
  - The Loop page, the agent editor, menus and diffs stay inside the screen.
  - Fields no longer make Safari zoom in, and a session's control menus are big enough for a finger.

- After a turn ends, a conversation's header no longer keeps saying "No new output for N s", on the Mac app too.

- Runs with many events draw the audit log in pages, so it no longer stays blank for many seconds.

- Fixed: styles of different web pages affected each other through shared class names, for example settings fields took the run page's border and every diff line got a grey box.

- Internal: `GET /api/stream` can also carry one run's events (`run`). The web end-to-end tests gain a phone project over plain HTTP and phone layout checks (nothing wider than the screen, conversations following the newest line, one stream per page). The upgrade test no longer drops served fields on one side only. Merge check 12 asks for the phone and plain-HTTP projects when the web client changes (`LESSONS.md` L-49).

## 2026.11.27.2

- 新增 Web 版：在浏览器里用 Janus，功能和 Mac 应用对齐，包括收件箱、工作区、新建任务和对话、任务页（交付审阅、会话、时间线、子任务、审计与回放、团队、diff 审阅、文档）、对话、值班、团队记忆和设置（数字员工、Agent、资源库、用量账单）。页面由 Janus 服务直接提供，不用另装；手机宽度下用底部页签，编辑器占满整屏，删除、停止等操作前从底部弹出确认。只能在 Mac 上做的事（手机访问的开关和配对、更新、macOS 权限、本机环境）在 Web 上写明去 Mac 操作；Web 上新建工作区时手动填写目录路径。

- 新增「设置 › 手机访问」：打开后，同一局域网或同一 Tailscale 里的手机扫二维码配对，就能用 Web 版；默认关闭。每台配对的设备都列在这里，可以随时取消配对，取消后它立即失效。只接受私有网络和 Tailscale 的连接，在外面请经 Tailscale 连回来，不要把端口转发到外网；局域网里是明文传输。「在浏览器中打开」在这台 Mac 的浏览器里配对并打开 Web 版。

- 配对的设备和 Mac 应用一样，能在编辑器里看到并修改资源库 MCP 服务器的值和 Agent 的环境变量；本机环境、配对码和手机访问的开关仍只在 Mac 上。

- Janus 写给 Agent 的语言只跟着 Mac 应用的语言设置；Web 版换语言只改它自己的显示。

- 任务能不能继续、暂停、停止、验收、删除，改由 Janus 服务判断，并写明不能的原因。修复：已交付、已验收的任务，服务允许继续，应用却不给「继续」。

- 修复：侧栏和收件箱对「干活中」算法不同，排队中的任务在两处显示不一致；现在都以服务给出的为准。

- 任务页、会话、请求卡片和表单、验收证据、时间线、审计、成员面板、值班、团队记忆、设置、资源库和用量账单上的文字和排序，全部由 Janus 服务按界面语言写好，Mac 应用和 Web 版只负责显示，两边永远说同一句话。会话按轮的分组、每行的文字、diff 的解析和文档清单也在服务端算。

- 数字员工的头像可以直接选任意图片（20 MB 以内），由服务裁成正方形。

- 把负责人建议的内容或一条团队笔记加入共享资料时，草稿由服务写好，Mac 和 Web 打开的一样。

- 内部：应用读的文档、diff、图片和运行组件日志都经 HTTP 读取，不再直接读 Janus home 里的文件；删除 `/api/file`。新增 `web/`（TypeScript、Vite、Preact，构建时用 `npm ci --ignore-scripts` 按 lockfile 安装，运行时不联网），构建结果嵌进 `janus`；CI 新增 Web 任务，`just e2e` 新增第 5 步「Web 端到端测试」，在 Chrome 里按桌面和手机两种宽度比对服务端数据。Swift 中原来的推导和对应测试删掉，改为 Rust 测试。修复一个会话滚动测试在屏幕解锁时卡死的问题（测试数据没跟上服务端排好的行）。新增 ADR：Web 客户端、手机扫码配对、凭据也给配对的设备。会话滚动测试在 GitHub 的 macOS 15 机器上改为一直滑到底：那里往回滑时惰性列表把内容高度估到实际的四五倍（上一版也如此，已记入未解决项）。

- New: a web version of Janus, matching the Mac app: the inbox, workspaces, new goals and chats, the run page (delivery review, conversations, timeline, subtasks, audit and replay, team, diff review, documents), chats, Loops, team memory and settings (digital employees, agents, library, usage bill). The Janus service serves it; nothing else to install. At phone width it has tabs at the bottom, editors fill the screen, and deleting or stopping asks first in a sheet from the bottom. What only the Mac can do (phone access and pairing, updates, macOS permissions, the host environment) says so on the web; a new workspace on the web takes its folder as a typed path.

- New: Settings › Phone Access. Turned on, a phone on the same local network or the same Tailscale network scans a QR code to pair and use the web version; it is off by default. Each paired device is listed and can be unpaired at any time, which takes effect at once. Only private networks and Tailscale are let in: when away, come back through Tailscale and never forward the port to the Internet; on the local network traffic is not encrypted. Open in Browser pairs and opens the web version in this Mac's browser.

- Paired devices, like the Mac app, can see and change library MCP server values and agents' environment variables in the editors; the host environment, pairing codes and the phone access switch stay on the Mac.

- The language Janus writes to agents follows only the Mac app's language; changing the web version's language changes only what it shows.

- Whether a run can be resumed, paused, stopped, accepted or deleted is now decided by the Janus service, which also says why not. Fixed: delivered and accepted goals could be resumed by the service, but the app did not offer Resume.

- Fixed: the sidebar and the inbox counted "At work" differently, so a queued run showed differently in the two; both now read the service.

- The words and order on the run page, conversations, request cards and forms, acceptance evidence, timeline, audit, team panel, Loops, team memory, settings, library and usage bill are all written by the Janus service in the interface language; the Mac app and the web version only draw them, so both always say the same. A conversation's turns, each line's words, diff parsing and the document list are worked out on the service too.

- A digital employee's picture can be any image up to 20 MB; the service crops it square.

- Taking a lead's suggestions or a team note into the shared material opens a draft the service writes, the same on the Mac and the web.

- Internal: documents, diffs, images and runtime logs the app shows are read over HTTP, no longer from files in the Janus home; `/api/file` is removed. New `web/` (TypeScript, Vite, Preact; installed at build time with `npm ci --ignore-scripts` from the lockfile, nothing fetched at run time), built into the `janus` binary; CI gains a web job and `just e2e` a fifth step, the web end-to-end test, comparing what Chrome draws at desktop and phone widths with the service. The Swift derivations and their tests are gone, replaced by Rust tests. Fixed a conversation scrolling test that hung on an unlocked screen (its fixture lacked the rows the service lays out). New ADRs: the web client, pairing phones over the local network, credentials for paired devices. The conversation scrolling test now swipes all the way down on GitHub's macOS 15 machines, where scrolling back down makes the lazy list estimate the content at four to five times its height (the previous version does too; kept as an open item).

## 2026.11.26.14

- 收件箱的「稍后」和「忽略」记在 Janus 服务里，不再只存在这台 Mac 上：在别处推迟、拿回或忽略一项，这里不用刷新就跟上。升级后，之前推迟或忽略过的事项会回到「待处理」，需要再处理一次。

- 任务页、收件箱、交付审阅和每个会话显示的状态，改由 Janus 服务统一算出、写好文字，应用只负责显示。收件箱和任务页的「待处理」出自同一份结果，不会再各说各的；这也是以后网页版和 Mac 应用对齐的基础。

- 性能：打开长任务、事件很多的任务时，应用不再每来一批事件就把整个任务从头推一遍，而是由服务只算新事件；收件箱也只读有变化的任务。

- 收件箱不再每分钟检查一次推迟的事项，到推迟的时间点才重新读取。

- 修复：同一个任务有两处同时写记录时可能拿到同一个序号，后写的那条记录丢失。例如服务重启时，已经领出队列、还没准备好的任务偶尔回不到队列。

- 收件箱和任务页里审批的按钮文字（允许一次、始终允许、拒绝、始终拒绝）由服务按界面语言给出，两处一致。

- "Later" and "Ignore" in the inbox are now kept by the Janus service instead of only on this Mac: putting an item off, bringing it back or ignoring it elsewhere shows here without a refresh. After upgrading, items you had put off or ignored come back to "Pending" once.

- What the run page, the inbox, the delivery review and each conversation show is now worked out and worded by the Janus service; the app only draws it. The inbox and the run page's "Pending" come from one result and cannot disagree, and a future web version can show the same.

- Performance: on long runs with many events, the app no longer re-derives the whole run from the start for every batch of events; the service folds in only the new ones, and the inbox reads only the runs that changed.

- The inbox no longer checks put-off items every minute; it reads again when the next one is due.

- Fixed: two writers of one run's record could take the same sequence number, and the later record was lost. For example, a run taken off the queue but not yet set up sometimes did not go back to the queue after a restart.

- Approval buttons (Allow Once, Always Allow, Deny, Always Deny) in the inbox and on the run page are worded by the service in the app's language, the same in both places.

## 2026.11.26.13

- 修复：在 macOS 15 上打开一段较长的会话，有时停在离底部一屏左右的地方，看起来已经到底、新回复也不跟。

- 修复：Agent 工作时，跟着最新内容的会话一直上下抖动。回复逐字出现的每一帧，视图都在相差十来点的两个「底部」之间来回弹；现在落在同一处，内容变高时底边由系统钉住。

- 修复：名字恰好是 `lead` 的子任务被当成负责人：它记下的团队记忆算在负责人名下，资源库路由给它负责人的资源，它派出子任务后的工具调用被当作负责人的；应用里它的草稿、贴的图片、折叠状态和收件箱条目也和负责人共用。

- 修复：英文的任务里，协作者按验证意见返工时被要求在回复末尾写 JSON 结果（应当用工具交）。

- 修复：协作者提问时建议的选项，负责人的看板和转给你的提问卡片上都看不到。

- 修复：上下文用量显示成「2000.0k」这类写法；token 数和费用在各处的写法统一。

- 配置检查、账号登录、运行组件的安装和自动升级、资源库 MCP 服务器的准备和 GitHub 来源的检查，进度都由 Janus 服务推给应用，不再每隔一两秒轮询：结果出现得更快，开着设置页时也不再一直发请求。

- 确认招聘顾问提议的数字员工时，「由谁来做」只列出检查通过的 Agent。

- Janus 给协作者和值班的提示更精简：交结果、被唤醒这类机制只在一个地方说一次，返工、续接、回答之后的提示只说新的内容。

- 不支持 HTTP MCP 的 Agent 被派为协作者时当场失败并说明原因，不再白跑一轮后报「没有交结果」。

- 交付里 Janus 查出来的风险标明是哪个子任务的，审阅卡片按它打开对应的子任务（以前靠切文字，只认中文）。

- 内部：一轮架构治理。看板、负责人两个近 1700 行的文件按职责拆开；重复的实现收成一处（文字截断和时长、时钟 id、整文件写入、token 计数、会话加载、MCP 工具结果）；产物、看板消息种类、停滞原因等改用类型；`runs.loop_id` 只表示派出它的值班（数据版本 30）；删除没人用的 `GET /api/prices`、交付里没人读的用量行和 26 条没人用的界面翻译；补齐模块和接口文档。新的 ADR 记下由事件推导的状态迁到服务端的方向和顺序，以及负责人的交付报告仍写在回复里的理由。

- Fixed: on macOS 15, opening a long conversation sometimes stopped about a screen short of the end, as if it were there, and new replies were not followed.

- Fixed: while an agent worked, a conversation following the newest output kept jittering up and down. Each frame of a streaming reply bounced the view between two "ends" a dozen points apart; they are now the same place, and the bottom stays pinned as the content grows.

- Fixed: a subtask whose id happened to be `lead` was taken for the lead: its team-memory notes were filed as the lead's, the library router served it the lead's resources, and its tool calls after planning counted as the lead's; in the app it shared the lead's draft, pasted images, folds and inbox item.

- Fixed: in English runs, a collaborator reworking after a verification's findings was asked to end its reply with a JSON result (results are handed in with a tool).

- Fixed: the option a collaborator recommended with its question showed neither on the lead's board nor on the question card handed to you.

- Fixed: context usage read like "2000.0k"; token counts and costs are now written the same way everywhere.

- Agent checks, account logins, runtime installs and automatic updates, preparing a library MCP server and checking GitHub sources now report their progress from the Janus service instead of the app polling every second or two: results show up sooner, and an open settings page no longer keeps sending requests.

- When creating the digital employees the recruiter proposed, the agent picker lists only agents that passed their checks.

- What Janus tells collaborators and Loops is shorter: how to hand in and what wakes a Loop are said once, and follow-up prompts (rework, continuing, after an answer) say only what is new.

- A collaborator whose agent cannot reach HTTP MCP servers now fails at once with the reason, instead of working a whole turn and ending with "did not hand in a result".

- Risks Janus found in a delivery now name their subtask, which the review card opens (it used to split the text, which only worked in Chinese).

- Internal: an architecture clean-up. The board and lead modules, both near 1,700 lines, are split by job; repeated code is kept in one place (cutting text and durations, clock ids, whole-file writes, token counts, loading sessions, MCP tool results); artifacts, board post kinds and stall reasons are typed; `runs.loop_id` now only names the Loop that dispatched a run (data version 30); the unused `GET /api/prices`, the usage line nobody read in deliveries and 26 unused UI translations are gone; module and API docs are complete again. New ADRs record moving event-derived state to the service (its direction and order) and why the lead's delivery report stays in its reply.

## 2026.11.26.11

- 新增更新渠道：「设置 › 通用 › 更新」可以选「稳定版」或「测试版（RC）」，默认稳定版。日常版本发到稳定版；还在测试的功能先以测试版（例如 2026.11.27-rc.1）发出，只有选了测试版的 Janus 会更新到它，也照样收到更新的稳定版。从测试版切回稳定版不会退回旧版本，下一个稳定版发布后自动升过去。测试版的版本号在应用里标着「测试版」。

- 发布流程分渠道：稳定版只能从 main 发布；测试版从 `rc/` 分支打 `-rc.<序号>` 标签，发布为 GitHub 的 prerelease。发布前自动检查标签是否在对的地方、测试版是否比最新稳定版新、改了数据迁移的测试版是否建在最新的 main 上。

- 修复：在 macOS 15 上，滑到对话底部附近时视图会被带回上面几千点，新回复也不再跟随（2026.11.26.9 引入）。

- New update channels: Settings › General › Updates offers Stable or Release candidates (RC), Stable by default. Regular versions go to Stable; features still being tested ship first as release candidates (for example 2026.11.27-rc.1), which only a Janus following RC updates to, while it still gets newer stable versions. Switching from RC back to Stable never goes back to an older version: it moves to the next stable version once that is out. Release candidate versions are marked RC in the app.

- Releases follow the channels: stable versions only come from main; release candidates are `-rc.<n>` tags on `rc/` branches, published as GitHub prereleases. Before publishing, a check makes sure the tag is in the right place, a candidate is newer than the latest stable version, and a candidate that changes data migrations is built on the latest main.

- Fixed: on macOS 15, a conversation scrolled near its end jumped back thousands of points and stopped following new replies (introduced in 2026.11.26.9).

## 2026.11.26.9

- 修复：任务进行中切换「详细 / 摘要」时，正看着的底部没有变化，看起来按钮没反应。现在「摘要」档把进行中这一轮最新的一组调用也收成一行（例如「运行 12 条命令 · 读 3 个文件」），只露出 Agent 此刻在做的一步；「详细」档列出每一步。

- 修复：带长表格、比窗口还高的回复出现后，对话有时停在离底部几百点的地方，不再跟随新内容；机器忙时还会直接放弃跟随，只剩「回到最新」按钮。现在会话最下面几行始终画好，视图准确落到最新一行。

- Fixed: switching between Detail and Summary while a task ran changed nothing at the bottom where you were looking, so the buttons seemed not to work. Summary now folds the running turn's newest group of calls to one line too (for example "Ran 12 commands · Read 3 files") and shows only the step the agent is on; Detail lists every step.

- Fixed: after a reply taller than the window (with a long table), a conversation sometimes stopped hundreds of points short of the end and no longer followed new content; on a busy Mac it gave up following altogether, leaving only the Back to Latest button. The bottom rows of a conversation are now always laid out, and the view lands exactly on the newest one.

## 2026.11.26.8

- 修复：工作目录不是 Git 仓库时，交付的文件（例如负责人说的 `FINAL_REPORT.md`）在任务页右侧哪里都看不到；这一轮最后一个子任务被负责人取消时，交付里连子任务的回复也没有。现在右侧「产物」最上面列出「交付物」：交付的回复和这一轮改了的文档，点「查看」打开；工具栏「文档」菜单的交付物也包括它们。

- 修复：对话里在某一轮上手动展开或收起后，再切换「详细 / 摘要」看起来没反应。现在切换档位会作用于所有的轮。

- 修复：没有提议数字员工的对话（例如和研发工程师的对话）顶上也显示「提议了 0 位数字员工」和「查看并创建…」按钮。

- Fixed: when the work folder is not a Git repository, the files a run delivered (such as the `FINAL_REPORT.md` the lead named) showed nowhere on the right of the run page; when the round's last subtask had been cancelled by the lead, the delivery had no subtask reply either. The Artifacts tab on the right now lists the deliverables first: the delivered reply and the documents the round changed, each opened with View; the Documents menu lists them as deliverables too.

- Fixed: after opening or folding a turn by hand, switching between Detail and Summary seemed to do nothing. Switching now applies to every turn.

- Fixed: chats with no proposed digital employees (for example with the developer) showed "proposed 0 digital employees" with a "Review and Create…" button at the top.

## 2026.11.26.7

- 会话边做边显示：Agent 的回复逐字出现，运行中的命令直接显示输出的最后 16 行，不用等这一轮写完或命令跑完。思考也实时可见。任务记录的写法不变，回放和用量与以前一样。

- 对话改成按轮显示：每一轮先是发给 Agent 的消息，然后是 Agent 的一行，写着它做了什么（「工作了 2 分 13 秒 · 运行 3 条命令 · 改 1 个文件」），点开看工作过程；接着是全宽排版的回复和「改了 N 个文件 +42 −10」卡片，点文件看改动。「摘要」档（现在是默认）把结束的一轮收成这一行，「详细」档全部展开。工具调用写成「运行 `pytest -q`」「读 `api.rs`」，进行中的有一道扫过的光。Janus 注入的系统层仍留在对话里，每项一行，点开看全文。

- 斜杠命令更好用：↑ ↓ 选择，Tab 或 ↩ 选中，Esc 关闭；按名字、前缀、词首、包含、字母顺序和说明依次排序；只输入 `/` 时分「Agent 命令」和「Skill」两组；选中带参数的命令后，输入框里用灰字提示参数。

- 等你审批或填写的请求停在会话输入框上方，对话里留一行提示；会话的上下文用量移到输入框下方，显示成圆环。

- 用量更准：token 改为读 Agent 自己的会话记录（只读 Janus 隔离目录里的那份），一轮进行中每 20 秒更新一次，Run 页的用量不再在这一轮结束前一直是 0。

- 修复：一轮崩溃、超时或被打断时，它用掉的 token 不计入用量（以前只有 Claude Code 协作者的尝试有补救）。

- 修复：Agent 正在干活时发出的 `/compact` 这类斜杠命令会作为插话插进这一轮，Agent 只把它当成一段文字读到，命令没有执行。现在它等这一轮结束，作为单独的一轮发出。

- 修复：一个文件一次以相对路径、一次以完整路径出现时，「改了几个文件」会把它算成两个。

- Sessions show work as it happens: the agent's reply appears as it writes, and a running command shows the last 16 lines of its output, without waiting for the turn to be written down or the command to finish. Thinking shows live too. What the run records is unchanged, so replays and usage are as before.

- Conversations read in turns: the message sent to the agent, then the agent's line saying what it did ("Worked for 2 min 13 s · Ran 3 commands · Edited 1 file"), which opens to the work; then the reply at full width and an "Edited N files +42 −10" card whose files open their changes. The Summary level (now the default) folds a finished turn to that line; Detail opens everything. Tool calls read "Ran `pytest -q`", "Read `api.rs`", with a passing light while they run. What Janus injects stays in the conversation, one line each, its full text a click away.

- Slash commands are easier to use: ↑ ↓ to choose, Tab or ↩ to take one, Esc to close; ranked by the name itself, prefix, word start, anywhere, letters in order, then the description; a bare `/` lists agent commands and skills in two groups; a command that takes arguments shows them grey in the message box once picked.

- Requests waiting for your approval or input sit above the session's message box, with one line in the conversation where they were asked; the session's context usage moves under the message box as a ring.

- More accurate usage: tokens now come from the agents' own session records (only the copies in Janus's isolated folders), updated every 20 seconds while a turn runs, so a run's usage no longer stays at 0 until the turn ends.

- Fixed: tokens of a turn that crashed, timed out or was interrupted were not counted (only Claude Code collaborators' attempts had a fallback).

- Fixed: a slash command such as `/compact` sent while the agent was working was cut into its turn, where the agent read it as words and the command did not run. It now waits for the turn to end and goes as a turn of its own.

- Fixed: a file named once by its path in the project and once by its full path counted as two files in "Edited N files".

## 2026.11.26.6

- 资源库的 MCP 路由改成 magpie 的做法：数字员工只拿到 `find_tools`（按要做的事或工具名找工具，中文也能找）和 `call_tool`（按名字调用）两个工具，再加上下面的 `run_code`，资源库再大，会话里的工具也不增加。路由会介绍自己背后有哪些服务器、各做什么、有哪些工具，所以 Codex 这类开局只看服务器说明的 Agent 也知道该去用它们。

- 新增代码模式：数字员工可以用 `run_code` 写一段 JavaScript，在里面连续调用资源库的工具，只把需要的结果交回来，几次调用一步完成，用不上的结果不占上下文。脚本在单独的进程里运行，不能读写文件、联网或启动程序，有调用次数、时间和内存上限。跑通的脚本可以存成资源库里的 Skill（带 `code.js`），之后每个数字员工都能调用。「设置 › 资源库 › MCP」可以关掉代码模式，默认开。

- 修复：Janus 自己的协作、值班和团队记忆工具，服务器不介绍自己，Codex 开局只看到一个没有说明的服务器。现在每个服务器都列出它的工具、各做什么；负责人说明、协作者约定和值班说明里不再重复列出工具。

- 去掉 MCP 服务器的「每个会话单独运行」：每个服务器在一个任务里只运行一份，负责人和子任务共用，闲置 10 分钟后停止。升级时这个设置自动去掉。

- 修复：MCP 路由的一次工具调用最多等 5 分钟，而 Claude Code 和 Codex 只等 60 秒，慢的调用会让 Agent 先报超时。现在最多等 50 秒，Agent 收到的是路由的回答。

- The library's MCP router now works as magpie's does: digital employees get two tools, `find_tools` (find a tool by what you want done or by its name, Chinese queries included) and `call_tool` (run one by name), plus `run_code` below, so a session's tools don't grow with the library. The router says which servers are behind it, what each is for and what tools it has, so agents that start from a server's description, such as Codex, know to use them.

- New code mode: digital employees can use `run_code` to write JavaScript that calls the library's tools in a row and hands back only the result they need, so several calls take one step and unused results stay out of the context. Scripts run in a separate process that can't read or write files, reach the network or start programs, with limits on calls, time and memory. A script that works can be saved as a library skill (with a `code.js`) that every digital employee can call. Turn code mode off in Settings › Library › MCP; it is on by default.

- Fixed: Janus's own collaboration, Loop and team-memory tools came from servers that didn't introduce themselves, so Codex started out seeing a server with no description. Each server now lists its tools and what each does; the lead brief, collaborator rules and Loop brief no longer list them again.

- MCP servers no longer have "Run once per session": each server runs once per run, shared by the lead and subtasks, and stops after 10 idle minutes. Upgrading removes the setting.

- Fixed: one tool call through the MCP router could wait 5 minutes while Claude Code and Codex wait 60 seconds, so a slow call made the agent time out first. It now waits at most 50 seconds, and the agent gets the router's answer.

## 2026.11.26.4

- 修复：模型网关收下请求却一直不回复时，用 Claude Code 的值班、对话和任务会停在这一轮 10 分钟（Claude Code 自己的默认等待）才重试，看起来像卡住了。现在 Janus 默认让 Claude Code 等 2 分钟就重发；想要别的时长，在 Agent 的环境变量里写 `API_TIMEOUT_MS=<毫秒>`，写 `API_TIMEOUT_MS=` 则回到 Claude Code 自己的默认。

- Fixed: when a model gateway took a request and never answered, loops, chats and runs on Claude Code sat on that turn for 10 minutes (Claude Code's own default wait) before retrying, and looked stuck. Janus now has Claude Code retry after 2 minutes by default; set `API_TIMEOUT_MS=<milliseconds>` in the agent's environment for another wait, or `API_TIMEOUT_MS=` for Claude Code's own default.

## 2026.11.26.3

- 默认数字员工只留两个组：「产品研发」（PMO 和市场运营、产品经理、研发工程师、质量工程师，原来叫「产品上线」）和「对话」（老友、招聘顾问）。通用数字员工不再是默认：升级时，没有工作区在用、你也没改过的会删除；在用或改过的留下来，算作你自己的数字员工。新建工作区默认选负责人所在组里绑定了 Agent 的人。

- 去掉从文件导入数字员工：「设置 › 数字员工」的「导入…」点了没有反应，现在新建数字员工交给招聘顾问在对话里提议、你确认后创建。导出成文件仍然保留。服务不再读取你选的文件夹。

- 资源库的「推荐」按逐项评审重新整理。Skill 18 个：ego-browser 排第一（用 ego lite 浏览器带着你已登录的账号操作网站，需要先安装 ego lite），新加中文技术文档规范（Fenng）、ub-mode（Uncle Bob），Grilling 替换 Grill Me；去掉 MCP Builder、Doc Co-authoring、Brainstorming 这类要和你来回对话、协作者用不上的。MCP 8 个：Context7、DeepWiki、Exa、GitHub、Chrome DevTools、Hugging Face、Firecrawl、Tavily；去掉和 Janus 或 Agent 自带能力重复、或只服务单一厂商的。已经添加的资源不受影响。

- The default digital employees now come in two groups: 产品研发 (the PMO with marketing, product manager, developer and QA, formerly 产品上线) and 对话 (老友 and the Recruiter). The general digital worker is no longer a default: upgrading removes it if no workspace uses it and you never edited it; one in use or edited stays as your own. A new workspace starts with the people in the lead's group who have an Agent.

- Importing digital employees from files is gone: Import… in Settings › Digital Employees did nothing, and new employees now come from the Recruiter, who proposes them in a chat for you to confirm. Exporting to files stays. The service no longer reads folders you pick.

- The library's recommendations were reviewed item by item. Skills (18): ego-browser first (it works sites in the ego lite browser with the accounts you're signed in to; needs ego lite installed), Fenng's Chinese technical writing style and Uncle Bob's ub-mode added, Grilling in place of Grill Me; MCP Builder, Doc Co-authoring and Brainstorming dropped, since they need back-and-forth with you that collaborators can't have. Servers (8): Context7, DeepWiki, Exa, GitHub, Chrome DevTools, Hugging Face, Firecrawl, Tavily; those that repeat what Janus or the agents already do, or serve one vendor only, were dropped. What you already added stays.

## 2026.11.26.2

- 修复：负责人等看板消息（`janus.wait`）时，只要一分钟内没有新消息就报「The operation timed out.」，拿不到子任务的实时进展。原因是 Janus 最多等 3 分钟，而 Claude Code 和 Codex 等一次工具调用只给 60 秒。负责人因此会去翻工作目录，把协作者还没交的半成品当成已交付、提前要求返工，Run 也因每次报错多花一轮模型调用而变慢。现在每次最多等 50 秒。

- 负责人编排子任务时，工具说明提醒它：一次提交的内容太长会被模型的单次输出上限截断、整份作废，子任务多或说明长时分几次提交；工作目录里已有的资料写路径，不整段抄进说明。

- Fixed: while the lead waited for board messages (`janus.wait`), any minute without news ended in "The operation timed out." and it never saw its subtasks' live progress. Janus held the call for up to 3 minutes, while Claude Code and Codex give a tool call 60 seconds. The lead then read the working directory instead, could take a collaborator's unfinished report as delivered and ask for rework early, and every failed wait cost the run another model turn. A wait now lasts at most 50 seconds.

- When the lead orchestrates subtasks, the tool now reminds it that a submission too long for one model reply is cut off and lost whole, so many subtasks or long instructions go in over several calls, and that material already in the working directory is pointed to by its path rather than copied into the instructions.

## 2026.11.26

- 招聘顾问聊完后直接交出它设计的数字员工，不再写成 Markdown 文件：对话上方出现「招聘顾问提议了 N 位数字员工」，点「查看并创建…」逐个看指令、勾选要的人、选好由哪个 Agent 来做，点「创建」才保存；不要就点「不用了」。让它调整后再交一批，会替换还没处理的那一批。

- 数字员工编辑器多一个开关「可以在对话里提议数字员工」：打开后，和它的对话里它能交出数字员工给你确认。默认只有招聘顾问打开，升级后自动设好；导入的文件和对话里创建的人都不会带上它。

- Recruiter now hands over the digital employees it designs instead of writing Markdown files: the chat shows "Recruiter proposed N digital employees"; choose Review and Create… to read each one's instructions, tick the ones you want and pick the Agent that runs them, and they are saved only when you choose Create. No Thanks drops them. Ask it to adjust and it hands over a new set, which replaces the one you have not acted on.

- The digital employee editor has a new switch, "Can propose digital employees in a chat": with it on, that employee can hand you digital employees to confirm in its chats. Only the Recruiter has it on by default, set for you when you upgrade; imported files and employees created from a chat never carry it.

## 2026.11.25.7

- 修复：负责人交给你拍板的问题，它没等到回答就交付了，卡片却一直留在收件箱；服务重启后点卡片上的任何选项，都只提示「这个子任务已经中断」。现在负责人交付（或交付后的一轮结束）时撤回它没得到回答的提问，你想补充的话直接给负责人发消息；服务启动时也会撤回重启前留下、已经没人在等的提问、审批和表单，已经卡住的卡片升级后重启一次就会消失。值班的提问不受影响，回答照样会唤醒它。对已经不在进行的任务操作时，提示改为说明这个任务已经不在进行。

- Fixed: when the lead handed you a decision and then delivered without waiting for your answer, the card stayed in the inbox, and after a restart every option on it only said the subtask had been interrupted. Now the lead's unanswered questions are withdrawn when it delivers (or when a turn after delivery ends); to add something, message the lead. When the service starts it also withdraws questions, approvals and forms left over from before the restart that nobody waits on any more, so cards already stuck disappear after upgrading. A Loop's questions are unaffected: answering still wakes it. Acting on a run that is no longer going on now says so.

## 2026.11.25.6

- 数字员工可以分组：编辑时填一个分组或从已有的里选，「设置 › 数字员工」、新建对话页和工作区编辑器都按组列出，「未分组」排最后。每组标题右边的菜单可以整组改用一个 Agent、改组名、导出成文件；新建或编辑工作区时可以「按分组选…」，一次选好这组的人和负责人。分组只用来管理，负责人和任何会话都看不到。已有的默认数字员工自动归组：PMO 和 4 个专职角色在「产品上线」，通用数字员工在「通用」，老友在「对话」，你自己建的不分组。

- 用文件导入导出数字员工：一位数字员工就是一个 Markdown 文件，开头写名字、职责、分组，后面是指令，旁边同名的 PNG 是头像；Claude Code 的 subagent 文件也能直接导入。「设置 › 数字员工 › 导入…」选一个文件夹或文件，逐个列出、可以展开看指令，勾选并给这一批选一个 Agent 后才保存。已有同名的默认不勾选，导入永远不覆盖已有的人。

- 新的默认数字员工「招聘顾问」：在对话里问清你的行业和要做的事，为你设计一组数字员工，写成文件放进对话目录；每轮结束时对话上方提示「导入数字员工…」，一键打开导入表单。入口在「设置 › 数字员工」标题栏的「找招聘顾问…」和新建数字员工表单的顶部。升级后自动加上它。

- 修复：资源库读取 Skill 的元数据时，双引号里的转义（`\"`、`\n`）和单引号里的 `''` 原样留在了名字和描述里，现在按 YAML 的写法读出。

- Digital employees can be grouped: type a group when editing one or pick an existing group. Settings › Digital Employees, the new-chat page and the workspace editor list them by group, with "No Group" last. Each group's menu moves the whole group to one agent, renames it or exports it as files; making or editing a workspace offers "Choose by Group…" to take a group's people and lead at once. Groups are only for managing people: no lead or session ever sees them. The default employees you already have are grouped for you: the PMO and the four specialists in 产品上线, the general digital worker in 通用 and 老友 in 对话; your own start in no group.

- Import and export digital employees as files: each one is a Markdown file with its name, duty and group at the top and its instructions below, and a PNG of the same name is its picture; Claude Code subagent files import as they are. Settings › Digital Employees › Import… reads a folder or a file and lists every employee in it, with its instructions to read; nothing is saved until you tick them and choose an agent for the batch. Those whose name is taken start unticked, and importing never replaces anyone.

- A new default digital employee, the Recruiter: in a chat it asks about your trade and the work, designs a set of digital employees for it and writes them as files into the chat's folder; when a turn ends the chat offers "Import Digital Employees…", which opens the import sheet on them. Start it from "Ask the Recruiter…" in Settings › Digital Employees or from the top of the new-employee form. Upgrading adds it.

- Fixed: escapes in double-quoted values (`\"`, `\n`) and `''` in single-quoted ones stayed in a skill's name and description as written; they are now read the way YAML means them.

## 2026.11.25.5

- Agent 的协作工具从 23 个减到 15 个，每个都按实际使用逐个审过，重复或几乎不用的合并或删掉。负责人：`team` 和 `task_detail` 合成 `janus.board`（不传子任务看全队，传了看那一个的全部信息），`accept` 并进 `amend`（对没通过验收核对的子任务，修订就是接受它的结果）。协作者：`peers` 改叫 `janus.board`，`request_split` 成了 `janus.ask` 的可选拆分提议，`claim` 删掉，要改负责范围以外的文件就问负责人。

- 值班的工具只剩 `dispatch`、`ask_user` 和 `next_wake`：用派出过的 key 再派一次，任务还在进行时就把新情况转告它的负责人，已经结束的告诉值班结果，不再需要 `note_dispatch`；每次醒来的提示列出它派出、还在进行的任务，不再需要 `dispatches`；`save_state` 删掉，值班一直在同一个会话里，重要的事记进团队记忆。

- 值班的名字由你来起：新建和编辑值班的表单多了「名字」，不填就用提示的第一行，不再让值班第一次开工时自己起名。

- 修复：负责人能用 `amend` 改写独立验证子任务的结论。现在验证子任务的判定和结论都不能修订，验证没通过只能返工后重新验证，或者取消。

- Agents' collaboration tools go from 23 to 15: each was reviewed against how it is actually used, and the ones that repeated another or were hardly used are merged or removed. For the lead, `team` and `task_detail` become `janus.board` (the whole team without a subtask, everything about one with it), and `accept` goes into `amend` (amending a subtask that failed its acceptance check accepts its result). For collaborators, `peers` is now `janus.board`, `request_split` is an optional split proposal on `janus.ask`, and `claim` is gone: to change a file outside its scope, a collaborator asks the lead.

- A Loop's tools are down to `dispatch`, `ask_user` and `next_wake`. Dispatching a key again passes the news to that run's lead while it works, and tells the Loop what it came to once it has ended, so `note_dispatch` is gone; each wake's prompt lists the runs it dispatched that are still at work, so `dispatches` is gone; and `save_state` is gone, since a Loop stays in one session and keeps what matters in the team memory.

- You name your Loops: the form for making or editing a Loop has a "Name" field, and the first line of the prompt stands in when it is left empty. A Loop no longer names itself on its first wake.

- Fixed: the lead could rewrite an independent verification's conclusion with `amend`. A verification's verdict and conclusion can no longer be amended; a failed verification is settled only by rework and verifying again, or by cancelling.

## 2026.11.25.4

- 协作者用工具交结果和提问：做完用 `janus.submit` 交结果，需要负责人决定时用 `janus.ask` 提问，不再在回复末尾写一段 JSON。交结果时 Janus 当场核对：漏了标准、没有证据、证据方法或判定不合法，直接退回让它改，不用等一轮结束再发修复提示；写了没达到的标准，会提醒它可以修好再交一次。一轮结束还没交的，提醒一次。

- 负责人、协作者和值班的说明按做事的顺序重写：负责人是派活、派出之后、交付、谁来做决定，协作者是工作方式、需要决定时、完成时，值班是每次醒来、派出之后、谁来做决定。每条规则只说一次，篇幅短了一半左右。各有一节「协作工具」，一个工具一行说明它做什么，Agent 开局就知道有哪些工具，用到时再看工具自己的说明。

- 交付后负责人在新会话里继续对话时，拿到的是完整的负责人说明和协作工具，再加上目标、上次交付和最近的对话，不会因为说明缺了一半而不知道怎么派活。中断恢复、合并冲突的交还和团队记忆整理的说明也按同样的风格整理。

- 看板消息统一成一种写法（标签、子任务和标题、谁、发生了什么），去掉每条都重复的「接受、返工、取消」菜单和「不要自己接手」，判定和状态按任务的语言显示，Janus 自己发的通知标成「[Janus]」，不再冒用负责人的口吻。`task_detail`、`peers` 和各工具的返回更短。

- 修复：id 恰好叫 `lead` 的子任务会被看板当成负责人，拿到负责人的工具和令牌。看板现在按地址里的席位（负责人或子任务）分辨，不再看 id。

- 修复：负责人说明里的 worktree 一段把分支写成「用户的用户所在的分支 main上」。

- Collaborators hand in results and ask questions with tools: `janus.submit` hands in the result and `janus.ask` asks the lead, instead of a JSON block at the end of the reply. Janus checks a result as it is handed in: a missing criterion, missing evidence, or an evidence method or verdict that does not exist goes straight back to be fixed, instead of costing another round; a criterion reported unmet gets one reminder that it may be fixed and handed in again. A turn that ends with nothing handed in is reminded once.

- The lead's, collaborators' and Loops' instructions are rewritten in the order the work goes: for the lead, handing out work, after handing out, delivery and decisions; for collaborators, how they work, when they need a decision and when they finish; for a Loop, each wake, after dispatching and decisions. Each rule is said once, and they are about half as long. Each has a "collaboration tools" section with one line per tool, so the agent knows its tools from the start and reads a tool's own description when it needs it.

- A lead that goes on after delivery in a new session gets its full instructions and tools again, followed by the goal, the last delivery and the recent conversation, so it still knows how to hand out work. Resuming, the hand-back of a merge conflict and the team-memory consolidation follow the same style.

- Board messages share one shape (tag, subtask and title, who, what happened); the accept/rework/cancel menu and "do not take over" repeated in every message are gone, verdicts and statuses read in the run's language, and Janus's own notices are marked "[Janus]" instead of speaking in the lead's voice. `task_detail`, `peers` and the tool returns are shorter.

- Fixed: a subtask whose id was `lead` was taken for the lead by the board and got the lead's tools and token. The board now tells them apart by the seat in the address, not by the id.

- Fixed: the worktree paragraph of the lead's instructions read 「用户的用户所在的分支 main上」 in Chinese.

## 2026.11.25.3

- Janus 写给 Agent 的说明、提示、看板消息和工具说明跟着应用的语言：界面是中文就用中文，是英文就用英文，不再同一个会话里中英混着来。换语言后新建的任务、对话和值班用新语言，进行中的不变；以前的任务按中文继续。

- 数字员工不再只能写代码：Janus 只告诉 Agent 怎样协作（看板、派活、回报结果、提问、交付），怎样做事、怎样核对写在数字员工自己的指令里。写一个律师、编辑或分析师，它就按自己的指令做事，不会被要求「跑测试、读代码」。默认的 PMO、通用数字员工、研发工程师和质量工程师接过了原来的核对要求，你没改过的会自动更新。

- 看板工具、值班和团队记忆的用法只写在工具自己的说明里，负责人和协作者的说明不再重复一遍，MCP 服务器也不再另附说明；资源库的 Skill 由 Agent 按自己的方式加载 `janus-skills`，会话说明里不再写它的位置。注入的说明更短，工具说明补上了原来只写在说明里的限制，例如没通过的独立验证不能直接接受。

- What Janus tells agents (instructions, prompts, board messages, tool descriptions) follows the app's language: Chinese when the app is in Chinese, English when it is in English, instead of mixing both in one session. After you switch, new tasks, chats and Loops use the new language; running ones keep theirs, and earlier tasks continue in Chinese.

- Digital employees are no longer coding-only: Janus tells agents only how to work together (the board, assigning work, reporting results, questions, delivery), and how to do and check the work lives in each digital employee's own instructions. A lawyer, editor or analyst you set up works by its instructions instead of being told to run tests and read code. The default PMO, generalist, developer and QA took over the checking rules; the ones you have not edited update on their own.

- How to use the board, Loop and team-memory tools is written only in each tool's own description: the lead's and collaborators' instructions no longer repeat it, and the MCP servers add no instructions of their own. Library skills reach agents through `janus-skills`, which they load their own way; sessions are no longer told where it is. The injected instructions are shorter, and the tool descriptions now carry the limits that used to be only in them, such as a failed independent verification not being accepted as is.

## 2026.11.25.2

- 值班的会话标出每次开工的起止：开工处一条分隔线写第几次、几点、为什么开工（按时间表、它约的时间到了、你让它开工、你回答了它的问题、派出的任务结束了），收工处一行写几点收工、用了多久、下次几点开工（它自己约的标「它约的」）；没能开工时写时刻和原因。值班会话开头不再有一条空的「目标」分隔线。

- 新建工作区选择文件夹时可以新建文件夹。

- 打开文件夹面板、菜单里的标准项这些 macOS 画的部分，跟着 Janus 里选的语言，不再和 Janus 的文字一半中文一半英文。macOS 只在启动时读这一项，所以改了语言后要重新打开 Janus 才换，设置里会提示。

- A Loop's session marks where each wake starts and ends: a divider says which wake, when and why (on schedule, at the time it asked for, you woke it, you answered its question, a run it dispatched ended), and a line says when it ended, how long it took and when it wakes next (marked when it asked for that time itself); a wake that could not start shows its time and reason. A Loop's session no longer opens with an empty Goal divider.

- The folder picker for a new workspace can create a new folder.

- What macOS draws for Janus, such as the folder picker and the standard menu items, follows the language chosen in Janus, instead of mixing Chinese and English with Janus's own words. macOS reads it only at launch, so it switches after you reopen Janus; Settings says so.

## 2026.11.25

- 服务重启后，进行中的任务自动从中断处继续，不再停在「已中断」等你点继续：应用更新、退出后重开、意外退出都一样，值班派出的任务也不会因此停下。接着做的任务比排队的新任务先拿回位置。重启前你暂停的任务，以及上次自动继续后什么都没做又被打断的任务，会等你决定。退出和更新的确认框写明任务会自动接着做。

- 子任务因为 Agent 进程退出、服务商报错或连接中断失败时，等 30 秒后回到原来的会话继续，告诉它上次为什么中断，不再新开会话、从头做一遍；原会话快满（超过 75%）或加载不了时才新开。原来只等 3 秒，常常撞上同一次故障。

- 负责人的会话在目标完成前出错时，不再让整个任务失败：等同样的 30 秒后回到它自己的会话，告诉它会话为什么断了、协作者一直在继续、看板现在的状况，接着推进目标；重开后什么都没做又断开，才判定任务失败。负责人会话页的「恢复会话」改为「从中断处接着推进目标」。

- 任务页的用量多了一行「子任务」：子任务花的时间按执行、验证、返工拆开，例如「42 分：执行 20 分 · 验证 15 分 · 返工 7 分」，交付的用量摘要里也有。负责人在看板上能看到每个完成的子任务用了多久、会话上下文占用多少。

- 减少重复验证：执行者交结果时，Janus 记下结果所对应的文件状态（只读，不往仓库写东西）。独立验证开始时会告诉验证者，文件在执行者提交之后有没有变：没变就引用执行者的证据，只补跑缺的部分；变了会列出变了哪些文件。负责人在看板上能看到验证核对的是不是同一批文件。

- 负责人和协作者的说明，以及默认的质量工程师、PMO、产品经理的指令，加上了按规模和风险选流程的要求：互不依赖的子任务同时做，小改动一个人做加至多一次检查，文档和研究只评审一轮，整套测试这类重的检查在做完时跑一次，复验只看上一轮的问题。你没改过的默认指令会自动换成新版。

- 设置 › 资源库重新设计：每个来源是一张卡片，组的箭头在标题前，组里的 Skill 用树形线挂在下面、自己的箭头在行尾，两级一眼能分开；GitHub 来源的「再导入」放在组里最后一项，地址和删除来源放在卡片底部。MCP 标签不再套一层组，一张卡片里一个服务器一行，图标表示命令启动还是由 Janus 连接。

- 用量账本中，被重启打断、没有结束记录的尝试，用时算到同一个子任务下一次尝试开始的时刻，不再记为 0。

- Runs at work continue on their own after the service restarts, instead of stopping at Interrupted until you continue them: after an app update, quitting and reopening, or a crash alike, so the runs a Loop dispatched no longer stop there either. A continuing run takes its slot back before newer queued runs start. A run you paused before the restart, and one that was cut off again before doing anything after it last continued on its own, wait for you. The quit and update confirmations say runs pick up on their own.

- When a subtask fails because its agent exited, the provider returned an error or the connection dropped, it goes back into its own session after 30 seconds and is told why it stopped, instead of starting over in a new session; only a session that is nearly full (over 75%) or cannot be loaded starts anew. The wait used to be 3 seconds and often ran into the same outage.

- A lead whose session breaks off before the goal is done no longer fails the whole run: after the same 30 seconds it goes back into its own session, told why it broke off, that the collaborators kept working and where the board stands, and carries on. Only when it breaks off again without having done anything does the run fail. The lead's session page labels this Continuing the Goal Where It Stopped.

- The run's usage card has a Subtasks row: the subtasks' time split into work, verification and rework, for example "42 min: work 20 min · verification 15 min · rework 7 min", which the delivery's usage line shows too. The lead sees on the board how long each finished subtask took and how full its session got.

- Less repeated verification: when a subtask hands in its result, Janus records the files it was made on (read only, nothing is written to the repository). An independent verification is told whether those files changed since: if not, it cites the implementer's evidence and runs only what is missing; if so, it is told which files changed. The lead sees on the board whether a verification checked the same files.

- The lead's and collaborators' instructions, and the default QA engineer, PMO and product manager, now match the process to the size and risk of the work: independent subtasks run side by side, a small change takes one person and at most one check, documents and research are reviewed once, heavy checks such as a whole test suite run once on the finished work, and a re-check looks only at the last round's findings. Default instructions you have not edited are updated automatically.

- Redesigned Settings › Library: each source is a card with its arrow before the title and its skills hung under it on a tree line, each with its own arrow at the row's end, so the two levels read apart; a GitHub source's Import More is the group's last item, and its URL and Remove Source sit at the card's foot. The MCP tab drops the extra group: one card, a server a line, with an icon for whether it is started by a command or connected by Janus.

- In the usage ledger, an attempt a restart cut off with no end of its own now runs until the next attempt at its subtask starts, instead of counting as 0.

## 2026.11.24.5

这一版的应用和服务与 2026.11.24.4 相同，变化都在仓库和发布流程：

- 中英文 README 重写：开头说明 Janus 是什么、适合谁，配上真实应用的界面截图（收件箱、交付、会话、工作区，浅色和深色各一套），再讲亮点、概念和快速开始。

- 新增 `just screenshots`：在真实应用里放好演示数据，重拍 `docs/assets/screenshots/` 里的中英文、浅色和深色截图。

- GitHub 托管的 macOS 机器 5 分钟内没排到时，CI 和发布改由维护者本机的运行器接手，不再因为排不到机器而失败；本机运行器只接推送到 `main` 和打 tag 的任务，外部贡献者的工作流一律要先审批。

- 新增研究快照：2026-11-24 的 MCP 扩展进展（Skills over MCP、Tasks、Elicitation）。

The app and the server in this version are the same as in 2026.11.24.4; the changes are in the repository and the release process:

- Rewrote the English and Chinese READMEs: they open with what Janus is and who it is for, show screenshots of the real app (inbox, delivery, session and workspace, in light and dark), then the highlights, concepts and quick start.

- Added `just screenshots`, which stages demo data in the real app and retakes the English and Chinese, light and dark screenshots in `docs/assets/screenshots/`.

- When no GitHub-hosted macOS machine is free within 5 minutes, CI and releases now run on the maintainer's own runner instead of failing for want of a machine; that runner only takes jobs from pushes to `main` and tags, and workflows from outside contributors always need approval first.

- Added a research snapshot on the MCP extensions of 2026-11-24 (Skills over MCP, Tasks, Elicitation).

## 2026.11.24.4

- 修复服务重启后「从中断处继续」时负责人像失忆一样从头再来：负责人现在接回自己原来的会话，之前做过的、读过的、你中途补充的都还在，不再重发一遍目标；它会收到一条说明，列出重启那一刻每个子任务的状况（哪些已完成、哪些是它发回返工的以及它当时的说明、哪些正在执行并接回自己的会话继续），以及这期间你留给它的消息。负责人会话页把这条显示为「恢复会话 · 编排器重启后接着推进目标」。Agent 不能加载原会话时才新开，新会话的说明写明这是新会话，并带上同样的看板状况和最近的对话。

- 修复负责人让子任务「回到原会话返工」时，原会话上下文已经超过 75%，Janus 悄悄换成新会话、却回复「在原会话中重新执行」，执行者从零重读：现在这种情况当场告诉负责人，请它改用新会话并写清这一轮要知道的上下文。其他原因没能回到原会话时，看板上这次「开始」会写明原因。

- 自动更新只在没有任务在跑时重开换上：应用每次都直接问服务现在有没有 Run 在干活，不再看可能滞后的列表，交付后负责人正在做的一轮也算在内；修复一个 Run 自己发布了新版本、随即被自动更新打断、停在交付前的问题。有任务在跑时手动点「现在更新」「更新到…」「重试更新」会先确认。

- Fixed the lead starting over as if it remembered nothing after Continue from Interruption: it now goes back into its own session, keeping what it did, what it read and what you added along the way, and is not given the goal again. It gets a note listing where each subtask stood when Janus stopped (done, sent back for rework with its note, or at work and continuing in its own session) and the messages you left meanwhile; the lead's session page shows it as Session Restored · Continuing the Goal After a Restart. Only when the agent cannot load the old session does a new one start, told that it is new, with the same board and the recent conversation.

- Fixed a rework the lead sent back "in the original session" silently starting in a new one when that session was over 75% full, while Janus answered that it would continue there: the lead is now told on the spot and asked to use a new session and write down the context it needs. When a session cannot be continued for another reason, the board says so where the attempt starts.

- Automatic updates reopen Janus only when no run is at work: the app asks the server each time instead of reading lists that may lag, and a lead working on a turn after delivery counts too. This fixes a run that published a release being interrupted by the automatic update before it delivered. Updating by hand (Update Now, Update to…, Retry Update) while runs are at work asks first.

## 2026.11.24.3

- Agent 的运行组件（Claude Code 和 Codex 的 ACP 适配器）改为由 Janus 自动检查并升级：服务启动后和之后每 6 小时查询一次，发现新版本就在后台安装并切换，不再需要「检查更新」和「升级」按钮；旧版本保留，正在运行的会话不受影响。

- Agent 卡片上的运行组件一行只保留当前版本和灰色的「切回历史版本」菜单，只有一个已装版本时不显示入口；去掉「最新版本」「检查时间」「有新版本」和侧栏的适配器更新提醒，自动更新完成不弹提示，设置页开着时最多显示 10 分钟「已自动更新」。

- 切回历史版本即固定：固定后不再自动升级，服务重启后保持；菜单里的「恢复自动更新」解除固定，最新版已经装过时直接切回，不重新下载。升级失败只在行内轻量显示「更新没成功」，可以查看原因、最近步骤、重试或打开完整日志；界面不出现 npm、包名等内部词，原来的「ACP 适配器」改为「运行组件」。

- Agent runtimes (the ACP adapters for Claude Code and Codex) now check for and install updates on their own: Janus asks for the newest version after it starts and every 6 hours, installs a newer one in the background and switches to it, so Check for Updates and Upgrade are gone; the previous version is kept and sessions already running are unaffected.

- The runtime line on each Agent card keeps only the current version and a muted Older Versions menu, hidden when only one version is installed; the latest version, check time, "update available" and the sidebar adapter reminder are gone, a finished automatic update shows no toast and at most ten minutes of Auto-Updated while the settings page is open.

- Switching to an older version pins it: it no longer auto-updates and survives a restart; Resume Auto-Updates in the menu clears the pin and goes back to the newest installed version without downloading it again. A failed update shows only a quiet "Update Didn't Finish" on the line, with the reason, recent steps, a retry and the full log; the interface no longer uses npm, package names or "ACP adapter", and the line says Runtime.

## 2026.11.24.2

- 修复服务重启或应用自动更新之后，已经交付的任务在应用里没有「验收」按钮，标题栏还写着只读：服务端一直能按记录验收，现在交付卡片照常给出「验收」和「让负责人改…」；只有已经停止、又不在服务里的任务才标「只读 · 这个任务已停止」。

- 用量账本只在服务端算一份：应用改为读服务端算好的结果（回放时按回放的位置读），提醒和阈值不再两边各写一份。提醒按界面语言写成文字，英文界面不再出现中文的提醒。

- 修复资源库从 GitHub 来源拉取时，会继承 Janus 启动环境里的 `GIT_DIR` 这类变量（例如从 git hook 或编辑器的终端启动 Janus 时），可能拉到别处：现在和其他 git 调用一样，先清掉这些变量。

- 用户操作和设置的请求按固定的结构读取：不认识的操作、类型不对的字段（例如 `allow` 不是布尔值、`via` 不是 `mode` 或 `config`）在执行前就返回 400 并说明哪里不对，不再当作空值处理。

- 内部整理（数据版本 23）：Run 快照里成员的字段按意思改名（Agent 连接是 `connection`，原来叫 `runtime`），升级时自动改写；事件类型、设置的种类、用户操作、交付的合并状态都改成枚举，Run 的各种类型（目标、对话、值班、整理团队记忆）的差异集中在一处，`janus` 服务的工具按调用者登记；删除读取旧数据的兜底分支和没有用到的代码。

- Fixed delivered runs losing their "验收" button after the service restarted or the app updated itself, with the title saying read-only: the server could always accept them from their record, and the delivery card now offers "验收" and "让负责人改…" as usual. Only a stopped run the service no longer holds is marked "Read-only · This run was stopped".

- The usage ledger is computed once, on the server: the app reads the server's result (at the replayed position when replaying), so the reminders and their thresholds are no longer kept on both sides. Reminders are worded in the app's language, so the English interface no longer shows them in Chinese.

- Fixed fetching a library Git source inheriting variables such as `GIT_DIR` from where Janus was started (a git hook, an editor's terminal), which could fetch somewhere else: like every other git call, it now drops them first.

- Actions on a run and settings are read as fixed structures: an unknown action or a field of the wrong type (`allow` not a boolean, `via` neither `mode` nor `config`) is refused with 400 saying what is wrong before anything happens, instead of being read as empty.

- Internal cleanup (data version 23): run snapshot members name their fields by what they hold (the agent connection is `connection`, formerly `runtime`), rewritten on upgrade; event kinds, setting kinds, run actions and delivery merge states are enums; what differs between goal runs, chats, Loops and team memory consolidations is kept in one place, and the `janus` server's tools are registered by caller; fallbacks for data from earlier versions and code nothing used are gone.

## 2026.11.24

- 修复 Agent 回复里列多、内容长的表格把消息撑坏：第一列占满整行，其余列被挤出窗口，行被撑得很高，下面的「这一轮已结束，等待你的消息」叠在回复最后一段上。现在表格总在消息宽度之内，放不下时各列按内容多少分宽度，格子里换行。

- 修复收到一条带表格的长回复后，会话一片空白，或停在底部却仍显示「回到最新」：回到最新现在直接滚到最后一条消息，而不是按估算的内容高度滚动。

- Fixed wide tables in agent replies breaking the message: the first column took the whole width, the others were pushed out of the window, rows grew very tall, and "这一轮已结束，等待你的消息" below was drawn over the reply's last paragraph. Tables now stay within the message; when they do not fit, columns share the width by how much they hold and their cells wrap.

- Fixed the conversation going blank after a long reply with a table, or showing "回到最新" while already at the bottom: going to the newest now scrolls to the last message itself instead of to an estimated content height.

## 2026.11.23.11

- 交付卡片一眼能看完：最上面是负责人的一句话结论，下面一行数字（子任务完成数、验收标准达到数、证据是运行得到的、看出来的还是只是说法、改了几个文件），然后是「需要你看的」：先是负责人留给你的问题，再是 Janus 查出来的事（没通过的标准、结果和目录对不上、没有独立验证、负责人自己改的文件），每条标明来源。接着是改了什么和验收按钮，子任务、证据和负责人的完整报告折叠在下面。证据默认显示两行，点「全文」展开；子任务自己报告的风险只在它那一行标出条数，不再把行撑开。负责人交付时按「结论」和「需要你决定」两个标题写报告。

- 交付之后接着让负责人改，现在是新的一轮：负责人在处理时，交付卡片收成一行写明它在做什么，不再给验收按钮；改完再次交付时，卡片引用你的要求，只列这一轮的子任务和改的文件，之前的交付折叠起来。只是问一句、没改东西时，原来的交付原样恢复。收件箱每次交付一条，忽略上一次不会挡住下一次；合并没成时显示「结果没进你的分支」，按钮写它真正做的事（「让负责人再解决」或「处理好了，合并并验收」）。

- 修复交付总结开头混着负责人边做边说的话，以及在 2000 字处截断、把结论切掉：现在只取负责人最后一条回复，整篇保留，长文在应用里折叠。

- 修复同一批风险在交付里出现两次：运行级的风险只放 Janus 查出来的，子任务自己报告的风险只留在它自己的记录里。

- 修复服务重启后重新打开的对话里打断负责人，改了一半的文件会被直接交付并合并进你的分支：现在和原会话一样，等你选「让它接着做」或「按现在的样子交付」。

- 修复不是 Git 目录的任务交付后，负责人按你的要求改了文件却不会再次交付，卡片一直停在旧的那一版。

- 交付过的任务不能再「停止」：结果已经在你的分支或目录里，停止撤不回它，以前只会把任务记成已取消。要停下负责人这一轮就打断它，不想要这个结果就让负责人回退。

- 工作区页以提目标为主：目标输入框占满宽度、紧接在名称下面，打开页面时键盘就在里面，「交给负责人」放进了输入框的底栏。名称下面是目录和团队；右边是「共享资料」和「团队记忆」两块按钮，分别是蓝色和青色，写着有没有内容、怎样交给 Agent，点开看内容。待处理和任务记录在左，值班单独一栏在右：每个值班一行，出错的排最前，然后是干活中、按下次开工的时间，已暂停的在最后，多于 4 个时可以展开。

- 收件箱每一行只有一个带字的按钮（「去处理」或「详情」）；「稍后」和「忽略」改成灰色的时钟和划掉的眼睛，悬停有说明，各行上下对齐。

- 应用每 5 分钟检查一次新版本（原来是 6 小时），打开自动更新时，新版本发布几分钟内就能装上。

- 修复本地打包的 Janus.app 第一次在测试之外打开就把自己换成最新的发布：只有发布版本带更新来源；测试驱动的应用也不再检查、下载或替换自己，打包版的端到端测试不会再被自动更新打断。

- 端到端测试按条目点收件箱里的就地回答，不再因为并行的场景改变收件箱的顺序而偶尔点错、超时；别的场景开着表单时，按键仍按到对话的输入框里，不再偶尔丢掉换行或没发出消息；值班场景按原因找每一次开工，测试跑过整点、值班被时间表多叫醒一次时不再超时。

- The delivery card now reads at a glance: the lead's one-line conclusion on top, one line of numbers (subtasks done, criteria met, whether the evidence was run, read or only said, files changed), then To Look At: the lead's questions for you first, then what Janus found (unmet criteria, results that differ from the folder, missing independent verification, files the lead changed itself), each marked with its source. What changed and the Accept button follow; subtasks, evidence and the lead's full report are folded below. Evidence shows two lines until you click Show All, and a subtask's self-reported risks are counted on its row instead of opening it. The lead now writes its report under a Conclusion heading and a Needs Your Decision heading.

- Asking the lead for more after a delivery is now a new round: while the lead works, the delivery folds to one line saying what it is doing and offers no Accept; when it delivers again, the card quotes what you asked and lists only this round's subtasks and files, with earlier deliveries folded. A question that changes nothing brings the same delivery back. The inbox has one entry per delivery, so ignoring one does not hide the next; when the merge did not happen it says the result is not on your branch, and the button says what it really does (Let the Lead Resolve It Again, or Cleared, Merge and Accept).

- Fixed the delivery summary starting with the lead's running commentary and being cut at 2,000 characters, which could drop the conclusion: it now takes the lead's last reply, whole, and the app folds long ones.

- Fixed the same risks appearing twice in a delivery: run-level risks are only what Janus found, and each subtask's own risks stay with that subtask.

- Fixed interrupting the lead in a conversation reopened after a restart delivering, and merging into your branch, files it had half changed: as in the original session, it now waits for you to let it go on or deliver it as it is.

- Fixed a run outside Git not being delivered again when the lead changed files at your request after a delivery, which left the card on the old version.

- A run that has delivered can no longer be stopped: its result is already on your branch or in your folder, and stopping only marked the run cancelled. Interrupt the lead's turn to stop it, or ask the lead to revert what you do not want.

- The workspace page is now about the goal: the goal box spans the page right under the name, has the keyboard as the page opens, and holds Send to Lead in its own bar. The folder and the team are under the name; on the right, Shared Context and Team Memory are two tiles, blue and cyan, saying whether they hold anything and how agents get it, and open on a click. What waits and the task records are on the left, the Loops in a column of their own on the right: one row each, a failed one first, then those working, then by when they wake next, the paused last, with more than four behind Show All.

- Each inbox row has one worded button (Open Request or Details); Later and Ignore are now a gray clock and a struck-through eye with their help, lined up on every row.

- The app checks for a new version every five minutes instead of every six hours, so with automatic updates on, a release arrives within minutes.

- Fixed a locally built Janus.app replacing itself with the latest release the first time it ran outside a test: only released builds carry the update source, and an app under test no longer checks, downloads or swaps itself, so automatic updates no longer cut the packaged end-to-end tests short.

- End-to-end tests click an inbox entry's quick answer by the entry itself, so parallel scenarios reordering the inbox no longer make them click the wrong one and time out now and then; a key pressed while another scenario has a sheet open still reaches the conversation's box, so a new line or a message is no longer lost now and then; and the Loop scenario finds each wake by its reason, so a test running across the hour, when the schedule wakes the Loop once more, no longer times out.

## 2026.11.23.10

- 折叠行更好认、更好点：以前只有标题前那个小三角能点，很难点中，也不像按钮。现在箭头放在一个浅灰小底板上，展开时转向下；整行标题都能点，鼠标移上去整行高亮。收件箱的「稍后处理」「进行中」、对话里的思考和工具调用、执行轨迹、系统规则、高级设置，以及计划、资源库、用量明细、逐条验收的展开都统一成这样。

- Fold rows are easier to spot and to click: only the small triangle before the title used to respond, which was hard to hit and did not look like a button. The chevron now sits on a small gray plate and turns down when open; the whole title row toggles and lights up under the pointer. The inbox's Later and Working sections, thoughts and tool calls in conversations, the execution trace, system rules and advanced settings, as well as the plan, the library, usage details and per-task acceptance, all work this way now.

## 2026.11.23.9

- 修复任务交付后收件箱出现两条：负责人交付时它的这一轮也结束了，以前除了「已交付，等你验收」还会多一条「这一轮结束，等你回话」，指向同一个任务。现在只剩「等你验收」一条，任务页的「待处理」也一样。

- Fixed a delivered run showing up twice in the inbox: a delivery also ends the lead's turn, so besides "Delivery awaits your review" there was a "finished its turn and is waiting for you" item for the same run. Only the review item is left now, on the run page's pending list too.

## 2026.11.23.8

- 收件箱的每一项都可以「忽略」：不再提醒，从收件箱和侧栏的数量里去掉，不回答任何请求，任务本身不变（等验收的仍是已交付，在任务记录和任务页还能处理）。以前只能点进任务去处理或验收，只有已中断和失败的任务能「标记已处理」，现在统一叫「忽略」。审批、表单这类让 Agent 停着的事项也能忽略，悬停提示会写明对方会一直等着。升级后，以前标记过已处理、仍在等你的条目会重新出现一次。

- Every inbox item can now be ignored: it stops reminding you and leaves the inbox and the sidebar counts, without answering anything or changing the run (a delivery waiting for acceptance stays delivered and can still be handled from history or the run page). Before, you had to open the run to handle or accept it, and only stopped runs could be marked as handled; that is now Ignore too. Approvals, forms and other items that keep an agent waiting can be ignored as well, and their tooltip says the agent keeps waiting. After the update, items you had marked as handled that still wait on you show up once more.

## 2026.11.23.7

- 自动更新：「设置 › 通用 › 更新」新增「自动更新」开关，默认打开。打开时，Janus 一发现新版本就在后台下载并校验（和手动更新一样只下载有变化的部分、核对 SHA-256、要求和当前版本同一个签名者），然后等没有任务、对话和值班在进行时（每 30 秒看一次，连续两次都空闲）自动重开换上新版本。等待期间侧栏显示「Janus X 已下载，空闲时更新」，更新一节可以点「现在更新」立即换上。关掉开关后和以前一样，只提醒有新版本，由你点更新。

- Automatic updates: Settings › General › Updates has a new Automatic Updates switch, on by default. With it on, Janus downloads and verifies a new version in the background as soon as it finds one (as a manual update does: only the parts that changed, checked against their SHA-256 and required to come from the same signer as the running version), then reopens on the new version once no run, conversation or Loop is working (checked every 30 seconds, idle twice in a row). While it waits, the sidebar says the version is downloaded and will be installed when idle, and Update Now in the updates section installs it at once. With the switch off, Janus only tells you about new versions and you choose when to update, as before.

## 2026.11.23.6

- 结束 Agent 会话和资源库 MCP 服务器时，改为直接向它们的进程组发信号，不再调用 `kill` 命令。在 Linux 上（Debian 的 `kill`），原来的命令会把信号发给所有能发到的进程；macOS 不受影响，这次是在把测试挪到 Linux 时发现的。
- 发布和 CI 提速：发布时不再重复跑 CI 已经跑过的测试，改为打包和 CI 同时进行、CI 通过后才发布；打包时服务和应用同时编译；CI 的应用只编译一次，编排器的测试改在 Linux 上跑，不再排队等 macOS 运行器。

- Ending an agent's session or a library MCP server now signals its process group directly instead of running the `kill` command. On Linux (Debian's `kill`) the old command sent the signal to every process it could reach; macOS was not affected. It came up while moving the tests to Linux.
- Faster releases and CI: a release no longer reruns the tests CI already ran; it packages while CI tests the same commit and publishes once CI passes. Packaging builds the server and the app side by side. CI builds the app once, and runs the orchestrator's tests on Linux instead of waiting for a macOS runner.

## 2026.11.23.5

- Git 仓库上的任务，结果在交付时就合并回你的分支，不用再等你点验收：每次交付，Janus 都把任务的改动提交，你的分支前进过就先把它们变基到最新的分支上，再快进你的分支，你在自己的目录里马上能看到。你对负责人说「提交一下」「合并到 main」，它把工作做完、交付，代码就到了；验收只表示你认可了这次结果。交付卡片写明合并到了哪个提交，决策里记一条「交付时合并到你的分支」。值班派出的任务交付时也一样合并。
- 交付时和分支上的新提交冲突，你的目录和分支都不动：Janus 照常交付，把冲突的文件和解决步骤交给负责人，它在任务的副本里解决、跑完检查，再次交付时合并。同一个冲突只自动交给它一次，没解决时交付说明仍然冲突，你可以继续和它处理，或者点验收让它再试一次。你目录里没提交的改动挡住时，交付说明原因，你处理后点验收再合并。
- 修复验收之后负责人按你的要求提交的改动不再交付：以前只看有没有未提交的文件，一个提交让副本变干净，任务一直停在「已验收」，这次提交永远到不了你的分支。现在有未提交的改动，或者有上次合并之后的新提交，都会再次交付并合并。
- 修复验收之后的一轮被服务重启打断时，重启会删掉任务的副本，这一轮的提交跟着丢失。现在副本保留，任务再次交付并合并。
- 负责人解决冲突后分支又前进了，下一次合并不再把分支自己的提交重放一遍、产生和任务无关的冲突，只重放任务自己的提交。负责人的变基或合并做到一半时，Janus 不再把冲突标记提交上去，而是交给负责人做完或中止。
- 要推送或发布时，负责人先在任务的副本里把工作变基到最新的分支上再推送，交付时你的分支快进到同一个提交，本地和远端不再分叉。
- 任务页「改动」里整个任务的 diff 不再混进分支上别人的提交，只含下一次交付要合并的改动。

- On a Git repository, a run's result now goes back to your branch when it is delivered, not when you accept it: each delivery commits the run's changes, replays them onto your branch if it moved, and fast-forwards your branch, so you see them in your own checkout at once. Ask the lead to commit or to merge into main, and the work is on the branch once it is delivered; accepting only says you approve the result. The delivery card says which commit it was merged as, and the decisions list a "Merged into your branch on delivery" entry. Runs a Loop dispatches merge on delivery too.
- When a delivery conflicts with new commits on your branch, your checkout and branch stay as they are: Janus delivers as usual and hands the conflicting files and the steps to resolve them to the lead, which resolves them in the run's copy, runs its checks and delivers again, merging then. The same conflict goes to the lead on its own only once; if it is still there, the delivery says so, and you can keep working it out with the lead or accept to have it try again. Uncommitted changes of yours in the way are named in the delivery; sort them out and accept to merge.
- Fixed changes the lead committed at your request after you accepted a run never being delivered: only uncommitted files counted, so a commit left the copy clean, the run stayed accepted and the commit never reached your branch. Uncommitted changes or commits made after the last merge now deliver and merge the run again.
- Fixed a restart during a turn after acceptance removing the run's copy, and the turn's commits with it. The copy now stays and the run is delivered and merged again.
- After the lead resolves a conflict and the branch moves again, the next merge no longer replays the branch's own commits and hits conflicts unrelated to the run; only the run's commits are replayed. A rebase or merge the lead left half done is no longer committed with its conflict markers; it goes back to the lead to finish or abort.
- To push or release, the lead first rebases the work onto the latest branch in the run's copy and then pushes, and the delivery fast-forwards your branch to that same commit, so local and remote no longer diverge.
- The whole-run diff under Changes no longer includes other people's commits on the branch, only what the next delivery merges.

## 2026.11.23.4

- 团队记忆改为按需检索：笔记不再塞进每个任务的说明里，Agent 只知道这个工作区有多少条，开始工作前和遇到不熟悉的事时自己检索。检索也改了：以前要每个词都出现才算找到，换个说法、中文不分词就搜不到；现在按标题、摘要、正文的命中程度排序，返回最相关的几条，中文换个说法也能搜到，不带关键词时列出全部笔记。被取消的任务写的笔记，以前按关键词还能搜到，现在搜不到了。
- 工作区首页重新排了一下：团队记忆做成一张卡片，放在右栏共享资料下面，两者都是这个工作区的任务知道的东西：共享资料由你写、每个任务都带上，团队记忆由 Agent 写、需要时检索。目标输入框回到名称正下方，不再被一个空的团队记忆区块压在下面。团队记忆每条笔记一行（类型和标题），悬停看摘要和是谁写的，点开可以改；没有笔记时只有一行说明，不再挂着点不了的「现在整理」。
- 共享资料和团队记忆的标题旁各加了一个「?」，点开说明它们怎么工作：谁来写、怎样交给 Agent、冲突时以谁为准、怎样积累和整理。
- 修复一个时快时慢的后端测试（整理团队记忆的会话还没记下说明就去读），它让上一次打包失败。

- Team memory is now searched when needed: notes are no longer put in every run's instructions; agents learn how many there are and search them before they start and whenever they meet something unfamiliar. The search is better too: it used to need every word to appear, so other wording or Chinese without spaces found nothing; it now ranks notes by matches in the title, the summary and the body and returns the best few, finds Chinese notes in other words, and lists every note when given no words. Notes from cancelled runs, which a search used to find, are no longer found.
- The workspace home is rearranged: team memory is now a card in the right column under the shared context, both being what the workspace's runs know: you write the shared context and every run gets it; agents write team memory and search it when they need it. The goal composer is back right under the name instead of below an empty team memory section. Each note is one line (kind and title); hover for its summary and who wrote it, click to edit. With no notes the card has one line of text and no Consolidate Now button that cannot be clicked.
- The shared context and team memory each have a "?" beside their title that explains how they work: who writes them, how agents get them, which one wins when they disagree, and how they grow and get consolidated.
- Fixed a backend test that failed now and then (it read the consolidation session's instructions before they were recorded) and made the last packaging fail.

## 2026.11.23.3

- 修复目标里明确要求「提交并发布」时，负责人仍回复「规则禁止我直接 commit、push 或 deploy」，跑完验证就停下、改动留着没提交。原因是 Janus 写给负责人和协作者的固定约定里有一句无条件的「不要 commit、push、部署」。现在改为：你在目标或回答里要求时，Agent 照做，并且只做到你要求的程度（只说提交就不推送），不再反复问你；没有要求时和以前一样，改动保持未提交，验收时由 Janus 提交。任务在 worktree 里自己做的提交，验收时会和剩下的改动一起合并回你的分支；负责人也知道怎样从 worktree 推送到你指定的分支。Janus 自己仍然从不推送。
- 团队记忆移到工作区首页上部，放在目标输入框之前，不再夹在值班和任务记录之间。
- 修复任务页右边「改动」显示 0：负责人自己动手改的文件不在任何子任务的 diff 里，没派子任务时这里一直是空的。现在负责人每一轮结束后，Janus 保存一份「整个任务」相对开始时的改动（就是验收时会合并回去的内容），放在「改动」的最上面和交付物的第一个，可以打开审阅，意见交给负责人。
- 验收时分支有了新提交、和任务的改动冲突，不再让你在自己的目录里 git merge（那样会留下没完成的合并）。现在你的目录和分支都不动，Janus 把冲突交给负责人：它在任务自己的副本里把提交变基到最新的分支上、解决冲突、跑检查，再告诉你哪些文件冲突、怎么合的，然后再次交付，你再点验收就能直接合并。你目录里有未提交的改动挡着、分支被删除这类情况仍由你处理。

- Fixed a lead that, with a goal asking it to commit and release, replied that rules forbade it to commit, push or deploy, stopped after verifying, and left the changes uncommitted. Janus's fixed instructions to the lead and collaborators said "do not commit, push, or deploy" with no exception. Agents now do these when you ask for them in the goal or an answer, and only as far as you asked (a request to commit is not one to push), without asking you again; when you don't, changes stay uncommitted as before and Janus commits them when you accept. Commits a run makes in its worktree come back to your branch with the rest when you accept, and the lead is told how to push from the worktree to the branch you mean. Janus itself still never pushes.
- Team memory now appears near the top of the workspace home, before the goal composer, instead of between Loops and task history.
- Fixed Changes on the run page showing 0: files the lead edited itself are in no subtask's diff, so a run without subtasks always showed none. After each of the lead's turns Janus now keeps the whole run's changes since it started (what accepting brings back), at the top of Changes and first among the deliverables, to review with comments that go to the lead.
- When accepting meets new commits on the branch that conflict with the run, you are no longer told to git merge in your own checkout (which left a merge half done). Your checkout and branch stay as they are, and Janus hands the conflict to the lead: it replays the run's commits onto the latest branch in the run's own copy, resolves the conflict, runs checks and tells you which files conflicted and how it merged them, then delivers again so the next accept merges straight away. Uncommitted changes of yours in the way, a deleted branch and the like are still yours to sort out.

## 2026.11.23.2

- 新增团队记忆（#4）：工作区里的 Agent 在任务中记下之后的任务还用得上的事（怎么跑测试、踩过的坑、为什么这样做），之后这个工作区的每个任务都拿到这些笔记的索引，需要时读全文。负责人和协作者都能写，每条记着是谁在哪个任务里写的；笔记不跨工作区，像密钥、令牌的内容不收，被取消的任务写的不给之后的任务。工作区页新增「团队记忆」一节：可以改、删笔记，或把一条加进共享资料，让它成为团队必须遵守的规则。
- 团队记忆会自动整理：攒够 5 个交付的任务、并且距上次整理超过一天时，负责人开一个只能动笔记的会话，合并重复的、改正被推翻的、删掉过时的；也可以在工作区页点「现在整理」。整理完后收件箱出现「团队记忆整理好了」，打开能看到改了什么。
- Janus 启动的 Claude Code 不再使用它自带的 auto memory：那份记忆按工作目录保存，而每个任务和对话都有自己的目录，下一个任务读不到；现在任务里学到的都放进团队记忆。你自己在 Janus 之外用 Claude Code 不受影响。

- New team memory (#4): agents in a workspace note what later runs will need (how to run the tests, a trap they fell into, why something is the way it is), and every later run in that workspace gets the index of these notes and reads one in full when it needs to. The lead and collaborators both write notes, each saying who wrote it in which run; notes stay within their workspace, credential-like text is refused, and notes from cancelled runs are not handed on. The workspace page has a new Team Memory section where you can edit or delete a note, or add it to the shared context to make it a rule for the team.
- Team memory is consolidated on its own: after 5 delivered runs and at least a day since the last time, the lead opens a session that can only touch the notes, to merge duplicates, correct what later runs disproved and remove what is out of date; you can also click Consolidate Now on the workspace page. When it is done, "Team memory consolidated" lands in your inbox with what changed.
- Claude Code started by Janus no longer uses its own auto memory: it was kept per working directory, and every run and chat has its own, so the next run never read it. What a run learns now goes to the team memory. Using Claude Code yourself outside Janus is unaffected.

## 2026.11.23

- 修复值班表单里的时间输入：在小时上慢慢打「18」（两个数字之间停顿约一秒）会变成 08，要再打一次才对（#3）。系统的时间输入框把这样的停顿当成小时已经输完。现在时间是「时」「分」两个菜单，和频率、星期等菜单在同一行：小时 00–23，分钟每 5 分钟一档，编辑已有值班时原来不在档上的分钟也保留。

- Fixed the time in the Loop form: typing 18 slowly into the hour (a pause of about a second between the digits) set 08, and it took a second try (#3). The system's time field takes such a pause as the end of the hour. The time is now two menus, hour and minute, in the same row as the frequency and weekday menus: hours 00–23 and minutes every five, keeping an edited Loop's minute when it falls between them.

## 2026.11.22.5

- 修复 Codex 负责人显示 Full access，用 `/goal` 推进目标时却仍在沙箱里：读钥匙串、写工作目录外的文件、启动后台进程都会弹审批，任务停下来等你。Codex 的适配器只把会话模式带进普通提示，`/goal` 的各轮用的是线程自己的默认设置（需要时询问、只能写工作目录）。现在 Janus 启动 Codex 时按数字员工的权限模式一并设好线程的审批和沙箱，Full access 在目标里也真正不受限；选了其他模式的照那个模式执行。Claude Code 不受影响。

- Fixed a Codex lead showing Full access yet running its `/goal` inside a sandbox: reading the keychain, writing outside the workspace or starting a background process asked for approval and held the run until you answered. Codex's adapter applies the session mode only to ordinary prompts, while `/goal` turns use the thread's own defaults (ask when needed, write only the workspace). Janus now sets the thread's approval and sandbox from the digital employee's permission mode when it starts Codex, so Full access is unrestricted in goals too, and other modes apply as chosen. Claude Code is unaffected.

## 2026.11.22.4

- 值班派出的任务从头到尾自己闭环：自己做、自己验收、不合格自己返工。任务交付、失败或被你取消时立即叫醒值班，开工的提示里写着结束的任务和结果（交付摘要、失败原因，或者「是你取消的，不要再派」），值班不用再隔一会儿醒来查一次。值班的工作方式里写明，任务没结束时不查它的半成品，也不为同一件事再派一个任务（换个 key 也不行）。暂停的值班不被叫醒，下次开工时一并告诉它。已有的值班要删掉重建才会用上新的工作方式（叫醒是服务端的，升级后就生效）。
- 新增值班工具 `note_dispatch`：值班知道、而它派出的任务不知道的事，可以转给那个任务的负责人，消息里写明来自哪个值班；只能转给它自己派出、还在进行中的任务。
- 修复值班在两次开工之间闲置一会儿后，收件箱里出现「已中断，可以从中断处继续」，看起来像值班出了问题要你处理：那只是它的会话关掉省资源，下次开工会重新打开。对话也一样不会出现。
- 「挡住的路径」写明文件夹和单个文件都能挡（点「+」在选择窗口里选文件即可）。

- A run a Loop dispatches sees its goal through on its own: it does the work, checks it and redoes what falls short. When it is delivered, fails or you cancel it, the Loop wakes right away, and the wake's prompt names the run and how it ended (its summary, why it failed, or that you cancelled it and it should not be dispatched again), so the Loop no longer wakes every so often to look. The Loop's instructions say not to check a run's work in progress and not to dispatch another run about the same thing, under another key either. A paused Loop is not woken and hears of it at its next wake. Existing Loops pick up the new instructions once recreated; the wake on a run's end works as soon as you upgrade.
- New Loop tool `note_dispatch`: what the Loop knows and a run it dispatched does not goes to that run's lead, marked as coming from the Loop; only for runs it dispatched that are still working.
- Fixed the inbox showing a Loop as "interrupted, continue from where it stopped" after it sat idle between wakes, as if it needed you: its session had only closed to save resources and opens again at the next wake. The same holds for chats.
- Hidden Paths says that both folders and single files can be hidden (pick a file in the panel behind +).

## 2026.11.22.3

- 本机环境改为镜像你的用户目录：Agent 和 MCP 服务器的用户目录里，你本机的每一项都链接到原位置，登录、钥匙串、工具链和配置直接能用，以后装的新工具也一样，不用再一项项打开。只有「挡住的路径」里列出的看不到：默认是常见 Agent 自己的配置（`~/.claude`、`~/.codex`、`~/.pi`、`~/.agents` 等，数字员工的指令、Skill 和 MCP 仍只由 Janus 给）和一些高危数据（`~/.aws`、`~/.gnupg`、`~/.kube`、浏览器、邮件和信息等），清单只列你这台 Mac 上有的路径；你可以点 × 移除、恢复默认，或者点标题旁的「+」在系统的选择窗口里直接选；Janus 自己的数据目录一直挡着。升级时原来逐项打开的记录换成这份默认清单。
- 修复飞书 CLI 打开后，Agent 里 `--as user` 仍报 `token_missing` 的问题：它的用户令牌在 `~/Library/Application Support/lark-cli`，原来只共享了 `~/.lark-cli`。
- 新增「试一条命令」：在设置里输入一条命令，同时在本机和 Agent 的环境里各跑一次，并排看结果，就知道某个工具在 Agent 里能不能用。
- Agent 能用你的 ssh-agent（传入 `SSH_AUTH_SOCK`）；界面里的「家目录」改叫「用户目录」。
- 界面文案整体打磨：同一件事在每个页面只用一个说法（例如要你动手的事统一叫「待处理」，单个事项写「等你回答 / 等你审批 / 等你拍板」；Agent 配置统一叫「检查」；侧栏的两组改叫「团队」「对话」），说明文字压到一句左右，不再出现「编排器」「墙钟」这类内部用词；任务和 Agent 的状态换成和值班一样的口吻（干活中、摸鱼中、待开工、已派活、等上游、思考中、跑测试、出错了），让排队的任务立刻开始的按钮叫「马上开工」；英文界面一起改写。
- 默认数字员工的职责描述更短。你没改过的会自动换成新文本；改过的保留，编辑器里提示有新版本。
- 工作区首页更好区分：「待处理」每行开头是它在等什么的图标（提问、审批、等你验收、已中断……），值班有自己的紫色身份标（值班页标题处也是它），值班派出的任务改为在标题后面标出来自哪个值班；团队摘要去掉了和「工作区操作」菜单重复的「管理团队…」。
- 标题旁的添加、编辑、移除改成图标按钮：共享资料、新建值班、挡住的路径和 diff 审阅里的意见；新建值班的表单把「它自己不改文件……」的说明放到标题下面，写提示之前先看到。
- 修复英文界面里，负责人停下而目标还没完成时，Janus 发出的「目标确认」提示被标成通用的「Janus Prompt」。
- 修复新建对话后马上删除时报「Directory not empty」、删不掉的问题：对话的会话还在打开，往正在删除的日志目录里写了文件。现在删除会先让还在打开的会话和资源库服务器停下，等正在建的日志建完再删目录。

- Host Environment now mirrors your home folder: in every Agent's and MCP server's home folder, each item of yours is linked to where it is, so sign-ins, the keychain, toolchains and settings just work, and so will tools you install later, without switching anything on. Only the paths under Hidden Paths stay out of sight: by default common Agents' own settings (`~/.claude`, `~/.codex`, `~/.pi`, `~/.agents` and more; digital employees still get instructions, skills and MCP from Janus only) and some sensitive data (`~/.aws`, `~/.gnupg`, `~/.kube`, browsers, mail and messages and more). The list shows only paths on your Mac; remove any with its ×, restore the defaults, or pick more in the system's open panel with the + beside the heading; Janus's own data folder is always hidden. On upgrade, the items you switched on one by one give way to this default list.
- Fixed Agents getting `token_missing` from `lark-cli --as user` after the Lark CLI was switched on: its user tokens are in `~/Library/Application Support/lark-cli`, and only `~/.lark-cli` was shared.
- New Try a Command: type a command in Settings and it runs both for you and in an Agent's environment, side by side, so you see whether a tool works for Agents.
- Agents can use your ssh-agent (`SSH_AUTH_SOCK` is passed on); the Chinese interface calls the home folder 「用户目录」.
- The app's wording got a full pass: each thing has one name on every page (what needs you is always Pending; an Agent's setup test is always a check; the Chinese sidebar groups are now 团队 and 对话), notes are cut to about a sentence, and internal words such as orchestrator and wall time are gone. Task and Agent states take the Loop's easygoing tone (Working, Idle, Ready, Assigned, Waiting on upstream, Thinking, Running tests, Error), and the button that starts a queued run right away is Start Now. The English text was rewritten to match.
- The default digital employees have shorter responsibilities. Ones you never edited move to the new text; edited ones stay and the editor offers the new version.
- The workspace page tells things apart: each Pending row starts with an icon for what it waits on (question, approval, ready to accept, interrupted…), a Loop has its own violet badge (also on its page), and a run a Loop dispatched names that Loop in a tag after its title. The team line drops Manage Team…, which the workspace menu already offers.
- Add, edit and remove beside a heading are icon buttons: shared context, new Loop, hidden paths and diff comments. The new-Loop form explains how a Loop works under its title, before you write the prompt.
- Fixed the English interface labelling Janus's goal check (sent when the lead stops while the goal is still open) as the generic Janus Prompt.
- Fixed deleting a chat right after creating it failing with "Directory not empty": its session was still opening and wrote into the log folder being removed. Deleting now stops a session or library server still starting, and waits for a log being made, before removing the folders.

## 2026.11.22.2

- 限制同时开着的 Agent 进程：每个会话都是常驻的适配器和 Agent 进程（一个闲着的 Codex 约占 250 MB 内存），之前已交付任务的负责人、打开过的每个对话、两次开工之间的值班都一直开着，直到服务重启。现在会话闲置 10 分钟、它所在的任务或值班没有别的事需要它时，就关掉进程，下次发消息或开工时自动重新打开；所有 Agent 进程一起最多 12 个（可用 `JANUS_MAX_AGENT_SESSIONS` 或 `config.toml` 的 `max_agent_sessions` 调整，不少于同时在做的任务数加一），满了时先关掉闲得最久的会话，新来的显示「等空位」，按你在等的、按时间表来的、协作者的先后拿到位置。被关掉的对话在列表里显示「已关闭」，退出 Janus 时也不再算作进行中。
- 值班开工时发出的消息只有你写的提示（你回答过它的问题时带上回答），不再拼上开工次数、时间、时间表、工作目录和派出任务的变化；这些规则写在值班的工作方式里，派出任务的情况它用工具自己查。
- 「本机环境」并进设置的「通用 › 权限」，和 macOS 权限放在一起；读不出来时写明原因并可以重试，不再一直转圈。

- Open agent processes are now limited. Each session is an adapter and an agent that stay in memory (an idle Codex is about 250 MB), and before, delivered runs' leads, every chat ever opened and Loops between wakes stayed open until a restart. A session idle for 10 minutes whose run or Loop needs nothing of it now closes its process, and the next message or wake opens it again; all agent processes together are limited to 12 (`JANUS_MAX_AGENT_SESSIONS` or `max_agent_sessions` in `config.toml`, never fewer than running goal runs plus one). When all are taken the idlest session closes, newcomers show Waiting for a Seat, and seats go to what you are waiting for first, then to schedules, then to collaborators. A closed chat reads as closed in the list and no longer counts as running when you quit Janus.
- A Loop's wake now sends only your prompt (with your answers to its questions when there are any) instead of a header with the wake number, time, schedule, working directory and dispatch changes; its working instructions hold the rules, and it looks up its dispatches with its tools.
- Host Environment moved into Settings › General › Permissions, next to the macOS permissions; when it cannot be read it says why and offers to retry instead of spinning.

## 2026.11.22.1

- 新增设置里的「本机环境」：Agent 和 MCP 服务器都在自己独立的家目录里工作，之前用不了你本机的 GitHub CLI、飞书 CLI、钥匙串里的登录，也找不到 rustup、nvm 这类工具链。现在可以逐项打开要共享的内容，它们会链接进每个 Agent 和 MCP 服务器的家目录，用的就是你本机的同一份登录，改动立即生效，正在运行的会话也一样。页面列出 Janus 认识、你这台 Mac 上有的工具（登录与账号、工具链、macOS 钥匙串），以及家目录里的其他配置，也可以手填路径；默认一项都不共享。打开一个登录存在钥匙串里的工具（GitHub CLI、飞书 CLI、Git）时，钥匙串会一起打开。Agent 自己的配置（`~/.codex`、`~/.claude`、`~/.agents` 等）不能共享，数字员工的指令、Skill 和 MCP 仍只由 Janus 给。
- 工作区首页重新排版，工作区的一切都在这一页，侧栏只列工作区：值班不再缩进在侧栏里，工作区的数字算上它的值班。首页从上到下是名称和团队（共享资料在右上角）、目标输入框、「等你处理」、值班和任务记录。「等你处理」紧跟在输入框下面，数字和侧栏一致，每行写明在等什么（「等你验收」「等你决定」「2 件事」），值班的提问和没能开工也在这里；任务记录不再重复列出等你处理的任务，值班派出的任务前面是一个小图标。
- 共享资料和团队分开编辑：首页共享资料卡片上的「添加… / 编辑…」和交付结果的「加入共享资料…」打开只编辑共享资料的表单，工作区设置里只管目录、名称和团队。
- 修复工作区首页的「等你处理」只看最近 50 个任务、更早的等你处理的任务不显示的问题，现在和收件箱用同一份列表。

- New Host Environment in Settings. Agents and MCP servers work in home folders of their own, so they could not use your GitHub CLI, Lark CLI or keychain sign-ins, nor find toolchains such as rustup or nvm. You can now switch on, one by one, what to share: it is linked into every Agent's and MCP server's home folder, so they use the very same sign-in as you, and a change applies at once, to sessions already running too. The page lists the tools Janus knows that are on your Mac (sign-ins and accounts, toolchains, the macOS keychain) and the other settings in your home folder, and takes a path of your own; nothing is shared until you switch it on. Switching on a tool that keeps its sign-in in the keychain (GitHub CLI, Lark CLI, Git) switches on the keychain too. Agents' own settings (`~/.codex`, `~/.claude`, `~/.agents` and the like) cannot be shared: digital employees' instructions, skills and MCP still come from Janus only.
- A workspace's home is laid out anew, with everything about the workspace on it and only workspaces in the sidebar: Loops are no longer listed under their workspace there, and a workspace's count includes its Loops. From the top: the name and team (shared context at the top right), the goal box, Needs Attention, Loops and the run history. Needs Attention sits right under the goal box, its count matches the sidebar's, and each row says what it waits for (Ready to Accept, Decision Required, 2 Items); a Loop's questions and failed wakes are there too. The run history no longer lists again the runs that need attention, and runs a Loop dispatched carry a small mark.
- Shared context is edited on its own: Add… / Edit… on the shared context card and Add to Shared Context… on a delivery open a sheet for the shared context only, and Workspace Settings keep the folder, name and team.
- Fixed Needs Attention on a workspace's home looking only at the 50 newest runs, so older runs waiting for you were missing; it now uses the same list as the inbox.

## 2026.11.21.7

- 值班改为按时间表开工：在「什么时候开工」里选「按时间表」（每隔几分钟、每隔几小时、每天、工作日、每周、每月，或者直接写一条 5 段的 cron 表达式），表单下面实时显示接下来三次开工的时间；也可以选「只在你叫它时」。原来的「由它自己决定」不再是一个设置：值班仍可以自己约一次时间表之外的开工（比如等 CI 跑完再看），值班页写明它约的时间和原因。升级时已有的值班自动换成时间表：固定间隔换成对应的钟点（每 30 分钟就是每个整点和半点），「自己决定」换成每 30 分钟，「只在叫它时」不变。
- 值班在 Git 仓库里有了自己的副本：每次开工前对齐到工作区当前的提交，它改的文件只在副本里，不会碰你的工作区，下次开工前清掉。之前值班直接在工作区目录里干活，靠前后比较目录判断它改了什么，你或其他程序同时改的文件也会被算成值班改的。
- 值班第一次开工时自己起名。之前取会话标题当名字，用 Codex 时会变成「[Loop wake #1] …」这样的一串。值班的工作方式里不再重复你写的提示；每次开工的摘要取它最后一条消息，不再是开头那句「我先看看」。
- 中文界面里值班「开工」「摸鱼」：「干活中」「摸鱼中 · 明天 09:00 开工」「现在开工」「开工 3 次」，时间只显示到分钟；工作区首页值班一节的按钮改叫「新建…」。
- 任务的独立副本（Git worktree）在界面上不再出现「worktree」这个词和 Janus 目录下的路径：交付说明、删除确认、排队提示和子任务页的 Git 信息只写仓库、分支和提交；验收冲突时列出冲突的文件，并给出可以自己合并的提交。
- 修复任务副本的一批问题：副本目录被手动删掉后，任务既不能继续也删不干净；建副本中途失败时留下残留；验收会悄悄覆盖你目录里被忽略的同名文件（例如 `.env`），或者在你把分支回退后把删掉的历史带回来；分支已经包含结果时继续任务会从起点重建；两个任务同时验收进同一个分支会互相冲突；仓库被移动后任务删不掉；`.worktreeinclude` 里的中文文件名被跳过。清理副本时只删 Janus 自己的那一条，不再清理整个仓库里其他过期的 worktree 记录。
- Janus 调用 git 时不再继承启动环境里指向别处的 `GIT_DIR` 这类变量，不运行仓库的文件系统监视程序，不等终端输入；Spotlight 不再索引任务和值班的副本。

- Loops now wake on a schedule: under When It Wakes, choose On a schedule (every few minutes or hours, daily, weekdays, weekly, monthly, or a five-field cron expression of your own), and the form shows the next three times as you edit; or choose Only when you call it. Its own call is no longer a setting: a Loop can still ask to look again once outside its schedule (say, after CI finishes), and its page shows when and why. Existing Loops get a schedule on upgrade: a fixed interval becomes the matching clock times (every 30 minutes means on the hour and the half hour), its own call becomes every 30 minutes, and only when called stays.
- In a Git repository a Loop has its own copy: before each wake it moves to the workspace's current commit, files it changes stay in the copy, never in your workspace, and are cleared before the next wake. Before, a Loop worked right in the workspace folder and Janus compared the folder before and after, so files you or other programs changed meanwhile were blamed on the Loop.
- A Loop names itself on its first wake. Before, its name came from the session title, which under Codex became a string like “[Loop wake #1] …”. A Loop's working instructions no longer repeat your prompt, and a wake's summary comes from its last message instead of an opening “let me take a look”.
- In the Chinese interface Loops now 「开工」 and 「摸鱼」 (start work and slack off), and wake times show to the minute; the button in a workspace's Loop section is now New….
- A task's own copy (its Git worktree) no longer shows the word worktree or Janus's paths in the app: delivery notes, delete confirmations, the queue note and a subtask's Git line show the repository, branch and commit only; a conflict on acceptance names the files and the commit to merge yourself.
- Fixed a set of problems with tasks' copies: a copy whose folder was deleted by hand left the task unable to continue or be deleted; a copy that failed half way through creation was left behind; accepting could silently overwrite an ignored file of yours with the same name (such as `.env`), or bring back history after you reset the branch; continuing a task whose result the branch already had rebuilt it from the start; two tasks accepted into one branch at once collided; a task whose repository was moved could not be deleted; `.worktreeinclude` skipped file names outside ASCII. Cleaning up a copy now removes only Janus's own entry instead of pruning every stale worktree record in the repository.
- Janus's git calls no longer inherit variables such as `GIT_DIR` that point elsewhere, never run the repository's file system monitor and never wait for terminal input; Spotlight no longer indexes the copies of tasks and Loops.

## 2026.11.21.6

- 新增工作区的「值班」（英文界面叫 Loop）：在工作区首页点「新建值班…」，写下要它做什么，选多久醒一次（固定间隔、由它自己决定、只在叫它时）。值班由工作区的负责人来跑，不带团队；每次醒来看一眼、做判断，一两句话能答的直接答，要改东西的事派成独立的任务（同一件事按 key 只派一次），结果进收件箱。只有你能决定的事它会问你，不等回答；你的回答会唤醒它，并写在那次醒来的提示里。新建时不用起名字，它第一次醒来时自己起。值班出现在工作区首页和侧栏里，值班页有它的会话（随时可以和它说话）、待回答的问题、派出的任务和它记下的状态，可以现在唤醒、暂停、继续、编辑和删除。值班醒来期间改了工作区的文件、或者没能醒来，收件箱会提醒你；工作区不在 Git 仓库里时，值班页会说明看不出它改了哪些文件。
- 所有目标任务改为经过一个派发队列开始：同时在工作的任务最多 8 个（所有工作区一起算，可以用 `JANUS_MAX_RUNNING_RUNS` 调整），其余按先后排队。排队中的任务显示「排队中 · 第 N 位」，可以立即开始（不等空位）或取消；开始时才按当时的团队和资源库准备工作目录。暂停的任务会让出位置。没能开始的任务点「从中断处继续」会重新排队，服务重启时还没开始的任务也会重新排队。
- 去掉任务的 6 小时时长上限、美元费用上限和单次尝试 30 分钟的超时：Token 和费用只用于统计和显示，不再让任务停下。随之去掉「等待追加预算」状态和「追加预算」操作；升级时处于这个状态的任务改为「已中断」，可以从中断处继续。
- Agent 在会话里的回复、任务的完整目标和交付总结按完整的 Markdown 显示：表格画成表格，代码块带语言和复制按钮，引用、嵌套列表和任务列表也和文档窗口一样。之前这些只支持段落、列表、粗体和行内代码，表格和代码块会挤成一段竖线和反引号。消息里的标题只比正文略大，块间距更紧，适合在气泡里阅读。
- 会话中每条消息的 Markdown 只解析一次，之后按文本复用；Markdown 解析逐行用到的正则改为只编译一次，长对话滚动和收到新事件时的重绘不因完整渲染变慢。
- 修复并发创建任务时可能丢失第一条记录或报错、取消和删除排队任务时与自动开始竞争、领取位置失败时任务仍被启动等问题；修复菜单栏「任务」里的暂停和停止会作用到值班上的问题（值班的暂停和删除在值班页）。

- New workspace Loops (「值班」 in the Chinese interface): on a workspace's home, New Loop… takes what it should do and how often it wakes (a fixed interval, its own call, or only when called). A Loop is run by the workspace's lead without a team. Each time it wakes it takes a look and decides: it answers what a sentence or two answers, and dispatches anything that changes things as a run of its own (once per key), whose result goes to the inbox. It asks you only what you alone can decide and does not wait; your answer wakes it and comes in that wake's prompt. You do not name it: it names itself the first time it wakes. Loops show on the workspace home and in the sidebar; a Loop's page has its session (talk to it any time), questions waiting for you, the runs it dispatched and the notes it keeps, and lets you wake it now, pause, resume, edit or delete it. The inbox tells you when a Loop changed files in the workspace or could not wake; for a workspace outside a Git repository the Loop's page says changes cannot be seen.
- Every goal run now starts through one dispatch queue: at most 8 runs work at once across all workspaces (`JANUS_MAX_RUNNING_RUNS` changes it), the rest wait in order. A queued run shows its place, and can start now (without waiting) or be cancelled; its working directory is prepared with the team and library of the moment it starts. Paused runs give their place up. A run that could not start queues again when continued, and runs not yet started queue again after a restart.
- Runs no longer stop on a 6-hour time limit, a dollar cost limit or a 30-minute limit per attempt: tokens and cost are only counted and shown. The waiting-for-budget status and the Extend Budget action are gone; runs in that status become interrupted on upgrade and can be continued.
- Agent replies in sessions, a task's full goal and its delivery summary now render as full Markdown: tables are drawn as tables, code blocks get their language and a copy button, and quotes, nested lists and task lists look the same as in the document window. Before, only paragraphs, lists, bold and inline code were supported, so tables and code blocks collapsed into a paragraph of pipes and backticks. Headings in messages stay close to the body size and blocks sit closer together, to read well inside a bubble.
- Each message's Markdown is parsed once and reused by its text, and the per-line patterns of the Markdown parser are compiled once, so the full rendering does not slow down scrolling long conversations or redrawing on new events.
- Fixed creating runs at the same moment possibly losing a run's first record or failing, cancelling or deleting a queued run racing with it starting, and a run being started even when taking its place failed; fixed Pause and Stop in the Task menu acting on a Loop (a Loop is paused and deleted on its own page).

## 2026.11.21.5

- 「设置 → 通用」新增「发送消息」：可以选择 ⌘↩ 发送（默认，↩ 换行）或 ↩ 发送（⇧↩ 换行，⌘↩ 也能发送）。目标输入框、任务会话和对话都按这个设置，切换后已经打开的输入框立即生效，输入框的提示也写出当前的发送键。用输入法打字时，选字过程中按 ↩ 是让候选字上屏，不会把消息发出去。

- Settings › General has a new Send Messages option: ⌘↩ sends (the default, ↩ starts a new line), or ↩ sends (⇧↩ starts a new line and ⌘↩ still sends). The goal box, task sessions and chats all follow it; composers that are already open switch at once, and their hints name the current key. While an input method is composing, ↩ commits the composition instead of sending the message.

## 2026.11.21.4

- 服务返回的错误提示都改为中文，例如找不到任务时显示「任务不存在」，不再是英文的 `run not found`、`unknown kind`。
- 不再兼容早期的图片和 diff 记录：早期消息里点名图片的 `[附图 N]` 行原样显示，早期 diff 里只记了文件名的新文件不再从工作目录补内容。新记录不受影响。
- 删除 Agent、数字员工或工作区，以及安装、检查、切换适配器版本时，id 会按 URL 转义，带特殊字符的 id 也能正确处理；读取头像等原始数据时连不上服务，提示和其他请求一致。
- 修复数据升级测试从 2026.11.21.3 升级时失败，从最近三个版本升级都重新纳入验证。

- Error messages from the service are all in Chinese now, e.g. 「任务不存在」 when a task cannot be found, instead of English `run not found` or `unknown kind`.
- Early image and diff records are no longer specially handled: the `[附图 N]` lines naming images in early messages show as they are, and a new file that an early diff recorded only by name is no longer filled in from the working directory. New records are unaffected.
- Deleting an agent, a digital employee or a workspace, and installing, checking or switching an adapter version, now escape the id in the URL, so ids with special characters work; failing to reach the service while reading raw data such as an avatar shows the same message as other requests.
- Fixed the data upgrade test failing when upgrading from 2026.11.21.3; upgrades from the last three releases are verified again.

## 2026.11.21.3

- 数字员工可以有自己的头像：在数字员工编辑器里点「更换头像…」选一张图片，或者把图片拖到头像上，应用会从中间裁成正方形；「移除头像」回到原来的颜色和文字。设置、工作区、任务的团队和看板、收件箱、对话里都显示这张头像，删除数字员工时头像一起删除。
- 7 位默认数字员工都有了拟人的默认头像。升级后，没换过头像的默认数字员工自动用上；以后的版本换了默认头像，你没换过的跟着更新，换成自己的或移除了的保持不变。
- 默认数字员工的 id 改为它的职能：PMO 是 `pmo`，市场运营是 `marketing`，研发工程师是 `developer`，质量工程师是 `qa`，老友是 `friend`。升级时工作区成员、负责人和历史任务里的引用一起改；你自己用这些旧 id 建的数字员工不受影响。

- Digital employees can have their own picture: click "Change Avatar…" in the digital employee editor to pick an image, or drop one onto the avatar, and the app crops it to a square from the center; "Remove Avatar" goes back to the color and initials. The picture shows in Settings, workspaces, a task's team and board, the inbox and chats, and is deleted with the digital employee.
- The seven default digital employees now have person-like default pictures. After upgrading, default employees whose picture you never changed get theirs; when a later version changes a default picture, yours follows unless you replaced or removed it.
- The default digital employees' ids now say what they do: the PMO is `pmo`, marketing `marketing`, the engineer `developer`, quality `qa`, and 老友 `friend`. Upgrading updates workspace members, leads and past tasks to match; digital employees you made yourself under these old ids are left alone.

## 2026.11.21.2

- 新增默认的数字员工「老友」：像老朋友一样陪你把一件事聊透，好奇、会追问、敢说真话，适合在对话里用。全新安装直接就有；已经在用的，升级后自动加上。你自己已经建过同名同 id 的「老友」时保留你的。
- Claude 的「自定义 API」编辑时显示全部环境变量的值，令牌也在，改哪行就改哪行（本地优先：值仍只存在这台 Mac 上 Agent 的凭据文件里，只有本机的 Janus 应用读得到，网页读不到）。模板加上 `ANTHROPIC_DEFAULT_FABLE_MODEL`。
- 修复升级到 2026.11.21 后，`~/.janus` 顶层留下旧的 `permissions` 目录。
- 修复很早的数据（数据版本 2 之前）升级时，用户自己建的、和之后新增的默认数字员工同 id 的角色被误当作默认数字员工。

- New default digital employee "老友" (Old Friend): talks a matter through with you like an old friend, curious, asking more and telling the truth, made for chats. New installs have it; existing ones get it on upgrading. A "老友" of your own with the same id stays yours.
- Editing Claude's "Custom API" shows every environment variable with its value, the token included, so you change just the line you need (local first: values stay in the agent's credentials file on this Mac, readable only by the Janus app on this Mac, not by web pages). The template adds `ANTHROPIC_DEFAULT_FABLE_MODEL`.
- Fixed an old `permissions` folder left at the top of `~/.janus` after upgrading to 2026.11.21.
- Fixed very old data (before data version 2) treating a role of your own as a default one when it had the id of a later default.

## 2026.11.21

- Claude 的「自定义 API」改为一个环境变量输入框：直接粘贴多行 `export KEY=value`，一起设置网关地址、令牌和各档模型；点「填入模板」带入常用的变量，已经填写的不会被覆盖。令牌等私有值只保存在 Agent 自己的凭据文件里，编辑时只显示变量名。原来单独填写的 API Key 升级后作为 `ANTHROPIC_API_KEY` 继续使用。
- `~/.janus` 按「丢了还能不能再有」整理：`data/` 是无法恢复的数据（备份只需要它），`work/` 是 Agent 工作的目录，`cache/` 停止 Janus 后可以删，`tmp/` 每次启动清空，日志都在 `logs/`；任务和对话分开存放。升级时自动搬移，升级前的数据库备份在 `backups/`；退回更早的版本前，先把备份放回 `~/.janus/janus.db`。
- 删除任务或对话时，Agent 自己留下的会话记录一起删除，删掉的对话不再留在 Agent 的目录里。应用下载新版本前清掉以前留下的旧版本，Agent 的临时文件每次启动时清理，资源库 MCP 服务器的工具列表只保留当前版本。
- 修复在同一个 Git 仓库上同时创建多个任务时，偶尔因为另一个 worktree 还没建好而创建失败（`failed to read .git/worktrees/…/commondir`）：现在 worktree 依次建立。

- Claude's "Custom API" is now one box for environment variables: paste several `export KEY=value` lines to set the gateway address, the token and the models together, or click "Insert Template" to bring in the usual variables without replacing what you typed. Private values such as the token are kept only in the agent's own credentials file, and editing shows only their names. An API key entered separately before keeps working as `ANTHROPIC_API_KEY`.
- `~/.janus` is sorted by whether a thing can be had again: `data/` holds what cannot (back up just this), `work/` the folders agents work in, `cache/` what can go while Janus is stopped, `tmp/` what is cleared at each start, and all logs are in `logs/`; tasks and chats are kept apart. Upgrading moves everything by itself, with a backup of the database in `backups/`; before going back to an earlier version, put that backup back as `~/.janus/janus.db`.
- Deleting a task or a chat also deletes the session records the agent kept of it, so a deleted chat no longer stays in the agent's folder. The app clears versions left over from earlier updates before downloading a new one, and agents' temporary files are cleared at each start; the tool lists of library MCP servers keep only the current version.
- Fixed creating several tasks at once on one Git repository sometimes failing because another worktree was still being made (`failed to read .git/worktrees/…/commondir`): worktrees are now made one at a time.

## 2026.11.20.9

- 对话和交付后与负责人的对话重新打开时，能恢复原会话就原样接着聊：Agent 不再收到「之前的对话」，也不会再收到第二份数字员工的指令，会话页也不再多出这两条。原会话恢复不了、只能新开时，才带上最近的对话。子任务回到原会话时，会话页同样不再重复显示指令。

- When a chat, or the conversation with the lead after delivery, is reopened and its session can be restored, it simply carries on: the agent no longer gets the earlier conversation or a second copy of the digital employee's instructions, and the session page no longer shows them again. Only when the old session cannot be restored does the new one get the recent conversation. A subtask going back to its own session no longer shows its instructions twice either.

## 2026.11.20.8

- 资源库的 Skill 更容易被 Agent 找到并用上：`janus-skills` 的描述先写明开始任务时先读它，再带上各个 Skill 的名字和描述片段；负责人、协作者和对话的会话说明里都写明它的位置，Agent 自己的 Skill 列表放不下描述时也找得到。目录用每个 Skill 完整的描述和 `when_to_use`，不再截到 240 个字；Skill 多了，目录只列名字，Agent 按关键词搜索；常用的 Skill 排在前面。标了只能手动调用的 Skill 写明只在点名时使用。
- 资源库显示每个 Skill 被几个会话读过、最近一次在什么时候，并指出描述哪里可以改进：太短、没写什么时候用、太长被截断、和别的 Skill 太像。「Skill 路由怎样工作」的说明改为四步，加上「先查目录」，并按 Skill 实际的目录顺序和方式演示。
- 资源库的 MCP 服务器按 MCP 规范处理得更完整：分页列出的工具都能列全；只能以 task 方式调用的工具不再列出；Agent 放弃的调用会通知服务器停下，一次调用最多等 5 分钟；只支持 Janus 不认识的协议版本的服务器在准备时写明原因；工具说明带上服务器名，Agent 搜工具时更容易找到。

- Library skills are easier for agents to find and use. The `janus-skills` description now says to read it at the start of a task and carries each skill's name with part of its description, and the instructions of every lead, collaborator and chat session say where it is, so agents find it even when their own skill list has no room for its description. The catalog uses each skill's full description and `when_to_use` instead of cutting it at 240 characters; with many skills it lists only names and the agent searches it by keyword; the most used skills come first. Skills marked as manual-only say they are used only when someone names them.
- The library shows how many sessions read each skill and when it was last read, and points out how its description could be better: too short, never saying when to use it, too long to keep whole, or too much like another skill's. "How the Skill Router Works" now has four steps, adding "Look Up the Catalog", and plays them in the library's actual catalog order and mode.
- Library MCP servers are handled more fully by the MCP spec: tool lists given in pages are read in full; tools that can only be called as tasks are no longer listed; a call the agent gives up on tells the server to stop, and a call waits at most 5 minutes; a server that only speaks a protocol version Janus does not know says so when it is prepared; tool descriptions carry the server's name, so the agents' tool search finds them more easily.

## 2026.11.20.7

- 工作区首页重新显示「任务记录」：按时间从新到旧列出这个工作区的全部任务，正在进行的也在其中。此前它从 2026.11.20.5 起一直是空的。
- 新建对话页重新排版，和工作区首页一致：顶部是标题和一句说明，数字员工卡片一行两张、同一行等高，职责最多显示三行，选中的卡片带底色；「开始对话」在卡片右下方，双击卡片可以直接开始。
- 交付后负责人的会话退出、下一条消息重新打开它时，这条消息只交给负责人一次，不会同时出现在「之前的对话」里。

- The workspace page shows its task records again: every task of the workspace, newest first, including the one in progress. Since 2026.11.20.5 the list had stayed empty.
- The new chat page is laid out like a workspace page: a title and one line of explanation at the top, then the digital employee cards two to a row at equal height, with up to three lines of their duties and a tint on the selected one. "Start a chat" sits at the lower right of the cards, and double-clicking a card starts right away.
- When the lead's session has exited after delivery and your next message reopens it, the message reaches the lead once instead of also appearing in the earlier conversation it is given.

## 2026.11.20.6

- 应用改为订阅服务端的一条全局事件流来跟进变化，不再按固定间隔逐个读取任务：任务和对话再多，侧栏、收件箱和工作区页也及时更新，不会越用越卡。
- 对话只注入数字员工自己的指令，Janus 的团队协作指令只在 Agent Team 中注入。对话没有接管模式；Agent 还在处理时显示「正在处理」，可以「停止这一轮」或插话。「开始对话」按钮移到右下角。
- 会话页把注入的指令按来源命名，并各用一行说明：Agent Team 中有「Agent Team 协作指令」和「数字员工的指令」两份，对话只有「数字员工的指令」；对话重新打开时带上的往来显示为「之前的对话」。会话的显示档位只留「详细」和「摘要」。
- 合回结果更稳妥：worktree 里的改动存不下补丁时不删除 worktree；worktree 不在时验收失败而不是当作没有改动；负责人还在处理或有提问没回答时不能验收；工作区是仓库的子目录时，会话从对应的子目录开始。
- 任务返工后，它已经通过的独立验证会重新核对，不再沿用旧结论。从资源库删除的 MCP 服务器，之后开始的会话不再拿到。
- 协作更可靠：尝试失败后等 3 秒再重试；负责人会话刚好结束时，看板消息不会丢；同时提交的两份编排不会出现重复的子任务；重复写的依赖不再被当成环；`src/./a.rs`、大小写不同的写法算同一个文件；修不同行的编译错误不再被误报为原地打转；协作者一次写到看板的内容有上限；结束会话时 Agent 进程和适配器一起结束。

- The app now follows the server through one global event stream instead of reading each task on a timer: the sidebar, inbox and workspace pages stay current however many tasks and chats there are, and the app does not slow down as they pile up.
- A chat gets only the digital employee's own instructions; Janus's team collaboration instructions go into Agent Team sessions only. Chats have no take-over mode; while the agent is working the chat says so and you can stop the turn or steer it. The "Start a chat" button moved to the lower right.
- Session pages name the injected instructions by where they come from, each with a line explaining it: an Agent Team session has "Agent Team Collaboration Instructions" and "Digital Employee Instructions", a chat only the latter, and the exchanges a reopened chat brings along show as "Earlier Conversation". The session view now has just two levels, Detailed and Summary.
- Bringing results back is safer: a worktree whose changes cannot be saved as a patch is not deleted; accepting fails when the worktree is gone instead of treating it as no changes; a run cannot be accepted while the lead is still working or a question is unanswered; when a workspace is a subdirectory of a repository, sessions start in that subdirectory.
- After a task is reworked, independent verifications it had passed are checked again instead of keeping the old verdict. An MCP server deleted from the library no longer reaches sessions that start afterwards.
- Collaboration is more reliable: a failed attempt is retried after 3 seconds; board updates are not lost when the lead's session ends at that moment; two orchestrations submitted at once cannot create duplicate subtasks; a dependency listed twice is no longer reported as a cycle; `src/./a.rs` and spellings differing only in case count as the same file; fixing compiler errors on different lines is no longer reported as going in circles; what a collaborator posts to the board in one call is capped; closing a session ends the agent process along with its adapter.

## 2026.11.20.5

- 侧栏重新整理：收件箱固定在最上面；下面「Agent Team」列出所有工作区，点一个打开它，「+」新建工作区；再下面「Chat」列出和单个数字员工的对话，「+」新建对话。两栏一起滚动，不再留出大块空白。
- 任务记录从侧栏移到工作区首页：「等你处理」下面按时间从新到旧列出这个工作区的全部任务，每行有开始时间和状态，右键可以删除已结束的任务。
- 新建对话改为先选人再开始：「和谁对话」的卡片放在页面正中，选中一名数字员工后点「和 … 开始对话」（双击卡片也可以）。会话立即打开、注入数字员工的指令，然后由你先说；你发的第一条消息成为对话的标题。
- 侧栏的对话和工作区页的任务记录不再只显示最近 50 个：滚动到底会接着读取更早的，所有对话和任务都能找到、打开和删除。
- 英文界面里设置的分类改为单词：General、Employees、Library、Usage。

- The sidebar is reorganized: the inbox stays at the top; below it, Agent Team lists every workspace (click one to open it, + makes a new one), and Chat lists your chats with a single digital employee (+ starts one). The two scroll together, with no large gap between them.
- Task records moved from the sidebar to the workspace page: under Needs Attention, every task of the workspace is listed newest first, with when it started and how it stands; right-click to delete a finished one.
- Starting a chat now means picking someone first: the "Talk With" cards sit in the middle of the page; pick a digital employee and click "Start a chat with …" (or double-click the card). The session opens right away with the employee's instructions, and you speak first; your first message becomes the chat's title.
- Chats in the sidebar and task records on a workspace page are no longer cut off at the newest 50: scrolling to the end loads older ones, so every chat and task can be found, opened and deleted.
- In the English interface, the settings sections are single words: General, Employees, Library, Usage.

## 2026.11.20.4

- 新增「对话」：在侧栏「全局」下打开，选一名数字员工直接和它对话（⌥⌘N）。它带着自己的指令、模型、权限和整个资源库，在 `~/.janus/chats/` 下为这次对话新建的目录里工作，没有团队和看板。会话和工作台里负责人的对话一样：可以插话、接管、打断、审批、粘贴图片、用 `@` 引用文件、切换模型和模式，用量照常统计；对话里的审批和表单也会进收件箱。
- 服务重启或会话结束后，对话直接发消息就会重新打开，能恢复原会话就恢复，否则带上最近的对话新开会话。删除对话时，它的记录和工作目录一起删除，打开着的会话也可以直接删除。
- Janus 会自动检查 ACP 适配器有没有新版本：服务启动后查一次，之后每 6 小时一次。有新版本时侧栏底部提醒「N 个 ACP 适配器有新版本」，点击到设置的「数字员工」页升级；只有比当前版本更新的才提醒，不会自动安装，正在运行的会话不受影响。
- 交付后继续和负责人对话时，服务重启后重新打开的会话也能用资源库里的工具。

- New: Chat. Open it under Global in the sidebar, pick a digital employee and talk with it directly (⌥⌘N). It brings its own instructions, model, permissions and the whole resource library, and works in a directory made for the chat under `~/.janus/chats/`, with no team and no board. The session works like the lead's on the workbench: steer, take over, interrupt, approve, paste images, reference files with `@`, switch model and mode, with usage counted as usual; its approvals and forms also reach the inbox.
- After a restart, or when its session ended, a chat reopens with your next message, resuming the old session when it can and otherwise starting a new one with the recent conversation. Deleting a chat removes its record and its working directory, even while its session is open.
- Janus now checks for new ACP adapter versions on its own: shortly after the server starts, then every 6 hours. When one is out, the bottom of the sidebar says how many adapters have a new version; click it to upgrade them in Settings › Digital Employees. Only versions newer than the installed one count, nothing is installed automatically, and running sessions are not affected.
- When you go on talking with the lead after delivery, a session reopened after a restart can use the resource library's tools again.

## 2026.11.20.3

- 资源库里的每项资源都给所有数字员工，去掉「给谁用」：资源库里不再有「给所有数字员工」开关和分组，MCP 编辑器里不再选给谁，数字员工编辑器里不再勾选资源。升级后，原来只给部分数字员工的资源也给所有人；不想让数字员工用的，从资源库删除。
- 数字员工的会话只拿到两个入口，不随资源库变大：所有 MCP 服务器（命令、HTTP、SSE）都经 `janus-tools`，所有 Skill（不论几个）都经 `janus-skills`。HTTP 和 SSE 服务器由 Janus 带着你保存的请求头去连接，地址和密钥都不交给 Agent；SSE 服务器现在 Codex 也能用。
- 添加或修改 HTTP、SSE 服务器后，Janus 会先连接一次，资源库里显示「已准备好 · N 个工具」，地址或密钥不对时直接显示原因。

- Every resource in the library is for every digital employee; "who gets it" is gone. The library no longer has the "for all digital employees" switch or its groups, the MCP editor no longer asks who gets a server, and the digital employee editor no longer has resource checkboxes. On upgrade, resources that were limited to some digital employees go to everyone; delete from the library what you don't want them to use.
- A digital employee's session gets just two entries, however large the library grows: every MCP server (command, HTTP, SSE) goes through `janus-tools`, and every skill, however few, through `janus-skills`. Janus connects to HTTP and SSE servers itself with the headers you saved, so neither their addresses nor their keys reach the Agent; SSE servers now work with Codex too.
- After you add or change an HTTP or SSE server, Janus connects once and the library shows "Ready · N tools", or why it failed when the address or key is wrong.

## 2026.11.20.2

- 验收任务后，结果直接合并回任务开始时你所在的分支，出现在你的工作目录里，不再生成需要你自己合并的 `janus/<任务>` 分支。任务期间这个分支有了新提交（你自己提交的，或另一个任务先合并的），任务的改动接在最新的提交之后，历史保持线性。
- 合并有冲突、会覆盖你还没提交的改动，或分支已被删除时，验收不会成功：你的目录和分支保持原样，不会留下合并了一半的文件，错误信息说明原因和结果所在的提交，任务仍是「已交付」。和任务无关的未提交改动不受影响。
- Janus 对你的仓库做的 Git 操作（创建 worktree、提交、合并）都不运行仓库的 Git 钩子。
- Git 仓库上的任务，每次执行都显示 Git 信息：仓库、合并回的分支、开始时的提交和 worktree 路径；子任务页标题下和负责人对话的开头也会显示。
- 升级后，已有的 worktree 中的任务按你现在检出的分支记录合并目标；这个分支不包含任务起点的，验收时由你自己合并。
- 工作区目录的检查结果改为说明未提交的改动不会带进任务。

- Accepting a task now merges its result back into the branch you were on when it started, so it lands in your working directory; there is no `janus/<task>` branch to merge yourself anymore. If that branch got new commits during the task (yours, or another task merged first), the task's changes go on top of the latest commit and history stays linear.
- When the merge conflicts, would overwrite changes you have not committed, or the branch was deleted, acceptance does not go through: your directory and branch stay as they were with no half-merged files, the error says why and which commit holds the result, and the task stays Delivered. Uncommitted changes unrelated to the task are left alone.
- Git operations Janus runs on your repository (creating worktrees, committing, merging) no longer run the repository's Git hooks.
- For tasks on a Git repository, every attempt shows its Git details: the repository, the branch it merges back into, the starting commit and the worktree path; they also appear under a subtask's title and at the start of the lead's conversation.
- On upgrade, existing tasks in a worktree record the branch you have checked out now as their merge target; where that branch does not contain the task's starting point, you merge the result yourself on acceptance.
- The working directory check now says uncommitted changes are not brought into tasks.

## 2026.11.20

- 资源库分成「Skill」和「MCP」两个标签。每个标签最上面用一段动画讲清楚它的路由怎样工作：Skill 超过 10 个时合并成一个 `janus-skills`、用到再读；MCP 服务器只经一个 `janus-tools` 入口，用到才启动、同一个任务共用、闲置就停。动画用你资源库里真实的名字，可以点某一步跳过去，也可以收起。
- 已添加的 Skill 按来源分组：每个 GitHub 仓库一组（检查更新、更新、再导入仓库里其他 Skill 都在组里），然后是本机文件夹和在 Janus 里新建的，组可以折叠；MCP 服务器分成「给所有数字员工」和「只给选中的数字员工」两组。
- 新的 MCP 编辑器：在「表单」和「JSON」之间切换，JSON 和 Claude Code 的 `.mcp.json` 写法相同，改了立刻同步回表单；可以直接粘贴 README 里的配置，一次粘贴多个服务器就一起添加。说明、「每个会话单独运行」和给谁用（直接勾选数字员工）都在编辑器里。环境变量和请求头的值在编辑器里能看能改，清空后保存就删掉；这些值只返回给本机的 Janus 应用，网页读不到。
- 每个标签最下面是「推荐」：社区常用的 Skill（Anthropic、Superpowers、Matt Pocock、Vercel）和 MCP 服务器（Context7、DeepWiki、GitHub、Playwright 等），一键添加；需要 API key 的会打开填好其余内容的编辑器，告诉你去哪里拿 key。已经添加过的标为「已添加」。
- 去掉「自定义命令」类型的 Agent，Agent 只有 Codex 和 Claude Code；数字员工绑定了 Agent 就可以担任负责人。升级后，已有的自定义命令 Agent 会被删除，绑定它的数字员工改为没有绑定 Agent，用过它的旧任务仍能查看，但不能继续运行。

- The Resource Library has two tabs, Skills and MCP. Each starts with a short animation of how its router works: past 10 skills, they are combined into one `janus-skills` and read when needed; MCP servers sit behind one `janus-tools` entry, start on first use, are shared within a run, and stop when idle. The animation uses the names in your library; click a step to jump to it, or hide it.
- Added skills are grouped by source: one group per GitHub repository (with checking for updates, updating, and importing more of its skills), then local folders and skills written in Janus; groups fold. MCP servers are grouped into "for all digital employees" and "only for selected digital employees".
- A new MCP editor switches between a form and JSON in Claude Code's `.mcp.json` shape, kept in step as you type. Paste a README's config directly; pasting several servers adds them all. Description, "run once per session", and who gets it (tick digital employees directly) are all in the editor. Environment variable and header values can now be seen and changed there, and an emptied value is removed on save; these values go only to the Janus app on this Mac, never to web pages.
- Each tab ends with Recommended: popular skills (Anthropic, Superpowers, Matt Pocock, Vercel) and MCP servers (Context7, DeepWiki, GitHub, Playwright, and more), added in one click. One that needs an API key opens the editor with everything else filled in and says where to get the key. What you already have is marked Added.
- The custom command Agent type is gone: Agents are Codex or Claude Code, and a digital employee can lead once it is bound to an Agent. On upgrade, existing custom command Agents are deleted, the digital employees bound to one are left without an Agent, and past runs that used one can still be viewed but not continued.

## 2026.11.19.6

- 资源库里的 Skill 和 MCP 服务器默认给所有数字员工，不用再为某种工具单独建数字员工或改角色。每个会话只多出两个路由：Skill 不超过 10 个时逐个加载，更多时合并成一个 `janus-skills`，用到时再读；命令启动的 MCP 服务器由每个任务的 `janus-tools` 提供：用到才启动，同一个任务的数字员工共用一个进程（浏览器、终端这类会记住状态的服务器可以设成每个会话单独运行），闲置 10 分钟后停掉，在任务的工作目录（worktree）里、和 Agent 一样的隔离环境中运行；停止任务时连同它们派生的进程一起结束。添加或修改这类服务器时，Janus 会先在后台启动它一次，把需要的包下载好，资源库里显示「已准备好 · N 个工具」或启动失败的原因。负责人派出子任务后再调用资源库的工具，看板上会提醒它，交付时列为风险。有副作用或带凭据的工具可以关掉「给所有数字员工」，只给选中它的数字员工。新 Skill 默认给所有人，新 MCP 服务器默认只给选中它的数字员工，放开前会确认。升级后已有的资源按同样的默认值处理。
- 新增默认的「通用数字员工」，什么子任务都能接。它绑定 Agent 之后，新建工作区默认启用负责人加 3 个通用数字员工；原来的专职数字员工保留。负责人派出子任务后，资源库里的工具只用来查看。
- 资源库页面改为「Skill 路由」和「MCP 路由」两张卡片，收口的资源折叠在下面；每项一行，缺少的值用警示色标出，详情展开再看。收口资源给哪些数字员工，可以在数字员工编辑器里勾，也可以在资源库里勾。删除资源时一并从选了它的数字员工里去掉。Skill 的主要添加方式是把 GitHub 链接拖进或粘贴到链接框；MCP 服务器填写表单或粘贴配置添加，不再从 GitHub 仓库导入。GitHub 来源有更新时在页面顶部提示。
- 设置里的 ACP、Agent 和数字员工合并成一页「数字员工」：上面是 Agent 卡片，每张卡片带登录、检查和 ACP 适配器的版本与升级；下面是数字员工。
- 添加和编辑 Agent 只有「取消」和「创建」（编辑时是「保存」）两个按钮，保存后立即检查，进度显示在 Agent 卡片上。
- 去掉预设的 Agent 类型（DeepSeek、MiniMax、GLM over Claude Code）。用其他厂商的接口驱动 Claude Code 时，选 Claude 的 API Key，在环境变量里填厂商的地址和模型。已有的预设 Agent 升级后变成这样的 Claude Code Agent，原来的地址和模型变量都保留，但需要在编辑页重新填一次 API Key 并检查。

- Skills and MCP servers in the Resource Library now go to every digital employee by default, so you no longer create a digital employee or change a role just for one tool. Each session gets two routers: skills load one by one up to ten, beyond that they are combined into one `janus-skills` and read when needed; command-started MCP servers are served by each run's `janus-tools`: started on first use and shared by the run's digital employees (a server that remembers state, such as a browser or terminal, can run once per session), stopped after ten idle minutes, running in the run's working directory (its worktree) in the same sandbox as an Agent; stopping a task stops them along with the processes they spawned. When you add or change such a server, Janus starts it once in the background to download what it needs, and the library shows "Ready · N tools" or why it failed to start. When the lead calls a library tool after handing out subtasks, the board reminds it and the delivery lists it as a risk. Turn off "For All Digital Employees" on a tool with side effects or credentials to give it only to the digital employees that select it. New skills go to everyone and new MCP servers start selected-only; Janus asks before giving a server to everyone. Existing resources follow the same defaults after the upgrade.
- A new default "General Digital Employee" takes any kind of subtask. Once it is bound to an Agent, a new workspace starts with the lead and three general digital employees; the specialist digital employees remain. After the lead hands out subtasks, it uses the library's tools only to look things up.
- The Resource Library page shows two cards, Skill Router and MCP Router, with the selected-only resources folded below. Each item is one line, missing values are highlighted, and details unfold on demand. Selected-only resources can be ticked for digital employees in the employee editor or in the library. Deleting a resource also removes it from the digital employees that selected it. Skills are added mainly by dropping or pasting a GitHub link; MCP servers are added with a form or by pasting a configuration and are no longer imported from GitHub repositories. Updates to GitHub sources show at the top of the page.
- ACP, Agents, and Digital Employees in Settings are now one page, Digital Employees: Agent cards on top, each with sign-in, checks, and its ACP adapter version and upgrade; the digital employees below.
- Adding or editing an Agent has just Cancel and Create (Save when editing); saving starts the check right away, with progress on the Agent card.
- The preset Agent types (DeepSeek, MiniMax, and GLM over Claude Code) are gone. To run Claude Code on another vendor's API, choose Claude with an API key and set the vendor's address and models in the environment variables. Existing preset Agents become such Claude Code Agents after the upgrade and keep their address and model variables, but you need to enter the API key again in the editor and run the check.

## 2026.11.19.5

- Git 仓库上的每个任务都在自己的 worktree 里进行（放在 Janus 目录的 `worktrees/` 下），同一个仓库上同时跑几个任务也不会互相覆盖，你自己的工作目录不会被改动。worktree 里只有仓库跟踪的文件，加上仓库根目录 `.worktreeinclude` 列出的被忽略文件（例如 `.env`，和 Claude Code、Codex 用同一个文件）；依赖和构建产物由 Agent 在 worktree 里按项目自己的方式准备。
- 验收时，Janus 把任务的改动提交到 `janus/<任务>` 分支，什么时候合并由你决定；交付页和「团队与权限」页显示结果在哪个分支。提交不运行仓库的 Git 钩子，需要仓库或全局配置了提交身份。
- 创建任务前会提醒：工作目录里还没提交的改动不会带进任务；不是 Git 仓库的目录上已经有任务在跑时，两个任务会改同一批文件。确认后照常开始。
- 删除任务时一起删除它的 worktree，还没提交的改动先存成补丁，放在 Janus 目录的 `worktrees/deleted/` 下。
- 不是 Git 仓库的目录和以前一样，任务直接在目录里修改文件。

- Each task on a Git repository works in its own worktree (under `worktrees/` in the Janus folder), so several tasks on one repository no longer write over each other, and your own working directory is left alone. A worktree holds the tracked files plus the ignored files listed in the repository's `.worktreeinclude` (such as `.env`; the same file Claude Code and Codex use); the agents prepare dependencies and build outputs there the way the project does.
- When you accept a task, Janus commits its changes to the `janus/<task>` branch, and you decide when to merge it; the delivery and Team & Permissions show which branch holds the result. The commit skips the repository's Git hooks and needs a commit identity configured for the repository or globally.
- Before a task starts, Janus reminds you that changes not committed in your working directory are not brought along, or, in a directory outside Git, that another task already working there would edit the same files. You can continue anyway.
- Deleting a task deletes its worktree too; changes never committed are first saved as a patch under `worktrees/deleted/` in the Janus folder.
- Directories outside Git work as before: tasks edit the directory in place.

## 2026.11.19.4

- 负责人分工更清楚：目标小到一个人就能做完时，负责人自己做；一旦派出子任务，它就只做管理，不再自己改文件，也不接手做不下去的子任务，改为让原来的人返工、换人，或告诉你缺什么能力。派出后它如果还是改了文件，会在看板上提醒它，负责人的对话里显示一行提醒，交付时列为风险。
- 交付页标出改了文件、却没有独立验证的子任务（「没有独立验证」），概览里写明有几个；负责人的总结要说明这些子任务是怎么核对的。
- 你直接在某个协作者的会话里发消息、接管、交还、打断或让它以当前结果结束时，负责人会在看板上读到，不会按过时的情况安排工作，也不会把你的改动改回去。
- 负责人要求接着某个子任务原来的会话做、而那个子任务从来没开过会话时，会话标题写明「新开会话（这个子任务之前没有会话）」，负责人也会当场知道。
- 默认数字员工 PMO 的指令按上面的分工更新：没改过的自动换成新版，改过的在编辑器里提示新版，由你选择。

- Clearer roles for the lead: it does a goal itself only when one person can finish it. Once it hands out a subtask it only manages: it no longer edits files and does not take over a subtask that is stuck; it sends it back for rework, gives it to someone else, or tells you which ability is missing. If it still edits files after handing out work, the board reminds it, its conversation shows a note, and the delivery lists it as a risk.
- The delivery marks subtasks that changed files without an independent verification ("No independent verification") and counts them in the overview; the lead's summary has to say how it checked them.
- When you message, take over, hand back, interrupt or end a collaborator's session yourself, the lead reads it on the board, so it does not plan on stale facts or undo your change.
- When the lead asks to continue a subtask's earlier session but that subtask never opened one, the attempt header says "New session (this subtask had no session before)" and the lead is told right away.
- The default PMO digital worker's instructions follow this split: untouched ones move to the new text automatically; if you edited yours, the editor offers the new text and you choose.

## 2026.11.19.3

- 负责人让一个已完成的子任务返工时，会知道哪些子任务已经用了它的旧结果：正在执行的会在会话里收到「上游在返工」的通知，提醒它们用到的文件可能会变；正在执行的和已经完成的都列给负责人，由负责人决定要不要一起返工或停下。修订结论时也是同样的处理。

- When the lead sends a finished subtask back for rework, it now learns which subtasks already used the old result. Running ones get a note in their session that their upstream is being reworked and the files they use may change; both running and finished ones are listed for the lead, who decides whether to rework or stop them too. Amending a conclusion works the same way.

## 2026.11.19.2

- 独立验证判定没通过时，负责人可以让原来的子任务按验证意见返工，不再为修复另建子任务。返工默认回到这个子任务原来的会话，之前的上下文还在；负责人每次都要选择接着原会话做还是新开会话，一个数字员工可以为不同的子任务保留各自的会话。验证意见原样交给执行者，不经负责人转述。
- 返工完成后，验证者在自己原来的会话中复审，先核对上一轮指出的问题，再检查有没有改坏别的；复审通过后，被它挡住的子任务自动开始。
- 会话里每次尝试的标题写明它在哪个会话、为什么开始，例如「接着原会话 · 按 V1 的意见返工」「T1 返工后复审」，返工和复审在同一个会话卡片里接着显示。进展中，负责人的返工记为一条决定，写明选的会话、依据的验证意见和负责人的说明。

- When an independent verification rejects a subtask, the lead can send that subtask back for rework on the verification's findings instead of creating a new subtask for the fix. The rework goes back into the subtask's own session by default, with its earlier context. The lead chooses every time whether to continue that session or start a new one, and one digital worker can keep a separate session for each of its subtasks. The findings reach the assignee verbatim, without the lead restating them.
- Once the rework is done, the verifier checks it again in its own earlier session: first the problems it raised, then whether anything else broke. When the re-check passes, subtasks it was holding back start on their own.
- Each attempt in a session now says which session it is in and why it started, for example "Continues its own session · Rework on V1's findings" or "Re-check after T1 was reworked", so a rework and its re-check carry on in the same session card. In Progress, the lead's rework is recorded as a decision with the chosen session, the findings it acts on and the lead's note.

## 2026.11.19

- 协作者连续修改同一个文件、或者「改代码 → 跑测试」交替进行时，只要每次改的内容或测试输出在变，就不再被报为「原地打转」，负责人也不会因此被打断。真正卡住的循环照样会报告：参数和结果都没变的调用，包括反复跑同一个失败测试、只有耗时和时间不同的情况。
- 负责人等待看板时，只在子任务完成或者有需要它处理的事（提问、失败、阻塞、冲突等）时才被唤醒。「开始」「进展」这类只是告知的消息会跟着下一次唤醒一起送到，不会丢，也不再单独占用负责人的一轮和 token。
- 任务进行中，运行卡片上的耗时每秒走动，等你审批或回答时也一样。任务结束、回放或只读查看时，显示记录下来的耗时。

- When a collaborator keeps editing the same file, or alternates between changing code and running tests, it is no longer reported as going in circles as long as the edits or the test output keep changing, so the lead is not interrupted for it. Real loops are still reported: calls whose input and result do not change, including running the same failing test again where only the timings and times differ.
- While the lead waits on the board, it is woken only when a subtask finishes or something needs it (a question, a failure, a blocker, a conflict and the like). Informational messages such as starts and progress come along with the next wake-up. Nothing is lost, and they no longer cost the lead a turn and tokens of their own.
- While a task runs, the elapsed time on its run card ticks every second, also while it waits for your approval or answer. A finished task, a replay or a read-only view shows the recorded time.

## 2026.11.18.8

- 交付后用 `/goal` 推进新目标时，协作者的提问仍交给负责人回答，看板消息也照常推送给负责人；只有负责人空闲、等你的下一条消息时，还没回答的提问才转给你。之前第一个目标完成后，这些提问全部转给你。
- 同时给已交付或已中断的任务发两条消息时，两条都会送到负责人，只恢复一次会话。之前第二条可能丢失。服务重启后，「从中断处继续」也不会再误报「任务已被另一个 Janus 实例接管」。
- 回放时会话输入框显示「回放中」并只读，写下的草稿保留。之前在回放中点发送会清空草稿，消息也没有发出去。发送失败的消息会回到输入框。
- 服务在登录过程中重启后，Agent 卡片不再一直显示「等待登录」，可以重新登录。
- 配置检查进行中再次点检查，或者检查期间保存了 Agent，旧检查的结果不会再覆盖新的。检查没有完成时提示「检查没有完成」，不再显示没有原因的「检查未通过」。
- 在连接服务失败后点「重试」，退出 Janus 时仍会提醒还有正在执行的任务。
- 操作在服务重启时被打断，用同一个请求重试会提示无法确认是否生效，不再当作已成功。
- 删除任务时某个目录删不掉，排除原因后可以再删一次，不会留下删不掉的残余。
- 删除 Agent 后，用到它的数字员工的会话设置一并清空。
- 应用内更新在新版本移入失败时，旧版本完整放回原处并打开。

- After delivery, when a follow-up `/goal` has the lead orchestrate new work, collaborators' questions still go to the lead and board messages are still pushed to it. Only while the lead is idle, waiting for your next message, do unanswered questions come to you. Before, every question came to you once the first goal was done.
- Two messages sent at once to a delivered or interrupted task both reach the lead, and the session is restored once. Before, the second could be lost. After a restart, Resume Interrupted Run no longer wrongly says another Janus instance took over the task.
- While replaying, a session's message box shows Replaying and is read-only, and your draft stays. Before, sending during a replay cleared the draft without sending anything. A message that fails to send comes back to the message box.
- An agent card no longer stays on Waiting for sign-in after the service restarts in the middle of a sign-in; you can sign in again.
- Checking an agent again while a check runs, or saving the agent during a check, no longer lets the old check's result overwrite the new one. A check that did not finish now says so instead of reporting a failure with no reason.
- After Retry on a failed service connection, quitting Janus still warns you about tasks in progress.
- Retrying an action that a service restart cut off now says it cannot tell whether the action took effect, instead of reporting success.
- When a folder cannot be removed while deleting a task, you can delete it again once the cause is fixed; nothing is left behind.
- Deleting an agent also clears the session settings of the digital employees that used it.
- When an in-app update cannot move the new version in, the old version is put back whole and opened.

## 2026.11.18.7

- 每次打开 Janus 都会显示主窗口。之前只留着菜单栏图标、关掉窗口时退出 Janus，下次打开就只有菜单栏图标，没有窗口。

- Janus now opens its main window at every launch. Before, quitting while only the menu bar icon was showing meant the next launch showed just the menu bar icon and no window.

## 2026.11.18.6

- 完整磁盘访问和应用程序管理不再需要手动确认，Janus 会自动检测这两项是否已授权，和屏幕录制一样显示「已授权」或「未检测到授权」。之前点过的「已手动确认」不再算数：如果系统设置里打开的其实是更新前的旧 Janus，这里会如实显示未授权。引导会在检测到授权后自动进入下一项；检测不到时，卡片会说明怎样删除同名的旧记录、添加当前的 Janus.app。所有权限都已授权时，首次启动不再弹出引导。
- 同时创建的两个任务不会再因为编号相同而创建失败。
- 回复很快的 Agent 在连接检查中不会再被误报为「没有返回任何内容」。
- 会话选项的值为空白时会被拒绝，不再发给 Agent。

- Full Disk Access and App Management no longer ask you to confirm them by hand. Janus detects whether each is granted and shows Authorized or No Authorization Detected, as it already did for Screen Recording. Earlier manual confirmations no longer count: if the switch in System Settings belongs to the Janus from before an update, the page now says the permission is missing. The guide moves on once it detects a grant; when it cannot, the card explains how to remove the old entry with the same name and add the current Janus.app. When everything is already granted, the checklist no longer opens on first launch.
- Two tasks created at the same moment no longer fail on a duplicate id.
- A connection check no longer reports "no output" for an agent that replies very quickly.
- A session option with a blank value is refused instead of being sent to the agent.

## 2026.11.18.5

- 从这个版本起，Janus 用固定的证书签名，应用标识改为 `io.github.duoyuli.janus`。macOS 会把之后的每个版本当作同一个应用，屏幕录制、完整磁盘访问等授权在更新后不再丢失。从旧版本升级到这个版本时，权限引导会弹出，需要最后重新授权一次（包括通知），应用的语言、外观等偏好设置恢复默认；`~/.janus` 中的数据不受影响。之后的更新不再弹出权限引导。
- 屏幕录制已经在系统设置里打开、Janus 却检测不到时，权限页会说明原因并提供「重新打开 Janus」：macOS 要在应用重新打开后才让新授权生效；如果系统设置里打开的是更新前的旧 Janus，先在列表中删除它，再重新授权。

- Starting with this release, Janus is signed with a fixed certificate and its app identifier is `io.github.duoyuli.janus`. macOS treats every later version as the same app, so Screen Recording, Full Disk Access and other permissions survive updates. Upgrading from an earlier version shows the permission checklist for one last round of granting (notifications too), and app preferences such as language and appearance return to their defaults; your data in `~/.janus` is unaffected. Later updates no longer show the checklist.
- When Screen Recording is on in System Settings but Janus does not detect it, the permissions page explains why and offers "Reopen Janus": macOS applies a new grant only after the app reopens, and a switch left over from the Janus before an update has to be removed and granted again.

## 2026.11.18.4

- 升级后第一次启动时，Janus 自动把已有数据升级到新版本：先把数据库备份到 `~/.janus/backups/`，再更新数据结构，例如去掉数字员工和历史任务中已经不用的「定位」字段。想先看看会改什么，可以运行 `janus migrate --dry-run`。
- 默认数字员工的职责和指令随版本更新：没改过的自动换成新版；改过的保留你的内容，并在编辑器中提示有新版，可以选择「采用新版」或「保留我的」。
- 应用连接到其他版本的 Janus 服务时（例如还在运行的旧服务）会提示，并可以一键停止旧服务、改用应用自带的服务，避免数据没有升级。
- 旧版本的 Janus 不会打开已经升级过的数据；要退回旧版本，请先从 `~/.janus/backups/` 恢复升级前的备份。

- On the first start after an upgrade, Janus upgrades your existing data: it backs up the database to `~/.janus/backups/` and then updates the stored data, for example removing the unused Role field from digital employees and past tasks. Run `janus migrate --dry-run` to preview the changes.
- The default digital employees' responsibilities and instructions now update with each release. Text you never edited moves to the new version. Text you edited stays yours, and the editor offers the new version with "Use the New Version" and "Keep Mine".
- When the app finds a Janus service of another version running (for example an old service still in the background), it says so and can stop that service and start its own, so your data does get upgraded.
- An older Janus will not open upgraded data. To go back to an older version, first restore the pre-upgrade backup from `~/.janus/backups/`.

## 2026.11.18.3

- 数字员工编辑器中，「可以担任负责人」移到职责下方。职责和指令的说明更简洁；指令的说明对所有 Agent 统一，表示它会作为系统提示词交给 Coding Agent。
- 重写了默认数字员工的职责和指令。职责写明适合派给它的工作；PMO 按目标规模选择流程，小目标直接派给合适的人，并按职责而不是名字找人；研究要求注明来源和日期，PRD 的功能和验收标准都编号，研发先读项目约定并运行检查，质量工程师独立验证时只检查不改文件。已有的默认数字员工不会自动更新。

- In the digital employee editor, "Can lead" now sits under Responsibilities. The notes under Responsibilities and Instructions are shorter, and the Instructions note is the same for every Agent: the instructions are given to the coding agent as its system prompt.
- The default digital employees have rewritten responsibilities and instructions. Responsibilities say what work suits each one. The PMO picks a process by goal size, sends small goals straight to the right person, and finds people by responsibility rather than name. Research cites sources with dates, PRDs number features and acceptance criteria, engineering reads project conventions and runs checks, and QA does not edit files when it verifies. Existing default digital employees are not updated automatically.

## 2026.11.18.2

- 「macOS 权限」和「更新」并入「通用」设置。侧栏的「可以更新」和菜单中的「检查更新…」直接打开「通用」中的更新部分。切换外观后，语言下拉框会立即跟随。
- 数字员工没有选择权限模式时，Codex 默认使用 Full access，Claude Code 默认使用 Bypass permissions，执行目标时不再停下来等待审批。需要审批时，可在数字员工的「权限」中改选其他模式。
- 负责人只按名称和职责了解协作者，不再看到协作者使用的 Agent、模型、权限模式或 token 用量。数字员工编辑器删除「定位」，在职责下说明它的作用；指令和资源移到前面，Agent、模型和权限放在一起。

- macOS Permissions and Updates are now part of General settings. "Update available" in the sidebar and "Check for Updates…" in the menu open the update section there. The language menu follows the new appearance as soon as you switch it.
- When a digital employee has no permission mode selected, Codex runs in Full access and Claude Code in Bypass permissions, so goals no longer stop for approvals. To require approvals, choose another mode under the digital employee's Permissions.
- The lead knows collaborators only by name and responsibilities. It no longer sees their Agent, model, permission mode or token usage. The digital employee editor drops the Role field and explains what Responsibilities is for. Instructions and resources come first, and the Agent, model and permissions are grouped together.

## 2026.11.18

- 「通用」设置支持切换简体中文、英文和应用外观。导入本机 Skill 时，可以从一个父目录预览并勾选多个 Skill；达到扫描上限时会提示如何找到其余条目。
- 工作区可以为同一角色配置多个并发槽位。负责人能收到看板进展和协作者的拆分请求，返工或后续任务可以续接原会话。
- 独立验证会给出通过、拒绝或证据不足的判定。修复任务直接收到未通过项和证据。服务重启后，先前受阻的下游任务继续等待。
- Token 参考值只用于观察用量，超过后所有 Agent 和任务照常运行。续接会话按新增费用计入各任务，单轮异常结束时可从本地 Claude 会话日志补齐该轮用量。
- 长任务没有新事件时，收件箱复用已有条目。达到费用上限的 Run 随后交付时，预算待办自动撤回，转为等待验收。

- General settings now let you switch between English and Simplified Chinese and choose the app’s appearance. You can preview and select several local skills from one folder. If the scan reaches a limit, the preview tells you how to find the remaining items.
- Workspace roles can run several subtasks concurrently. The lead receives board updates and requests to split work. Follow-up tasks and retries can resume an earlier session.
- Independent checks report an approved, rejected or inconclusive verdict. Repair tasks receive the failed checks and their evidence. Downstream work held by a verdict stays on hold after a service restart.
- The token reference is for reporting only. Agents and tasks keep running after usage crosses it. When a session is reused, each task is charged only the increase in reported cost. If a turn ends abnormally, Janus can recover its usage from the local Claude session log.
- The inbox reuses existing entries when long runs have no new events. When a run delivers after reaching its cost limit, its budget request clears and the delivery is ready for acceptance.

## 2026.11.17.5

- 设置新增「macOS 权限」，集中处理完整磁盘访问、应用程序管理和屏幕录制。点击「一键开始授权」按顺序打开授权入口，每一步都可以跳过。
- 首次安装和升级后自动显示权限清单，同一安装版本不重复提醒。升级后清除旧的手动确认，回到应用时刷新可查询的权限状态。
- 完整磁盘访问和应用程序管理由用户在系统设置中确认，显示「已手动确认」；屏幕录制使用系统检查与申请，只有检测到授权才显示「已授权」。独立服务或其他终端启动的 Agent 可能需要单独授权。

- Settings now includes a macOS permissions page for Full Disk Access, App Management and Screen Recording. One button starts the authorization steps in order, and each step can be skipped.
- A permission checklist appears after installation or an update, without repeated reminders for the same installed build. Updates clear earlier manual confirmations, and returning to the app refreshes permissions that macOS allows Janus to check.
- Full Disk Access and App Management require confirmation in System Settings and are labelled as manually confirmed. Screen Recording uses the system check and request APIs and is labelled as authorized only when detected. Agents started by a separate service or another terminal may need their own authorization.

## 2026.11.17.4

- 任务可以删除了：运行页工具栏右侧的删除按钮、侧栏任务记录的右键菜单和「任务」菜单都能删除一个任务。删除前会说明它的事件记录、子任务、产物和日志会从这台电脑删除且不可恢复，工作目录中的文件不受影响；勾选「不再提醒」后，之后点删除直接执行。正在进行的任务要先停止才能删除。
- 会话往上翻看时停在原处：新回复不再把对话拉回底部，底部出现「回到最新」（有新内容时写「有新消息」），点一下回到最新并继续跟随；停在底部时照常跟随新回复，发送消息后也回到最新。
- 长任务的页面更流畅：会话和子任务的执行轨迹只构建看得到的行，Agent 回复的 Markdown、审计日志和事件文字的处理不再每次重新编译正则，运行中任务的状态推导移到后台线程，侧栏和收件箱没有变化时不再每 5 秒重绘。在 4,800 条事件的任务上，负责人对话每收到一条新事件的重绘从约 43 毫秒降到约 11 毫秒。
- 最低系统要求提高到 macOS 15：Janus 只支持最近三个 macOS 大版本（15、26、27），仍在 macOS 14 上的 Janus 不会收到这次更新。

- Runs can now be deleted: the trash button at the right of a run's toolbar, the context menu on a task record in the sidebar, and the Task menu all remove one. A warning says its event log, subtasks, artifacts and logs will be removed from this Mac and cannot be recovered, while files in the working directory stay put; ticking "不再提醒" (don't ask again) makes later deletions immediate. A run that is still working must be stopped first.
- Scrolling up in a conversation now keeps your place: new replies no longer pull it back to the bottom. A "回到最新" (back to latest) button appears, reading "有新消息" (new messages) once something has arrived; it takes you back and resumes following. At the bottom, the conversation follows new replies as before, and sending a message also brings you to the latest.
- Long runs are smoother: conversations and a task's trace build only the rows in view, agent replies in Markdown, the audit log and event text no longer recompile their patterns on every draw, a live run's state is derived off the main thread, and the sidebar and inbox no longer redraw every five seconds when nothing changed. On a run with 4,800 events, redrawing the lead's conversation for each new event went from about 43 ms to about 11 ms.
- Janus now requires macOS 15 or later, supporting the three latest major versions of macOS (15, 26 and 27); copies running on macOS 14 are not offered this update.

## 2026.11.17.3

- 工作台（任务页）默认只保留一屏能回答「到哪一步、要不要我处理」的内容：运行卡片压成一行摘要（子任务进度、token、费用、耗时、上下文），用量明细、交付里的逐条验收和进展时间线都改为页内展开；交付的运行级风险默认列出前 5 条，验收操作移到首屏；进展移到负责人对话上方并默认收起。
- 检查器按状态选择默认页签（还没有子任务时显示团队），对话和检查器的高度随窗口变化。
- 子任务页去掉「子任务用量账单」卡片，右列直接显示验收标准。

- The workbench (a run's page) now opens on what needs attention: the run card is a single summary line (task progress, tokens, cost, time, context), and the usage ledger, per-task acceptance evidence and the progress timeline unfold in place. Run-level risks show the first five with an expand-all link, the accept action sits on the first screen, and the timeline moves above the lead's conversation, folded by default.
- The inspector picks its first tab by state (team before any task exists), and the conversation and inspector heights follow the window.
- The task page no longer shows the task usage bill; its right column starts with the acceptance criteria.

## 2026.11.17.2

- 审阅 diff 时显示未跟踪新文件的内容，中文文件名也能正确对应：新任务的 diff 直接记录文件内容和新增行，旧 diff 从工作目录读取当前内容并标注；可以直接对新文件的行写审阅意见。

- The diff review now shows the content of new files Git does not track, including files with non-ASCII names: new tasks record the content and added lines in the diff, and older diffs are filled from the working tree and labelled. Lines in a new file can be reviewed and commented on.

## 2026.11.17

- 修复目标输入框和会话输入框在使用中文等输入法时偶尔吞字：输入法还在组合候选时，界面刷新不会再覆盖输入框内容，正在输入的字不会消失。
- 外部填入文字（例如点示例目标）时保留光标位置；输入法组合期间按 ⌘↩ 不再发送尚未上屏的内容。

- Fixed characters sometimes disappearing while typing with an input method in the goal and message boxes: a redraw no longer overwrites the field while a composition is in progress.
- When text is filled in from elsewhere (for example by choosing an example goal), the caret stays where it was; ⌘↩ no longer sends a draft while the input method is still composing.

## 2026.11.16.5

- 深色主题换成 Zed One Dark 的中性灰和柔和蓝：内容区 `#1e2227`、卡片 `#282c34`、侧栏 `#21252b`、品牌蓝 `#61afef`，状态色同步调整；浅色主题不变。

- The dark theme now uses the neutral grays and soft blue of Zed One Dark: content area `#1e2227`, cards `#282c34`, sidebar `#21252b`, brand blue `#61afef`, with the status colors adjusted to match. The light theme is unchanged.

## 2026.11.16.4

- 修复应用内更新后停在「正在重新打开…」：退出被窗口上的面板挡住时，5 秒后结束进程，安装脚本可以继续替换并重新打开。
- 更新不再弹任何浮层：版本、是否最新、发布说明、下载大小和「更新到 …」都在设置 › 更新 页面里展示，点击直接开始；侧栏和菜单里的「可以更新 / 检查更新」也打开这一页。

- Fixed in-app updates stopping at "Reopening…": when a panel on the window blocks quitting, the process now ends after 5 seconds so the install script can replace the app and reopen it.
- Updates no longer show any overlay. The version, whether it is the latest, the release notes, the download size, and "Update to …" are all on the Settings › Updates page, and clicking starts the update directly. "Update available" in the sidebar and "Check for Updates" in the menu open the same page.

## 2026.11.16.3

- 工作区里的负责人只能从开启了「可以担任负责人」并绑定 Claude Code 或 Codex 的数字员工中选择；其他数字员工不再显示负责人选项，保存和启动任务时也会校验。
- 应用图标换成 Janus 的双面门；菜单栏显示同一个标记，有待你处理的事项时在旁边显示数量。
- 界面把 Run 叫「任务」，Run 里的执行项叫「子任务」，空状态、侧栏、账单、事件说明和内置提示词都统一了叫法。

- A workspace's lead can only be chosen from digital employees that have "can lead" turned on and are bound to Claude Code or Codex. Other digital employees no longer show the lead option, and the rule is also checked when saving a workspace and when starting a task.
- The app icon is now Janus's two-faced gate. The menu bar shows the same mark, with a count beside it when something is waiting for you.
- The interface calls a run a "task" and the items inside a run "subtasks". Empty states, the sidebar, bills, event descriptions, and the built-in prompts all use these names.

## 2026.11.16.2

- 设置改为 ACP、Agent、资源库、数字员工、用量账单、更新六个分类，ACP 排在第一位。
- 角色统一显示为「数字员工」，主控统一显示为「负责人」；按钮、提示、收件箱、工作区设置和内置提示词都使用新名字。
- 资源库的类型改用 Skill 和 MCP，和 Agent 生态里的叫法一致。
- 新增「更新」面板：显示当前版本、是否已是最新、上次检查时间，可以查看更新内容或立即检查更新。

- Settings now has six sections: ACP, Agent, Resource Library, Digital Employees, Usage Bill, and Updates, with ACP first.
- Roles are shown as "digital employees" and the controller as the "lead". Buttons, hints, the inbox, workspace settings, and the built-in prompts use the new names.
- Resource library types are now called Skill and MCP, matching the names used across the agent ecosystem.
- Added the Updates panel: it shows the current version, whether it is the latest, and when it was last checked, and lets you read the release notes or check for updates right away.
