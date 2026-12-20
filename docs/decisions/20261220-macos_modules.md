# ADR：macOS 应用是按层分的 SwiftPM 模块

- 状态：已采纳（accepted），记录于 2026-12-20。补充 [用原生 macOS 应用做展示层](20261101-native_macos_app.md)：应用仍是 `frontend/macos/` 下的一个 SwiftPM 包，这里定的是包里的目标怎样分。
- 相关文档：[macOS 应用：源码结构](../architecture/20261031-frontend.md#source_layout)、[分层](../architecture/20261031-frontend.md#source_layers)、[store](../architecture/20261031-frontend.md#stores)、[驱动的接缝](../operations/20261217-macos_tests.md#seams)、[写盘量](../operations/20261031-testing.md#disk_writes)。

## 背景

2026-12-20 之前，应用是一个可执行目标，`Core/`、`UI/` 只是目录名：Core 引用 UI 里声明的类型 50 处，平台服务引用端到端驱动，设计组件读 `AppStore`，按层归类后往上或平级的引用有 40 多组。`AppStore` 是一个 235 个方法、约 90 个属性的总对象，管家、资源库、对话、值班、导航、演示和端到端测试的状态都在上面。端到端驱动和产品代码缠在一起：8 个文件按 `Snapshots.active` 分支，`AppStore` 带着只给测试读的字段，更新器、通知、登录项、头像这些服务是进程级单例，驱动换不掉它们。测试目标依赖可执行目标，SwiftPM 因此把整个应用编两遍再合并，改一处界面后 `swift build --build-tests` 写 240 MiB、用 8.3 秒。

## 决策

1. **按层分模块，只朝下依赖。** 从下往上：`JanusBase`；`JanusWire`、`JanusPlatform`、`JanusDesign`；`JanusState`；`JanusSession`；功能模块 `JanusRuns`、`JanusSolos`、`JanusSteward`、`JanusSettings`；窗口骨架 `JanusShell`；端到端驱动 `JanusDriver`；最上面是只做装配的可执行目标 `Janus`。`janus-apple` 是服务用的独立命令行程序，不依赖应用的代码。依赖方向由 `Package.swift` 和编译器守住；SwiftPM 不拦平级依赖，也不拦 `import` 一个已经编出来、但没有声明依赖的模块，所以 `JanusSourceTests` 的 `ModuleTests` 另有一张允许的依赖表，功能模块之间互不依赖。
2. **跨模块用 `package`，不用 `public`。** 同一个包里的模块彼此可见，包外看不到。应用没有包外的使用者，`public` 只会带来 ABI 和对外接口的含义。只给别的模块用到的声明加 `package`；结构体的逐成员初始化器总是 `internal`，别的模块要构造它时写显式的 `package init`。
3. **store 纵向放。** 根 store `AppStore` 留在 `JanusState`，只放每个功能都读、又不属于哪一个功能的东西；每个功能的 store 和它的页面放在功能自己的模块里（`StewardStore` 在 `JanusSteward`，`ChatsStore`、`LoopsStore`、`MemoryStore` 在 `JanusSolos`，`LibraryStore`、`AgentsStore`、`DevicesStore` 在 `JanusSettings`，`TeamsStore` 在 `JanusShell`）。全局事件流不点名功能，把通知交给登记过的 store（`StreamListener`），和后端 `Bus` 的做法相同。页面把用到的 store 作为参数拿进来，不用 `@Environment`。
4. **驱动留在安装版，只由组合根链接。** `JanusDriver` 编进发布的应用，没有 `JANUS_SNAPSHOT_DIR` 时不建出来。产品模块没有一个依赖它（`ModuleTests` 的 `onlyTheCompositionRootLinksTheDriver`），只认识三个接缝：`SystemEffects`（`JanusPlatform`，应用窗口以外的事）、`Probes`（`JanusDesign`，视图量出来的位置和能点的按钮）、`ResponseTap`（`JanusWire`，录演示时记下回答）。组合根装上驱动的实现，或者装上应用自己的。
5. **运行状态由 store 和组合根构造的服务对象持有，单例只留 `L` 和 `LanguageSettings`。** 更新器、通知、登录项、发送键、头像、文档和审阅窗口（`SideWindows`）都在组合根一次建出的 `AppServices` 里，交给每个 store。界面语言是整个进程的属性，`L.text` 有约 1,950 处静态调用，所以 `L` 和它读的 `LanguageSettings.shared` 是唯一的例外。打开链接、在 Finder 中显示、写剪贴板这类事只经 `SystemEffects`，源码检查（`UITests` 的 `copyingAndSizesGoThroughTheirHelpers`、`openingGoesThroughTheEffects`）守住。
6. **`AppSheet` 和它带的值在 `JanusState`。** 表单是导航的一种：管家页要打开资源库的 MCP 编辑器，设置页要打开招聘顾问的提议。`AppSheet` 的每一种和它打开时带的值（`McpEditing`、`StewardConnect`、`FollowUpSend`、`ProposalSheet`、`ChatWith` 等）都是导航值，放在各功能都依赖的 `JanusState`；`JanusShell` 的 `SheetRouter` 把它们排成对应功能的表单。这样功能之间能互相打开表单，又互不依赖。
7. **组装放在 `JanusShell`（`AppStores.assemble`），组合根只交服务。** 测试要用和应用相同的组装（`AppStores.forTests`），而测试目标不能依赖可执行目标（否则又把整个应用编两遍），所以组装不在可执行目标里。可执行目标只建出 `AppServices` 和驱动，把 `AppStores.assemble(services)` 交给 `AppModel`。

## 取舍

- **功能分成四个模块，而不是合成一个 `JanusScreens`。** 合成一个能少写约 70 个类型的 `package`，但功能之间的依赖又回到靠约定，改一个功能也要重编所有功能。每个功能模块只有 5–18 个类型给上面的窗口骨架用，分开的代价小。
- **`package` 多写约两千处（现在约 2,100 处）。** 大部分由脚本加上，漏的由编译器找出。Swift 不检查没人用的 `internal` 声明，加 `package` 不会让规则 7 更弱，死代码仍靠审查。
- **安装版多带约 1,800 行不执行的驱动代码。** 去掉的话 `just e2e --packaged` 测的就不是发布出去的那个应用，发布前的打包检查失去意义。
- **纵向的 store 要求事件流改成订阅者。** 全放在 `JanusState` 不用改事件流，但任何 store 加一个属性都会重编所有界面，和拆之前一样。
- **测试用驱动的 `DriverEffects`。** 方案设想在 `JanusState` 放一个总是编译的 `TestSupport`；做下来测试目标本来就依赖所有模块，直接用驱动的实现（`TestServices`），不另写一份假的 effects。

## 后果

- 2026-12-20 实测（详见[写盘量](../operations/20261031-testing.md#disk_writes)）：改一处页面后 `swift build --build-tests` 从 240 MiB、8.3 秒降到约 190 MiB、2～3 秒；功能的 store 加一个属性从 268 MiB、16 秒降到 201 MiB、7 秒，加在根 store 上仍是 219 MiB、16 秒。冷构建（带测试）从 621 MiB、42 秒变成 679 MiB、33 秒，发布构建从 249 MiB、68 秒变成 386 MiB、55 秒：每个模块多写自己的目标文件和模块文件，模块之间并行编译。
- 写盘本来不是这次改造的理由，省得也不多：每次增量构建约 170 MiB 是重新链接应用和测试包、SDK 的 stat 缓存和临时文件，拆多少模块都省不掉。省下的是时间和边界：层与层、功能与功能之间的依赖由编译器挡住，不再靠目录名。
- 改一个功能的页面或 store，只重编那个功能和它上面的窗口骨架、驱动、组合根；改 `JanusState` 以下要重编所有界面模块。
- 新加一个功能时先定它在哪一层：几个功能都用的会话部件放进 `JanusSession`，跳转和表单带的值放进 `JanusState`，功能本身做成第 4 层的模块，在 `ModuleTests` 的依赖表里加一行。
- 「客户端只展示」的几处残留（设置页、团队编辑器、会话页边缘的小判断）不在这次改造里，单独修。
