# 管家的存储

本文记录管家存在 SQLite 里的表和日志的种类。管家由哪几部分组成、设置和密钥放在哪里见[管家：模型](20261202-steward.md#model)，每张表加在哪个数据版本见[数据模型：数据升级](../architecture/20261031-data_model.md#migrations)。

<a id="storage"></a>
## 存储

管家的表都以 `steward_` 开头，按主题分在 `backend/src/db/` 的几个文件里读写：`steward.rs` 管条目、跟进、对话、跳过的事和清空；`steward_log.rs` 管日志；`evidence.rs` 管[通知的证据](20261206-steward_sources.md#evidence)；`weixin.rs` 管[微信](20261206-steward_weixin.md#weixin)的连接和发件箱；`judge.rs` 管[主动判断](20261206-steward_judging.md#judging)；`teams.rs` 管[交给团队](20261206-steward_teams.md#teams)的事；`wiki.rs` 管 [Wiki](20261206-steward_wiki.md#wiki) 的引用、建议和标记；`tidy.rs` 管[整理文件夹](20261206-steward_sources.md#tidy)的方案。对用户的了解不在表里，在 Wiki 的文件里。

| 表 | 一行是什么 | 说明 |
| --- | --- | --- |
| `steward_items` | 信息源收来的一个条目 | `source`（信息源 id）加 `key`（文件的相对路径、记录文件的路径、通知的 `uuid`，没有时是行号加送达时间）唯一；一条通知一个条目，内容改了就覆盖成最新的；`title`、`body`、`at`（事情发生的时间：文件和记录最后修改、通知送达）、`seen_at`（收进来的时间）、`link`（连接器的条目在原处的地址，别的为空，数据版本 59 加）。内容没变的条目不重写 |
| `steward_follow_ups` | 一条跟进 | `text`、`due`、`done_at`、`team`（管家认出的团队，工作区 id，可空）、`page`（相关的 Wiki 页，可空）、`run`（派出后的目标 Run）、`closed_why`（管家关掉它的依据；开着的、用户自己勾掉的为空，数据版本 58 加），见[跟进](20261206-steward_teams.md#follow_ups) |
| `steward_citations` | Wiki 一个脚注引用的条目 | 不可变；`item`、`source`（当时信息源的名字）、`title`、`quote`（从条目原文摘的一句）、`body`（当时条目的正文），条目被删以后照样在 |
| `steward_wiki_marks` | Wiki 的一页上次被管家改和被用户打开的时间 | `page`（路径）、`changed_at`、`seen_at`；`changed_at` 晚于 `seen_at` 就是没看过，见 [Wiki](20261206-steward_wiki.md#wiki) |
| `steward_suggestions` | 管家想改用户写的内容，等用户决定 | `page`（页的路径，同名的两页分得开）、`item`（`i3`，摘要为空）、`action`（`update`、`retract`、`summary`）、`was`（当时用户写的）、`text`、`why`、`refs`（引用 id）、`state`（`open`；`accepted` 采纳；`dismissed` 用户不要；`replaced` 同一条的新建议替掉了它；`void` 作废：用户改过那句，或页删了）；用户不要过的同一条（同一句原文、同样的改法）不再提 |
| `steward_tidy_plans` | 管家给一个文件夹提的整理方案 | `source`、`path`（提方案时文件夹的位置，信息源换了文件夹后不再适用）、`title`、`why`、`changes`（按顺序的改动：`op`（`mkdir`、`move`、`trash`）和它的路径、`group`、`bytes`、`modified`（提方案时的修改时间，执行前比对））、`state`（`open` 等确认；`done` 执行了；`dismissed` 用户不用；`replaced` 同一个文件夹的新方案取代了它）、`decided_at`。数据版本 72 加，删信息源时一起删 |
| `steward_messages` | 对话里的一句话或一份简报 | `kind`：`user`（用户）、`reply`（管家的回答）、`brief`（简报）、`tell`（主动告诉你，组成部分在 `steward_tells`）、`digest`（留下的事，列的事件在 `steward_digest_members`）、`team`（管家派出的 Run 的动态，组成在 `steward_team_notes`）；`via`：在哪里说的（`app` 或 `weixin`，回答和它回答的那句相同，简报、主动告诉你、留下的事和数据版本 44 之前的都是 `app`）；`images`：用户随这句发的图片（`[{file, mimeType, size}]`，文件在 `data/steward/images/<消息 id>/`，数据版本 47 之前的都没有）；`looked`：回答时查了哪些连接器、各几次（`[{source, count}]`，数据版本 59 之前的和别的都是空） |
| `steward_skipped` | 连接器找到、没收的一件事 | `source` 加 `key` 唯一；只有 `title`、`who`（谁、在哪）、`why`（`recipes::Why`：没打开的种类 `off`、选了跳过的 `rule`、另一个连接器已经收的 `duplicate`）、`at`、`seen_at`。只给用户看，不发给模型；留 7 天，之后又收进来的删掉。数据版本 59 加，见[连接器](20261206-steward_sources.md#connectors) |
| `steward_log` | 管家或用户做过的一件事 | `kind` 和 `data`，见下表；`undone_at` 是撤销的时间。日志只存类型化的数据：每种 `kind` 的 `data` 有自己的结构（`backend/src/db/steward_log.rs` 的 `LogData`，一种一个变体），写的一方构造它，读的一方按变体取字段，读不成该种类结构的行是错误。`data` 里另有 `by`：显示在哪条消息下面（做这件事的唤醒所回答的消息），没有时不写。文字由视图按用户的语言写 |
| `steward_evidence` | 一条通知的一个版本 | 不可变；`source`、`record_by`、`record`、`digest` 唯一 |
| `steward_notice_cursors` | 一个通知信息源读到了哪里 | 一个信息源一行 |
| `steward_gaps` | 读通知时看到的一处缺口 | `kind`：`rows`（`first` 到 `last` 的行号没读到）或 `replaced`（数据库换了） |
| `steward_weixin` | 连着的微信 ClawBot（最多一行） | `id`（这次连接的编号，每次连接新生成）、`bot_id`、`user_id`（扫码的人）、`base_url`、`protocol`、同意和连接的时刻、收消息的游标 `cursor`、最近收到 `last_in`、失效 `lapse`（`paused` 或 `stopped`）和它的时刻 |
| `steward_weixin_seen` | 收过的一条微信消息 | `id` 是 ClawBot 账号加微信消息的 id（没有时是发送人和时刻），7 天后删；清空对话不删，免得微信重放的消息回到对话里 |
| `steward_weixin_outbox` | 发到微信的一条：回答、简报或团队消息，和它的结果 | `message`（消息的 id：回答记在它回答的那条用户消息上，简报和团队消息记在自己身上）、`kind`（`answer`、`brief`、`team`，`OutboxKind`）、`reply`（回答的 id，只有 `answer` 有，没有回答时为空）、`outcome`（`WeixinDelivery`，三种同一套，只有 `answer` 用 `sending`：回答已写进 `reply`、还没发出）、`at`（结果记下的时刻）；回答随对话一起删，简报随简报一起删，团队消息在清空对话时不再发（`expired`） |
| `steward_grant` | 授权代际 | 只有一行 `n`，删除全部数据也不清零 |
| `steward_events` | 一个要判断的事件 | `evidence` 唯一（一个证据版本最多一个事件）；`held`（`quiet`，留到摘要的原因，留下时的事实）、`dropped`（`revoked`：授权撤回；`stale`：留了 3 天以上，见[留下的事](20261206-steward_judging.md#judging)）、`expires_at`（出事件后 6 小时） |
| `steward_batches`、`steward_batch_members` | 一批事件和它的成员 | `state`：`claimed`、`released`、`committed`、`failed`、`voided`；成员不变，重试还是这一批；`receipt` 是提交的回执 |
| `steward_attempts` | 对一批的一次尝试 | 领取时冻结的 `grant_n`、`api`、`base_url`、`model`；`requests`（准入的模型请求数）；`outcome`：`committed`、`failed`、`preempted`、`voided`、`interrupted` |
| `steward_decisions` | 一个事件的决定 | `event` 唯一；`kind`（`tell`、`skip`）、`message`（告诉你的消息，清空对话后为空）。模型交来的没打扰的原因和备注只进回执里的请求，不另存（没有地方读它们） |
| `steward_tells` | 一条主动告诉你的组成 | `message`、`title`、`next`、`evidence`（引用的证据 id） |
| `steward_digests`、`steward_digest_members` | 一份留下的事和它列出的事件 | `event` 唯一（一个事件只被一份列出）；`more`（没列出的件数） |
| `steward_delegations` | 管家为用户的一句话给一个团队写的目标 | `said`（用户消息的 id）、`via`、`said_at`、`words`（用户的原话，清空对话后仍在）、`workspace`、`goal`、`context`（管家补充的背景）、`state`（`draft`、`dispatched`、`declined`）、`why`（起草的原因：`ask` 或 `outside`）、`code`（草稿的编号，「派N」的 N，派出或不派后清空）、`run`；作废和过期不存，由时间和设置推出 |
| `steward_team_notes` | 一条团队消息的组成 | `message`（`team` 消息的 id）、`run`、`seq`（事件的序号，`run` 加 `seq` 唯一，一个事件只写一次）、`kind`（`question`、`approval`、`input`、`delivered`、`failed`、`stopped`）、`n`（对话里的编号）、`key`（提问和请求的 key）；发到微信的结果在 `steward_weixin_outbox`（`team`），不发到微信时没有那一行；随对话一起删 |

| 日志的 `kind` | `data` | 能不能撤销 |
| --- | --- | --- |
| `wiki` | `page`（路径）、`commit`、`author`（写的人的邮箱，`Author`，见 [Wiki](20261206-steward_wiki.md#wiki)）、`line`（改了什么） | 能：把这一页放回这次提交之前，只在之后没人改过它时 |
| `suggested` | `suggestion`、`page`、`text` | 不能（建议本身在卡片上采纳或不用） |
| `follow_up` | `followUp`、`text` | 能：删掉这条跟进，只在它还在、没有派给团队（或派出的 Run 已停止、失败）时 |
| `follow_up_changed` | `followUp`、`text`、`due`（改成的）、`was`（`{text, due}`，改之前的）、`why` | 能：改回 `was`，只在跟进还在、还开着、没有派给团队、内容和时间仍是这次改成的样子时 |
| `follow_up_closed` | `followUp`、`text`、`why` | 能：重新打开，只在跟进还在、没有派给团队、仍是管家关掉的（用户没重新打开或自己勾过）时 |
| `judged` | `batch`、`count`、`told`（告诉你的消息）、`skipped` | 不能 |
| `inspected` | `changed`（这次巡检改了几次）；这一晚巡检过就靠它判断 | 不能（改了的页各有自己的 `wiki` 一行） |
| `brief` | `brief`（简报消息的 id）、`collected`（上一份简报以来每个信息源收进了多少条，`[{source, name, count}]`）；今天写过简报就靠它判断，简报删了这一行也留着 | 不能（简报在简报页上删） |
| `digest` | `message`、`count` | 不能 |
| `delegated` | `run`、`team`、`goal`，另有二者之一（`DelegatedFrom`）：管家替用户的话写的带 `delegation`，用户派出的跟进带 `followUp` | 能：停止这个 Run，只在它还没交付时 |
| `drafted` | `delegation`、`team`、`goal`、`code` | 不能（草稿在对话上方的条里处理） |
| `relayed` | `run`、`team`、`text` | 不能 |
| `answered` | `run`、`team`、`n`、`answer` | 不能 |
| `stopped` | `run`、`team` | 不能 |
| `tidy_looked` | `source`、`name`（文件夹的名字）、`plan`（提了方案时它的 id，没提为空）、`count`（几项）；看文件夹的间隔靠它判断 | 不能（方案在对话上方的条里执行或不用） |
| `tidied` | `plan`、`source`、`path`、`title`、`done`（做了的每项，移到废纸篓的带 `trashed`：放到了哪里）、`skipped`（跳过的每项和原因） | 能：按相反的顺序还原，只在信息源还在、还是这个文件夹时；还原不了的项写进撤销的结果 |
| `organized` | `since`、`until`（这次整理读到的条目收进时间，收集之后取）、`count` | 不能。只在整理成功后写，下一次整理从它的 `until` 之后读；「操作记录」不列它，取最新的日志时也不取（`Db::log`） |
