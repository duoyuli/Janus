# ADR：Artifact 默认在浏览器里打开，发布后自动打开

- 状态：部分被取代（superseded），记录于 2026-12-09。第 5 条中「写意见」打开应用窗口的部分已被 [ADR：在浏览器的页面上评论 Artifact](20261209-artifact_page_comments.md) 取代：地址打开 Janus 的外壳，意见在页面上写，应用的窗口删掉；第 1、2 条里「一版的地址只能看这一版」和应用按版本拿地址的部分，已被 [ADR：在 Artifact 的外壳里切换版本](20261223-artifact_versions_in_the_frame.md) 取代；地址只在本机打得开，已被 [ADR：Artifact 页面能从别的设备打开](20261223-artifacts_on_other_devices.md) 取代；其余仍然有效。本 ADR 取代 [ADR：Agent 发布 Artifacts](20261209-agent_artifacts.md) 的第 3、4 条：页面不再只经应用转发，而是有一个能在浏览器里打开的地址。
- 相关文档：[Artifacts](../domains/20261209-artifacts.md)、[安全边界：Artifacts](../operations/20261206-security_network.md#artifacts)、[HTTP API：Artifacts](../interfaces/20261031-http_api.md#artifacts)。

## 背景

2026.12.09.4 的 Artifact 只能在 Mac 应用的窗口里看：读页面文件的接口要本机令牌，窗口用自定义协议 `janus-artifact://` 由应用代为读取。用户试用后要求页面默认用自己的浏览器打开，Agent 发布后自动打开。

浏览器没有本机令牌，把令牌放进地址又会让页面的脚本读到它：本机令牌能以应用的身份做任何事。所以浏览器要的是一个只能读这一版页面的地址。

## 决策

1. **一个版本一个地址**：`/artifact/<run>/<artifact>/<version>/<token>/index.html`。`token` 是本机令牌、Run、Artifact 和版本一起的 SHA-256 的前 16 字节，不另存，服务重启后不变；它只打开这一版，猜不出别的版本的地址，也推不回本机令牌。
2. **地址只给应用**：应用用 `GET /api/runs/{id}/artifacts/{artifact}/{version}/link`（`app_only`）拿地址；配对的设备拿不到，事件和视图里也没有它。
3. **只在本机打开**：`/artifact/` 和 `/oauth/` 一样只在回环监听上、只接受本机地址的请求，局域网的监听返回 404。地址不对和文件不存在一样返回 404。
4. **响应**：沿用沙箱 CSP（不给 `allow-same-origin`，页面是不透明的源，读不到 Janus 源下的 cookie 和存储）和 `nosniff`；另加 `Referrer-Policy: no-referrer`，页面从 CDN 加载东西时不把地址带出去；`Access-Control-Allow-Origin: *`，页面的脚本能读同一版里的文件；`Cache-Control: no-store`。
5. **应用的做法**：Agent 发布后，应用从全局事件流收到 `artifact.published`（通知带着 `artifact` 和 `version`），拿到地址就在系统浏览器里打开。卡片上「打开」在浏览器里打开；「写意见」打开应用的窗口，窗口加载的是同一个地址，旁边有版本选择和写意见的输入框。应用里的自定义协议和带令牌读文件的接口删除。

## 取舍

- **地址就是钥匙**：拿到地址的人能读这一版页面，直到本机令牌换掉。地址只在本机的浏览器历史里，局域网和手机都打不开。页面本来就是给用户看的，泄露的只是这一页。明确接受。
- **页面和 Janus 同一个主机和端口**：沙箱 CSP 让页面成为不透明的源，读不到 Janus 源下的 cookie 和 `localStorage`。页面向 `/api/` 发请求时，浏览器把它当作别的网站：设备 cookie 是 `SameSite=Strict`，不会带上；`/api/` 不给跨源读取，读不到返回；改动类的请求带着 `Origin: null`，被拒绝。页面没有本机令牌，以应用的身份什么也做不了。
- **以 `/` 开头的路径会失效**：页面放在 `/artifact/…/<token>/` 下，`/style.css` 会指到 Janus 的根目录。工具说明要求按相对路径引用、不以 `/` 开头。
- **每次发布都打开浏览器**：值班或团队里的协作者在夜里发布时也会打开一个标签页。应用没在运行时不打开，重新连上时不补开错过的。

## 后果

- 删除 `GET /api/runs/{id}/artifacts/{artifact}/{version}/{*path}`、应用的 `janus-artifact://` 协议处理和 `API.file`。
- 全局事件流的 `event` 通知对 `artifact.published` 多带 `artifact` 和 `version`。
- 地址的派生和响应头在 `backend/src/api/artifacts.rs`，只在本机打开的检查在 `devices::guard`。
