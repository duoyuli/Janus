# 资源库

资源库存着用户添加的 Skill 和 MCP 服务器，每一项都给所有人用：数字员工、直接使用的 Agent 和管家。Agent 只看到两个入口：Skill 目录 `janus-skill-router` 和 MCP 路由 `janus-mcp-router`，资源库再大，会话里也只多这两样。本文的 Run 指一次任务、对话或值班。为什么这样做，见[决策：资源库只经两个路由提供](../decisions/20261223-resource_library.md)；凭据和第三方内容的边界见[安全边界](../operations/20261031-security.md#library)。

```mermaid
flowchart LR
  来源["新建、本机文件夹、GitHub、推荐"] --> 资源库
  资源库 -->|开始时把 Skill 复制成资源包| skills["janus-skill-router：目录"]
  资源库 -->|开始时记下有哪些服务器| tools["janus-mcp-router：三个工具"]
  skills --> Agent
  tools --> Agent
  tools -->|调用时才启动或连接| 服务器["MCP 服务器"]
```

<a id="resources"></a>
## 资源

一项资源是一个 [`Resource`](../../backend/crates/janus-library/src/lib.rs)。类型、来源和版本都是字段，不从 id 读出；同类里名字唯一，就是 Agent 看到的名字。`janus`（Janus 内置的工具）、`janus-mcp-router`（转接资源库的 MCP 服务器）和 `janus-skill-router`（列出资源库的 Skill）留给 Janus；名字被占用之前就叫这个的服务器和 Skill 照常能用，改名时才要避开。

- 修改一次只做一件，页面上的操作和后台检查不会交叉。
- Skill 的内容按哈希存放，存下就不再改：编辑和更新都是新的一份，没有资源用到的旧内容会清掉（[`skill/store.rs`](../../backend/crates/janus-library/src/skill/store.rs)）。
- 只有在 Janus 里新建的 Skill 能在 Janus 里改，其他的回到原处改，再刷新或更新来源。
- 删除不影响已经开始的 Run 手里的 Skill 副本；MCP 服务器会立刻停掉，正在进行的 Run 也不能再用。

<a id="mcp"></a>
### MCP 服务器的值

定义里只有变量名，值单独存在 Janus home 的凭据目录里。列表、详情、快照、事件和日志都只说「有没有设置」。

唯一返回值的是编辑器的草稿（[`Library::mcp_values_view`](../../backend/crates/janus-library/src/lib.rs)），让用户能看能改。保存时没提到值的变量保留原值，给了空字符串才清除。

<a id="sources"></a>
## 从 GitHub 导入

来源是一个仓库或其中一个目录（[`Source`](../../backend/crates/janus-library/src/sources.rs)）。添加时只列出里面的 Skill，用户选了才导入。不从仓库导入 MCP 服务器：它的命令、地址和密钥因人而异。

- **检查更新只问远端的提交号**，不下载。默认只提示有更新，用户点了才换；自动更新要用户自己打开，因为打开后别人的改动不经用户看就交给 Agent。
- **全部换完才算更新了**（[`Library::update_source`](../../backend/crates/janus-library/src/sources.rs)）：中途失败时换成的留着，来源仍标「有更新」，再更新一次会补齐剩下的。
- 仓库里已经没有的 Skill 保留原样，只标出来。还有 Skill 来自这个来源时，不能删除来源。

<a id="recommended"></a>
## 推荐

「推荐」是写在代码里、随版本发布的列表（[`view/recommended.rs`](../../backend/crates/janus-library/src/view/recommended.rs)），显示时不联网。添加一项等同于用户自己贴链接或填表单，之后和其他资源一样。增删时按这些标准：

- 逐项核对过：目录在仓库里，包已发布，地址能应答。
- 不收要 OAuth 登录的服务器，Janus 不能替它完成登录。
- 不收和 Janus 或 Agent 自带能力重复的，同一件事只留更好的一项。
- 不收要和用户来回对话的 Skill：协作者不能直接问用户。Grilling 是用户指定留下的例外。

<a id="delivery"></a>
## 会话怎样拿到资源

只在打开会话时，经会话参数或启动参数交给 Agent，不写进任何 Agent 的配置文件，也不在 Janus 的说明里列出（[`launch`](../../backend/crates/janus-library/src/deliver.rs)）。MCP 服务器的定义和值都不交给 Agent。

- **Skill 固定在开始时**：每个成员的 Skill 复制成自己的资源包，之后改资源库不影响这个 Run。换到另一种 Agent 时按新 Agent 读取的位置重新放，内容仍是开始时的那一版（[`rebundle`](../../backend/crates/janus-library/src/deliver.rs)）。例外是[代码模式](#mcp_router_code)：`code.js` 不从副本读，资源库里这个 Skill 改了或删了，正在进行的 Run 的脚本就调不到它。
- **MCP 服务器只固定「有哪些」**：后来添加的不会进来；怎样运行看资源库现在的设置，所以改了密钥，正在进行的 Run 也用得上；改的时候正在运行的服务器会停掉，下次调用重新启动（[`Sessions::routed_servers`](../../backend/crates/janus-session/src/router/mod.rs)）。
- 对话和任务一样固定；中途加入任务的人，按加入时的资源库固定。值班一直开着，每次开工用资源库现在的，见[值班](20261121-loops.md#watcher_settings)。管家不走会话参数，把两个路由做成自己的工具，也用现在的，见[管家](20261202-steward.md#library)。
- 不能连 HTTP MCP 的 Agent 拿不到 `janus-mcp-router`，也就没有资源库的服务器。每一项给没给、没给的原因都记进事件。

Agent 自带的 Skill 和 MCP，以及工作目录里的项目 Skill，由 Agent 自己决定，不归资源库管。例外是 Codex 操作电脑的程序：会话自带了它，就不再给资源库里的同一个。

<a id="skill_router"></a>
## Skill 目录

资源包里的 Skill 放在隐藏目录下，Agent 自己扫描不到，只看到一个 `janus-skill-router`（[`skill/router.rs`](../../backend/crates/janus-library/src/skill/router.rs)）。

- 它的描述是 Agent 唯一一直看得到的部分，所以先写何时读它，再尽量多列名字和描述片段。各家对描述有长度上限，超过会被拒绝或截断。
- 正文是目录：不大时逐行列出每个 Skill；大了只列名字，描述放进 `catalog.txt` 让 Agent 用 grep 找，读一次的开销就不随资源库增长。
- 被读过的会话越多排得越前，放不下时先保住常用的。
- 作者标了「只在点名时使用」的照样列出、加上标注：资源库的 Skill 不进 Agent 的 `/` 菜单，藏起来就点不到了。

**使用次数**从工具调用里认出：读了某个 Skill 的 `SKILL.md` 才算，读目录不算（[`skills_read`](../../backend/crates/janus-library/src/skill/router.rs)）。资源库按会话计数，同一个会话读几次算一次。

**改进提示**指出描述太短、没写何时用、太长或和别的太像（[`skill_hints`](../../backend/crates/janus-library/src/skill/quality.rs)）。这是启发式判断，会误报，所以只提示，不拦保存。

<a id="mcp_router"></a>
## MCP 路由

每个 Run 有自己的 `janus-mcp-router`（[`McpRouter`](../../backend/crates/janus-session/src/router/mod.rs)）。不管背后有多少服务器，Agent 只看到三个工具：`find_tools` 找，`call_tool` 调用一个，`run_code` 用脚本调用几个。背后有什么，写在它的自我介绍（MCP 的 `instructions`）和 `find_tools` 的说明里（[`router/say.rs`](../../backend/crates/janus-session/src/router/say.rs)）。

- **用到才启动，同一个 Run 共用一个**，闲置一阵停掉，下次调用再启动。所以会记状态的服务器（浏览器、终端），状态在这个 Run 的会话之间共享。Run 停止、失败或中断时全部停掉；交付后留着，供用户接着提要求。
- **看介绍、找工具不用启动服务器**：每个服务器记着上次列出的工具（名片，[`Card`](../../backend/crates/janus-library/src/mcp/cards.rs)），只有从没列过的，或名片里找不到要调用的工具时，才启动去问。
- **添加或修改后先准备一次**（[`Library::warm_mcp`](../../backend/crates/janus-library/src/mcp/cards.rs)）：把包下载好、写下名片，命令写错或密钥不对当场就能看到。
- **工具执行的时限短于 Agent 自己的超时**，Agent 收到的是路由的回答。启动服务器的时间不算在内，所以要靠上面的准备让启动够快。超时和取消都会通知服务器停下。
- 命令启动的服务器在自己的隔离环境里运行，工作目录是 Run 的；URL 服务器由 Janus 连接（[`Backend::start`](../../backend/crates/janus-library/src/mcp/open.rs)）。
- 每次真实调用记一条事件，写明谁调用了什么、多久、怎样结束，不记参数。

Agent 的逐个工具确认只管得到这三个工具，分不出背后是哪一个。经 MCP 写的文件也不在 Agent 上报的编辑里，越界提醒看不到。

<a id="mcp_eras"></a>
### 新旧两种服务器

MCP 从 `2026-07-28` 起没有 `initialize` 和会话，每个请求自己带上版本和客户端信息。Janus 两种都会说，管家连接的账号也走同一个入口。SSE 只有旧版。

- **第一次问，之后照着说。** 准备服务器时先问 `server/discover`，再决定用哪一种，结果记在名片的 `era` 里；名片按定义的版本存，所以改了命令或地址会重新问。没有这一项的旧名片，第一次用到时补上。
- **认定新版要有明确的回答**（[`era::discovered`](../../backend/crates/janus-library/src/mcp/era.rs)）：列出的版本里有 `2026-07-28`，不看错误码和文字像不像。没有回答不算旧版的证据，因为第一次 `npx` 可能要下载几分钟。
- **记下的会过时**：`npx`、`uvx` 和远程服务器升级时，定义不变。照记下的方式启动时，第一个请求不会改动任何东西；回应对不上就重新问，改写记录，这次使用照常完成。要登录、服务器出错、命令不存在，都不算对不上。
- **工具调用不重复执行。** 只有服务器在执行之前就拒绝了的调用，才在重新判断之后再发一次。
- 新版服务器在调用中途要信息时，Janus 只给得出工作目录；要用户填写或要调用模型的，告诉 Agent 服务器要什么（[`era::answered`](../../backend/crates/janus-library/src/mcp/era.rs)）。
- 新版的工具列表按服务器给的有效期重新读，找不到要调用的工具时也重读，不订阅它的变更通知。

<a id="mcp_router_code"></a>
### 代码模式

`run_code` 让 Agent 写一段 JavaScript，一次调用几个工具，只交回需要的部分（[`Sessions::run_code`](../../backend/crates/janus-session/src/router/code.rs)）。

- 脚本在单独的程序 `janus-code-mode` 里跑，没有文件、网络、子进程和定时器，能碰到的只有这个会话的工具；每次调用和 `call_tool` 走同一条路，照样有记录。
- 调用次数、并发、时间、内存和交回的长度都有上限（[`Limits`](../../backend/crates/janus-code-mode/src/lib.rs)）。
- 找不到这个程序时报错，不改用别的程序。服务只在自己旁边找它，两者一起构建和安装。
- 带 `code.js` 的 Skill 可以在脚本里当函数调用。跑通的脚本能用 `save_as` 存成这样的 Skill，**不经用户确认**，从下一个 Run 起给所有人用；重名的拒绝，不覆盖。
