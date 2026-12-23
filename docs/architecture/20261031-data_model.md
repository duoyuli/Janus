# 数据模型与存储

本文说明 Janus 把数据存在哪里：Janus home 的布局、SQLite 表、Run 快照和输出。数据版本怎样升级、每个版本的迁移做了什么见[数据升级](20261213-data_migrations.md)，事件本身的字段和类型见[事件参考](../interfaces/20261031-events.md)，环境变量见[配置](../interfaces/20261031-configuration.md)。

## 导航

- [存储位置](#locations)：找数据库、日志、输出放在哪里时阅读。
- [SQLite 表](#sqlite_tables)：修改表结构或查询时阅读；任务和会话、设置和项目记忆、管家的表和共同的约束是它的子章节。
- [Run 快照](#snapshots)：修改 Run 创建时固定的配置时阅读。
- [输出](#artifacts)：修改输出的保存和读取时阅读。

<a id="locations"></a>
## 存储位置

Janus 的全部数据都在 Janus home（`JANUS_HOME`），仓库不保存运行数据。目录规范和每一类的用途见[部署方案](../operations/20261031-deployment.md#layout)，下面是与数据有关的部分：

```text
$JANUS_HOME（默认 ~/.janus，权限 0700）
├── data/
│   ├── janus.db                          # SQLite（WAL 模式）
│   ├── shared-sign-ins/<kind>            # 空文件：在应用里登录过这台 Mac 共用的账号（antigravity）
│   ├── secrets/                          # 0700
│   │   ├── agents/<agent-id>.json        # Agent 的凭据字段和环境变量中的私有值，权限 0600
│   │   ├── steward/key.json            # 管家的模型密钥，权限 0600
│   │   ├── steward/wechat.json         # 管家连着的微信 ClawBot：连接编号、账号、bot_token，和用户最近一条消息的 context_token 与时间（发简报用），权限 0600
│   │   ├── local-token                   # 本机令牌，Mac 应用和 janus 命令进本机接口用，权限 0600
│   │   └── library/<item-id>.json        # 资源库 MCP 服务器的环境变量和 HTTP header 值，权限 0600
│   ├── employees/<employee-id>/avatar.png        # 数字员工的头像，256×256 PNG
│   ├── agents/<agent-id>/
│   │   ├── config/                       # 交给 Agent 的配置目录（CODEX_HOME、CLAUDE_CONFIG_DIR、PI_CODING_AGENT_DIR、OPENCODE_CONFIG_DIR、--gemini-dir）
│   │   └── home/                         # Agent 进程的 HOME 和 XDG 目录
│   ├── library/
│   │   ├── skills/<sha256>/              # Skill 的内容，按内容寻址，存下后不再修改
│   │   ├── sources/<source-id>/repo/     # Git 来源的浅克隆
│   │   └── servers/<item-id>/            # MCP 路由启动的命令服务器的 HOME
│   ├── goals/<run>/                      # 任务
│   │   ├── bundle/<member>/              # 成员的资源包：Run 创建时复制的 Skill
│   │   ├── attachments/                  # 随目标和消息粘贴的图片
│   │   ├── outputs/<subtask>/            # 输出：回复和 diff
│   │   ├── artifacts/<artifact>/v<n>/    # Agent 发布的页面，每个版本一个目录
│   │   └── changes/                      # 整个任务的改动（run_changes）
│   ├── chats/<run>/                      # 对话：bundle/<member>/、attachments/、artifacts/，搬进项目时的 moving.jsonl
│   ├── loops/<run>/                      # 值班的会话：bundle/<member>/、attachments/、artifacts/
│   ├── consolidations/<run>/             # 项目记忆的整理
│   └── steward/images/<消息>/          # 管家对话里随消息发的图片
├── work/goals/<run>/                     # Git 仓库上任务的 worktree
├── work/chats/<run>/                     # 临时对话的工作目录：每个对话新建一个，删除对话时一起删除
├── cache/runtimes/<id>/                  # 运行组件，见 运行组件管理
├── tmp/agents/<agent-id>/                # Agent 的 TMPDIR，启动时清空
└── logs/goals/<run>/、logs/chats/<run>/、logs/loops/<run>/、logs/consolidations/<run>/   # 每个 ACP 子进程的 stderr
    ├── lead-goal.log                     # 目标模式负责人
    ├── lead-conversation.log             # 交付后继续对话时的负责人会话
    ├── chat.log、loop.log、consolidation.log     # 对话、值班和整理的会话
    ├── mcp-<服务器>.log                  # MCP 路由启动的命令服务器
    └── <subtask>-a<n>.log                # 子任务的第 n 次尝试
```

路径都来自 `backend/crates/janus-base/src/layout/mod.rs` 的 `Layout`，目标 Run 落在 `goals/` 下，Solo 按种类落在 `chats/`、`loops/` 或 `consolidations/` 下（`Layout::record`、`RecordKind::dir`）。

运行组件的目录结构见 [运行组件管理](20261031-runtimes.md#layout)。

<a id="sqlite_tables"></a>
## SQLite 表

数据版本 0 的表结构是 `janus_migrations::BASELINE`（`backend/crates/janus-migrations/src/lib.rs`），之后的表结构变化都是迁移，见[数据升级](20261213-data_migrations.md#migrations)。下面按用途分成几张表格，最后是各表共同的约束。

<a id="run_tables"></a>
### 任务和会话的表

| 表 | 主键 | 内容 |
| --- | --- | --- |
| `runs` | `id` | 目标 Run：为谁做（`origin`：`user`、`loop` 或 `steward`，`loop_id` 只表示派出它的值班）、值班或管家派发的 `dispatch_key`（管家的是 `steward:<用户消息>` 或 `follow-up:<跟进>`）和值班的 `source_url`（`runs_dispatch_key`：同一种来源派到同一个项目的 key 唯一，值班的和管家的互不占用；服务读出的行把这几列合成一个 `RecordOrigin`，值班派的一定有值班和 key，读到缺的报错）、目标、工作目录（`workdir`：Git 仓库上的 Run 是它自己的 worktree `work/goals/<run>`，否则是项目的文件夹）、状态、创建时间、负责人在看板上读到的事件序号（`lead_read_to`，见[看板推送](../domains/20261031-goal_mode.md#board_push)）、用户起的标题（`title`，为空时列表用目标，见[改名](../domains/20261031-run_lifecycle.md#record_title)）；`snapshot` 是 Run 开始时的[快照](#snapshots)（项目、成员和各自的权限摘要、是否 Git、基线，worktree 中的 Run 另有 `worktree.repo` 和 `worktree.branch`） |
| `solos` | `id` | Solo（一名 Agent 单独做的事，见 [ADR](../decisions/20261210-solos_and_session_layer.md)）：种类（`kind`：`chat` [对话](../domains/20261120-chats.md)、`loop` [值班](../domains/20261121-loops.md) 的会话或 `consolidation` [项目记忆的整理](../domains/20261123-project_memory.md#consolidation)）、列表里的名字（`title`：对话的第一条消息或用户改的名字、值班的称呼）、工作目录（对话是 `work/chats/<id>`，项目里的对话是项目的文件夹，值班是项目的文件夹或它的副本）、状态、创建时间和[快照](#snapshots)（唯一的成员，在项目里的还有项目）。谁开的（`origin`：`user`、`steward` 或 `loop`；值班开的对话另有 `loop_id`、`dispatch_key` 和 `source_url`，含义同 `runs`，同一个项目里值班派的 key 唯一：`solos_dispatch_key`）。值班的会话由值班的 `solo` 找到，Solo 不反过来记值班，`loop_id` 只表示开这个对话的值班 |
| `events` | `(record_id, seq)` | 事件日志，Run 和 Solo 的唯一事实来源：`record_id` 是 Run 或 Solo 的 id（两张表的 id 不重复），`owner`（`run` 或 `solo`）写明是谁的记录 |
| `attempts` | `(run_id, subtask, n)` | 每次尝试的执行者（`member`）、用的 Agent（`agent`）、会话、工作目录、状态、错误、起止时间 |
| `outputs` | 无 | 输出的路径、类型、SHA-256、大小 |
| `commands` | `(record_id, command_id)` | 已占用的 Run 或 Solo 操作 id：执行前写入（`state` 为 `running`），生效后改为 `done`，失败时删除；服务启动时把还是 `running` 的改为 `interrupted`（`CommandState`）。用于按 `commandId` 只执行一次 |
| `inbox_marks` | `key` | 用户对[收件箱](20261206-macos_screens.md#inbox)条目做的事，二选一（`state`）：`snoozed`（推迟，`snoozed_until` 是回来的时刻，毫秒）或 `ignored`（不再提醒）。`key` 是条目的 `<run id>/<什么>`，`run` 是条目所属的 Run 或 Solo，按 `run` 找一个 Run 的标记。条目消失时它的这一行由后台删掉（`App::forget_gone_inbox_marks`），删除 Run 时一并删掉，见 [HTTP API：收件箱](../interfaces/20261206-http_api_run_views.md#inbox) |

<a id="config_tables"></a>
### 设置和项目记忆的表

| 表 | 主键 | 内容 |
| --- | --- | --- |
| `configs` | `(kind, id)` | 设置对象，种类是 `janus-store` 的枚举 `ConfigKind`；Agent（`Agent`）、数字员工（`Employee`）、项目（`Project`）、团队预设（`Preset`）、值班（`LoopDef`）、资源库的资源和来源按结构体读写（`Setting`：`Db::get`、`list`、`put`）；只有一行的设置（应用的语言、时区、资源库的设置、别的设备能不能看 Artifact、管家的设置）是 `AppSetting`，都存在 id `app` 下，没有这一行时取它的 `Default`（`Db::app_setting`；读不出来是错误，照常往下走的地方经 `app_setting_or_default` 记进日志再取默认值）。Agent 的登录方式（`AuthMethod`）和类型（`AgentKind`）是枚举，配置检查的状态只经 `Agent::set_check` 写入，登录方式的普通字段（`source`、`baseUrl`）是它的可选字段；Agent 在配置检查中声明的会话选项（`options`）和握手信息（`agentInfo`）照 Agent 给的 JSON 保存。种类有：`agent`、`agent_quota`（Agent 最近报告的额度，id 是 Agent 的，见[剩余额度](../domains/20261031-run_lifecycle.md#quota_status)）、`employee`、`project`、`preset`、`project_clone`（正在克隆和没克隆下来的项目，见[新项目的文件夹从哪里来](../domains/20261031-agents_and_employees.md#project_from)）、`loop`（[值班](../domains/20261121-loops.md#loop_model)，按 `LoopDef` 读写），资源库的资源 `resource` 和来源 `library_source`，应用的语言 `language`（一行，见[注入的语言](../domains/20261031-goal_mode.md#prompt_language)），Janus 的时区 `time_zone`（一行 `{"zone"}`，空为跟随系统，见 [Janus 的时区](../domains/20261202-time_zone.md)），代码模式的开关 `code_mode`（一行 `{"enabled"}`，MCP 路由是否给 `run_code`；没有这一行时为打开，见 [MCP 路由](../domains/20261116-resource_library.md#mcp_router)），资源库的设置 `library_settings`（一行 `{"autoUpdate"}`，Git 来源有更新时是否自动更新；没有这一行时为打开，见 [Git 来源](../domains/20261116-resource_library.md#sources)），本机环境里不带给 Agent 的路径 `host_env`（见[本机环境](20261217-macos_settings.md#host_env)），管家的设置 `steward`（一行，`steward::Settings`，读不出来是错误，不当成默认值）和信息源 `steward_source`（`steward::Source`，见[管家](../domains/20261202-steward.md#model)），以及 `meta` 中的标记（例如默认数字员工已经写入过的标记 `seeded`）；各类的字段登记在 `data_shape.rs` |
| `employee_revisions` | `(employee_id, version)` | 数字员工的[历史版本](../domains/20261031-agents_and_employees.md#employee_history)：每次保存的整份配置（`data`，去掉 `id`、`seed` 和 `archivedAt`）、谁改的（`editor`，`history::Editor` 的 JSON）、`reason`、`created_at`；内容没变的保存不记；删除数字员工时一并删除 |
| `employee_tidy` | `n` | 招聘顾问[整理名单](../domains/20261031-agents_and_employees.md#tidy)的建议，还没决定的：`change`（JSON，`{"merge": {from, into, duty?}}` 或 `{"archive": {who}}`，`tidy::TidyChange`）、`why`、`chat`（在哪次对话里提的）、`created_at`；用户决定后删掉，新的一批替换旧的，编号不重复使用 |
| `memories` | `id` | [项目记忆](../domains/20261123-project_memory.md#memory_model)：`project`、`kind`（`fact`、`decision`、`pitfall`、`howto`、`preference`）、`title`、`hook`、`body`、`refs`（依据的文件和内容哈希，JSON）、`external`（写的时候读过外部内容）、`basis`（`said`、`checked`、`inferred`），这一版的 `record_id`（写它的任务、对话、值班或整理）、`who`（成员 id，用户是 `user`）和 `author`，`created_at`、`updated_at`；删除项目时一并删除 |
| `memory_revisions` | `seq` | 记忆的[历史版本](../domains/20261123-project_memory.md#memory_history)：每次改写前的版本和整理删掉的记忆（`memory_id`、`project` 和这一版的全部字段，`written_at` 是它的修改时间），以及结束它的 `change`（`rewritten`、`merged`、`removed`、`restored`、`user_deleted`）、`changed_at`、`changed_in`（哪个 Run 或整理，用户为空）、`reason`、`into_id`；用户删除的记忆只留一行标题，整理开始时清掉；整理删掉 30 天后连同历史清掉；删除项目时一并删除 |

<a id="steward_tables"></a>
### 管家的表

| 表 | 主键 | 内容 |
| --- | --- | --- |
| `steward_items`、`steward_items_terms`、`steward_follow_ups`、`steward_citations`、`steward_suggestions`、`steward_wiki_marks`、`steward_messages`、`steward_conversation`、`steward_activity`、`steward_skips` | `id`；标记是 `page`；对话的起点只有一行；跳过的是 `source` 加 `key` | [管家](../domains/20261206-steward_storage.md#storage)：信息源收来的条目（`source` 加 `key` 唯一，连接器的带原处的 `link`，收集的 Agent 收的带它写的 `summary`，`place_kind` 和 `place` 记它来自信息源的哪一处）和它们的全文索引（FTS5）、跟进（`reminded_due` 记提醒过的截止时间）、Wiki 脚注引用的原文、等用户决定的建议、管家改过而用户还没打开的页（`page` 是页的路径，`changed_at` 和 `seen_at`）、对话、简报、团队消息和到期提醒（`via` 记在应用里还是微信里说的，回答的 `looked` 记查了哪些连接器）、对话的起点和摘要、做过的事、收集的 Agent 看过没收的事（只有标题和原因，留 7 天）；删除信息源时删它的条目和跳过的记录，「删除管家的全部数据」清空这些表 |
| `steward_notification_cursors` | `source` | [读通知](../domains/20261206-steward_sources.md#reading_notifications)：每个通知信息源读到了哪里（送达时间、行号和数据库文件的 inode）；删除信息源时删掉，「删除管家的全部数据」清空 |
| `steward_wechat`、`steward_wechat_seen`、`steward_wechat_outbox` | `id`（这次连接的编号，每次连接新生成，最多一行）、`id`（ClawBot 账号加微信消息的编号）、`message`（回答的那条用户消息、简报、团队消息或到期提醒） | [管家：微信](../domains/20261206-steward_wechat.md#wechat)：连着的 ClawBot（扫码的人、接口地址、收消息的游标、失效）；收过的微信消息（7 天）；发件箱：每条微信消息的回答、每份简报、每条团队消息和到期提醒发到微信没有（`kind` 写明是哪一种）。断开时删第一张，「删除管家的全部数据」清空三张表 |

<a id="table_constraints"></a>
### 约束

- `configs` 不保存凭据。Agent 的凭据在 `data/secrets/agents/<id>.json`，资源库 MCP 服务器的环境变量和 HTTP header 值在 `data/secrets/library/`，`configs` 中只记录变量名（`envKeys`、`headerKeys`）。
- 事件按 `seq` 递增，`seq` 在单个 Run 内唯一，由写入事件的那条插入语句分配（见[事件的形状](../interfaces/20261031-events.md#event_shape)）。应用用 `after` 参数从某个 `seq` 之后续读。
- `runs` 另有索引 `runs_listed (created_at, id)` 和 `runs_queue (status, created_at, id)`，`solos` 另有索引 `solos_listed (kind, created_at, id)` 和 `solos_loop (loop_id, created_at)`：列表按创建时间（Solo 先按种类）翻页，排队名次按状态和创建时间数，不扫整张表（2000 个排队的 Run 时一页列表从约 600 毫秒降到 10 毫秒以内）。`runs_heads` 和 `solos_heads` 含[侧栏](../interfaces/20261206-http_api_runs.md#sidebar)分组要的全部列，读所有记录的归属和状态不打开快照。取一条记录属于哪个项目只有一种写法（`janus_kernel::records::PROJECT_OF`），查询和按项目建的四条索引都用它：快照不是 JSON 的记录不属于任何项目，写法不同的查询用不上索引。
- `events` 另有索引 `events_type_ts (type, ts)`，按时间段的用量用它找出区间里有 `session.usage` 的 Run，不必读全部事件（[时间段用量](../interfaces/20261213-usage.md#period_usage)）。
- 一个 Janus home 同一时间只有一个服务（[`janus.pid` 的独占锁](../operations/20261031-deployment.md#single_instance)），所以数据库里不记录 Run 归哪个进程驱动。同一个服务里，对同一个不在运行的 Run，恢复和删除依次进行（`Registry::revival`），见 [Run 生命周期](../domains/20261031-run_lifecycle.md#recovery)。
- 删除一个 Run 或 Solo 会删掉 `runs` 或 `solos` 和其余各表中属于它的行、它在 `data/`、`work/`、`logs/` 下的目录（`RecordDirs`），以及它的会话在 Agent 配置目录里留下的会话记录；项目的文件夹不受影响。正在进行的 Run 不能删除，规则见 [HTTP API](../interfaces/20261206-http_api_runs.md#run_delete)。

<a id="snapshots"></a>
## Run 快照

目标 Run 开始后（离开[派发队列](../domains/20261031-run_lifecycle.md#dispatch_queue)时）不再读取最新的设置对象。快照写好后只在[额度用完](../domains/20261031-run_lifecycle.md#quota)换 Agent 和[改队伍](../domains/20261031-run_lifecycle.md#crew_change)时改成员（`RecordsDb::set_snapshot`），后者把 `who` 和 `team` 也改成新的，离开的人留在 `members` 里、带 `left`。排队中的 Run 的 `runs.snapshot` 没有成员，只有 `project`、交给谁（`who`）、`goalImages`、`language`，以及用到时才有的 `tokenReference`、`carry`（带上没提交的改动）、`swap`（谁改用备用 Agent）和 `leadPicks`（接手对话时负责人沿用的模型和思考级别），`runs.workdir` 是项目的文件夹；开始时才写入下面的完整快照。服务端读快照时一次解析成 `RecordSnapshot`，不按字段名逐处读；没有 `members` 就是还没准备好（出了队但没建好，`RecordSnapshot::set_up`），重启时这样的 Run 重新排队：

- 团队成员（数字员工和它的第几版 `employeeVersion`、模型、会话控制项、权限摘要和资源）写入 `runs.snapshot.members`；项目（`id`、`name`、`path` 和[共享资料](../domains/20261031-agents_and_employees.md#shared_context)）写入 `runs.snapshot.project`；`runs.snapshot.team` 只有团队预设的名字（临时队伍为空）和这一次是否改过人（`changed`）。Solo 的快照只有一名成员（`members`），在项目里时有 `project`，没有 `team`；没有 `project` 的对话是临时对话，见[对话](../domains/20261120-chats.md#chat_model)。
- 成员的资源（`resources`）是整个资源库当时的完整记录，Skill 复制到成员的资源包 `data/goals/<run>/bundle/<member>/`（对话在 `data/chats/<run>/` 下），之后修改资源库不影响已有 Run，见 [Run 和会话怎样拿到资源](../domains/20261116-resource_library.md#delivery)。
- Git 仓库上的 Run 在自己的 worktree 中运行：`runs.workdir` 是 worktree 的路径，`runs.snapshot.worktree.repo` 是原仓库，`runs.snapshot.worktree.branch` 是开始时检出的分支（结果默认合并回这里；detached HEAD 时为 `null`，结果放到新分支 `janus/<run>`），没有 `worktree` 的 Run 直接在项目的文件夹中运行（非 Git 目录，或者这个功能之前创建的 Run）。见[工作目录](../domains/20261206-run_workdir.md#workdir_model)。
- 随目标粘贴的图片保存在 `data/goals/<run>/attachments/`，路径列表写入 `runs.snapshot.goalImages`，从中断处继续时负责人说明里仍有这些图片，见[图片附件](../domains/20261031-run_lifecycle.md#attachments)。
- 怎样连上 Agent（启动命令、凭据、环境变量、运行组件版本）不进快照，属于 Agent 的设置：每次打开会话时按当前设置读取（`spec_for`），凭据也因此不会写进 `runs.snapshot`。快照冻结的是数字员工要求的东西。
- MCP 服务器的快照只有名称、命令、地址和 `envKeys` / `headerKeys`；值在会话启动时从 `data/secrets/library/` 读取，直接放进会话参数，所以 `runs.snapshot` 和事件中没有值。

恢复 Run 时，成员从 `runs.snapshot` 重建，子任务状态从事件日志重建，见 [Run 生命周期](../domains/20261031-run_lifecycle.md#recovery)。

<a id="artifacts"></a>
## 输出

每次尝试结束时保存：

| 文件名 | 类型（`kind`） | 条件 |
| --- | --- | --- |
| `<subtask>-a<n>-report.md` | `report` | 总是保存，内容是 Agent 的最终回复 |
| `<subtask>-a<n>.diff` | `subtask_changes` | 工作目录是 Git 仓库，子任务负责和改过的文件相对 `HEAD` 有未提交改动；两样都没有记录时是整个工作目录的改动，且工作目录与上一个子任务结束时不同，见[工作目录里的痕迹](../domains/20261031-goal_mode.md#traces) |
| `run-<内容哈希前 12 位>.diff`（在 `changes/` 下） | `run_changes` | 不是哪次尝试的：负责人每一轮结束时，Git 仓库上的目标 Run 相对开始时（`baseRef`）有改动、且和上次保存的不同，就保存整个任务的 diff；`outputs` 表的 `subtask` 为空字符串，`attempt` 为 0 |

目标模式下，diff 的比较基准从 Run 开始时的工作目录状态算起，Run 之前就存在的改动不会算到任务头上。

输出保存在 `data/goals/<run>/outputs/<subtask>/`，客户端只能经它所属 Run 的接口读取（`GET /api/runs/{id}/doc`、`/diff`），且路径必须是这个 Run 的输出文件（`Layout::is_output`），见 [HTTP API](../interfaces/20261031-http_api.md#run_files_read)。
