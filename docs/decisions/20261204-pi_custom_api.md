# ADR：Pi 的自定义 API 填地址和密钥，模型列表由 Pi 进程拉取

- 状态：已采纳（accepted），记录于 2026-12-04。方案经用户在 HTML 草图上确认。
- 取代：[ADR：加入 Pi](20261202-pi_runtime.md) 第 1 条中的「API Key（环境变量，Pi 自动选用有 Key 的厂商）」。
- 相关文档：[Agent、角色与工作区](../domains/20261031-agents_and_employees.md#providers)、[ACP 集成](../interfaces/20261031-acp_integration.md#pi_gateway)、[安全边界](../operations/20261213-security_sources.md#pi_runtime)。

## 背景

Pi 的「API Key」认证是一个环境变量输入框，填厂商的 Key（如 `DEEPSEEK_API_KEY`）。用 Janus 锁定的 Pi 1.7.0 逐项实测：

- Pi 只认各厂商自己的 Key 变量，按内部顺序选一家，用这家的默认模型。
- `ANTHROPIC_BASE_URL`、`OPENAI_BASE_URL`、`ANTHROPIC_MODEL` 都不生效：照 Claude Code 网关的写法填进去，请求仍发往 Anthropic 官方。
- Pi 不会自己去自定义地址拉模型列表，要由 `models.json` 或扩展（`registerProvider`）告诉它。

所以这个认证接不了网关和自建服务；同一个编辑器里 Claude Code 的变量还会被带到 Pi。

## 决策

1. **Pi 的认证是「复制本机配置」和「自定义 API」**，后者和 Codex 一样填 Base URL 和 API Key，另有接口格式（OpenAI Chat Completions、Anthropic Messages、OpenAI Responses，`ModelApi`）和可选的默认模型。认证 id 仍是 `apikey`。厂商的 Key 变量仍可以写在高级设置的环境变量里，Pi 照旧读取。
2. **模型列表由 Pi 进程拉取**：Janus 把这四项写成 JSON 放进 `JANUS_PI_PROVIDER`，启动器读出并删除它，Janus 的扩展请求 `<Base URL>/models`（Anthropic 格式是 `/v1/models`），把对话模型注册成 Pi 的 `janus` 来源。新会话从默认模型（没填时是列表第一个）开始。不写 `models.json`。
3. **模型的能力**先取接口返回的（上下文窗口、最大输出、图片输入、推理、价格），再取 Pi 自带目录里同名模型的，最后用 Pi 的默认值。embedding、图像生成、语音这类模型去掉；接口写明了服务端点的，只留所选格式能用的。
4. **数据升级（版本 51）**：已有的「API Key」Pi Agent，环境变量里只有 DeepSeek、Anthropic 或 OpenAI 一个 Key 的，换成对应的地址和格式，Key 移进 API Key；其余的格式记为 OpenAI Chat Completions，变量留在环境变量里，配置检查提示补上 Base URL。

## 取舍

- **由 Pi 进程请求，而不是 Janus 服务**：拉模型列表的请求和模型请求发往同一个地址、带同一个 Key，是 Agent 自己的网络访问，和 Codex、Claude Code 直连网关一样；Janus 服务不访问这个地址，信任边界不变。代价是每次启动 Pi 都请求一次列表，列表失败时这个会话没有 `janus` 的模型，原因写在 Pi 的标准错误里，配置检查的日志能看到。
- **Key 在启动环境里**：和看板令牌一样，同一用户的其他进程可以读到 `pi-acp` 和启动器的启动环境；启动器在 Pi 启动前删除它，Pi 运行的命令看不到。Codex 的 `OPENAI_API_KEY` 则一直留在它的环境里。
- **不认识的字段用默认值**：接口不给上下文窗口、Pi 目录里也没有时按 128K，压缩的时机可能偏早或偏晚；可以在默认模型里填准确的 id，但能力仍来自这两处。
- **自定义 API 和环境变量里的 `ANTHROPIC_API_KEY` 不能同时有**：两者共用凭据文件里的同一个位置（`private_env_value`），保存时拒绝。

## 后果

- 编辑器里 Pi 的自定义 API 是四个字段，没有环境变量模板；每种 Agent 的环境变量各存各的，切换类型不再带过去。
- Pi 的锁定版本目录升到 `0.0.35-pi1.7.0-j2`，多一个 `janus-pi-gateway.mjs`。
- 真实 Pi 的端到端场景（`real-pi`）用本机的替身模型核对列表、默认模型和 Key 不落盘。
