# ADR：编排器的模块按功能分，各层只朝下引用

- 状态：已采纳（accepted），记录于 2026-12-11；第 4 条部分被取代（superseded）：各部分分成包以后，分层由包的依赖和编译器守住，架构测试只检查 `janus-solos` 包里的分层，见 [ADR：后端分成 workspace 的各层](20261220-workspace_layers.md)。补充 [ADR：Run 只做团队编排，对话、值班和整理是 Solo，两者共用会话层](20261210-solos_and_session_layer.md)：那份 ADR 定下的会话层、Run 和 Solo 的分层不变，本文把分层扩大到整个编排器。
- 相关文档：[模块与启动顺序](../architecture/20261116-modules.md#modules)、[由测试守住的规则](../architecture/20261116-modules.md#enforced_rules)、[数据升级](20261118-data_migrations.md)。

## 背景

2026-12-11 从功能出发理了一遍编排器。用户看到的功能是三块加设置：对话、团队（任务、值班、团队记忆）、管家，以及收件箱、资源库和各项设置。功能下面有一层共用的引擎：ACP 连接、会话层、记录和事件日志、视图、用户的操作、Run 和 Solo 交汇的地方。

对着源码量了模块之间的引用（`crate::` 路径和 `App` 方法的调用，测试代码不算，`app/`、`api/`、`cli/` 和 `main.rs` 不算）：

- 目录大体按技术分，不按功能分。`agent/` 里有两样东西：Agent 本身（类型、登录、检查、运行组件、沙箱），和跑 Agent 的引擎（`session`、`record`、`view`、`action`、`solo`、`holding`）；团队的目标任务（`agent/run`）也在这下面。
- `setup/` 是杂物箱：替 `agent` 转出的名字、`check_id` 这类工具函数、测试用的辅助、语言和时区、能否开工和设置页的文字都在里面。语言和时区几乎每个模块都读（管家一处就调用 84 次），于是 `setup` 和 `agent`、`employee`、`library`、`team` 互相引用。
- `store/` 认识领域的类型：`data_shape.rs` 引用 Agent、管家、资源库和值班的类型，一条迁移用了当前的数字员工种子。迁移用当前的结构体，结构体以后变了，旧迁移的含义也跟着变。
- 还有几处互相引用：会话层和资源库（MCP 路由在会话层，Artifact 的工具又用会话层）、目标任务和团队记忆、目标任务和用量、数字员工和团队、`base/layout` 和记录的种类。
- 管家两万多行平铺在一个目录里，收、归纳、简报、跟进、派活、收拾、微信之间没有边界。

## 决策

1. **按功能分顶层目录，从下往上分层**：

   | 层 | 目录 | 是什么 |
   | --- | --- | --- |
   | 底层 | `base/`、`prefs/`、`store/` | 通用机制；用户的语言和时区；SQLite 和数据升级，只认表和 JSON，不认领域类型 |
   | 支撑 | `agents/`、`employee/`、`library/`、`worktrees/`、`usage/`、`devices/`、`attachments/` | Agent 本身；数字员工；资源库；worktree；用量；配对的设备；图片附件 |
   | 引擎 | `engine/` | `acp/`、`launch`、`session/`、`tools`、`record/`、`view/`、`action/`、`solo/`、`holding/`、`checks`：让 Agent 跑起来、记下来、给人看。启动 ACP 进程（`launch`）和配置检查（`checks`，开一个会话问一句）用到 ACP 和会话层，所以在引擎里，不在 `agents/` |
   | 功能 | `chat/`、`team/`、`steward/`、`inbox/`、`setup/` | 对话；团队（配置、`run/` 目标任务、`loops/` 值班、`memory/` 团队记忆）；管家（按功能分子目录）；收件箱；设置页的读法（能否开工、开始使用、各页的文字） |
   | 组合根和入口 | `app/`、`api/`、`cli/`、`main.rs` | `App` 和事件总线；HTTP 接口；`janus` 命令；启动顺序 |

2. **只朝下引用**：每一层只用比它低的层，同一层的目录之间按架构测试里的 `LEVELS` 排先后，不成环。下层要让上层知道的事用事件总线说出来（`App::tell` 和 `Happened`），上层各自监听；下层要问上层的事由上层把答案传下来，或经 Kind 钩子这类小接口。`App` 持有各部分的状态，各部分都用它，不算在依赖里。
3. **`store` 不认领域**：数据结构的登记表放在组合根（`app/data_shape.rs`），`janus migrate --dry-run` 的检查由 `main.rs` 传给 `store`。`store` 只引用排在它下面的几样：`base`、记录的种类和存进列里的状态（`engine::record`，目标 Run 的 `RunOrigin`、`AttemptStatus` 也移到这里），以及只用 `base` 的数字员工文件和默认数字员工（`employee/file.rs`、`employee/seeds.rs`）。迁移不调用业务代码，唯一有意的例外是旧版本的默认数字员工取今天的文字，它引用的正是这份只读的数据。
4. **架构测试覆盖整个编排器**：`backend/tests/architecture.rs` 的分层从 `agent`、`team`、`chat` 内部扩大到所有顶层目录，每个目录都要在某一层，新的环让测试失败并列出位置。

## 取舍

- **引擎叫 `engine/`，Agent 本身叫 `agents/`**：保留 `agent/` 只放引擎改动少，但「agent」既指用户配置的 Agent 又指引擎，正是现在说不清的地方。
- **先拆环，再搬目录**：拆环改的是谁引用谁，会改行为的边界；搬目录只改路径。分开提交，搬目录的那几次不改行为，审查时只看路径。
- **收件箱单独成目录**：收件箱是用户看到的一个功能，现在散在视图和交汇处；收拢后，它读记录的视图，不再让视图知道收件箱。

## 后果

- 分五步，每步单独提交，编译和测试都通过：
  1. 拆 `setup/`：语言和时区移到 `prefs/`，工具函数移到 `base/`，删掉替别的模块转出的名字；剩下能否开工和各页的文字，名字仍叫 `setup/`，和它的接口 `/api/setup` 一致。
  2. `store/` 不认领域：数据结构的登记表上移到 `app/`，存进列里的状态移到 `engine::record`，默认数字员工的数据和文件格式从 `employee/mod.rs` 分出；`base/layout` 不再认记录的种类（种类到目录组的对应和「是不是输出、附件」移到 `engine::record`），worktree 搬家后的修复移到 `base::git`。
  3. 拆剩下的互相引用，架构测试改为覆盖整个编排器（每个源文件都属于 `LEVELS` 某一层的某一部分）。按测试划的部分来量，资源库的 Artifact 工具、目标任务和团队记忆、目标任务和用量本来就只朝一个方向：`library::artifacts::tool`、`team::memory::consolidation`、`team::run::model` 各是单独的部分。真正成环的五处：会话控制项移到 Agent 本身的目录（现在的 `agents/`）；删数字员工时问团队，改由 `team/` 问；视图读设置页的头像文字，移到 `employee/`；交汇处直接通知管家，改为管家监听；资源库借 ACP 客户端结束进程组，移到 `base/process.rs`。
  4. 搬目录：`agent/run` 到 `team/run`，引擎到 `engine/`，Agent 本身到 `agents/`，收件箱到 `inbox/`。收件箱的条目由视图的事实写出（`inbox/entries.rs`），跨记录的汇总从交汇处移出（`inbox/mod.rs`）；交汇处只留一条 Run 现在等你处理什么（`run_asks`），管家也读它。
  5. 管家按功能分子目录，拆开 `teams.rs` 和 `view.rs`：收集在 `sources/`（含读通知中心），管家自己的 Agent 在 `agent/`（常驻的对话、前台和后台、提示、工具），与团队协作在 `teams/`（`drafts`、`runs`、`view`、`messages`），视图在 `view/`（`activity`、`wechat`）；简报和跟进各是一个文件，留在原处。先把管家内部的 `super::` 路径改成 `crate::steward::` 路径，搬目录时只改路径。
- 每步之后更新[模块与启动顺序](../architecture/20261116-modules.md#modules)和其他写了路径的文档。存储和接口不变，数据版本不变。
