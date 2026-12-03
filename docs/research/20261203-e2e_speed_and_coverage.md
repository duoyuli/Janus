# 端到端测试的提速与覆盖

- 日期：2026-12-03。
- 对象：Janus 的端到端验证 `just e2e`（当天 `main` 的 `backend/e2e/`、`frontend/macos/e2e/`、`frontend/web/e2e/`），对照公开项目和工具文档里端到端测试提速、覆盖率的做法。
- 信息来源：本机最近 4 次 `just e2e` 留在系统临时目录的日志和报告（`janus-e2e-all-*`、`janus-e2e-*`），当天的源码，以及文末「来源」列出的官方文档和工程博客。
- 范围限制：耗时数字来自一台 16 核的 Mac，其中 3 次运行来自别的 worktree，场景用时相同但构建用时不可比；`just web` 和 `all.py` 的总用时没有留在任何文件里，文中标为「未计时」。外部做法里标「未确认」的没有打开一手页面核实。提速后的预期用时是按现有各场景用时推算的，没有实测。

## 结论

`just e2e` 慢，原因不是场景多，而是三个场景在实时等产品里写死的定时器，其中最慢的一个又排在并行队列的最后；开跑前还有近一分钟耗在构建互相等锁上。把这几个时长改成配置项、让最慢的场景先跑、只构建一次，产品端到端测试预计从 383 秒降到 80～100 秒。

覆盖方面，仓库里没有任何覆盖率工具。行覆盖率三端都能做到，但对端到端测试更有用的是两样成本更低的东西：按路由模板统计哪些接口被调到，以及让场景表和代码保持一致。行覆盖率作为独立的命令，把单元测试和端到端测试分开列。

不做的：跨机器分片、只跑受影响的测试、sccache、第三方覆盖率服务、XCUITest、Web 客户端的行覆盖率。

## Janus 的现状

### 时间花在哪

一次不带参数的 `just e2e` 先串行构建 Web 客户端，再并行跑五步。四步在 27～47 秒内结束，墙钟时间由产品端到端测试决定：它用了 436 秒，其中场景 383 秒，开跑前等构建 52 秒。

| 步骤 | 用时 |
| --- | --- |
| 格式、静态检查和后端测试 | 36～46 秒（758 个测试本身约 22 秒） |
| 应用测试 | 21～47 秒 |
| 产品端到端测试 | 436 秒 |
| 数据升级测试 | 12～47 秒（47 秒那次冷编译了一个新发布的版本） |
| Web 端到端测试 | 18～31 秒 |

产品端到端测试的 35 个场景里，三个最慢：

| 场景 | 用时 | 在等什么 |
| --- | --- | --- |
| `assistant` | 314 秒 | 主动判断要等会话静默 3 分钟（`QUIET_TALK_MS`）、第一件事等满 1 分钟（`FIRST_WAIT_MS`），判断和通知收集各每分钟一次 |
| `adapter-updates` | 167 秒 | 服务启动 45 秒后才做第一次升级检查（`FIRST_CHECK_AFTER`）；场景里另有一次服务重启和一次故意失败的真实 `npm install`，后者占多少未确认 |
| `failures` | 74 秒 | 失败的任务等 30 秒再重试（`RETRY_AFTER`），场景里两次 |

其余 32 个场景各 2～46 秒。进程内的流程测试把 `retry_after` 设成 0 到 1.5 秒，但真实的二进制没有入口可调，所以端到端测试只能等生产的时长。

别的原因：

- **调度顺序**：并行池有 6 个应用，按场景登记的顺序领任务，`assistant` 登记在最后。它前面的 23 个场景合计约 430 秒，6 个应用分摊约 70 秒，之后它才开始，再跑 314 秒，合计就是总用时 383 秒。
- **构建等锁**：产品测试的 `swift build` 和应用测试的 `swift test` 共用 `frontend/macos/.build`，日志里有 SwiftPM 的「Another instance of SwiftPM is already running」；两者的编译参数不同，各编一遍。五个 cargo 进程（Clippy、测试，以及产品、升级、Web 三处的 `cargo build`）共用 `backend/target`，4 次运行的日志都有「Blocking waiting for file lock on build directory」。
- **Web 客户端每次重建**：`just web` 每次都 `npm ci` 再打包，`frontend/web/dist` 的文件时间全部更新。`backend/build.rs` 监听这个目录，于是 Clippy、开发和测试三套产物里的 `janus` crate 每次都重编。这一步的用时未计时。
- **应用命令通道的固定停顿**：应用每 100 毫秒读一次命令文件，每条命令后停 200 毫秒，截图前停 900 毫秒；一次运行 148 张截图。分摊在各场景里，目前不是主因。
- **替身 Agent 的人为延迟**：`chats` 和 `long-chats` 里合计约 36 秒，是场景要看「边干边滚动」所需要的。

三个附带的发现：

- 测试文档写产品端到端测试「约 1 分钟」，实际 383 秒。没有机制在场景变慢时提醒。
- 报告有每个场景的总用时，检查项和服务日志都没有时间戳，场景里哪一步慢只能读代码推。
- 带 `--packaged --real` 的一次用了 1942 秒：`real` 场景 30 分钟内 Run 没有结束，判为失败。这是一次失败，和日常的慢无关，需要单独排查。

### 覆盖

- 三端都没有覆盖率工具、配置或产物。
- 后端有 117 条路由，端到端测试的源码里字面出现 67 条。其余 50 条里有一部分经动态地址（看板的 MCP 端点、助理的图片）或应用的操作间接调到，但服务端没有请求日志，哪些真的被调到无法确认。
- 场景和功能的对照只有测试文档里的场景表，人工维护，已经和代码不一致：代码登记 37 个场景，表里缺 `assistant` 和 `time-zone`。
- 文档的路由表由 `backend/tests/architecture.rs` 的 `the_route_table_lists_every_route` 和代码核对，但它只比路径，不看有没有测试调到。
- 测试的规模：后端 758 个单元和流程测试，应用 109 个，Web 客户端单元测试 7 个；产品场景 37 个、约 780 处检查，Playwright 测试 8 个。
- 接行覆盖率的障碍在 Rust 服务：它不处理 SIGTERM，测试用 SIGTERM 停它时进程直接终止，覆盖数据不落盘；`janus coderun` 子进程清空了环境变量，插桩后会把覆盖数据写进当前目录，也就是 Run 的工作目录。Mac 应用收到 SIGTERM 后调用 `exit(0)`，没有这个问题。

## 外部做法

### 提速

- **不等真实时钟**。Playwright 的操作等元素可操作后再执行，断言自动重试；Cypress 把 `cy.wait(数字)` 列为反模式。一篇带分项数字的复盘里，15 个测试从 90 秒降到约 7 秒：用接口登录代替界面登录约省 20 秒，健康检查的间隔调小约省 15 秒，轮询间隔从 3 秒改成 1 秒约省 20 秒。绝大部分时间省在等待和准备状态上。
- **最慢的先跑，慢测试设上限**。Zed 的 `nextest.toml` 用 `priority` 让最慢的测试先启动，用 `test-groups` 限制争用资源的测试，给个别测试放宽 `slow-timeout`。Playwright 的 `reportSlowTests` 列出慢的测试文件，1.57 起 HTML 报告按用时排序。
- **先构建一次**。Cargo 对整个 target 目录持排他锁（cargo #15396，已并入更细粒度锁的 #4282）；SwiftPM 对构建目录加锁（#8528）。cargo-nextest 用 `cargo nextest archive` 把构建和运行分开。
- **分层**。Google 建议 70% 单元测试、20% 集成测试、10% 端到端测试；GitLab 公开的比例是单元约 76%、集成约 20%、黑盒端到端约 0.2%，合并请求上只跑一部分端到端测试，全量在夜间跑。VS Code 的 smoke 测试支持分片，并要求每个套件能并行运行（不共享路径、端口和 IPC）。Playwright 自己的仓库分主、次两个工作流，次要的只在推到 main 或打标签时跑。
- **只跑受影响的测试**。Datadog 的 Test Impact Analysis 按每个测试覆盖的代码选测试，不支持 Rust；GitLab 用静态和动态两种映射；Meta 用模型预测。各家都配了强制全量的规则和默认分支上的全量兜底。
- **数据库快照**。SQLite 的 `VACUUM INTO` 产出一致的快照；macOS 的 `cp -c` 按写时复制克隆文件。
- **构建缓存**。sccache 在单台机器上收益很小（corrode 的说法）；Rust 1.90 只在 Linux 上默认改用 LLD，macOS 上换链接器的收益未确认。

### 覆盖

- **Rust**。cargo-llvm-cov 的 README 有「给外部测试收集覆盖」一节：`source <(cargo llvm-cov show-env --sh)`，`cargo llvm-cov clean --workspace`，`cargo build`，运行这些二进制，`cargo llvm-cov report --lcov`。`--no-report` 加 `report` 可以合并多次运行。覆盖数据在进程结束时写出，被 SIGKILL 或默认的 SIGTERM 终止时不写。`LLVM_PROFILE_FILE` 的 `%c` 开启持续同步，Clang 的文档说它目前只支持 Darwin，进程被信号杀掉也能恢复数据；Rust 二进制上是否正常未确认。
- **Swift**。`swift build --enable-code-coverage` 和 `swift test --enable-code-coverage`（本机的 Swift 6.4.2 都有），运行时用 `LLVM_PROFILE_FILE` 指定输出，再用 `xcrun llvm-profdata merge` 和 `xcrun llvm-cov export -format=lcov` 出结果。
- **Web**。Playwright 的 `page.coverage.startJSCoverage` 只支持 Chromium，需要 sourcemap；monocart-coverage-reports 能合并单元测试和浏览器测试的原始数据，并把服务地址映射回源码路径。
- **怎么用这个数字**。Google 的「Code Coverage Best Practices」：单元测试的覆盖率只是一部分，集成和系统测试的覆盖率同样要看；端到端测试的覆盖有一部分是「顺带的，不是有意的」；按提交看改动行的覆盖比盯总数有用；高覆盖率不保证质量。diff-cover 和 Codecov 的 patch 状态都只看本次改动的行。
- **行之外的度量**。axum 的 `MatchedPath` 在中间件里给出路由模板，可以统计每条路由被调到的方法和状态码；swagger-coverage 对照 OpenAPI 做同样的事，偏 Java。变异测试（`cargo mutants --in-diff`）用来检验测试是否真的会失败。

### 相近的项目

- Zed 的主力是 GPUI 内的测试（`#[gpui::test]`，确定性调度器），另有一个需要屏幕录制权限的真实窗口视觉回归；有没有整个应用的端到端测试未确认。
- Tauri 的 `tauri-driver` 在 macOS 上没有 WKWebView 的驱动。
- Ghostty 有 XCUITest，一个新增 XCUITest 的 PR 当天仍未合并。XCUITest 读不到应用内部状态，Janus 的快照命令通道直接读状态，更快也更稳，代价是不经过辅助功能这一层。
- OpenMarch 给每个 Electron 实例一个独立的数据目录，4 个并行；另加一层不启动 Electron、直接在浏览器里驱动界面的场景测试，23 个场景约 50 秒。

## 对照 Janus

| 做法 | 处理 |
| --- | --- |
| 不等真实时钟 | 采纳：重试、适配器首次检查、助理的静默和等待、助理的周期任务这几个时长收进 `App.cfg`，生产默认值不变，测试启动服务时调短；默认值由单元测试断言 |
| 最慢的先跑，慢测试设上限 | 采纳：每个场景声明用时预算，并行池按预算从大到小领任务，超出预算在报告里列出，超出 2 倍判失败 |
| 先构建一次 | 采纳：`just e2e` 先构建服务和应用（应用带测试一起构建，和 CI 相同），各步用已构建的二进制；Web 客户端的源码没变时不重建 |
| 每个测试的用时进机器可读的报告 | 采纳：检查项带相对场景开始的时刻，另写一份 JSON；各步用时和总用时写进文件 |
| 场景和功能的对照表 | 采纳：加一个测试核对场景表和登记的场景一致 |
| 端点覆盖 | 采纳：服务可以按路由模板记下每个请求，测试结束后和路由全集比较，先出清单，分拣完再设门禁。只记模板，不记原始地址，因为配对码和看板令牌在路径里 |
| 行覆盖率 | 采纳：独立的 `just e2e-cov`，Rust 和 Swift 两端，单元测试和端到端测试分开列，另列本次改动里没被执行到的行；只出报告，不设门禁 |
| 分 smoke 和 full 两档 | 不新增：合并前检查第 12 条已经按改动的大小分了档（跑改到的那一端加对应的场景，或者全量） |

## 不采纳的部分

- **跨机器分片**：端到端测试只在一台 Mac 上跑，时长改短后全量预计一分多钟。
- **只跑受影响的测试**：37 个场景不值得维护映射，第三方服务也不支持 Rust；漏选的风险要靠全量兜底，而全量本身已经够快。
- **sccache 和换链接器**：单机收益小，macOS 上没有一手数据。
- **Codecov 这类第三方服务**：端到端测试只在本机跑，报告留在本机；上传是新的外部去向。
- **XCUITest 代替快照命令通道**：现有通道直接读应用状态，和服务端逐项比较，这正是 XCUITest 做不到的。
- **Web 客户端的行覆盖率**：Web 客户端按 [ADR：Web 客户端只做跟进和解卡](../decisions/20261129-minimal_web_client.md) 保持最小，接入要改成带 sourcemap 的构建并新增依赖，暂缓。
- **把应用命令通道的固定停顿改成等界面稳定**：先看时长改短后的实测，再决定。
- **迁到 cargo-nextest**：后端测试约 22 秒，不是瓶颈。

## 待核实

- `adapter-updates` 里故意失败的 `npm install` 用了多久。检查项带上时刻后就能量出来；如果是 npm 自己的重试，在这个场景的服务环境里关掉重试。
- `LLVM_PROFILE_FILE` 的 `%c` 对 Rust 的服务是否有效。无效时给服务加 SIGTERM 处理，并核对 launchd 的自动重启条件。
- 插桩后服务和应用慢多少。LLVM 有一个多线程共享计数器争用的旧问题（#35312），没有可靠的公开数字，第一次运行时实测。
- `real` 场景 30 分钟没有结束的原因。

## 来源

- [Just Say No to More End-to-End Tests（Google Testing Blog）](https://testing.googleblog.com/2015/04/just-say-no-to-more-end-to-end-tests.html)
- [Code Coverage Best Practices（Google Testing Blog）](https://testing.googleblog.com/2020/08/code-coverage-best-practices.html)
- [GitLab：Testing levels](https://docs.gitlab.com/development/testing_guide/testing_levels/)
- [GitLab：End-to-end test pipelines](https://docs.gitlab.com/development/testing_guide/end_to_end/test_pipelines/)
- [VS Code：smoke test README](https://github.com/microsoft/vscode/blob/main/test/smoke/README.md)
- [Playwright 仓库的 tests_primary.yml](https://raw.githubusercontent.com/microsoft/playwright/main/.github/workflows/tests_primary.yml)
- [Playwright：Actionability](https://playwright.dev/docs/actionability)
- [Playwright：Best practices](https://playwright.dev/docs/best-practices)
- [Playwright：Sharding](https://playwright.dev/docs/test-sharding)
- [Playwright：TestConfig（reportSlowTests）](https://playwright.dev/docs/api/class-testconfig)
- [Playwright：Coverage](https://playwright.dev/docs/api/class-coverage)
- [Cypress：Best practices](https://docs.cypress.io/app/core-concepts/best-practices)
- [How we made our E2E tests 12x faster（DEV）](https://dev.to/alexneamtu/how-we-made-our-e2e-tests-12x-faster-51pm)
- [Zed 的 nextest.toml](https://github.com/zed-industries/zed/blob/main/.config/nextest.toml)
- [cargo-nextest：Archiving](https://nexte.st/docs/ci-features/archiving/)
- [cargo-nextest：Slow tests](https://nexte.st/docs/features/slow-tests/)
- [cargo issue #15396：build directory 的锁](https://github.com/rust-lang/cargo/issues/15396)
- [SwiftPM issue #8528](https://github.com/swiftlang/swift-package-manager/issues/8528)
- [Tips for Faster Rust Compile Times（corrode）](https://corrode.dev/blog/tips-for-faster-rust-compile-times/)
- [Rust 1.90：LLD on x86_64-unknown-linux-gnu](https://blog.rust-lang.org/2025/09/01/rust-lld-on-1.90.0-stable/)
- [Datadog：Test Impact Analysis](https://docs.datadoghq.com/tests/test_impact_analysis/)
- [GitLab：Pipelines for the GitLab project](https://docs.gitlab.com/development/pipelines/)
- [Meta：Predictive test selection](https://engineering.fb.com/2018/11/21/developer-tools/predictive-test-selection/)
- [SQLite：VACUUM INTO](https://sqlite.org/lang_vacuum.html)
- [cargo-llvm-cov README](https://github.com/taiki-e/cargo-llvm-cov)
- [rustc：Instrumentation-based code coverage](https://doc.rust-lang.org/rustc/instrument-coverage.html)
- [Clang：Source-based code coverage](https://clang.llvm.org/docs/SourceBasedCodeCoverage.html)
- [LLVM issue #35312：多线程下计数器的争用](https://github.com/llvm/llvm-project/issues/35312)
- [llvm-cov 命令手册](https://llvm.org/docs/CommandGuide/llvm-cov.html)
- [monocart-coverage-reports](https://github.com/cenfun/monocart-coverage-reports)
- [diff-cover](https://github.com/Bachmann1234/diff_cover)
- [Codecov：Commit status（patch）](https://docs.codecov.com/docs/commit-status)
- [axum：MatchedPath](https://docs.rs/axum/latest/axum/extract/struct.MatchedPath.html)
- [swagger-coverage](https://github.com/viclovsky/swagger-coverage)
- [cargo-mutants：--in-diff](https://mutants.rs/in-diff.html)
- [Zed：GPUI README](https://github.com/zed-industries/zed/blob/main/crates/gpui/README.md)
- [Tauri：WebDriver](https://v2.tauri.app/develop/tests/webdriver/)
- [Ghostty PR #15360](https://github.com/ghostty-org/ghostty/pull/15360)
- [OpenMarch PR #1045](https://github.com/OpenMarch/OpenMarch/pull/1045)
