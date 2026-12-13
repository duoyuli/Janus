# ADR：每种 Agent 是一个驱动，差异只写在它自己的目录里

- 状态：部分被取代（partially superseded），记录于 2026-12-11。第 1、3 条和「一个 trait」的取舍被 [ADR：每种 Agent 的事实写成 Profile](20261211-agent_profiles.md) 取代，唯一的 `match` 改为 `AgentKind::profile()`。补充 [ADR：编排器的模块按功能分，各层只朝下引用](20261211-modules_by_feature.md) 和 [ADR：加入 Pi 作为第三种内置 Agent](20261202-pi_runtime.md)。
- 相关文档：[模块与启动顺序](../architecture/20261116-modules.md#modules)、[由测试守住的规则](../architecture/20261116-modules.md#enforced_rules)、[运行组件管理](../architecture/20261031-runtimes.md#catalog)、[ACP 集成](../interfaces/20261031-acp_integration.md)。

## 背景

Janus 现在接了 Codex、Claude Code 和 Pi，以后还要接更多走 ACP 的 Agent，例如 OpenCode、Gemini CLI 和 Amp。2026-12-11 数了一遍每种 Agent 不同的地方，它们散在 `agents/` 的 7 个文件和 `engine/checks.rs`、`steward/sources` 里，共三十多处 `match`：

- `agents/agent_kind.rs`：二十多个方法，每个方法各列一遍三种 Agent。内容有权限模式、能否当负责人、隔离目录和 CLI 的变量、启动时的环境变量、系统层的通道、Skill 包、打开会话的 `_meta`、会话的开场何时交给 Agent、会话记录的位置。
- `agents/catalog.rs`：「添加 Agent」里的名字、颜色和登录方式。
- `agents/runtimes/mod.rs`：运行组件的 npm 包，以及 Pi 锁定的版本、随它写入的启动器和扩展（在 `runtimes/pi/`）。
- `agents/local_config.rs`：「复制本机配置」复制哪些文件、读哪些 shell 变量、怎样清理。
- `agents/agent_records.rs`：从会话记录读用量；`steward/sources`：从会话记录读用户说过的话。
- `engine/checks.rs`：自定义 API 的凭据检查；`agents/mod.rs`：Janus 是否替它登录、自定义 API 的 Key 能否和环境变量共用。

再接一种 Agent 要改八个文件、三十多处。编译器会在每个 `match` 报错，不会漏，但一种 Agent 的全部做法没有写在一起，读的人要在八个文件之间来回找。

## 决策

1. **每种 Agent 一个驱动**：`agents/kinds/` 下每种 Agent 一个模块（`codex.rs`、`claude.rs`、`pi/`），各自实现同一个 trait `Driver`。这个 trait 是 Janus 需要每种 Agent 回答的全部问题，按用途分组：
   - 它是谁：产品名、「添加 Agent」里的条目、运行组件。
   - 怎样启动：隔离目录和 CLI 的变量、默认变量、启动时的环境变量、环境变量是否可能带凭据、Janus 是否替它登录。
   - 会话里的做法：默认权限模式和各模式的设置、能否当负责人、系统层的通道、打开会话的 `_meta`、开场何时交给 Agent、能否连 HTTP MCP、是否先信任工作区。
   - Skill 包：目录、是否是插件、加载用的 `_meta`。
   - 复制本机配置：本机的配置目录、复制哪些文件、读哪些变量、复制时改写哪些文件、复制后怎样清理。
   - 会话记录：放在哪里、怎样排、哪些文件是会话记录；每一行是用户说的话还是项目位置；用量怎样累计。
   - 凭据检查：自定义 API 填得够不够。

   Pi 的启动器和扩展脚本搬到 `agents/kinds/pi/`，和用它们的代码放在一起。
2. **只在一处选驱动**：`AgentKind` 仍是存进数据和接口里的枚举，`AgentKind::driver()` 是唯一一个列出每种 Agent 的 `match`。其他代码一律经 `kind.driver()` 问，不按 `AgentKind::Codex` 这类名字分支。能由驱动的回答推出的（是否在启动时放系统层、Agent 在家目录下的文件夹、一个文件夹像不像它的会话记录）写在 `dyn Driver` 上，不留给各驱动各写一遍。
3. **trait 的方法都没有默认实现**：新加一种 Agent 时，每个问题都要回答，少答一个就编译不过。这和原来「每个判断都写成列出每种 Agent 的 `match`」守的是同一件事，只是写的地方从八个文件收成一个。
4. **架构测试守住边界**：`agents/kinds/` 以外的服务代码不写 `AgentKind::` 加某种 Agent 的名字。例外是测试和迁移：迁移是历史，不跟着改。

## 取舍

- **叫「驱动」，不叫「适配器」**：适配器是设计模式的名字，但在 Janus 里「ACP 适配器」早已改叫运行组件（`runtime`），「适配器」是退役的名字（[词汇表](../domains/20261213-glossary.md#glossary)）。驱动和运行组件是两样东西：运行组件是装在 Janus home 里、启动 Agent 的程序，驱动是 Janus 自己为一种 Agent 写的做法。
- **用 trait 对象，不给 `AgentKind` 实现 `Deref`**：`Deref` 能让调用处不改，但让一个枚举「看起来像」驱动，读代码的人看不出这里在分派。调用处多写一个 `.driver()`，换来分派的位置一眼可见。
- **一个 trait，不拆成几个小 trait**：每种 Agent 都要回答全部问题，拆开以后每个驱动要实现好几个 trait，选驱动也要好几个入口，换不来解耦。trait 按用途分节写注释。
- **数据和做法都放进驱动**：名字、颜色、包名这类数据，和改写配置文件、读会话记录这类做法，都写在同一个文件里。按种类找东西比按问题找更常见：要接一种新 Agent、或者查 Codex 为什么这样做时，看一个文件就够了。

## 后果

- 接一种新的 Agent：在 `agents/kinds/` 加一个模块实现 `Driver`，在 `AgentKind` 加一个值，在 `driver()` 加一行。编译器会列出还没回答的问题。界面按服务端给的条目显示，不用改。
- 分步提交，每步编译和测试都通过：先建 `agents/kinds/`，把 `agent_kind.rs` 的方法搬成驱动；再依次搬「添加 Agent」的条目和运行组件、复制本机配置、会话记录（用量和管家读的会话）、凭据检查和 `agents/mod.rs` 里剩下的两处；最后加架构测试，更新文档。
- 存储和接口不变，数据版本不变。
