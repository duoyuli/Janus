# ADR：Claude 和 Grok 在应用里登录账号，每个 Agent 登录自己的

- 状态：已采纳（accepted），记录于 2026-12-23。来源：用户要求像 Codex 的 ChatGPT 登录那样，在应用里登录 Claude 和 Grok。
- 补充：[ADR：重新加入 Grok](20261211-grok.md) 第 3 条，登录方式多一种「Grok 账号」；[ADR：内置运行时只保留 Codex 和 Claude Code](20261116-codex_and_claude_only.md) 后果中「只有 Codex 的 ChatGPT 认证由 Janus 驱动登录」不再成立。
- 不变：「复制本机配置」、Claude 订阅的 OAuth Token、API Key 和自定义 API。
- 相关文档：[登录账号](../domains/20261031-agents_and_employees.md#account_login)、[安全边界：登录账号](../operations/20261031-security.md#account_login)、[凭据保存](../operations/20261031-security.md#secrets)。

## 背景

只有 Codex 能在应用里登录。Claude 要用户在终端运行 `claude setup-token` 再粘贴令牌，Grok 要先在终端 `grok login`，再「复制本机配置」。复制来的登录和用户自己的是同一个账号，同类的两个 Agent 想用不同账号就做不到。

下面的事实来自装好的组件和公开源码。用户要求不对真实账号做任何登录测试，所以都没有实测过登录：

- **Claude**：官方运行组件 `claude-agent-acp` 0.119.2 的 `dist/auth-methods.js` 把自己的登录方式写成 `--cli auth login --claudeai`，由自带的 Claude Code（2.1.355）执行，它打开浏览器并在本机等结果。Claude Code 在 macOS 上把令牌存进登录钥匙串。默认的那一项叫 `Claude Code-credentials`；设了 `CLAUDE_CONFIG_DIR` 时，名字后面加上这个目录的 SHA-256 前 8 位（`@anthropic-ai/claude-agent-sdk` 0.3.355 的 `core.mjs`），太长的内容放进再加 `-overflow-a`、`-overflow-b` 的两项。Janus 给每个 Agent 单独的 `CLAUDE_CONFIG_DIR`，所以每个 Agent 用自己的一项，用户自己的那一项不会被读到或顶掉。钥匙串用不了时，它改写配置目录里的 `.credentials.json`。登录的是谁写在配置目录的 `.claude.json`（`oauthAccount`）。
- **Grok**：`grok login --oauth` 打开浏览器，在 `127.0.0.1` 的随机端口等结果，凭据写进 `GROK_HOME/auth.json`，不用钥匙串（xai-org/grok-build 的 `crates/codegen/xai-grok-login/src/oidc/login.rs`、`flow.rs`）。这条命令不启动也不连接 leader 进程（`xai-grok-pager-bin/src/main.rs`），不会碰到 `~/.grok/leader.sock`。
- **旧登录会抢在新的认证方式前面**：Grok 的 `auth.json` 有账号时，`XAI_API_KEY` 不起作用（Grok 自带文档 02-authentication.md 的 Auth Precedence）；Claude Code 先读钥匙串里的那一项，再读 `.credentials.json`。

## 决策

1. **新增认证方式 `account`**，在 Claude 上叫「Claude 账号」，在 Grok 上叫「Grok 账号」。流程和 ChatGPT 登录是同一套：运行组件自带的官方程序登录，在应用里开始、取消和重试，见[登录账号](../domains/20261031-agents_and_employees.md#account_login)。
2. **登录只属于这个 Agent**：程序在它的隔离 HOME 和配置目录里运行。Grok 的凭据在 `data/agents/<id>/config/auth.json`；Claude 的在登录钥匙串里这个 Agent 专属的一项。`CLAUDE_SECURESTORAGE_CONFIG_DIR` 会改变这一项的名字，和配置目录变量一样不接受用户改写。
3. **Janus 不读这些凭据**：是否登录，Grok 看 `auth.json` 里有没有账号，Claude 看 `.claude.json` 里有没有 `oauthAccount`。
4. **换成别的认证方式或删除 Agent 时，去掉这次登录留下的东西**（`AccountLogin::keeps`）：Grok 的 `auth.json`；Claude 的 `.credentials.json`、`.claude.json` 和钥匙串里这个 Agent 专属的三项。钥匙串只按带目录哈希的名字删除，没有哈希的那一项是用户自己的，代码里不会拼出这个名字。
5. **Claude 不给登录页的链接**：它打印的备用网址登录后给出一段授权码，要粘贴回程序里，Janus 不接这一步，打开也完不成登录。浏览器没有打开时取消再试。Grok 打印的网址能在本机完成，按 `https://auth.x.ai/` 和 `https://accounts.x.ai/` 识别后给出。

## 取舍

- **Claude 的令牌不在 Janus home 里**：官方程序在 macOS 上只优先用钥匙串，没有开关能改成写文件。隔离靠的是每个 Agent 一项，而不是文件的位置。代价是删掉 `~/.janus` 不会带走这几项，在 Janus 里删除 Agent 才会；Janus home 的路径变了，名字跟着变，要重新登录。
- **不让 Claude 退回文件**：把隔离 HOME 里的钥匙串挡住能逼它写 `.credentials.json`，但会让 Agent 里的其他工具也用不了钥匙串。
- **不自己实现 OAuth**：直接请求厂商的登录接口就要用它们的客户端 id，还要跟着接口变。官方程序也负责以后刷新令牌。
- **不用设备码和粘贴授权码的登录**：两种都要用户在浏览器和应用之间抄一段代码，应用也得显示或接收一次性代码。
- **钥匙串项的名字依赖 Claude Code 的实现**：它改了命名规则，登录照常，只是换认证方式和删除 Agent 时清不掉旧的一项。目录路径含非 ASCII 字符时，它先做 Unicode 规范化（NFC），Janus 不做，路径本来不是 NFC 时同样清不掉。

## 后果

- 扩大了信任边界：Janus 会启动 Claude 和 Grok 的登录程序，它们打开浏览器、联网，Claude 往登录钥匙串写一项；Janus 会从登录钥匙串删除自己的 Agent 专属的项。写进[安全边界](../operations/20261031-security.md#account_login)。
- 从「复制本机配置」换成账号登录时，复制来的登录照旧能用，界面显示已登录；要换账号时点「重新登录」。
- 自动测试只用替身程序。真实登录没有验证过：浏览器能不能回来、登录后会话能不能用，要由用户第一次使用时确认。
