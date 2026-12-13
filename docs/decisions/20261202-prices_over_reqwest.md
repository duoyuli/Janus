# ADR：模型价格改用后端已有的 HTTP 客户端下载

- 状态：已采纳（accepted），记录于 2026-12-02。取代 [ADR：按 models.dev 的价格估算用量](20261115-model_prices.md)的第 2 条（用系统的 `curl` 下载）和取舍中「用 `curl` 而不加 HTTP 客户端依赖」一项，其余各条不变。
- 相关文档：[安全边界：模型价格的来源](../operations/20261213-security_sources.md#model_prices)、[目录规范](../operations/20261031-deployment.md#layout)。

## 背景

2026-11-15 决定用系统的 `curl` 子进程下载 `https://models.dev/api.json`，理由是后端不必为一次下载引入 TLS 依赖。之后 MCP 客户端（`orchestrator/mcp_client.rs`）引入了 `reqwest`（`native-tls`、`http2`、`system-proxy`），后端已经有 HTTP 客户端，这个理由不再成立。`prices.rs` 仍是全后端唯一启动 `curl` 的地方：多一个外部程序，依赖它在 `PATH` 上、它的版本和参数，错误只能从退出码和标准错误里读。

## 决策

1. 价格表用 `reqwest` 下载，限制和原来相同：只允许 HTTPS（`https_only`，重定向也只能去 HTTPS 地址），TLS 1.2 以上，限时 120 秒；边读边计数，超过 64 MB 就停止。
2. 代理和证书照系统：`reqwest` 读进程的代理环境变量和 macOS 的系统代理设置，证书用系统的信任库（`native-tls`）。
3. 来源仍写在代码里（`SOURCE`），内容仍只当 JSON 数据解析；解析失败或没有读到任何价格时保留原来的表，新表整体替换旧表。

## 取舍

- **信任边界不变**：来源、协议、大小和时间限制都没变，只是发起下载的从 `curl` 子进程换成 Janus 进程自己；不新增依赖。
- **代理来源多了系统设置**：`curl` 只看环境变量，`reqwest` 还读 macOS 的系统代理。由 `launchd` 启动的服务没有用户 shell 的代理变量，读系统设置反而更接近用户的网络环境。

## 后果

- 后端不再启动 `curl`；`prices.rs` 的 `download` 返回响应体，`keep` 解析并写入，两步可以分别测试。
- 下载的错误带上 `reqwest` 的原因（例如非 HTTPS 地址被拒绝），日志里能直接看到。
