# 安全边界：网络与设备

本文说明 Janus 在网络上暴露了什么、谁能访问：监听地址和看板令牌、配对的浏览器和手机、本机应用用的本机令牌，客户端经 HTTP 读 Run 的文件时的限制，以及 Agent 发布的页面（Artifacts）怎样打开。Agent 的隔离和凭据见[安全边界](20261031-security.md)，运行组件等外部来源见[安全边界：运行组件与外部来源](20261213-security_sources.md)，接口的鉴权见 [HTTP API](../interfaces/20261031-http_api.md)。

## 导航

- [网络暴露](#network_exposure)：新增监听或改看板令牌时阅读。
- [配对的设备](#paired_devices)：修改 Web 客户端和手机的配对、设备令牌或鉴权规则时阅读。
- [本机令牌](#local_token)：修改本机应用和命令行怎样证明自己是本机时阅读。
- [客户端读 Run 的文件](#run_files)：新增或修改经 HTTP 读文件的接口时阅读。
- [Artifacts](#artifacts)：修改 Agent 发布的页面怎样存、怎样读、在应用里怎样打开时阅读。

<a id="network_exposure"></a>
## 网络暴露

- 服务默认只监听 `127.0.0.1:7878`（`JANUS_ADDR`）。
- 「设置 › 手机访问」打开后，服务在所有接口的同一端口上再监听一份（`http/lan.rs`，双栈的 `[::]`，没有 IPv6 时 `0.0.0.0`），供局域网和 tailnet 里的手机访问。这扩大了信任边界，见 [ADR：手机在局域网里扫码配对后访问 Janus](../decisions/20261126-lan_access_pairing.md)。
  - 默认关闭，只有本机应用能打开，开关存在 `configs` 的 `phone_access` 一行。
  - macOS 把连接交给绑定得最具体的地址，本机的请求仍到回环监听。
  - 关掉时停止接受连接，关闭空闲连接，结束这个监听上打开的事件流。
  - 通配地址覆盖换 Wi-Fi、Tailscale 连上或断开后的新地址，不用重新绑定。
  - macOS 防火墙打开时，第一次会询问是否允许 Janus 接受传入连接。防火墙按二进制记住回答，每次构建出来的服务都算新的，所以测试里的服务只在 `[::1]` 上监听手机访问（`JANUS_LAN_HOST`，见[配置项](../interfaces/20261031-configuration.md)），不再每测一次弹一次；默认的「所有接口」只核对监听地址的选择（`janus_devices::lan::addrs`）。
- 使用前提：可信的网络是用户的局域网（家里、公司）和用户自己的 tailnet；在外面一律经 Tailscale，Janus 不直接暴露在外网，用户不做端口转发。局域网监听据此按来源过滤：只接受私有网络（`10/8`、`172.16/12`、`192.168/16`、链路本地，IPv6 的唯一本地和链路本地）和 Tailscale（`100.64.0.0/10`、`fd7a:115c:a1e0::/48`）的连接，来自公网地址的返回 403 并断开（`devices::network_of`）。
- 明文只在局域网段内：经局域网地址访问时，同一网段里能抓包的人能看到请求、设备令牌和编辑器里的凭据，可以冒充那台设备；经 Tailscale 时由 WireGuard 加密。明确接受这一风险，应用里写明只在可信的网络上打开、在外面经 Tailscale，怀疑泄露时在 Mac 上取消那台设备的配对。不用自签名 HTTPS 的理由见 ADR。
- 服务对 `/api/`、`/mcp/`、`/oauth/`、`/artifact/` 以外的路径返回 Web 客户端的文件（编译时嵌进二进制，只读，见 [Web 客户端](../architecture/20261126-web.md#serving)），不要设备 cookie；这些文件不含数据，数据只经 `/api/`。
- 除本机应用外，每个 `/api/*` 请求都要带配对得到的设备 cookie，见[配对的设备](#paired_devices)。本机应用要带 Janus home 里的本机令牌，见[本机令牌](#local_token)。局域网监听上没有「本机应用」：即使请求自称来自 `127.0.0.1`、带着本机令牌，也要 cookie。
- 把 `JANUS_ADDR` 改为非回环地址时，同样只有带设备 cookie 的请求能用接口（本机应用的判断还要求对方地址是回环地址）；但看板 MCP 端点也随之暴露在网络上，所以不要这样做，要手机访问时用开关。
- 看板 MCP 端点的 URL 带令牌，防止其他 Run 和本机其他进程误用；它不是面向网络的认证机制，所以 MCP 端点只在回环监听上提供，局域网监听上返回 404。登录回来的 `/oauth/` 和 Agent 发布的页面 `/artifact/`（见 [Artifacts](#artifacts)）也是这样。令牌的随机密钥取自 `/dev/urandom`，读不到时负责人的会话不启动，不退回到可猜测的时间戳和进程号。
- 读文件的接口只给一个 Run 点名的或 Janus 为它存的文件，见[客户端读 Run 的文件](#run_files)；Janus home 中的数据库和凭据不能通过它们读取。选择目录用系统的文件夹选择框，服务不提供目录浏览接口。
- 看板 MCP 的 URL 中的令牌由 Run 的随机密钥和 `who` 派生，每个会话只能以自己的身份访问看板，见[看板 MCP 工具](../interfaces/20261031-board_mcp.md#transport)。对话没有看板：对话中数字员工的令牌只能调用 Artifacts 的工具和它的 MCP 路由（打开了 `proposeEmployees` 的还能调用 `list_employees` 和 `propose_employees`，见[数字员工文件](20261031-security.md#employee_files)），调用看板的工具返回「没有这个工具」，不能借看板编排子任务或冒充负责人。

<a id="paired_devices"></a>
## 配对的设备

Web 客户端（本机浏览器里的，或局域网里手机上的）先配对才能用接口，规则在 `janus-devices` 包：`backend/crates/janus-devices/src/lib.rs` 和 `guard.rs` 的 `guard`，接口见 [HTTP API](../interfaces/20261031-http_api.md#devices)。

- **配对码**：只有本机应用能取（`POST /api/devices/pairing`），在「设置 › 手机访问」显示成二维码。一次有效，5 分钟内过期，10 个字符（小写字母和数字，去掉了易混的 `0`、`o`、`1`、`l`、`i`，共 31 个，约 50 位），同时开着的最多 8 个。连续 5 次配错，所有开着的配对码一起作废，只能在 Mac 上重新显示。配对码只在内存里，服务重启就失效。
- **设备令牌**：配对成功时，设备拿到 32 字节的随机令牌（取自 `/dev/urandom`），放在 cookie `janus_device` 里：`HttpOnly`（页面的脚本读不到）、`SameSite=Strict`（别的网站发起的请求不带）、`Path=/`，有效期 400 天；没有 `Secure`，因为局域网是 HTTP。Janus 只保存令牌的 SHA-256，每台设备一个 `0600` 文件，放在 `data/secrets/devices/<id>.json`，令牌不进数据库、日志和事件。最近使用时间每 10 分钟最多写一次。
- **鉴权（`guard`）**：
  - 本机应用照旧放行，条件是：从回环监听进来、对方地址是回环地址、`Host` 是回环名字、请求不带 `Origin` 和 `Sec-Fetch-Site`，并且带着本机令牌（见下一节）。
  - Web 客户端的静态文件（非 `/api` 路径）和 `POST /api/devices/claim` 不要 cookie。
  - 其他 `/api/*` 请求没有有效的 cookie 时返回 401。
  - 浏览器发出的修改类请求（不是 `GET`、`HEAD`、`OPTIONS`），`Origin` 的主机和端口必须等于 `Host`；没有 `Origin` 时，`Sec-Fetch-Site` 只能是 `same-origin` 或 `none`。不满足时返回 403，这一条防 CSRF。
  - DNS 重绑定的页面拿不到设备 cookie，因为 cookie 只属于 Janus 自己的地址，所以它的请求都是 401。
  - Vite 开发服务器的代理保留浏览器的 `Host`，能通过同源检查。
- **配对的设备不能做的**：
  - 读写本机环境、「试命令」。
  - 取配对码、取消配对。
  - 拨手机访问的开关。
  - 管家的全部接口。
  - 读反馈问题时附上的日志（`POST /api/feedback/logs`）。
  - 把数字员工恢复到旧版本（`POST /api/employees/{id}/history/{version}/restore`），历史能看。
  
  这些都返回 403，只能在 Mac 上做。限制写在路由表里（`janus_kernel::http::app_only` 层，挂在这些路由旁边，路由在 `backend/src/api/mod.rs` 或功能包的 `api.rs`；管家的路由在 `backend/crates/janus-steward/src/api.rs` 里整组挂上它），不在处理函数里各自判断；`devices/tests.rs` 用配对的手机和本机上配对的网页逐个请求它们，断言都被拒绝。其余操作和 Mac 应用相同，包括在编辑器里读 MCP 的值和 Agent 的环境变量（见[凭据保存](20261031-security.md#secrets)）。
- **吊销**：只有本机应用能取消设备的配对，配对的设备不能（403），包括它自己。取消后令牌立即失效，这台设备打开的事件流（`/api/stream`、`/api/runs/{id}/stream`）随即断开。关掉手机访问时，局域网监听上的事件流也断开。

<a id="local_token"></a>
## 本机令牌

本机上的程序不带 `Origin` 就能通过上一节「本机应用」的前四条，Janus 自己启动的 Agent 也一样。所以本机应用还要带一把令牌，只有读得到 Janus home 的程序拿得到。规则在 `devices.rs` 的 `local_token` 和 `http.rs` 的 `from_local_app`，取舍见 [ADR：本机程序带 Janus home 里的令牌才算本机应用](../decisions/20261205-local_token.md)。

- **生成**：服务第一次启动时取 32 字节随机数（`/dev/urandom`），以十六进制写进 `data/secrets/local-token`（`0600`）；之后每次启动沿用，文件缺失或内容不对时重新生成。怀疑泄露时删掉它、重启 Janus。
- **使用**：Mac 应用和 `janus` 命令每次请求时从 Janus home 读它，放在 `Authorization: Bearer` 里，服务按常量时间比较。令牌不进日志、事件、SQLite 和接口的返回值，不经环境变量和命令行参数传递。
- **没带或不对**：按浏览器处理，没有设备 cookie 就是 401。`devices/tests.rs` 用不带令牌和带错令牌的请求逐个请求设置、管家和本机环境的接口，断言都被拒绝。
- **挡得住的**：Agent 直接 `curl` 本机接口，或在自己的隔离 HOME 里运行 `janus` 命令（那里没有 `~/.janus`）。
- **挡不住的**：Agent 用完整路径读 Janus home 里的令牌文件。Janus 没有操作系统级的沙箱，隔离 HOME 只决定工具默认去哪里找（见[本机环境](20261031-security.md#host_env)），这和 Agent 能读 `data/secrets/` 下的其他凭据是同一类风险，明确接受；Agent 自己的权限模式是另一道线。

<a id="run_files"></a>
## 客户端读 Run 的文件

客户端显示的文档、diff、图片和运行组件日志都经 HTTP 读（没有本机磁盘的 Web 客户端也要看），接口在 `backend/crates/janus-view/src/files.rs`（运行组件日志在 `backend/crates/janus-agents/src/api.rs`），格式见 [HTTP API](../interfaces/20261031-http_api.md#run_files_read)。它们不扩大能读的范围，只读这个 Run 点名的或 Janus 为它存的文件；路径先解析符号链接，再按解析后的位置判断：

- `GET /api/runs/{id}/doc`：Run 视图 `docs` 里存在的 Markdown 文件（交付物、子任务输出、事件里提到的 `.md`），或这个 Run 自己的输出（`engine::record::is_output`，并且在这个 Run 的数据目录下）。别的 Run 的输出、工作目录里没有被提到的文件、非 Markdown 文件都拒绝。
- `GET /api/runs/{id}/doc/asset`：上面某个文档里的链接或图片从文档所在目录解析出的那个文件，而且只能是图片（PNG、JPEG、GIF、WebP、SVG，按解析后的文件名）或 Markdown 文件。链接指到哪里由写文档的 Agent 决定，所以最多能读到这个 Run 的文档链到的图片和 Markdown。
- 以上两个接口在 Janus home 里只给这个 Run 自己的东西：它的工作目录（worktree、对话的目录）、它的输出和图片；数据库、凭据、别的 Run 的目录都拒绝，即使被事件提到。
- `GET /api/runs/{id}/image`：贴进这个 Run 的图片（`Layout::is_attachment`，并且在这个 Run 的数据目录下）。
- `GET /api/runs/{id}/diff` 和 `POST /api/runs/{id}/diff/message`：这个 Run 自己的 diff 输出。
- `GET /api/runtimes/{id}/log`：`logs/runtimes/<id>.log`，`id` 必须是 Janus 运行的组件（`codex`、`claude`、`pi`），不从请求拼路径。

这些范围对每个能调用接口的客户端都一样：本机应用，以及已配对的设备（Web 客户端，包括局域网里的手机）也能读到，见[网络暴露](#network_exposure)。

<a id="artifacts"></a>
## Artifacts

Agent 用 `publish_artifact` 发布的页面（HTML 和它用到的文件）在用户的浏览器里打开，外面是 Janus 的外壳，页面里的脚本会运行；用户在外壳里写的评论和填的表单不经本机令牌发回 Agent。这扩大了信任边界，见 [ADR：Agent 发布 Artifacts](../decisions/20261209-agent_artifacts.md)、[ADR：Artifact 的文件可以从会话的工作目录读](../decisions/20261217-artifact_files_from_workdir.md)、[ADR：Artifact 默认在浏览器里打开](../decisions/20261209-artifacts_in_browser.md) 和 [ADR：在浏览器的页面上评论 Artifact](../decisions/20261209-artifact_page_comments.md)。规则在 `backend/crates/janus-library/src/artifacts/mod.rs` 和 `backend/src/api/artifacts.rs`（外壳和放进页面的脚本在 `backend/crates/janus-assets/artifact_frame/`）。

- **存**：文件随工具调用传进来，或从同一个 Artifact 的上一版带过来，或由编排器按 `files[].from` 从会话的工作目录读（`source`）。`from` 只读工作目录里的普通文件：相对路径按工作目录解析，绝对路径必须在工作目录里；任何一段不能是 `..`、不能以 `.` 开头（`.env`、`.git/` 读不到）；工作目录和目标都解析符号链接后，目标必须还在工作目录里，也不能有隐藏的部分，指到外面的链接退回；有不止一个名字的文件（硬链接，`nlink` 大于 1）也退回，它和所链的文件分不出来，那个文件可能在工作目录外面或是隐藏的，要发布就先复制成一个新文件；超过 16 MiB 的先看大小就退回，不读，读的时候也最多读到上限多一个字节（文件可能还在被写）；一次发布从工作目录读的文件，读完一个就算一次个数和总量，超过版本的上限时立即退回，不再读后面的。工作目录以外的路径一律不读，没有开关放开，本机环境挡住的目录不能借发布绕过。明确接受两点：Agent 的原生模式禁止它读工作目录里某个不隐藏的文件时，它能借发布读到（现有的 Agent 都不做这种限制）；检查和打开文件之间路径被换成符号链接，只有工作目录里的 Agent 自己做得到（硬链接按打开的文件核对，换了也挡得住），而它本来就能读那些文件。页面里的路径只能是相对路径，不能有 `..`、绝对路径或隐藏的部分；单个文件不超过 16 MiB，一个版本不超过 64 MiB、255 个文件。每个版本写进这个 Run 的数据目录 `artifacts/<id>/v<n>/`，写好后不再改。`id` 由 Janus 随机生成。
- **地址**：每个版本一个地址 `/artifact/<owner>/<id>/<artifact>/<version>/<token>/`（外壳，页面的文件在它下面的 `<path>`；`owner` 是 `run` 或 `solo`，和记录的归属不一致时 404），`token` 是本机令牌、Run 或 Solo 的 id、Artifact 和版本一起的 SHA-256 的前 16 字节：只打开这一版，推不回本机令牌，不另存。地址经 `GET /api/runs/{id}/artifacts/{artifact}/{version}/link`（Solo 的在 `/api/solos/{id}/…`）拿，这个接口挂 `app_only`，配对的设备返回 403；事件、视图和全局事件流里都没有地址。外壳只写「已有新版本」，不给别的版本的地址。
- **读**：`/artifact/` 不要令牌和 cookie，地址就是钥匙；`janus_devices::guard` 只在回环监听上、只对本机地址放行，局域网的监听返回 404。地址不对、路径不是普通的相对路径、解析符号链接后不在版本目录里时一律 404。响应带 `Content-Security-Policy: sandbox allow-scripts allow-forms allow-popups allow-modals allow-downloads`（不给 `allow-same-origin`，页面是不透明的源，读不到 Janus 源下的 cookie 和存储）、`X-Content-Type-Options: nosniff`、`Referrer-Policy: no-referrer`（加载 CDN 时不把地址带出去）、`Access-Control-Allow-Origin: *`（页面的脚本读同一版的文件）和 `Cache-Control: no-store`。
- **外壳**：外壳是 Janus 自己的页面，在 Janus 的源上，不调用 `/api/`、不用设备 cookie，不加载任何外部资源。响应的 CSP 是 `default-src 'none'`，脚本和样式只认这次响应的 nonce，只能嵌同源的 `<iframe>`、只能请求同源，`frame-ancestors 'none'` 让别的页面嵌不了它。Agent 的页面在它的 `<iframe>` 里（带同样的 `sandbox`），是不透明的源，读不到外壳的 DOM、存储和 cookie，也不能让外壳跳转。外壳的 `localStorage` 存着没发出的评论和页面用 `janus.save` 存的状态。
- **放进页面的脚本**：服务 HTML 文件时 Janus 在页面开头放进一段脚本，它和页面在同一个沙箱里，权限不比页面多；它只用 `postMessage` 和外壳来往，外壳只认来自那个 `<iframe>` 的消息。页面的脚本可以改它、伪造评论的位置，最坏是位置写错；评论的文字只在外壳里写。页面交上来的表单和 `janus.submit` 的数据先列在外壳的待发送里，用户点「发给 Agent」才发出。
- **发评论**：`POST` 到外壳的地址，地址就是钥匙，另外要求 `Origin` 是 `http://<Host>`，也就是外壳自己：页面在 `<iframe>` 里发的请求带 `Origin: null`，别的网站带它自己的源，都返回 403。消息像用户在对话里发的一样进入目标 Run 的负责人或 Solo 的会话。
- **页面碰不到 Janus**：页面没有本机令牌；它向 `/api/` 发的请求被浏览器当作别的网站发的：设备 cookie 是 `SameSite=Strict`，不会带上，`/api/` 不给跨源读取，改动类请求带 `Origin: null` 被拒；`/mcp/` 的地址要令牌。
- **打开**：Agent 发布后应用自动在系统浏览器里打开，卡片的「打开」也是。应用里没有内嵌的网页视图，Agent 的脚本不在应用进程里运行。
- **明确接受**：页面可以加载外部的脚本、样式和图片，也可以向外部地址发请求；这和 Agent 本身能联网是同一类风险，外壳写明页面可能联网。拿到地址的人能读那一版页面、往负责人或 Solo 的会话里发评论，直到本机令牌换掉；地址只在本机的浏览器历史里。
