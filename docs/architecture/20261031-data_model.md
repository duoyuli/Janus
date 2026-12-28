# 数据模型与存储

Janus 存哪几类数据、谁说了算，以及改了存储的数据怎样升级。目录怎样分类、新文件放哪见[部署方案](../operations/20261031-deployment.md#layout)，事件的约定见[事件](../interfaces/20261031-events.md)，为什么这样见[决策：数据存在哪、状态从哪来](../decisions/20261223-data_and_state.md)。

<a id="locations"></a>
## 有哪几类数据

| 数据 | 在哪 | 规则 |
| --- | --- | --- |
| 发生过的事 | `events` 表 | 唯一的事实来源，只追加（[`RecordsDb`](../../backend/crates/janus-kernel/src/records/mod.rs)） |
| 一条记录的索引 | `runs`（任务）、`solos`（对话、值班、整理） | 列表和调度要查的列，和事件不一致时以事件为准 |
| 一条记录开始时的样子 | 它的 `snapshot` 列 | 开始后不再读最新的设置（[`RecordSnapshot`](../../backend/crates/janus-session/src/snapshot.rs)） |
| 用户的设置 | `configs` 表，一行一个 JSON 对象 | 种类是 [`ConfigKind`](../../backend/crates/janus-store/src/lib.rs)，读不出来是错误，不悄悄当成没设过；没有它也能继续的地方才用默认值，并写日志 |
| 各功能自己的 | 各自的表（记忆、管家的条目和跟进这些） | 查询写在所属的包里，不放进 `janus-store` |
| 管家存下的会话 | `data/steward/sessions.db`，另一个数据库 | 有自己的版本，不随 `janus.db` 备份和升级（[`STEPS`](../../backend/crates/janus-steward/src/sessions/db.rs)）；除了用户删掉的记号，都能从原来的会话重读 |
| 凭据 | `data/secrets/` 下的文件 | 不进数据库、快照和事件，那里只记变量名 |
| 大的内容 | `data/` 下按对象的 id 分的目录 | 图片、输出、Artifact、Skill；数据库只记路径 |

当前的全部表和列在 [`schema.sql`](../../backend/testdata/schema.sql)，路径都从 [`Layout`](../../backend/crates/janus-base/src/layout/mod.rs) 取。

<a id="constraints"></a>
## 必须守住的约束

- **先写事件，再广播。** 状态要能从事件重新推出来，只存在内存里的，重启后就没有了。
- **一个 Janus home 只有一个服务**，由 [`lock_home`](../../backend/src/start.rs) 的锁保证，所以数据库里不记谁在驱动哪条记录。
- **两张表的 id 不重复**，事件用 `owner` 列写明属于任务还是 Solo，不从 id 的形状猜。
- **查一条记录属于哪个项目只有一种写法**（[`PROJECT_OF`](../../backend/crates/janus-kernel/src/records/mod.rs)）。索引建在这个表达式上，换一种写法就会扫整张表。
- **删除对象就是删掉它名下的一切**：表里的行、[`RecordDirs`](../../backend/crates/janus-base/src/layout/mod.rs) 列出的目录，还有 Agent 自己存下的会话记录。从 [`Holding::delete_record`](../../backend/crates/janus-holding/src/delete.rs) 看起。用户的项目文件夹不动。

<a id="snapshots"></a>
## 快照

- 记录开始时把项目、成员、模型、权限摘要和资源固定下来，Skill 整份复制，之后改设置不影响它。会改成员的只有三处：任务换人（离开的人仍留在名单里）、额度用完换 Agent，以及[值班](../domains/20261121-loops.md#watcher_settings)每次打开会话时跟上员工现在的设置。
- **怎样连上 Agent 不进快照**：启动命令、环境变量、凭据和运行组件的版本，每次打开会话时按当前设置读。凭据因此不会写进去，用户修好登录后，旧任务也能接着做。
- 排队的任务还没有成员，要到开始时才拍；没有 `members` 就是还没准备好，重启后重新排队。

<a id="migrations"></a>
## 数据升级

`janus.db` 有一个数据版本。改了存储的数据，就在 [`MIGRATIONS`](../../backend/crates/janus-migrations/src/lib.rs) 末尾加一条迁移，服务启动时自动执行缺的那些（[`upgrade`](../../backend/crates/janus-migrations/src/lib.rs)）：先备份，每条一个事务，失败就回滚、服务不启动。

- **读取的代码只认最新的结构。** 旧数据的默认值由迁移写进去，不在读取时兼容，也不靠 `#[serde(default)]` 补。它只用在本来就可以没有的字段上，例如快照里排队时还没有的成员。
- **迁移写完就是历史。** 它做的事以后不能变，所以旧格式和旧规则抄进它自己的文件（在 [`steps/mod.rs`](../../backend/crates/janus-migrations/src/steps/mod.rs) 旁边），不调用业务代码。例外列在架构测试里。
- **一行读不出来的数据不能让升级失败**，否则整个 Janus 都打不开：原样留下，写进日志。
- **事件里记的经过不增不减**，只跟着改名：文件搬了家、类型或字段换了名字。不改的话，读取代码又要认识旧名字。
- **搬文件用 [`Relocation`](../../backend/crates/janus-migrations/src/relocate/mod.rs)**：它把数据库和 Agent 自己写下的旧路径一起改掉，否则接着旧会话时，Agent 记得的路径都不存在。
- 默认值变了、但要让没设过的老用户保持原样时，用 `Existing`，新库不执行。

漏写迁移多半由测试拦下：表和设置的结构（登记在 [`SHAPES`](../../backend/crates/janus-store/src/shape.rs)，有自己类型的设置是 [`typed_samples`](../../backend/src/app/data_shape.rs) 里的样本）记在 [`data_shape.json`](../../backend/testdata/data_shape.json)，它变了而数据版本没变，测试就失败。**快照不在里面**：成员和数字员工的历史版本只在升级旧数据的测试里核对，给数字员工加字段时旧版本也要迁移（[`problems`](../../backend/src/app/data_shape.rs)），快照的其他字段漏了迁移，没有测试会提醒，要自己记得加。加完迁移运行 `just data-shape` 重写它和新库的建表语句；`janus migrate --dry-run` 在副本上预览升级会改什么。

退回旧版本要先恢复 `backups/` 里升级前的那一份：旧的 Janus 不打开更新的数据。
