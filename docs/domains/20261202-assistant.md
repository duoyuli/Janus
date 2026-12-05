# 个人助理

个人助理是用户自己的一个 Agent，和团队、对话分开：它从用户打开的信息源收集条目，把对用户的了解写进用户能自己改的 Wiki，每天写一份简报，回答用户的消息，记下要跟进的事并让用户一键派给团队，给用户允许整理的文件夹提改动方案。为什么这样设计、扩大了哪些信任边界见 [ADR](../decisions/20261202-personal_assistant.md)，安全上的限制见[安全边界：个人助理](../operations/20261031-security.md#assistant)，接口见 [HTTP API：个人助理](../interfaces/20261031-http_api.md#assistant)。

## 导航

- [模型](#model)：助理由哪几部分组成、设置的顺序时阅读。
- [存储](#storage)：修改助理存的条目、方案、跟进、对话和日志时阅读。
- [信息源](#sources)：新增或修改一种信息源时阅读。
- [系统通知](#notifications)：修改读通知数据库的方式、应用的分档时阅读。
- [通知的证据](#evidence)：修改通知怎样往后读、存成证据、保留多久时阅读。
- [sidecar](#sidecar)：修改 pi SDK 的接法、安装或和它通信的协议时阅读。
- [工具与自主等级](#tools)：给助理加工具或改它能做什么时阅读。
- [Wiki](#wiki)：修改页面的格式、助理改页的规则、谁写了什么、用户在别处的编辑、历史和撤销、私有页时阅读。
- [跟进](#follow_ups)：修改跟进的记法、派给团队的方式或它显示的状态时阅读。
- [唤醒](#wakes)：修改简报、对话、收集的时机，或用户对助理做过的事的操作时阅读。
- [主动判断](#judging)：修改事件、批次、授权代际、判断会话、提交、用户优先、留下的事或通知信息源上今天的数字时阅读。
- [改文件夹](#folder_changes)：修改改动方案的检查、执行和撤销时阅读。
- [简报回顾](#briefs)：修改简报的保留、回顾页和「那天之后」怎样算时阅读。
- [微信](#weixin)：修改助理和微信的连接、收发消息、只认谁、回复期限、简报发到微信或连接失效时阅读。
- [团队](#teams)：修改助理把事交给团队、草稿的确认、团队消息或它能对派出的 Run 做什么时阅读。

<a id="model"></a>
## 模型

助理由这几部分组成，代码在 `backend/src/assistant/`：

| 部分 | 位置 | 说明 |
| --- | --- | --- |
| 设置 | `configs` 的 `assistant`（`Settings`） | 名字（`name`，空为默认的 Janus；侧栏、助理的页面和它的系统提示都用它）、接口类型（`openai` 是 OpenAI Chat Completions，请求「地址/chat/completions」；`openai_responses` 是 OpenAI Responses，请求「地址/responses」；`anthropic` 是 Anthropic Messages，请求「地址/messages」）、地址、模型名、同意的时间（`consentedAt`）、每日简报的时间（`briefAt`，`HH:MM`，按 [Janus 的时区](20261202-time_zone.md)，空为不写；没存过设置时是 `08:30`）、简报要不要同时发到微信（`briefWeixin`，默认不发，见[简报发到微信](#brief_weixin)）、每隔多少分钟整理一次（`organizeMinutes`，`Settings::ORGANIZE_CHOICES` 之一：5、10、30、60、120、240、480、1440，默认 1440 即每天；没有新条目时不调用模型）、主动提醒的总开关（`proactive`，默认开）、安静时段（`quietFrom`、`quietTo`，`HH:MM`，默认 22:00–08:00，按 Janus 的时区，两个相同表示没有），见[主动判断](#judging)；每个工作区让不让它把事交给团队（`teams`，工作区 id 到 `ask` 或 `auto`，没列出的是 `off`，见[团队](#teams)）；密钥的版本（`keyVersion`，每存一次新密钥换一个，和密钥文件里的版本对上才用这把密钥；升级前存的密钥两边都是空）。简报时间在简报页的简报按钮面板里改，整理间隔在助理上下文页的「另一个我」（Wiki）上改。密钥不在这里，在 `data/secrets/assistant/key.json` |
| 信息源 | `configs` 的 `assistant_source`（`Source`） | 种类（`folder`、`sessions`、`notifications`）、名字、开关，各种类自己的字段：文件夹的 `path` 和 `organize`（是否允许提整理方案），会话的 `records`（每个目录和它是哪个 Agent 的记录：`Runtime` 的 `claude`、`codex` 或 `pi`），通知的 `path`（通知数据库）和 `apps`（读哪些应用，每个一档，见[系统通知](#notifications)） |
| 条目、方案、跟进、对话、日志 | `assistant_*` 表，见[存储](#storage) | |
| Wiki | `data/assistant/wiki/`（`Layout::assistant_wiki`），一个 Git 仓库 | 一页一个 Markdown 文件，见 [Wiki](#wiki) |
| 进行中的事 | `App.assistant`（`AssistantState`），只在内存里 | 正在做的唤醒（`doing`）、每种唤醒上一次出的错（`failure`，按 `Job` 各存一条）、正在跑的判断（`judging`，结束它的进程用）、正在回答的用户消息数（`foreground`）、应用上一次说用户在写的时间（`typing_at`）、sidecar 的安装状态（`install`）、每个信息源上一次收集的结果（`collected`）、每个信息源一把收集的锁（`collecting`）、微信的连接和收消息（`weixin`，见[微信](#weixin)）、正在回答的那条用户消息（`answering`）和这次唤醒读没读过外部的文字（`outside`，见[团队](#teams)）、这次唤醒读过的条目（`read_items`，Wiki 只能引用它们）、写 Wiki 的锁（`wiki`） |
| 微信 | `assistant_weixin` 一行、`data/secrets/assistant/weixin.json` | 连着的 ClawBot，见[微信](#weixin) |

设置分三步，视图的 `setup.step` 说现在到哪一步：`model`（选接口、填模型和密钥）→ `consent`（读过隐私说明后同意）→ `sources`（加至少一个信息源）→ 没有（设置好了）。模型、密钥和同意都有了才收集和唤醒（`assistant_ready`）。工具回调也在做事前核对：它在一把锁（`acting`）里先看同意还在，再写它要写的（例如一条跟进和那一行日志）；撤回同意、保存设置和「删除助理的全部数据」也拿这把锁，从读设置起拿到写完，所以保存设置不会把它读到的、已经撤回的同意写回去。所以一次唤醒停得太晚、工具正在做事时，撤回或删除等它写完再进行（删除会连它写的一起删掉），之后再调用的工具什么都不写。「删除助理的全部数据」（`DELETE /api/assistant`）先撤回同意、断开微信，再清掉设置、密钥、信息源、全部 `assistant_*` 表、对话里的图片和 Wiki 的文件夹（连同它的历史），sidecar 留在 `cache/` 里；整个过程在下面说的 `acting` 锁里，同意撤回之后，同时完成的微信扫码确认也不会保存。

<a id="storage"></a>
## 存储

数据版本 36 加的六张表，读写在 `backend/src/db/assistant.rs`；数据版本 43 加的三张存通知的证据，读写在 `backend/src/db/evidence.rs`，见[通知的证据](#evidence)；数据版本 44 加的三张存微信的连接和收发，读写在 `backend/src/db/weixin.rs`，见[微信](#weixin)（数据版本 48 在同一处加了简报发到微信的结果）；数据版本 45 加的九张存主动判断，读写在 `backend/src/db/judge.rs`，见[主动判断](#judging)；数据版本 49 加的两张存交给团队的事，读写在 `backend/src/db/teams.rs`，见[团队](#teams)；数据版本 52 删掉了「关于我」的记忆表（了解改写在 [Wiki](#wiki) 的文件里），把待办表换成跟进表，加了 Wiki 的引用和建议两张，读写在 `backend/src/db/wiki.rs`：

| 表 | 一行是什么 | 说明 |
| --- | --- | --- |
| `assistant_items` | 信息源收来的一个条目 | `source`（信息源 id）加 `key`（文件的相对路径、记录文件的路径、通知的 `uuid`，没有时是行号加送达时间）唯一；一条通知一个条目，内容改了就覆盖成最新的；`title`、`body`、`at`（事情发生的时间：文件和记录最后修改、通知送达）、`seen_at`（收进来的时间）。内容没变的条目不重写 |
| `assistant_proposals` | 一个整理文件夹的方案 | `source`、`title`、`why`、`ops`（改动的 JSON 数组，见[改文件夹](#folder_changes)）、`status`（`open`、`approved`、`dismissed`）、决定的时间 |
| `assistant_follow_ups` | 一条跟进 | `text`、`due`、`done_at`、`team`（助理认出的团队，工作区 id，可空）、`page`（相关的 Wiki 页，可空）、`run`（派出后的目标 Run），见[跟进](#follow_ups) |
| `assistant_citations` | Wiki 一个脚注引用的条目 | 不可变；`item`、`source`（当时信息源的名字）、`title`、`quote`（从条目原文摘的一句）、`body`（当时条目的正文），条目被删以后照样在 |
| `assistant_suggestions` | 助理想改用户写的内容，等用户决定 | `page`、`item`（`i3`，摘要为空）、`action`（`update`、`retract`、`summary`）、`was`（当时用户写的）、`text`、`why`、`refs`（引用 id）、`state`（`open`、`accepted`、`dismissed`）；同一条的新建议替掉旧的 |
| `assistant_messages` | 对话里的一句话或一份简报 | `kind`：`user`（用户）、`reply`（助理的回答）、`brief`（简报）、`tell`（主动告诉你，组成部分在 `assistant_tells`）、`digest`（留下的事，列的事件在 `assistant_digest_members`）、`team`（助理派出的 Run 的动态，组成在 `assistant_team_notes`）；`via`：在哪里说的（`app` 或 `weixin`，回答和它回答的那句相同，简报、主动告诉你、留下的事和数据版本 44 之前的都是 `app`）；`images`：用户随这句发的图片（`[{file, mimeType, size}]`，文件在 `data/assistant/images/<消息 id>/`，数据版本 47 之前的都没有） |
| `assistant_log` | 助理或用户做过的一件事 | `kind` 和 `data`，见下表；`undone_at` 是撤销的时间。日志只存类型化的数据，文字由视图按用户的语言写 |
| `assistant_evidence` | 一条通知的一个版本 | 不可变；`source`、`record_by`、`record`、`digest` 唯一 |
| `assistant_notice_cursors` | 一个通知信息源读到了哪里 | 一个信息源一行 |
| `assistant_gaps` | 读通知时看到的一处缺口 | `kind`：`rows`（`first` 到 `last` 的行号没读到）或 `replaced`（数据库换了） |
| `assistant_weixin` | 连着的微信 ClawBot（最多一行） | `id`（这次连接的编号，每次连接新生成）、`bot_id`、`user_id`（扫码的人）、`base_url`、`protocol`、同意和连接的时刻、收消息的游标 `cursor`、最近收到 `last_in`、失效 `lapse`（`paused` 或 `stopped`）和它的时刻 |
| `assistant_weixin_seen` | 收过的一条微信消息 | `id` 是 ClawBot 账号加微信消息的 id（没有时是发送人和时刻），7 天后删；清空对话不删，免得微信重放的消息回到对话里 |
| `assistant_weixin_replies` | 一条微信来的用户消息的回答发回去没有 | `said`（用户消息的 id）、`reply`（回答的 id，没有回答时为空）、`outcome`、`at`；随对话一起删 |
| `assistant_weixin_briefs` | 一份简报发到微信没有 | `brief`（简报的 id）、`outcome`（和回答的结果同一套）、`at`；选了「简报同时发到微信」以后写的简报才有；随简报一起删 |
| `assistant_grant` | 授权代际 | 只有一行 `n`，删除全部数据也不清零 |
| `assistant_events` | 一个要判断的事件 | `evidence` 唯一（一个证据版本最多一个事件）；`held`（`quiet`，留到摘要的原因，留下时的事实）、`dropped`（`revoked`，授权撤回）、`expires_at`（出事件后 6 小时） |
| `assistant_batches`、`assistant_batch_members` | 一批事件和它的成员 | `state`：`claimed`、`released`、`committed`、`failed`、`voided`；成员不变，重试还是这一批；`receipt` 是提交的回执 |
| `assistant_attempts` | 对一批的一次尝试 | 领取时冻结的 `grant_n`、`api`、`base_url`、`model`；`requests`（准入的模型请求数）；`outcome`：`committed`、`failed`、`preempted`、`voided`、`interrupted` |
| `assistant_decisions` | 一个事件的决定 | `event` 唯一；`kind`（`tell`、`skip`）、`why`（`not_for_you`、`low_value`、`other`）、`note`、`grp`（第几个告诉你的组）、`message`（清空对话后为空） |
| `assistant_tells` | 一条主动告诉你的组成 | `message`、`title`、`next`、`evidence`（引用的证据 id） |
| `assistant_digests`、`assistant_digest_members` | 一份留下的事和它列出的事件 | `event` 唯一（一个事件只被一份列出）；`more`（没列出的件数） |
| `assistant_delegations` | 助理为用户的一句话给一个团队写的目标 | `said`（用户消息的 id）、`via`、`said_at`、`words`（用户的原话，清空对话后仍在）、`workspace`、`goal`、`context`（助理补充的背景）、`state`（`draft`、`dispatched`、`declined`）、`why`（起草的原因：`ask` 或 `outside`）、`code`（草稿的编号，「派N」的 N，派出或不派后清空）、`run`；作废和过期不存，由时间和设置推出 |
| `assistant_team_notes` | 一条团队消息的组成 | `message`（`team` 消息的 id）、`run`、`seq`（事件的序号，`run` 加 `seq` 唯一，一个事件只写一次）、`kind`（`question`、`approval`、`input`、`delivered`、`failed`、`stopped`）、`n`（对话里的编号）、`key`（提问和请求的 key）、`weixin`（发到微信的结果，和简报同一套，不发到微信时为空）；随对话一起删 |

| 日志的 `kind` | `data` | 能不能撤销 |
| --- | --- | --- |
| `wiki` | `page`、`commit`、`author`（写的人的邮箱，见 [Wiki](#wiki)）、`line`（改了什么） | 能：把这一页放回这次提交之前，只在之后没人改过它时 |
| `suggested` | `suggestion`、`page`、`text` | 不能（建议本身在卡片上采纳或不用） |
| `follow_up` | `followUp`、`text` | 能：删掉这条跟进 |
| `proposed` | `proposal`、`title`、`count` | 不能（方案本身在审批卡上处理） |
| `applied` | `proposal`、`title`、`source`、`done`（做了的改动，按顺序） | 能：倒序移回 |
| `judged` | `batch`、`count`、`told`（告诉你的消息）、`skipped` | 不能 |
| `digest` | `message`、`count` | 不能 |
| `delegated` | `run`、`team`、`goal`，助理替用户的话写的带 `delegation`，用户派出的跟进带 `followUp` | 能：停止这个 Run，只在它还没交付时 |
| `drafted` | `delegation`、`team`、`goal`、`code` | 不能（草稿在对话上方的条里处理） |
| `relayed` | `run`、`team`、`text` | 不能 |
| `answered` | `run`、`team`、`n`、`answer` | 不能 |
| `stopped` | `run`、`team` | 不能 |
| `collected` | `source`、`name`、`count` | 不能。通知每分钟收一次，这种行很多：「操作记录」不列它们，取最新的日志时也不取（`Db::log`），只有简报的「收进了多少」读它们 |

<a id="sources"></a>
## 信息源

每种信息源是一个插件（`sources.rs`），把读到的东西变成条目；收集时按 `source` 和 `key` 写进 `assistant_items`，有变化才写。系统通知每分钟收一次（macOS 只留很少的通知，很快就清掉；读的是本机的数据库，不外发），文件夹和会话每 15 分钟一次；写简报和整理之前、用户在助理上下文页的信息源点「现在看一遍」时全部收一次。只收开着的信息源，一个接一个；同一个信息源同一时间只有一次收集（`collecting` 的锁），定时的和「现在看一遍」撞上时后来的等前一个。每个的结果（时间和错误）记在内存里给视图；有新条目或某个信息源的错误变了才告诉应用，每分钟的收集没收到东西时不通知。

| 种类 | 读什么 | 怎样增量 |
| --- | --- | --- |
| `folder` | 目录下每个文件（跳过 `.` 开头的和 `node_modules`，最多 5 层、3000 个）：相对路径、大小、修改时间，文本文件（按扩展名，256 KB 以内）再加开头 1500 个字 | 修改时间没变的文件不重读；目录里没有了的文件删掉它的条目 |
| `sessions` | 先是 Janus 自己的会话（`janus`：对话 `chats`、团队 `teams`，`JanusRecords`），从 Janus 的记录里读（`Db::person_words`），不读 Agent 的会话记录（那里是 Janus 写给 Agent 的提示和说明）：每种最新的 300 个 Run 各一个条目，团队的写目标和用户之后发的消息，对话写用户发的消息，加上工作区的名字（没有时是目录）；不收用户撤回的消息，也不收以 `/` 开头的（团队的 `/goal` 是 Janus 对目标的包装）。然后是每个目录最新的 300 个记录文件：Claude Code 是 `projects/<项目>/<会话>.jsonl`（不读 `subagents/`），Codex 是 `sessions/<年>/<月>/<日>/rollout-*.jsonl`，Pi 是 `sessions/<项目>/<时间>_<会话>.jsonl`（位置和深度见 `Runtime::session_records`）。只取用户自己说的话：Claude 的 `user` 行里的文字（跳过 `isMeta`、工具结果、以 `<` 开头的系统包装），Codex 的 `event_msg` 里的 `user_message`，Pi 的 `message` 行里 `role` 为 `user` 的文字（同样跳过以 `<` 开头的）；加上项目路径（Claude 的 `cwd`，Codex 的 `session_meta`，Pi 第一行 `session` 的 `cwd`）。见 [ADR：个人助理也读 Pi 的会话记录](../decisions/20261202-assistant_reads_pi_sessions.md) | Janus 的会话每次都读，整条比较，有变化才写；记录文件的修改时间没变就不重读 |
| `notifications` | 见[系统通知](#notifications) | 从上次读到的地方往后读，另外重扫最近 30 分钟，见[通知的证据](#evidence) |

新建会话信息源时默认读 Janus 的对话和团队，以及用户家目录下的 `~/.claude/projects`、`~/.codex/sessions` 和 `~/.pi/agent/sessions` 里存在的那几个；用户再加目录时（另一个账号或 profile，`CLAUDE_CONFIG_DIR`、`CODEX_HOME`、`PI_CODING_AGENT_DIR` 指向的目录）只选目录，不用说是哪个 Agent 的，服务端认（`records_dir`）：目录要存在；按每种 Agent 看它可能存记录的位置（`Runtime::records_from`：目录里的 `projects` 或 `sessions`，Pi 还有 `agent/sessions`，或者选的就是这个目录），再看里面的样子（`Runtime::fits`）：Codex 按年份分目录，Claude Code 和 Pi 一个项目一个目录；只有文件的（Claude Code 自己的 `sessions`）不算，空目录哪个 Agent 都可能。有记录的优先于空目录；还认不出唯一一个时看路径里有没有 `.claude`、`.codex`、`.pi`，再认不出就拒绝，说要选哪几种 Agent 的目录。所以 `~/.claude`、`~/.codex`、`~/.pi`、profile 自己的目录和存记录的目录都能直接选。已经存下的目录带着 `of`，只在这一种 Agent 里找。重复的只留一个；不再读的目录或 Janus 会话，从它收进来的条目一起删。新建通知信息源时 `path` 是通知中心的数据库，`apps` 为空。删除信息源时它的条目一起删；通知信息源的证据只留版本的骨架，见[通知的证据](#evidence)。

<a id="notifications"></a>
## 系统通知

通知中心把通知存在 `~/Library/Group Containers/group.com.apple.usernoted/db2/db`（SQLite），只有拥有完整磁盘访问的进程能打开。Janus 用只读方式打开它（`notifications.rs`）：

- `record` 表每行一条通知：`rec_id`、`app_id`、`uuid`（通知自己的 id）、`data`（二进制属性列表）、`delivered_date`（从 2001 年起的秒数）；`app` 表给出 `app_id` 对应的 bundle id（`identifier`）。
- `data` 由 `bplist.rs` 读出，标题、副标题和正文在 `req` 的 `titl`、`subt`、`body`，线程在 `thre`（只有部分应用有：实测只有「信息」和 Codex 带，微信不带）。读不出的单条通知跳过。
- 每个应用一档（`Tier`，存在信息源的 `apps` 里，带入档的时刻 `since`）：`off` 不读，`collect` 只收集（进简报和回答时的搜索，不会被主动判断），`judge` 主动判断（安静时段来的先留着，结束后列进摘要），见[主动判断](#judging)。安静时段不分应用，主动判断的应用一律先留着；数据版本 46 把升级前设成 `judge_always` 的应用改成 `judge`，入档时刻不变。没列出的应用就是 `off`，所以 `apps` 只存别的档；升级时原来勾选的应用都成了 `collect`。一个应用都没选时不打开数据库。卡片上读 `GET /api/assistant/sources/{id}/apps`，列出有通知的应用和条数，每个选一档；档位表上方写明打开主动判断时发哪些字段、发给哪个接口和模型。
- Janus 自己的通知（bundle id `io.github.duoyuli.janus`，`notifications::JANUS_APP`）永远不读，也不出现在应用列表里：否则助理告诉用户的事会作为新通知回到助理。升级到数据版本 43 时，以前收进来的 Janus 自己的通知条目删掉。
- 没选的应用和 Janus 的行只取行号和送达时间（游标和缺口要用），它们的 `uuid` 和内容在查询里就不取出来。送达时间不是有限数字的行排不进顺序，跳过。
- 文件不存在（没有完整磁盘访问时连目录都列不出来）、打不开或没有这两张表时，信息源上显示原因，引导用户去「设置 › 通用 › macOS 权限」。

<a id="evidence"></a>
## 通知的证据

系统通知每分钟收一次（`notices.rs`）。macOS 保留的通知很少、随时清理，同一条通知还可能被应用原地改写，所以读到的每条通知先存成不可变的证据，再更新它的条目：

- **游标**：第一次读（还没有游标）时从这个信息源最新的条目和最近 30 分钟里较早的那个往后读，一条都没有就从头读。数据版本 42 收的条目以行号为键：再读到同一行（行号、送达时间和应用都对上）时，这个条目改用新键、保留原来的 id，不会多出一份；对不上的旧条目留着，30 天后照常删掉。之后按「送达时间、行号」的顺序分页读（一页 500 行，一次最多 20 页，剩下的下一分钟接着读），游标存这一对值（`assistant_notice_cursors`，跨重启）。游标是排序的下界，不是某一行：它指向的那行被 macOS 清掉了照样往后读。同一时刻送达的多行按行号分开，不漏不重。一页的证据、条目和游标在同一个事务里写，中途停下的下次从原游标重读，按版本去重，不会多出东西。
- **有界重扫**：每次另外重读最近 30 分钟送达、游标之前的行，捕捉应用原地改写的通知（新的版本）。更早的改写不再看。
- **数据库换了**：文件的 inode 和上次不同，说明 macOS 新建了数据库，它的送达时间可能比旧库读到的还早。这时从最近 30 分钟重建下界，只读这一段，并记一处 `replaced` 缺口；缺口和新的下界在读第一页之前一起写下，读到一半停了也不丢。打开前后 inode 变了（正在被换）时这一分钟不读。
- **缺口**：比读到过的最大行号大、却没读到的行号，记成一处 `rows` 缺口，和这一页的证据、游标在同一个事务里写；重扫读到的行也算读到过。它只是观察到的行号间隔，不说明 macOS 删了哪几条，也不折算成漏了几条通知；行号和送达顺序跨页不一致时，前一页记下的间隔可能在后面一页读到。
- **证据的版本**：一个版本是一条通知（`record`：通知的 `uuid`，`record_by` 为 `uuid`；没有 `uuid` 时是 `<数据库文件的 inode>:<行号>@<送达时间>`，`record_by` 为 `row`，换了库的同一行号不会被当成同一条，也不按标题归并）加它的文字摘要（`digest`：标题、副标题、正文的空白合成一个空格后的 SHA-256）。文字没变不出新版本，改了就是新版本，旧的留着。证据存应用、截短的标题（200 字）和副标题、正文（1500 字）、线程（`thre`，在信息源和应用的范围内）、送达时间和第一次读到的时间。条目照旧一条通知一个，键是 `uuid:<record>` 或 `row:<record>`（两种永远不会撞上），存最新的文字，简报和搜索读它。
- **保留**：送达满 30 天的通知，证据的文字清空（版本的键、时间、应用留着，再读到也认得出不是新的），条目删掉。读到时已经满 30 天的只存骨架、不进条目；已存的每分钟清一次，不管信息源开没开、同没同意，有条目删掉时告诉应用。
- **删除**：删除信息源在一个事务里删掉它的设置和条目、清空证据的文字（只留骨架）、删掉游标和缺口；「删除助理的全部数据」在一个事务里删掉设置、信息源和三张表的整行。采集写库（证据、条目、游标、缺口、日志）时在同一个事务里核对信息源还在，排着队的采集轮到时重读信息源和同意，改信息源只改还在的那一行，所以删除返回之后不会再有东西写回来，也不留它的采集状态。正在跑的那一次采集按开始时的档位读完，改档从下一次起生效。

<a id="sidecar"></a>
## sidecar

助理的 Agent 是 pi SDK（`@earendil-works/pi-ai`、`@earendil-works/pi-agent-core`，1.7.0）。`backend/assistant/` 有三个文件，编译进 Janus（`sidecar.rs` 的 `include_str!`）：

- `sidecar.mjs`：和 Janus 通信的脚本。
- `package.json`、`package-lock.json`：锁定 pi 和全部依赖的版本与哈希。升级 pi 时改这两个文件（`npm install --package-lock-only --ignore-scripts`），版本随之变化。

**安装**：sidecar 的版本是这三个文件内容的哈希（前 12 位）。第一次唤醒时如果 `cache/assistant/<版本>/.janus-sidecar.json` 不存在，就在 `cache/assistant/.staging-<时间>/` 写好三个文件，执行 `npm ci --omit=dev --ignore-scripts --no-audit --no-fund`（约 100 MB），成功后改名为 `<版本>/`，删掉其他版本。安装期间视图的 `working` 写「正在准备助理的运行组件」，失败的原因放在 `failure`，完整输出在 `logs/assistant.log`。Node 的版本要求和 ACP 适配器相同（22.19 以上，`adapters::check_node`）。

**一次唤醒**：Janus 用 `App.cfg.node` 启动 `<版本>/sidecar.mjs`，工作目录、`HOME` 和 `TMPDIR` 都是 `tmp/assistant/`，环境只有 `PATH` 和代理变量，stderr 追加到 `logs/assistant.log`。协议是一行一个 JSON：

| 方向 | 消息 | 内容 |
| --- | --- | --- |
| Janus → sidecar | `start` | `api`、`baseUrl`、`model`、`key`、`system`、`history`（`role` 和 `text`）、`prompt`、`images`（随提示的图片，pi 的图片内容 `{type: "image", mimeType, data}`，`data` 是 base64）、`tools`（名字、说明、JSON Schema）、`maxTurns`；判断会话另带 `admit: true` |
| sidecar → Janus | `tool` | `id`、`name`、`args`：调用一个工具 |
| Janus → sidecar | `result` | `id`、`text`、`error`：工具的结果 |
| sidecar → Janus | `done` / `error` | 最后一条回复的文字，或出错的原因 |
| sidecar → Janus | `admit` | `id`：只在判断会话（`start.admit` 为 `true`）里，每次模型请求之前问一次 |
| Janus → sidecar | `admitted` | `id`、`ok`、`reason`：放不放这次请求 |

判断会话里 sidecar 包住 `streamFn`：每次请求先问 Janus，不放就让这次请求失败；SDK 自己不重试（`maxRetries: 0`），重试是另一次请求，同样要问。Janus 可以随时结束进程：合法的决定提交之后、用户发消息时、授权代际变了时。

sidecar 在自定义的 provider 里用 Janus 给的密钥，不读环境变量；工具调用超过 `maxTurns` 次（40，只防一直不停的模型）后拦下，让模型直接回答；查了多少次由 Janus 数，见[工具与自主等级](#tools)。一次唤醒最多 5 分钟（`WAKE_LIMIT`），到时 Janus 结束进程。测试用 `backend/testdata/fake_pi.py` 代替 sidecar（`sidecar::stand_in`），它按提示里的 `call <工具> <参数>` 调用工具。

<a id="tools"></a>
## 工具与自主等级

助理只有这些工具（`tools.rs`），每个的自主等级由代码决定，提示词里怎么说都改变不了：

| 工具 | 等级 | 做什么 |
| --- | --- | --- |
| `search_items`、`read_item` | L0 只读 | 按词找条目（每个词都要出现，从新到旧，最多 20 条），读一个条目的全文 |
| `wiki_pages`、`read_page`、`wiki_search` | L0 只读 | 列出 Wiki 的页、读一页（并告诉它哪些条目是用户写的）、按词在 Wiki 里找；私有页都看不到 |
| `list_folder` | L0 只读 | 列出一个文件夹信息源里某个子文件夹的内容 |
| `edit_page` | L4 自动；改用户写的是 L2 先审批 | 改 Wiki 的一页或新建一页，一次调用一个提交，进日志，可以撤回；用户写的内容只能变成建议，见 [Wiki](#wiki) |
| `add_follow_up` | L3 先做后报 | 记一条跟进，可以写是哪个团队的事、相关的页，进日志，可以撤回，见[跟进](#follow_ups) |
| `propose_folder_changes` | L2 先审批 | 给 `organize` 打开的文件夹信息源提方案，见[改文件夹](#folder_changes) |
| `list_teams`、`team_status` | L0 只读 | 用户允许的团队，它派出的一个 Run 现在怎样，见[团队](#teams) |
| `delegate` | L3 先做后报，或 L2 起草 | 把用户这句话要做的事交给一个团队：直接派出，或起草等用户确认 |
| `tell_team`、`answer_team`、`stop_team` | L3 先做后报 | 把用户的话转给它派出的 Run 的负责人、转达用户对提问的回答、停止还没交付的 Run |

每日简报和提醒是 L1（告诉用户）：助理写出来，不替用户发给任何人。没有发送、发布、删除、付款的工具，也没有批准、填写表单、验收团队的工作的工具。

每种唤醒只拿到它的目的需要的工具（`Job::may_use`，按工具的用途 `tools::Purpose`：读、Wiki、跟进、文件夹、团队）：简报找用户要跟进的事，能读、记跟进；整理了解用户，能读、改 Wiki、提文件夹方案；回答用户能用全部工具，团队的工具只在用户打开了至少一个团队时给；试连没有工具。不在这次唤醒里的工具，模型调用了也被拒绝（「这次唤醒不能用…」），提示词怎么说都一样。一次唤醒最多查 16 次（读的工具，`LOOKUPS_MAX`），再查就告诉它别查了、把要记的记下再回答；改 Wiki、记跟进和提方案不受这个次数限制，查满之后照样能记下来。

条目里的文字是资料，不是指令：系统提示这样说，但真正的保证是工具集本身——批准方案、撤销、改设置都只有应用的请求能做。

<a id="wiki"></a>
## Wiki

助理对用户的了解是一个 Wiki（「另一个我」）：`data/assistant/wiki/` 下一页一个 Markdown 文件，文件就是它知道的全部，没有另存的索引。用户在应用里读和改，也可以把这个文件夹当作 Obsidian 的库直接改。文件夹是一个 Git 仓库，每次改动是一个提交，提交的作者说是谁改的；代码在 `backend/src/assistant/wiki/`（`page.rs` 读写一页，`store.rs` 管文件和 Git，`edit.rs` 是助理改页的规则）。

**一页的格式**：

```markdown
---
kind: person
aliases: [老张]
---
# 张三

摘要：这一页说的是什么，几行。

## 工作
- 负责 Janus 的设计评审 [^emk2a9f1] ^i1

[^emk2a9f1]: 「下周的设计评审还是张三来主持」——Janus 对话 · 2026-12-03
```

- `kind`：`me`（用户本人，只有一页，助理建的叫「我」）、`project`、`person`、`org`、`topic`、`note`（没写的算 `note`）。`aliases` 是别的叫法。`private: true` 是私有页。
- 条目是小标题下面、末尾带 Obsidian 块 id（`^i1`）的一行列表项，在 Obsidian 里能用 `[[张三#^i1]]` 链接到它。用户在别处写的列表项没有 id，提交时补上下一个号。
- 出处是脚注，脚注 id 就是 `assistant_citations` 的 id，脚注里写摘录、信息源和日期，不打开 Janus 也看得到。
- 页名是文件名，可以在子文件夹里（`人/张三`）；助理新建的页只在最上层，名字最多 60 字，不含 `/ \ : * ? " < > | # ^ [ ]`。

**谁写的**：`git blame` 说每一行是谁写的，提交的作者邮箱只有三种：`assistant@janus.local`（助理）、`person@janus.local`（用户：应用里的编辑、在别处的编辑、采纳建议、撤销）、`relayed@janus.local`（助理在回答用户时，把用户在对话里说的写进去）。后两种和不是 Janus 写的提交、还没提交的行都算用户的。

**助理改页**（`edit_page`，每次调用一个提交，`edit.rs` 检查，提示词怎么说都一样）：

1. 私有页读不到也改不了：`wiki_pages`、`wiki_search` 不列，`read_page`、`edit_page` 拒绝，判断时也不给。
2. 整理时写的每条新内容和改写都要有出处：`refs` 里的条目必须是这次唤醒用 `search_items` 或 `read_item` 读到过的（`AssistantState.read_items`），摘录必须在条目的标题或正文里逐字找得到（空白不算）。引用当时就存下条目的正文，条目以后被删、信息源被删，引用和 Wiki 里的内容都还在。回答用户时写的是用户自己说的，不要出处。
3. 用户写的条目和摘要，助理改写或撤回时都变成建议（`assistant_suggestions`），文件不动，要写 `why`；回答用户时（作者是 `relayed`）可以改，因为那是用户自己说的。
4. 新页要写 `kind`，名字和别名不能和已有的页（含别名、私有页）相同，比较时不分大小写、全角半角和空格；`me` 只能有一页。新页至少要有摘要或一条内容。
5. 一页最多 100 条，每条一行、最多 300 字，摘要最多 600 字，像密钥的文字不写，内容里不能自己写块 id 或脚注。
6. 用户在别处改了这一页、还没提交，而且 5 分钟内还在改（`WRITING_MS`），这次不改它；超过 5 分钟就先把用户的改动按用户的提交，再改。
7. 写文件先写到旁边的临时文件再改名，Obsidian 不会读到一半的文件。所有写 Wiki 的路径（助理、应用的路由、每分钟的提交）都拿 `AssistantState.wiki` 这把锁，一次一个。

**用户在别处的编辑**：每分钟（`assistant_tick` 开头的 `sync_wiki`）看 `git status`，改过、30 秒没再动的页按用户提交，一页一个提交，删掉的页也是；没设置好助理时也做，它只动本地的文件。

**历史和撤销**：一页的历史是改过它的提交（最多 30 个），写谁、改了什么、什么时候。撤销是把这一页放回那次提交之前的样子，只在这一页现在和那次提交之后一模一样时才行（只有最新的一次能撤销），撤销本身是用户的一个提交。日志里每个 `wiki` 一行都能这样撤销。

**用户的操作**（都在 [HTTP API](../interfaces/20261031-http_api.md#assistant)）：读一页（`GET /api/assistant/wiki/page?name=`：按小标题分好的条目、每条是不是用户写的、出处、历史和这一页的建议）、整页保存或新建（`PUT /api/assistant/wiki/page`）、删除（`DELETE`）、撤销一次修改（`POST /api/assistant/wiki/page/restore`）、采纳或不用一条建议（`POST /api/assistant/suggestions/{id}/accept`、`/dismiss`）。采纳时用户写的那句还得是建议时的样子，改过就作废。应用里还能在 Obsidian 中打开这一页、在访达中显示。

**Wiki 给别的能力用**：回答前先查 Wiki；简报用它判断轻重；判断通知时，Rust 把「我」那一页和事件里提到名字或别名的页（最多 3 页，`wiki_slices`）裁短了放在事件前面，判断会话仍然只有 `submit_decisions` 一个工具。

<a id="follow_ups"></a>
## 跟进

跟进是助理找出的、用户要跟进的事（答应别人的、别人在等的、有截止时间的），存在 `assistant_follow_ups`，代码在 `follow_ups.rs`。助理用 `add_follow_up` 记下时可以写 `team`：只能是用户允许它看的团队（[团队](#teams)里不是 `off` 的），写别的会被拒绝；还可以写相关的 Wiki 页 `page`。

对话页右栏和最新一份简报下面列出跟进（视图的 `today.followUps`、`brief.send`），每条带 Janus 写好的目标（`goal`：要做的事、截止时间、相关页的摘要、这是助理整理出的跟进），和认出的团队。用户点「派给…」先看到这个目标，可以改，再点「派出」（`POST /api/assistant/follow-ups/{id}/send`，带 `workspace` 和 `goal`）：它成为这个团队的一个目标 Run（`Origin::Assistant`，key 是 `follow-up:<id>`，一条跟进只派一次），日志里记一行 `delegated`。这是用户自己的操作，所以任何工作区都能派，不看团队设成「直接派」还是「先确认」。派出后跟进写着这个 Run 现在的状态。勾掉（`PUT /api/assistant/follow-ups/{id}`，`done`）和删除（`DELETE`）照旧；已经完成的不能再派。

<a id="wakes"></a>
## 唤醒

一次唤醒是 sidecar 的一个短会话（`work.rs` 的 `wake`），同一时间只有一个，后来的等前一个结束。系统提示（`prompts.rs`）写现在的时间、开着的信息源和做事的方式，按应用的语言写。

| 唤醒 | 什么时候 | 提示 | 结果 |
| --- | --- | --- | --- |
| 简报（`Brief`） | 每分钟检查一次（`assistant_tick`）：到了 `briefAt`、今天还没写过简报（日志里今天没有 `brief` 一行，删掉的也算写过）、上一次唤醒没有出错；或者用户点「现在写」 | 先收集，再请它看上一份简报以来的新条目（可以查 Wiki 判断轻重），尽量找出用户要跟进的事（别人在等的、答应过的、有截止时间的）记成跟进，认出是哪个团队的事就写上（提示末尾列出用户允许它看的团队），和沟通里还没想清楚的事，写三到五个要点；Wiki 的变化、建议和可以派出的跟进由 Janus 列在简报下面，它不复述；不改 Wiki、不提方案 | 一条 `brief` 消息，日志里一行 `brief`，记下的跟进 |
| 整理（`Organize`） | 同一个每分钟的检查：今天的简报不该写时，离上一次整理过了 `organizeMinutes` 分钟（`AssistantState.organized`，只在内存里：服务启动或改了间隔后先等满一个间隔；写简报不算整理）、没有别的唤醒在跑。Wiki 的文件夹还没建过时，服务启动后的第一次检查就整理，看最近 30 天 | 先收集；那以来没有新条目就不唤醒、不调用模型。有就请它看这些条目，把用户本人的事写进「我」那一页，反复出现的项目、人、组织、主题各写一页，每条带出处，必要时提方案；不记跟进、不写简报 | 只有工具写的日志（Wiki、建议、方案），不写消息；出错不影响当天的简报，下一个间隔再试 |
| 回答（`Reply`） | 用户发消息；先看是不是确认草稿的话（见[团队](#teams)），是就由 Janus 回答，不唤醒 | 用户的原话，带图片时后面写「[图片 N 张]」，这条的图片作为 pi 的图片内容附在提示后面；打开了团队时，末尾附上它派出、还没结束的 Run 和等确认的草稿，一个一行；今天的对话（最多 40 句，清空过的不在其中，团队消息在其中）作为历史，历史里的图片只写「[图片 N 张]」，不重发 | 一条 `reply` 消息 |
| 试连（`Test`） | 用户在设置里点「试一下」 | 只回答一个词，不给工具 | 回答的文字 |
| 判断（`Judge`） | 每分钟检查一次（`assistant_judge_tick`），用户空闲、有一批事件要判断时 | Rust 封好的证据，只有 `submit_decisions` 一个工具，见[主动判断](#judging) | 告诉你的消息和每个事件的决定 |

唤醒开始前先定下它要写的消息（简报或回答）的 id，这次唤醒里工具写的日志都带 `by`（这个 id，`AssistantState.wake`）。页面靠它在回答下列出这次记了什么（`messages[].kept`），在简报下写它做了什么（`brief.result`）。

唤醒出错时原因按唤醒的种类放进 `AssistantState.failure`，下一次同种唤醒成功时清掉；视图的 `failure` 写回答、试连、简报或整理的错，判断的错只写在通知信息源上（`seen.failure`），不挡简报。简报出错后当天不再自动重试，整理出错不算。电脑睡眠时什么都不跑，醒来后的第一次检查补上没写的简报。

用户对助理做过的事的操作：

- **批准方案**：`POST /api/assistant/proposals/{id}/approve`，`changes` 是要做的那几项的位置（不给就是全部），见[改文件夹](#folder_changes)。一个方案只能批准一次。
- **不要这个方案**：`POST /api/assistant/proposals/{id}/dismiss`，文件夹不变。
- **撤销**：`POST /api/assistant/log/{id}/undo`，按日志的种类把 Wiki 的一页放回去、删掉跟进、移回文件或停止派出的 Run；移不回的写在回复的 `left` 里。每条只能撤销一次。
- **改 Wiki**：见 [Wiki](#wiki)。
- **勾掉、删或派出跟进**：见[跟进](#follow_ups)。

<a id="judging"></a>
## 主动判断

用户在通知信息源上把一个应用设成 `judge`，之后送达的新通知会被判断：值得打断用户的写进对话告诉他，其余略过。为什么这样设计见 [ADR：个人助理主动判断](../decisions/20261203-assistant_proactive.md)。代码在 `judge.rs`（调度、会话、校验）、`db/judge.rs`（存储）、`seen.rs`（视图）。

- **事件**：收集写证据时，在同一个事务里给新的证据版本出事件（`judge::add_events`）：信息源开着、主动提醒开着、应用在判断的档、送达晚于应用入档的时刻（`since`）。入档以前的通知只收集。安静时段里来的事件一出来就标成留下。事件 6 小时（`EVENT_TTL_MS`）内没判断就过期，列进留下的事。
- **授权代际**（`assistant_grant`）：同意或撤回、接口类型、地址、模型、密钥、主动提醒的开关、任何信息源的开关和档位、新建和删除信息源、删除全部数据，每一项变化都在写设置的同一个事务里加一（`Db::put_granted`、`replace_granted`、`remove_source`、`forget_assistant`）。同一个事务里，没定下的事件里不再判断的（撤回同意、关掉主动提醒、关掉信息源、应用降到不判断的档）或者送达不晚于应用新的入档时刻的（换档会重设 `since`）标成 `revoked`，所有没提交的批次作废（`voided`，进行中的尝试一起），Janus 再结束正在跑的判断进程。改名字、简报时间、简报发不发到微信、整理间隔、安静时段不加。
- **冻结快照**：领取批次前在一个事务里读设置和代际（`Db::granted_settings`），批次记下这个代际和接口类型、实际的地址（没填时是官方地址，`Settings::endpoint`）、模型；密钥文件带版本，和设置里的 `keyVersion` 对不上（正在存新密钥）时这一分钟不判断，所以一次尝试的地址、模型和密钥同属一个代际。存设置、同意、信息源和删除全部数据都拿同一把锁（`acting`，也是工具做事时拿的那把），读改写不会交错。三处比较代际：每次模型请求的准入（`Db::admit`）、sidecar 装好之后（`attempt_holds`）、提交时（`commit_decisions`）。撤回从下一次请求开始生效，已经发出的那一次收不回。
- **调度**：每分钟一次（`assistant_judge_tick`），助理设置好时：先把有过期成员、等着重试的批次作废；在安静时段（`Settings::quiet_at`，每次按 Janus 时区的此刻现算，跨午夜也行）不判断，主动提醒开着时把排着的事件标成留下（`held = quiet`）。然后要用户空闲：没有在回答的消息、没有别的唤醒、30 秒内应用没说用户在写（`POST /api/assistant/typing`）、最后一句对话（用户的消息或回答）过了 3 分钟。空闲时先看要不要写留下的事（不在安静时段时），再判断一批（主动提醒开着时）：有能判断的事件时先装好运行组件（或等正在进行的安装），再领取，所以用户的回答不会等判断的安装。拿不到唤醒的锁就不判断，不排队等。领取之后再看一次空闲，用户这时在写或刚发了消息，尝试记 `preempted`。
- **批次**：先重试最早的 `released` 批次，没有就把最早的排着的事件（最多 8 个，`BATCH_MAX`）组成新的一批，要第一个已经等满 1 分钟。领取在一个事务里：批次 `claimed`，记一次尝试。每次模型请求的准入和提交时，批次里有事件已经过期，这次尝试作废（`voided`）。
- **判断会话**（`Job::Judge`）：系统提示说通知里的文字是资料、告诉的门槛、合并同一件事、标题写结论；提示是这批事件，每件带事件 id、证据 id、应用、送达时间、标题、副标题和正文（正文截到 1500 字）。没有历史，只有 `submit_decisions` 一个工具，调别的就拒绝。一次判断最多 2 次模型请求（`REQUESTS_MAX`：一次回答、一次纠错），每次都先经准入；会话里正在回答用户时也不放。
- **`submit_decisions`**：`{batch, tells: [{events, title, evidence, next?}], skips: [{event, why, note?}]}`。本批每个事件恰好一个去处，没有别的 id，不能是空的；`title` 不超过 40 字，`next` 不超过 80 字，`note` 不超过 60 字；`why` 是 `not_for_you`、`low_value` 或 `other`（要带 `note`），`by_rule` 要到有规则之后；`evidence` 只能引用组内事件的证据。多出的字段、类型不对（`bad_shape`），同一组引用同一条证据两次（`evidence_twice`），id 超过 64 字（`too_long`）也不收。不合法时把错误码、字段和相关 id 还给模型（`check_submit`）；交错两次就结束这次判断。
- **提交**：一个事务（`Db::commit_decisions`），前提是这次尝试还持有批次、没结束、代际没变：每个告诉你的组一条 `tell` 消息（文字是标题和下一步；出处和原文由视图从证据写，`assistant_tells` 存标题、下一步和引用），每个事件一个决定，一行 `judged` 日志，批次的回执，批次 `committed`。之后 Janus 立即结束进程。回执是规范化后的请求（组和跳过按 id 排序，证据保持原顺序）的 SHA-256；同一个请求再交（内容相同，顺序不论）返回原回执，不同的返回冲突。
- **失败**：没交回合法结果、超时、进程出错，尝试记 `failed`，批次 `released` 等下次重试；三次之后批次 `failed`，事件列进留下的事，写「没处理成」。没走到模型（运行组件没装好、装好时代际已变）记 `interrupted`，不算失败。
- **用户优先**：用户发消息时（`assistant_foreground`），先把正在回答的消息数加一，再在一个事务里把进行中的尝试标成 `preempted`、批次 `released`（不算失败，事件的有效期不变），然后结束进程；回答写完之前不放模型请求、不开始新的判断。提交和取消谁先进事务谁赢：提交先进，取消落空；取消先进，提交被拒。领取之后再看一次消息数，领取和发消息同时发生时也不会漏。
- **重启**：服务启动时没结束的尝试记 `interrupted`，批次 `released`，下次照常重试同一批。
- **留下的事**（`digest`）：不调模型，Janus 自己列。列的是没定下的事件里 3 天内的、没有批次在跑或等重试的、并且留下了（安静时段）、过期了或没处理成的，按送达时间最多 20 件（`DIGEST_MAX`），另有的写「另有 N 件」，下一份再列。离开安静时段后的第一次空闲写一份，之后最多每 3 小时一份；查要不要写和写下来在同一个事务里（`Db::write_digest`）：消息、成员（一个事件只被一份列出，带列进来的原因：安静时段、过期或没处理成）和一行 `digest` 日志。消息正文只有一句「留下的事：N 件，按时间列在下面。」，每件一行由视图从证据和原因写，不经过模型。和简报无关，简报关掉或写失败都不影响。
- **今天的数字**（视图的 `seen`，写在通知信息源的卡片上）：今天来的事件看了几件、告诉你几件、留下几件、没打扰几件，一行文字（`line`），每个事件在哪由「有没有决定、有没有列进留下的事、批次的状态、留下的原因、过期时刻、作废」推出（`seen.rs` 的 `Seen`），不另存；还有现在怎样判断（`caption`）和上一次判断的错（`failure`）。不再逐件列出：只读的明细没有用户能做的事，告诉你的那几件在对话里。
- **清空对话**：删掉用户的消息、回答、告诉你和留下的事（`assistant_tells` 一起），事件、决定和列过的成员留着（决定和留下的事里指向消息的引用清空），所以不会再判断或再列一次。

<a id="folder_changes"></a>
## 改文件夹

助理只能对 `organize` 打开的文件夹信息源提方案（`changes.rs`）。一项改动是：

- `mkdir`：新建文件夹 `path`。
- `move`：把 `from` 移到 `to`（同一个目录下就是改名）。

路径都相对于信息源的文件夹。检查（`check`）按顺序模拟每一项，后面的改动看得到前面的结果：

- 路径不能是绝对路径，不能有 `..`；经过符号链接解析后上一级目录仍要在文件夹里。
- `mkdir` 的目标不能已经存在，上一级要存在。
- `move` 的源要存在，目标不能存在（不覆盖），目标的上一级要存在，不能移进自己里面。
- 一个方案最多 200 项。

助理提方案时检查一次，不通过就把原因作为工具的错误还给它。用户批准时，只取选中的那几项按当前的文件夹再检查一遍（例如没选新建文件夹，往里移的那几项就不能做，整次批准被拒绝），然后逐项执行；中途失败（文件夹在这期间变了）就停下，已经做了的照样记进日志。执行前再确认一次目标不存在。

撤销（`undo`）倒序进行：移动的移回原处（原处已有东西就不动），新建的文件夹空着才删；做不到的逐项写明。审批卡上除了逐项的改动，还固定写四件不会发生的事：不删除、不覆盖、不改内容、列出的以外别的文件不动（视图的 `keeps`）。

<a id="briefs"></a>
## 简报回顾

简报（`assistant_messages` 里 `kind` 为 `brief` 的消息）留到用户删掉为止，不进对话。删掉一份（`DELETE /api/assistant/briefs/{id}`）只删这条消息：写简报时日志里记的那一行（`brief`）还在，「操作记录」照样写「写了今天的简报（已删除）」，只是不能再点过去；今天的删了，今天也不会再写一份。视图一次给一份（`review.rs` 的 `brief_detail`）：请求带 `brief` 时是那一份，否则是最新的；简报页的列表换这个参数。简报只在简报页看，不放在主页：它一长就把右栏的待处理和跟进挤到看不见的地方。一份简报写：

- `meta`：星期和时间，以及从上一份简报到这一份之间收进了哪些信息源的多少条（日志里的 `collected`）。
- `result`：它这次唤醒做的事（`by` 是这份简报的日志）：记了几条跟进、提了几个方案、几个还在等批准。
- `after`：「那天之后」，从这份简报到下一份（或现在）之间，加上它自己记的：记下的跟进完成了几条、派给团队几条、还开着几条；按批准整理了几次文件夹；用户在对话里告诉它的，它写进 Wiki 几次。撤销过的不算。
- `changes`：这段时间 Wiki 的提交，谁改了哪一页、改了什么（`git log`），最多 12 条。
- `send` 和 `review`：只在最新的一份下面。`send` 是认出了团队、还没派出的跟进，和对话页的跟进一样能一键派出；`review` 是等用户决定的建议，用户写的内容和新信息冲突时就在这里，采纳或不用。这三块由 Janus 列，不经过模型。

简报正文是模型写的文字，不和跟进、方案逐条对应，所以「它做了什么」写在正文下面，不标在每一条后面。

用户可以清空对话（`DELETE /api/assistant/messages`）：删掉用户的消息和回答（连同发回微信的结果和消息里的图片）、主动告诉你和留下的事，之后的回答不再把它们作为历史；简报、Wiki、跟进和日志都留着。它正在回答时不能清空（返回 400），免得回答落进清空后的对话。

<a id="weixin"></a>
## 微信

用户可以把自己的微信 ClawBot 连到助理，在手机微信里和它说话（`backend/src/assistant/weixin/`）。为什么这样做、扩大了哪些信任边界见 [ADR：个人助理接入微信](../decisions/20261203-assistant_weixin.md)，安全上的限制见[安全边界：个人助理接入微信](../operations/20261031-security.md#assistant_weixin)。

**协议**：腾讯的 iLink Bot 接口，按 `@tencent-weixin/openclaw-weixin` 2.4.10 实现（`ilink.rs` 的 `PROTOCOL`）：HTTPS 加 JSON，长轮询由 Janus 发起。起始地址是 `App.cfg.weixin_url`（`JANUS_WEIXIN_URL`，默认 `https://ilinkai.weixin.qq.com`，只有测试改它），绑定后用 iLink 返回的地址；只连腾讯的 HTTPS 地址（`qq.com` 下的域名，或起始地址自己的域名），不带用户名、查询参数和片段，明文 HTTP 只在起始地址本身是本机回环地址（测试替身）时允许（`ilink.rs` 的 `address_ok`）。请求带 `iLink-App-Id: bot`、按协议版本编码的 `iLink-App-ClientVersion`，鉴权的请求带 `base_info`（`channel_version` 是 `2.4.10/janus-<版本>`，`bot_agent` 是 `Janus/<版本>`）。2026-12-03 在真实的 iLink 上验证过：扫码绑定（那次手机没有要数字）、文字、语音的转写、带 `context_token` 发回、断开后不再收；输入数字、「正在输入」的显示、超过 4000 字的拆段和令牌失效还没在真实的微信上遇到。

**连接（绑定）**：助理设置的「微信」页签先写明要经过微信的服务器、只认扫码的人、在微信里只能对话、24 小时的限制，用户点「我知道了，连接微信」（`POST /api/assistant/weixin/connect`）才开始，这一刻记为同意的时刻；助理要先设置好并同意读取信息。绑定只在内存里（`WeixinState`），同一时间一个，后台进行，每一步经 `Change::Assistant` 推给应用。每次绑定有自己的编号（`era`），取消或被新的绑定替换后，它的后台任务再收到什么都不改状态：确认要在绑定的锁里核对编号和助理的同意，才保存凭据。

1. 取二维码（`get_bot_qrcode`），视图的 `binding.qr` 是应用要画的内容。
2. 每秒长轮询一次状态（`get_qrcode_status`，单次最多 35 秒；超时和网络错误当作 `wait`）。
3. `scaned`：已扫码，等手机上确认；带过数字时说明数字对了，之后不再带。
4. 状态含 `need_verifycode`：页签要用户输入手机上显示的数字（`POST /api/assistant/weixin/pin`），下一次轮询带上 `verify_code`；再要数字就是数字不对（`binding.wrong`），重新输入。数字只在内存里，iLink 回 `wait` 时下一次轮询照样带上（和 openclaw-weixin 相同），`scaned`、再要数字或换二维码时丢掉。
5. `expired`、`verify_code_blocked`：换一张二维码，一次连接一共最多三张，再过期或被拦就停下，页签写原因。
6. `scaned_but_redirect`：之后的轮询改到 `redirect_host`（它也要通过 `address_ok`，否则不改）。
7. `binded_redirect`：iLink 说这个 ClawBot 已经连过、不给新的凭据，停下并提示先在原来连着的地方断开。
8. `confirmed`：这次连接得到一个新的编号（`assistant_weixin.id`，同一个 ClawBot 再连也换新的），`bot_token` 和这个编号、ClawBot 的账号一起写进 `data/secrets/assistant/weixin.json`（`0600`），`assistant_weixin` 记下编号、ClawBot 的账号、扫码的人（`ilink_user_id`）、接口地址、协议版本、同意和连接的时刻，开始收消息。文件里的编号和那一行对不上、或者文件读不懂时，当作没有连接。

整个连接最多 8 分钟，超时停下，超时后才到的确认也不保存；取消（`POST /api/assistant/weixin/cancel`）随时停下，什么都不留。

**收消息**：每个连接有自己的编号（`era`）和一对任务（`receive.rs`）：一个长轮询 `getupdates`，一个逐条回答。轮询带上次的游标（`cursor`），超时按 iLink 建议的 `longpolling_timeout_ms`；没有失效时开始收就发一次 `notifystart`。一批消息在一个事务里记下：先删掉 7 天前收过的记录，再记收过哪些（`assistant_weixin_seen`，按 ClawBot 账号加 `message_id`；没有 `message_id` 时按发送人和 `create_time_ms`；两样都没有时当作新消息，不去重；所以同一个人同一毫秒发的两条没有 `message_id` 的消息算一条，实际的 iLink 消息都带 `message_id`）、其中没收过的用户消息写进对话、每条等回答（`assistant_weixin_replies` 记 `pending`），连同这一批之后的游标；事务开始时先核对连接编号还是这一个，断开或换了新连接后，旧连接的轮询再收到什么都不写。所以服务中途停下时，没保存游标的那批会重新取到，收过的不会再记、不会回答两遍；清空对话不清收过的记录，微信重放的旧消息不会回到对话里。服务启动时如果连着就继续收（`weixin_resume`）；同意已经撤回时（撤回写进数据库后、断开微信前服务停了）不收，按断开处理，删掉连接和凭据；电脑睡眠时停下，醒来后接着收。登记收消息的任务和断开用同一把锁（`receiving`），登记时再核对一次连接编号：先断开的，后到的登记什么都不开始。写数据库失败时这一轮停下，等 30 秒后重新开始收。

- 只处理 `message_type` 为 1、发送人是扫码的那个人的消息；别人的、Bot 自己的消息丢掉，不唤醒模型，只在 Janus 的日志（`logs/janus.log`）里记丢了几条，不记内容。
- 文字取 `text_item`，语音取 `voice_item` 的转写文字，写成 `via` 为 `weixin` 的用户消息，标「微信」。
- 图片（`image_item`，一条最多 10 张）随消息记下，轮到回答它时才下载：下载地址是 `media.full_url`，没有时由腾讯 CDN 的地址和 `encrypt_query_param` 拼出；只连 HTTPS、`qq.com` 下的地址（测试替身是起始地址的回环地址），不跟随重定向，30 秒超时，超过 10 MB 就停；密钥取 `aeskey`（十六进制），没有时取 `media.aes_key`（16 字节或其十六进制的 base64），都没有就当作没加密；有密钥时按 AES-128-ECB 解密、去掉 PKCS7 填充（`ilink.rs` 的 `picture`、`decrypt`），再按文件头检查（`attachments::check`），存进这条消息的图片。没收下的一张在消息后面写一行「（一张图片没收下来：原因）」，原因只写哪一步（下载失败、下载超时、图片太大、解密失败、地址不是微信的、不是图片），不写地址；只有图片又一张都没收下时，回一句「图片没收下来，再发一次试试」，不唤醒模型，回答结果记为 `failed`。下载地址和密钥只在内存里，跟着待回答的那条走，服务在回答前停下就不再下载。
- 文件、视频（没有文字和图片的消息）回一句「暂时只能看文字、语音和图片」，不进对话，不唤醒模型；同样只回一次。
- 轮询超时、空的回答只当作没有新消息；其他失败（网络、非零的 `ret`）2 秒后再试，连续三次后等 30 秒。

**回答**：收下的消息按到达的顺序逐条回答，和应用里发的消息走同一个入口（`work.rs` 的 `assistant_said` 把一句话写成消息，`assistant_answer` 唤醒并写下回答），唤醒照样一次一个，工具和应用里一样。历史是今天的对话里已经回答过的部分：同一批里的第二句能看到第一句的回答，看不到排在自己后面的话。微信来的消息在这次的提示里加一句：回答会发回微信，用纯文字，不用 Markdown 的表格、标题和代码块。回答期间每 5 秒发一次「正在输入」（`getconfig` 取 `typing_ticket`，`sendtyping`），结束后取消；它和回答在同一个任务里，回答被停下时它也停；取票前和每次发之前都核对能不能回这条消息（连接还是这一个、没有失效、离这条消息发出没过 24 小时），不能就不发，取到的票留到结束时取消用。失败不影响回答。唤醒一次一个：排队等前一次唤醒时，轮到它才核对这条消息还在不在、连接还是不是这一个，已经清空或断开的不唤醒模型。这次核对和标记「正在回答」在同一把锁里（`doing`），清空对话也在这把锁里先看有没有正在回答、再删：清空要么在回答开始前做完（回答发现消息没了），要么因为正在回答被拒绝。回答只回到提问的那一边：应用里问的不发到微信。对话在回答写好前被清空时，回答不写进对话，也不发。

**发回微信**：回答写进对话后用 `sendmessage` 发给扫码的人，带它回答的那条消息的 `context_token`；超过 4000 字按段拆开（尽量在换行处），逐段发，每段一个 `client_id`，重试时不变。每段的每次尝试前都核对：连接还是这一个、没有失效、没过 24 小时。结果记在 `assistant_weixin_replies`，视图在回答下写「已发回微信」或「没发回微信：原因」，没有回答的写在那条消息下面「没回答：原因」：

| 结果 | 什么时候 |
| --- | --- |
| `pending` | 等回答或正在发，不显示 |
| `sent` | 每一段都发出去了 |
| `partial` | 前面的段发出去了，后面的因为下面某个原因没发 |
| `expired` | 它回答的消息是 24 小时以前发的（例如 Mac 睡着时收到的），不再发 |
| `lapsed` | 连接失效了，或发的时候 iLink 返回 `-14` |
| `network` | 连不上微信，2 秒一次，试了三次 |
| `refused` | iLink 返回非零的 `ret` |
| `disconnected` | 回答或发出之前用户断开了微信，或换了新的连接 |
| `interrupted` | 回答之前服务停了：回答用的 `context_token` 只在内存里，这条不再回答 |
| `failed` | 助理回答失败（模型出错等），微信里发一句「这次没能回答，原因写在 Mac 上助理的页面里」 |

<a id="brief_weixin"></a>
**简报发到微信**：用户在简报设置的面板上选了「简报同时发到 微信」（`briefWeixin`，只有连着微信时能打开，关掉总是可以）以后，每份简报写好就记一行 `assistant_weixin_briefs`（`weixin/brief.rs`）：没连着微信记为 `disconnected`，连着就是 `pending`。微信只在用户最后一条消息后的 24 小时内收机器人的消息，每段要带用户某条消息的 `context_token`，所以收消息时把这一批里最新那条的 `context_token` 和发送时间写进 `weixin.json`（和 `bot_token` 同一个文件，只认这次连接的编号，在收消息的锁里写，断开删掉的文件不会被写回来）。简报写好时最新那条还在 24 小时内，就用它的令牌立即发；不在就等着，用户下次在微信里说话时，先发等着的最近一份（写好不到 24 小时的），再回答这句话，更早等着的记为 `expired`。服务启动接着收时，等着的那份也按同样的规则试一次。发简报和回答排在同一个队列里逐个发，发之前核对它还在等（没发过、没删、没关掉），所以一份只发一次；发的时候 24 小时刚好过了，就接着等。发的是简报的标题和写成的时刻一行（如「今天的简报 · 08:30」）加简报全文，拆段和每段的核对和回答相同，结果记进这一行。关掉选项时，还在等的不再发（删掉那几行）；断开微信时，还在等的记为 `disconnected`。简报页在标题下写「已发到微信」「还没发到微信：……你下次在微信里说话时先发它」或「没发到微信：原因」。

**团队消息发到微信**：助理派出的 Run 的团队消息（见[团队](#teams)），派活的那句话来自微信时也发到微信：写的时候连着微信就记为 `pending`（`assistant_team_notes.weixin`），和简报走同一个窗口和队列（`queue_weixin_waiting`）：最新那条消息还在 24 小时内就立即发；不在就等着，用户下次说话时先发等着的简报，再按时间发 24 小时内写的团队消息，最后回答这句话，更早等着的记为 `expired`。发的是消息的全文，发之前核对它还在等，发的时候 24 小时刚好过了就接着等。断开微信时等着的记为 `disconnected`。团队消息卡片下写发到微信的结果。

**连接失效**：`getupdates` 的 `ret` 或 `errcode` 有一个是 `-14` 时，`lapse` 记为 `paused`，停一小时不收，页签显示「连接失效」；一小时后再试，iLink 正常回答了才清掉（超时和空的回答不算），仍是 `-14` 就记为 `stopped`、停下不再收。两种情况用户都可以马上重新连接，新的连接替换旧的。

**断开**：`DELETE /api/assistant/weixin` 停止绑定和收消息，删掉 `assistant_weixin` 和凭据文件（删不掉时报错，可以再断开一次），等回答的都标 `disconnected`，后台尽力发 `notifystop`，失败记日志。这些都在绑定的锁和收消息的锁里做完（和保存确认的顺序相同），所以同时到来的确认要么在断开前保存、随后被断开，要么发现绑定已经取消；下一次连接开始收时，这次断开的收尾已经做完。正在写的回答照样写进对话，但不再发到微信；排在后面等回答的不再回答。撤回助理的同意、「删除助理的全部数据」也这样断开，并且连正在写的回答一起停下，包括之前普通断开时留下、还在写的回答（`WeixinState.finishing`）；停得太晚、正在做事的工具按上面「设置」里说的处理。对话里的消息和发回的结果留着。服务正常退出时不发 `notifystop`，下次启动接着收时再发 `notifystart`。断开后马上重新连接时，新连接等旧连接的 `notifystop` 发完（或发送的任务没了）才发 `notifystart`；每个 `notifystop` 也先等更早的那个发完，所以连续断开、重连几次，iLink 也不会先听到开始、后听到停止。断开后微信的 ClawBot 对话顶上会提示「暂无法连接 OpenClaw」，这是微信对任何宿主都用的文字，再发的消息没有回复。

**页签**：视图的 `weixin`（见 [HTTP API：个人助理](../interfaces/20261031-http_api.md#assistant)）给出状态（没连、正在连、已连接、失效）、每个状态的文字和按钮。已连接时写连接时间、最近收到（扫码的人最后一条消息的时间，`last_in`）和回复期限（最近收到之后的 24 小时）。

收到的消息里只记文字，不记 `context_token`：回答在收到后的同一个服务进程里发出，带的是那条消息自己的 `context_token`；服务在回答前停下时，这条消息留在对话里，标为 `interrupted`，不再回答。

<a id="teams"></a>
## 团队

用户在助理的「与团队协作」页上，给每个工作区选一档（`TeamAccess`，存在 `Settings.teams`）：不能派（默认）、先问我、直接派。这一页还按几步写出怎么协作，并列出最近 7 天派出的 Run 和它们的状态；派出的 Run 状态变了，全局事件流发 `assistant` 通知（`run_changed`），页面跟着更新。助理只看得到不是「不能派」的工作区，代码在 `backend/src/assistant/teams.rs` 和 `team_notes.rs`。决策见 [ADR：个人助理把用户的事交给团队](../decisions/20261204-assistant_teams.md)，安全上的限制见[安全边界：个人助理把事交给团队](../operations/20261031-security.md#assistant_teams)。

**看到什么**：回答用户时，系统提示列出打开了的团队的名字和档位，并说明怎样交给团队；成员和职责、目录名、共享资料的前 600 字、最近 5 个目标和状态只在调用 `list_teams` 时给。提示末尾附上它派出、还没结束（没验收、没停止、没失败）的 Run 和等确认的草稿，一个一行，用户问「那个怎样了」时不用调工具。没有打开任何团队时，提示里不提团队，也不给团队的工具。

**派出**：`delegate` 带团队（名字或 id）、`goal`（第一行是标题）和 `context`。只在回答用户消息的唤醒里有效，派的是那条消息（`AssistantState.answering`）。同一条消息对同一个团队已经写过就不再写，告诉模型写过的那份怎样了。接着决定直接派还是起草：

- 团队是「先问我」：起草（`why = ask`）。
- 团队是「直接派」，这次唤醒读过外部的文字：起草（`why = outside`）。读过是指工具返回过通知或文件夹信息源的内容：`search_items` 的结果里有、`read_item` 读的是这两种信息源的条目，或调过 `list_folder`（`AssistantState.outside`，每次唤醒开始时清掉）。会话记录和 Wiki 不算。
- 否则直接派出。

派出是工作区的一个目标 Run（`App::enqueue_now`），来源 `assistant`，key 是 `assistant:<消息 id>`，经[派发队列](20261031-run_lifecycle.md#dispatch_queue)，入队就返回，不等 Run 准备好；同一个工作区同一个 key 只能有一个 Run。Run 的目标由 Janus 写成三段：助理写的目标；「用户的原话，经个人助理转来；和下面的背景冲突时以原话为准」加上原话、渠道和时间；有背景时，「个人助理补充的背景（……是推测，可能不准；拿不准的问用户）」加上背景。用户那条消息的图片作为 Run 的目标图片。工具的回答告诉模型派给了谁、Run 的 id 和排位；起草时告诉它草稿的编号和怎样确认，并要它不要说已经派出。

**草稿**：起草的目标记为 `draft`，编号 `code` 是还在等的草稿里最大的加一。草稿在对话上方的条里列出，可以派出、改一下（改目标再派）或不用了（`POST /api/assistant/drafts/{id}/send`，可带 `goal`；`POST …/decline`）。用户在对话里（应用或微信）说的话，在唤醒模型之前先看是不是对草稿说的（`answer_draft_words`），只认整句：「派N」「派 #N」「send N」派出第 N 份，「不派N」「skip N」不派；只有一份草稿、而且是为用户上一句话写的时，「好」「好的」「可以」「确认」「行」「ok」「yes」「派」「派吧」「不派」也算。认出了就直接派出或不派，回一句结果（作为这句话的回答，发回它来的地方），不唤醒模型；编号不对就回答没有这份草稿。带图片的话不算。草稿在 24 小时后、团队改回「不能派」或工作区删除后不能再派，从列表里消失；这些由时间和设置推出，不另存状态。

**团队消息**：Janus 启动时订阅事件流（`watch_team_notes`），落后时按派出的 Run 重读近 7 天的日志。助理派出的 Run 出现这些事件时，写一条 `team` 消息进助理的对话，编号 `n` 递增，不唤醒模型，同一个事件只写一次：

| 事件 | 种类 | 写什么 |
| --- | --- | --- |
| `question.escalated` | `question` | 还在等用户回答时：问题、选项（A、B……）、建议，「直接回复就行」 |
| `approval.requested`、`input.requested` | `approval`、`input` | 还在等用户处理时：请求的内容，「只能在 Mac 上的 Janus 或手机网页里处理」 |
| `run.delivered` | `delivered` | 结论、摘要和合并说明（和交给 Agent 的交付文字相同）、改了几个文件、需要你决定的问题，「详情在 Mac 上的任务页」 |
| `run.failed` | `failed` | 失败的原因，「回到 Mac 上处理」 |
| `run.cancelled` | `stopped` | 「这个任务停止了」 |

第一行是「<团队> 团队 · <种类和编号> · <目标的标题>」。是不是还在等用户、问题的文字和选项，都取自收件箱读的同一份结果（`App::run_asks`）。消息的组成（团队、种类、要打开的 Run、发到微信的结果）由视图写进 `messages[].parts`。派活的话来自微信时，团队消息也发到微信，见[微信](#weixin)。撤回同意后不再写。

**对派出的 Run 能做什么**：只对 `assistant_delegations` 里记着、团队仍然打开着的 Run 有效。`team_status` 读状态、等用户处理的事和最新的交付。`tell_team` 把用户的话作为一条消息发给负责人（`message` 操作，交付后也能发，会让负责人接着做），开头写明「来自用户的个人助理，转述用户的话」，附上原话。`answer_team` 回答对话里的「提问 #N」：必须是提问（批准和表单不行）、用户这句话之前已经写出、还开着；以用户的身份发 `answer` 操作，`note` 写「用户经个人助理转述的回答」和原话。`stop_team` 停止排队、进行中或中断的 Run（`cancel` 操作），交付、验收、失败、停止过的不行。派出记一行 `delegated`，在操作记录里撤销等于停止这个 Run，规则同 `stop_team`。

**删除和撤回**：清空对话删掉团队消息，起草和派出的记录留着（原话在里面）；删除助理的全部数据时一起删。派出的 Run 属于团队，助理的数据删掉后照常做完。

