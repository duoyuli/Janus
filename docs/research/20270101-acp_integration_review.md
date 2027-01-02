# Janus 对接 ACP v1 的现状与改进建议

2027-01-01 · 对接审查报告 · 源码基线 main `d6c9d2d74`。审查覆盖 Janus 客户端代码和六家真实适配器的握手。测试使用空的隔离 HOME，没有使用用户凭据，也没有调用模型。

**建议保留官方 Rust SDK、stdio 上的 ACP v1 和各家的 Profile、Driver，继续在 v1 上改进。** Janus 已经深入接入会话、工具、权限和目标。最值得做的两件事是让用户可靠地接着上次的工作往下做，以及让用户看清 Agent 自己派出去的工作。前者先做，后者涉及事件、审批和回放，适合单独做一批。两件事都无需等 v2，也无需重写会话层。

[六家实测](#matrix)列出适配器声明了什么、哪些请求实际成功。[五项建议](#findings)对照源码说明用户可能遇到的问题。[实施顺序](#rollout)列出每批要验证的结果。

<a id="current"></a>
## 一、Janus 已经接了什么

Janus 为每个会话启动一个进程，由 [`AcpConn`](../../backend/crates/janus-session/src/acp/client.rs) 通过官方 Rust SDK 收发消息。握手能问到的能力按返回值处理。各家在启动、加载、目标和报错上的差异集中在 [`Profile`](../../backend/crates/janus-agents/src/kinds/profile.rs) 和 [`Driver`](../../backend/crates/janus-agents/src/kinds/mod.rs)。

下表汇总[现有对接](../interfaces/20261031-acp_integration.md)。同一项功能在不同适配器上能用到哪一步，取决于它提供的选项、更新和扩展。

| 用户做的事 | Janus 已经做的事 |
| --- | --- |
| 选模型、推理强度和权限 | 读取会话动态提供的选项，按数字员工的设置应用。切换模型后，根据返回的新选项调整后续设置 |
| 发送材料和命令 | 支持图片、用 @ 引用文件和斜杠命令。单独发送斜杠命令，避免被当成普通文本 |
| 看 Agent 工作 | 流式显示回复和思考，跟踪工具调用、命令输出、文件改动（diff）和计划。把[会话更新](../../backend/crates/janus-session/src/acp/updates.rs)转成可回放的事件，逐字预览另走实时通道 |
| 回应请求 | 把[审批、表单和链接](../../backend/crates/janus-session/src/requests.rs)交给用户，按 Agent 提供的选项答复 |
| 中途改要求或停止 | 支持[插话](../../backend/crates/janus-session/src/steering.rs)、取消和排队。目标仍在进行时，一轮回复结束后继续跟踪 |
| 看用量、额度和异常 | 记录 Agent 报告的[用量](../interfaces/20261213-usage.md)，按能力读取额度，显示报错和重试状态，识别部分被当成普通回复的登录错误 |
| 继续旧对话 | 保存原来的系统层，恢复时按各家的启动方式提供系统层、Skill 和 MCP。工作目录改变且适配器不能在别处加载时，新开会话并带上最近的对话 |

<a id="matrix"></a>
## 二、六家真实适配器返回了什么

测试向六家适配器发送了与 Janus 相同的客户端能力声明。六家都完成了 `initialize`，返回 ACP v1，都声明支持 `loadSession`、图片和会话列表（`session/list`）。下表的能力列只记录本次握手声明。最后一列是 Janus 自己的[负责人资格](../../backend/crates/janus-agents/src/kinds/profile.rs)，取决于能否跟踪目标和看板调用。

| 适配器 | 版本 | resume / close | embeddedContext | HTTP MCP | 其他声明 | 可当负责人 |
| --- | --- | --- | --- | --- | --- | --- |
| Claude Code | `0.120.1` | 均支持 | 支持 | 支持 | 下列六项 | 是 |
| Codex | `2.18.0` | 均支持 | 支持 | 支持 | 下列六项 | 是 |
| Pi | `0.0.35-pi1.7.0-j4` | 均未声明 | 未声明 | 未声明 | — | 否 |
| OpenCode | `2.7.0` | 均支持 | 支持 | 支持 | `opencode/child-session-updates` | 否 |
| Antigravity | `1.6.7` | 均支持 | 支持 | 支持 | 音频输入 | 否 |
| Grok | `1.0.122` | 均支持 | 支持 | 支持 | — | 是 |

只有 Claude Code 和 Codex 声明了 `_meta.steering.supported`、`sessionCapabilities.options`、`subagents`、`quota`、`auth.status` 和 MCP over ACP。Janus 已利用其中的插话和额度能力。Pi 由 Janus 启动器提供开场资源。HTTP MCP 和在 ACP 连接上传送 MCP 消息是两种不同的接法。

### 握手之外实际试了什么

| 请求 | Claude Code | Codex |
| --- | --- | --- |
| `auth/status` | 返回 `state` | 返回 `state` |
| `session/options` | 5 个模型条目，另有 `effort`、`ultracode`、`mode` | 12 个模型条目，另有 `reasoning_effort`、`fast-mode`、`mode`、`collaboration_mode` |
| `session/new` | 成功创建空会话 | 返回错误 `-32000` |
| `session/close` 后再 `session/resume` | 关闭成功，恢复返回错误 `-32002` | 未验证 |

能列出模型，不代表用户账号能调用这些模型。Claude Code 的空会话没有真实对话历史，不能据此判断有历史的会话能否恢复。测试没有测量长会话性能、真实恢复成功率，也没有跑通原生子 Agent 的完整流程，无法给出提速数字。

<a id="findings"></a>
## 三、最值得改的五处

### 1. 先确认旧会话能不能接着做

Janus 已有自己的事件历史。当前用 `session/load` 恢复时，适配器还会回放历史，部分更新在请求返回后才到。[`drain_replay`](../../backend/crates/janus-session/src/open.rs) 丢弃这段回放，只留下最后一份可用命令列表，期间收到的请求会被拒绝。它等到连续 500 毫秒没有消息就结束，最多处理约 10 秒。迟到的历史消息可能混进新一轮，用户也要等这段回放结束才能继续。

建议逐家验证不回放历史的 `session/resume`。通过验证的适配器优先用它，明确不支持或确认恢复失败后再用 `session/load`，确认旧会话无法继续时才新开。超时只能说明没等到答复。应先确认原请求是否生效，避免重复打开会话或重复发送用户的话。

验收要让 Agent 在恢复后实际读到工作目录（`cwd`）里的标记文件，接着回答上一轮的问题。再核对原系统层、权限、模型、Skill 和 MCP 工具。尤其要换目录、增减资源再试，防止请求成功了，Agent 却仍在旧目录工作。

### 2. 让用户看见原生子 Agent 在做什么

Claude Code 和 Codex 声明了原生子 Agent 能力，OpenCode 另有子会话更新扩展。Janus [握手](../../backend/crates/janus-session/src/acp/client.rs)时尚未声明 `subagents`，处理[一轮更新](../../backend/crates/janus-session/src/turn.rs)时也没有按子会话分发消息。仅打开能力声明，仍然无法确定是哪一个子 Agent 在等审批。

建议把原生子会话嵌在发起它的 Agent 下，分别显示状态、消息、工具调用、审批和用量。审批答复要送回原请求，重开对话后仍能按父子关系回放。父会话报告的总量可能已经包含子 Agent，用量汇总时要避免重复计算。

Janus 团队里的协作者由负责人在看板上派活。原生子 Agent 由某个 Agent 自己启动，展示时归在它下面，不给它另建团队成员或看板子任务。

### 3. 把「有哪些选项」「是否登录」「能否回答」分开查

现有[可用性检查](../../backend/crates/janus-session/src/checks.rs)先发一条要求回复 PONG 的真实请求，收到回复后再逐个切换模型，查各自支持的强度。用户只想看可选模型时，也要等这条检查路径完成。切换模型能查到选项，不能证明每个模型都答得出来。

建议对支持的适配器先用 `session/options` 获取候选设置，用 `auth/status` 查看登录状态。保留真实请求来验证能否回答，缺少逐模型强度信息时再按需补查。打开或恢复会话时，用初始 `configOptions` 核对候选设置，切换模型后再按返回值复查。界面分别说明查到了哪些选项、账号处于什么状态、哪个模型实际回答过。

### 4. 让恢复和设置失败的原因可追查

| 代码中的现状 | 建议 |
| --- | --- |
| [客户端](../../backend/crates/janus-session/src/acp/client.rs)请求 v1，未显式核对返回的协议版本。`request_error` 把错误转成文字 | 握手后核对版本。保留方法、错误码和必要的结构化原因，展示时再转成文字，诊断信息排除凭据 |
| [加载会话](../../backend/crates/janus-session/src/open.rs)靠字符串识别 Codex 的 `thread_active_writer`。[打开对话](../../backend/crates/janus-session/src/converse.rs)时，临时加载失败也可能转成新开 | 区分占用、暂时失败、找不到会话和结果未知。有限重试，确需新开时告诉用户原因和带回了哪些上下文 |
| [`configure_session`](../../backend/crates/janus-session/src/open.rs) 设置指定模型失败会报错，强度或部分控制项设置失败时会沿用当前值 | 核对用户选择和最终生效值，提示哪些设置未生效 |
| [更新解析](../../backend/crates/janus-session/src/acp/updates.rs)会忽略未知更新。目标、工具报告和 Codex 命令增量输出依赖 AIR 相关扩展 | 对未知更新按类型和适配器版本记录诊断，避免保存原始内容。用固定样本验证扩展字段改变或缺失时还能显示什么 |

权限模式值得单独提示。用户选过的模式后来消失，Antigravity 沿用当前模式，其他 Agent 会回到 Janus 的默认模式，可能从此不再询问。当前没有提示，[安全边界文档](../operations/20261031-security.md)已明确接受这项风险。建议先显示原选择和实际模式。是否要阻止会话启动，另作产品决定。

### 5. 说清楚 Agent 正在压缩上下文，还是在等别的工作

一轮请求返回后，Agent 可能继续追踪目标，也可能在等看板或后台工作。单看最后一条文字，用户很难判断是否还要等。

建议在适配器提供信号时显示压缩开始、进度、成功或失败，以及压缩前后的上下文用量。没有报告的数字留空。后台等待单独显示在等什么、何时恢复工作，让用户能分清压缩、等待和模型请求重试。

<a id="adapters"></a>
## 四、逐家先验证什么

| 适配器 | 建议先试的场景 |
| --- | --- |
| [Claude Code](../../backend/crates/janus-agents/src/kinds/claude.rs) | 用有真实历史的会话重试关闭和恢复，比较 resume 与 load。切换模型后复查强度和权限，再试子 Agent 审批 |
| [Codex](../../backend/crates/janus-agents/src/kinds/codex.rs) | 在可用账号下验证新建和恢复。让旧进程仍占着会话，检查重试是否只接回一次，再核对子 Agent 用量和命令输出 |
| [Pi](../../backend/crates/janus-agents/src/kinds/pi/mod.rs) | 继续走 load 和启动器，核对目录、Skill 和 MCP。模拟模型报错但一轮正常结束，确认[启动器](../../backend/crates/janus-assets/pi/janus-pi-report.mjs)仍能把错误带回 |
| [OpenCode](../../backend/crates/janus-agents/src/kinds/opencode.rs) | 换目录和资源后核对启动时提供的系统层、Skill 和会话中的 MCP，再单独验证子会话扩展如何标明父子关系 |
| [Antigravity](../../backend/crates/janus-agents/src/kinds/antigravity.rs) | 核对恢复后的实际目录和资源，撤掉原权限选项，验证沿用的模式和提示 |
| [Grok](../../backend/crates/janus-agents/src/kinds/grok.rs) | 恢复后核对目录和资源。选择会询问的权限模式，分别验证看板工具能用、应审批的操作确实会询问 |

<a id="rollout"></a>
## 五、建议分三批做

| 批次 | 工作 | 怎样验收 |
| --- | --- | --- |
| 第一批 | 会话恢复、错误分类、实际配置核对和真实适配器回归 | 覆盖迟到回放、旧进程占用、超时、换目录和权限选项消失。确认消息只送一次，工作目录和资源正确，新开或设置变化有提示 |
| 第二批 | 配置发现、登录状态、上下文压缩和后台等待 | 无凭据时也能区分选项和登录状态。真实验证单列结果。核对压缩成功、失败、缺少用量和等待结束时的显示 |
| 第三批 | 原生子会话 | 两个子 Agent 同时工作，交错发送工具更新和审批。逐个答复后重开对话，核对请求归属、父子关系、用量和回放 |

第一批就补充 [`fake_acp.py`](../../backend/testdata/fake_acp.py) 和 [`acp_updates.json`](../../backend/testdata/acp_updates.json)，用替身稳定复现时序和错误，用样本检查更新解析。真实适配器按版本保留握手和无凭据请求的回归结果。需要账号、可能付费的模型测试分开跑，记录实际请求和验证范围。比较恢复耗时前，先用同一段历史验证两种路径恢复的内容一致。

## 六、哪些可以先放一放

| 能力 | 暂缓的理由 |
| --- | --- |
| 客户端文件读写（fs）和 terminal | Agent 已有自己的文件和命令工具。由 Janus 代为执行，还要明确权限、目录和进程归属 |
| 会话列表、删除和改标题（list / delete / title） | Janus 已管理对话和任务。先明确本地记录与适配器历史如何对应，尤其是删除影响哪一份 |
| 会话分叉（fork） | 先验证原会话能可靠恢复，再决定分叉时如何继承目录、资源和历史 |
| MCP over ACP | 已有资源库路由和启动器，只有两家声明这条通道。换通道前要验证授权和资源隔离 |
| 音频 | 本次仅 Antigravity 声明支持，跨适配器的输入和回放方式仍待确定 |
| ACP v2 | 本轮最有价值的改进都能在 v1 上开始验证。等有具体需求受版本限制时，再评估迁移成本 |
