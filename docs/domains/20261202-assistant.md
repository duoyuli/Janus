# 个人助理

个人助理是用户自己的一个 Agent，和团队、对话分开：它从用户打开的信息源收集条目，记下对用户的了解，每天写一份简报，回答用户的消息，记待办，给用户允许整理的文件夹提改动方案。为什么这样设计、扩大了哪些信任边界见 [ADR](../decisions/20261202-personal_assistant.md)，安全上的限制见[安全边界：个人助理](../operations/20261031-security.md#assistant)，接口见 [HTTP API：个人助理](../interfaces/20261031-http_api.md#assistant)。

## 导航

- [模型](#model)：助理由哪几部分组成、设置的顺序时阅读。
- [存储](#storage)：修改助理存的条目、记忆、方案、待办、对话和日志时阅读。
- [信息源](#sources)：新增或修改一种信息源时阅读。
- [系统通知](#notifications)：修改读通知数据库的方式、应用的分档时阅读。
- [通知的证据](#evidence)：修改通知怎样往后读、存成证据、保留多久时阅读。
- [sidecar](#sidecar)：修改 pi SDK 的接法、安装或和它通信的协议时阅读。
- [工具与自主等级](#tools)：给助理加工具或改它能做什么时阅读。
- [唤醒](#wakes)：修改简报、对话、收集的时机，或用户对助理做过的事的操作时阅读。
- [改文件夹](#folder_changes)：修改改动方案的检查、执行和撤销时阅读。
- [简报回顾](#briefs)：修改简报的保留、回顾页和「那天之后」怎样算时阅读。

<a id="model"></a>
## 模型

助理由这几部分组成，代码在 `backend/src/assistant/`：

| 部分 | 位置 | 说明 |
| --- | --- | --- |
| 设置 | `configs` 的 `assistant`（`Settings`） | 名字（`name`，空为默认的 Janus；侧栏、助理的页面和它的系统提示都用它）、接口类型（`openai` 或 `anthropic`）、地址、模型名、同意的时间（`consentedAt`）、每日简报的时间（`briefAt`，`HH:MM`，按 [Janus 的时区](20261202-time_zone.md)，空为不写；没存过设置时是 `08:30`）、每隔多少分钟整理一次（`organizeMinutes`，`Settings::ORGANIZE_CHOICES` 之一：5、10、30、60、120、240、480、1440，默认 1440 即每天；没有新条目时不调用模型）。简报时间在助理主页和简报页的简报按钮面板里改，整理间隔在「设置 › 助理」的信息源页签里改。密钥不在这里，在 `data/secrets/assistant/key.json` |
| 信息源 | `configs` 的 `assistant_source`（`Source`） | 种类（`folder`、`sessions`、`notifications`）、名字、开关，各种类自己的字段：文件夹的 `path` 和 `organize`（是否允许提整理方案），会话的 `records`（每个目录和它是哪个 Agent 的记录：`Runtime` 的 `claude`、`codex` 或 `pi`），通知的 `path`（通知数据库）和 `apps`（读哪些应用，每个一档，见[系统通知](#notifications)） |
| 条目、记忆、方案、待办、对话、日志 | 六张 `assistant_*` 表，见[存储](#storage) | |
| 进行中的事 | `App.assistant`（`AssistantState`），只在内存里 | 正在做的唤醒（`doing`）、上一次出的错（`failure`）、sidecar 的安装状态（`install`）、每个信息源上一次收集的结果（`collected`）、每个信息源一把收集的锁（`collecting`） |

设置分三步，视图的 `setup.step` 说现在到哪一步：`model`（选接口、填模型和密钥）→ `consent`（读过隐私说明后同意）→ `sources`（加至少一个信息源）→ 没有（设置好了）。模型、密钥和同意都有了才收集和唤醒（`assistant_ready`）。「删除助理的全部数据」（`DELETE /api/assistant`）清掉设置、密钥、信息源和六张表，sidecar 留在 `cache/` 里。

<a id="storage"></a>
## 存储

数据版本 36 加的六张表，读写在 `backend/src/db/assistant.rs`；数据版本 43 加的三张存通知的证据，读写在 `backend/src/db/evidence.rs`，见[通知的证据](#evidence)：

| 表 | 一行是什么 | 说明 |
| --- | --- | --- |
| `assistant_items` | 信息源收来的一个条目 | `source`（信息源 id）加 `key`（文件的相对路径、记录文件的路径、通知的 `uuid`，没有时是行号加送达时间）唯一；一条通知一个条目，内容改了就覆盖成最新的；`title`、`body`、`at`（事情发生的时间：文件和记录最后修改、通知送达）、`seen_at`（收进来的时间）。内容没变的条目不重写 |
| `assistant_memory` | 助理对用户的一条了解 | `topic`、`text`、`basis`（依据的条目 id，JSON 数组）、创建和更新时间 |
| `assistant_proposals` | 一个整理文件夹的方案 | `source`、`title`、`why`、`ops`（改动的 JSON 数组，见[改文件夹](#folder_changes)）、`status`（`open`、`approved`、`dismissed`）、决定的时间 |
| `assistant_todos` | 一条待办 | `text`、`due`、`done_at` |
| `assistant_messages` | 对话里的一句话或一份简报 | `kind`：`user`（用户）、`reply`（助理的回答）、`brief`（简报） |
| `assistant_log` | 助理或用户做过的一件事 | `kind` 和 `data`，见下表；`undone_at` 是撤销的时间。日志只存类型化的数据，文字由视图按用户的语言写 |
| `assistant_evidence` | 一条通知的一个版本 | 不可变；`source`、`record_by`、`record`、`digest` 唯一 |
| `assistant_notice_cursors` | 一个通知信息源读到了哪里 | 一个信息源一行 |
| `assistant_gaps` | 读通知时看到的一处缺口 | `kind`：`rows`（`first` 到 `last` 的行号没读到）或 `replaced`（数据库换了） |

| 日志的 `kind` | `data` | 能不能撤销 |
| --- | --- | --- |
| `memory` | `before`、`after`（记忆条目，没有就是 `null`），用户自己改的带 `byPerson` | 能：恢复成 `before` |
| `todo` | `todo`、`text` | 能：删掉这条待办 |
| `proposed` | `proposal`、`title`、`count` | 不能（方案本身在审批卡上处理） |
| `applied` | `proposal`、`title`、`source`、`done`（做了的改动，按顺序） | 能：倒序移回 |
| `collected` | `source`、`name`、`count` | 不能。通知每分钟收一次，这种行很多：「它做过的事」不列它们，取最新的日志时也不取（`Db::log`），只有简报的「收进了多少」读它们 |

<a id="sources"></a>
## 信息源

每种信息源是一个插件（`sources.rs`），把读到的东西变成条目；收集时按 `source` 和 `key` 写进 `assistant_items`，有变化才写。系统通知每分钟收一次（macOS 只留很少的通知，很快就清掉；读的是本机的数据库，不外发），文件夹和会话每 15 分钟一次；写简报和整理之前、用户在「设置 › 助理」的信息源页签点「现在看一遍」时全部收一次。只收开着的信息源，一个接一个；同一个信息源同一时间只有一次收集（`collecting` 的锁），定时的和「现在看一遍」撞上时后来的等前一个。每个的结果（时间和错误）记在内存里给视图；有新条目或某个信息源的错误变了才告诉应用，每分钟的收集没收到东西时不通知。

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
- 每个应用一档（`Tier`，存在信息源的 `apps` 里，带入档的时刻 `since`）：`off` 不读，`collect` 只收集（进简报和回答时的搜索，不会被主动判断）。没列出的应用就是 `off`，所以 `apps` 只存别的档；升级时原来勾选的应用都成了 `collect`。一个应用都没选时不打开数据库。卡片上读 `GET /api/assistant/sources/{id}/apps`，列出有通知的应用和条数，勾上就是 `collect`。
- Janus 自己的通知（bundle id `io.github.duoyuli.janus`，`notifications::JANUS_APP`）永远不读，也不出现在应用列表里：否则助理告诉用户的事会作为新通知回到助理。升级到数据版本 43 时，以前收进来的 Janus 自己的通知条目删掉。
- 没选的应用和 Janus 的行只取行号和送达时间（游标和缺口要用），它们的 `uuid` 和内容在查询里就不取出来。送达时间不是有限数字的行排不进顺序，跳过。
- 文件不存在（没有完整磁盘访问时连目录都列不出来）、打不开或没有这两张表时，信息源上显示原因，引导用户去「设置 › 通用 › macOS 权限」。

<a id="evidence"></a>
## 通知的证据

系统通知每分钟收一次（`notices.rs`）。macOS 保留的通知很少、随时清理，同一条通知还可能被应用原地改写，所以读到的每条通知先存成不可变的证据，再更新它的条目：

- **游标**：第一次读（还没有游标）时从这个信息源最新的条目和最近 30 分钟里较早的那个往后读，一条都没有就从头读。数据版本 42 收的条目以行号为键：再读到同一行（行号、送达时间和应用都对上）时，这个条目改用新键、保留原来的 id（记忆的依据可能指着它），不会多出一份；对不上的旧条目留着，30 天后照常删掉。之后按「送达时间、行号」的顺序分页读（一页 500 行，一次最多 20 页，剩下的下一分钟接着读），游标存这一对值（`assistant_notice_cursors`，跨重启）。游标是排序的下界，不是某一行：它指向的那行被 macOS 清掉了照样往后读。同一时刻送达的多行按行号分开，不漏不重。一页的证据、条目和游标在同一个事务里写，中途停下的下次从原游标重读，按版本去重，不会多出东西。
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
| Janus → sidecar | `start` | `api`、`baseUrl`、`model`、`key`、`system`、`history`（`role` 和 `text`）、`prompt`、`tools`（名字、说明、JSON Schema）、`maxTurns` |
| sidecar → Janus | `tool` | `id`、`name`、`args`：调用一个工具 |
| Janus → sidecar | `result` | `id`、`text`、`error`：工具的结果 |
| sidecar → Janus | `done` / `error` | 最后一条回复的文字，或出错的原因 |

sidecar 在自定义的 provider 里用 Janus 给的密钥，不读环境变量；工具调用超过 `maxTurns` 次（40，只防一直不停的模型）后拦下，让模型直接回答；查了多少次由 Janus 数，见[工具与自主等级](#tools)。一次唤醒最多 5 分钟（`WAKE_LIMIT`），到时 Janus 结束进程。测试用 `backend/testdata/fake_pi.py` 代替 sidecar（`sidecar::stand_in`），它按提示里的 `call <工具> <参数>` 调用工具。

<a id="tools"></a>
## 工具与自主等级

助理只有这些工具（`tools.rs`），每个的自主等级由代码决定，提示词里怎么说都改变不了：

| 工具 | 等级 | 做什么 |
| --- | --- | --- |
| `search_items`、`read_item` | L0 只读 | 按词找条目（每个词都要出现，从新到旧，最多 20 条），读一个条目的全文 |
| `memory` | L0 只读 | 列出记下的全部了解 |
| `list_folder` | L0 只读 | 列出一个文件夹信息源里某个子文件夹的内容 |
| `remember`、`forget` | L4 自动 | 记下、改写或删掉一条了解，每次改动进日志，可以还原。每条最多 400 字，最多 200 条，像密钥的文字不记 |
| `add_todo` | L3 先做后报 | 记一条待办，进日志，可以撤回 |
| `propose_folder_changes` | L2 先审批 | 给 `organize` 打开的文件夹信息源提方案，见[改文件夹](#folder_changes) |

每日简报和提醒是 L1（告诉用户）：助理写出来，不替用户发给任何人。没有发送、发布、删除、付款的工具。视图的 `levels` 是这张表给用户看的版本。

每种唤醒只拿到它的目的需要的工具（`Job::may_use`，按工具的用途 `tools::Purpose`：读、记忆、待办、文件夹）：简报找用户要做的事，能读、记待办；整理了解用户，能读、改记忆、提文件夹方案；回答用户能用全部工具；试连没有工具。不在这次唤醒里的工具，模型调用了也被拒绝（「这次唤醒不能用…」），提示词怎么说都一样。一次唤醒最多查 16 次（读的工具，`LOOKUPS_MAX`），再查就告诉它别查了、把要记的记下再回答；记忆、待办和方案不受这个次数限制，查满之后照样能记下来。

条目里的文字是资料，不是指令：系统提示这样说，但真正的保证是工具集本身——批准方案、撤销、改设置都只有应用的请求能做。

<a id="wakes"></a>
## 唤醒

一次唤醒是 sidecar 的一个短会话（`work.rs` 的 `wake`），同一时间只有一个，后来的等前一个结束。系统提示（`prompts.rs`）写现在的时间、开着的信息源和做事的方式，按应用的语言写。

| 唤醒 | 什么时候 | 提示 | 结果 |
| --- | --- | --- | --- |
| 简报（`Brief`） | 每分钟检查一次（`assistant_tick`）：到了 `briefAt`、今天还没写过简报（日志里今天没有 `brief` 一行，删掉的也算写过）、上一次唤醒没有出错；或者用户点「现在写」 | 先收集，再请它看上一份简报以来的新条目，尽量找出用户要做的事（别人在等的、答应过的、有截止时间的）记成待办，和沟通里还没想清楚的事，写三到五个要点；不改记忆、不提方案 | 一条 `brief` 消息，日志里一行 `brief`，记下的待办 |
| 整理（`Organize`） | 同一个每分钟的检查：今天的简报不该写时，离上一次整理过了 `organizeMinutes` 分钟（`AssistantState.organized`，只在内存里：服务启动或改了间隔后先等满一个间隔；写简报不算整理）、没有别的唤醒在跑 | 先收集；上次以来没有新条目就不唤醒、不调用模型。有就请它看这些条目，了解用户的偏好、习惯、做事的方式、在做的项目和常打交道的人，更新记忆，必要时提方案；不记待办、不写简报 | 只有工具写的日志（记忆、方案），不写消息；出错不影响当天的简报，下一个间隔再试 |
| 回答（`Reply`） | 用户发消息 | 用户的原话，今天的对话（最多 40 句，清空过的不在其中）作为历史 | 一条 `reply` 消息 |
| 试连（`Test`） | 用户在设置里点「试一下」 | 只回答一个词，不给工具 | 回答的文字 |

唤醒开始前先定下它要写的消息（简报或回答）的 id，这次唤醒里工具写的日志都带 `by`（这个 id，`AssistantState.wake`）。页面靠它在回答下列出这次记了什么（`messages[].kept`），在简报下写它做了什么（`brief.result`）。

唤醒出错时原因和是哪一种唤醒放进 `AssistantState.failure`，视图的 `failure` 写原因，下一次成功的唤醒清掉它；简报出错后当天不再自动重试，整理出错不算。电脑睡眠时什么都不跑，醒来后的第一次检查补上没写的简报。

用户对助理做过的事的操作：

- **批准方案**：`POST /api/assistant/proposals/{id}/approve`，`changes` 是要做的那几项的位置（不给就是全部），见[改文件夹](#folder_changes)。一个方案只能批准一次。
- **不要这个方案**：`POST /api/assistant/proposals/{id}/dismiss`，文件夹不变。
- **撤销**：`POST /api/assistant/log/{id}/undo`，按日志的种类恢复记忆、删掉待办或移回文件；移不回的写在回复的 `left` 里。每条只能撤销一次。
- **写、改或删记忆**：`POST /api/assistant/memory`（`topic`、`text`，用户自己写一条）、`PUT`、`DELETE /api/assistant/memory/{id}`，同样进日志、可以还原。
- **勾掉或删待办**：`PUT`（`done`）、`DELETE /api/assistant/todos/{id}`。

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

简报（`assistant_messages` 里 `kind` 为 `brief` 的消息）留到用户删掉为止，不进对话。删掉一份（`DELETE /api/assistant/briefs/{id}`）只删这条消息：写简报时日志里记的那一行（`brief`）还在，「它做过的事」照样写「写了今天的简报（已删除）」，只是不能再点过去；今天的删了，今天也不会再写一份。视图一次给一份（`review.rs` 的 `brief_detail`）：请求带 `brief` 时是那一份，否则是最新的；简报页的列表换这个参数。简报只在简报页看，不放在主页：它一长就把右栏的待处理和待办挤到看不见的地方。一份简报写：

- `meta`：星期和时间，以及从上一份简报到这一份之间收进了哪些信息源的多少条（日志里的 `collected`）。
- `result`：它这次唤醒做的事（`by` 是这份简报的日志）：记了几条待办、更新了几条记忆、提了几个方案、几个还在等批准。
- `after`：「那天之后」，从这份简报到下一份（或现在）之间，加上它自己记的：记下的待办完成了几条、还开着几条；按批准整理了几次文件夹；用户在对话里补充了什么（回答这些消息的唤醒新记的记忆，和用户自己写的）。撤销过的不算。

简报正文是模型写的文字，不和待办、方案逐条对应，所以「它做了什么」写在正文下面，不标在每一条后面。

用户可以清空对话（`DELETE /api/assistant/messages`）：删掉用户的消息和回答，之后的回答不再把它们作为历史；简报、它记下的「关于我」、待办和日志都留着。它正在回答时不能清空（返回 400），免得回答落进清空后的对话。
