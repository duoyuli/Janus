# ADR：GitHub 用 Janus 自己的 OAuth 应用，Gmail 用应用专用密码走 IMAP

- 状态：已采纳（accepted），记录于 2026-12-06。
- 取代：[ADR：管家的连接器走远程 MCP](20261206-steward_connectors.md) 第 1 条里 GitHub 和 Gmail 的登录方式，以及取舍里的「不用 IMAP 收 Gmail」。那份 ADR 的其他决策不变。
- 相关文档：[管家：连接器](../domains/20261206-steward_sources.md#connectors)、[安全边界：管家的连接器](../operations/20261206-security_steward.md#steward_connectors)、[CI 与发布](../operations/20261101-ci_release.md)。

## 背景

测试版 2026.12.07-rc.1 按上一份 ADR 接入了两个预设：

- GitHub：用户粘贴细粒度的个人访问令牌。
- Gmail：用户在 Google Cloud 自建桌面 OAuth 客户端。

用户试用后的反馈（2026-12-06）：

> gmail 那个有问题，太太太复杂了，用户压根就不会配置

> 我看 codex 的 conector 就很简单，点击。跳转到对应页面，授权一下就好了

GitHub 还有一个问题：通知接口（`list_notifications`）只接受经典令牌和 OAuth 令牌，细粒度令牌一律返回 403 `Resource not accessible by personal access token`。上一份 ADR 说「GitHub 的 OAuth 不给第三方客户端用」，这句不对：GitHub 的 MCP 服务器发布了受保护资源元数据，指向 `https://github.com/login/oauth`，接受任何 OAuth 应用签发的令牌。它只是不支持动态注册（DCR），客户端要事先在 GitHub 上注册。

业内做成「点一下、跳转、授权」的产品（Codex、Claude、ChatGPT 的连接器），用的都是厂商自己注册、Google 审核过的 OAuth 应用。Janus 是本机应用，没有服务器端，情况如下：

- GitHub 的 OAuth 应用不用审核，注册了就能用。
- Google 的 `gmail.readonly` 是受限范围，自己的客户端要过 CASA 安全评估才能给所有人用。短期内拿不到。

用户的决定（2026-12-06）：

> 1 Github 的你直接用 ego 浏览器去申请吧 2 可以，先按照这个实现

第 2 点指的是 Gmail 用「邮箱加应用专用密码」读 IMAP。

## 决策

1. **GitHub 用 Janus 的 OAuth 应用。** 应用注册在维护者的 GitHub 账号下，客户端编号是 `Ov23liBI986NLPyKNDmL`，回调地址是 `http://127.0.0.1/oauth/steward/callback`。GitHub 对回环地址允许任意端口。
   - 只请求 `notifications` 一个范围，不请求 `repo`。
   - 授权服务器的地址按 MCP 服务器的元数据发现；发现不了时用 GitHub 的固定地址。
   - 客户端密钥放在请求体里（`client_secret_post`），授权码换令牌还要过 PKCE，回调核对 `iss`。
   - 其余沿用上一份 ADR：回调只在回环监听上，`state` 只用一次。
2. **客户端密钥只在发布构建里。** 密钥存在仓库的 Actions 密钥 `JANUS_GITHUB_CLIENT_SECRET`。发布流程打包时把它传给构建，用 `option_env!` 编进程序，不写进仓库、日志、文档和接口返回值。
   - 打标签发布时缺这个密钥，发布流程直接失败。
   - 源码构建没有密钥：连 GitHub 时说明构建缺密钥。连回环地址上的测试替身不需要密钥。
3. **Gmail 用 IMAP 读，用户填邮箱和应用专用密码。**
   - 连 `imap.gmail.com:993`，走 TLS；测试替身用回环地址上的明文 IMAP（`JANUS_MAIL_URL`）。
   - 会话只读：只用 `EXAMINE` 打开「所有邮件」，只取 `BODY.PEEK`，不发会改动的命令，连「已读」都不会标。
   - 用 Gmail 自己的搜索（`X-GM-RAW`）按分类和已发送找邮件，先取信头，按 `References` 归成会话。正文只读新的、会收进来的那几封。
   - 应用专用密码存在信息源的登录文件里，规则和别的凭据一样。
   - Gmail 不再有可查的工具，只「收」。
4. **rc.1 的数据升级时要重新登录。** 迁移 60 把已连的 Gmail 改成 IMAP 加密码，把 GitHub 改成 OAuth，删掉它们旧的登录文件（令牌、用户自建的 Google 客户端和它的令牌）。卡片显示要重新登录。

## 取舍

- **不用 GitHub 的设备流程。** 设备流程不需要密钥，但用户要在页面上输一串码，比点一下跳转麻烦。
- **不用经典令牌。** 经典令牌能读通知，但用户要自己去 GitHub 建，还要勾对范围，和 rc.1 的问题一样。
- **嵌在程序里的密钥不算真正的秘密。** 装在用户电脑上的应用保不住密钥（RFC 8252 §8.5），拆开程序就能读到。真正保护授权码的是 PKCE 和回环地址上的回调：别人拿到密钥也换不走用户浏览器里的授权码。密钥泄露最多让别人冒用 Janus 的名字发起授权，用户在授权页上看得见。必要时在 GitHub 上轮换密钥，发一个新版本。
- **Gmail 暂不走 OAuth。** 应用专用密码要先开两步验证，而且能登录整个邮箱（IMAP 和 SMTP）。Janus 只用它读，这一点由代码保证，Google 那边不限制。拿到 Google 的审核后，再换成点一下授权。
- **不在本机跑 IMAP 的 MCP 服务器。** IMAP 由 Janus 自己连，不启动别的进程，也不需要 MCP 这一层。

## 后果

- 新依赖：`async-imap`（只开 tokio，不带默认特性）、`tokio-native-tls`（沿用 Janus 已有的 native-tls）、`mail-parser`（Stalwart 的 MIME 解析），版本都由 `Cargo.lock` 锁定、有新版本就升。
- 新的网络出口：`imap.gmail.com:993` 和 `github.com/login/oauth`。不再连 `gmailmcp.googleapis.com` 和 Google 的 OAuth 服务器。
- 发布流程多一个密钥 `JANUS_GITHUB_CLIENT_SECRET`，本机和 GitHub 托管的两条打包都要能拿到。
- 登录文件多一种内容：Gmail 的应用专用密码。
