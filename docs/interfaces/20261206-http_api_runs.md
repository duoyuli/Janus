# HTTP API：Run

本文是 Run 的接口参考：创建、列表、全局事件流、创建前的提醒、图片、详情、删除、事件流和导出，以及发消息、停止、验收等 Run 操作。对话、值班和团队记忆各自的接口见 [HTTP API：Solo](20261216-http_api_solos.md)。对话、值班的会话和整理是 [Solo](../decisions/20261210-solos_and_session_layer.md)：它们的详情、事件流、操作、删除和导出与目标 Run 是同一份接口，路径在 `/api/solos/{id}/…` 下（目标 Run 在 `/api/runs/{id}/…`），id 不属于这个前缀时返回 404；下文写 `/api/runs/{id}` 的地方，Solo 都换成 `/api/solos/{id}`。服务端为客户端算好的 Run 的视图、输入框的建议和收件箱见 [HTTP API：Run 的视图与收件箱](20261206-http_api_run_views.md)，用量账本见[用量](20261213-usage.md)，通用约定和鉴权见 [HTTP API](20261031-http_api.md)，全部路由见 [HTTP API：路由表](20261213-http_api_routes.md)。

## 导航

- [Run](#runs)：修改 Run 的创建、列表、详情、删除、事件流和全局事件流时阅读。
- [Run 操作](#run_actions)：修改发消息、停止、验收等操作时阅读。

<a id="runs"></a>
## Run

### 创建

```http
POST /api/runs
Content-Type: application/json

{ "goal": "为 calc 增加除法", "team": "w123" }
```

| 字段 | 必填 | 说明 |
| --- | --- | --- |
| `goal` | 是 | 目标，不能为空；带 `images` 时可以为空 |
| `team` | 是 | 团队 id |
| `images` | 否 | 随目标粘贴的图片，见[图片](#images) |
| `tokenReference` | 否 | 本次 Run 的 Token 用量参考值（正整数），默认取 `JANUS_RUN_TOKEN_REFERENCE`。达到参考值后所有子任务照常运行 |
| `carry` | 否 | `true` 时任务的 worktree 带上团队目录里还没提交的改动（跟踪文件的改动和没纳入版本、没被忽略的新文件），用户目录里的改动原样保留，见[工作目录](../domains/20261206-run_workdir.md#workdir_model)；默认 `false`，从 `HEAD` 开始 |

请求体只能有上表的字段，多出的字段（例如已经去掉的 `maxCostUsd`）返回 400，不创建 Run。Run 先进[派发队列](../domains/20261031-run_lifecycle.md#dispatch_queue)：有名额时开始准备好才返回；没有名额时返回 id，Run 的状态是 `queued`，空出名额后自动开始。团队、团队或 Agent 不能用时直接返回 400，不排队。

返回 `{"id": "<run id>"}`。校验规则见 [Run 生命周期](../domains/20261031-run_lifecycle.md#create_run)。团队目录是有提交的 Git 仓库时，Run 在自己的 worktree 中运行，`GET /api/runs/{id}` 的 `run.workdir` 是 worktree 的路径，`run.snapshot.worktree.repo` 是原仓库，见[工作目录](../domains/20261206-run_workdir.md#workdir_model)。

<a id="run_list"></a>
### 列表

`GET /api/runs` 从新到旧列出目标 Run，`GET /api/solos?kind=` 列出一种 Solo，一次一页，都返回 `{"runs": [...], "next": "<cursor>"}`：

| 参数 | 说明 |
| --- | --- |
| `kind` | 只有 `/api/solos`，必填：`chat`（[对话](20261216-http_api_solos.md#chats)）、`loop`（[值班](20261216-http_api_solos.md#loops) 的会话）或 `consolidation`（[团队记忆的整理](20261216-http_api_solos.md#memories)）；没有或其他值返回 400 |
| `loop` | 只有 `/api/runs`：只列这个值班派出的目标 Run |
| `team` | 只有 `/api/runs`：只列这个团队的 Run（快照中的 `snapshot.team.id`） |
| `attention` | `1` 时只列可能需要用户的 Run（`queued`、`starting`、`running`、`delivered`、`interrupted`、`failed`），不论有多旧；收件箱和退出确认读它 |
| `limit` | 每页几个，默认 50，最多 500 |
| `cursor` | 上一页返回的 `next`，读它后面的一页；格式不对返回 400 |
| `lang` | `zh` 或 `en`，服务写给每行的文字用的语言；不带时用应用最近告诉服务的语言 |

每行的 `snapshot` 只是快照的精简版：`team` 的 `id`、`name`、`path`，`members` 每个成员的 `id`、`name`、`employee`、`color`、`initials`、`lead`，对话的 `chat`（`{with, dir}`，见[对话的模型](../domains/20261120-chats.md#chat_model)）；完整快照在 `GET /api/runs/{id}` 的 `run.snapshot`（一页 30 个 Run 带完整快照约 600 KB）。每行另有按 `lang` 写好的 `title`（列表里怎样称呼它：目标的第一行、去掉 Markdown 标记；对话是第一条消息，还没有时是「和 … 的新对话」）和 `label`（状态胶囊 `{text, tone}`：对话是「会话中」或「已结束」，排队中的写第几位，暂停中的（用户或 Janus 暂停的，服务的内存为准）写「已暂停」；已交付、最近一次交付有没完成的或结果先没合并的写琥珀色的「已交付 · 有没完成的」，和任务卡一致），`team`：它属于哪个团队（记录里的团队；没有记录团队的按工作目录对上团队的目录；对话、找不到的为 `null`，`janus_session::team_of`，`byTeam` 用同一条规则），`teamName`：那个团队现在的名字（团队已删除时用快照里的名字；没有团队时为 `null`），`project`：在用户项目文件夹里的对话是那个文件夹的名字，侧栏写在行尾（其他为 `null`），`delete`：现在能不能删除它（`{ok, why}`，和 [Run 的视图](20261206-http_api_run_views.md#run_view_page) 的 `actions.delete` 是同一条规则），`atWork`：它在干活（负责人正在开始或在进行，`RecordStatus::is_active`；排队中的、暂停中的不算），侧栏的进行中标记和收件箱「干活中」一组都按它，客户端不自己按状态判断，`origin`（`user`、`loop` 或 `steward`）；值班派的另有 `loopId`（派出它的值班）、`dispatchKey`（值班派发时给的）和 `sourceUrl`（值班派发时给的，可为 `null`），管家派的目标另有 `dispatchKey`（`steward:<用户消息>` 或 `follow-up:<跟进>`），别的来源没有这几个字段，`owner`：`run` 或 `solo`，客户端按它决定在哪个前缀下打开它。排队中的 Run 另有 `queuePosition`（1 是下一个），和状态在同一条查询里算出，按全局队列计，不受 `team` 过滤和分页影响；`GET /api/runs/{id}` 的 `run` 也带它，其余 Run 为 `null`；那里的 `run` 另有和列表每行相同的 `label`（按 `lang` 写好，排队中的就是「排队中 · 第 N 位」），排队页照它显示。

`next` 为 `null` 时已经是最后一页。排序按创建时间再按 `id`，翻页不会漏掉或重复同一毫秒创建的 Run。应用的侧栏对话和团队页的任务记录滚动到底时读下一页，所以无论有多少都能看到；收件箱读 `attention=1`，等用户处理的 Run 不会因为有了更新的 Run 而消失；数字员工统计只看最近的 50 个。

<a id="global_stream"></a>
### 全局事件流

`GET /api/stream` 是应用跟进所有 Run 的唯一通道（SSE），代替轮询。它不带完整事件，只推短通知，应用需要时再按 Run 读：

| SSE 事件 | `data` | 含义 |
| --- | --- | --- |
| `ready` | `{}` | 流已打开：应用此时读一次列表和收件箱 |
| `event` | `{"run", "owner", "seq", "type"}`，`artifact.published` 另带 `artifact` 和 `version` | 某个 Run 或 Solo 有了一条新事件（`run` 是它的 id，`owner` 是 `run` 或 `solo`）；应用重读一次收件箱（`GET /api/inbox`），服务端只把这个 Run 推进到新事件。Agent 发布了 Artifact 时，Mac 应用拿这一版的地址在浏览器里打开（见 [Artifacts](../domains/20261209-artifacts.md#viewer)） |
| `run` | `{"run", "owner", "status", "loop"}` | 列表上的某个 Run 或 Solo 变了（`owner` 同上）：新建、删除、状态变了（`set_status`、历史交付的验收），标题变了（对话的第一条消息给了它标题或被撤回，用户给目标 Run 或对话改了名，值班改了名字），目标 Run 被暂停、继续（列表的「已暂停」和 `atWork` 跟着变），或它离开了服务的内存（会话结束后：停止、让出座位、Agent 退出；最后一条事件和状态通知发出时它还在内存里，要等 Agent 进程退出才离开，这之前读到的视图仍是 `live`，「继续」被拒），`status` 是它现在的状态；应用读一次列表，列表要不要变只看这条，不从 `event` 去猜。值班派出的 Run 带 `loop`（值班的 id），应用也重读值班列表（`GET /api/loops`） |
| `loop` | `{"loop"}` | 某个值班变了（设置、下次醒来的时刻、醒着与否、派出的 Run）；应用重读值班列表（`GET /api/loops`）：列表的顺序由服务端按要不要先看排好，一个值班的状态变了顺序也会变 |
| `memory` | `{"team"}` | 某个[团队记忆](20261216-http_api_solos.md#memories)变了（写、改、删记忆，整理开始或结束）；应用只在读过这个团队记忆时重读它 |
| `library` | `{}` | 资源库在应用之外变了：Agent 用 MCP 路由 `run_code` 的 `save_as` 存下了一个 Skill，一个 MCP 服务器准备完（成功或失败），或 Git 来源的检查有了结果；应用只在读过资源库时重读它（`GET /api/library`） |
| `agents` | `{"agent"}` | 某个 Agent 的记录变了：配置检查走到下一步或结束、登录开始或结束；应用重读设置（`GET /api/setup`），检查结束时提示结果 |
| `employees` | `{}` | 有数字员工保存、换组、绑定 Agent 或删除了，不论来自哪个客户端还是 [`janus` 命令](20261205-cli.md)；应用重读设置（`GET /api/setup`） |
| `teams` | `{}` | 有团队保存或删除了，不论来自哪个客户端；应用重读设置（`GET /api/setup`），别处新建的团队不用等重新连上就出现在列表里 |
| `runtimes` | `{}` | 某个运行组件开始或结束安装、升级，切换了版本，或查到了更新的版本；应用只在读过运行组件时重读它们（`GET /api/runtimes`） |
| `inbox` | `{}` | 用户在某个客户端推迟、拿回或忽略了收件箱的一条；各客户端重读收件箱 |
| `steward` | `{}` | [管家](20261206-http_api_steward.md#steward)变了：设置、信息源、收集的结果（收进了新内容、出错或恢复，以及没收进新内容但页面上写的收集时刻换了一分钟）、唤醒开始或结束、消息、Wiki、跟进、日志；应用只在打开过管家页时重读它（`GET /api/steward`）。不带内容，配对的设备也收得到这一条 |
| `timeZone` | `{}` | Janus 的时区换了；应用重读时区（`GET /api/time-zone`）和各页，服务端写的时刻都按新时区重写 |
| `devices` | `{}` | 配对或取消配对了一台设备，或手机访问的开关变了；应用只在打开过「设置 › 手机访问」时重读开关和设备（`GET /api/phone-access`、`GET /api/devices`） |
| `lagged` | `{}` | 应用读得太慢漏了通知：重新读列表和收件箱 |

同一状态再设一次不发通知。一批通知在应用里合并处理（300 毫秒内的合成一次读取）。Mac 应用打开着的 Run 页仍用自己的 `/api/runs/{id}/stream`（Solo 是 `/api/solos/{id}/stream`）读完整事件，收到这个 Run 的 `run` 时也重读一次视图（离开内存不写事件）；Web 客户端只开这一条流，收到某个 Run 的通知时重读它的视图，见 [Web 客户端：跟进服务端](../architecture/20261126-web.md#live)。

<a id="run_preflight"></a>
### 创建前的提醒

`GET /api/runs/preflight?team=<团队 id>` 返回 `{"warnings": ["…"], "uncommitted": ["…"]}`，是创建这个团队的 Run 之前要告诉用户的事，只是提醒，不阻止创建。文字按应用的语言写。

- Git 仓库里有还没提交的改动：`uncommitted` 列出这些文件，`warnings` 一条列出前 5 个，说明任务可以带上这些改动开始，不带时从 `HEAD` 开始。应用问「带上还没提交的改动吗？」：「带上这些改动」以 `carry: true` 创建，「不带，从最近的提交开始」照常创建，也可以取消。
- 非 Git 目录上有进行中（`starting`、`running`）的 Run：每个一条，说明两个任务会直接改同一批文件；在这个目录里开着的对话也各一条。

- 非 Git 目录时 `uncommitted` 为空，有要提醒的事时应用弹出「继续执行？」，用户确认后照常 `POST /api/runs`。

没有要提醒的事时两个都是空数组。团队不存在或团队无效时返回 400，和创建时的错误相同。

<a id="images"></a>
### 图片

`POST /api/runs` 和 `message` 操作都可以带 `images`：

```json
{ "images": [{ "data": "<base64，也可以是 data URL>", "name": "截图.png", "mimeType": "image/png" }] }
```

- 类型按文件头识别，支持 PNG、JPEG、GIF、WebP，`mimeType` 只作参考。每张最多 10 MB，一次最多 10 张，否则返回 400，不保存任何图片。
- 带图片时 `goal` 或 `text` 可以为空。
- 请求体上限是 160 MB。
- 保存位置、Agent 收到的形式和事件字段见[图片附件](../domains/20261031-run_lifecycle.md#attachments)。

<a id="run_detail"></a>
### 详情

`GET /api/runs/{id}` 返回：

```json
{
  "run": { "id": "rmwhyr31u", "goal": "...", "workdir": "...", "status": "running", "snapshot": {} },
  "seq": 3792,
  "events": [],
  "live": true
}
```

`seq` 是最新一条事件的序号。带 `?after=<seq>` 时 `events` 只包含 `seq` 大于该值的事件，这个接口只读事件，不做别的计算。不带时返回全部事件；带 `events=0` 时不带事件，Mac 应用打开 Run 时这样读，会话要画的事件随视图来（`events=1`），整份日志只在审计页和回放时读（一个 1.4 万事件的 Run 有 7.5 MB）。由事件推出的状态在 [Run 的视图](20261206-http_api_run_views.md#run_view) 里。

`run.kind` 是 `goal`（目标，`/api/runs/{id}`）、`chat`（[对话](20261216-http_api_solos.md#chats)）、`loop`（[值班](20261216-http_api_solos.md#loops) 的会话）或 `consolidation`（[团队记忆的整理](20261216-http_api_solos.md#memories)，只有一轮，`resumeRun` 和 `message` 返回 400），后三种是 Solo，在 `/api/solos/{id}`。`live` 表示 Run 当前在内存中运行。`live` 为 `false` 的 Run 能执行的操作按状态：排队中（`queued`）只有 `start` 和 `cancel`；刚离开队列、还在准备（`starting`）的目标 Run 什么都不接受，返回 409；没能开始的（`failed` 且没有快照）只有 `resumeRun`，它重新排队；其余只有 `accept`、`resumeRun` 和 `message`，值班的会话另有 `answer`（先打开会话，回答它的问题）。

<a id="run_delete"></a>
### 删除

`DELETE /api/runs/{id}`（Solo 是 `DELETE /api/solos/{id}`）删除一个 Run 或 Solo 在 Janus 里留下的全部数据。值班的会话不单独删：这个接口对它删除整个值班，和 `DELETE /api/loops/{id}` 相同。

- SQLite 中这个 Run 的 `runs`（Solo 是 `solos`）、`events`、`attempts`、`outputs`、`verifications` 和 `commands` 行。
- `$JANUS_HOME` 下这个 Run 的三处目录（`Layout::record`）：`data/goals/<run>/`（成员资源包、图片附件、输出）、`logs/goals/<run>/`、`work/goals/<run>/`；对话是 `data/chats/<run>/`、`logs/chats/<run>/` 和它的工作目录 `work/chats/<run>/`，里面 Agent 留下的文件一起删除。
- 这个 Run 的 worktree（`work/goals/<run>/`）：先把还没合并回源分支的改动（已经提交和没提交的）存成补丁 `data/deleted-runs/<run>.patch`，再从原仓库移除 worktree。已经合并回源分支的结果不受影响。
- 这个 Run 的会话在 Agent 配置目录里留下的会话记录（`forget_sessions`）：会话 id 取自 `attempt.started`、`member.status` 和 `session.prompt` 事件，删除 Claude Code 的 `projects/<项目>/<会话>.jsonl`（和同名目录）、`session-env/<会话>/`，Codex 的 `sessions/<日期>/rollout-<时间>-<会话>.jsonl`，Pi 的 `sessions/<项目>/<时间>_<会话>.jsonl`（`pi-acp` 的会话 id 就是 Pi 的会话 id）。

删除和恢复同一个 Run 依次进行，不会删到一半时被一条消息恢复。已交付的 Run 还开着负责人会话时，先停止写入它的事件，再关闭会话，会话关闭时说的话不再写进已删除的 Run。先移除 worktree，再删除目录，最后在一个事务里删除 SQLite 行：worktree 里的改动存不成补丁（暂存或读出改动失败、补丁写不进去）或某个目录删不掉时返回 400，worktree 和 Run 的行都还在，排除原因后用同一个请求再删一次即可。

团队目录里的文件不在删除范围内：非 Git 目录中任务改过的文件保持原样；Git 仓库中任务的改动在 worktree 里，按上面存成补丁。`starting`、`running` 的目标 Run 返回 409：先停止它，因为进行中的会话和尝试还会写事件。对话只有自己的一个会话，会话打开时也可以删除：先停止写入事件，再关闭会话。Run 不存在返回 404，成功返回 `{"ok": true, "note": …}`：worktree 里有还没合并回去的改动、存成了补丁时，`note` 是按请求语言写好的一句话，写明补丁的完整路径，供客户端删除后显示；没有补丁时是 `null`。应用在删除前确认，见 [macOS 应用](../architecture/20261206-macos_ui_conventions.md#interaction)。

<a id="sse"></a>
### 事件流

`GET /api/runs/{id}/stream?after=<seq>&lang=<zh|en>`（Solo 是 `/api/solos/{id}/stream`）是 SSE：

1. 先发送 `seq > after` 的历史事件，再持续发送新事件。订阅发生在读取历史之前，两者之间不会漏事件。读不出历史事件时返回 400 和原因，不开流：当成没有历史接着发，客户端就永远收不到中间那段。`lang` 不认识时同样返回 400。
2. 每条消息的 `data` 是一个事件的 JSON。
3. 服务端广播缓冲溢出时，发送 `event: lagged`。客户端收到后应重新读取 `GET /api/runs/{id}`。
4. 事件之间还穿插 `event: live` 的实时帧：会话正在写的回复、思考和运行中的工具调用，还没有成为事件。实时帧不写库、不占 `seq`，漏掉也不要求重读，格式见[实时帧](20261031-acp_integration.md#live_frames)。运行中的工具调用在帧里带写好的 `verb`、`what`、`mono`，按 `lang`（不带时用 `PUT /api/language` 的语言）写。

### 导出

`GET /api/runs/{id}/export` 返回 `application/x-ndjson`，每行一个事件，文件名 `janus-<id>.jsonl`。

<a id="run_actions"></a>
## Run 操作

对一个 Run 的操作都发到 `POST /api/runs/{id}/actions`：[请求和重复发送](#run_action_request)、[操作类型](#run_action_types)、[能不能做](#run_action_rules)。

<a id="run_action_request"></a>
### 请求、重复发送和已了结的请求

```http
POST /api/runs/{id}/actions
Content-Type: application/json

{ "type": "answer", "key": "q-T2-1-0", "subtask": "T2", "answer": "alpha", "commandId": "...", "expectedSequence": 128 }
```

通用字段：

| 字段 | 说明 |
| --- | --- |
| `type` | 操作类型，见[操作类型](#run_action_types) |
| `commandId` | 可选。同一个 Run 内每个 `commandId` 只执行一次：执行前先占用（`claim_command`，状态 `running`），操作生效后记为 `done`，失败时释放这个 id，可以带它重试。之后带同一个 id 的请求不再执行：操作已生效时返回 `{"ok": true, "duplicate": true, "commandId": ...}`；还在执行（包括同时到达的请求）时返回 409；服务在执行中途退出的，重启后记为 `interrupted`，返回 409 并说明无法确认是否生效，调用方查看事件后换一个 `commandId` 重试。客户端在执行中途断开不影响操作：它在自己的任务里执行到底并记下结果，客户端带同一个 id 重试会得到结果，不会一直是 409 |
| `expectedSequence` | 可选。与 Run 当前最大 `seq` 不一致时返回 409，客户端应刷新后重试 |

成功返回 `{"ok": true}`。Run 不存在时返回 404；Run 当前的状态不允许这个操作时返回 409（`expectedSequence` 不一致、Run 已中断而操作要求它正在运行、Run 正在运行却要求从中断处继续）；其他错误返回 400，包括不认识的 `type` 和类型不对的字段（例如 `allow` 不是布尔值、`via` 不是 `mode` 或 `config`、`action` 不是 `accept`、`decline`、`cancel`），这时请求在占用 `commandId` 之前就被拒绝。请求体按 `ActionRequest` 读取，操作是带标签的枚举 `RecordAction`（应用里叫 `RunAction`），`commandId`、`expectedSequence` 和已经处理过的请求由会话层统一检查（`Sessions::request_action`），之后交汇处按属主交给 Run 或 Solo（`Holding::request_action`，经 `Holds::act`）。

`answer`、`approve`、`input` 回答的请求已经了结时不再执行，返回成功和一句按 `lang` 写的说明：已经在别处（另一个客户端、管家、负责人）回答过时是 `{"ok": true, "settled": "answered", "note": "这个请求已经在别处回答了"}`，已经撤回（负责人不再等这个回答、Agent 取消了请求）时 `settled` 是 `withdrawn`。客户端把 `note` 显示给用户，不当作失败（`ActionReply::Settled`）。`key` 从来没有出现过时仍返回 400「没有等待中的决定」。

<a id="run_action_types"></a>
### 操作类型

每种 `type` 要带的其他字段：

| `type` | 其他字段 | 说明 |
| --- | --- | --- |
| `answer` | `key`、`subtask`、`answer`、`note` | 回答提问；回答负责人用 `ask_user` 提的问题时 `subtask` 为空 |
| `approve` | `key`、`subtask`、`member`、`allow`、`option`、`label` | 处理审批请求，`option` 是 Agent 给出的 `optionId` |
| `input` | `key`、`subtask`、`member`、`action`、`content` | 处理表单请求，`action` 是 `accept`、`decline` 或 `cancel` |
| `message` | `text`、`images`（可选，见[图片](#images)），`member` 或 `subtask` | 给会话发消息，`text` 和 `images` 至少有一个；Run 已中断时先恢复。已交付和已验收的 Run 作为普通对话继续；服务重启后第一次发消息会重新打开负责人会话（能加载原会话就加载，否则新建会话并带上简要上下文），不重跑已有子任务。`text` 中的 `@路径` 作为文件引用交给 Agent，见 [ACP 集成](20261031-acp_integration.md#methods) |
| `goal` | `text` | 给目标 Run 的负责人一个新目标：服务端把它写成负责人的 `/goal <目标>`（换行并成空格，和创建时一样截到 3800 个字符）发给负责人：负责人正在做时打断这一轮（`message.routed` 的 `delivery` 为 `interrupt`），新目标紧接着作为下一轮单独发出，空闲时直接作为新的一轮，用户接管着负责人时等于交还（记一条 `session.handed_back`），再照上面处理；Agent 用自己的 `/goal` 换掉目标；之后视图的 `run.goalNow` 是它。`text` 为空、或 Run 不是目标（对话、值班）时返回 400；Run 不在服务里时和 `message` 一样先恢复 |
| `retract` | `id`，`member` 或 `subtask` | 撤回用户在这个会话里最近发的一条消息（`id` 是视图里这个会话的 `retract.id`）：还没送到的从队列或留言里拿掉，Agent 已经读到的先停下正在进行的这一轮，下一条消息告诉它以新的为准，见[撤回消息](../domains/20261031-run_lifecycle.md#retract)。不是最近一条、已经撤回过或是斜杠命令时返回 400。Run 不在服务里时只写记录，不重新打开会话 |
| `control` | `id`、`value`、`via`（`mode` / `config`，默认 `config`），`member` 或 `subtask` | 切换打开着的会话的模型、推理强度或模式；`id` 或 `value` 为空时拒绝；会话没有打开时报错。见[会话中切换控制项](20261031-acp_integration.md#session_controls) |
| `interrupt` | `member` 或 `subtask` | 打断当前一轮 |
| `takeOver` | `member` 或 `subtask` | 接管会话，Agent 每轮结束后等用户消息 |
| `handBack` | `member` 或 `subtask` | 交还托管 |
| `finish` | `member` 或 `subtask` | 以当前结果结束会话 |
| `pause` / `resume` | 无 | 暂停时进行中的尝试继续完成，不再启动新子任务；暂停的 Run 让出派发队列的名额。只在 `starting`、`running` 时有效；已暂停时 `pause`、没暂停时 `resume` 返回 400。交付、失败、取消、中断结束暂停 |
| `start` | 无 | 让排队的 Run 立即开始，不等名额。只对 `queued` 的 Run 有效 |
| `cancel` | 无 | 取消 Run，终止所有会话；排队的 Run 取消后不再开始。交付过的 Run（结果已在用户的分支或目录里）和 `accepted`、`cancelled` 等已结束的 Run 返回错误，见[用户操作](../domains/20261031-run_lifecycle.md#user_actions) |
| `accept` | 无 | 验收，只对 `delivered` 的 Run 有效；Run 不在运行时也可以执行。在 worktree 中的 Run，结果通常在交付时已经合并回源分支（`run.merged`），验收不再提交，验收说明写明结果已在哪个提交；交付时没能合并的，验收时 Janus 提交全部改动，把结果快进到合并目标（必要时先变基到最新的分支上，`run.accepted` 的 `data.branch`、`data.commit`）；没有新的改动时不提交。合并不下去（变基冲突、worktree 里有没做完的操作、分支或 worktree 的历史被改写、用户目录里未提交的改动或没纳入版本管理的同名文件挡路）时返回成功：用户的目录和分支不变，给负责人发一条消息（`user.message`，`actor` 为 `janus`），要它在 worktree 里处理、需要时问用户，之后它的每一轮结束都再次交付并合并（[ADR](../decisions/20261128-lead_handles_merge_back.md)）。失败（Git 没有配置提交身份、worktree 或仓库不在了）返回 400，错误信息说明原因，Run 仍是 `delivered`，见[工作目录](../domains/20261206-run_workdir.md#workdir_model) |
| `mergeTarget` | `branch` | 结果从下一次合并起合并到哪里：任务开始时检出的分支，或任务自己的新分支 `janus/<run>`，别的分支返回 400；不在 Git 仓库副本里的 Run 也返回 400。记一条 `run.merge_target`（`actor` 为 `user`），Run 在不在运行都可以，选的和现在相同时什么都不记；负责人的会话开着时，Janus 给它发一句说明（结果合并到哪里、推送到哪里），之后新开的会话说明里就是新的去向。视图的 `page.git` 写好来源、去向和这两个选项（`targets` 的 `body` 就是这个请求），见[工作目录](../domains/20261206-run_workdir.md#workdir_model) |
| `resumeRun` | 无 | 从中断处继续，只对 `interrupted`、`failed`、`delivered`、`accepted` 的 Run 有效；Run 正在运行时返回 409 |
| `rename` | `title` | 给目标 Run 或对话另起一个标题：去掉首尾空白，中间的换行和连续空白并成一个空格，之后列表的 `title`、视图的 `page.title` 和收件箱的 `runTitle` 都用它。目标 Run 的目标不变，负责人不会收到消息；对话之后的第一条消息不再成为标题，撤回第一条消息也不清空它。记一条 `run.renamed`（`actor` 为 `user`），和现在的标题相同时什么都不记；改完通知全局事件流（`run`）。`title` 为空或超过 100 个字、Run 是值班或整理时返回 400，错误写明原因。Run 在不在服务里都可以，不重新打开会话，见[改名](../domains/20261031-run_lifecycle.md#record_title) |
| `open` | 无 | 用户在应用里打开了这个对话：会话关着（被对话池或座位关掉、服务重启、出错结束）时重新打开，不发任何消息；开着时记为刚用过，排到对话池里最后才关。已停止的对话什么都不做，返回成功。只对对话有效，其他 Run 返回 400，见[对话](../domains/20261120-chats.md#chat_session) |

<a id="run_action_rules"></a>
### 能不能做

排队的 Run 只接受 `start` 和 `cancel`，其余操作返回 409；刚离开队列、还在准备的 Run 也返回 409，稍后再试。

`pause`、`resume`、`cancel`、`start`、`accept`、`resumeRun` 和删除（`DELETE /api/runs/{id}`）能不能做由记录种类自己的规则决定（目标 Run 是 `backend/crates/janus-model/src/run/ops.rs` 的 `GoalFacts::allowed`，Solo 是 `backend/crates/janus-model/src/solo/ops.rs` 的 `SoloFacts::allowed`，共用的操作和原因在 `backend/crates/janus-model/src/record/ops.rs`）：执行时用它拒绝，[Run 的视图](20261206-http_api_run_views.md#run_view_page) 的 `actions` 和[列表](#run_list) 每行的 `delete` 也用它回答，所以客户端显示能做的操作和服务端接受的一致。它拒绝时，Run 的状态不允许（排队、没能开始、正在开始、已经中断或不在进行、正在进行却要求继续、目标还在干活却要求删除）返回 409，其余（对话、值班和整理的暂停、继续和验收（只有目标 Run 有），值班的停止、交付过后停止、状态不对的暂停和验收、已暂停时暂停、没暂停时继续、负责人还在这一轮或还有请求时验收）返回 400。
