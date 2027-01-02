# 管家的信息源

信息源是用户给管家看的地方：文件夹、Agent 会话、系统通知、本机的日历一类应用，和连接的外部账号。读到的每件事存成一个条目，归纳时变成跟进和 Wiki（见[管家：前台和后台](20261202-steward.md#wakes)）。为什么只读这些、为什么这样连，见[决策：管家能看什么、能做什么](../decisions/20261223-steward_scope.md)；凭据和回调的边界见[安全边界：管家](../operations/20261206-security_steward.md)。

<a id="sources"></a>
## 怎样收集

| 信息源 | 谁读 | 多久一次 |
| --- | --- | --- |
| 系统通知 | 写死的规则 | 每分钟 |
| 文件夹、Agent 会话 | 写死的规则 | 每 15 分钟 |
| 日历、提醒事项、备忘录 | 写死的规则 | 按应用写死 |
| GitHub、Gmail、Notion、用户自己的服务器 | 收集的 Agent，每次调用模型 | 用户在卡片上选 |

- **没有同意就不收。** 每种收集开始前都核对（[`sources/mod.rs`](../../backend/crates/janus-steward/src/sources/mod.rs)）。归纳之前、用户点「现在收一遍」时，全部收一次。
- **一个信息源同一时间只有一次收集。** 本机信息源改设置也排在同一把锁后面，所以刚关掉的目录不会被正在进行的收集写回来。
- **会话的条目只有用户说的话**，归纳只看条目；整个会话[另外存下](#whole_sessions)。Janus 自己的对话和任务从 Janus 的记录读，不读 Agent 的会话文件，那里是 Janus 写给 Agent 的说明。
- 每个条目记着来自信息源的哪一处（[`Place`](../../backend/crates/janus-steward/src/store/mod.rs)），不再读的目录按它删；删除信息源时，条目、跳过的记录、收拾方案和登录一起删。
- **用户删掉 Janus 的对话、任务或项目，从它收的条目一起删**，和删除一个存下的会话走同一个函数（[`drop_session_items`](../../backend/crates/janus-steward/src/sessions/mod.rs)）。收集途中删的不会写回来；后台归纳手里有它时，这一次不再改 Wiki 和跟进，剩下的去掉它重新归纳；正在写的草稿用到它时，草稿不收，去掉它重写（[`Wake::lost`](../../backend/crates/janus-steward/src/agent/tools.rs)）。
- 已经写成的 Wiki、跟进、草稿和简报不跟着条目删。引用另存了标题、原话和一份正文，条目没了，出处照样显示，删除管家的全部数据时才清掉（[`Citation`](../../backend/crates/janus-steward/src/store/wiki.rs)）。
- 会话、系统通知和每个本机应用只能各有一个信息源，两个会把同一件事收两遍。

<a id="whole_sessions"></a>
## 存下的会话

「Agent 会话」选中的会话整个存下来，包括 Agent 的回答、工具调用和失败的结果，用户问起以前的事时由管家的对话来查（[`sessions/mod.rs`](../../backend/crates/janus-steward/src/sessions/mod.rs)）。为什么这样，见[决策](../decisions/20261223-steward_scope.md#whole_sessions)；密钥不遮这类风险见[安全边界](../operations/20261206-security_steward.md#steward_sessions)。

- **单独一个数据库，自己的版本**（[`STEPS`](../../backend/crates/janus-steward/src/sessions/db.rs)），不进 `janus.db`，升级前的备份才不会多复制一份。改了分词规则，这里也要加一步重建索引。
- **从上次读到的地方接着读。** 一段内容和读到的位置一起写下，中断后不漏也不重。文件被改写或截短就从头重读，文件没了就留着已经存下的。
- **写入前重新核对**同意、开关和目录，和撤回同意用同一把锁，所以正在读的那一段不会写回来。Janus 的对话或任务在读的途中被删也一样。
- **升级前就同意的用户，先说一次再开始读。** 他们同意时只读用户自己的话，所以由 Janus [写进管家的对话](20261202-steward.md#follow_up_due)，写下之前什么都不读，信息源暂停着就等恢复（[`Steward::tell_sessions_kept`](../../backend/crates/janus-steward/src/sessions/mod.rs)）。现在才同意的，同意之前的说明已经写了。
- 一次只读一个会话，每读一段歇一样久，第一次读几千个会话也不占满机器。
- **只存用得上的。** 思考、成功调用的返回和程序写的摘要只记下在哪，要看时从原来的会话重读；系统提示、Skill 全文和 Janus 写给 Agent 的说明不存。每条写明是谁的（[`EntryKind`](../../backend/crates/janus-agents/src/session_records.rs)），分级归纳以后也靠它。
- **用户删掉的会话留一个记号**，不再读回来，它的条目也不再收；Agent 自己的文件不动。

<a id="notifications"></a>
## 系统通知

只读地打开通知中心的数据库，要用户给 Janus 完整磁盘访问（[`notifications.rs`](../../backend/crates/janus-steward/src/sources/notifications.rs)）。

- **默认一个应用都不读**，用户逐个勾选；一个都没勾时不打开数据库。
- **没勾的应用，内容在查询里就不取**，只取行号和时间用来往后读。
- **「信息」「通讯录」「照片」永远不读**：不出现在列表里，写进设置会被拒绝，读的时候再拦一次。Janus 自己的通知也不读，否则管家的提醒会作为新的事回到它那里。
- 收过的通知保留 30 天，信息源关着、同意撤回了也照样到期删除。
- macOS 只留很少的通知，应用还会原地改写它们，所以从上次的位置往后读之外，每次再重读最近半小时（[`notification_items.rs`](../../backend/crates/janus-steward/src/sources/notification_items.rs)）。

<a id="connectors"></a>
## 连接的账号

GitHub、Notion 和用户自己加的是远程 MCP 服务器，Gmail 走 IMAP（[`Connector`](../../backend/crates/janus-steward/src/connectors/mod.rs)）。用户自己加的默认只在回答时查，选了「也收」才收集。

- **只有只读的工具能用。** 连接时服务器没标 `readOnlyHint` 的不能打开；收集和回答时由代码核对工具在不在允许的名单里，不看提示词怎么说（[`ToolInfo`](../../backend/crates/janus-steward/src/connectors/mod.rs)）。Gmail 的两个工具是 Janus 自己写的，用只读的方式打开邮箱，不改已读标记（[`mail.rs`](../../backend/crates/janus-steward/src/connectors/mail.rs)）。
- **怎样和服务器说 MCP** 在连接时判断，和这个账号存在一起，对不上时在使用中改写，见[新旧两种服务器](20261116-resource_library.md#mcp_eras)。
- **地址要 HTTPS**，只有本机回环地址能用 HTTP（[`check_server_url`](../../backend/crates/janus-steward/src/connectors/mod.rs)）。
- **凭据只在登录文件里**：`data/secrets/steward/sources/<id>.json`，不进数据库、日志和接口的返回值；OAuth 的访问令牌由 rmcp 保存和刷新（[`oauth.rs`](../../backend/crates/janus-steward/src/connectors/oauth.rs)）。
- **OAuth 的回调只在本机监听上**，`state` 由 Janus 给出，10 分钟内有效，只能用一次。
- 登录到完成只在内存里进行，连上服务器之后才能保存（[`Stage`](../../backend/crates/janus-steward/src/connectors/flow.rs)）。
- 有没有登录只看登录文件，不另存；没登录的不收集。退出登录留着条目，服务那边的授权由用户自己撤销。

<a id="collect"></a>
## 收集的 Agent

同一分钟到期的账号一起交给一个 Agent（[`collect.rs`](../../backend/crates/janus-steward/src/connectors/collect.rs)）。用户用一段话写「想收什么」，查什么、收哪些由它对照着判断。

- 它只有三个工具：调用账号的只读工具、收下一条、跳过一条。碰不到 Wiki、跟进和项目。
- **不能编造条目。** 编号要是这一轮工具返回里一个完整的值，链接要原样、完整地出现在返回里，对不上的不存（[`proof.rs`](../../backend/crates/janus-steward/src/connectors/proof.rs)）；GitHub 的通知只给接口地址，由 Janus 换成网页地址（按编号给的发布换成仓库的发布页），换不出就不存（[`github.rs`](../../backend/crates/janus-steward/src/connectors/github.rs)）；正文由 Janus 从返回里取。标题、摘要和时间是 Agent 写的。
- **跳过的要写原因**，在卡片上留 7 天，用户点「以后收这类」就补进「想收什么」。
- 连接时的预览真的跑一遍，会调用模型，什么都不存。
- 间隔从上一次收集算，记在操作记录里，重启不会全部重收；错过和没收成的只[补一次](20261222-on_its_own.md#made_up_once)。

<a id="apple_apps"></a>
## 日历、提醒事项和备忘录

服务运行打包在应用里的 `janus-apple`，由它向 macOS 要授权并读取（[`JanusApple/main.swift`](../../frontend/macos/Sources/JanusApple/main.swift)），读什么写在 [`apple.rs`](../../backend/crates/janus-steward/src/connectors/apple.rs) 开头。

- 只在用户点「允许访问」时弹出系统的询问，之后只读已经允许的，不改任何东西。
- 不收：拒绝了的邀请，订阅的日历，加了密码的备忘录，「最近删除」里的备忘录。
- 日历的参加人只记人数和组织者的名字，不去通讯录查是谁。

<a id="tidy"></a>
## 收拾文件夹

文件夹默认只读。用户在卡片上选了每天或每周，归纳时才顺带看一次，提一份方案（[`tidy/mod.rs`](../../backend/crates/janus-steward/src/tidy/mod.rs)）。

- **用户在应用里执行之前，什么都不动**；用户可以去掉其中几项。聊天应用里不能执行。
- **只有三种改动**：新建文件夹、移动或改名、移到废纸篓。不覆盖，不永久删除，不出这个文件夹，经过符号链接出去也不行（[`ops.rs`](../../backend/crates/janus-steward/src/tidy/ops.rs)）。
- 最近 7 天改过的不移到废纸篓。
- **执行每一项之前按现在的样子再查一遍**，提方案之后变了的跳过并说明原因。
- 操作记录在动第一项之前写下，每做一项更新一次，所以中途退出也能撤销做过的。放不回去的留在原处，写明原因。
- 同一个文件夹的新方案取代还没处理的旧方案。

<a id="privacy"></a>
## 管家认得的你

各账号认出的名字和地址，加上用户在「设置 › 管家」里自己填的，写进提示词，让管家知道哪些话是在说用户（[`Steward::steward_me`](../../backend/crates/janus-steward/src/connectors/mod.rs)）。
