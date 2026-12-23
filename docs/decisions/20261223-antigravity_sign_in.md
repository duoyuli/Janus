# ADR：在应用里登录 Antigravity 的 Google 账号，先确认会改变整台 Mac

- 状态：已采纳（accepted），记录于 2026-12-23。来源：用户要求在应用里登录 Antigravity，并且界面写明会改变这台 Mac 当前的账号。
- 补充：[ADR：加入 OpenCode 和 Antigravity](20261211-opencode_and_antigravity.md) 第 3 条，认证方式多一种「Google 账号」。「共用本机 Google 登录」和 Gemini API Key 不变。
- 相关文档：[登录账号](../domains/20261031-agents_and_employees.md#account_login)、[安全边界：登录账号](../operations/20261031-security.md#account_login)、[本机环境](../operations/20261031-security.md#host_env)、[ADR：Claude 和 Grok 在应用里登录账号](20261223-claude_and_grok_sign_in.md)。

## 背景

Antigravity Agent 用这台 Mac 上 `agy` 登录的 Google 账号，没登录过的人要先离开 Janus 去登录。它和 Codex、Claude、Grok 不同：登录存在 macOS 登录钥匙串里，整台 Mac 只有一份，不跟着配置目录走，所以没办法让每个 Agent 登录自己的账号。

下面的事实来自 `agy` 1.6.3 的帮助、自带的更新记录和程序里的文字，没有实测过登录（用户要求不对真实账号做登录测试）：

- 1.5.28 起有 `agy login`，打开浏览器做 OAuth，在本机等结果；没有图形界面时才改为粘贴授权码。
- 程序里有提示「unified Google session is active; run 'agy login' to sign in again」，说明已经登录时，`agy login` 会重新登录。
- `agy` 只在 HOME 里有空文件 `~/.gemini/antigravity-unified-session` 时才用钥匙串里的登录（见[本机环境](../operations/20261031-security.md#host_env)）。

## 决策

1. **新增认证方式「Google 账号」**（`account`），登录程序是 `agy login`，流程和其他账号登录同一套。登录用的还是这台 Mac 共用的那一份，已经登录过的直接可用。
2. **先写明后果，用户确认了才开始**：认证方式的说明、未登录时的提示和点登录后的确认框都写着「会改变这台 Mac 上 Antigravity 当前的账号，所有 Antigravity Agent 一起变（用 API Key 的除外）」。服务端也核对：`POST /api/agents/{id}/login` 没有 `confirmed: true` 就拒绝，什么都不启动；`janus agent login` 要带 `--confirmed`。
3. **同一时间只有一个 Antigravity Agent 在登录**，另一个要登录时写明是谁在登录。
4. **登录成功后所有共用这个账号的 Agent 都重新检查**，原来读到的额度作废。
5. **Janus 记下「在这里登录过」**：`data/shared-sign-ins/antigravity`，一个空文件。用户的 `~/.gemini` 里有标记，或者有这份记录，就算已登录，隔离 HOME 里放标记。用户自己的 `~/.gemini` 不写；用户在「不带给 Agent 的路径」里放开了 `~/.gemini` 时例外，那时它就是 Agent 看到的目录，`agy` 会写进去。
6. **换认证方式或删除 Agent 时不动这份登录**：它属于整台 Mac，不属于这个 Agent。

## 取舍

- **不能给每个 Agent 一个 Google 账号**：做到这一点要给每个 Agent 一个单独的钥匙串，它里面的其他工具就用不了用户的登录。需要分开时用 Gemini API Key。
- **确认放在服务端**：只在应用里弹框，命令行和以后的客户端就能绕过去。
- **不用 `agy acp --login` 和 `--no-browser`**：两者打印网址、等人粘贴授权码，要在应用里接收一次性代码。
- **不先登出**：登录失败或取消时，原来的账号还在。

## 后果

- 扩大了信任边界：Janus 会启动一个改变整台 Mac 登录状态的程序。写进[安全边界](../operations/20261031-security.md#account_login)。
- 用户后来在自己的 Antigravity 里登出时，Janus 的记录还在，界面仍显示已登录，检查会失败；重新登录即可。
- 没有验证过的：已登录时 `agy login` 是否每次都让人重新选账号；它是否自己写下 `~/.gemini/antigravity-unified-session`，以及在没有这个标记的 HOME 里登录后，补上标记能不能用；Google 要求先选付费方案时登录会不会失败（程序里有 `billing plan selection is required`）。这些情况下登录或随后的检查会报错，不会显示成可用。
