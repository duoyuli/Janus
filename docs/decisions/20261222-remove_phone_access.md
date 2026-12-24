# ADR：去掉手机访问，Janus 只给这台 Mac 用

- 状态：部分被取代（superseded），记录于 2026-12-22。第 2 条的「只有一个监听」和第 4 条里 `/artifact/` 只对回环地址放行，已被 [ADR：Artifact 页面能从别的设备打开](20261223-artifacts_on_other_devices.md) 取代；其余仍然有效，配对和网页客户端没有恢复。用户在同一天确认整个功能删除，不留开关，也不隐藏入口。整篇取代下面四份 ADR：
  - [ADR：Web 客户端用 TypeScript、Vite 和 Preact，由 Janus 服务提供](20261126-web_client.md)；
  - [ADR：手机在局域网里扫码配对后访问 Janus](20261126-lan_access_pairing.md)；
  - [ADR：MCP 的值和 Agent 的环境变量也给配对的设备](20261126-credentials_to_paired_devices.md)；
  - [ADR：Web 客户端只做手机上的跟进和解卡](20261129-minimal_web_client.md)。
- 信任边界：收窄。少了局域网监听、设备凭据和一类能读凭据的客户端，没有新增。
- 相关文档：[安全边界：网络暴露](../operations/20261206-security_network.md#network_exposure)、[安全边界：本机令牌](../operations/20261206-security_network.md#local_token)、[ADR：本机程序带 Janus home 里的令牌才算本机应用](20261205-local_token.md)、[Artifact 页面测试](../operations/20261206-e2e_tests.md#browser_e2e)、[微信](../domains/20261206-steward_wechat.md)。

## 背景

2026-11-26 起，手机可以在局域网或 tailnet 里扫码配对，用浏览器打开 Janus。2026-11-29 起，这个 Web 客户端只做两件事：看任务进行到哪了，回答让任务停下来的请求。

为这两件事，Janus 一直带着一整套只有它用的东西：第二个客户端和它的构建（npm、Vite、Preact），局域网监听和按来源过滤，配对码、设备 cookie 和吊销，同源检查，设置里的「手机访问」一栏，以及 CI、打包和端到端测试里各自的一步。它也是 Janus 唯一对网络开放的入口：在局域网里走明文 HTTP，被盗的设备 cookie 能读到全部凭据，这两项是当时明确接受的风险。

后来管家接入了微信。人在外面时，管家把提问、批准、失败和交付发到微信，用户回一句话，管家就替他回答，手机上不用装东西，Mac 也不用对局域网开放。两条路做的是同一件事。

2026-12-22 用户在确认项目改版的方案时提出，把手机访问从这个版本全部去掉，并确认是整个功能删除。改版要重做任务、对话和设置的页面，留着 Web 客户端就要再跟一遍。

## 决策

1. **删除 Web 客户端**：`frontend/web/` 整个目录、把它嵌进 `janus` 的构建步骤，以及 `just web`、`web-dev`、`test-web`、`e2e-web`。服务不再提供页面，没有路由的路径返回 404。
2. **删除局域网监听和配对**：服务只有一个监听，默认在 `127.0.0.1:7878`。删掉手机访问的开关、`/api/phone-access`、`/api/devices*`、全局事件流的 `devices` 通知、`JANUS_LAN_HOST`、配对码、设备 cookie，以及只为浏览器做的同源检查。
3. **`/api/` 只回答本机应用**：请求来自回环地址，`Host` 是回环名字，不带 `Origin` 和 `Sec-Fetch-Site`，并带着[本机令牌](20261205-local_token.md)，否则一律 401。没有第二种客户端，所以也不再区分「哪些接口只给本机应用」。`JANUS_ADDR` 改成非回环地址时，其他设备同样用不了 `/api/`。
4. **浏览器能打开的只剩两类地址**：登录回来的 `/oauth/` 和 Agent 发布的 `/artifact/`，只对回环地址放行，凭地址里的 `state` 或 `token`。`/mcp/` 仍用自己的令牌。
5. **读凭据的两个接口不变，读的人变少**：`GET /api/library/mcp/{id}/draft` 和 `GET /api/agents/{id}/env` 又只给本机应用。
6. **`janus-devices` 改名 `janus-access`**：它只剩本机令牌和鉴权，服务对象是 `Access`，没有自己的路由。
7. **升级时清掉旧数据**：[数据版本 131](../architecture/20261031-data_model.md#migrations) 删掉 `configs` 里的 `phone_access` 一行和 `data/secrets/devices/` 目录，已经配对的设备随之失效。
8. **Artifact 页面的浏览器测试留下**：它测的是 Artifact 的外壳和评论，不是 Web 客户端，搬到 `backend/e2e/browser/`，用 `just e2e-browser` 单独跑，`just e2e` 里是「Artifact 页面测试」一步。npm 包从此只用来跑这组测试，不进 `janus`，构建和打包都不需要它。

## 取舍

- **与关掉入口、留下代码相比**：开关本来就默认关闭，隐藏它不会少掉任何维护，监听和鉴权的代码仍要跟着每次改动核对。以后真的要做手机端，也要按那时的产品重新设计，不会照这一份恢复。
- **与只留局域网接口、去掉网页相比**：没有客户端用它，只剩下风险。
- **在外面能做的变少**：没连微信的用户离开 Mac 后看不到进展，也回答不了请求。连了微信的，验收、要打开链接的表单和看完整的过程仍要回到 Mac 上。明确接受。
- **其他系统上的浏览器也打不开 Janus 了**：Web 客户端还顺带让 Intel Mac 和其他系统上的浏览器能连到 Janus。这不是它的目标，不为此保留。

## 后果

- 「手机访问」页、设置里的那一栏、README 里的手机一节和它的截图都删掉。用过它的用户升级后，手机上的页面打不开，不用做别的。
- CI 没有 Web 客户端的任务，打包不需要 Node.js。开发时只有跑 Artifact 页面测试要用 Node.js 和 npm。
- 本机上直接请求接口的脚本和测试只有一种办法：带本机令牌。没带或不对就是 401，没有设备 cookie 这条退路。
- 「客户端只展示、状态在服务端算」仍然有效，理由不再是两个客户端要一致，而是规则只写一份，见 [ADR：由事件推导的状态只在服务端算](20261223-data_and_state.md#derived_state)。
- 想再让别的设备连进来，要先写新的 ADR，重新定鉴权和传输加密。
