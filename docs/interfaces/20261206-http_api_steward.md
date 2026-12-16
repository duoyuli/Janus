# HTTP API：管家

本文是 `/api/steward` 下管家接口的参考。管家的规则见[管家](../domains/20261202-steward.md)，通用约定和鉴权见 [HTTP API](20261031-http_api.md)。

<a id="steward"></a>
## 管家

[管家](../domains/20261202-steward.md)的接口都在 `/api/steward` 下，**只回答本机的 Janus 应用**：配对的浏览器和手机得到 403，无论从局域网还是本机（`backend/src/api/steward.rs` 的 `routes` 整组挂上 `backend/src/api/mod.rs` 的 `app_only`）。请求和回复都是 JSON，错误照[通用约定](20261031-http_api.md#errors)返回 400 或 404，文字是中文。

下面先是应用读的[视图](#steward_view)，再按接口组列出操作：[设置、同意和删除](#steward_settings_api)、[微信](#steward_wechat_api)、[对话、简报和收集](#steward_chat_api)、[信息源](#steward_sources_api)、[连接器](#steward_connect_api)、[收拾文件夹](#steward_tidy_api)、[撤销](#steward_undo_api)、[转交和跟进](#steward_dispatch_api)、[Wiki](#steward_wiki_api)。

<a id="steward_view"></a>
### 管家的视图

`GET /api/steward?lang=&brief=` 返回应用要画的一切，文字按 `lang` 写好；`brief` 选简报（不给为最新的一份）。回复的字段按页面分成下面几组。

<a id="steward_view_setup"></a>
#### 名字和设置

- `name`：管家的名字（用户起的，没起为 `Janus`）。
- `setup`：`step`（`model`、`consent`、`sources` 或 `null`）、`steps`（设置的几步 `[{id, label}]`，按顺序）、`apisNote`（选模型那一步说明支持哪几种格式的一句）、`name`（用户存的名字，没起为空）、`api`（`openai`、`openai_responses` 或 `anthropic`）、`apis`（表单里接口类型的选项，按顺序：`api`、`label` 是格式名加请求的路径，例如「OpenAI Responses（/responses）」，`detail` 是地址一栏的说明，`urlHint`、`modelHint` 是占位文字）、`baseUrl`、`model`、`thinking`（思考级别：`off`、`minimal`、`low`、`medium`、`high`、`xhigh`、`max` 之一；用户选的模型不支持时是实际用的那一档）、`thinkings`（当前模型支持的级别 `[{id, label}]`，从低到高；还没读到、读不到或模型不会思考时为空）、`thinkingNote`（这一项的说明：读没读到、级别来自模型服务的模型列表、models.dev 还是 pi 的目录，见[管家：思考级别](../domains/20261202-steward.md#thinking)）、`keySet`（只说有没有密钥，从不返回密钥）、`consented`（同意的时间文字，没同意为 `null`）、`briefAt`（没存过设置时是 `08:30`，空为不写，按 [Janus 的时区](20261031-http_api.md#time_zone)）、`briefDefault`（默认的简报时间，打开每日简报时先用它）、`briefLine`（简报页按钮上写的：「每天 08:30」或「每日简报已关闭」）、`briefTo`（「设置 › 管家」每日简报一节里「同时发到」的每一行，现在只有微信：`field` 是保存它的设置字段 `briefWechat`，`label`、`on`、`enabled`（连着微信或已经选了时为真）、`note`（经过微信的服务器和 24 小时的说明，没连微信时写先去连上））、`organizeMinutes`（每隔多少分钟归纳一次）、`organizeChoices`（可选的间隔 `[{minutes, label}]`，`label` 如「每 15 分钟」「每小时」「每 4 小时」）、`library`（「设置 › 管家」资源库一栏：`on`、`label`、`note`，见[管家：资源库](../domains/20261202-steward.md#library)）、`shell`（「设置 › 管家」Shell 一栏：`on`、`label`、`note`，见[管家：Shell](../domains/20261202-steward.md#shell)）、`aboutYou`（「设置 › 管家 › 隐私」的「关于你」开关：`on`、`label`、`note`，`line` 是现在会带几条，见[关于你](../domains/20261206-steward_wiki.md#about_you)）、`withdrawNote`（撤回从哪一次请求开始生效）。 `presets` 是能连接的预设 `[{preset, name, sub, title, lead, say, steps}]`，`say` 是表单开头读什么、经过哪里、发给谁、不会做什么的几行 `[{k, v, no?}]`，`steps` 是这一种要走的几步；`parts` 是信息源页和「添加」菜单的四组（这台 Mac、Apple 应用、账号、服务），每组 `title`、`how`（这一组多久看一遍、要什么权限）、`sources`（属于这一组的信息源 id，按 `sources` 的顺序）、`items`（菜单里的项 `[{kind, preset, name, sub, added, source, suggest}]`：`added` 为真时置灰，`sub` 写「已添加」；会话信息源已经有时 `source` 是它的 id，这一项往它上面加目录；`suggest` 表示页面上这一组下面提示可以加）、`hint`（提示那一行的开头，组里没有信息源时是「还没有。加」，还有能加的只能有一个的时是「还能加」，没有可提示的为 `null`）；`privacy` 是「设置 › 管家 › 隐私」：`me`（`[{text, from, auto}]`，`auto` 表示是从连接的账号认出的）。

<a id="steward_view_teams"></a>
#### 转交和跟进

- `teams`：「转交」页和草稿。`flow` 是怎么转交的几步 `[{title, detail}]`；`rows` 是每个团队 `{id, name, path, access}`，`access` 是 `off` 或 `ask`；`choices` 是两档 `[{access, label, detail}]`；`note` 是管家看到什么、档位管什么；`otherRuns` 是「其他任务的动静也告诉我」的开关 `{on, label, note}`（`PUT /api/steward/settings` 的 `otherRuns` 改它）；`drafts`（等用户确认的草稿，旧的在前，每份 `id`、`code`（「派N」的 N）、`target`（`team` 或 `chat`）、`to`（写好的交给谁：「「X」团队」或「和 X 的对话」）、`sheetTitle`（表单的标题）、`chat`（对话的草稿是 `{project, projectName, employee, agent}`：`project` 是文件夹的路径，空为新的空目录，`employee`、`agent` 有一个不为 `null`；团队的为 `null`）、`title`、`goal`、`context`、`words`（写好的原话，带渠道和时间）、`at`、`hint`（从微信来的写「也可以在微信里回复「派N」」，其他为 `null`））；`projects`（对话的草稿能选的文件夹 `[{path, name}]`：开过对话的项目和打开的团队的目录）、`ownFolder`（「新的空目录」这一项的字）；`dispatched`（最近 7 天派出的 Run 和开的对话，新的在前，每个 `run`（派出的 Run，对话的为 `null`）、`solo`（开的对话，Run 的为 `null`）、`to`、`title`、`state` 和 `tone`（状态胶囊）、`at`、`via`），`dispatchedNote` 是这一栏的说明（天数取服务端的 `DISPATCHED_DAYS`）；派出的 Run 状态变了，全局事件流发 `steward` 通知。见[管家：团队](../domains/20261206-steward_teams.md#teams)和[对话](../domains/20261206-steward_teams.md#chats)。
- `followUps`：跟进页和对话卡片头的按钮。`line`（按钮上写的：「2 条要跟进 · 1 条过期」，没有时「没有要跟进的」）、`overdue`（有过期的，按钮用红色）、`note`（跟进页页头的说明）、`open`（开着的跟进，按截止时间排）、`settled`（最近 30 天处理过的，删除的不列，新的在前）、`sendTo`（能派去的团队 `[{id, name}]`，全部团队）。每条跟进 `id`、`text`、`state`（`open`、`done`、`dismissed`、`closed`）、`closed`（怎样了结的一句：「完成于 …」「撤销了：不算跟进」「管家关掉：依据」，开着的为 `null`）、`due`、`overdue`、`page`（相关的 Wiki 页或 `null`）、`team`（认出的团队 `{id, name}`，团队删了为 `null`）、`run`（派出后 `{id, line}`，`line` 是那个 Run 现在的状态，没派为 `null`）、`sendable`（开着、也没有派出去还在做的 Run：从没派过，或派出的 Run 已停止、失败，能再派）、`goal`（派出时的目标，Janus 写好的，用户可以改）。见[管家：跟进](../domains/20261206-steward_teams.md#follow_ups)。

<a id="steward_view_chat"></a>
#### 对话和简报

- `working`：对话里的 Agent 正在做什么（安装运行组件、想回答、写简报），没有为 `null`；`workingSince`：这一轮从什么时候开始（毫秒时间戳），应用据此显示已经想了多久，安装运行组件时和没在干活时为 `null`；后台的事不写在这里，写在它落到的地方（Wiki 的 `status`、账号的卡片、文件夹的 `tidy.busy`）。`failure`：回答和写简报里最近的一次错，是一个 [Problem](20261031-http_api.md#errors)，标题写成一句（时刻、哪件事、原因），按钮去该改的设置，没有为 `null`（归纳、回看和合并冲突的错在 Wiki 的 `status.failure`，收集连接的账号的错写在它的卡片上）；`look`：信息源页的「现在收一遍」`{label, busy}`：用户点的那一遍在收、或后台在收账号时写「正在收…」，后台在归纳、回看或合并时写「归纳中」，`busy` 时按钮置灰，其余时候写「现在收一遍」；`talkable`：能不能发消息；`glance`：页头的一行（看着几个信息源、什么时候看过一遍）。
- `brief`：选中的简报 `id`、`title`、`at`、`meta`、`text`、`sent`（发到微信没有 `{ok, text}`，没选发到微信时写的为 `null`）、`result`（它这次做了什么，没有为 `null`）、`after`（那天之后的几行）、`changes`（这段时间 Wiki 的提交，每个 `commit`、`page`、`line`、`who`、`at`）、`send`（只在最新的一份：认出了团队、还没派的跟进，形状同 `followUps.open`）、`review`（只在最新的一份：等用户决定的建议，形状同 `wiki.suggestions`），没有简报为 `null`，这时 `noBrief` 是要显示的一行；`briefs`：全部简报，新的在前，每份 `id`、`day`、`weekday`、`first`（第一行）。见[简报](../domains/20261202-steward.md#briefs)。
- `messages`：最近 7 天的对话，每条 `id`、`kind`（`user`、`reply`、`brief`（写了一份简报的一行，`text` 是「写了今天的简报」，正文在简报页；清空对话之前的不列）、`team`、`due`（跟进到期的提醒，Janus 按模板写的），以及对话较早的部分写成摘要时的一行 `summary`：放在摘要覆盖到的最后一条之后，`text` 是摘要，另有写好的 `line`「之前的对话已写成摘要」和 `detail`（写成的时间和这份摘要做什么用），见[对话的上下文](../domains/20261202-steward.md#context)）、`text`、`at`（时刻）、`day`（哪天）、`via`（`app` 或 `wechat`，回答和它回答的那句相同）、`viaLabel`（微信来的用户消息是「微信」，其他为 `null`）、`images`（用户随这句发的图片 `[{url, mimeType, size}]`，`url` 是上面的图片接口，没有为空）、`delivery`（发回微信的结果 `{ok, text}`：回答下面是「已发回微信」或「没发回微信：原因」；没有回答的微信消息下面是「没回答：原因」；其他和还在回答、还在发时为 `null`），回答的 `kept` 是这次唤醒记下的，每项 `id`（操作记录的一行）、`label`、`text`、`detail`（鼠标停上去显示的，没有为 `null`）、`canUndo`（现在能撤销）、`undone`；这次运行的命令合成一项，`id` 是第一条的，一条时 `text` 是那条命令的一行、`detail` 是整段命令（一行写得下时为 `null`），多条时 `text` 是「运行了 N 条命令」和几条没正常结束、`detail` 是每条命令的一行；`parts` 是简报那一行（`brief`）的 `brief`（要打开的简报 id）、`open`（按钮的字），或团队消息（`team`）的 `head`（团队或对话）、`src`（种类和编号，如「提问 #2」「交付」「回复」）、`title`（Run 或对话的标题）、`words`（原话：`text` 去掉第一行，第一行写的是团队或对话和标题）、`run`（要打开的 Run，对话的为 `null`）、`solo`（要打开的对话，Run 的为 `null`）、`open`（按钮的字）、`delivery`（发到微信的结果 `{ok, text}`，不发到微信时为 `null`），别的消息为 `null`。 回答另有 `looked`：查了哪些连接器 `[{source, preset, line}]`，`line` 是写好的「查了 GitHub 2 次」，其他为空；还有 `pages`：Janus 按用户说到的名字给这一轮附上的 Wiki 页（见[按名字附页](../domains/20261202-steward.md#named_pages)），`{line, help, pages: [{page, title}]}`，`line` 是写好的「参考了」，`help` 是鼠标停上去的说明，`pages` 只列还在的页，`page` 是要打开的页的路径；没有附页的和别的消息为 `null`。

<a id="steward_view_sources"></a>
#### 信息源和收拾方案

- `sources`：每个信息源的 `id`、`kind`、`name`、`enabled`、`path`、`records`（会话目录 `[{of, path, agent}]`，`of` 是 `claude`、`codex` 或 `pi`，`agent` 是写给人看的名字）、`janus`（会话信息源读 Janus 自己的哪些会话 `[{of, label, tag, reads, path, on}]`，`of` 是 `chats` 或 `runs`，`label` 是「Janus 对话」「Janus 任务」；它们不是目录，`tag` 是标识「Janus 数据库」，`reads` 是读其中的什么，`path` 是数据库的位置，`on` 是读不读；其他种类为空）、`apps`（通知信息源收集的应用，应用名的数组，没列出的应用不读）、`organize`、`tidy`（文件夹的收拾，别的种类也有但不显示：`every`（`off`、`daily`、`weekly`）、`choices`（`[{every, label}]`）、`line`（卡片上的一行：只读不收拾、有收拾方案在等、上次什么时候看过、很快会看一次）、`busy`（后台有事在做，「现在收拾」不可用）、`note`（说明它做什么、不做什么））、`count`（条目数）、`line`（状态的一行；上一次没收成时是原因的标题）、`problem`（文件夹、会话和系统通知上一次没收成的原因，是一个 Problem，例如没有完整磁盘访问时带去「设置 › macOS 权限」的按钮；连接器的写在 `connector.status.problem`；没有为 `null`）。 连接器另有 `connector`（别的为 `null`）：`preset`、`account`、`status`（`{kind, label, line, tone, alert, problem}`，`problem` 是要登录、受限、连不上时的原因和去处（Problem），其他时候为 `null`，`kind` 是 `first`、`ok`、`login`、`limited`、`down`、`newTools`、`lookup` 或 `off`，`tone` 是胶囊的颜色，`alert` 为真时卡片用这个颜色描边：要登录、连不上、受限或有新工具）、`collects`（收什么的一行：本机应用写固定的规则，只查的写不收；收集的账号和自己的 MCP 服务器为 `null`，卡片上显示 `want` 或 `use`）、`use`（只有自己的 MCP 服务器有，其余为 `null`：`{collect, label, line}`，`collect` 是开关的状态，`label` 是开关的字「也收」，`line` 写现在怎么用）、`want`（收集的账号的「想收什么」`{text, default, note}`：`default` 是这个预设起初的说法，`note` 说明这段话做什么用；本机应用和只查的为 `null`）、`today`（只查的为 `null`：`line`、`skipped`（收集的 Agent 最近 7 天看过但没收的，新的在前，最多 20 条 `[{key, title, reason, when, collectKind}]`，`collectKind` 是按钮的字「以后收这类」，把 `key` 交给 `collect-kind` 接口）、`skippedNote`）、`recent`（最近三条 `[{title, meta, link}]`）、`egress`（发给模型的是什么）、`model`、`tools`（`{on, offLine}`）、`signed`、`signedIn`、`revoke`（去哪里撤销授权）、`canPreview`。
- `sessions`：会话信息源写给人看的话 `{pick}`：选目录时的说明，列出全部 Agent。
- `today`：`tidyPlans`（等用户确认的收拾方案，旧的在前，每份 `id`、`title`、`why`、`source`（文件夹的名字）、`sourceId`、`at`、`count`、`line`（写好的一句，如「移动 5 项、3 项移到废纸篓（1.2 GB）」）、`groups`（按管家写的类，每组 `name`、`line`、`changes`（`[{index, kind, line}]`：`index` 是在方案里的序号，执行时去掉的项按它给，`kind` 是 `mkdir`、`move` 或 `trash`））、`keeps`（执行时不会做的几行））。

<a id="steward_view_wiki"></a>
#### 上下文：Wiki 和操作记录

- `backstage`：「上下文」页三张卡片各一行，`sources`（几个在读）、`wiki`（几页）、`activity`（今天做了几次，不算收集），没有时写「还没有…」。
- `wiki`：「上下文」页的 Wiki：`path`（Wiki 文件夹的路径，应用用它在 Obsidian 或访达里打开）、`me`（「我」这一页的一行，还没有为 `null`）、`groups`（其余的页按种类，每组 `kind`、`label`、`count`、`top`（前 5 页）、`rest`（其余的）、`more`（「还有 N 个」，没有其余的为 `null`）；每页一行 `name`（文件的相对路径，不带 `.md`）、`title`（页名）、`unseen`（管家改过、用户还没打开）、`private`；一组里没看过的在前，其余按修改时间新的在前）、`status`（归纳的状态 `{line, busy, failure, action, note}`：`line` 是「HH:MM 归纳过 · 下次 HH:MM」（归纳过的时刻取操作记录里最近一行 `organized`，重启后还在，失败的不算），或「正在归纳新内容…」「正在回看 Wiki…」；后台有事在做或在排队时 `busy`，这时「现在归纳」（`action`）不可用；`failure` 是归纳、回看和合并冲突里最近的一次错（Problem），那件事下次做成后为 `null`；`note` 接在 Wiki 上归纳间隔菜单后面的说明：归纳做什么、每天凌晨 3 点的回看做什么；管家没设置好为 `null`）、`empty`（一页都没有时的一行：第一次归纳时写正在看最近 30 天，其他时候写还没有页；有页时为 `null`）、`suggestions`（等用户决定的建议，每条 `id`、`page`（页的路径）、`action`（`update`、`retract`、`summary`）、`line`（写好的种类）、`was`（用户写的）、`text`（建议改成的，撤回为空）、`why`）、`kinds`（新建页时可选的种类 `[{kind, label}]`）、`remote`（同步到 Git 仓库：没连接时 `{connected: false, line, action, note, placeholder, test}`；连接了是 `connected`、`url`、`tone`（`green` 同步着、`blue` 等管家合并、`amber` 要你决定、`red` 没能同步）、`line`、`detail`、`ask`（要你决定的事 `{line, choices: [{choice, label}]}`，没有为 `null`）、`tidy`（两边都留着、请你自己合并的页，一页一行）、`sync`、`disconnect`、`disconnectNote`）。
- `activity`：「上下文」页的「操作记录」，按天（`day`、`rows`），每行 `id`、`at`、`kind`（写好的种类）、`line`、`detail`（鼠标停上去显示的：运行的命令一行写不下时是整段命令，其他为 `null`）、`action`（`undo`（现在能撤销时）、`brief` 或 `null`）、`target`（撤销的那一行或简报的 id）、`undone`；含写简报的那一行（简报删了时写「（已删除）」，`action` 为 `null`），不含收集。

<a id="steward_view_wechat"></a>
#### 微信

- `wechat`：「设置 › 管家」的「微信」一节，见[管家：微信](../domains/20261206-steward_wechat.md#wechat)。`state`：`off`（没连）、`binding`（正在连）、`connected`、`lapsed`（连接失效）；`tone` 是状态圆点的颜色；`title`、`line`、`intro`（连接前要读的几行）、`about`（`{title, text}`：在微信里说的话和这里的关系）、`problem`（上一次没连上的原因，是一个 Problem，带「重试」，没有为 `null`）、`button`（主按钮的字：没连时「我知道了，连接微信」，失效时「重新连接」；其他状态没有）、`disconnect`（已连接和失效时「断开」按钮的字）、`confirm`（断开前确认框的 `{title, text, ok}`）、`cancel`、`submit`、`note`（失效时下面的一行：一小时后会再试，或已经停下）、`rows`（已连接时的几行 `[{label, value}]`：连接时间、最近收到、回复期限）、`binding`（正在连时 `{step, qr, wrong, steps, codeHint, codePlaceholder, qrLabel}`：`step` 是 `starting`、`scan`、`scanned`、`code`；`qr` 是应用要画成二维码的内容，没有时为 `null`；`wrong` 是上一次输入的数字不对；`codePlaceholder` 是输入框的占位字，`qrLabel` 是二维码的无障碍标签；其他时候为 `null`）。视图里没有凭据、`context_token` 和输入过的数字。

<a id="steward_settings_api"></a>
### 设置、同意和删除

- `PUT /api/steward/settings` 带 `name`、`api`、`baseUrl`、`model`、`thinking`、`briefAt`、`briefWechat`、`organizeMinutes`、`library`、`shell`、`aboutYou`、`teams`、`otherRuns`、`key` 中要改的几项（`library` 为 `false` 时管家起的资源库服务器立刻停掉，`shell` 为 `false` 时正在运行的命令立刻停掉）（`teams` 是 `{团队 id: "off" | "ask"}`，只改列出的团队；`otherRuns` 是布尔值，关掉后不是管家派出的任务不再写进对话）；`name` 为空字符串时回到默认的名字，`key` 为空字符串时删掉密钥。名字超过 20 个字、思考级别不认识或当前模型不支持（模型的级别读到之后才查）、地址不是 `http(s)://`、时间不是 `HH:MM`、归纳间隔不在 `organizeChoices` 里、没连微信时打开 `briefWechat` 时、`teams` 里的团队不存在或档位不认识时返回 400，这时什么都不改：先核对全部字段，存下设置之后才停服务器、停命令、放下没发的微信简报、放下关掉的团队的草稿；新密钥先写进文件，设置没存下时放回原来的密钥。
- `POST /api/steward/consent` 带 `{"agree": true}` 同意，`false` 撤回，不带 `agree` 时 400；撤回时断开微信，对话的 Agent 停下。
- `DELETE /api/steward` 删除管家的全部数据（设置、密钥、信息源、条目、Wiki 的文件夹和历史、跟进、对话、操作记录），也断开微信。

<a id="steward_wechat_api"></a>
### 微信

- `POST /api/steward/wechat/connect` 开始连接微信（用户在页签上读过说明后点的这一下，同意的时刻记在连接上），取二维码、等扫码在后台进行，经全局事件流的 `steward` 跟进；进行中的连接重新开始。管家没设置好或没同意、已经连着（没有失效）时返回 400。`POST /api/steward/wechat/pin` 带 `{"code"}`（手机上显示的数字）交给下一次轮询，现在不需要数字、不是数字时返回 400。`POST /api/steward/wechat/cancel` 取消正在进行的连接。`DELETE /api/steward/wechat` 断开：停止收消息、通知微信、删凭据和连接，对话留着；撤回同意（`POST /api/steward/consent` 带 `false`）同样断开。

<a id="steward_chat_api"></a>
### 对话、简报和收集

- `POST /api/steward/test` 用当前设置试连模型，返回 `{"reply", "took"}`（`took` 是写好的用时，精确到 0.1 秒）；`POST /api/steward/collect` 现在收集每个信息源，连接的账号和设成「也收」的 MCP 服务器也在内（由收集的 Agent 收），收完返回 `{"new", "note"}`；收的期间视图的 `look` 写「正在收…」，再点一次返回 400（`note` 是写好的一句「收进 N 条新内容」，没有新的时是「没有新内容」，应用的通知里显示它）；`POST /api/steward/brief` 现在写简报：Janus 马上把写简报的请求放进对话，写好后返回 `{"id"}`（简报的 id），今天已经有一份时新的这份替换它，已经在写时 400；`POST /api/steward/organize` 现在归纳新内容，在后台进行，立即返回 `{"ok": true}`，经全局事件流的 `steward` 跟进；这两个在管家没设置好或没同意时 400；`POST /api/steward/messages` 带 `{"text", "images"}` 发一条消息（`images` 和[任务的消息](20261206-http_api_runs.md#images)相同：`[{data, name}]`，按文件头检查，有一张不合格就整条拒绝；可以只有图片），回答写好后返回 `{"id"}`（回答的 id）。管家正在回答时发来的消息插进这一轮，由同一条回答一起答，几条消息这时返回同一个 `id`；后台的归纳、收集不挡回答。`GET /api/steward/images/{消息}/{n}` 返回这条消息的第 `n` 张图片（从 1 数），`Content-Type` 按文件头，没有这张时 404。没设置好、没同意、模型出错时返回 400。`DELETE /api/steward/messages` 清空对话（简报、Wiki、跟进和操作记录留着，简报页照样能看；对话的摘要清掉，回答用的 Agent 重新开始，对话从这一刻重新开始，之前的简报不再进入上下文），正在回答时返回 400；`DELETE /api/steward/briefs/{id}` 删掉一份简报，没有这份时 404，见[简报](../domains/20261202-steward.md#briefs)。

<a id="steward_sources_api"></a>
### 信息源

- `POST /api/steward/sources` 带 `kind` 和它的字段新建信息源，返回它；已经有通知信息源或会话信息源时再建一个返回 400（另一个账号的会话目录加在已有的那个上）；`PUT /api/steward/sources/{id}` 改 `name`、`enabled`、`path`、`records`、`janus`、`apps`、`app`、`want`、`uses`、`tidy`（`want` 是连接的账号的「想收什么」，空字符串回到预设起初的说法，太长时 400；`uses` 是自己的 MCP 服务器只查（`lookup`）还是也收（`collect`），别的信息源给了返回 400，切到 `collect` 时马上收一遍；`tidy` 是文件夹多久看一次、提收拾方案：`off`、`daily` 或 `weekly`，别的种类不用；`janus` 是要读的 Janus 会话的完整列表，如 `["chats", "runs"]`，去掉的那种收进来的条目一起删；`apps` 是通知信息源收集的应用的完整列表 `[应用名]`，只改一个应用时给 `app`（`{app, collect}`，别的应用不变）；列出「信息」「通讯录」「照片」时返回 400；`records` 是会话目录的完整列表 `[{of?, path}]`：每个目录要存在；新加的只给 `path`，服务端认出是哪个 Agent 的、记录在哪（Agent 的根目录、profile 的目录或存记录的目录都行，认不出时返回 400），见 [管家](../domains/20261206-steward_sources.md#sources)；去掉的目录的条目一起删）；`DELETE` 删除它、它的条目、跳过的记录和登录。`GET /api/steward/sources/{id}/apps` 返回 `{"apps": [{app, count}], "line", "note"}`：有通知的应用按条数从多到少，后面接已经收集、现在没有通知的应用（`count` 为 0）；不含 Janus 自己和「信息」「通讯录」「照片」；通知中心里一条都没有时 `line` 是写好的一句，否则为 `null`；`note` 说明收集一个应用意味着什么；读不了通知数据库时返回 400 和原因。
- `POST /api/steward/sources/{id}/collect-kind` 带 `{"key"}`（卡片上跳过的那一条的 `key`）把这一类以后收进来：在「想收什么」后面加一句，这一条不再列出，返回 `{ok, line}`；这一条已经不在列表里时 400；`POST /api/steward/sources/{id}/sign-out` 删掉连接的登录，条目留着；本机应用没有登录，返回 400。`PUT /api/steward/privacy` 带 `me`（名字和地址的完整列表，每个 100 字以内），返回 `{"ok": true}`。见[管家认得的你](../domains/20261206-steward_sources.md#privacy)。

<a id="steward_connect_api"></a>
### 连接器

- `POST /api/steward/connect` 带 `{preset, source?, url?, config?, token?, header?, address?, password?}` 开始连接：`preset` 是 `github`、`gmail`、`notion`、`calendar`、`reminders`、`notes` 或 `custom`，日历、提醒事项、备忘录已经有了时再连一个返回 400；`custom` 给 `url`（HTTPS，或回环地址上的 HTTP）或 `config`（一段 MCP 配置，只认 http/sse，其中的 header 当令牌）；给已有的连接器重新登录或改设置时只给 `source`。返回这次连接的视图：`flow`、`source`、`preset`、`login`（`none`、`token`、`oauth`、`password`、`system`）、`signed`（`needed`、`waiting`、`done`）、`signedLine`、`account`、`loginLine`（OAuth 的连接在浏览器里登录的按钮，预设写服务名，自己加的写主机名；不是 OAuth 时为 `null`）、`allow`（本机应用的「允许访问」一步：`line` 按钮、`lead` 说明、`note` 备忘录的弹框说明、`waiting` 等用户回答时的一句、`settings` 被 macOS 拒绝后打开系统设置的 `{line, url}`；不是本机应用时为 `null`）、`url`、`checks`（自己加的服务器检测到的几行 `[{ok, line}]`）、`passesThrough`（自己加的服务器写明数据会经过它，预设为 `null`）、`tools`（`[{name, description, readOnly, on}]`）、`lockedLine`、`want`（外部账号的「想收什么」，形状同卡片上的 `want`；本机应用为 `null`）、`uses`（`collect` 或 `lookup`）、`name`、`title`（重新打开已连上的连接时表单的标题「修改「名字」」，新连接为 `null`）、`problem`（这一步没成的原因，是一个 Problem，没有为 `null`）。`GET /api/steward/connect/{flow}` 再取一次视图；`PUT` 带 `token`（和可选的 `header`）、或 `address` 加 `password`（Gmail 的邮箱和应用专用密码，空格会去掉）后再连一次，返回视图；地址不是邮箱地址（不带 `@`）、给不用这种登录的连接交令牌或密码时返回 400，说明原因，表单只看字段填没填，地址对不对由服务端判断；密码不对时 `signed` 仍是 `needed`，`problem` 写明要用应用专用密码，按钮打开生成它的网页；本机应用带 `{"allow": true}` 让 macOS 问（用户第一次回答前不返回，最长 10 分钟），被拒绝时 `signed` 仍是 `needed`，`problem` 写明去系统设置哪一栏打开；`DELETE` 放弃。连接 30 分钟没完成就丢掉，再用它返回 400。`POST .../login` 返回 `{"url"}`：应用在浏览器里打开的登录页（不是 OAuth 的连接返回 400；源码构建没带 GitHub 客户端密钥时，连 GitHub 也返回 400），浏览器回到 `GET /oauth/steward/callback`，Janus 换好令牌后再连一次，经全局事件流的 `steward` 告诉应用，连不上服务器时 `signed` 回到 `needed`，`problem` 写明原因；回调只认 Janus 给出的、10 分钟内的 `state`，用一次就作废，返回一页只说成没成的 HTML，网络监听上不存在（404）。`POST .../preview` 和 `POST .../finish` 带 `{name?, want?, tools?, uses?}`（`want` 是「想收什么」，不给时用预设起初的说法；`tools` 是要打开的工具名；`uses` 只对自己加的服务器有意义，`collect` 时由收集的 Agent 收，默认 `lookup` 只查）：没连上、工具没标只读时返回 400；`preview` 返回 `{line, in, samples, skipped, note}`（`samples` 是会收进的三条 `[{title, meta}]`，`skipped` 是会跳过的三条 `[{title, reason}]`；外部账号的预览让收集的 Agent 跑一遍、调用一次模型，结果不存；只查的返回 400）；`finish` 返回 `{"id"}`，收集的在后台收第一遍。见[管家：连接器](../domains/20261206-steward_sources.md#connectors)。

<a id="steward_tidy_api"></a>
### 收拾文件夹

- `POST /api/steward/sources/{id}/tidy` 现在收拾这个文件夹：归纳一次新内容，同时看这个文件夹、提一份收拾方案（没有要收拾的就不提），在后台进行，立即返回 `{"ok": true}`，经全局事件流的 `steward` 跟进；不是文件夹、没选每天或每周、管家没设置好时 400。`POST /api/steward/tidy-plans/{id}/run` 带 `{"skip": [序号]}`（不执行的项，可以不给）执行一份收拾方案，每项执行前再查一遍，返回 `{"done", "skipped", "line"}`（`skipped` 是跳过的每项和原因，`line` 是写好的一句「收拾好了：做了 N 项」或「做了 N 项，跳过 M 项」）；`POST /api/steward/tidy-plans/{id}/dismiss` 不用它，文件夹不变。方案已经处理过、一项都没选、信息源删了或换了文件夹时 400。见[收拾文件夹](../domains/20261206-steward_sources.md#tidy)。

<a id="steward_undo_api"></a>
### 撤销操作记录里的一步

- `POST /api/steward/activity/{id}/undo` 撤销操作记录里的一步，返回 `{"ok": true, "left": [...]}`（`left` 是撤销收拾时没放回的项和原因，别的为空）；撤销一次派出（`dispatched`）等于停止那个 Run，Run 已经交付或结束时返回 400；Wiki 那页之后又改过、跟进已经派出、不能撤销或已经撤销过时返回 400。

<a id="steward_dispatch_api"></a>
### 转交和跟进

- `POST /api/steward/dispatches/{id}/send` 带 `{"goal"}`（可选，改过的目标）派出管家起草的目标；对话的草稿还可以带 `project`（文件夹的路径，空为新的空目录，可以是任何存在的文件夹）和 `employee` 或 `agent`（和谁），团队的草稿带这些时 400。返回 `{"run"}`（派出的 Run 或开的对话的 id），并在对话里写一句「草稿 N 已在应用里派出：……」；`POST /api/steward/dispatches/{id}/decline` 不派。草稿已经处理过、过期（24 小时）、团队改回不能派或团队删了时返回 400。见[管家：团队](../domains/20261206-steward_teams.md#teams)和[对话](../domains/20261206-steward_teams.md#chats)。
- `PUT /api/steward/follow-ups/{id}` 带 `{"state": "done"|"dismissed"|"open"}` 标完成、撤销（不算跟进）或重新打开，不带 `state` 或是别的值时 400；`DELETE` 删除（不再列出，管家也不能再记它）。删除过的跟进两者都 400。`POST /api/steward/follow-ups/{id}/send` 带 `{"team", "goal"}` 把这条跟进派给这个团队，成为一个目标 Run，返回 `{"run"}`；不是开着的、派出的 Run 还在做、团队不存在、目标为空或超过 2000 字时 400（Run 停止或失败后可以再派）。

<a id="steward_wiki_api"></a>
### Wiki

- `GET /api/steward/wiki/page?name=&lang=` 返回一页，`name` 可以是路径、页名或别名：`name`（路径）、`title`、`kind`、`kindLabel`、`meta`（页头的一行：谁最后改的、时间、几条）、`aliases`、`private`、`path`（文件的路径）、`text`（文件的全文，编辑用）、`summary`、`summaryParts`、`summaryMine`（摘要是不是用户写的）、`sections`（按小标题，每节 `heading`、`items`、`notes`（不是条目的行），每条 `id`（块 id，应用不显示）、`text`、`parts`（按 `[[链接]]` 切开的几段 `[{text, page}]`，`page` 是链到的页的路径，不是链接或链不到时为 `null`）、`mine`（用户写的）、`refs`（出处，每个 `id`、`n`（这一页里的编号，从 1 数）、`quote`、`source`、`title`、`at`；条目被删以后照样在））、`backlinks`（链到这一页的页 `[{name, title}]`）、`followUps`（这一页没做完的跟进 `[{id, text, due}]`）、`history`（改过它的提交，新的在前，最多 30 个，每个 `commit`、`at`、`who`、`bySteward`、`line`、`canUndo`：只有沿主线最新的、这一页之后没再变过的能撤销，同步带进来的不能）、`suggestions`（这一页的建议）、`note`（页头的一行说明）、`tidy`（和 Git 仓库同步时两边都留下了、请你自己合并的一行，没有为 `null`）。读这一页时去掉它的未读标记（去掉了才发 `steward` 通知）。没有这一页时 404。
- `PUT /api/steward/wiki/page` 带 `name`、`text`（整页的 Markdown）和 `base`（开始编辑时这一页的全文）保存，这一页现在的全文不是 `base`（编辑期间被管家或别的编辑器改过）时 400；没有这一页时新建（不给 `text` 时带 `kind` 建一页空的，放进这个种类的文件夹），按用户的提交，返回 `{"name"}`（路径）；页名不合格、`kind` 不认识、和已有的页重名、内容为空时 400。`DELETE /api/steward/wiki/page?name=` 删掉这一页（Git 历史里还在）。`POST /api/steward/wiki/page/restore` 带 `{"name", "commit"}` 把那次提交改过的页放回提交之前，其中有一页之后又变过时 400。见[管家：Wiki](../domains/20261206-steward_wiki.md#wiki)。
- `POST /api/steward/suggestions/{id}/adopt` 采纳一条建议，按用户的提交改那一页；用户写的那句已经改过或删了、这一页删了时建议作废（不再列出）并返回 400。`POST /api/steward/suggestions/{id}/dismiss` 不用。已经处理过时 400。
- `POST /api/steward/wiki/remote` 带 `{"url"}` 测试这个 Git 仓库，返回 `{connected, checks: [{line, state, tone, detail}]}`：`state` 是 `ok`、`failed` 或 `unknown`（测不出来，不拦），有一项 `failed` 就不连接，`connected` 为假；都通过就保存地址，在后台同步一次。每项最多 20 秒，仓库里已有 Wiki 时取它最多 2 分钟。`DELETE /api/steward/wiki/remote` 断开，本机和仓库里的 Wiki 都不动。`POST /api/steward/wiki/remote/sync` 立即同步，没连接时 400。`POST /api/steward/wiki/remote/answer` 带 `{"choice"}`（`remove`、`keep`、`theirs`、`ours`，要和 `wiki.remote.ask` 给的对上）回答同步要你决定的事，没有要决定的、选的不对应时 400。见[同步到 Git 仓库](../domains/20261206-steward_wiki.md#remote)。
