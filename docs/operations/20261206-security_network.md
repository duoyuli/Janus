# 安全边界：网络

本文说明 Janus 在网络上暴露了什么、谁能访问：监听地址和看板令牌、给别的设备看 Artifact 的那个监听、本机应用用的本机令牌，客户端经 HTTP 读 Run 的文件时的限制，以及 Agent 发布的页面（Artifacts）怎样打开。Agent 的隔离和凭据见[安全边界](20261031-security.md)，运行组件等外部来源见[安全边界：运行组件与外部来源](20261213-security_sources.md)，接口的鉴权见 [HTTP API](../interfaces/20261031-http_api.md)。

## 导航

- [网络暴露](#network_exposure)：新增监听、修改请求的鉴权或看板令牌时阅读。
- [别的设备](#other_devices)：修改局域网和 Tailscale 里的设备能打开什么、怎样监听时阅读。
- [本机令牌](#local_token)：修改本机应用和命令行怎样证明自己是本机时阅读。
- [客户端读 Run 的文件](#run_files)：新增或修改经 HTTP 读文件的接口时阅读。
- [Artifacts](#artifacts)：修改 Agent 发布的页面怎样存、怎样读、在应用里怎样打开时阅读。

<a id="network_exposure"></a>
## 网络暴露

- 服务有两个监听。Janus 自己的默认在 `127.0.0.1:7878`（`JANUS_ADDR`），只给这台 Mac 用，下面几条说的是它；同一端口的 `[::1]` 也由它回答，这样 `localhost` 到的是 Janus 自己。另一个在所有网卡上，只有 Artifact 页面，见[别的设备](#other_devices)。没有供手机用的客户端，也不配对，取舍见 [ADR：去掉手机访问](../decisions/20261222-remove_phone_access.md)。
- 每个请求先过 `backend/crates/janus-access/src/guard.rs` 的 `guard`，按路径分：
  - `/api/`：只回答本机应用，其他一律 401，见[本机令牌](#local_token)。浏览器里的网页都得到 401：它们带 `Origin` 或 `Sec-Fetch-Site`，也没有令牌；把自己的域名改绑到 `127.0.0.1` 的网页，`Host` 也不是回环名字。
  - `/mcp/`：看板 MCP 端点和 MCP 路由，凭地址里的令牌，见下。
  - `/oauth/`（登录回来）和 `/artifact/`（Agent 发布的页面，见 [Artifacts](#artifacts)）：由这台 Mac 上的浏览器打开，不带本机令牌，凭地址里的 `state` 或 `token`；对方地址不是回环地址时返回 404。别的设备打开 `/artifact/` 走的是另一个监听。
  - 其他路径：404。
- 不要把 `JANUS_ADDR` 改为非回环地址：`/api/`、`/oauth/` 和 `/artifact/` 在这个监听上仍只回答回环地址，看板 MCP 端点却会暴露在网络上。让别的设备看 Artifact 不用改它。
- 看板 MCP 端点的 URL 带令牌，防止其他 Run 和本机其他进程误用；它不是面向网络的认证机制。令牌的随机密钥取自 `/dev/urandom`，读不到时负责人的会话不启动，不退回到可猜测的时间戳和进程号。
- 读文件的接口只给一个 Run 点名的或 Janus 为它存的文件，见[客户端读 Run 的文件](#run_files)；Janus home 中的数据库和凭据不能通过它们读取。选择目录用系统的文件夹选择框，服务不提供目录浏览接口。
- 看板 MCP 的 URL 中的令牌由 Run 的随机密钥和 `who` 派生，每个会话只能以自己的身份访问看板，见[看板 MCP 工具](../interfaces/20261031-board_mcp.md#transport)。对话没有看板：对话的令牌只能调用 Artifacts 的工具和它的 MCP 路由（项目里的对话还能用 `recall`、`remember` 读写这个项目的记忆；打开了 `proposeEmployees` 的还能调用 `list_employees` 和 `propose_employees`，见[数字员工文件](20261031-security.md#employee_files)），调用看板的工具返回「没有这个工具」，不能借看板编排子任务或冒充负责人。

<a id="other_devices"></a>
## 别的设备

局域网和 Tailscale 里的设备能用浏览器打开 Artifact 页面，不配对、不登录，只能看，见 [ADR：Artifact 页面能从别的设备打开](../decisions/20261223-artifacts_on_other_devices.md)。规则在 `backend/crates/janus-access/src/other_devices.rs`，路由在 `backend/src/api/other_devices.rs` 的 `pages`。

- **监听**：绑定 `[::]`（没有 IPv6 时 `0.0.0.0`），端口和 Janus 自己的相同。本机发到 `127.0.0.1` 和 `localhost` 的请求仍进原来的监听；本机用自己的局域网地址打开时，和别的设备一样对待。
- **上面有什么**：只有外壳、`.versions` 和页面的文件。`/api/`、`/mcp/`、`/oauth/`、给别的设备用的链接（`.devices`）和其他路径都没有路由，返回 404，带着本机令牌、把 `Host` 写成回环名字也一样。新接口默认就不在这里；要加进来先写 ADR。
- **凭什么打开**：地址里的钥匙，和本机的同一把。没有、不对、换成别的 Artifact 或版本的，都是 404。不看来源的网段。
- **只能看**：`CameFrom::may_comment` 决定能不能把评论和表单发给 Agent，别的设备不能：外壳不显示「评论」和「待发送」，`POST` 返回 403。要放开时只改这一处，并先更新 ADR。
- **开关**：「设置 › 通用 › 在别的设备上看 Artifact」，默认打开。关掉时，`PUT /api/other-devices` 返回之前监听已经关闭。
  存下的设置读不出来时当作关掉，并写明原因。
- **占不满 Janus**：谁都能连上这个监听，所以同时最多 64 个连接，多的排队；30 秒没有收发的断开。连接再多，本机的应用和 Agent 也不受影响，只是别的设备要等。
- **端口被占**：Janus 照常启动，原因写在设置和拿链接的地方，下次打开这些地方时再试。
- **macOS 防火墙**：第一次监听时系统可能询问是否允许传入连接。被拦时 Janus 用系统自带的 `socketfilterfw` 读出来，写明去哪里放行；只读，不改防火墙的设置。
- **明确接受**：流量是 HTTP 明文，局域网里能抓包的人看得到页面和地址；拿到链接的人能看这个 Artifact 的每一版，不能单独收回；IPv6 地址可能从公网连得到，这时只靠钥匙。

反例在 `backend/src/tests/flow/artifacts.rs` 的 `other_devices_view_an_artifact_and_reach_nothing_else`。

<a id="local_token"></a>
## 本机令牌

`/api/` 只回答本机应用：Mac 应用、`janus` 命令，以及用户自己写的带着令牌的脚本。规则在 `backend/crates/janus-access/src/guard.rs` 的 `from_local_app` 和 `lib.rs` 的 `local_token`，取舍见 [ADR：本机程序带 Janus home 里的令牌才算本机应用](../decisions/20261205-local_token.md)。以下条件都满足才算：

- 对方地址是回环地址，`Host` 是回环名字（`127.0.0.1`、`localhost`、`[::1]`）；
- 请求不带 `Origin` 和 `Sec-Fetch-Site`（浏览器会给网页的请求加上）；
- `Authorization: Bearer` 里带着本机令牌。前面几条本机上的任何程序都做得到，Janus 自己启动的 Agent 也一样，令牌只有读得到 Janus home 的程序拿得到。

令牌的规则：

- **生成**：服务第一次启动时取 32 字节随机数（`/dev/urandom`），以十六进制写进 `data/secrets/local-token`（`0600`）；之后每次启动沿用，文件缺失或内容不对时重新生成。怀疑泄露时删掉它、重启 Janus。
- **使用**：Mac 应用和 `janus` 命令每次请求时从 Janus home 读它，服务按常量时间比较。令牌不进日志、事件、SQLite 和接口的返回值，不经环境变量和命令行参数传递。
- **没带或不对**：401，没有别的凭据可以代替。`backend/src/api/access_tests.rs` 用不带令牌和带错令牌的请求、网页发来的请求逐个请求设置、管家和本机环境的接口，断言都被拒绝。
- **挡得住的**：Agent 直接 `curl` 本机接口，或在自己的隔离 HOME 里运行 `janus` 命令（那里没有 `~/.janus`）。
- **挡不住的**：Agent 用完整路径读 Janus home 里的令牌文件。Janus 没有操作系统级的沙箱，隔离 HOME 只决定工具默认去哪里找（见[本机环境](20261031-security.md#host_env)），这和 Agent 能读 `data/secrets/` 下的其他凭据是同一类风险，明确接受；Agent 自己的权限模式是另一道线。

<a id="run_files"></a>
## 客户端读 Run 的文件

客户端显示的文档、diff、图片和运行组件日志都经 HTTP 读，接口在 `backend/crates/janus-view/src/files.rs`（运行组件日志在 `backend/crates/janus-agents/src/api.rs`），格式见 [HTTP API](../interfaces/20261031-http_api.md#run_files_read)。它们不扩大能读的范围，只读这个 Run 点名的或 Janus 为它存的文件；路径先解析符号链接，再按解析后的位置判断：

- `GET /api/runs/{id}/doc`：Run 视图 `docs` 里存在的 Markdown 文件（交付物、子任务输出、事件里提到的 `.md`），或这个 Run 自己的输出（`engine::record::is_output`，并且在这个 Run 的数据目录下）。别的 Run 的输出、工作目录里没有被提到的文件、非 Markdown 文件都拒绝。
- `GET /api/runs/{id}/doc/asset`：上面某个文档里的链接或图片从文档所在目录解析出的那个文件，而且只能是图片（PNG、JPEG、GIF、WebP、SVG，按解析后的文件名）或 Markdown 文件。链接指到哪里由写文档的 Agent 决定，所以最多能读到这个 Run 的文档链到的图片和 Markdown。
- 以上两个接口在 Janus home 里只给这个 Run 自己的东西：它的工作目录（worktree、对话的目录）、它的输出和图片；数据库、凭据、别的 Run 的目录都拒绝，即使被事件提到。
- `GET /api/runs/{id}/image`：贴进这个 Run 的图片（`Layout::is_attachment`，并且在这个 Run 的数据目录下）。
- `GET /api/runs/{id}/diff` 和 `POST /api/runs/{id}/diff/message`：这个 Run 自己的 diff 输出。
- `GET /api/runtimes/{id}/log`：`logs/runtimes/<id>.log`，`id` 必须是某种 Agent 的 id（它的运行组件）或 `computer-use`（Codex 操作电脑的程序），不从请求拼路径。

和其他 `/api/` 接口一样，它们只回答[本机应用](#local_token)。

<a id="artifacts"></a>
## Artifacts

Agent 用 `publish_artifact` 发布的页面（HTML 和它用到的文件）在用户的浏览器里打开，外面是 Janus 的外壳，页面里的脚本会运行；用户在外壳里写的评论和填的表单不经本机令牌发回 Agent。这扩大了信任边界，见 [ADR：Agent 发布 Artifacts](../decisions/20261209-agent_artifacts.md)、[ADR：Artifact 的文件可以从会话的工作目录读](../decisions/20261217-artifact_files_from_workdir.md)、[ADR：Artifact 默认在浏览器里打开](../decisions/20261209-artifacts_in_browser.md) 、[ADR：在浏览器的页面上评论 Artifact](../decisions/20261209-artifact_page_comments.md)、[ADR：在 Artifact 的外壳里切换版本](../decisions/20261223-artifact_versions_in_the_frame.md)和 [ADR：Artifact 页面能从别的设备打开](../decisions/20261223-artifacts_on_other_devices.md)。规则在 `backend/crates/janus-library/src/artifacts/mod.rs` 和 `backend/src/api/artifacts.rs`（外壳和放进页面的脚本在 `backend/crates/janus-assets/artifact_frame/`）。

- **存**：文件随工具调用传进来，或从同一个 Artifact 的上一版带过来，或由编排器按 `files[].from` 从会话的工作目录读（`source`）。`from` 只读工作目录里的普通文件：相对路径按工作目录解析，绝对路径必须在工作目录里；任何一段不能是 `..`、不能以 `.` 开头（`.env`、`.git/` 读不到）；工作目录和目标都解析符号链接后，目标必须还在工作目录里，也不能有隐藏的部分，指到外面的链接退回；有不止一个名字的文件（硬链接，`nlink` 大于 1）也退回，它和所链的文件分不出来，那个文件可能在工作目录外面或是隐藏的，要发布就先复制成一个新文件；超过 16 MiB 的先看大小就退回，不读，读的时候也最多读到上限多一个字节（文件可能还在被写）；一次发布从工作目录读的文件，读完一个就算一次个数和总量，超过版本的上限时立即退回，不再读后面的。工作目录以外的路径一律不读，没有开关放开，本机环境挡住的目录不能借发布绕过。明确接受两点：Agent 的原生模式禁止它读工作目录里某个不隐藏的文件时，它能借发布读到（现有的 Agent 都不做这种限制）；检查和打开文件之间路径被换成符号链接，只有工作目录里的 Agent 自己做得到（硬链接按打开的文件核对，换了也挡得住），而它本来就能读那些文件。页面里的路径只能是相对路径，不能有 `..`、绝对路径或隐藏的部分；单个文件不超过 16 MiB，一个版本不超过 64 MiB、255 个文件。每个版本写进这个 Run 的数据目录 `artifacts/<id>/v<n>/`，写好后不再改。`id` 由 Janus 随机生成。
- **地址**：每个版本一个地址 `/artifact/<owner>/<id>/<artifact>/<version>/<token>/`（外壳，页面的文件在它下面的 `<path>`；`owner` 是 `run` 或 `solo`，和记录的归属不一致时 404），`token` 是本机令牌、Run 或 Solo 的 id、Artifact 和版本一起的 SHA-256 的前 16 字节：一把钥匙只开一版，换个版本号、换个 Artifact 都是 404，推不回本机令牌，不另存。应用经 `GET /api/runs/{id}/artifacts/{artifact}/link`（Solo 的在 `/api/solos/{id}/…`）拿最新一版的地址，它和其他 `/api/` 接口一样只回答本机应用；事件、视图和全局事件流里都没有地址。
- **切换版本**：外壳和 `…/<token>/.versions` 列出同一个 Artifact 每一版的地址，所以拿到一版地址的人能看它的每一版；不列别的 Artifact，也不列别的任务或对话的。这些地址只给外壳：两个响应都不带 `Access-Control-Allow-Origin`，浏览器不让页面和别的网站读；请求带着 `Origin` 而它不是外壳自己的（页面是 `null`）时返回 403。页面知道的只有自己这一版的地址，由它推不出别的版本的。
- **Janus 自己发布的一页**：交付时没解决的问题由 Janus 列成一页（[没解决的问题那一页](../domains/20261209-artifacts.md#issues_page)），走同样的存储、地址、沙箱和外壳。写进去的问题和理由来自 Agent，按文字转义，不当 HTML。负责人不能给它发新版本。用户在上面的回复和其他页面的表单一样，只是给负责人的一条消息，不能改问题的状态，也不能合并。
- **读**：`/artifact/` 不要本机令牌，地址就是钥匙，本机和[别的设备](#other_devices)都一样。地址不对、路径不是普通的相对路径、解析符号链接后不在版本目录里时一律 404。响应带 `Content-Security-Policy: sandbox allow-scripts allow-forms allow-popups allow-modals allow-downloads`（不给 `allow-same-origin`，页面是不透明的源，读不到 Janus 源下的存储）、`X-Content-Type-Options: nosniff`、`Referrer-Policy: no-referrer`（加载 CDN 时不把地址带出去）、`Access-Control-Allow-Origin: *`（页面的脚本读同一版的文件，只有页面的文件带它）和 `Cache-Control: no-store`。
- **外壳**：外壳是 Janus 自己的页面，在 Janus 的源上，不调用 `/api/`，不加载任何外部资源。响应的 CSP 是 `default-src 'none'`，脚本和样式只认这次响应的 nonce，只能嵌同源的 `<iframe>`、只能请求同源，`frame-ancestors 'none'` 让别的页面嵌不了它。Agent 的页面在它的 `<iframe>` 里（带同样的 `sandbox`），是不透明的源，读不到外壳的 DOM、存储和 cookie，也不能让外壳跳转。外壳的 `localStorage` 存着没发出的评论和页面用 `janus.save` 存的状态，都是每版各一份：旧版的页面写不到新版的状态。
- **放进页面的脚本**：服务 HTML 文件时 Janus 在页面开头放进一段脚本，它和页面在同一个沙箱里，权限不比页面多；它只用 `postMessage` 和外壳来往，外壳只认来自那个 `<iframe>` 的消息。页面的脚本可以改它、伪造评论的位置，最坏是位置写错；评论的文字只在外壳里写。页面交上来的表单和 `janus.submit` 的数据先列在外壳的待发送里，用户点「发给 Agent」才发出。
- **发评论**：只在这台 Mac 上能发，别的设备得到 403。`POST` 到外壳的地址，地址就是钥匙，另外要求 `Origin` 是 `http://<Host>`，也就是外壳自己：页面在 `<iframe>` 里发的请求带 `Origin: null`，别的网站带它自己的源，都返回 403。消息像用户在对话里发的一样进入目标 Run 的负责人或 Solo 的会话。
- **页面碰不到 Janus**：页面没有本机令牌；它向 `/api/` 发的请求带不上令牌，还带着 `Origin` 或 `Sec-Fetch-Site`，一律 401；`/mcp/` 的地址要令牌。
- **打开**：Agent 发布后应用自动在系统浏览器里打开，卡片的「打开」也是。应用里没有内嵌的网页视图，Agent 的脚本不在应用进程里运行。
- **明确接受**：页面可以加载外部的脚本、样式和图片，也可以向外部地址发请求；这和 Agent 本身能联网是同一类风险，外壳写明页面可能联网。拿到地址的人能读那个 Artifact 的每一版，直到本机令牌换掉；在这台 Mac 上还能往负责人或 Solo 的会话里发评论。从别的设备打开另有几条，见[别的设备](#other_devices)。
