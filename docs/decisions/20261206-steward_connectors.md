# ADR：管家的连接器走远程 MCP

- 状态：部分被取代（superseded），记录于 2026-12-06。第 1 条里 GitHub 和 Gmail 的登录方式、取舍里的「不用 IMAP 收 Gmail」已被 [ADR：GitHub 用 Janus 自己的 OAuth 应用，Gmail 用应用专用密码走 IMAP](20261206-connector_sign_in.md) 取代（superseded）；第 5 条的「永远不读」已被 [ADR：管家去掉「永远不读」](20261207-steward_no_never_read.md) 取代（superseded）；第 4 条「收按配方」、第 5 条的跨来源去重、按原因列的预览和读过连接器内容只能起草，以及取舍里「用户自己加的服务器首期不定时收」，已被 [ADR：管家的前台、后台和收集的 Agent](20261208-steward_lanes_and_collector.md) 取代（superseded）：外部账号由收集的 Agent 按「想收什么」收；其余不变。
- 补充：[ADR：管家读你的信息、用你配置的模型、改文件夹前先审批](20261202-personal_steward.md) 第 6 条写明「联网信息源要新 ADR」，本文就是那一份。
- 相关文档：[管家：连接器](../domains/20261206-steward_sources.md#connectors)、[安全边界：管家的连接器](../operations/20261206-security_steward.md#steward_connectors)、[HTTP API：管家](../interfaces/20261206-http_api_steward.md#steward)。

## 背景

管家的信息源原来都在本机：文件夹、Agent 会话、系统通知。用户要它也能读 Gmail、Notion、GitHub，以后还有 Hotmail、个人博客和用户自己提供的 MCP。2026-12-06 用户的原话：

> 如果有公开的连接器协议是最好的，尽量去复用社区优秀的实现，尽量不要自己造轮子

> 首期就主要支持 github / gmail / notion 这些，看看个人信息怎么在这个大染缸里面做好。

> 另外这里应该也要支持用户自己去添加 mcp，再想想这个怎么加进去，仅支持远程 http/sse 这种

Claude 的 Connectors、ChatGPT 的自定义连接器、Gmail、Notion 和 GitHub 的官方接入都是 MCP。方案稿和交互稿当天给用户看过，用户同意按交互稿做，待定问题都取推荐答案。

这一版扩大了 Janus 的信任边界（合并规则 5）：Janus 主动连第三方的服务器，保存这些服务的登录凭据，回环监听上新开一条浏览器能直接访问的 OAuth 回调路由，并把从这些服务读到的内容发给用户配置的模型。

## 决策

1. **连接器就是远程 MCP 服务器。** 首期只连远程服务器（Streamable HTTP，连不上再试 SSE），不在本机启动任何进程。三个预设都用官方服务器：
   - GitHub：`https://api.githubcopilot.com/mcp/`，用户粘贴细粒度的个人访问令牌，请求带 `X-MCP-Readonly: true`。GitHub 的 OAuth 不给第三方客户端用。
   - Gmail：Google 的 `https://gmailmcp.googleapis.com/mcp/v1`，用户自建 Google 的「桌面应用」OAuth 客户端，Janus 只请求 `gmail.readonly` 和 `openid email`。Janus 不注册自己的 Google 客户端：`gmail.readonly` 是受限范围，要过 CASA 审核。
   - Notion：`https://mcp.notion.com/mcp`，OAuth，客户端靠动态注册（DCR）得到。
   - 用户自己加的：填 https 地址（只有回环地址可以用 http），或粘贴 `.mcp.json`，只接受其中的 http 和 sse 条目。有 OAuth 的走 OAuth，没有的填一个 header 的值。
2. **复用社区实现。** OAuth 的发现、动态注册、PKCE 和刷新用 rmcp 3.11.0 的 `auth`（Apache-2.0，官方 Rust SDK），在 `Cargo.lock` 里锁定版本；MCP 的传输沿用资源库已有的客户端（`orchestrator::mcp_client`）。Janus 自己只写两件事：按配方「收」，和回答时「查」。
3. **只读。** 只有服务器标了 `readOnlyHint` 的工具能打开，会改东西或没说明的一律锁住。只读是服务器自己说的，Janus 核实不了，界面写明这一点。
4. **「收」按配方，「查」只在回答时。** 三个预设各有一份配方，定时调只读工具，把结果写成条目（标题、正文的前 1500 字、时间、原文链接）。第一遍收最近 7 天、最多 200 条，之后往回多看 30 分钟、按键去重。默认范围窄：GitHub 只收提到你、请你审、指派给你、你参与的通知；Gmail 只收「主要」和你发出的；Notion 只收你最近看过或改过的页。用户自己加的服务器首期只「查」：回答用户消息的唤醒有 `source_tools` 和 `use_source_tool` 两个工具，用户勾选的只读工具才能调，计入每次唤醒的查找次数上限，回答下面写明查了哪个来源几次。
5. **在大染缸里护住隐私。**
   - 「永远不读」对所有连接器生效：验证码和登录提醒、密码重置和安全提醒、银行支付和账单默认挡住；含证件号、银行卡号的只收标题。用户可以加发件人、域名和关键词。挡住和跳过的内容只在本机留标题和原因，不进条目，不发给模型。
   - 跨来源去重：连了 GitHub 或 Notion，Gmail 就跳过它们发来的通知邮件，每条规则都能改回「两边都收」。
   - 收之前先预览：按当前设置，最近 7 天会收进多少、跳过多少，按原因分开列。
   - 「管家认得的你」：连上时从各服务读出用户的身份（GitHub 的登录名、Notion 的名字、Gmail 的邮箱），用户还能自己加。
   - 读过连接器内容的唤醒，写出的派活只是草稿（沿用 `StewardState.outside`）。
6. **凭据只在本机。** 令牌、header 的值、OAuth 客户端和刷新令牌存在 `data/secrets/steward/sources/<id>.json`（`0600`），不进数据库、日志和接口返回值；访问令牌只在内存里。移除连接器时删掉它的条目、跳过记录和凭据；Wiki 里引用过的摘录留着。服务那边的授权要用户自己撤销，界面写明在哪里撤销。
7. **OAuth 回调只在回环监听上。** 浏览器回到 `GET /oauth/steward/callback`，局域网监听上返回 404，对方地址不是回环地址也返回 404。这条路由不要本机令牌（浏览器没有），只认 Janus 发出的、10 分钟内有效、用一次就作废的 `state`，令牌交换还要过 PKCE。重定向地址是 `http://127.0.0.1:<端口>/oauth/steward/callback`。

## 取舍

- **不用 IMAP 收 Gmail。** 应用专用密码对用户更省事，但要在本机跑一个只读 IMAP 的 MCP 服务器，首期定了只连远程，IMAP 和国内邮箱放到第二期。代价是用户要自建 Google 客户端，大约 5 分钟；同意屏幕不「发布为正式」时，刷新令牌 7 天就失效，引导里写明。
- **不用 Airbyte、托管的聚合服务或逐个服务写驱动。** Airbyte 要带 Python 运行时，面向企业；托管聚合会让数据多经过一家；逐个写驱动就是造轮子。
- **用户自己加的服务器首期不定时「收」。** 定时巡读要让模型挑工具、按原文摘录核对，首期只查和读资源，界面上的「也定时看一遍」先不开。
- **「提到我的 Notion 页」首期不做。** Notion 的 MCP 没有按提及过滤的工具，首期收最近看过或改过的页和收藏的页。

## 后果

- 新依赖 rmcp（`auth`，用 native-tls 的 reqwest）和它带进来的 `oauth2`。
- 新的网络出口：三家官方服务器、用户填的服务器，以及它们的 OAuth 服务器。
- 回环监听上多一条不要本机令牌的路由，只做 OAuth 回调。
- `JANUS_CONNECTORS_URL` 只给测试用：设了以后，预设连 `<它>/<预设名>`，用默认值时凭据不会发到明文地址。
