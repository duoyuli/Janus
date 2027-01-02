# 安全边界：网络

Janus 在网络上暴露什么、谁能访问，以及 Agent 发布的页面怎样打开。别的边界见[安全边界](20261031-security.md)，为什么只给本机用见[决策：Janus 只给这台电脑用](../decisions/20261223-local_only.md)，Artifact 为什么能给别的设备看见[决策：Artifact](../decisions/20261223-artifacts.md#other_devices)。

<a id="network_exposure"></a>
## 两个监听

- Janus 自己的监听默认在 `127.0.0.1:7878`，只给这台 Mac。每个请求先过 [`guard`](../../backend/crates/janus-access/src/guard.rs)，按路径分：`/api/` 只回答带[本机令牌](#local_token)的程序；`/mcp/` 凭地址里的会话令牌；其余只有登录回来的 `/oauth/` 和 `/artifact/`，凭地址里的钥匙，而且只回答回环地址。
- Mac 上另有一个监听在所有网卡上，只有 Artifact 页面，见[别的设备](#other_devices)。Windows 上没有，只监听本机。
- 不要把 `JANUS_ADDR` 改成非回环地址：看板的 MCP 端点会暴露到网络上，它的令牌只用来分清会话，不是给网络用的认证。让别的设备看 Artifact 不用改它。
- 会话令牌由任务的密钥和席位派生，会话不能冒充别人；对话和值班的令牌用不了看板的工具。密钥取自系统随机源，取不到就不启动，不退回能猜到的值。

<a id="local_token"></a>
## 本机令牌

算「本机应用」要同时满足三条（[`from_local_app`](../../backend/crates/janus-access/src/guard.rs)）：来自回环地址，`Host` 也是回环名字；没有浏览器才会加的 `Origin` 和 `Sec-Fetch-Site`；带着 `data/secrets/local-token` 里的令牌。所以网页和 Agent 直接 `curl` 都得到 401。

- 令牌在第一次启动时生成，之后沿用（[`Access::local_token`](../../backend/crates/janus-access/src/lib.rs)）。怀疑泄露时删掉文件、重启 Janus。
- 它不进日志、事件、数据库和接口返回值，也不经环境变量和命令行参数传递。
- **明确接受**：Agent 用完整路径读得到这个文件，和 Janus home 里的其他凭据一样。

<a id="other_devices"></a>
## 别的设备

局域网和 Tailscale 里的设备拿到链接就能在浏览器里看 Artifact 页面，不配对、不登录，一直开着，应用里不能关掉（[为什么](../decisions/20261223-artifacts.md#other_devices)）。链接怎样给出见 [Artifact](../domains/20261209-artifacts.md#other_devices)。

- **Windows 上还没有这项。** [`Features::other_devices`](../../backend/crates/janus-base/src/sys/features.rs) 为假，不监听，两个应用和 Artifact 页面都不提它。原因见[决策](../decisions/20261223-artifacts.md#other_devices)。
- 这个监听只装 Artifact 页面的路由（[`pages`](../../backend/src/api/other_devices.rs)），别的路径没有路由，带着本机令牌也一样是 404。新接口默认就不在上面，要加先写决策。
- 只能看页面，不能评论，也看不到已有的评论和 Agent 的名字。发给 Agent 的话会让它在这台 Mac 上动手，而链接会被转发，还是明文传输。这些路由（[`this_mac`](../../backend/src/api/artifacts/frame.rs)）不在这个监听上，不靠逐条判断。
- **不想让别的设备连进来，只能用 macOS 的防火墙拦。** 打开防火墙，在「系统设置 › 网络 › 防火墙 › 选项」里把 `janus-server` 设为阻止传入连接。对正在运行的服务立即生效，本机照常用，重启 Janus、换成同一个签名的新版本之后仍然拦着（macOS 27.3 上实测）。
- 端口被占不影响 Janus 启动，原因写在 Artifact 的链接那里，下次去看链接时再试一次（[`OtherDevices::listen`](../../backend/crates/janus-access/src/other_devices.rs)）。
- 连接有上限，闲置的会断开，免得网络上的人占满 Janus 能打开的文件。
- **明确接受**：流量是 HTTP 明文，局域网里能抓包的人看得到页面和地址；拿到链接的人能看这个 Artifact 的每一版，不能单独收回；IPv6 地址可能从公网连得到，这时只靠钥匙。

<a id="run_files"></a>
## 经 HTTP 读文件

客户端读文档、图片、diff 和日志的接口（[`files.rs`](../../backend/crates/janus-view/src/files.rs)）只给任务点名的文件和 Janus 为它存的文件。先解析符号链接，再判断位置；Janus home 里只有这个任务自己的目录能读，数据库、凭据和别的任务的目录都拒绝，事件里提到也不行。链接指到哪里由写文档的 Agent 决定，所以从文档链出去的只给图片和 Markdown。Agent 提到的文档和文档里的链接如果在另一台电脑上（`\\server\share\…`），连在不在都不去查，因为查一下 Windows 就会向那台电脑登录；任务自己就在那里工作时除外。

<a id="artifacts"></a>
## Artifact 页面

Agent 发布的页面带着脚本在用户的浏览器里运行，外面是 Janus 的外壳。隔离靠下面几条（[`artifacts/mod.rs`](../../backend/src/api/artifacts/mod.rs)）：

- **页面碰不到 Janus**。它在没有 `allow-same-origin` 的沙箱里，是不透明的源，读不到外壳的内容、存储和别的版本的地址，也调不了 `/api/`。应用里不打开它们，应用的网页视图[只画图](#diagrams)。
- **地址就是钥匙**。每一版的钥匙由本机令牌派生（[`page_token`](../../backend/src/api/artifacts/mod.rs)），推不回令牌，也推不出别的版本；本机令牌换掉才失效。地址不进事件和视图。外壳知道每一版的地址，所以这些响应不许跨源读取。
- **评论只归外壳**。读写评论、看源代码、对比和导出还要另一把钥匙（[`frame_key`](../../backend/src/api/artifacts/mod.rs)），由本机令牌另外派生，写在外壳自己的 HTML 里：页面读不到外壳，知道自己的地址也推不出它。写入还只认外壳自己的源，别的网站拿到钥匙也写不了。
- **自带的库和页面一样在沙箱里**。`_lib/` 下的文件只在知道页面地址时给，对每一页都相同，不含任何人的数据，所以能缓存一小时（[`library`](../../backend/src/api/artifacts/mod.rs)）。
- **话由用户发**。外壳只听自己这个 iframe 的消息。页面交上来的表单先列在评论里，用户点了才发给 Agent；页面只知道图钉在哪，不知道评论写了什么。Janus 放进页面的脚本和页面权限一样，最坏是评论的位置写错。
- **发布只读工作目录**。`from` 只能是工作目录里不隐藏的普通文件；指到外面的链接和硬链接都退回，因为它们可能是目录外的文件（[`source`](../../backend/crates/janus-library/src/artifacts/mod.rs)）。没有放开的开关，本机环境里不带的路径不能借发布绕过。
- Janus 自己发布的「没解决的问题」走同样的存储和沙箱，里面的 Agent 文字按文字转义。
- **明确接受**：Agent 的权限模式不让它读的工作目录文件，能借发布读到；检查和打开文件之间，在工作目录里干活的 Agent 能把路径换成指到外面的链接，它本来就读得到那些文件。
- **明确接受**：页面能加载外部资源、向外部发请求，和 Agent 本身能联网是同一类风险；在这台 Mac 上拿到地址的程序能打开外壳、取得钥匙，也就能给 Agent 发评论。

<a id="diagrams"></a>
## 应用里画图的网页视图

两个应用各有一个不显示的网页视图，只用来把 Mermaid 代码画成图片（[为什么](../decisions/20270101-diagrams.md)）。代码是 Agent 写的，可能带着恶意，靠下面几条隔开：

- **只打开 Janus 自己的一页**（[`diagram.html`](../../backend/crates/janus-artifact-kit/page/diagram.html)），由应用带着本机令牌取来，再交给网页视图：Mac 上它没有源，Windows 上放在一个不存在的地址下。页面不知道令牌和服务的地址。
- **代码当成数据交给库**，不拼进网页或脚本；Mermaid 用它的 `strict` 级别，不执行点击和标签里的 HTML。
- **什么都连不上**：内容安全策略只许页面里写着的脚本和样式，图片、字体和请求都拦下；第一次打开之后的跳转和新窗口也都拒绝。所以画一张图不会告诉任何网站它被看过。
- 不留浏览数据（Windows 的网页视图运行时要用的文件放在 `tmp/webview`），出来的只有一张图片，点不了。代码的长度和画的时间有上限，超过就显示源码，并关掉那个网页进程。
- **明确接受**：Mermaid 或系统的网页引擎有漏洞时，恶意的代码能在网页进程里运行；那里有系统自己的沙箱，也没有可拿的东西。
