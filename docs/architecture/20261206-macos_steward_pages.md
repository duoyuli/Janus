# macOS 应用的管家页

本文记录 macOS 应用里管家的页面：对话和它开头的草稿，简报，跟进，转交，上下文页的信息源、连接的账号、Wiki 和操作记录，以及「设置 › 管家」。管家本身的规则见[管家](../domains/20261202-steward.md)，其他页面见 [macOS 应用的页面](20261206-macos_screens.md)和 [macOS 应用的设置](20261217-macos_settings.md)。

<a id="steward"></a>
## 管家的页面

[管家](../domains/20261202-steward.md)（`JanusSteward/StewardView.swift`、`JanusSteward/StewardPages.swift`、`JanusSteward/StewardParts.swift`、`JanusSteward/StewardWiki.swift`、`JanusSteward/StewardWikiRemote.swift`、`JanusSteward/StewardFollowUps.swift`、`JanusSteward/StewardWechat.swift`、`JanusSteward/StewardTeams.swift`、`JanusSteward/StewardTidy.swift`、`JanusSteward/StewardConnect.swift`、`JanusSteward/StewardStore.swift`、`State/AppStore+Connect.swift`）。各页面分在下面几个子章节：

- [入口与设置好之前](#steward_entry)：侧栏里的入口、设置好之前的两步、工具栏的页面分段。
- [对话](#steward_chat)：对话卡片、要你处理的草稿和收拾方案、消息、输入框。
- [简报](#steward_briefs)、[跟进](#steward_follow_ups)、[转交](#steward_handoffs)：工具栏的其余几页。
- [上下文与信息源](#steward_sources)、[连接的账号](#steward_connect)、[Wiki 和操作记录](#steward_wiki)：上下文页的三块。
- [设置 › 管家](#steward_settings)：管家整体的设置。
- [端到端测试](#steward_e2e)：管家页的端到端场景。

<a id="steward_entry"></a>
### 入口与设置好之前

- **从哪里看到**：侧栏「收件箱」下面单独一组「管家」，里面一行写管家的名字（`StewardButton`，视图的 `name`：用户在「设置 › 管家」里起的，没起叫 Janus；窗口标题和对话页头也用它），不属于团队和对话；管家在干活时有绿色小圆点。应用启动时读一次管家视图（`GET /api/steward?lang=`），之后全局事件流的 `steward` 通知它再读；页面上的每一块都来自这个视图，应用不自己算。
- **设置好之前**：模型或密钥没配好时（视图的 `setup.step` 为 `model`），页面只有三步的进度和模型表单（接口类型、地址、模型、密钥；接口类型的选项、每项请求的路径和地址、模型的占位文字都由视图的 `setup.apis` 给出）；密钥存过后输入框只写「已保存，留空不改」。存好后到第二步「同意读取」：一张卡片说明信息源里有大量隐私、会发给配置的模型接口（写出地址）、存在本机不加密、管家不能发送和删除，「我知道了，同意」之后才收集和干活；「改模型设置」回到表单。这两步时工具栏里没有页面的分段。
- **页面和入口**：设置好之后，窗口工具栏正中是一个分段控件（`AppStore.stewardPage`）：对话、简报、跟进、上下文、转交，和任务页的「工作台 / 审计日志」是同一种控件。管家页放它读的和写的：信息源、操作记录和 Wiki 在「上下文」，简报在「简报」，跟进在「跟进」，派出的任务和开的对话在「转交」；和哪一页的功能连在一起的设置就在那一页上：什么时候写简报在「简报」，归纳间隔和每晚几点回看在 Wiki 上，通知收哪些应用、账号「想收什么」和多久收一次在各自的卡片上，能给哪些团队起草在「转交」；管家整体的设置（名字、模型、微信、资源库、隐私）在「设置 › 管家」（见下文），管家页上没有设置的弹窗和齿轮。操作记录和 Wiki（它对你的了解）是偶尔才看的，不占工具栏的一格，和信息源一起放在上下文页，按「读什么 → 做了什么 → 沉淀下什么」排。

<a id="steward_chat"></a>
### 对话

管家的对话页和「对话」页同一个框架（`ChatView`）：窗口中间一列（最宽 980），上面一行是管家（`StewardIdentity`：头像、衬线的名字、一行灰字写模型和视图的 `glance`；连过微信时右边写微信的状态，点它打开「设置 › 管家」的「微信」一节），下面是对话卡片：

- 卡片头写「对话」，管家在干活时有「在干活」胶囊，右边是去跟进页的按钮（`StewardFollowUpsButton`）：清单图标和视图的 `followUps.line`（「2 条要跟进 · 1 条过期」），有过期的时用红色。
- 卡片头下面像对话的计划条一样放要你处理的（`StewardStrip`，都没有时不显示）：先是管家起草、等你确认的目标（视图的 `teams.drafts`，`StewardDraftLine`），每份一行，「等你确认」、标题、交给谁（`to`）和时间，右边「不用了」「改一下」「派出」；「改一下」打开 `StewardDraftSheet`（`StewardStore.stewardGoalDraft`，标题是服务端写的 `sheetTitle`，副标题是起草的时间）：对话的草稿先是「在哪里做」（新的空目录、页面给的 `projects`、选择文件夹）和「和谁」（Agent 或数字员工）两个菜单，再是可改的目标、你的原话、管家补充的背景，底栏「不用了」和「派出」（带改过的目标，对话的还带文件夹和和谁），见[管家：团队](../domains/20261206-steward_projects.md#teams)和[对话](../domains/20261206-steward_projects.md#chats)。再是等你确认的收拾方案（视图的 `today.tidyPlans`，`StewardPlanLine`），每份一行，「等你确认」、收拾哪个文件夹、方案的一句和时间，右边「不用了」「看看」；「看看」打开 `StewardPlanSheet`（`StewardStore.stewardPlan`）：标题、为什么，按类分组的改动（每组一个勾选框和这组的一句，展开后每项一个勾选框）和「不会做的」几行，底栏「取消」「不用了」和「全部执行」（去掉了几项时写「执行选中的 N 项」），执行的结果（做了几项、跳过的和原因）在提示条里，见[收拾文件夹](../domains/20261206-steward_sources.md#tidy)。跟进不在这里，在跟进页。
- 消息：最近 7 天的按天分隔。你说的是右边的气泡；管家的回答和 Agent 在对话里的一样不套气泡，上面一行是头像和名字，正文铺开（最宽 `SessionRhythm.reading`），下面一排小标签列出这次记下的（Wiki 的修改、跟进），能撤销的带「撤销」。还没有信息源时最上面是一张品牌色的 `EmptyState`，「去加信息源」去上下文页的信息源。消息带 `images` 时在文字上方画一排 96 点的缩略图（`StewardImages`，由 `GET /api/steward/images/{消息}/{n}` 读出），点开看大图，能缩放（见[界面约定](20261206-macos_ui_conventions.md#overlays)）；对话里的 Agent 在干活时最下面写 `working`，有 `workingSince` 时后面每秒更新已用的时间，如「正在想… · 3 分 30 秒」（`StewardConversation.workingLine`，时长用 `L.dur`，和任务里一轮的「正在工作」一样），它出错时写 `failure`；后台的归纳、收集不在对话里显示。写了一份简报的那一行（`kind` 为 `brief`）和跟进到期的提醒（`due`）画成一行小字（`StewardNoticeLine`）：前面是图标（简报是文稿，到期是琥珀色的闹钟），简报那一行右边有「查看」，点了去简报页打开那一份（`parts.brief`）。管家派出的任务的提问、等你处理的请求、交付、失败和停止，和管家开的对话每一轮最后说的话，是 `team` 种类的消息，画成左边一道蓝色的卡片（`StewardTeamCard`）：团队或对话、种类和编号（「提问 #2」「回复」）、标题、正文、「打开任务」或「打开对话」（`parts` 带 `run` 或 `solo`），发到微信的写发出去没有。
- 卡片底部是输入框（`StewardStore.stewardDraft`，离开页面也留着），提示「发消息给 <名字> · ⌘V 贴截图 · <发送键> 发送」；能粘贴或拖入图片（`StewardStore.stewardImages`，和任务的输入框同一个 `Composer`，检查也相同），可以只发图片，发送失败时文字和图片都放回输入框。下面一行是「你说的它会记进 Wiki，在「上下文」的「Wiki」里随时能改」，右边是「清空对话…」（先确认，说明记下的东西都留着；没有消息或正在回答时不可用）和「发送」；模型写在对话上方名字下面，简报有自己的页，都不在这一行。

<a id="steward_briefs"></a>
### 简报

除对话外的几页都在窗口中间同样最宽 980 的一列里，上面是 `PageHeader`。

页头有每日简报的按钮和「现在写一份」（马上请管家写一份）。按钮写服务端给的 `setup.briefLine`（「每天 08:30」或「每日简报已关闭」），点开是一个小面板（`StewardSchedule`，`StewardPanels.scheduleOpen`）：「每天写一份」开关、选钟点的「时、分」两个菜单（`ClockPicker`，和值班的表单共用，开关关着时不显示）、「按 Janus 的时区（…）」，下面是「简报同时发到」，每个 `setup.briefTo` 一行开关和说明（现在只有微信，`enabled` 为假时开关不可用），点「保存」把时间和这些开关一起存，「取消」不改；关着时打开用默认的时间（`setup.briefDefault`）。左边按日期列出每一份，右键可以删除；右边是选中的那份（`StewardStore.stewardBrief`）：时间和收进了什么、发到微信没有（`brief.sent`，选了发到微信时才有）、正文；正文下面三块，各自有内容才出现（`StewardBriefBlocks`）：「可以派出去的」（`brief.send`，和跟进页同一行，只能派）、「要你看一眼的」（`brief.review`，建议的卡片 `StewardSuggestionRow`：哪一页、你写的、它建议改成的和为什么，「采纳」「不用」）、「Wiki 的变化」（`brief.changes`，谁、改了什么、时间和「看」，点了打开那一页）；然后是它做了什么、「那天之后」；「就这份问它…」把「关于某天的简报：」填进输入框回到对话，右下的「删除」先确认再删（`StewardStore.dropStewardBrief`）。

<a id="steward_follow_ups"></a>
### 跟进

跟进页（`StewardFollowUpsPage`，`JanusSteward/StewardFollowUps.swift`）：页头的说明是视图的 `followUps.note`。「要跟进的」一张卡片列出 `followUps.open`，没有时写「没有要跟进的事」；有处理过的时下面是「处理过的」（`followUps.settled`，最近 30 天完成、撤销的和管家关掉的）。每条一行（`StewardFollowUpRow`）：勾选框（勾上是完成，完成的取消勾选是重新打开；撤销和管家关掉的在这里画一个灰色图标）、文字（完成的划掉，处理过的灰色）、Janus 记的写来源（`sourceLabel`，「项目记忆整理」）、截止时间（过期的红色）、相关的 Wiki 页、服务端写的了结方式（`closed`）；开着、没交出时右边是一个主按钮和「交给…」菜单（`StewardSendButton`：「团队」一节列出 `sendTo`，下面是「数字员工或 Agent…」）。主按钮是服务端建议的去处（`suggest`：「交给 招聘顾问」，开一个和它的对话），没有建议、管家认出了团队时是「派给 <团队>」；「数字员工或 Agent…」默认和建议的数字员工，没有时和 `followUps.chat.with`。点了打开 `StewardFollowUpSendSheet`（`StewardStore.stewardSend`，去处是 `FollowUpTo`：团队，或对话的文件夹和和谁）：Janus 写好的目标放在可编辑的框里；交给对话时上面还有「在哪里做」和「和谁」两个菜单（`StewardChatPlace`，和草稿的表单共用，文件夹来自 `followUps.chat.projects`，默认新的空目录，和谁默认是打开表单时选的），按钮是「取消」和「派出」或「开始对话」；交出后写交给了谁和它现在的状态（`sent.to`、`sent.line`）和按钮（`sent.open`：「看任务」或「看对话」）；开着的还有「撤销」（不算跟进，管家以后不再记），撤销和管家关掉的有「重新打开」；最右边的 × 删除。见[管家：跟进](../domains/20261206-steward_projects.md#follow_ups)。

<a id="steward_handoffs"></a>
### 转交

转交页（`StewardTeamsPage`，`JanusSteward/StewardTeams.swift`）：画视图的 `teams`，分三节。「怎么转交」是一张卡片，按编号列出服务端写的几步（`flow`）；「哪些团队可以协作」下面是服务端写的说明（`note`：管家看到什么、档位管什么），每个团队一行，名字、所选那档的说明和两段的选择（不能派、先问我，`choices`），选了即保存（`PUT /api/steward/settings` 的 `teams`，只改这一个团队）；团队下面一张卡片是「其他任务的动静也告诉我」的开关（`StewardSwitch`，视图的 `otherRuns`，切换即保存 `otherRuns`）；「最近转交的」列出最近 7 天派出的任务和开的对话（`dispatched`），每行标题、交给谁、从哪里说的和时间，右边是服务端给的状态胶囊，点它打开任务（`run`）或对话（`solo`），没有时写「还没有转交过」。派出的任务状态变了，全局事件流的 `steward` 通知让它重读。见[管家：团队](../domains/20261206-steward_projects.md#teams)。

<a id="steward_sources"></a>
### 上下文与信息源

- 上下文（`StewardBackstagePage`）：页头（「它读哪些地方、做了什么、沉淀下什么」）下是一排三张卡片，按先后用箭头连起来：信息源、操作记录、Wiki，每张写服务端给的一行（视图的 `backstage`：几个在读、今天做了几次、Wiki 有几页）；点一张，下面换成那一块（`AppStore.stewardBackstage`，默认 Wiki），选中的那张用品牌色描边。每一块先是一行灰字说明它是什么，右边是这一块能做的事。
- 信息源（`StewardSources`）：一栏。标题「在读 · N」后面紧跟「添加」和「现在收一遍」（字和置灰都照视图的 `look`：收的期间写「正在收…」，后台在归纳时写「归纳中」）。菜单和下面的卡片都按视图的 `setup.parts` 分四组（这台 Mac、Apple 应用、账号、服务），每项前是它的图标（`SourceMark`：本机的文件夹、终端、日历、提醒事项、备忘录用 macOS 自己的应用图标，系统通知是红底白铃铛，GitHub、Gmail、Notion 是放在同样底板上的标志，自己的 MCP 服务器是灰底的服务器）；`added` 的项置灰，会话那一项带 `source` 时选目录加到已有的卡片上，卡片随之展开，新加的目录闪一下底色（`StewardPanels.freshFolders`）。每组标题旁写 `how`，组里一个信息源一张卡片，`hint` 不为空时最后一行虚线框写提示和能加的项（点了直接加）。卡片总是写名字、条数和上次收集的时间或错误、开关和「…」（移除；文件夹还有「在 Finder 中显示」）；点名字前的箭头展开它自己的设置（`StewardPanels.sourcesOpen`，默认收起）：文件夹写它的路径，下面一行是收拾（`FolderTidy`，视图的 `sources[].tidy`）：「让管家收拾」和一个菜单（不收拾、每天、每周，选了即保存），旁边写服务端给的一行，有方案在等时右边是「看看收拾方案」，选了每天或每周时是「现在收拾」（后台有事在做时置灰，`tidy.busy`），悬停写它做什么、不做什么；Agent 会话先列 Janus 自己的「Janus 对话」「Janus 任务」（不是目录：名字后标着「Janus 数据库」，再写读其中的什么，路径在悬停提示里），再列读哪些目录，每个可以去掉（去掉的 Janus 会话在底部有「加回「…」」），「添加目录…」选任一 Agent 的根目录、另一个 profile 的目录或存记录的目录，只把路径发给服务端，由它认是谁的（打开面板显示隐藏文件夹，说明文字由服务端给，即视图的 `sessions.pick`）；系统通知的卡片出现时（收起着也读）读通知中心里有通知的应用（`StewardStore.notificationApps`，服务端不列 Janus 自己和红线以内的应用），每个应用一行，写名字和条数，右边是收集的开关（`NotificationApps`，开着的是视图的 `sources[].apps` 里有的），切换即保存（`{app: {app, collect}}`，只改这一个应用）；上面是服务端写的说明（`apps` 接口的 `note`：收进的通知存在哪、归纳时发给哪个模型）；多于 8 个时收起其余的，读不到时写原因，有「打开权限设置」（「设置 › 权限」）和「再读一次」。卡片按信息源的 id 区分，收集改了状态那一行时不会重建卡片。

<a id="steward_connect"></a>
### 连接的账号

上下文页信息源里连接的账号：

- 连接的账号（见[管家：连接的账号](../domains/20261206-steward_sources.md#connectors)）：卡片的状态胶囊和后面一行是服务端写的 `connector.status`（在收、第一遍、需要登录、受限、连不上、新工具、只查、暂停），需要登录或连不上时右边是对应的按钮（重新登录、再试一次），卡片描边跟着状态变色；收起时再写今天收进的一行。展开后（`ConnectorDetails`）按行写怎么用（只在自己的 MCP 服务器上：服务端给的 `use.line`，右边是「也收」开关，切换走 `PUT /api/steward/sources/{id}` 的 `uses`）、收什么（`collects`，收集的账号和自己的服务器没有这一行）；外部账号下面是「想收什么」（`ConnectorWant`：服务端给的文字、占位的默认说法和说明，改了出现「还原」「保存」，保存走 `PUT /api/steward/sources/{id}` 的 `want`）；「多久收一次」（服务端给的 `every`：选项的小菜单，选了就走 `PUT /api/steward/sources/{id}` 的 `every`，后面是说明）；今天（收进的条数，「看跳过的」列出收集的 Agent 最近 7 天跳过的标题、原因和时间，`StewardPanels.skippedOpen`，每行右边是「以后收这类」，带这一条的 `key` 调 `collect-kind`）、最近收进（带「原文」链接）、发给模型（`egress`、`model`）、回答时能查的工具和不能用的几个、账号（登录的账号和时间、退出登录，先确认）。「…」里另有「改想收什么…」（只在收集的外部账号上）、「重新登录…」，重新打开时表单的标题是服务端给的 `title`（「修改「名字」」），移除的确认写明登录一起删、去哪里撤销授权（`revoke`）。
- 连接的表单（`StewardConnectSheet`，`StewardStore.stewardConnect`）：上面是这个账号的图标、标题和一行说明，下面是服务端给的几步（`steps`，点过的能点回去），底栏「上一步」「取消」和主按钮（`StewardStore.connectNext`：第一步之后先 `POST /api/steward/connect` 开始，最后一步保存）。每一步画服务端的连接视图：看清楚（`say`：会读什么、不读什么、经过谁）、应用专用密码（Gmail：去 Google 的应用专用密码页的链接、邮箱和密码两个输入框；主按钮先 `PUT /api/steward/connect/{flow}` 验，验过才往下走，错了写服务端的原因）、登录（`POST …/login` 给的地址在浏览器打开，回到本机后全局事件流的 `steward` 通知让表单重读）、想收什么（`ConnectWant`：名字、`want` 的文字框，预填服务端给的说法，下面是说明；有工具时接着是回答时能查的工具）、预览（进这一步时 `POST …/preview`，写收进几条、跳过几条，会收进的和会跳过的各几条，以及这一步调用了模型、什么都没存的说明）、地址（自己的服务器：地址，或粘贴一段 JSON 配置）、检测、工具（只读的能勾，其余灰着写原因）、怎么用（自己的服务器：名字，「只查不收」或「也收」，选了也收时写「想收什么」）。关掉表单就放弃这次连接（`DELETE …/connect/{flow}`）。对话里管家回答时查过的连接，在回答下面写成小标签（消息的 `looked`）。

<a id="steward_wiki"></a>
### Wiki 和操作记录

上下文页的另外两块：

- Wiki（`StewardWiki`，它对你的了解写成的 Wiki）：最上面一行是服务端写的归纳状态（`wiki.status.line`：「HH:MM 归纳过 · 下次 HH:MM」），后面的链接按钮「现在归纳」（`POST /api/steward/organize`，`busy` 时不可用）；后台的归纳、回看或合并出过错时，下面一条红色的提示写 `wiki.status.failure`，那件事下次做成后消失；右边「新建页」（页名和种类，种类来自 `wiki.kinds`）和「…」：「在 Finder 中显示」。下面一行和信息源的说明一样是小字：先是多久归纳一次的小菜单（服务端给的 `setup.organizeChoices`：15 分钟到 12 小时，选了就存），后面接服务端写的 `wiki.status.note`（归纳做什么）；第二行是每晚几点回看的小菜单（`setup.revisitChoices`：每个整点，选了就存），后面接 `wiki.status.revisitNote`（回看做什么）。再下面是同步到 Git 仓库（`StewardWikiRemote`，`wiki.remote`）：没连接时一行小字「Wiki 只在这台 Mac 上」和链接「同步到 Git 仓库…」，点开是一张卡片：说明、地址输入框和「测试并连接」，测试的每一项一行（服务端给的颜色圆点、名字和说明），都通过就收起；连接了是一行带颜色圆点的状态（没能同步时用红字）和右边的「立即同步」「断开」（在页上确认，写明两边都不动），下面一行小字；要你决定时是一条琥珀色的提示，按钮是服务端给的选项；两边都留着的页各一条琥珀色的提示。有等你决定的建议（`wiki.suggestions`）时列成卡片。一页都没有时只写 `wiki.empty`。再下面两栏：左边一栏（220 点宽）最上面是「找一页」的搜索框（只按页名在本地过滤已有的行），然后是单独一行「我」（`wiki.me`），再按种类分组（`wiki.groups`）：组头是种类的图标、名字和页数，点它折叠（折起的种类存在本机，`janus.stewardWikiClosed`），每组先列 `top`，其余的收在「还有 N 个 ›」后面，点开再列；每行只写页名，管家改过、你还没看的前面有一个品牌色的圆点，私有页带锁。右边是选中的那一页（`StewardWikiPage`，`StewardStore.stewardWikiName`、`stewardWikiPage`，读 `GET /api/steward/wiki/page`，读了就去掉圆点）：标题、种类和别名、服务端写的一行 `meta`（谁改过、时间、几条）和说明，摘要和按小标题列的条目（不显示块 id），`[[链接]]` 画成能点的字（`WikiWords`，`janus-wiki:` 链接打开那一页），你写的带「你」，出处是编号的小标记（`n`），点开是摘录、条目标题、信息源和时间；标题下有 `tidy` 时是一条琥珀色的提示（这一页同步时两边都留着，请你自己合并）；然后是「相关的跟进」（`followUps`）、这一页的建议、「提到这一页的：」（`backlinks`，点了打开那一页），最后「历史」展开是改过它的每次提交（谁、改了什么、时间），能撤销的那次带「撤销这次修改」。页头右边只有「改这一页」（`StewardWikiEditor`：整页 Markdown 的编辑框，有改动时关掉先确认）和「…」：「在 Obsidian 中打开」（用 `obsidian://open?path=` 打开这个文件；没装 Obsidian 时写怎么装）、「在 Finder 中显示」和「删除这一页…」（在页上确认）。全局事件流的 `steward` 通知时一起重读打开的这一页。
- 操作记录（`StewardActivity`）：它做过的事按天列出，时刻、种类、内容；能撤销的带「撤销」，撤销过的划掉，还在的简报可以点过去看，删掉的简报写「（已删除）」。

<a id="steward_settings"></a>
### 设置 › 管家

「设置 › 管家」（`StewardSettingsView`，`JanusSteward/StewardSettingsView.swift`）：设置里「管家」一组的唯一一栏，放管家整体的设置，不属于哪一页的功能，每一项各自保存。读的是同一个管家视图（打开时读一次，之后随 `steward` 通知重读），从上到下：

- 名字（`StewardNameRow`，留空用默认的，输入框灰字写现在的名字）。
- 「模型」：模型表单，同意后多一个「试连」：试连时按钮左边按 0.1 秒计时，结束后在同一处写模型回了什么和用时，或没连上的原因（`StewardStore.stewardTesting`、`stewardTest`）。下面一张卡片是思考级别（`StewardThinking`）：下拉菜单里是当前模型支持的级别，选项和说明来自视图的 `setup.thinkings`、`setup.thinkingNote`，没有可选的级别时只有说明；选了即经 `PUT /api/steward/settings` 存 `thinking`，见[管家：思考级别](../domains/20261202-steward.md#thinking)。
- 「微信」，见下一条。
- 「资源库」和「Shell」（都是 `StewardSwitch`）：各一个开关，标题和说明来自视图的 `setup.library`、`setup.shell`（`label`、`note`、`on`），拨动即经 `PUT /api/steward/settings` 存 `library` 或 `shell`，见[管家：资源库](../domains/20261202-steward.md#library)和[管家：Shell](../domains/20261202-steward.md#shell)。
- 「隐私」：先是「关于你」的开关（`StewardSwitch`，视图的 `setup.aboutYou`，下面一行是服务端写的现在会带几条），拨动即存 `aboutYou`，见[关于你](../domains/20261206-steward_wiki.md#about_you)；再是「管家认得的你」（`StewardMe`，视图的 `setup.privacy.me`：连接的账号自动加上的写出处，自己加的能删，经 `PUT /api/steward/privacy` 整份存），再是 `StewardPrivacy`：同意或撤回（撤回的说明后面接 `setup.withdrawNote`）、「全部删除…」（删完回到管家页的对话）。
- 「微信」（`StewardWechat`，`JanusSteward/StewardWechat.swift`）：画视图的 `wechat`（见[管家：微信](../domains/20261206-steward_wechat.md#wechat)），文字和按钮的字都是服务端给的。没连时一张卡片写连接前要知道的几行和「我知道了，连接微信」；正在连时左边是二维码（`QRCode.image` 用 CoreImage 画视图的 `binding.qr`，没取到时转圈），右边是接下来的几步和「取消」，要数字时换成输入框、「提交」和一行提示；已连接时写连接时间、最近收到、回复期限和「断开」（先确认）；失效时写原因、下一步和「重新连接」「断开」。上一次没连上的原因写在按钮上面。对话里微信来的消息在气泡里标绿色的「微信」（`viaLabel`），发回微信的回答下面写发回去没有，没回答的微信消息下面写原因（`delivery`，`StewardMessageVia`）。

<a id="steward_e2e"></a>
### 端到端测试

连接的账号由 `frontend/macos/e2e/scenarios/connectors.py` 跑（见[测试](../operations/20261031-testing.md)）。`frontend/macos/e2e/scenarios/steward.py` 用替身 sidecar 跑完设置（接口类型的选项和服务端一致、写明格式和路径）、收集、写进 Wiki 的「我」和跟进（回答下列出记下的，核对 Wiki 文件夹里的 Markdown）、管家按后来的话关掉跟进（列表和操作记录写着原因）再从操作记录撤销、在跟进页撤销这条跟进后管家再记被拒绝、删除后哪里都不再列出、简报，应用状态的 `steward` 逐块和服务端的视图比较，在简报页打开每日简报的面板，打开「我」这一页和服务端比较，用户改这一页再从操作记录撤销，在 Wiki 上核对归纳间隔的选项（默认每 30 分钟）和后面的说明、改成每小时再改回；放进一份新文件后点「现在归纳」：管家建了「主题/看过的新内容」（核对它在左边的分组里带未读的圆点、归纳状态的一行、`log.md` 记下这次归纳和没建的页、`index.md` 列出它），打开这一页核对出处的编号和页头的一行，未读的圆点随之去掉；现在写一份简报，对话里出现「写了今天的简报」那一行；改每天写简报的时间并关掉每日简报，删掉今天的简报，在输入框里粘贴一张图片、按 ⌘↩ 发出（核对发给 sidecar 的图片和提示里的「[图片 1 张]」、图片接口读回的字节，截图），清空对话后再问一句、确认之前的对话不再带上；信息源在管家页的「上下文」里（核对全局设置没开），展开 Agent 会话的卡片，「上下文」三张卡片的字和服务端一致；在「设置 › 管家」里试连（核对是设置里的一栏，不是弹窗）、给管家改名再清空；截下对话、跟进页（开着的和处理过的）、简报和它的面板、带图片的消息、Wiki 的一页和新归纳出的主题页、归纳间隔、操作记录、信息源和「设置 › 管家」。
