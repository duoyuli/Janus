# ADR：管家也读 Pi 的会话记录

- 状态：已采纳（accepted），记录于 2026-12-02。
- 相关文档：[管家：信息源](../domains/20261206-steward_sources.md#sources)、[安全边界：管家](../operations/20261206-security_steward.md#steward)、[ADR：管家读你的信息、用你配置的模型、改文件夹前先审批](20261202-personal_steward.md)。

## 背景

管家的「Agent 会话」信息源只读 Claude Code 和 Codex 的会话记录（[ADR：管家](20261202-personal_steward.md)第 6 条）。Janus 已经把 Pi 加成第三种内置 Agent，用户也会在 Janus 之外直接用 Pi。用户要求管家把 Pi 的会话也收进来。

Pi 把每个会话存成 `~/.pi/agent/sessions/<项目>/<时间>_<会话 ID>.jsonl`（另一个 profile 由 `PI_CODING_AGENT_DIR` 指向，记录在它的 `sessions/` 里）：第一行 `type: "session"` 写着会话的 `cwd`，之后每条消息一行（`type: "message"`），`message.role` 是 `user`、`steward`、`toolResult` 或 `system`。

这次多读一个用户目录，按合并规则 5 单独记一条。

## 决策

1. **Pi 和另外两种同样读**：新建会话信息源时，`~/.pi/agent/sessions` 存在就默认读它；用户也可以在会话卡片上加 Pi 别的 profile 的目录（给 profile 自己的目录时读其中的 `sessions/`）。
2. **只取用户说的话**：只读 `role` 为 `user` 的消息里的文字（跳过以 `<` 开头的包装，例如别的工具派来的任务），加上第一行的 `cwd`；不取 Pi 的回复、工具输出和系统提示。只读，不改这个目录，不读 `auth.json`、`models.json` 等别的文件。
3. **会话记录是谁的，用 `Runtime` 表示**：信息源里每个目录的 `of` 直接用 Agent 的 `Runtime`（`claude`、`codex`、`pi`），不再另有一份只列两种的枚举；每种 Agent 的名字、配置目录里存会话记录的位置和深度都写在 `Runtime` 里，每个目录的名字由服务端给出（`records[].agent`）。（后来加目录改成只选目录、由服务端认是谁的，应用不再按 Agent 列菜单，见 [管家](../domains/20261206-steward_sources.md#sources)。）存着的取值不变，不需要数据迁移。

## 取舍

- **多一个目录的隐私**：Pi 的会话和 Claude Code、Codex 的一样，会把用户说的话发给用户配置的模型接口。同意的说明和撤回方式不变；用户不想读时，在卡片上去掉这个目录即可。
- **格式不受 Janus 控制**：Pi 改了记录的格式时，读不出的行跳过，最坏是这类会话收不到东西，不影响别的信息源。

## 后果

- `backend/crates/janus-steward/src/sources/mod.rs` 多一种读法，`backend/src/agents/runtime.rs` 多 `product_name` 和 `session_records`；`backend/crates/janus-steward/src/lib.rs` 删掉 `RecordsOf`。
- 以后再加内置 Agent，在 `Runtime` 里写上会话记录的位置，在 `sources.rs` 加一种读法即可，应用不用改。
