# 管家的存储

本文记录管家存在 SQLite 里的表和操作记录的种类。管家由哪几部分组成、设置和密钥放在哪里见[管家：模型](20261202-steward.md#model)，每张表加在哪个数据版本见[数据模型：数据升级](../architecture/20261213-data_migrations.md#migrations)。

<a id="storage"></a>
## 存储

管家的表都以 `steward_` 开头，按主题分在 `backend/crates/janus-steward/src/store/` 的几个文件里读写：`mod.rs` 管条目、跟进、对话（连同它的起点和摘要）、跳过的事和清空；`activity.rs` 管操作记录；`notifications.rs` 管[读通知](20261206-steward_sources.md#reading_notifications)的游标；`wechat.rs` 管[微信](20261206-steward_wechat.md#wechat)的连接和发件箱；`projects.rs` 管[派活和团队消息](20261206-steward_projects.md#teams)；`wiki.rs` 管 [Wiki](20261206-steward_wiki.md#wiki) 的引用、建议和标记；`tidy.rs` 管[收拾文件夹](20261206-steward_sources.md#tidy)的方案。对用户的了解不在表里，在 Wiki 的文件里。

分两节：[表](#storage_tables)列出每张表一行是什么，[操作记录的种类](#storage_activity)列出 `steward_activity` 每种 `kind` 的 `data` 和能不能撤销。

<a id="storage_tables"></a>
### 表

| 表 | 一行是什么 | 说明 |
| --- | --- | --- |
| `steward_items` | 信息源收来的一个条目 | `source`（信息源 id）加 `key`（文件的相对路径、记录文件的路径、通知的 `uuid`，没有时是行号加送达时间）唯一；一条通知一个条目，内容改了就覆盖成最新的；`title`、`body`、`summary`（收集的 Agent 写的一两句，别的信息源和数据版本 75 之前的为空）、`at`（事情发生的时间：文件和记录最后修改、通知送达）、`seen_at`（收进来或最后一次改动的时间，改动时至少加 1 毫秒）、`link`（连接器的条目在原处的地址，别的为空，数据版本 59 加）。内容没变的条目不重写 |
| `steward_items_terms` | 条目的全文索引（FTS5，数据版本 101 加） | 每个条目一行：`id`、`seen` 对应条目的 `id` 和 `seen_at`，`title`、`summary`、`body` 是切好的词；按词搜索之前补齐，条目删掉或改了的行同时删掉，见[检索](../architecture/20261214-search.md#item_index) |
| `steward_follow_ups` | 一条跟进 | `text`、`due`、`state`（`open`、`done`、`dismissed`、`closed`、`deleted`，数据版本 104 加）、`closed_at`（离开 `open` 的时刻，数据版本 104 前叫 `done_at`）、`source`（谁记的：管家 `steward`，或 Janus 整理项目记忆时 `consolidation`；数据版本 123 加，已有的是管家）、`project`（是哪个项目的事，项目的 id，可空；交到一个项目后是那个项目；数据版本 132 前是 `team`）、`page`（相关的 Wiki 页，可空）、`run_id`（交出后的目标 Run 或对话）、`sent_to`（交给了哪一种：团队的目标 Run `team` 或对话 `chat`，没交出时为空；数据版本 123 加，已派出的是 `team`）、`consolidation`（Janus 从哪次项目记忆整理记的，整理的 id，管家记的为空；一次整理最多一条，唯一索引）和 `detail`（Janus 为交出时的目标写好的内容：记忆、用户的原话和对谁说的、请求；管家记的为空。两项都是数据版本 124 加）、`closed_why`（管家关掉它的依据，只在 `closed` 时有，数据版本 58 加）、`reminded_due`（上一次提醒过的截止时间，和 `due` 相同就不再提醒；数据版本 75 加，升级时已过截止时间的算提醒过），见[跟进](20261206-steward_projects.md#follow_ups) |
| `steward_citations` | Wiki 一个脚注引用的条目 | 不可变；`item`、`source`（当时信息源的名字）、`title`、`quote`（从条目原文摘的一句）、`body`（当时条目的正文），条目被删以后照样在 |
| `steward_wiki_marks` | Wiki 的一页上次被管家改和被用户打开的时间 | `page`（路径）、`changed_at`、`seen_at`；`changed_at` 晚于 `seen_at` 就是没看过，见 [Wiki](20261206-steward_wiki.md#wiki_history) |
| `steward_suggestions` | 管家想改用户写的内容，等用户决定 | `page`（页的路径，同名的两页分得开）、`item`（`i3`，摘要为空）、`action`（`update`、`retract`、`summary`）、`was`（当时用户写的）、`text`、`why`、`refs`（引用 id）、`state`（`open`；`adopted` 采纳；`dismissed` 用户不要；`replaced` 同一条的新建议替掉了它；`void` 作废：用户改过那句，或页删了）；用户不要过的同一条（同一句原文、同样的改法）不再提 |
| `steward_tidy_plans` | 管家给一个文件夹提的收拾方案 | `source`、`path`（提方案时文件夹的位置，信息源换了文件夹后不再适用）、`title`、`why`、`changes`（按顺序的改动：`op`（`mkdir`、`move`、`trash`）和它的路径、`group`、`bytes`、`modified`（提方案时的修改时间，执行前比对））、`state`（`open` 等确认；`done` 执行了；`dismissed` 用户不用；`replaced` 同一个文件夹的新方案取代了它）、`decided_at`。数据版本 72 加，删信息源时一起删 |
| `steward_messages` | 对话里的一句话或一份简报 | `kind`：`user`（用户）、`reply`（管家的回答）、`brief`（简报）、`team`（管家派出的 Run 的动态，组成在 `steward_team_messages`）、`due`（跟进到期的提醒）；写简报的请求只在前台的队列和上下文里，不存。`via`：在哪里说的（`app` 或 `wechat`，回答和它回答的那句相同，简报、到期提醒和数据版本 44 之前的都是 `app`）；`images`：用户随这句发的图片（`[{file, mimeType, size}]`，文件在 `data/steward/images/<消息 id>/`，数据版本 47 之前的都没有）；`looked`：回答时查了哪些连接器、各几次（`[{source, count}]`，数据版本 59 之前的和别的都是空）；`pages`：回答的那一轮按名字附上的 Wiki 页的路径（`["人/张三"]`，见[按名字附页](20261202-steward.md#named_pages)；数据版本 106 之前的和别的都是空） |
| `steward_conversation` | 对话从哪里开始、较早的部分写成的摘要（只有一行） | `since`（对话的起点：上一次清空的时刻）；`summary`、`upto_at` 和 `upto_id`（摘要覆盖到的最后一条消息的时间和 id，只往后不往回）、`summarized_at`，没有摘要时都为空。清空对话时 `since` 设为那一刻、摘要清掉；删除全部数据时整行删掉。数据版本 74 加，读写见[对话的上下文](20261202-steward.md#context) |
| `steward_skips` | 收集的 Agent 看过、没收的一件事 | `source` 加 `key` 唯一（`key` 是它给的键，没给时是标题）；`title`、`reason`（它写的原因）、`at`。只给用户看，不发给模型；留 7 天，之后又收进来的删掉。数据版本 75 加（取代原来按规则跳过的 `steward_skipped`，旧的记录不留），见[收集的 Agent](20261206-steward_sources.md#collect) |
| `steward_activity` | 操作记录：管家或用户做过的一件事 | `kind` 和 `data`，见[操作记录的种类](#storage_activity)；`undone_at` 是撤销的时间。操作记录只存类型化的数据：每种 `kind` 的 `data` 有自己的结构（`backend/crates/janus-steward/src/store/activity.rs` 的 `ActivityData`，一种一个变体），写的一方构造它，读的一方按变体取字段，读不成该种类结构的行是错误。`data` 里另有 `by`：显示在哪条消息下面（做这件事的唤醒所回答的消息），没有时不写。文字由视图按用户的语言写 |
| `steward_notification_cursors` | 一个通知信息源读到了哪里 | 一个信息源一行：`delivered`、`rec_id`、`file`（数据库文件的 inode），见[读通知](20261206-steward_sources.md#reading_notifications) |
| `steward_wechat` | 连着的微信 ClawBot（最多一行） | `id`（这次连接的编号，每次连接新生成）、`bot_id`、`user_id`（扫码的人）、`base_url`、`protocol`、同意和连接的时刻、收消息的游标 `cursor`、最近收到 `last_in`、失效 `lapse`（`paused` 或 `stopped`）和它的时刻 |
| `steward_wechat_seen` | 收过的一条微信消息 | `id` 是 ClawBot 账号加微信消息的 id（没有时是发送人和时刻），7 天后删；清空对话不删，免得微信重放的消息回到对话里 |
| `steward_wechat_outbox` | 发到微信的一条：回答、简报、团队消息或到期提醒，和它的结果 | `message`（消息的 id：回答记在它回答的那条用户消息上，其余记在自己身上）、`kind`（`answer`、`brief`、`team`、`due`，`OutboxKind`）、`reply`（回答的 id，只有 `answer` 有，没有回答时为空）、`outcome`（`WechatDelivery`，三种同一套，只有 `answer` 用 `sending`：回答已写进 `reply`、还没发出）、`at`（结果记下的时刻）；回答随对话一起删，简报随简报一起删，团队消息在清空对话时不再发（`expired`） |
| `steward_dispatches` | 派活：管家为用户的一句话写的目标，交给团队或一个对话，和用户从「跟进」交给对话的跟进开的对话 | `source`（为什么开：用户的消息 `message`，或交出的跟进 `follow_up`，跟进的 id 在 `follow_up`；数据版本 123 加，已有的都是消息）、`said`（用户消息的 id）、`via`、`said_at`、`words`（用户的原话，清空对话后仍在；跟进开的这四列为空，不读）、`project`（在哪个项目做，项目的 id，空为临时对话）、`who`（谁来做，`Who` 的 JSON；是团队任务还是对话由它推出，不另存。这两列数据版本 132 加，代替 `team`、`target`、`employee`、`agent` 和文件夹的路径）、`goal`、`context`（管家补充的背景）、`state`（`draft`、`sending`、`dispatched`、`declined`；`sending` 是认领了、Run 或对话正在建）、`code`（草稿的编号，「派N」的 N，派出或不派后保留，用来告诉再说「派N」的人它怎样了；之前处理过的为空）、`run_id`（派出的 Run 或对话，认领时就写下）；作废和过期不存，由时间和设置推出 |
| `steward_team_messages` | 一条团队消息的组成 | `message`（`team` 消息的 id；补读时合成的一条消息有几行，数据版本 126 起不唯一，有索引）、`run_id`、`seq`（事件的序号，`run_id` 加 `seq` 是主键，一个事件只写一次）、`kind`（`question`、`approval`、`input`、`delivered`、`failed`、`stopped`、`replied`、`quiet`、`queued`、`seat_wait`、`paused`）；派出的 Run 和其他目标 Run 的都写在这里、`n`（对话里的编号）、`key`（提问和请求的 key）；发到微信的结果在 `steward_wechat_outbox`（`team`），不发到微信时没有那一行；随对话一起删 |
| `steward_team_watch` | 任务的事件读到了什么时候 | 一行（`id` 为 1）：`read_to`（毫秒），Janus 再启动时从这里补读团队消息，见[项目和团队](20261206-steward_projects.md#teams)；数据版本 126 加上，升级的从升级的那一刻算起；删除管家的数据时不删 |

数据版本 75 删掉了主动判断用的表（`steward_grant`、`steward_events`、`steward_batches`、`steward_batch_members`、`steward_attempts`、`steward_decisions`、`steward_tells`、`steward_digests`、`steward_digest_members`）、通知的证据和缺口（`steward_evidence`、`steward_gaps`）、对话里的 `tell` 和 `digest` 消息，以及操作记录里的 `judged` 和 `digest`，见 [ADR：管家去掉主动判断](../decisions/20261208-steward_no_judging.md)。

<a id="storage_activity"></a>
### 操作记录的种类

| 操作记录的 `kind` | `data` | 能不能撤销 |
| --- | --- | --- |
| `wiki` | `page`（路径）、`commit`、`author`（写的人的邮箱，`Author`，见 [Wiki](20261206-steward_wiki.md#wiki_history)）、`line`（改了什么） | 能：把这一页放回这次提交之前，只在之后没人改过它时 |
| `suggested` | `suggestion`、`page`、`text` | 不能（建议本身在卡片上采纳或不用） |
| `follow_up` | `followUp`、`text` | 能：删掉这条跟进，只在它还在、没有交出去（或交出的 Run 或对话已停止、失败、删掉）时 |
| `follow_up_changed` | `followUp`、`text`、`due`（改成的）、`was`（`{text, due}`，改之前的）、`why` | 能：改回 `was`，只在跟进还在、还开着、没有交出去、内容和时间仍是这次改成的样子时 |
| `follow_up_closed` | `followUp`、`text`、`why` | 能：重新打开，只在跟进还在、没有交出去、仍是管家关掉的（用户没重新打开或自己勾过）时 |
| `revisited` | `changed`（这次回看改了几次）；这一晚回看过就靠它判断；数据版本 75 把原来的 `inspected` 改成回看的这一种 | 不能（改了的页各有自己的 `wiki` 一行） |
| `collected` | `source`、`name`（当时信息源的名字）、`kept`、`skipped`：收集的 Agent 这一轮在一个账号里收了几条、跳过几条；两样都没有时不写 | 不能 |
| `brief` | `brief`（简报消息的 id）、`collected`（上一份简报以来每个信息源收进了多少条，`[{source, name, count}]`）；今天写过简报就靠它判断，简报删了这一行也留着 | 不能（简报在「简报」上删） |
| `dispatched` | `run`、`to`（交给了谁：团队任务是 `team` 带 `project`，对话是 `chat` 带 `with`，都是当时的名字，`PassedTo`）、`goal`，另有二者之一（`DispatchedFrom`）：管家替用户的话写的带 `dispatch`，用户派出的跟进带 `followUp` | 团队任务能：停止这个 Run，只在它还没交付时；对话不能 |
| `drafted` | `dispatch`、`to`（同 `dispatched`）、`goal`、`code` | 不能（草稿在对话上方的条里处理） |
| `relayed` | `run`、`to`、`text` | 不能 |
| `answered` | `run`、`to`、`n`、`answer` | 不能 |
| `stopped` | `run`、`to` | 不能 |
| `retried` | `run`、`to`；让失败或中断的 Run 从中断处继续后写 | 不能 |
| `loop_woken` | `loop`（值班的 id）、`name`（当时的名字）、`project`（项目的名字）；让值班现在醒来后写 | 不能 |
| `used` | `tools`（每个工具一项：`server`、`tool`、`count`、`failed`）、`code`（是不是 `run_code` 的脚本调用的）；前台调用资源库的工具后写，见[管家：资源库](20261202-steward.md#library) | 不能（工具已经执行） |
| `ran` | `command`（命令的前 500 字）、`end`（`exited` 带 `code`，或 `signaled`、`timed_out`、`stopped`）、`ms`（用时）；前台运行命令后写，不带输出，见[管家：Shell](20261202-steward.md#shell) | 不能（命令已经执行） |
| `tidy_looked` | `source`、`name`（文件夹的名字）、`plan`（提了方案时它的 id，没提为空）、`count`（几项）；归纳带上这个文件夹并成功后写，文件夹的间隔靠它判断 | 不能（方案在对话上方的条里执行或不用） |
| `tidied` | `plan`、`source`、`path`、`title`、`done`（做了的每项，移到废纸篓的带 `trashed`：放到了哪里）、`skipped`（跳过的每项和原因） | 能：按相反的顺序还原，只在信息源还在、还是这个文件夹时；还原不了的项写进撤销的结果，留在这一行上（`done` 只剩它们）等再撤销 |
| `organized` | `since`、`until`（这次归纳读到的条目收进时间，收集之后取）、`count` | 不能。只在归纳读到东西并且成功后写，下一次归纳从它的 `until` 之后读；「操作记录」不列它，取最新的操作记录时也不取（`Db::activity`） |
| `nothing_new` | 无 | 不能。归纳时没有新条目、也没有到期的文件夹，没有唤醒模型；只留最新一行，用来算[下一次归纳](20261202-steward.md#next_look)。「操作记录」不列它 |
| `tried` | `what`（`organize`、`brief`、`revisit`）、`slot`（该做的时间）、`madeUp`（是不是补的） | 不能。管家到点开始做这件事时写，不管后来做没做成，重启后靠它知道[要不要补](20261222-on_its_own.md#made_up_once)；每种只留最新一行。用户要的不写。「操作记录」不列它 |
| `checked` | `source`、`slot`（到点该收的时间）、`madeUp`、`went`（上一次收成的时间，没有时为 `null`）；行的时间是上一次到点开始收的时间 | 不能。每个连接器只有一行，重启后靠它知道[什么时候再收](20261206-steward_sources.md#collect_times)；退出登录、删除信息源、撤回同意时删掉。「操作记录」不列它 |
