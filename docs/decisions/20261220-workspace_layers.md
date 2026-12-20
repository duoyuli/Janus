# ADR：后端分成 workspace 的各层，常改的代码在叶子包

- 状态：已采纳（accepted），记录于 2026-12-20。部分取代 [编排器的模块按功能分，各层只朝下引用](20261211-modules_by_feature.md)：第 4 条（架构测试按文本检查整个编排器的分层）由包的依赖和编译器代替，只留 `janus-solos` 包里的分层；第 2 条「只朝下引用」不变，改由包守住。补充 [功能包之间经端口调用](20261219-ports_between_packages.md)：叶子之间怎样互相问写在那里。
- 相关文档：[模块与启动顺序：包](../architecture/20261116-modules.md#packages)、[模块划分](../architecture/20261116-modules.md#modules)、[由测试守住的规则](../architecture/20261116-modules.md#enforced_rules)、[写盘量](../operations/20261031-testing.md#disk_writes)、[测试的位置](../operations/20261206-test_layout.md)。

## 背景

2026-12-19 量的：改目标 Run 的一行代码后 `cargo test --workspace --no-run` 写盘 1478 MiB，`cargo build` 569 MiB，Clippy 470 MiB。这台 Mac 上几个会话整天在改代码和跑测试，一天要做上百次。

大头不是改了什么，而是 rustc 每编一次包，都把整个包的依赖图和查询缓存（`dep-graph.bin`、`query-cache.bin`）重写一遍，大小和包的规模成正比；`janus` 是一个 15 万行的包，测试目标和服务目标各写 0.5～0.8 GiB，再加两个可执行文件。只要还是一个包，改哪里都要付这一份。

## 决策

1. **按层分包，只朝下依赖。** 从下往上：`janus-base`；`janus-model`、`janus-store`；`janus-kernel`；`janus-agents`；`janus-library`（和它用的 `janus-code-mode`）；`janus-session`、`janus-setup`、`janus-devices`；`janus-ports`；叶子包 `janus-runs`、`janus-solos`、`janus-holding`、`janus-view`、`janus-steward`、`janus-migrations`（`janus-setup`、`janus-devices` 也是叶子）；最上面是组合根 `janus`。`janus-assets` 放编进程序的非 Rust 文件，只有 `janus` 依赖它，各部分经 `Kernel::assets` 读。架构测试的 `PACKAGES` 列出每个包能依赖的包。
2. **常改的代码放在叶子包。** 只有 `janus` 依赖叶子，叶子之间互不依赖（`LEAVES`、`only_the_service_depends_on_a_leaf`），要用旁边的叶子时经 `janus-ports` 的端口问，由组合根把实现交给它。所以改一个叶子只重编它和组合根。
3. **组合根只装配。** `janus` 包是一个库加一个程序：库（`src/lib.rs`）里是 `App`（字段只有各服务对象的 `Arc`，自下而上建好、登记总线的监听者、把端口的实现交给用的一方）、合并各包的路由加上鉴权（`api/`）、`janus` 命令（`cli/`）和启动顺序（`start.rs`）；程序（`src/main.rs`）只调用 `start::main`，设 `[[bin]] test = false`，`cargo test` 不编它。
4. **路由跟着功能。** 每个包在自己的 `api.rs` 里给出 `routes()`，组合根只合并。只有同时用到几个叶子包的留在组合根：服务的 meta 和 `janus status`（交汇处、管家、资源库），对话的草稿（Solo 的选项、视图的写法），Artifact 的页面（设备的本机令牌、会话的评论、交汇处的操作），以及 Web 客户端的文件。
5. **测试跟着它测的东西。** 单元测试和只靠一个包的流程测试在那个包里（`janus-runs`、`janus-solos` 的 `flow_tests/`，管家的在 `janus-steward`）。跨几个叶子包的测试（`flow_tests/`、用今天的代码读升级后的数据、路由和 `janus` 命令的测试）在组合根的库里，编成一个测试程序。`janus` 命令的测试只起「设置」这一组路由（`api::setup_router`），不起目标 Run、Solo 和视图的。跨包的测试辅助是各包一直编译的 `pub mod testkit`，不用 cargo feature。
6. **不留兼容层。** 搬走的模块不留转发：没有 `pub use` 的外观、没有转发方法、没有为了旧路径保留的空模块；调用处一次改成新路径。
7. **编译器能守的交给编译器。** 包之间的方向由各自的 `Cargo.toml` 和 `PACKAGES` 守住，按文本检查组合根里点了哪个叶子的测试删掉；编译器管不到的留在架构测试里：进程级的全局状态、网络监听、退役的名字、`testkit` 只在测试里用、`App` 只持有 `Arc`、`janus-solos` 包里的分层。

## 取舍

- **组合根带测试，而不是把跨叶子的测试拆进各叶子。** 这些测试测的就是几部分接在一起时的行为（管家派出的目标 Run、收件箱读到的视图、整理读到的合并），换成端口的空实现就测不到了。放在组合根的库里，任何叶子改了都要多编、多链接这一个测试程序（实测约 240 MiB：它的增量 97 MiB、测试程序 146 MiB）。也考虑过单开一个 `janus-cli` 或测试专用的包：每多一个依赖所有叶子的测试程序，每次叶子改动就多链接一个，所以全部放在一个程序里写得最少。
- **底层改动更贵。** 改 `janus-session`、`janus-agents`、`janus-library`、`janus-model`、`janus-base`、`janus-kernel`、`janus-store` 时，在它之上的每个包都要重编、重新链接各自的测试程序，比原来一个包时多写。这些包近一个月的改动约占四分之一，接受这个代价，换叶子上的四分之三少写。
- **库多写一份 `.rlib`。** 每个库重编时整个重写自己的 `.rlib`（约 3 MiB 每千行），叶子包越大这一份越大（管家 74 MiB）。
- **`dyn` 端口而不是泛型。** 见[端口的 ADR](20261219-ports_between_packages.md)的取舍：泛型会让改一个实现重编所有用的一方。

## 和方案的出入

拆之前写过一份方案（按原型量出每个包改一行写多少，再按近一个月各包的改动次数加权）。做下来和方案不同的地方：

- **跨叶子的测试留在组合根。** 方案设想流程测试都能分进各叶子、组合根不编测试，所以叶子的估计里没有组合根的测试程序。实际上约 200 个测试（1.1 万行）要几个叶子接在一起才测得了，留在组合根，每个叶子的改动因此多写约 240 MiB。
- **组合根是库加程序，不是只有程序。** 测试要有地方放，程序又要不编测试，所以把程序以外的都放进库，程序只剩一行。
- **几条路由留在组合根。** 方案说路由都跟着功能走；对话的草稿、服务的 meta 和 `janus status`、Artifact 的页面同时用到几个叶子，留在组合根。事件流按用到的东西分开：全局事件流在 `janus-kernel`，一条记录的事件流和文件在 `janus-view`；反馈问题时的日志在 `janus-agents`。
- **`janus` 命令的测试**起的是「设置」这一组路由（kernel、Agent、会话层的检查和登录、资源库、设置页、管家，加上 meta 和 `janus status`），不只是方案说的 Agent、资源库和管家：命令本身就要读这些。
- **「关于你」的接口留在会话层**（`AboutYouSource`），没有进 `janus-ports`，原因见[端口的 ADR](20261219-ports_between_packages.md)；它由管家的 `WikiAboutYou` 实现。
- **用今天的代码读升级后的数据的测试**（包括管家的那些）留在组合根的 `app/tests/`：它们核对的是所有部分登记的数据结构（`app::data_shape`），只有组合根认识全部。

## 后果

- 改一行之后写盘（2026-12-20 实测，按近一个月各包的改动次数加权，各包的数字见[写盘量](../operations/20261031-testing.md#disk_writes)）：`cargo test --workspace --no-run` 从 1478 MiB 降到 845 MiB（−43%），`cargo build` 从 569 MiB 降到 461 MiB（−19%），Clippy 从 470 MiB 降到 236 MiB（−50%）。方案估的是 708、371、138 MiB：叶子包多出的是组合根那一份（测试约 243 MiB，构建 40～70 MiB，Clippy 约 70 MiB）；底层包的 `cargo test` 和估计相差不到一成，`cargo build` 和 Clippy 多两三成，多的也是组合根：它成了库，多一份增量状态和 `.rlib`，Clippy 要查库和库的测试两个目标。最常改的 `janus-runs` 是 528 MiB（方案 287 MiB，其中它自己约 285 MiB），管家 726 MiB，视图 434 MiB。
- 新包 `janus-steward`、组合根的库 `backend/src/lib.rs` 和 `start.rs`；`backend/src/` 只剩 `main.rs`、`lib.rs`、`start.rs`、`app/`、`api/`、`cli/`、`flow_tests/`。
- 架构测试删掉了已经由编译器守住的几条（模块都属于某一部分、组合根以外不点叶子的名、编进程序的文件经 kernel），见 [由测试守住的规则](../architecture/20261116-modules.md#enforced_rules)。
- 新加一个部分时先定它在哪一层：别人要用的数据类型放进 `janus-model`，要被别的功能问的写成 `janus-ports` 的端口，功能本身做成叶子包。
