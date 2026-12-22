# ADR：本机程序带 Janus home 里的令牌才算本机应用

- 状态：已采纳（accepted），记录于 2026-12-05。方案经用户确认，包括下面写明的挡不住的情况。2026-12-22 起没有设备 cookie 这条退路（[ADR：去掉手机访问，Janus 只给这台 Mac 用](20261222-remove_phone_access.md)）：第 2 条中不带令牌或不对的请求一律 401，第 4 条的 `app_only` 和配对的设备不再有，其余不变。
- 修改：[ADR：手机在局域网里扫码配对后访问 Janus](20261126-lan_access_pairing.md) 第 4 条中「本机应用照旧放行」的条件，多了一条本机令牌。
- 相关文档：[安全边界](../operations/20261206-security_network.md#local_token)、[HTTP API](../interfaces/20261031-http_api.md#errors)。

## 背景

服务判断「本机应用」只看四件事：从回环监听进来、对方是回环地址、`Host` 是回环名字、请求不带 `Origin` 和 `Sec-Fetch-Site`。浏览器里的网页做不到后两条，但本机上的任何程序都做得到，包括 Janus 自己启动的 Agent：它们的 shell 里一条 `curl 127.0.0.1:7878/api/...` 就被当成 Mac 应用，能改 Agent 的权限模式、读编辑器里的凭据、改本机环境、操作管家。

接下来要做 `janus` 命令，让用户终端里的 Claude Code 或 Codex 按自然语言配置 Janus。这样一来，「怎样改 Janus 的配置」会写进给 Agent 看的说明里；Janus 里跑的 Agent 顺手、或被工作目录里的文字诱导，也会照着去改。

## 决策

1. **服务生成一把本机令牌**：第一次启动时取 32 字节随机数（`/dev/urandom`），以十六进制写进 `data/secrets/local-token`（`0600`，`util::write_private`）；之后每次启动沿用，文件缺失或内容不对时重新生成。
2. **本机应用的条件多一条**：请求带 `Authorization: Bearer <本机令牌>`，按常量时间比较。不带或不对的，按浏览器处理：要设备 cookie，没有就是 401。
3. **只有读得到 Janus home 的程序带它**：Mac 应用和 `janus` 命令每次发请求时从 Janus home 读令牌。令牌不进日志、事件、SQLite 和任何接口的返回值，不经环境变量和命令行参数传递。
4. **其他不变**：`app_only` 的接口仍只给本机应用（现在是带令牌的本机程序）；配对的设备仍用 cookie；看板 MCP 的地址仍带它自己的令牌，不受这把令牌影响。

## 取舍

- **挡不住存心去读令牌的 Agent**：Janus 没有操作系统级的沙箱。隔离 HOME 只让 `~/.janus` 不出现在 Agent 的用户目录镜像里（[本机环境](../operations/20261031-security.md#host_env)），用完整路径仍能读到令牌文件，和它今天就能读 `data/secrets/` 下的凭据是同一类风险。令牌挡住的是顺手或被诱导的那一步：直接 `curl` 本机接口得到 401，在自己的 HOME 里运行 `janus` 命令找不到 Janus home。要绕过，Agent 得先去读 Janus home 里的凭据文件，这在它的会话记录里看得到。Agent 自己的权限模式（Claude Code 运行命令前询问、Codex 的沙箱默认不联网）是另一道线。明确接受这一风险。
- **不用 Unix socket 加对端进程判断**：可以在 socket 上取对端的 pid、沿进程树判断它是不是 Janus 启动的，但 Agent 用 `nohup` 或 `setsid` 脱离进程树就能绕过；应用和 Web 客户端都走 TCP，还要多维护一套监听。
- **令牌不轮换、不分客户端**：单用户的本机服务，一把令牌够用；重启后沿用，已经读过它的客户端不用重读。怀疑泄露时删掉文件、重启 Janus 就换了一把。

## 后果

- 直接请求本机接口的测试工具都从 Janus home 读令牌：`backend/e2e/lib.py` 的 `http`、Rust 测试的 `http::as_this_mac`、Playwright 的 `service`、截图脚本。每个都有不带令牌被拒绝的反例。
- 应用判断「这个地址上的 Janus 是不是服务这个 home」时带着这个 home 的令牌，另一个 home 的 Janus 返回 401。
- 用户自己写脚本调本机接口时要带令牌：`Authorization: Bearer $(cat ~/.janus/data/secrets/local-token)`。
- 新的凭据位置 `data/secrets/local-token`，随 Janus home 备份和删除；以前没有这类数据，不需要数据升级。
