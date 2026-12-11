# 数据模型与存储

本文说明 Janus 把数据存在哪里：Janus home 的布局、SQLite 表、Run 快照和输出。事件本身的字段和类型见[事件参考](../interfaces/20261031-events.md)，环境变量见[配置](../interfaces/20261031-configuration.md)。

## 导航

- [存储位置](#locations)：找数据库、日志、输出放在哪里时阅读。
- [SQLite 表](#sqlite_tables)：修改表结构或查询时阅读。
- [数据升级](#migrations)：改了存储的数据、要加迁移时阅读。
- [Run 快照](#snapshots)：修改 Run 创建时固定的配置时阅读。
- [输出](#artifacts)：修改输出的保存和读取时阅读。

<a id="locations"></a>
## 存储位置

Janus 的全部数据都在 Janus home（`JANUS_HOME`），仓库不保存运行数据。目录规范和每一类的用途见[部署方案](../operations/20261031-deployment.md#layout)，下面是与数据有关的部分：

```text
$JANUS_HOME（默认 ~/.janus，权限 0700）
├── data/
│   ├── janus.db                          # SQLite（WAL 模式）
│   ├── secrets/                          # 0700
│   │   ├── agents/<agent-id>.json        # Agent 的凭据字段和环境变量中的私有值，权限 0600
│   │   ├── steward/key.json            # 管家的模型密钥，权限 0600
│   │   ├── steward/wechat.json         # 管家连着的微信 ClawBot：连接编号、账号、bot_token，和用户最近一条消息的 context_token 与时间（发简报用），权限 0600
│   │   ├── devices/<device-id>.json      # 配对的浏览器和手机：名字、时间和令牌的 SHA-256，权限 0600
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
│   ├── chats/<run>/                      # 对话：bundle/<member>/、attachments/、artifacts/
│   ├── loops/<run>/                      # 值班的会话：bundle/<member>/、attachments/、artifacts/
│   ├── consolidations/<run>/             # 团队记忆的整理
│   └── steward/images/<消息>/          # 管家对话里随消息发的图片
├── work/goals/<run>/                     # Git 仓库上任务的 worktree
├── work/chats/<run>/                     # 没选项目的对话的工作目录：每个对话新建一个，删除对话时一起删除
├── cache/runtimes/<id>/                  # 运行组件，见 运行组件管理
├── tmp/agents/<agent-id>/                # Agent 的 TMPDIR，启动时清空
└── logs/goals/<run>/、logs/chats/<run>/、logs/loops/<run>/、logs/consolidations/<run>/   # 每个 ACP 子进程的 stderr
    ├── lead-goal.log                     # 目标模式负责人
    ├── lead-conversation.log             # 交付或验收后继续对话时的负责人会话
    ├── chat.log、loop.log、consolidation.log     # 对话、值班和整理的会话
    ├── mcp-<服务器>.log                  # MCP 路由启动的命令服务器
    └── <subtask>-a<n>.log                # 子任务的第 n 次尝试
```

路径都来自 `backend/src/base/layout/mod.rs` 的 `Layout`，目标 Run 落在 `goals/` 下，Solo 按种类落在 `chats/`、`loops/` 或 `consolidations/` 下（`Layout::record`、`RecordKind::dir`）。

运行组件的目录结构见 [运行组件管理](20261031-runtimes.md#layout)。

<a id="sqlite_tables"></a>
## SQLite 表

数据版本 0 的表结构是 `migrations::BASELINE`（`backend/src/store/migrations/mod.rs`），之后的表结构变化都是迁移，见[数据升级](#migrations)。

| 表 | 主键 | 内容 |
| --- | --- | --- |
| `runs` | `id` | 目标 Run：为谁做（`origin`：`user`、`loop` 或 `steward`，`loop_id` 只表示派出它的值班）、值班或管家派发的 `dispatch_key`（管家的是 `steward:<用户消息>`）和值班的 `source_url`（`runs_dispatch_key`：同一团队的 key 唯一）、目标、工作目录（`workdir`：Git 仓库上的 Run 是它自己的 worktree `work/goals/<run>`，否则是团队目录）、状态、创建时间；`snapshot` 是 Run 开始时的[快照](#snapshots)（团队、权限摘要、是否 Git、基线、团队，worktree 中的 Run 另有 `worktree.repo` 和 `worktree.branch`） |
| `solos` | `id` | Solo（一名 Agent 单独做的事，见 [ADR](../decisions/20261210-solos_and_session_layer.md)）：种类（`kind`：`chat` [对话](../domains/20261120-chats.md)、`loop` [值班](../domains/20261121-loops.md) 的会话或 `consolidation` [团队记忆的整理](../domains/20261123-team_memory.md#consolidation)）、列表里的名字（`title`：对话的第一条消息、值班的称呼）、工作目录（对话是 `work/chats/<id>`，选了项目的对话是那个项目文件夹，值班是团队目录或它的副本）、状态、创建时间和[快照](#snapshots)（成员、对话的 `chat`）。值班的会话由值班的 `solo` 找到，Solo 不反过来记值班 |
| `events` | `(record_id, seq)` | 事件日志，Run 和 Solo 的唯一事实来源：`record_id` 是 Run 或 Solo 的 id（两张表的 id 不重复），`owner`（`run` 或 `solo`）写明是谁的记录 |
| `attempts` | `(run_id, subtask, n)` | 每次尝试的执行者（`member`）、用的 Agent（`agent`）、会话、工作目录、状态、错误、起止时间 |
| `outputs` | 无 | 输出的路径、类型、SHA-256、大小 |
| `configs` | `(kind, id)` | 设置对象，种类是 `db.rs` 的枚举 `ConfigKind`；Agent（`Agent`）、数字员工（`Employee`）、团队（`Team`）、值班（`LoopDef`）、资源库的资源和来源、应用的语言、时区和代码模式的开关按结构体读写（`Setting`：`Db::get`、`list`、`put`）。Agent 的登录方式（`AuthMethod`）和类型（`AgentKind`）是枚举，配置检查的状态只经 `Agent::set_check` 写入，登录方式的普通字段（`source`、`baseUrl`）是它的可选字段；Agent 在配置检查中声明的会话选项（`options`）和握手信息（`agentInfo`）照 Agent 给的 JSON 保存。种类有：`agent`、`employee`、`team`、`loop`（[团队值班](../domains/20261121-loops.md#loop_model)，按 `LoopDef` 读写），资源库的资源 `resource` 和来源 `library_source`，应用的语言 `language`（一行，见[注入的语言](../domains/20261031-goal_mode.md#prompt_language)），Janus 的时区 `time_zone`（一行 `{"zone"}`，空为跟随系统，见 [Janus 的时区](../domains/20261202-time_zone.md)），代码模式的开关 `code_mode`（一行 `{"enabled"}`，MCP 路由是否给 `run_code`；没有这一行时为打开，见 [MCP 路由](../domains/20261116-resource_library.md#mcp_router)），资源库的设置 `library_settings`（一行 `{"autoUpdate"}`，Git 来源有更新时是否自动更新；没有这一行时为打开，见 [Git 来源](../domains/20261116-resource_library.md#sources)），本机环境里挡住的路径 `host_env`（见[本机环境](20261206-macos_screens.md#host_env)），手机访问的开关 `phone_access`（一行 `{"enabled"}`；没有这一行时为关，见[配对的设备](../operations/20261206-security_network.md#paired_devices)），管家的设置 `steward`（一行，`steward::Settings`）和信息源 `steward_source`（`steward::Source`，见[管家](../domains/20261202-steward.md#model)），以及 `meta` 中的标记（例如默认数字员工已经写入过的标记 `seeded`）；各类的字段登记在 `data_shape.rs` |
| `verifications` | `(run_id, subtask, attempt, attempt_id)` | 每次验证的结果和细节 |
| `memories` | `id` | [团队记忆](../domains/20261123-team_memory.md#memory_model)：`team`、`kind`（`fact`、`decision`、`pitfall`、`howto`、`preference`）、`title`、`hook`、`body`、`refs`（依据的文件和内容哈希，JSON）、`external`（写的时候读过外部内容），这一版的 `record_id`（写它的 Run 或整理的 Solo）、`who`（成员 id，用户是 `user`）和 `author`，`created_at`、`updated_at`；删除团队时一并删除 |
| `memory_revisions` | `seq` | 记忆的[历史版本](../domains/20261123-team_memory.md#memory_history)：每次改写前的版本和整理删掉的记忆（`memory_id`、`team` 和这一版的全部字段，`written_at` 是它的修改时间），以及结束它的 `change`（`rewritten`、`merged`、`removed`、`restored`、`user_deleted`）、`changed_at`、`changed_in`（哪个 Run 或整理，用户为空）、`reason`、`into_id`；用户删除的记忆只留一行标题，整理开始时清掉；整理删掉 30 天后连同历史清掉；删除团队时一并删除 |
| `steward_items`、`steward_follow_ups`、`steward_citations`、`steward_suggestions`、`steward_wiki_marks`、`steward_messages`、`steward_conversation`、`steward_activity`、`steward_skips` | `id`；标记是 `page`；对话的起点只有一行；跳过的是 `source` 加 `key` | [管家](../domains/20261206-steward_storage.md#storage)：信息源收来的条目（`source` 加 `key` 唯一，连接器的带原处的 `link`，收集的 Agent 收的带它写的 `summary`）、跟进（`reminded_due` 记提醒过的截止时间）、Wiki 脚注引用的原文、等用户决定的建议、管家改过而用户还没打开的页（`page` 是页的路径，`changed_at` 和 `seen_at`）、对话、简报、团队消息和到期提醒（`via` 记在应用里还是微信里说的，回答的 `looked` 记查了哪些连接器）、对话的起点和摘要、做过的事、收集的 Agent 看过没收的事（只有标题和原因，留 7 天）；删除信息源时删它的条目和跳过的记录，「删除管家的全部数据」清空这些表 |
| `steward_notification_cursors` | `source` | [读通知](../domains/20261206-steward_sources.md#reading_notifications)：每个通知信息源读到了哪里（送达时间、行号和数据库文件的 inode）；删除信息源时删掉，「删除管家的全部数据」清空 |
| `steward_wechat`、`steward_wechat_seen`、`steward_wechat_outbox` | `id`（这次连接的编号，每次连接新生成，最多一行）、`id`（ClawBot 账号加微信消息的编号）、`message`（回答的那条用户消息、简报、团队消息或到期提醒） | [管家：微信](../domains/20261206-steward_wechat.md#wechat)：连着的 ClawBot（扫码的人、接口地址、收消息的游标、失效）；收过的微信消息（7 天）；发件箱：每条微信消息的回答、每份简报、每条团队消息和到期提醒发到微信没有（`kind` 写明是哪一种）。断开时删第一张，「删除管家的全部数据」清空三张表 |
| `inbox_marks` | `key` | 用户对[收件箱](20261206-macos_screens.md#inbox)条目做的事：`snoozed_until`（推迟到的时刻，毫秒）和 `ignored`（不再提醒）。`key` 是条目的 `<run id>/<什么>`；条目消失时它的这一行一并删掉（`Db::keep_inbox_marks`），见 [HTTP API：收件箱](../interfaces/20261206-http_api_run_views.md#inbox) |
| `commands` | `(record_id, command_id)` | 已占用的 Run 或 Solo 操作 id：执行前写入（`state` 为 `running`），生效后改为 `done`，失败时删除；服务启动时把还是 `running` 的改为 `interrupted`（`CommandState`）。用于按 `commandId` 只执行一次 |

约束：

- `configs` 不保存凭据。Agent 的凭据在 `data/secrets/agents/<id>.json`，资源库 MCP 服务器的环境变量和 HTTP header 值在 `data/secrets/library/`，`configs` 中只记录变量名（`envKeys`、`headerKeys`）。
- 事件按 `seq` 递增，`seq` 在单个 Run 内唯一，由写入事件的那条插入语句分配（见[事件的形状](../interfaces/20261031-events.md#event_shape)）。应用用 `after` 参数从某个 `seq` 之后续读。
- `runs` 另有索引 `runs_listed (created_at, id)` 和 `runs_queue (status, created_at, id)`，`solos` 另有索引 `solos_listed (kind, created_at, id)`：列表按创建时间（Solo 先按种类）翻页，排队名次按状态和创建时间数，不扫整张表（2000 个排队的 Run 时一页列表从约 600 毫秒降到 10 毫秒以内）。
- `events` 另有索引 `events_type_ts (type, ts)`，按时间段的用量用它找出区间里有 `session.usage` 的 Run，不必读全部事件（[时间段用量](../interfaces/20261206-http_api_run_views.md#period_usage)）。
- 一个 Janus home 同一时间只有一个服务（[`janus.pid` 的独占锁](../operations/20261031-deployment.md#single_instance)），所以数据库里不记录 Run 归哪个进程驱动。同一个服务里，恢复、验收历史交付和删除一个不在运行的 Run 依次进行（`Runs::revival`），见 [Run 生命周期](../domains/20261031-run_lifecycle.md#recovery)。
- 删除一个 Run 或 Solo 会删掉 `runs` 或 `solos` 和其余各表中属于它的行、它在 `data/`、`work/`、`logs/` 下的目录（`RecordDirs`），以及它的会话在 Agent 配置目录里留下的会话记录；团队的目录不受影响。正在进行的 Run 不能删除，规则见 [HTTP API](../interfaces/20261206-http_api_runs.md#run_delete)。

<a id="migrations"></a>
## 数据升级

`janus.db` 的数据版本记在 `PRAGMA user_version`，当前版本是 `migrations::latest()`。设计取舍见 [ADR：数据随版本自动升级](../decisions/20261118-data_migrations.md)。

- **执行时机**：服务启动时 `Db::open` 对数据版本 0 的库（新库或有迁移之前的库）先建出版本 0 的表（`BASELINE`），再按顺序执行版本号大于当前版本的迁移（`migrations::upgrade`）。版本 0 以后的库不再执行 `BASELINE`，否则迁移删掉的表会被重新建出来。每条迁移在一个事务中执行并写入自己的版本号，失败时回滚，服务不启动。新数据库同样从 0 执行到最新，不需要备份。
- **备份**：库里已有数据时，升级前用 `VACUUM INTO` 复制到 `<Janus home>/backups/janus-v<旧版本>-<毫秒时间>.db`，只保留最近 5 份。日志写明从哪个版本升到哪个版本、每条迁移改了几处和备份位置。
- **更新的数据**：数据版本高于当前版本时拒绝打开，提示升级 Janus 或从 `backups/` 恢复。
- **迁移的写法**：`MIGRATIONS` 中每条是一个版本号、一句说明和若干步骤。`Sql` 改表结构；`Add` 加字段，旧对象取给定的默认值（已有这个字段的不变）；`Drop` 删字段；其他情况（改名、由其他字段算出的默认值、改类型）用 `Custom` 函数；`Sql` 的语句和 `Custom` 函数都写在 `backend/src/store/migrations/steps/` 中它所改的那部分的文件里（`employees`、`agents`、`library`、`memories`、`runs`、`settings`、`steward`、`teams`），业务模块只保留当前的逻辑。步骤要用到的旧格式和旧规则（页放在哪、提交怎样写）抄进步骤自己的文件，不调用业务模块：业务代码以后改了，已有的迁移做的事也不变；也要改 Janus home 中文件的（凭据、移动目录）用 `Home`，它拿到那个数据版本时的 Janus home，`--dry-run` 时拿不到、不改文件；一个版本做的事被后来的版本整个撤销、中间也没有迁移读它时，步骤改为 `UndoneBy(后来的版本)`，编号和说明保留。字段步骤的目标是某类设置对象（`Target::Config(kind)`）或 Run 快照中的每个成员（`Target::RunMember`），重复执行不会再改动。事件记录发生了什么，迁移只给它改名：移动目录时把事件里的旧路径改成新路径（`backend/src/store/migrations/relocate/mod.rs` 的 `Relocation`，以及版本 77），事件类型、字段或取值改名时跟着改（版本 53 的管家、版本 77 的 `output.created`），读取代码只认现在的名字。
- **登记的结构**：`data_shape.rs` 登记每类设置对象的必填和可选字段（`agent` 另外允许 Agent 类型目录中登录方式的普通字段），资源库对象和 Run 快照成员按读回再写出必须不变检查。Agent 改成结构体之前写下的记录留作样本（`backend/testdata/agents.json`，各种类型的每种登录方式、私有变量、检查中、失败和通过、登录中和已登录），测试它们经 `Agent` 读回再写出不变，设置接口返回的仍是原来的字段。测试中每次 `put_config` 都按它检查；`janus migrate --dry-run` 在库的副本上执行升级，列出每条迁移改了几处和仍不符合当前结构的对象，不修改原库。
- **快照**：表结构和登记的字段记在 `backend/testdata/data_shape.json`（`janus migrate --shape` 生成，`just data-shape` 写入）。按结构体读写的种类（`steward`、`steward_source`、`loop`、`library_item`、`library_source`）没有登记的字段，快照记它们样本的字段路径（`typedKinds`）：`data_shape.rs` 为每种写一份样本（可选的部分都填上，枚举的每个变体各一份），按结构体读回再写出，记下得到的全部字段路径，所以加、删、改名字段都会改变快照。样本读不出来（结构体多了必填字段）时快照失败，按新结构补上样本。结构变了但数据版本没变时测试失败，提示先加迁移。

已有的迁移：

| 版本 | 内容 |
| --- | --- |
| 1 | 删除数字员工的「定位」（`role`），删除 Run 快照成员的 `role` 和 `model_label` |
| 2 | 默认数字员工记录来源（`seed`），见[默认数字员工](../domains/20261031-agents_and_employees.md#product_launch_employees) |
| 3 | `commands` 表加 `state` 列（`running`、`done`、`interrupted`），已有的行取 `done` |
| 4 | 删除 `leases` 表：Run 租约和目录锁重复，持有者按进程号判断存活，旧进程号被其他进程复用时会误拒恢复 |
| 5 | 原来给资源和 Run 快照中的资源加 `reach`，版本 11 又整个删掉，中间的迁移都不读它，所以这一版不再做任何改动，只保留编号 |
| 6 | 已经创建过默认数字员工的数据加上通用数字员工（`generalist`）；已被版本 28 撤销（`UndoneBy(28)`），旧数据不再得到它 |
| 7 | 去掉预设的 Agent 类型：`deepseek-claude`、`minimax-claude`、`glm-claude` 的 Agent 改为用 API Key 登录的 `claude`，预设的变量写进它的 `env`，去掉 `endpoint`，状态改为未检查，见 [Agent 类型](../domains/20261031-agents_and_employees.md#providers) |
| 8 | 命令启动的 MCP 服务器（资源和 Run 快照中的资源）加 `server.process`，已有的取 `perRun`（同一个 Run 共用一个进程）。已被数据版本 29 撤回，迁移里只留编号和名字 |
| 9 | 去掉「自定义命令」的 Agent：删除 `base` 为 `custom` 的 Agent，绑定它的数字员工改为没有绑定 Agent，Run 快照中用它的成员记为 `claude`（只能查看，不能继续），见 [ADR](../decisions/20261120-codex_and_claude_code_only.md) |
| 10 | worktree 中的 Run 的快照加 `worktree.branch`：取升级时工作目录检出的分支，这个分支的历史不含 Run 的起点（`baseRef`）时取 `null`，见 [ADR：验收时把结果合并回任务开始时的分支](../decisions/20261120-merge_back_on_accept.md) |
| 11 | 每项资源都给所有数字员工：资源和 Run 快照中的资源删除 `reach`，数字员工删除 `resources`，见 [ADR：资源库的每项资源都给所有数字员工，只经两个路由提供](../decisions/20261120-library_routed_only.md) |
| 12 | `runs` 表加 `kind` 列（`goal`、`chat`），已有的 Run 都取 `goal`，见[对话](../domains/20261120-chats.md) |
| 13 | Claude 连接的自定义 API（`apikey`）改用环境变量：原来单独保存的密钥作为 `ANTHROPIC_API_KEY` 继续使用。手动填写的私有变量移入 Agent 的凭据文件（当时是 `agents/<id>/secrets.json`，版本 14 移到 `data/secrets/agents/<id>.json`），连接的 `env` 将对应值记为 `null`，见[凭据保存](../operations/20261031-security.md#secrets) |
| 14 | Janus home 按类别整理（这一步除了数据库还移动文件，`Step::Home`）：服务打开数据库前先把顶层的 `janus.db` 移到 `data/`；再把旧布局的每个目录移到新位置（Agent 的 `home/` 改名 `config/`、`root/` 改名 `home/`，凭据移到 `data/secrets/`，运行组件、价格表、工具列表和应用更新移到 `cache/`，Agent 和服务器的 `tmp/` 删除），数据库（`runs`、`attempts`、`artifacts`、事件）和 `data/agents/`、`data/library/servers/` 下进程自己写的文本文件和符号链接中记下的旧路径按完整前缀改成新路径，Claude Code 的项目目录随工作目录改名，worktree 用 `git worktree repair` 告诉原仓库新位置，见 [ADR：Janus home 按「丢了能不能再有」分类](../decisions/20261121-home_layout.md) |
| 15 | 已经写入过默认数字员工的数据加上默认的「老友」（当时的 id 是 `inner-grill`，版本 17 改为 `friend`），没有绑定 Agent；用户已有同 id 的数字员工时保留用户的，文本和默认完全一样时只补上 `seed`。数据版本 2 的迁移只认当时就有的默认数字员工（`SEED_HISTORY` 中的），不再把用户自己用了之后默认数字员工 id 的数字员工当作默认数字员工，见[默认数字员工](../domains/20261031-agents_and_employees.md#product_launch_employees) |
| 16 | 数字员工可以有自己的头像：数字员工加 `avatar`（图片的哈希），已有的取空字符串（显示文字），见[头像](../domains/20261031-agents_and_employees.md#avatars) |
| 17 | 默认数字员工的 id 改为它的职能：`coordinator`→`pmo`、`researcher`→`marketing`、`implementer`→`developer`、`reviewer`→`qa`、`inner-grill`→`friend`（`RENAMED`）。默认数字员工（`seed.id` 是旧 id 的）的记录、工作区的负责人和成员、历史任务和对话的成员（`role_id`）、头像目录一起改；用户自己用旧 id 建的数字员工、新 id 已被占用的不改。更早的迁移按当时的 id 写入，所以从任何旧版本升级都先得到旧 id，再由这一版改名 |
| 18 | 去掉任务的时间和费用上限：等你追加预算的 Run（`waiting_input`）改为已中断并记一条 `run.interrupted`，快照去掉 `costLimitUsd`，见 [ADR：工作不设时间和费用上限](../decisions/20261121-no_work_limits.md) |
| 19 | `runs` 表加 `origin`（已有的取 `user`）、`loop_id`、`dispatch_key`、`source_url`，同一工作区的 `dispatch_key` 唯一（`runs_dispatch_key`），见[工作区值班](../domains/20261121-loops.md) |
| 20 | 值班的 `rhythm` 改为 `schedule`（cron 加服务所在机器的时区）：固定间隔换成对应的 cron，自己决定的换成每 30 分钟，只手动的为 `null`，见[时间表](../domains/20261121-loops.md#schedule) |
| 21 | 本机环境改为默认镜像用户目录、只挡列出的路径：删除原来逐项共享的 `host_link` 记录，见 [ADR：Agent 的用户目录镜像用户自己的](../decisions/20261122-mirror_host_home.md) |
| 22 | 新增 `memories` 表（工作区的团队记忆：类型、标题、摘要、正文，最后写它的 Run、成员和名字，创建和修改时间）和索引 `memories_workspace`，见[团队记忆](../domains/20261123-team_memory.md) |
| 23 | Run 快照的成员按意思命名字段：`runtime`（存的是 Agent 连接的 id）改名 `connection`，`runtime_name` 改名 `connection_name`，`kind`（Codex 或 Claude Code）改名 `runtime` |
| 24 | Run 快照记下给 Agent 的文字用的语言（`config.lang`），以前的 Run 记为 `zh`，见[注入的语言](../domains/20261031-goal_mode.md#prompt_language) |
| 25 | 数字员工加分组（`group`）：默认数字员工归入各自的组（产品上线、通用、对话），其余为空，见[分组](../domains/20261031-agents_and_employees.md#employee_groups) |
| 26 | 默认数字员工加上招聘顾问（`add_seed`），见[默认数字员工](../domains/20261031-agents_and_employees.md#product_launch_employees) |
| 27 | 数字员工加 `hires`（能不能在对话里提议数字员工），默认的招聘顾问（`seed.id` 为 `recruiter`）为 `true`，其余为 `false`（`recruiter_hires`）；Run 快照的成员加 `hires`，已有的为 `false`。见[数字员工](../domains/20261031-agents_and_employees.md#employees) |
| 28 | 默认数字员工只留两个组：「产品上线」改名「产品研发」（组里所有人）；通用数字员工移出默认，没有工作区在用、用户也没改过时删除（连同 `data/roles/generalist/` 头像），否则去掉 `seed`、移出「通用」组留给用户（`retire_generalist`）。见[默认数字员工](../domains/20261031-agents_and_employees.md#product_launch_employees) |
| 29 | 资源和 Run 快照里命令启动的 MCP 服务器去掉 `process`（`drop_mcp_process`）：MCP 路由同一个 Run 只运行每个服务器一次，见 [ADR：MCP 路由照 magpie 只给三个工具](../decisions/20261126-mcp_router_three_tools.md)。数据版本 8 加上的这个字段由它撤回 |
| 30 | 值班自己的会话 Run 不再记 `loop_id`，这一列只表示派出这个目标 Run 的值班；会话的值班由值班的 `run`（数据版本 97 起是 `solo`）找到（`loop_of`） |
| 31 | 新表 `inbox_marks`：收件箱的推迟和忽略记在服务端，每个客户端看到同一个收件箱。以前记在应用本机设置（`janus.inbox.snoozed`、`janus.inbox.ignored`）里的不搬过来，升级后推迟过的条目回到「待处理」 |
| 32 | 产品研发组的 5 个默认数字员工以中国企业家的名字命名，id 改为名字的拼音：`pmo`→`zhang-yiming`、`marketing`→`li-yanhong`、`product-manager`→`zhang-xiaolong`、`developer`→`qiu-bojun`、`qa`→`zhang-ruimin`（`NAMED_AFTER_PEOPLE`）。名字和头像字仍是旧默认值的默认数字员工一起换，用户改过名字的保留；新 id 像数据版本 17 一样改到数字员工记录、工作区的负责人和成员、历史任务和对话的成员、头像目录。见[默认数字员工](../domains/20261031-agents_and_employees.md#product_launch_employees) |
| 33 | 默认的质量工程师从张瑞敏改名雷军，id `zhang-ruimin`→`lei-jun`（`RENAMED_PEOPLE`），做法和数据版本 32 相同：名字和头像字仍是「张瑞敏」「瑞敏」的一起换成「雷军」，用户改过名字的保留；新 id 改到数字员工记录、工作区的负责人和成员、历史任务和对话的成员、头像目录。数据版本 32 直接取今天的名字，从更早版本升级的不会经过「张瑞敏」。见[默认数字员工](../domains/20261031-agents_and_employees.md#product_launch_employees) |
| 34 | 团队记忆：`memories` 加 `refs`（已有的为 `[]`）和 `external`（已有的为 `0`），新表 `memory_revisions` 和它的索引（`add_note_history`）；已有的记忆没有更早的版本。见 [ADR：团队记忆记下依据和每个版本](../decisions/20261130-memory_sources_and_versions.md) |
| 35 | `runs` 加索引 `runs_listed`（类型、创建时间、id：列表按类型和创建时间读）和 `runs_queue`（状态、创建时间、id：排队名次）。已有的数据不变 |
| 36 | 个人助理：新表 `assistant_items`、`assistant_memory`、`assistant_proposals`、`assistant_todos`、`assistant_messages`、`assistant_log` 和它们的索引；`configs` 多两种类型 `assistant`、`assistant_source`。已有的数据不变。见 [ADR：个人助理](../decisions/20261202-personal_steward.md) |
| 37 | 助理的设置（`configs` 的 `assistant`）加 `name`，已有的为空，即默认的 Janus |
| 38 | 值班的时间表去掉 `tz`，只留 `cron`：时间表都按 [Janus 的时区](../domains/20261202-time_zone.md)读，已有值班存的时区丢掉 |
| 39 | 助理日志加一种 `brief`：已有的每份简报补一行（`data` 是 `{"brief": <id>}`，时间同简报），简报删掉后这一行还在，也靠它判断今天写过没有 |
| 40 | 助理的设置加 `organizeEvery`（每隔几小时整理一次新内容），已有的为 0，即只在写简报时整理 |
| 41 | 整理间隔改按分钟存：`organizeEvery` 换成 `organizeMinutes`（5 分钟到每天），0 成为 1440（每天），几小时换成分钟；12 小时不再可选，成为 480 |
| 42 | 助理的信息源加 `janus`（读 Janus 自己的哪些会话）：已有的会话信息源两种都读（`["chats", "teams"]`），其他种类为空 |
| 43 | 助理把读到的系统通知存成证据：新表 `assistant_evidence`（和索引 `assistant_evidence_delivered`）、`assistant_notice_cursors`、`assistant_gaps`；通知信息源的 `apps` 从 bundle id 的列表改成每个应用一档 `[{app, tier, since}]`，原来勾上的都成 `collect`（只收集，不会被主动判断），`since` 是升级的时刻。以前收进来的 Janus 自己的通知条目删掉。见[读通知](../domains/20261206-steward_sources.md#reading_notifications) |
| 44 | 助理接微信：`assistant_messages` 加 `via`（已有的为 `app`），新表 `assistant_weixin`（连着的 ClawBot，最多一行）、`assistant_weixin_seen`（收过的微信消息，防重放）和 `assistant_weixin_replies`（每条微信消息的回答发回去没有）。见 [ADR：个人助理接入微信](../decisions/20261203-steward_weixin.md) |
| 45 | 助理会主动判断：新表 `assistant_grant`（一行，从 0 开始）、`assistant_events`（和索引 `assistant_events_created`）、`assistant_batches`、`assistant_batch_members`（和索引 `assistant_batch_members_event`）、`assistant_attempts`（和索引 `assistant_attempts_batch`）、`assistant_decisions`、`assistant_digests`、`assistant_digest_members`、`assistant_tells`；助理的设置加 `proactive`（`true`）、`quietFrom`（`22:00`）、`quietTo`（`08:00`）、`keyVersion`（空：升级前存的密钥没有版本）。通知的档位多了 `judge` 和 `judge_always`，已有的数据不变。见[主动判断](../domains/20261206-steward_judging.md#judging) |
| 46 | 系统通知去掉 `judge_always`（安静时段也判断）这一档：通知信息源 `apps` 里设成它的应用改成 `judge`，入档时刻 `since` 不变 |
| 47 | 助理能看图片：`assistant_messages` 加 `images`（随这句发的图片 `[{file, mimeType, size}]`，已有的为 `[]`），文件在 `data/assistant/images/<消息>/`，见 [ADR：个人助理看图片](../decisions/20261203-steward_images.md) |
| 48 | 每日简报可以同时发到微信：助理的设置加 `briefWeixin`（已有的为 `false`），新表 `assistant_weixin_briefs`（每份简报发到微信没有）。见 [ADR：每日简报同时发到微信](../decisions/20261203-steward_brief_weixin.md) |
| 49 | 助理把事交给团队：助理的设置加 `teams`（已有的为 `{}`，即所有工作区都不能派），新表 `assistant_delegations`（起草和派出的目标）和 `assistant_team_notes`（团队消息，每个 Run 的每条事件只记一次）；`runs.origin` 多一个值 `assistant`。见 [ADR：个人助理把用户的事交给团队](../decisions/20261204-steward_teams.md) |
| 50 | 对话可以直接和 Agent 聊、在用户的项目文件夹里做：对话的快照加 `chat`（`{with, dir}`），已有的对话都是 `{"with": "role", "dir": "own"}`。见 [ADR：对话可以直接用 Agent，在用户的项目文件夹里做](../decisions/20261204-chats_with_agents_in_folders.md) |
| 51 | Pi 的 API Key 改成和 Codex 一样的自定义 API（接口格式、Base URL、API Key、默认模型）：环境变量里只有一个 DeepSeek、Anthropic 或 OpenAI 的 Key 的换成对应的地址和格式，其余变量留在环境变量里。见 [ADR：Pi 的自定义 API](../decisions/20261204-pi_custom_api.md) |
| 52 | 助理的了解改写在 Wiki 的文件里：删掉 `assistant_memory` 和 `memory` 日志，不迁移；`assistant_todos` 换成 `assistant_follow_ups`（多 `team`、`page`、`run`，已有的为空），`todo` 日志改成 `follow_up`（`data` 的 `todo` 改成 `followUp`）；新表 `assistant_citations`、`assistant_suggestions`。见 [ADR：助理的 Wiki 和跟进](../decisions/20261205-steward_wiki.md) |
| 53 | 个人助理改名「管家」（Steward）：`assistant_*` 表和索引改名 `steward_*`，设置的种类和 id `assistant` 改成 `steward`、信息源的种类 `assistant_source` 改成 `steward_source`，它派出的任务（`runs.origin`、`dispatch_key` 的前缀 `assistant:`）和事件（`actor`、`origin.kind`）换成 `steward`；Janus home 里 `data/assistant`、`data/secrets/assistant`、`logs/assistant.log` 移到 `steward` 的名下，`cache/assistant` 删掉，sidecar 下次唤醒时重新安装。Wiki 里已有提交的作者邮箱不改（`assistant@janus.local` 之后算用户写的）。迁移按存储里当时的名字写（`Target::Config("assistant")`），不随今天的枚举改名 |
| 54 | 管家的 Wiki 按种类分文件夹：新表 `steward_wiki_marks`（管家改过、用户还没打开的页）；Janus home 里已有的 Wiki 先把用户没提交的改动提交，再按每页的 `kind` 行把页移进 `人/`、`组织/`、`项目/`、`主题/`（英文界面用 `People/` 等），`me` 改名「我」（英文 `Me`），去掉 `kind` 行，跟进和建议里的页名一起改；其他种类留在根目录。按管家的提交；`index.md` 在 Wiki 下一次提交时写。见[管家：Wiki](../domains/20261206-steward_wiki.md#wiki) |
| 55 | 整理间隔只留 15 分钟、30 分钟、1 小时、2 小时、4 小时（默认 30 分钟）：管家设置里原来的 `organizeMinutes` 换成最接近的一档，5、10 分钟成为 15 分钟，8 小时和每天成为 4 小时。见[管家：唤醒](../domains/20261202-steward.md#wakes) |
| 56 | 管家给你写的内容提的建议按页的路径记（同名的两页分得开）；每份简报记下当时收进了多少条，删掉每次收集的记录；记下整理读到了哪里（Wiki 已经写过的，从升级时接着读）；整理文件夹的记录记下当时的文件夹 |
| 57 | 管家不再整理文件夹：删掉 `steward_proposals` 表和日志里 `proposed`、`applied` 的行，信息源去掉 `organize`，见 [ADR：管家不再整理文件夹](../decisions/20261206-steward_no_folder_changes.md) |
| 58 | 跟进加 `closed_why`（管家关掉它的依据），已有的为空（开着的，或用户自己勾掉的）；见[管家：跟进](../domains/20261206-steward_teams.md#follow_ups) |
| 59 | 管家能连 GitHub、Gmail、Notion 和你自己的远程 MCP：信息源记下连接器（已有的都没有），条目记下原文链接（已有的为空），回答记下查了哪些连接器（已有的为空），新增一张表记下连接器跳过的内容；设置加上「永远不读」（内置的都开着，没有自己加的）和「管家认得的你」（空） |
| 60 | Gmail 改用邮箱和应用专用密码（IMAP）读，GitHub 改在浏览器里授权：已连的这两种换成新的登录方式，旧的令牌和 Google 客户端从登录文件删掉，要重新登录一次 |
| 61 | 管家不读短信、通讯录和照片：以前从「信息」「通讯录」「照片」的通知收进来的条目删掉，证据的内容清空，系统通知信息源里这几个应用的档去掉 |
| 62 | 管家的系统通知：数据版本 42 以行号为键收的条目，按通知中心的数据库改用现在的键（行号、送达时间和应用都对上的才改，条目的 id 不变）；数据库打不开或对不上的留着，30 天后照常删掉。见[管家：读通知](../domains/20261206-steward_sources.md#reading_notifications) |
| 63 | 删掉管家只写不读的列：`steward_decisions` 的 `grp`、`why`、`note`，`steward_evidence` 的 `observed_at`；行都留着 |
| 64 | 管家设置里的时刻（`briefAt`、`quietFrom`、`quietTo`）从 `HH:MM` 文字改存一天中的第几分钟；空的简报时间改成 `null`，认不出的文字取默认值（08:30、22:00、08:00） |
| 65 | 管家在密钥有版本之前存的模型密钥补上版本：Janus home 里的 `key.json` 和管家设置的 `keyVersion` 写同一个新版本；文件读不懂的不动，用户重新填一次。之后版本为空的密钥不再使用 |
| 66 | 管家的信息源只存用户起的名字：存成默认名的（「Agent 会话」「系统通知」和英文的，文件夹自己的名字，预设连接器的服务名）清空，由视图按界面语言写 |
| 67 | 管家发到微信的结果并成一个发件箱 `steward_weixin_outbox`（`message`、`kind`：`answer`、`brief`、`team`，`reply`、`outcome`、`at`）：`steward_weixin_replies`、`steward_weixin_briefs` 的行和团队消息的 `weixin`、`weixin_at` 列搬进去，旧表和旧列删掉；团队消息没有结果时刻的取消息的时刻 |
| 68 | Agent 的记录去掉 `kind`：它总和 `base` 一样（Agent 的类型就是它的基础运行时），读到的 Agent 上的 `kind` 由 `base` 得出。见 [Agent 类型](../domains/20261031-agents_and_employees.md#providers) |
| 69 | 管家的日志按种类读成各自的结构，读不成的是错误：改名「管家」之前以助理身份（`assistant@janus.local`）写进 Wiki 的行记成用户写的（和 Wiki 里这些提交一样），种类已经没有、`data` 不是 JSON 或缺了该种类的字段的行删掉。见[管家：存储](../domains/20261206-steward_storage.md#storage) |
| 70 | 微信回答写好、还没发出单独记为 `sending`：`steward_weixin_outbox` 里 `answer` 已有 `reply`、仍为 `pending` 的行改成 `sending`，服务启动时在 24 小时内补发，过了记为 `interrupted`。见[管家：微信](../domains/20261206-steward_wechat.md#wechat) |
| 71 | 管家去掉「永远不读」：设置去掉 `neverOff`、`never`，`steward_skipped` 里原因是 `never` 的行删掉。见 [ADR：管家去掉「永远不读」](../decisions/20261207-steward_no_never_read.md) |
| 72 | 管家按用户的允许整理文件夹：新建 `steward_tidy_plans`（整理方案），文件夹信息源加 `tidy`，已有的为 `off`（不整理）。见 [ADR：管家按用户的允许整理文件夹](../decisions/20261207-steward_tidies_folders.md) |
| 73 | 管家的 Wiki 能同步到用户自己的 Git 仓库：管家的设置加上 `wikiRemote`，已有的为空（不同步）。见 [ADR：管家的 Wiki 同步到用户自己的 Git 仓库](../decisions/20261207-wiki_git_remote.md) |
| 74 | 管家的对话不再按天截断：新建 `steward_context`（对话的起点 `since` 和摘要），已有的对话从还在的最早一句开始，没有对话的从升级时开始，都还没有摘要。见 [ADR：管家的对话是一个常驻的 Agent](../decisions/20261208-steward_conversation_context.md) |
| 75 | 管家分前台和后台：删掉主动判断用的表（`steward_grant`、`steward_events`、`steward_batches`、`steward_batch_members`、`steward_attempts`、`steward_decisions`、`steward_tells`、`steward_digests`、`steward_digest_members`）和通知的证据、缺口（`steward_evidence`、`steward_gaps`），对话里的 `tell`、`digest` 消息和日志里的 `judged`、`digest` 行删掉，`inspected` 改名 `reviewed`；设置去掉 `proactive`、`quietFrom`、`quietTo`，团队的 `auto` 改成 `ask`；通知信息源的 `apps` 改成收集的应用名的列表（原来 `off` 的去掉）；连接器去掉 `reads`、`titlesOnly`、`both`，外部账号按界面语言填上预设原来的说法作为 `want`；`steward_skipped` 换成 `steward_skips`（旧记录不留）；`steward_items` 加 `summary`（空），`steward_follow_ups` 加 `reminded_due`（已过截止时间的算提醒过），`steward_delegations` 去掉 `why`，`steward_notice_cursors` 去掉 `high_rec`。见 [ADR：管家去掉主动判断](../decisions/20261208-steward_no_judging.md)、[ADR：管家派活只起草](../decisions/20261208-steward_drafts_only.md)、[ADR：管家的前台、后台和收集的 Agent](../decisions/20261208-steward_lanes_and_collector.md) |
| 76 | `run.failed` 分开存原因（`data.reason`：`session_ended`、`not_started`、`failed`），由各端按自己的语言写；已有的按它写下的文字补上原因，没存出错原因的从文字里取出 `data.error` |
| 77 | 每次尝试留下的报告和 diff 改叫「输出」：`artifacts` 表改名 `outputs`，事件 `artifact.created` 改为 `output.created`，每个 Run 的 `artifacts/` 目录改名 `outputs/`，表和这个 Run 的事件里记在它下面的路径跟着改（`artifacts_become_outputs`）。Artifacts 这个名字留给 Agent 发布的网页 |
| 78 | 协作者写到看板上的消息不再有「阻塞」（`board.posted` 的 `kind` 只剩 `progress` 和 `note`），要等决定的用 `janus.ask`；已有的 `blocker` 改为 `note` |
| 79 | 交付的每条证据把所属子任务写进 `task` 字段，`text` 只留证据本身；已有交付里以「任务 id：」开头的证据把 id 移进字段，没有 id 的保持原样（`delivery_evidence_names_its_task`） |
| 80 | 每个完成的独立验证都在 `task.succeeded` 里记下 `verdict`，应用只读它；2026-11-18 之前没记的，按当时的规则补上：结论前最后一版验收标准（`orchestration.accepted`，返工的 `task.reopened` 改过的以它为准）里有没达到的检查、或检查少于标准时为 `rejected`，否则为 `approved`（`verifications_record_their_verdict`） |
| 81 | Run 快照里的成员从 `config.team` 改名 `config.members`，和词汇表、代码里的「成员」一致（`snapshot_members_are_members`） |
| 82 | 工作区成员的分身数从 `slots` 改名 `clones`，和界面上的「分身」一致；工作区和 Run 快照里的工作区（`config.workspace.members`）一起改（`workspace_members_have_clones`） |
| 83 | 管家读系统通知的游标表从 `steward_notice_cursors` 改名 `steward_notification_cursors`，和信息源的名字 `notifications` 一致，行不变（`notification_cursors_are_named_so`）。见[读通知](../domains/20261206-steward_sources.md#reading_notifications) |
| 84 | 团队记忆的整理从 `dream` 改叫 `consolidation`，和界面上的「整理」（Consolidate）、路由和事件一致：`runs.kind` 和宣布它的 `run.created` 里的 `kind` 改为 `consolidation`；收件箱里推迟或忽略过的条目，键 `<run>/dream`、`<run>/dream_failed` 改为 `<run>/consolidated`、`<run>/consolidation_failed`；`data/`、`work/`、`logs/` 下的 `dreams/` 改名 `consolidations/`（新目录已经存在时逐个移进去），会话日志 `dream.log` 改名 `consolidation.log`，这些 Run 记下的路径跟着改（`dreams_become_consolidations`）。见[团队记忆：整理](../domains/20261123-team_memory.md#consolidation) |
| 85 | 工作区的共享资料从 `brief` 改名 `sharedContext`，和界面上的「共享资料」（Shared Context）一致，不再和管家的简报同名：工作区和 Run 快照里的工作区（`config.workspace`）一起改；负责人用 `remember` 建议写进共享资料的一行（`memory.saved` 的 `data.brief`）改为 `data.sharedContext`，交付列出的这些建议（`run.delivered` 的 `briefSuggestions`）改为 `sharedContextSuggestions`（`workspaces_have_shared_context`）。见[工作区共享资料](../domains/20261031-agents_and_employees.md#team_shared_context) |
| 86 | 数字员工从 `role` 改叫 `employee`，和界面上的「数字员工」（Digital Employee）一致：`configs.kind` 的 `role` 改为 `employee`；工作区和 Run 快照里的工作区（`config.workspace.members`）的成员 `{role}` 改为 `{employee}`；Run 快照成员的 `role_id`、`role_prompt` 改为 `employee_id`、`employee_prompt`；对话的 `config.chat.with` 和宣布它的 `run.created` 里的 `role` 改为 `employee`，单成员 Run 的 `run.created` 的 `data.role` 改为 `data.employee`；对话提议数字员工的事件 `roles.proposed`、`roles.created`、`roles.declined` 改为 `employees.*`，`employees.created` 的 `data.roles` 改为 `data.employees`；Janus home 里的 `data/roles/` 改名 `data/employees/`，新位置已有的条目保留（`roles_become_employees`） |
| 87 | 工作目录从 `workspace` 改叫 `workdir`，和词汇表的「工作目录」一致，把 `workspace` 让给团队：`attempts` 表的 `workspace` 列改名 `workdir`；`attempt.started` 和目标 Run 的 `run.created` 里描述工作目录的中文一行（`data.workspace`）删掉，它们能由同一事件的 `path`、`worktree` 和 `baseRef` 推出，界面按语言自己写；`run.queued` 里的团队不变（`workdirs_are_workdirs`） |
| 88 | 工作区在代码和存储里从 `workspace` 改叫 `team`，和界面上的「团队」（Team）一致：`configs.kind` 的 `workspace` 改为 `team`；值班的 `workspace`、Run 快照的 `config.workspace` 改为 `team`，按它去重派发 key 的唯一索引 `runs_dispatch_key` 改读 `$.team.id`；`memories`、`memory_revisions`、`steward_delegations` 的 `workspace` 列改名 `team`，索引 `memories_workspace`、`memory_revisions_workspace` 改为 `memories_team`、`memory_revisions_team`；`run.queued` 的 `data.workspace` 改为 `data.team`；已经是新名字的不变（`workspaces_become_teams`） |
| 89 | Run 里的成员在代码和存储里从 `agent` 改叫 `member`，把 `agent` 让给界面上的「Agent」：`attempts` 表的 `agent` 列改名 `member`，`events` 表的 `to_agent` 列改名 `to_member`；成员会话的状态事件 `agent.status` 改为 `member.status`；`orchestration.accepted` 里各子任务的 `agent`、`task.assigned`、`approval.requested` 和 `input.requested` 的 `data.agent` 改为 `member`，`context.handoff` 的 `data.fromAgent` 改为 `data.fromMember`；已经是新名字的不变（`agents_become_members`） |
| 90 | Agent 在代码和存储里从 `connection` 改叫 `agent`，和界面上的「Agent」一致：设置对象的种类 `connection` 改为 `agent`；数字员工绑定的 `connection` 改名 `agent`；Run 快照成员的 `connection`、`connection_name` 改名 `agent`、`agent_name`。新名字已经存在的不动 |
| 91 | 子任务在代码和存储里从 `task` 改叫 `subtask`，和界面上的「子任务」（Subtask）一致，把「任务」留给 Run：`attempts`、`events`、`outputs`、`verifications` 表的 `task` 列改名 `subtask`；子任务的事件 `task.*` 改为 `subtask.*`；`orchestration.accepted`、`task.ready` 和 `run.recovered` 的 `data.tasks` 改名 `subtasks`；`run.delivered` 里风险、证据、验收记录和其中独立验证的 `task` 改名 `subtask`；看板工具调用记下的参数（`tool.started`、`tool.completed` 的 `data.args`）里 `task`、`tasks` 改名 `subtask`、`subtasks`，`orchestrate` 每个子任务的 `assignee` 改名 `member`。新名字已经存在的不动（`tasks_become_subtasks`） |
| 92 | Agent 的类型和运行组件在代码和存储里按界面改名：Agent 的 `base` 改名 `kind`，`bin`（Agent 自己 CLI 的路径，界面上的「命令路径」）改名 `commandPath`；配置检查的状态 `untested`、`testing` 改为 `unchecked`、`checking`，`testStartedAt` 改名 `checkStartedAt`，检查记下的步骤「运行时」改为「启动命令」；Run 快照成员的键改为驼峰写法：`agent_name`、`employee_prompt` 改名 `agentName`、`employeePrompt`，`employee_id` 改名 `employee`，`runtime`（Agent 的类型）改名 `kind`；`attempts` 表的 `runtime` 列（存的是 Agent 的 id）改名 `agent`；`attempt.started` 的 `data.runtime`（Agent 的名字）改名 `agentName`，`data.path` 改名 `workdir`；Janus home 的 `cache/adapters/`、`logs/adapters/` 移到 `cache/runtimes/`、`logs/runtimes/`，版本目录里的 `.janus-adapter.json` 改名 `.janus-runtime.json`，Agent 的检查日志 `logs/agents/<id>/test.log` 改名 `check.log`（`agents_use_the_screens_words`、`members_and_attempts_name_their_agent`、`runtimes_and_checks_take_their_names`）。旧名字的值改记在新名字下，目录和文件已经搬过的不动 |
| 93 | 管家的表、值和设置在代码和存储里改用界面上的名字：微信从 `weixin` 改叫 `wechat`（`steward_weixin`、`steward_weixin_seen`、`steward_weixin_outbox` 表和发件箱的索引改名，对话和派活记下的 `via` 的 `weixin` 改为 `wechat`，管家设置的 `briefWeixin` 改名 `briefWechat`，Janus home 里的 `data/secrets/steward/weixin.json` 改名 `wechat.json`）；派活的 `steward_delegations` 表改名 `steward_dispatches`，操作记录里的 `delegated` 改为 `dispatched`，它和 `drafted` 带的 `delegation` 改名 `dispatch`；日志 `steward_log` 改名操作记录 `steward_activity`（索引 `steward_log_at` 改名 `steward_activity_at`）；团队消息的 `steward_team_notes` 改名 `steward_team_messages`；对话的 `steward_context` 改名 `steward_conversation`；夜里回看的 `reviewed` 改为 `revisited`；采纳的建议 `accepted` 改为 `adopted`；Agent 会话信息源读的 `janus` 里 `teams` 改为 `runs`（Janus 任务），它收进的条目的键 `janus:teams:` 改为 `janus:runs:`，标题和正文开头的「Janus 团队」「Janus teams」改为「Janus 任务」「Janus runs」；派活、跟进和团队消息里指向 Run 的 `run` 列改名 `run_id`（`steward_delegations_run` 索引改名 `steward_dispatches_run_id`）。新名字已经存在的不动（`names_follow_the_screens`、`wechat_token_file`） |
| 94 | Run 的事件、状态和其中的取值改用界面上的名字：用户验收的 `risk.accepted` 改为 `run.accepted`；成员说的话、思考和计划 `agent.message`、`agent.thought`、`agent.plan` 改为 `member.message`、`member.thought`、`member.plan`；接管和交还的 `control.taken`、`control.released` 改为 `session.taken_over`、`session.handed_back`，`commands` 表记下的操作 `takeover`、`release` 改为 `takeOver`、`handBack`；Run 的状态 `planning` 改为 `starting`（`runs.status` 和 `run.recovered` 的 `data.phase`）；`member.status` 的 `waiting_approval` 改为 `waiting_for_approval`；改完值后，`member.status` 和 `run.recovered` 里存成员状态、Run 状态的 `data.phase` 改名 `data.status`；`run.delivered` 的 `merge.state` 的 `inPlace` 改为 `in_place`；`session.prompt` 里协作说明的 `channel` 从 `system` 改为 `collaboration`；负责人给每个子任务写的内容改叫 `description`：`orchestration.accepted` 各子任务的 `desc`，`subtask.reopened`、`orchestration.rejected` 的 `submitted`，以及 `orchestrate`、`retry` 调用记下的参数（`tool.started`、`tool.completed` 的 `data.args`）里的 `instructions`。新名字已经存在的不动（`events_follow_the_screens`） |
| 95 | Run 的记录、输出和目录按界面和词汇表命名：`runs` 表的 `cwd` 列改名 `workdir`（工作目录），`config` 列改名 `snapshot`（快照），按团队去重派发 key 的唯一索引 `runs_dispatch_key` 改读 `snapshot`，`run.created` 记下的 `cwd` 也改名 `workdir`；快照里的 `lang` 改名 `language`，`tokenLimit` 改名 `tokenReference`（Token 用量参考值）；子任务的改动和整个任务的改动这两种输出从 `git_diff`、`run_diff` 改为 `subtask_changes`、`run_changes`，`outputs` 表、`output.created` 和 `run.delivered` 的交付物一起改；Janus home 里 `data/`、`work/`、`logs/` 下目标 Run 的 `runs/` 改名 `goals/`，和 `chats/`、`loops/`、`consolidations/` 一样按种类命名，负责人继续对话的会话日志 `lead-chat.log` 改名 `lead-conversation.log`，记下的路径、worktree 在原仓库里的登记和 Claude Code 的项目跟着改；`config.toml` 的 `run_token_budget` 改名 `run_token_reference`。已经是新名字的不动（`run_records_named_as_shown`） |
| 96 | 设置里的功能在存储里和界面上的名字一致：设置种类 `lan_access` 改为 `phone_access`（手机访问），`library_item` 改为 `resource`（资源库的资源），`mcp_router` 改为 `code_mode`（代码模式）并把它的 `code` 改名 `enabled`；数字员工的 `desc`、`init`、`hires` 改名 `duty`、`initials`、`proposeEmployees`（`seed.desc` 改名 `seed.duty`），Run 快照成员的 `desc`、`init`、`hires` 改名 `duty`、`initials`、`proposeEmployees`，`employees.proposed` 和 `propose_employees` 调用参数里每位的 `desc`、`init` 改名 `duty`、`initials`；团队记忆的写入事件 `memory.saved` 改为 `memory.remembered`。新名字已经存在的不动 |
| 97 | 对话、值班的会话和整理团队记忆不再是 Run，而是 Solo（一名 Agent 单独做的事，见 [ADR](../decisions/20261210-solos_and_session_layer.md)）：它们从 `runs` 移到新表 `solos`（`goal` 在那里叫 `title`，索引 `solos_listed`），`runs` 只留目标、去掉 `kind` 列，`runs_listed` 改为 `(created_at, id)`；`events` 加 `owner` 列（`run` 或 `solo`），和 `commands` 一起不再引用 `runs`；值班设置里的 `run` 改名 `solo` |
| 98 | Run 和 Solo 共用的记录按记录命名：`events`、`commands` 指向所属 Run 或 Solo 的 `run_id` 列改名 `record_id`（主键跟着改），`memories`、`memory_revisions` 记下写它的 Run 或整理的 `run_id` 列也改名 `record_id`；只指向目标 Run 的 `attempts`、`outputs`、`verifications` 和管家表里的 `run_id` 不变 |

<a id="snapshots"></a>
## Run 快照

目标 Run 开始后（离开[派发队列](../domains/20261031-run_lifecycle.md#dispatch_queue)时）不再读取最新的设置对象。排队中的 Run 的 `runs.snapshot` 只有团队、`goalImages`、`language` 和 `tokenReference`，`runs.workdir` 是团队目录；开始时才写入下面的完整快照：

- 团队成员（数字员工、模型、会话控制项、权限摘要和资源）写入 `runs.snapshot.members`，团队（含[共享资料](../domains/20261031-agents_and_employees.md#team_shared_context)）写入 `runs.snapshot.team`。对话的快照只有一名成员（`members`）和 `chat`（和谁聊、在对话自己的目录还是用户的项目文件夹，见[对话](../domains/20261120-chats.md#chat_model)），没有团队。
- 成员的资源（`resources`）是整个资源库当时的完整记录，Skill 复制到成员的资源包 `data/goals/<run>/bundle/<member>/`（对话在 `data/chats/<run>/` 下），之后修改资源库不影响已有 Run，见 [Run 和会话怎样拿到资源](../domains/20261116-resource_library.md#delivery)。
- Git 仓库上的 Run 在自己的 worktree 中运行：`runs.workdir` 是 worktree 的路径，`runs.snapshot.worktree.repo` 是原仓库，`runs.snapshot.worktree.branch` 是开始时检出的分支（结果默认合并回这里；detached HEAD 时为 `null`，结果放到新分支 `janus/<run>`），没有 `worktree` 的 Run 直接在团队目录中运行（非 Git 目录，或者这个功能之前创建的 Run）。见[工作目录](../domains/20261206-run_workdir.md#workdir_model)。
- 随目标粘贴的图片保存在 `data/goals/<run>/attachments/`，路径列表写入 `runs.snapshot.goalImages`，从中断处继续时负责人说明里仍有这些图片，见[图片附件](../domains/20261031-run_lifecycle.md#attachments)。
- 怎样连上 Agent（启动命令、凭据、环境变量、运行组件版本）不进快照，属于 Agent 的设置：每次打开会话时按当前设置读取（`spec_for`），凭据也因此不会写进 `runs.snapshot`。快照冻结的是数字员工要求的东西。
- MCP 服务器的快照只有名称、命令、地址和 `envKeys` / `headerKeys`；值在会话启动时从 `data/secrets/library/` 读取，直接放进会话参数，所以 `runs.snapshot` 和事件中没有值。

恢复 Run 时，团队从 `runs.snapshot` 重建，子任务状态从事件日志重建，见 [Run 生命周期](../domains/20261031-run_lifecycle.md#recovery)。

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
