# ADR：包之间的调用朝上或平级时经端口

- 状态：已采纳（accepted），记录于 2026-12-19。补充 [Run 只做团队编排，对话、值班和整理是 Solo，两者共用会话层](20261210-solos_and_session_layer.md)的取舍「会话层用一个小接口往上问」：那里列出的两类为分层而设的接口之外，加上第四类。
- 相关文档：[模块与启动顺序：包](../architecture/20261116-modules.md#packages)、[编排器的各部分](../architecture/20261116-modules.md#agent_parts)、[管家的 Wiki：关于你](../domains/20261206-steward_wiki.md#about_you)。

## 背景

后端按包拆开（`backend/crates/`），包只朝下依赖，同层的包互不依赖。拆开之前，各部分都在 `janus` 一个包里，下层要问上层时写成组合根的 `App` 方法：会话开始时带不带「关于你」是 `app/about_you.rs` 里的 `App::about_you`，由它去问管家。会话层分成包 `janus-session` 以后，它点不到 `App`，也点不到管家；之后目标 Run、Solo、管家各自成包，值班要派目标 Run、管家要开对话和读收件箱，都是平级或朝上的调用。

Rust 不让别的包给 `App` 加方法，下层也不能依赖上层，所以这些调用需要一种固定的写法。

## 决策

1. **端口是 `janus-ports` 里的 trait。** 下层要问上层、平级的功能包要用对方时，用的一方只认端口，不点实现方的名字。端口的签名只用 `janus-base` 和 `janus-model` 的类型，签名要用的数据类型先移到 `janus-model`。`janus-ports` 只依赖这两个包，在会话层之下，所以会话层自己也能用端口。
2. **组合根装配。** 用的一方持有 `Arc<dyn 端口>`，建它的服务对象时由组合根传进来（`Sessions::new` 收 `AboutYou` 和 `RecordViews`）。实现的一方在上层；还在 `janus` 包里的上层用一个持有 `Weak<App>` 的小结构体实现端口（`WikiAboutYou`、`ViewsOf`），在 `App::new` 的 `Arc::new_cyclic` 里建，上层分成包以后由它的服务对象实现。
3. **有这几个端口：**

   | 端口 | 谁用 | 谁实现 |
   | --- | --- | --- |
   | `AboutYou` | 会话层（会话开始时） | 管家的 Wiki |
   | `RecordViews` | 会话层（撤回）、交汇处、管家 | 由事件推出的视图 |
   | `GoalRuns` | Solo 的各种类（值班、整理）、管家 | 目标 Run |
   | `SoloStarts` | 管家 | Solo |
   | `Records` | 管家 | 交汇处和收件箱 |

4. **会话层自己的接口留在会话层。** `Holder`、`Conversant`、`Reach` 的签名里有会话层的类型（`Hub`、`HubState`、`Sessions`），放在 `janus-session`，和它们服务的代码在一起；`KindHooks` 跟着 Solo。持有者的回调不再收 `&App`：`Run`、`Solo` 自己持有上层的 `Weak`，回调里先取它，服务停了就什么都不做。
5. **交汇处直接用目标 Run 和 Solo。** 交汇处（`engine/holding`）按具体类型分派用户的操作、`janus` 工具和资源库路由，泛型地调会话层，本来就在两者之上；它直接依赖两者，不经端口。
6. **端口只表达调用的方向，不表达种类。** 这是仓库里第四类为分层而设的接口（前三类是测试替身的 `Io`、`Talk` 和会话层的 `Holder`）。「封闭的集合用列出每一项的 `match`」仍然成立：Solo 的三种、Agent 的种类仍用 `match`，不为它们建端口。

## 取舍

- **端口在会话层之下，不在它之上**：会话层自己要问上层（开始时的「关于你」，撤回前读视图里最后一条消息），放在会话层之上它就用不到。端口只用 model 的类型，放得低不会把上层的代码拉下来。
- **`dyn` 而不是泛型**：给 `Sessions` 加类型参数会让每个用到它的类型都带上参数，改一个实现就要重编所有用的一方，和分包少编译的目的相反。端口的调用不在热路径上，虚调用的开销可以忽略。
- **不经 `Happened` 的总线**：总线用来说「发生了什么」，说的一方不要回答，各监听者自己处理。端口用来问问题和下命令，要拿到回答。两者并存：状态变了、记录删了仍然 `Kernel::tell`。
- **上层还在 `janus` 包里时由持有 `Weak<App>` 的结构体实现**：这是实现方现在所在的位置，不是兼容层；上层成包后实现移到它的服务对象，用的一方和端口都不改。

## 后果

- 新包 `janus-ports`；`app/about_you.rs` 移到 `janus-session`（`Sessions::about_you` 先看团队的开关，再经 `AboutYou` 问管家）。
- 撤回读视图经 `RecordViews::last_said`，返回的 `LastSaid` 和消息的类型 `MsgView`、`Retraction` 移到 `janus-model` 的 `session::message`。
- `Holder`、`Conversant`、`Reach` 的方法不再收 `&App`；`Reach` 改收 `&Sessions`。
- 值班、整理和管家经 `GoalRuns` 排目标、读交付的文字和合并回分支的记录。端口签名要的 `Origin`、`MergeBack`，以及纯函数 `delivery_text`、`runs_named` 移到 `janus-model` 的 `run`；派出的 Run 的查询（`dispatched` 这类）移到 `janus-kernel` 的 `RecordsDb`；负责人和值班共用的 `escalate`、`settle_questions` 只碰会话，移到 `janus-session`；团队共享资料的一节移到 `janus-library` 的 `team.rs`。纯函数和数据类型不做成端口，放到两边都在其上的包里。
- 管家经 `SoloStarts` 开对话（`ChatOpening`，和谁是 `ChatWho`）、看各团队的值班（`LoopGlance`，带醒没醒）和叫醒值班；对话的查询（`ChatsDb`）移到 `janus-kernel` 的 `records/chats.rs`，项目的名字（`project_name`）移到 `janus-model` 的 `chat`。
- 架构测试的 `PACKAGES` 加上 `janus-ports`，会话层不认识上层由包的依赖保证，原来按文本检查的那条测试删掉。
