# ADR：每种 Agent 的事实写成 Profile，驱动只留自己的代码

- 状态：已采纳（accepted），记录于 2026-12-11。来源：接入 Grok 后，维护者要求按最终形态重写驱动的抽象。
- 取代：[ADR：每种 Agent 是一个驱动](20261211-agent_drivers.md) 的第 1、3 条和取舍中「一个 trait，不拆成几个小 trait」；第 2 条中唯一的 `match` 从 `AgentKind::driver()` 改为 `AgentKind::profile()`。
- 相关文档：[模块与启动顺序](../architecture/20261116-modules.md#modules)、[由测试守住的规则](../architecture/20261116-modules.md#enforced_rules)、[能担任负责人的 Agent](../domains/20261031-agents_and_employees.md#lead_capable)、[目标状态](../interfaces/20261031-acp_integration.md#goal_status)。

## 背景

`Driver` 有 37 个方法，都没有默认实现。接了六种 Agent 之后，问题是：

- 一半以上的方法只是返回常量，例如产品名、隔离目录变量、能否当负责人、Skill 目录。接 Grok 时新加了一个方法 `session_update`，六个驱动各写了一份相同的函数体。
- 能推出来的值也让驱动回答。能否当负责人其实是「有没有 `/goal`」，会话更新从哪条通知来其实是「目标在哪里报告」，是否在启动时交开场其实是「有没有启动时的开场」。这样的值可能和推出它的事实不一致。
- 没有一处数据能回答「哪些 Agent 能当负责人」，界面提示、CLI 说明和数据检查的提示只好写死名单。接 Grok 时这些名单要逐处改，还漏掉了 CLI 用法里的 `<codex|claude|pi>`，以及数据检查提示里的「Claude Code 和 Pi」。
- 目标状态的读取逐个试所有 Agent 的写法，而不是看这个会话的 Agent 是哪一种。

## 决策

1. **事实写成 `Profile`**：每种 Agent 的模块给出一个 `static PROFILE: Profile`。它的字段是 Janus 对这种 Agent 需要知道的全部事实，包括「添加 Agent」里的条目、运行组件、本机配置目录、启动变量、登录、会话、Skill 包和会话记录。`Profile` 没有 `Default`，新加一种 Agent 时每个字段都要写，少一个就编译不过。共用的值写成具名常量，例如 Codex 和 Claude Code 共用的 `AIR_GOAL`。
2. **可选的做法也是字段**：只有部分 Agent 有的做法写成 `Option` 字段，有没有本身就是 Janus 要读的事实：
   - `goal: Option<Goal>`：`/goal` 在哪里报告、是否在这一轮之后推进、怎样清除。能否当负责人就是 `goal.is_some()`。
   - `launch_opening`：启动进程时交开场的函数，有它就是在启动时开场。
   - `records: Option<Records>`：会话记录的布局、读一行的函数、累计用量的函数。
3. **能推出的只在 `Profile` 上推一次**：能否当负责人、隔离目录的变量、系统层是否在启动时定下、是否连 HTTP MCP、一条通知是不是会话更新、目标状态在哪里、启动时的变量，以及会话记录的位置和形状，都由 `Profile` 的方法从字段算出。目标状态只按这个会话的 Agent 读：负责人会话的 `Ctx.goal` 带着它的 `Goal`。
4. **`Driver` 只留每种 Agent 自己的代码**：8 个方法，都没有默认实现：
   - 登录方式带来的变量（`sign_in_env`），API Key 变量和固定变量由 `Profile` 给出。
   - 启动前整理隔离配置（`prepare_config`）。
   - 打开会话的 `_meta`（`open_meta`）。
   - 加载资源包的 `_meta`（`bundle_meta`）。
   - 复制本机配置的四步（`import_plan`、`import_file`、`tidy_import`、`credential_vars`）。

   驱动挂在 `Profile.driver` 上，`kind.driver()` 是 `kind.profile().driver` 的简写。
5. **名单由 Profile 拼出**：服务说出的 Agent 名单都由 `kinds::names` 和 `AgentKind::leads` 拼出，包括负责人提示、CLI 说明（`{kinds}`、`{leads}`、`{others}` 占位）、CLI 用法和数据检查的提示。「复制本机配置」的来源目录占位取自 `Profile.home`。「添加 Agent」里条目的说明（`note`）仍整句写在 Profile 里，因为应用按整句翻译条目的文字；测试检查只有不能当负责人的 Agent 在说明里这样写。
6. **测试守住一致**：
   - 每种 Agent 的 `Profile` 自洽：本机配置目录在它自己的位置（`host_paths`，默认都不带给 Agent）里，自定义 API 的字段与检查方式一致，只有 Janus 替它登录的才有登录方式，条目说明写「不能担任负责人」的正是没有 `/goal` 的。
   - 架构测试：服务代码（迁移除外）不手写两种以上 Agent 的名单。

## 取舍

- **函数指针放进数据**：`launch_opening`、`Records::line` 和 `Records::usage` 是函数，却写在 `Profile` 里。它们只对部分 Agent 存在，存在与否就是事实；放在 trait 里就要让没有它的 Agent 写空实现，再另用一个布尔值说有没有，这两处可能不一致。必有的做法仍留在 trait 里，调用处的写法自然。
- **`catalog` 改成常量**：「添加 Agent」的条目、登录方式和字段都改为 `const fn` 构造的静态数据，`Vec` 换成切片，让条目能写进 `static PROFILE`。条目的 JSON 形状不变。
- **不再拆小 trait**：`Driver` 只剩 8 个方法，都和「这种 Agent 的文件、变量和会话参数长什么样」有关，拆开换不来什么。
- **API Key 变量和固定变量从 `launch_env` 拿出来**：大多数 Agent 的启动变量只是固定值加一个 Key 变量，写成数据后，只有 Codex（Base URL 的模型提供方）、Claude Code（订阅令牌）和 Pi（交给启动器的自定义 API）还要写代码。变量的顺序不变：固定变量、Key、驱动加的变量。

## 后果

- 接一种新的 Agent：在 `agents/kinds/` 加一个模块，写一个 `static PROFILE` 和 `Driver` 的 8 个方法，在 `AgentKind` 加一个值，在 `profile()` 加一行。负责人提示、CLI 说明、用法和数据检查提示里的名单自动包括它，测试检查它的 `Profile` 自洽。
- 存储、接口和界面上的文字不变，数据版本不变；CLI 用法列出全部 Agent 类型，数据检查的提示改为由 Profile 拼出名单。
