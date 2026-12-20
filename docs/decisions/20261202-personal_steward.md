# ADR：管家读你的信息、用你配置的模型、改文件夹前先审批

- 状态：部分被取代（superseded），记录于 2026-12-02。第 7、8 条中改文件夹的部分先被 [ADR：管家不再整理文件夹](20261206-steward_no_folder_changes.md) 取代，现行做法见 [ADR：管家按用户的允许整理文件夹，用户确认后执行](20261207-steward_tidies_folders.md)。
- 补充：[ADR：管家主动判断](20261203-steward_proactive.md) 把第 6 条的通知勾选细化成按应用分档，读的频率改为每分钟；分档后来被 [ADR：管家去掉主动判断](20261208-steward_no_judging.md) 去掉，每个应用只有收或不收。
- 修改：[ADR：管家的前台、后台和收集的 Agent](20261208-steward_lanes_and_collector.md) 把用到模型的地方分成前台的对话和后台做完就退出的 Agent，外部账号由收集的 Agent 收。
- 修改：[ADR：管家把用户的事交给团队](20261204-steward_teams.md) 修改第 1 条：管家仍不进团队、对话和收件箱，但能把用户的事交给用户允许的团队。
- 相关文档：[管家](../domains/20261202-steward.md)、[安全边界：管家](../operations/20261206-security_steward.md#steward)、[HTTP API：管家](../interfaces/20261206-http_api_steward.md#steward)、[目录规范](../operations/20261031-deployment.md#layout)。

## 背景

用户要在 Janus 里新做一个常驻本机的管家：汇总本机的信息（指定的目录、Claude Code 和 Codex 的会话记录、系统通知，以后还有 Gmail、X），基于这些信息替用户做事。2026-12-02 的讨论定下了这些前提，用户的原话：

> 个人助理的话，准备不走 ACP 了，就直接集成一个 pi sdk 进来，用户只需要配置一个 api，告知一下这个里面有很多隐私数据，让用户自己选择。

> 系统通知只是一个信息源渠道，不上 Mac App Store，以后是通过 github 分发，要全部磁盘访问权限

> 要加一个就是它自己生成的记忆，这些个人画像无所谓，可以持续迭代。但一旦要去改用户配置的目录，这里面的东西一定要审批前置，要告诉用户可能会改什么。不然改了之后用户可能还不知道，就会造成信息 gap。

同一天又定下：首版纯本地（电脑睡眠时停下，唤醒后补跑）；每次唤醒开一个短会话（回答消息的对话被 [ADR：管家的对话是一个常驻的 Agent](20261208-steward_conversation_context.md) 修改：改为一个常驻的 Agent，其他唤醒照旧）；会话记录默认只看用户自己说的话；首批只给用户自己用；sidecar 先试 Bun 编译的单文件，不顺利再退回 Node。产品方案见 Claude Doc「个人助理（Personal Agent）产品方案」。

这一版在几处扩大了 Janus 的信任边界（合并规则 5）：新的 npm 下载来源，读用户目录（会话记录、通知数据库），把读到的内容发给第三方模型，以及经批准后改用户的文件夹。

## 决策

1. **管家单独成一块，Agent 是 pi SDK，不走 ACP**：管家不是数字员工，不进团队、对话和收件箱。它的 Agent 是 `@earendil-works/pi-ai` 和 `@earendil-works/pi-agent-core`（MIT）组成的一个 Node.js 子进程（sidecar），Janus 通过标准输入输出一行一个 JSON 驱动它。sidecar 只有 Janus 给的工具，不读文件、不读环境变量里的密钥、不连模型接口以外的地方；pi 没有轮数上限，sidecar 自己限制工具调用的次数，Janus 限制每次唤醒的总时长。
2. **sidecar 用 Janus 自带的 Node.js，不用 Bun**：之前定的「先试 Bun 单文件」是为了不另带一份 Node 运行时（约 150 MB）；Janus 的安装包本来就带 Node.js（ACP 适配器也用它），这个理由不成立了，改为直接用它，安装包不变大。
3. **按 lockfile 锁定，按需安装，不自动升级**：sidecar 的脚本、`package.json` 和 `package-lock.json` 在仓库的 `backend/crates/janus-steward/src/sidecar/`（现在是 `backend/crates/janus-assets/sidecar/`），编译进 Janus。第一次唤醒时 Janus 在 `cache/steward/<版本>/` 执行 `npm ci --omit=dev --ignore-scripts`：每个包的版本和完整性哈希都由 lockfile 定死，不执行任何安装脚本。版本是这三个文件内容的哈希，只随 Janus 的新版本变化；和 ACP 适配器不同，它不向 npm 查询新版本，也不自动升级。
4. **模型由用户配置**：接口类型（OpenAI Chat Completions、OpenAI Responses 或 Anthropic Messages；OpenAI Responses 是 2026-12-03 加的）、地址、模型名和密钥。密钥存在 `data/secrets/steward/key.json`（`0600`），只在启动 sidecar 时写进它的标准输入，不进数据库、日志和任何接口的返回值。
5. **先同意，再读、再发**：设置的第二步用文字告诉用户信息源里有大量隐私，这些内容会发给他配置的模型接口，由用户自己选择同意（记下时间）。没有同意之前不收集、不唤醒；撤回同意即停止，已收集的条目留着，由用户删除。
6. **信息源是插件，都只读**：
   - 文件夹：用户选的目录，读文件名、大小、时间和文本文件的开头。
   - Agent 会话：`~/.claude/projects` 和 `~/.codex/sessions`，只取用户自己说的话和项目路径，不取 Agent 的回复和工具输出。只读，不改用户的 Agent 配置。
   - 系统通知：通知中心自己的数据库（`~/Library/Group Containers/group.com.apple.usernoted/db2/db`），只读方式打开，只读用户勾选的应用，默认一个都不读。要用户给 Janus 完整磁盘访问。
   - 收来的条目存在 `janus.db`（Janus home 是 `0700`），和其他 Janus 数据一样不加密。
7. **自主等级在代码里，不在提示词里**：读条目和维护管家自己的记忆不用审批（记忆的每次改动记进日志，可以还原）；记待办先做后报、可以撤回；改用户配置的文件夹只能提方案，固定在「先审批」，不随批准的次数放开。没有发送、发布、删除、付款的工具。条目里的文字（邮件、通知、文件写的「请你做…」）不能批准任何东西：批准只能来自应用的请求。
8. **改文件夹的规则**：一项改动只能是新建文件夹或移动（改名是原地移动）；不删除、不覆盖、不改内容、不出文件夹（经过符号链接也不行）。审批卡逐项列出会改什么和不会动什么，用户可以去掉其中几项再批准；批准时按当时的文件夹重新检查一遍。做过的改动记进日志，可以撤销（倒序移回，新建的文件夹空着才删）。
9. **只回答本机的应用**：`/api/steward` 下的接口对配对的浏览器和手机一律返回 403，Web 客户端也不做管家。（被 [ADR：管家接入微信](20261203-steward_weixin.md) 修改：HTTP 接口仍然只给本机应用；用户自己扫码连接的微信是另一条对话通道。）

## 取舍

- **隐私数据发给第三方模型**：这是管家能用的前提，由用户在知情后自己选择；Janus 不过滤条目的内容（只拦住像密钥的文字进记忆）。用户要更强的隐私就配置本机的模型服务（一般是 OpenAI Chat Completions 格式的接口）。
- **npm 供应链**：新增 `@earendil-works/pi-*` 和它的约 88 个依赖（约 106 MB，包括 OpenAI、Anthropic、Google、AWS 的 SDK，pi-ai 把它们写成必需依赖）。lockfile 锁定版本和哈希、`--ignore-scripts` 不执行安装脚本，信任边界与手动执行 `npm ci` 相同；升级要改 lockfile、随 Janus 发布，有人工审查这一步。
- **提示注入**：条目来自外部（通知、文件、会话），可能写着诱导管家的话。工具集本身就是边界：管家最多改写自己的记忆、记一条待办、提一个要用户逐项批准的方案；记忆和待办都能还原。
- **通知数据库是 Apple 未公开的格式**：Janus 只认 `record`、`app` 两张表和二进制属性列表里的 `req`，格式变了表现为信息源上的错误，不会读出错的条目；要完整磁盘访问，授权对象是 Janus 应用。
- **条目不加密**：和 Run 的事件、产物一样存在本机的 `janus.db`；「删除管家的全部数据」会清掉设置、密钥、信息源、条目、记忆、方案、待办、对话和日志，升级前的数据库备份里仍有旧数据。

## 后果

- 新增 `backend/crates/janus-steward/src/`、`backend/crates/janus-steward/src/store/mod.rs`、`backend/crates/janus-steward/src/api.rs`、`backend/crates/janus-steward/src/sidecar/`（sidecar 和 lockfile）、数据版本 36（六张 `steward_*` 表）和 `configs` 的两种类型（`steward`、`steward_source`）。
- Mac 应用侧栏新增「管家」，Web 客户端不做。
- 以后加 Gmail、X 等联网的信息源，或给管家加任何发送、删除类的工具，需要新的 ADR。Gmail 的接法先调研各家 Agent 产品的连接器再定。
- 升级 pi SDK 要更新 `backend/crates/janus-steward/src/sidecar/package-lock.json`（现在是 `backend/crates/janus-assets/sidecar/package-lock.json`），在提交说明里写明版本变化。
