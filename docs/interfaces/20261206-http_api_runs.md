# HTTP API：Run

本文是 Run 的接口参考：开始、列表、侧栏、全局事件流、图片、详情、删除、事件流和导出，以及发消息、停止、验收等 Run 操作。对话、值班和项目记忆各自的接口见 [HTTP API：Solo](20261216-http_api_solos.md)。对话、值班的会话和整理是 [Solo](../decisions/20261210-solos_and_session_layer.md)：它们的详情、事件流、操作、删除和导出与目标 Run 是同一份接口，路径在 `/api/solos/{id}/…` 下（目标 Run 在 `/api/runs/{id}/…`），id 不属于这个前缀时返回 404；下文写 `/api/runs/{id}` 的地方，Solo 都换成 `/api/solos/{id}`。服务端为客户端算好的 Run 的视图、输入框的建议和收件箱见 [HTTP API：Run 的视图与收件箱](20261206-http_api_run_views.md)，用量账本见[用量](20261213-usage.md)，通用约定和鉴权见 [HTTP API](20261031-http_api.md)，全部路由见 [HTTP API：路由表](20261213-http_api_routes.md)。

## 导航

- [Run](#runs)：修改开始一件事、列表、侧栏、详情、删除、事件流和全局事件流时阅读。
- [Run 操作](#run_actions)：修改发消息、停止、验收等操作时阅读。

<a id="runs"></a>
## Run

<a id="start"></a>
### 开始

```http
POST /api/start
Content-Type: application/json

{ "project": "w123", "who": { "preset": "p1" }, "text": "为 calc 增加除法" }
```

开始一件事只有这一个接口。是对话还是任务由服务端按 `who` 决定：一个人（数字员工或 Agent 本身）是[对话](../domains/20261120-chats.md)，团队（预设或临时队伍）是任务。实现在 `backend/src/api/start.rs`。

| 字段 | 必填 | 说明 |
| --- | --- | --- |
| `who` | 是 | 谁来做，四种写法见[谁来做](../domains/20261031-agents_and_employees.md#teams) |
| `project` | 否 | 项目 id。不写就是临时对话，在自己的目录里，只能和一个人聊 |
| `text` | 团队必填 | 任务的目标，带 `images` 时可以为空；对话的第一条消息，可以不写，会话打开后等用户先说 |
| `images` | 否 | 一起粘贴的图片，见[图片](#images) |
| `controls` | 否 | 只有一个人时能带：这次的会话选项，按选项 id。只对这个对话有效，不改数字员工；Agent 不提供的值不用 |
| `carry` | 否 | 只有团队时能带：`true` 时任务的副本带上项目文件夹里还没提交的改动（跟踪文件的改动和没纳入版本、没被忽略的新文件），用户文件夹里的改动原样保留，见[工作目录](../domains/20261206-run_workdir.md#workdir_model)；默认从 `HEAD` 开始 |
| `swap` | 否 | 这次把额度用完的 Agent 换成哪个，`{原来的 Agent id: 换成的 Agent id}`，照 `/api/start/draft` 返回的 `swap` 传。只对这一次有效，数字员工和团队不变；换成的 Agent 接不了手时返回 400，见[额度用完](../domains/20261031-run_lifecycle.md#quota) |
| `tokenReference` | 否 | 只有团队时能带：Token 用量参考值（正整数），默认取 `JANUS_RUN_TOKEN_REFERENCE`。达到参考值后所有子任务照常运行 |

返回 `{"id", "owner"}`：`owner` 是 `run` 时用 `/api/runs/{id}` 读，是 `solo` 时用 `/api/solos/{id}` 读。

下面的情况返回 400，什么都不创建：不认识的字段、不该一起出现的字段、项目或人不存在、数字员工没有绑定 Agent、Agent 的运行环境不完整、文件夹不在了、团队不合规则。对话已经建好、只是第一条消息发不出去（例如图片无效）时照常返回 id，对话里写明原因。任务先进[派发队列](../domains/20261031-run_lifecycle.md#dispatch_queue)：有名额时准备好才返回；没有名额时状态是 `queued`，空出名额后自动开始。

<a id="start_draft"></a>
### 开始之前

`POST /api/start/draft?lang=` 收 `project`、`who`、`controls` 和 `swap`，都可以不写，返回开始页要显示的东西，不创建任何东西：

| 字段 | 说明 |
| --- | --- |
| `who`、`whoName`、`team` | 谁来做、怎样称呼、是不是团队。没写 `who` 时取项目的默认；没有项目时取用户上次聊的 Agent，没聊过取第一个能用的，一个都没有时为 `null` |
| `place` | `{folder, branch, line}`，在哪做。`line` 写明是直接改这个文件夹，还是在副本里做、交付时合并回哪个分支。临时对话为 `null` |
| `uncommitted` | `{files, line, canCarry}`，文件夹里没提交的改动；没有时为 `null`。`canCarry` 为真时可以选择带上 |
| `controls` | `[{id, name, via, current, options, value, label}]`，一个人时的模型、推理强度和模式，和对话里输入框下的控件同一个形状。`current` 是开始时会用的值：这次选的，否则数字员工自己的（Agent 本身是上次聊时用的），否则 Agent 的默认值。只有一个可选值的不列；Agent 还没通过检查时为空 |
| `quota` | 这次要用、但上次用到时额度用完了的 Agent，每个是 `{agent: {id, name}, members, instead, line, swappedLine}`：谁在用它，建议换成谁（没有能换的为 `null`），照旧用它和换掉时各写什么。都没有用完时为空 |
| `swap` | 这次换掉的 Agent，`{原来的 id: 换成的 id}`。请求没写 `swap` 时就是建议的那些；写 `{}` 表示都用自己的。`controls` 和 `problems` 按换掉以后的 Agent 给 |
| `warnings` | 正在同一个文件夹里干活的对话和任务，每个一句。只是提醒，不阻止开始。在副本里做时没有 |
| `problems` | `[{text, action, tab}]`，现在开始不了的原因：人被删除、没绑 Agent、Agent 没通过检查、团队不合规则、文件夹不在了。`action` 和 `tab` 是修好它的按钮和设置页，没有对应的设置页时为 `null` |

<a id="run_list"></a>
### 列表

`GET /api/records` 把任务和对话合在一起，从新到旧列出，一次一页，返回 `{"records": [...], "next": "<cursor>"}`。值班自己的会话和项目记忆的整理不在里面，它们在各自的页面上；值班派出的任务和对话在。

| 参数 | 说明 |
| --- | --- |
| `project` | 只列这个项目的（快照中的 `snapshot.project.id`），项目移除以后仍可以用原来的 id 查 |
| `loose` | `1` 时只列临时对话，不能和 `project` 一起写 |
| `loop` | 只列这个值班派出的 |
| `limit` | 每页几个，默认 50，最多 500 |
| `cursor` | 上一页返回的 `next`，读它后面的一页；格式不对返回 400 |
| `lang` | `zh` 或 `en`，服务写给每行的文字用的语言；不带时用应用最近告诉服务的语言 |

`next` 为 `null` 时已经是最后一页。排序按创建时间再按 `id`，翻页不会漏掉或重复同一毫秒创建的记录。

每行（`ListedRecord`，`backend/crates/janus-holding/src/lists.rs`）有记录自己的 `id`、`kind`（`goal` 或 `chat`）、`goal`、`workdir`、`status`、`createdAt`、`origin`（`user`、`loop` 或 `steward`），以及：

| 字段 | 说明 |
| --- | --- |
| `owner` | `run` 或 `solo`，客户端按它决定在哪个前缀下打开和操作它 |
| `title` | 列表里怎样称呼它：用户起的名字，或目标、第一条消息的第一行（去掉 Markdown 标记）；对话还没有消息时是「和 … 的新对话」 |
| `people` | 谁在做，画头像用：`[{id, name, color, initials, avatar, agentKind}]`，负责人在最前。任务开始前的准备阶段还没有成员快照，按 `who` 给出。Agent 本身带 `agentKind`、`id` 是 Agent 的 id；数字员工没有 `agentKind` |
| `label` | 状态胶囊 `{text, tone}`：对话是「会话中」或「已结束」，排队中的写第几位，暂停的写「已暂停」；最近一次交付有没完成的，或结果先没合并的，写琥珀色的「已交付 · 有没完成的」 |
| `waiting` | 收件箱里有它的几条；大于 0 时行首是琥珀色的点 |
| `time` | 行尾的一小段字。等用户的写收件箱里最急那一条的说法（如「等你验收」「失败了」）；在进行的写「进行中」；排队、暂停、停止、失败的写状态；其余写最后有动静的时间：今天写时刻，昨天写「昨天」，一周内写「3 天」，再早写日期 |
| `atWork` | 现在在干活：任务正在开始或进行、没有暂停，或对话正在一轮里。客户端不自己按状态判断 |
| `project`、`projectName` | 属于哪个项目，和项目现在的名字；项目移除后是快照里的名字；临时对话都是 `null` |
| `delete` | 现在能不能删除它（`{ok, why}`），和[视图](20261206-http_api_run_views.md#run_view_page)的 `actions.delete` 是同一条规则 |
| `queuePosition` | 排队中的任务排在第几（1 是下一个），和状态在同一条查询里算出，按全局队列计；其余为 `null`。`GET /api/runs/{id}` 的 `run` 也带它和 `label` |
| `loopId`、`dispatchKey`、`sourceUrl` | 值班派出的才有 `loopId`（哪个值班）；`dispatchKey` 和 `sourceUrl` 是派发时给的，管家派的只有 `dispatchKey`（`steward:<用户消息>` 或 `follow-up:<跟进>`） |
| `snapshot` | 快照的精简版：`project` 的 `id`、`name`、`path`，和 `who`、`team`。完整快照在 `GET /api/runs/{id}` 的 `run.snapshot`（一页 30 个任务带完整快照约 600 KB） |

`time` 不写「12 分钟」这类会过时的说法：列表只在有通知时重读，没有动静的行会一直停在读到时的字上。

<a id="sidebar"></a>
### 侧栏

`GET /api/sidebar?lang=` 返回侧栏的全部内容，行和[列表](#run_list)的行相同：

| 字段 | 说明 |
| --- | --- |
| `cloning` | 正在克隆和没克隆下来的项目，最近开始的在前：`[{id, name, path, url, state, line, why}]`。`state` 是 `cloning`、`stopping`（取消了，还没停下）或 `failed`；`line` 是行尾的字；`why` 是没成功的原因，其余为 `null`。克隆完就变成 `projects` 里 `id` 相同的一项，见[新项目的文件夹从哪里来](../domains/20261031-agents_and_employees.md#project_from) |
| `projects` | 每个项目一组，新建的在前：`id`、`name`、`waiting`（收件箱里属于它的条数，含值班的）、`working`（在干活的任务、对话和值班数）、`loops`、`records`、`more` |
| `projects[].loops` | 项目的值班合成的一行：`{count, waiting, line}`，`waiting` 是项目的 `waiting` 里属于值班的条数，`line` 是行尾的字：「进行中」、最早一次开工的时间、「等你叫它」或「已暂停」。没有值班时为 `null` |
| `loose`、`looseMore` | 临时对话，和没有列出的个数 |
| `removed` | 已移除的项目里做过的事：`[{id, name, records, more}]`，按快照里项目的 id 归组，名字取其中最新一条记录里的，最近做过事的在前 |
| `byState` | 同一批记录按状态分组：`[{key, label, records, more}]`，依次是 `waiting`（等你）、`working`（进行中，含排队中的）和 `other`（其他），空的组不出现 |

列多少由服务端定：项目列最近 5 个，临时对话、每个已移除的项目和「其他」列最近 30 个，「等你」和「进行中」全列。收件箱里有的记录不论多旧都列出。`more` 是没有列出的个数，点开后用[列表](#run_list)按项目读。

应用在每次通知后重读侧栏，所以它不打开每条记录的快照，也不扫事件日志：先用索引读全部记录的开头几列（`RecordsDb::record_heads`）分组和计数，只为列出的那几行读快照和日志的最后一条；等用户的事取自收件箱，和收件箱共用视图的缓存。

<a id="global_stream"></a>
### 全局事件流

`GET /api/stream` 是应用跟进所有 Run 的唯一通道（SSE），代替轮询。它不带完整事件，只推短通知，应用需要时再按 Run 读：

| SSE 事件 | `data` | 含义 |
| --- | --- | --- |
| `ready` | `{}` | 流已打开：应用此时读一次侧栏和收件箱 |
| `event` | `{"run", "owner", "seq", "type"}`，Agent 发布的 `artifact.published` 另带 `artifact` 和 `version`（Janus 自己发布的不带） | 某个 Run 或 Solo 有了一条新事件（`run` 是它的 id，`owner` 是 `run` 或 `solo`）；应用重读一次收件箱（`GET /api/inbox`）和侧栏（`GET /api/sidebar`），服务端只把这个 Run 推进到新事件。Agent 发布了 Artifact 时，Mac 应用拿这一版的地址在浏览器里打开（见 [Artifacts](../domains/20261209-artifacts.md#viewer)） |
| `run` | `{"run", "owner", "status", "loop"}` | 列表上的某个 Run 或 Solo 变了（`owner` 同上）：新建、删除、状态变了（`set_status`、历史交付的验收），标题变了（对话的第一条消息给了它标题或被撤回，用户给目标 Run 或对话改了名，值班改了名字），目标 Run 被暂停、继续（列表的「已暂停」和 `atWork` 跟着变），或它离开了服务的内存（会话结束后：停止、让出座位、Agent 退出；最后一条事件和状态通知发出时它还在内存里，要等 Agent 进程退出才离开，这之前读到的视图仍是 `live`，「继续」被拒），`status` 是它现在的状态；应用重读侧栏和打开着的列表。值班派出的 Run 带 `loop`（值班的 id），应用也重读值班列表（`GET /api/loops`） |
| `loop` | `{"loop"}` | 某个值班变了（设置、下次醒来的时刻、醒着与否、派出的 Run）；应用重读值班列表（`GET /api/loops`）：列表的顺序由服务端按要不要先看排好，一个值班的状态变了顺序也会变 |
| `memory` | `{"project"}` | 某个[项目记忆](20261216-http_api_solos.md#memories)变了（写、改、删记忆，整理开始或结束）；应用只在读过这个项目记忆时重读它 |
| `library` | `{}` | 资源库在应用之外变了：Agent 用 MCP 路由 `run_code` 的 `save_as` 存下了一个 Skill，一个 MCP 服务器准备完（成功或失败），或 Git 来源的检查有了结果；应用只在读过资源库时重读它（`GET /api/library`） |
| `agents` | `{"agent"}` | 某个 Agent 的记录变了：配置检查走到下一步或结束、登录开始或结束；应用重读设置（`GET /api/setup`），检查结束时提示结果 |
| `employees` | `{}` | 有数字员工保存、换组、绑定 Agent 或删除了，不论来自哪个客户端还是 [`janus` 命令](20261205-cli.md)；应用重读设置（`GET /api/setup`） |
| `projects` | `{}` | 有项目或团队预设保存或移除了，不论来自哪个客户端，或一个克隆开始、结束或取消了；应用重读设置（`GET /api/setup`）和侧栏 |
| `runtimes` | `{}` | 某个运行组件开始或结束安装、升级，切换了版本，或查到了更新的版本；应用只在读过运行组件时重读它们（`GET /api/runtimes`） |
| `inbox` | `{}` | 用户在某个客户端推迟、拿回或忽略了收件箱的一条；各客户端重读收件箱 |
| `steward` | `{}` | [管家](20261206-http_api_steward.md#steward)变了：设置、信息源、收集的结果（收进了新内容、出错或恢复，以及没收进新内容但页面上写的收集时刻换了一分钟）、唤醒开始或结束、消息、Wiki、跟进、日志；应用只在打开过管家页时重读它（`GET /api/steward`） |
| `timeZone` | `{}` | Janus 的时区换了；应用重读时区（`GET /api/time-zone`）和各页，服务端写的时刻都按新时区重写 |
| `lagged` | `{}` | 应用读得太慢漏了通知：重新读侧栏和收件箱 |

同一状态再设一次不发通知。一批通知在应用里合并处理（300 毫秒内的合成一次读取）。Mac 应用打开着的 Run 页仍用自己的 `/api/runs/{id}/stream`（Solo 是 `/api/solos/{id}/stream`）读完整事件，收到这个 Run 的 `run` 时也重读一次视图（离开内存不写事件）。

<a id="images"></a>
### 图片

`POST /api/start` 和 `message` 操作都可以带 `images`：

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

`run.kind` 是 `goal`（目标，`/api/runs/{id}`）、`chat`（[对话](20261216-http_api_solos.md#chats)）、`loop`（[值班](20261216-http_api_solos.md#loops) 的会话）或 `consolidation`（[项目记忆的整理](20261216-http_api_solos.md#memories)，只有一轮，`resumeRun` 和 `message` 返回 400），后三种是 Solo，在 `/api/solos/{id}`。`live` 表示 Run 当前在内存中运行。`live` 为 `false` 的 Run 能执行的操作按状态：排队中（`queued`）只有 `start` 和 `cancel`；刚离开队列、还在准备（`starting`）的目标 Run 什么都不接受，返回 409；没能开始的（`failed` 且没有快照）只有 `resumeRun`，它重新排队；其余只有 `accept`、`resumeRun` 和 `message`，值班的会话另有 `answer`（先打开会话，回答它的问题）。

<a id="run_delete"></a>
### 删除

`DELETE /api/runs/{id}`（Solo 是 `DELETE /api/solos/{id}`）删除一个 Run 或 Solo 在 Janus 里留下的全部数据。值班的会话不单独删：这个接口对它删除整个值班，和 `DELETE /api/loops/{id}` 相同。

- SQLite 中这个 Run 的 `runs`（Solo 是 `solos`）、`events`、`attempts`、`outputs` 和 `commands` 行。
- `$JANUS_HOME` 下这个 Run 的三处目录（`Layout::record`）：`data/goals/<run>/`（成员资源包、图片附件、输出）、`logs/goals/<run>/`、`work/goals/<run>/`；对话是 `data/chats/<run>/`、`logs/chats/<run>/` 和它的工作目录 `work/chats/<run>/`，里面 Agent 留下的文件一起删除。
- 这个 Run 的 worktree（`work/goals/<run>/`）：先把还没合并回源分支的改动（已经提交和没提交的）存成补丁 `data/deleted-runs/<run>.patch`，再从原仓库移除 worktree。已经合并回源分支的结果不受影响。
- 这个 Run 的会话在 Agent 配置目录里留下的会话记录（`forget_sessions`）：会话 id 取自 `attempt.started`、`member.status` 和 `session.prompt` 事件，删除 Claude Code 的 `projects/<项目>/<会话>.jsonl`（和同名目录）、`session-env/<会话>/`，Codex 的 `sessions/<日期>/rollout-<时间>-<会话>.jsonl`，Pi 的 `sessions/<项目>/<时间>_<会话>.jsonl`（`pi-acp` 的会话 id 就是 Pi 的会话 id）。

删除和恢复同一个 Run 依次进行，不会删到一半时被一条消息恢复。已交付的 Run 还开着负责人会话时，先停止写入它的事件，再关闭会话，会话关闭时说的话不再写进已删除的 Run。先移除 worktree，再删除目录，最后在一个事务里删除 SQLite 行：worktree 里的改动存不成补丁（暂存或读出改动失败、补丁写不进去）或某个目录删不掉时返回 400，worktree 和 Run 的行都还在，排除原因后用同一个请求再删一次即可。

项目文件夹里的文件不在删除范围内：非 Git 目录中任务改过的文件保持原样；Git 仓库中任务的改动在 worktree 里，按上面存成补丁。`starting`、`running` 的目标 Run 返回 409：先停止它，因为进行中的会话和尝试还会写事件。对话只有自己的一个会话，会话打开时也可以删除：先停止写入事件，再关闭会话。Run 不存在返回 404，成功返回 `{"ok": true, "note": …}`：worktree 里有还没合并回去的改动、存成了补丁时，`note` 是按请求语言写好的一句话，写明补丁的完整路径，供客户端删除后显示；没有补丁时是 `null`。应用在删除前确认，见 [macOS 应用](../architecture/20261206-macos_ui_conventions.md#interaction)。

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
| `quota` | `key`、`to`（可选）、`always`（可选） | 一个 Agent 额度用完以后怎样接着做：`to` 是这些成员换成的 Agent，只能是待处理里列出的 `choices` 之一；不带是「我处理好了」，还用原来的。`always` 把 `to` 记成这个 Agent 的备用，以后直接换，要和 `to` 一起带。没有这个 `key`（处理过了）、`to` 不能接手、`always` 没带 `to` 时返回 400。任务和对话都有效，不在服务里时先打开，见[额度用完](../domains/20261031-run_lifecycle.md#quota) |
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
| `mergeTarget` | `branch`、`now`（可选，默认 `false`） | 结果从下一次合并起放到哪里：任务开始时检出的分支，或一个新分支（默认是任务自己的 `janus/<run>`，也可以另起名字）。名字不合法、和已有的分支重名或互为目录、Run 不在 Git 仓库副本里时返回 400。记一条 `run.merge_target`（`actor` 为 `user`），Run 在不在运行都可以，选的和现在相同时什么都不记；负责人的会话开着时，Janus 告诉它结果放到哪里、推送到哪里，之后新开的会话说明里就是新的去向。`now: true` 是「先放到新分支」：交付了、结果还不在任何分支上时，立刻建分支并把结果放上去，另记一条 `run.merged`（`actor` 为 `user`），Run 仍是 `delivered`；还没交付、负责人这一轮没结束、`branch` 是任务开始时的分支或正检出在某个目录里、副本里有没做完的 git 操作、没有新的改动时返回 400，什么都不记（排队和正在准备的 Run 返回 409）。视图的 `page.git.targets` 和 `review.newBranch` 写好了选项，`body` 就是这个请求，见[工作目录](../domains/20261206-run_workdir.md#workdir_model) |
| `resumeRun` | 无 | 从中断处继续，只对 `interrupted`、`failed`、`delivered`、`accepted` 的 Run 有效；Run 正在运行时返回 409 |
| `rename` | `title` | 给目标 Run 或对话另起一个标题：去掉首尾空白，中间的换行和连续空白并成一个空格，之后列表的 `title`、视图的 `page.title` 和收件箱的 `runTitle` 都用它。目标 Run 的目标不变，负责人不会收到消息；对话之后的第一条消息不再成为标题，撤回第一条消息也不清空它。记一条 `run.renamed`（`actor` 为 `user`），和现在的标题相同时什么都不记；改完通知全局事件流（`run`）。`title` 为空或超过 100 个字、Run 是值班或整理时返回 400，错误写明原因。Run 在不在服务里都可以，不重新打开会话，见[改名](../domains/20261031-run_lifecycle.md#record_title) |
| `project` | `project` | 把临时对话放进这个项目：之后在项目的文件夹里干活，它写过的文件一起搬过去，同名的不覆盖。只对没停止的临时对话有效；正在一轮中、已经在项目里时返回 409，值班、整理和目标 Run 返回 400，项目或它的文件夹不在时返回 400，什么都不动。记一条 `run.in_project`，见[临时对话放进项目](../domains/20261120-chats.md#into_project) |
| `crew` | `team` | 给项目里的对话拉人，或给目标 Run 改队伍：`team` 是 `{lead, seats, preset?}`，含负责人，是改完以后的整支队伍；返回 `{"ok": true, "owner": "run"}`。目标 Run 开始前可以整支换掉，开始后能加人、减人、改分身数，负责人不能换；换负责人、队伍没有变、已停止、团队不合规则或新来的人的 Agent 不能用时返回 400，正在准备时返回 409，什么都不改。记 `run.crew_changed`，见[进行中改队伍](../domains/20261031-run_lifecycle.md#crew_change)。对话从此是一个目标 Run，id 不变，之后从 `/api/runs/{id}` 读。没说过话、临时对话、值班和整理返回 400，正在一轮中返回 409；团队不合规则或有人的 Agent 不能用时返回 400，对话不变。记 `run.crew`，见[对话中途拉人](../domains/20261120-chats.md#bring_in) |
| `open` | 无 | 用户在应用里打开了这个对话：会话关着（被对话池或座位关掉、服务重启、出错结束）时重新打开，不发任何消息；开着时记为刚用过，排到对话池里最后才关。已停止的对话什么都不做，返回成功。只对对话有效，其他 Run 返回 400，见[对话](../domains/20261120-chats.md#chat_session) |

<a id="run_action_rules"></a>
### 能不能做

排队的 Run 只接受 `start`、`crew` 和 `cancel`，其余操作返回 409；刚离开队列、还在准备的 Run 也返回 409，稍后再试。

`pause`、`resume`、`cancel`、`start`、`accept`、`resumeRun`、`project`、`crew` 和删除（`DELETE /api/runs/{id}`）能不能做由记录种类自己的规则决定（目标 Run 是 `backend/crates/janus-model/src/run/ops.rs` 的 `GoalFacts::allowed`，Solo 是 `backend/crates/janus-model/src/solo/ops.rs` 的 `SoloFacts::allowed`，共用的操作和原因在 `backend/crates/janus-model/src/record/ops.rs`）：执行时用它拒绝，[Run 的视图](20261206-http_api_run_views.md#run_view_page) 的 `actions` 和[列表](#run_list) 每行的 `delete` 也用它回答，所以客户端显示能做的操作和服务端接受的一致。它拒绝时，Run 的状态不允许（排队、没能开始、正在开始、已经中断或不在进行、正在进行却要求继续、目标还在干活却要求删除）返回 409，其余（对话、值班和整理的暂停、继续和验收（只有目标 Run 有），值班的停止、交付过后停止、状态不对的暂停和验收、已暂停时暂停、没暂停时继续、负责人还在这一轮或还有请求时验收）返回 400。
