# HTTP API：Run 的视图与收件箱

本文是服务端由事件推出、客户端只展示的几种结果的接口参考：一个 Run 的视图、输入框的建议、会话的资源和跨 Run 的收件箱。一个 Run 的用量账本、按时间段的用量和模型价格见[用量](20261213-usage.md)。Run 的创建、事件流和操作见 [HTTP API：Run](20261206-http_api_runs.md)，客户端怎样画它们见 [macOS 应用的会话页](../architecture/20261206-macos_run_page.md)。

## 导航

- [Run 的视图](#run_view)：修改 `GET /api/runs/{id}/view` 或 `backend/crates/janus-view/src/lib.rs` 给出的字段时阅读。
- [输入框的建议](#run_suggest)：修改会话输入框对草稿的建议时阅读。
- [会话的资源](#run_resources)：修改 `/janus:mcp`、`/janus:skills` 读的会话资源时阅读。
- [收件箱](#inbox)：修改收件箱的接口、条目或已读时阅读。

<a id="run_view"></a>
## Run 的视图

`GET /api/runs/{id}/view?until=<seq>&lang=<zh|en>&detail=<0|1>&session=<会话>&events=<0|1>&open=<行 id,…>` 返回这个 Run 由事件推出的一切（`backend/crates/janus-view/src/lib.rs`），应用和以后的其他客户端只展示它，不自己从事件推导，见 [ADR：由事件推导的状态只在服务端算](../decisions/20261126-backend_owns_derived_state.md)。不带 `until` 时是全部事件，服务端为每个 Run 记着推到哪一条事件，只把新事件折叠进去；带 `until` 时是回放到那个位置的状态，审阅阶段和会话按不在内存里算（回放时什么都不能发）。`lang` 是文字用的语言，不带时用应用最近告诉服务的语言（`PUT /api/language`）。`detail=1` 时会话按「详细」档排行（每一轮、每组调用都展开），不带时是「摘要」档。负责人的会话插进团队动态（Mac 应用的会话页，见 [macOS 应用：会话页](../architecture/20261206-macos_run_page.md#run_group)）：团队动态（`post` 行）按事件顺序插进它的 `rows`，看板推进负责人这一轮的消息（`session.prompt` 的 `board`）不再单列，因为团队动态说的是同一件事。`session` 是客户端屏幕上的那个会话（`member:lead`、`subtask:T1`）：只有它排出 `rows`，只给它的事件写 `lines`、给 `diffs`（另加等你处理的请求卡指着的事件），子任务的执行轨迹（`page.subtasks.<id>.trace`）只给这个会话的子任务；别的会话只有状态（开着没有、轮到谁、输入框），没有 `rows` 和 `events`；团队动态只插进负责人的会话，屏幕上不是它时不插。一个 1.3 万事件的 Run，整份 6.1 MB、服务端约 34 毫秒，只要负责人的会话时 2.2 MB、约 10 毫秒。不带 `session` 时是全部。带 `session` 和 `events=1` 时，视图另带 `events`：这个会话一开始看得见的行用到的事件和它最新的一条，按 `seq` 排好，格式同 `GET /api/runs/{id}` 的 `events`；`lines` 也只给这些事件（`turns::in_view`）。收起的轮里的行、收起的一组调用（只显示组头那一行）不算，只有一个调用的组算；`open` 是用户点开的行的 `id`，它们露出来的事件一并带上。一个 1.4 万事件的 Run，负责人会话这样读约 0.8 MB。`GET /api/runs/{id}/drawn` 的参数和视图相同（`session` 必带，不带时返回 400），另有 `had`：点开之前已经展开的行；返回 `{seq, events, lines}`，只有按 `open` 画出、按 `had` 没画出的那些（`run_view::Drawn`），客户端把它们并进手上的视图，不必为几 KB 重读约 0.5 MB 的整份视图和用量。计算在专门做阻塞工作的线程上做（`spawn_blocking`），每个 Run 的折叠有自己的锁，一个大 Run 算视图时不挡别的请求。Run 不存在时返回 404。

<a id="run_view_example"></a>
### 返回示例

```json
{
  "run": { "status": "running", "goal": "...", "goalNow": null, "kind": "goal", "start": 0, "now": 0, "paused": false, "workdir": "...", "repo": "", "branch": "", "merged": false, "git": true, "baseRef": "...", "error": "", "problem": null, "images": [] },
  "subtasks": [{ "id": "T1", "title": "...", "member": "m1", "status": "running", "attempts": [{ "n": 1, "status": "running", "start": 0, "end": null, "seq": 4 }], "session": { "person": false, "idle": false }, "checks": [], "question": null, "...": "..." }],
  "agents": { "lead": { "phase": "coordinating", "note": "", "progress": null, "beat": 0, "session": "s1" } },
  "inbox": [{ "kind": "approval", "key": "a-1", "seq": 9, "ts": 0, "subtask": "T1", "member": "m1", "d": {} }],
  "outputs": [], "answers": {}, "msgs": [], "deliveries": [{ "d": {}, "seq": 30, "ts": 0, "n": 1, "since": 0, "accepted": null }],
  "seq": 31,
  "board": { "pending": [] },
  "review": { "stage": "awaiting", "conflict": false, "full": true, "tone": "green", "mergeWaits": false, "held": false, "accept": { "label": "验收" }, "signals": [], "requests": [] },
  "sessions": { "subtask:T1": { "events": [4, 5], "open": true, "human": false, "idle": false, "converse": false, "chat": false, "composer": "managed",
    "busy": true, "plan": [{ "content": "读代码", "status": "completed" }],
    "controls": [{ "id": "mode", "name": "模式", "via": "mode", "current": "full", "label": "模式：full", "options": [{ "value": "ask", "name": "ask" }] }], "controlsState": "ready",
    "commands": [{ "name": "review", "description": "审查改动", "hint": "要审查什么", "skill": false }],
    "usage": { "used": 52000, "size": 200000, "tokens": 1500, "percent": 26, "meter": "26% · 52K / 200K", "labels": "本会话 上下文 26%（52K / 200K） · 上一轮 1,500 tokens", "help": "..." },
    "git": "Git 仓库 /src/app · 分支 main · 提交 0123abcd",
    "notes": { "4": { "note": " · 接上原会话", "git": "Git 仓库 /src/app · 分支 main · 提交 0123abcd" } },
    "pending": [{ "id": "m2", "text": "先别改", "delivery": "queued", "label": "排队 · 这一轮结束后发送", "tone": "amber" }],
    "requests": [{ "key": "a-1", "row": 8 }],
    "mode": { "state": "托管中 · Agent 自主推进", "tone": "blue", "placeholder": "发消息给 Agent", "keys": true, "enabled": true,
      "buttons": [{ "act": "interrupt", "label": "打断并接管", "primary": false, "danger": true }, { "act": "takeOver", "label": "接管", "primary": false, "danger": false }, { "act": "message", "label": "插话", "primary": true, "danger": false }] },
    "rows": [{ "kind": "section", "id": 4, "seq": 4, "injected": [5], "gap": "none" }] } },
  "lines": { "4": { "kind": "attempt", "title": "T1 · 尝试 1 · codex · gpt-5", "git": "Git 仓库 /src/app · 分支 main · 提交 0123abcd", "promptLabel": "Janus 发出的子任务提示" },
    "9": { "kind": "request", "key": "a-1", "open": true, "text": "⚑ 研究员：写 a.rs", "tone": "amber", "docked": "⚑ 研究员：写 a.rs · 等你处理，在输入框上方" },
    "12": { "kind": "tool", "board": false, "verb": "改", "what": "pay.js", "mono": true, "running": false, "failed": false, "waiting": false, "summary": "→ ok", "files": "改了 1 个文件" } },
  "cards": [{ "kind": "approval", "key": "a-1", "seq": 9, "ts": 0, "pill": { "text": "审批", "tone": "red" }, "member": "m1", "title": "「研究员」等你拍板：写 a.rs",
    "command": "$ touch a.rs", "facts": [["来自", "研究员 · T1 · 调研"]], "actions": [{ "label": "允许", "help": "...", "prominent": true, "kind": "allow_once", "body": {} }] }],
  "diffs": { "12": [{ "path": "/w/pay.js", "added": 1, "removed": 0, "lines": [{ "mark": "+", "text": "sdk()" }] }] },
  "leadReply": { "seq": 28, "ts": 0, "text": "T1 在调研，T2 等它。" },
  "live": true,
  "actions": { "pause": { "ok": true }, "resume": { "ok": true }, "cancel": { "ok": true }, "start": { "ok": false, "why": "只有排队中的任务可以立即开始" }, "accept": { "ok": false, "why": "..." }, "resumeRun": { "ok": false, "why": "..." }, "delete": { "ok": false, "why": "任务还在进行，先停止任务再删除" } },
  "readOnly": false,
  "feed": { "topics": { "T1": [{ "seq": 4, "ts": 0, "kind": "start", "by": "m1", "subtask": "T1", "group": true, "text": "研究员 开始 T1", "you": false }] },
    "mentions": [] },
  "timeline": { "from": 0, "to": 150000, "now": 90000, "line": "2 个人同时在做", "ticks": [{ "at": 0, "label": "00:00" }, { "at": 30000, "label": "00:30" }],
    "tracks": [{ "member": "m1", "name": "研究员", "person": { "color": "#2563eb", "initials": "研", "avatar": "", "employee": "researcher" }, "kind": "codex",
      "segments": [{ "subtask": "T1", "attempt": 1, "title": "调研", "startedAt": 4000, "endedAt": null, "state": "working", "pill": { "text": "干活中", "tone": "blue" } }] }] },
  "auditLine": { "ok": true, "text": "系统规则全部满足", "note": "5 条，基于 31 条事件" },
  "page": { "title": "给 divide 增加除零保护", "subtitle": null, "unfinished": null, "headings": { "changes": "改了什么", "subtasks": "子任务" }, "reviewLine": null, "summary": "已完成：…", "progress": "子任务 1 / 2", "changes": { "diff": null, "others": [], "reports": [], "reportOnly": false }, "earlier": [], "inspector": { "diffs": [], "files": [], "delivered": [] }, "subtasks": { "T1": { "trace": [3, 4], "downstream": ["T2"], "structure": "", "env": [{ "label": "Agent", "value": "Codex" }] } }, "git": null }
}
```

<a id="run_view_run"></a>
### Run、子任务和等你处理的事

- `run.goal` 是创建时的目标；`run.goalNow` 是用户之后给负责人的新目标（`goal` 操作，或直接发给负责人的 `/goal …` 消息），取最新的一个、去掉命令，没有时为 `null`。
- `run.error`、子任务的 `error` 和每次尝试的 `error` 是失败的原话；同级的 `problem` 是读好的 [Problem](20261031-http_api.md#errors)（`RunWords::problems`）：Agent 没登录、额度用完这类认得出的，标题点名是哪个数字员工，按钮去「设置 › Agent」；认不出的用原话第一行做标题。Run 失败、子任务和尝试有原话时才有，其余为 `null`。客户端显示 `problem`。
- `subtasks` 按负责人放上看板的顺序；`status` 除了调度器的 7 个状态，还有只用于显示的 `ready`、`assigned`、`verifying`、`verification_failed`、`waiting_for_input`、`waiting_for_approval`。
- `subtasks` 的每一项和其中 `attempts` 的每一项带 `pill`：它的状态按 `lang` 写的文字和色调（`{text, tone}`，`backend/crates/janus-view/src/words.rs` 的 `subtask_pill`、`attempt_pill`），客户端照着画，不自己按 `status` 配词和颜色。试过不止一次的子任务另带 `attemptLabel`：它在第几次尝试，按 `lang` 写好（「第 2 次尝试」，`words.rs` 的 `attempt_label`）；只试过一次或还没开始时不带。
- `inbox` 是这个 Run 里等人处理的请求：`question`、`approval`、`input` 带 `key`（回答时用），`session` 是某个会话这一轮结束、等用户回话（`subtask`，或子任务之外的 `member`），另带它所在对话的键 `session`（`subtask:<id>` 或 `member:<id>`）。
- `board.pending` 是挡着工作的事，每条带 `key`、`kind`、`you`（用户处理，否则是负责人）、按 `lang` 写好的 `title`、`text`、`sub`、`label`，以及只是选择题时的 `actions`：每个是 `{label, help, prominent, body}`，`body` 是原样发给 `POST /api/runs/{id}/actions` 的请求体；审批的选项另有 `kind`（Agent 给的选项种类），`deny` 为真的是「拒绝这一次」（Mac 应用的 ⌘⌫），`disabled` 为真的不能选，原因在 `help`（请求里有看不见的字符时的「始终允许」）。`prominent` 是服务端建议的一项（Mac 应用的 ⌘↩）：审批是第一个「允许一次」，Agent 建议拒绝（`defaultToNo`）时是第一个「拒绝」，「始终」的选项从不是建议项。看板上的结论、交接和决定不在 `board` 里，它们是团队动态的帖子。
- <a id="pending_quota"></a>`kind` 为 `quota` 的一条（一个 Agent 的额度用完）另带 `quota`：`agent`（`{id, name}`）、`line`（谁停下、谁不受影响，和 `text` 相同）、`note`（「我处理好了」下面的说明）、`members`（停下的人的名字，同级的 `members` 是成员 id）、`choices`（能换成的 Agent，每个是 `{agent, name, sameKind, line}`，同类的在前）和 `suggested`（建议的那一个的 id，没有能换的时为空）。`choices` 按 Agent 现在的情况算，不在事件里；操作要的 `key` 在 `decision` 里。`actions` 只有两个：换成建议的那个、还用原来的；选别的或「以后都这样换」由客户端自己发 [`quota`](20261206-http_api_runs.md#run_action_types)。这时子任务的 `pill` 是「等额度」，负责人停下的任务和对话的 `capsule` 是「额度用完」。
- `review` 是最新一次交付的审阅（还没有交付、对话和值班时为 `null`）：`stage` 是 `awaiting`、`resolving`、`blocked`（`conflict` 区分冲突和用户那边挡住）、`lead_working`、`project_working`、`accepted`、`asking`、`held`、`stopped`；`full` 是整张审阅展开并带按钮（`awaiting`、`blocked`），其余阶段收成一行；`tone` 是卡片的颜色（等你验收是 `green`，有没完成的或先没合并的是 `amber`；`blocked` 和 `held` 是 `amber`，其余 `gray`）；`unfinished` 是交付留下没完成的：`failed`（失败的子任务）、`notRun`（没有执行的）、`verifications`（没通过的独立验证，验证子任务自己失败也只算在这里，负责人取消的不算），`text` 是写好的一句（「1 个子任务失败、1 个验证没通过」，没有时不带），任务卡片的状态和收件箱副标题用它；`mergeWaits` 是合并没把结果带到用户的分支、等用户决定（`merge.state` 为 `conflict`、`blocked` 或 `held`，用户还没验收这次交付），合并说明按警示色显示；`held` 是结果因为有没完成的事先没合并（`merge.state` 为 `held`）、用户还没验收（验收时已经合并；和「改动」里结果去哪里用同一条规则 `review::held_off_branch`），这时等你验收也是琥珀色；`accept` 是验收按钮的文字（`label`）和悬停说明（`help`，没有时不带），按阶段写好；`newBranch` 是「先放到新分支」（`{branch, label, help, body}`，`body` 是 `mergeTarget` 请求，另起名字时换掉里面的 `branch`），`mergeWaits` 且等用户决定时才有，其余为 `null`；`signals` 是需要用户看的（每条的 `serious` 表示是不是关于没完成的（失败、没有执行或独立验证没通过的子任务的风险和没通过的验收标准），这些排在负责人的提问之后、其余之前；`kind` 为 `trace_notes` 的是不算对不上的痕迹提醒），`requests` 是这一轮用户的追加要求。客户端不认识的 `stage` 按 `full`、`tone` 和服务端写的那一行显示，不当成别的阶段。

<a id="run_view_sessions"></a>
### 会话和它的行

- `sessions` 按 `subtask:<id>`、`member:<id>` 给出每个会话显示的事件（`seq`）、会话开着没有、轮到谁、是不是对话，以及输入框现在提供什么（`composer`：`replay`、`human`、`managed`、`interrupted`、`converse`、`leave`、`ended`）。`busy` 是最新一轮还在进行，`working` 是客户端要不要在会话最后画「在干活」的一行（转圈和正在想的内容）：`busy` 并且是「详细」档（`detail=1`）时为真，「摘要」档由这一轮的 `head` 说明它在干活。`quiet` 是这一轮多久没有新输出（`backend/crates/janus-view/src/sessions.rs` 的 `Quiet`）：`busy` 并且没有等用户处理的审批和表单时给出 `{since, from, text, help}`，`since` 是会话最新一个事件的时刻，`from` 是它之后 `QUIET_AFTER_MS`（20 秒），`text`、`help` 按 `lang` 写好（「没有新输出」和悬停说明）；客户端到了 `from` 才在标题旁写 `text` 和从 `since` 起过了多久，其余时候为 `null`。会话旁边的东西（`backend/crates/janus-view/src/aside.rs`）：Agent 最新的计划（`plan`），它提供的控制项和当前值（`controls`：只有一个选项的不给，`via` 是切换时 `control` 操作的 `via`，`label` 写好名字和当前选项），控制项显示在输入框下没有、能不能切换（`controlsState`：`ready` 显示并能切换；`opening` 是对话的会话还没打开，按上次的值显示、不能切换；`hidden` 不显示：回放、已停止的对话，或其他会话不在运行、没有打开），斜杠命令（`commands`），这个会话的上下文用量（`usage`：圆环的 `meter`、标签 `labels` 和悬停提示 `help` 已写好，圆环的颜色 `tone` 在用到上限的八成起为 `amber`、之前为 `gray`；没有上报时为 `null`），子任务最近一次尝试的 Git 信息（`git`），每段开头事件（`attempt.started`、`run.created`）的说明（`notes`：尝试标题后面加的说明，和 Git 信息），还没送到 Agent 的消息（`pending`，徽标文字在 `label`、颜色在 `tone`；撤回的不在内），用户可以撤回的那条消息（`retract`：`{id, text, images}`，`text` 是用户写的原话，`images` 是图片的存放路径；输入框不能发消息时为 `null`，见[撤回消息](../domains/20261031-run_lifecycle.md#retract)），停在输入框上方、等用户处理的审批和表单（`requests`，每个是 `{key, row}`：`row` 是对话里它对应的那一行的 `id`，审批是它要批准的那次工具调用所在的行，那一行开始时随这一轮收起（「摘要」档）或找不到时是请求自己那一行，这个会话没有排出 `rows` 时为 `null`），输入框的样子（`mode`：标题栏的状态 `state` 和 `tone`，按钮 `buttons`，每个是 `{act, label, primary, danger}`，`act` 是 `message`、`interrupt`、`takeover`、`release`、`finish`、`resumeRun`；占位文字 `placeholder`；`enabled` 是能不能发）。
- 每个会话的 `rows` 是它按轮排好的行（`backend/crates/janus-view/src/turns.rs`），客户端只按用户自己的点按展开收起，不自己分组：
  - 每行有 `kind`、`id`（事件的 `seq`，或由起始 `seq` 算出的负数，事件到来时不变）和 `gap`（上方的间距：`none`、`round`、`block`、`half`、`line`、`loose`）。`section`（`seq`，`injected` 是注入系统层的事件，「摘要」档为空）、`item`（`seq`）、`text`（`events`，`reply` 是结束这一轮的回复，「摘要」档里进行中的一轮最新一段后面还没有调用的文字也是；「摘要」档里更早几轮的长回复另有截好的开头一段 `brief` 和开始时的 `open: false`，最新一条回复没有）、`edits`（`files`：每个文件的 `path`、`added`、`removed` 和 `changes`，每次改动是事件的 `seq` 和它在 `diffs` 中的序号 `index`）。
  - `head` 是 Agent 的一行：`turn`（这一轮第一条事件的 `seq`）、`member`、`running`、`start`、`end`、`stats`（这一轮的工具做了什么），结束的一轮另有写好的 `summary`（「工作了 2 分 13 秒 · …」，没有回复又没有一行说明怎样结束时加「没有回复」）。`open` 是开始时展开没有：「详细」档为 `true`，「摘要」档为 `false`（进行中的一轮也是）；`null` 表示这一轮只有回复、没有可收起的。`step` 只在「摘要」档进行中的一轮有：最新那次工具调用的 `seq`，客户端按它的 `lines`（运行中按预览帧）写在这一行后面；这条事件算在一开始看得见的事件里（`turns::in_view`）。进行中的一轮从发出去起就有 `head`。
  - `activity` 是一组工具调用和思考：`events`、写好的组头 `summary`、开始时的 `open`（`null` 表示不另起组头）。
  - `post` 只出现在负责人的会话里：`post` 是一条团队动态（见下面的 `feed`），它和一轮一样单独成段，从不随一轮收起。「摘要」档里的交结果和验证判定（`kind: result`，没通过验证的除外）带开始时的 `open: false`：收起时只画标题、开头一段（总结长时另有 `brief`）和 `meta`，每条 check 和 `lines` 点开再看；没有可收起的内容时不带。
  - 行带 `turn` 和 `fold` 时，这一轮的 `head` 被收起后不显示。

<a id="run_view_lines"></a>
### 会话里的每一行、卡片和 diff

- `lines` 按事件的 `seq` 给出会话里每条事件写成的一行（`backend/crates/janus-view/src/lines.rs`），按 `kind`：`divider`（一段开头的分隔线 `text`，对话的工作目录 `sub`，`git`，目标的图片 `images`）、`attempt`（尝试的 `title`、`git` 和 Janus 发的说明叫什么 `brief`，说明本身是事件的 `prompt`）、`note`（Janus 的旁注 `text` 和 `tone`）、`prompt`（注入或发出的提示叫什么 `label` 和一句说明 `hint`）、`bubbles`（消息气泡 `items`：`{text, images, via, insert}`，`insert` 是插进这一轮的）、`result`（提交结果的 `title`、`pills`、`evidence`、`risks`，每条标准是事件的 `checks`）、`request`（审批或表单：`open` 时用 `cards` 里同一个 `seq` 的卡片，停在输入框上方时写 `docked`，处理完写 `text`）、`tool`（`board` 是 Janus 自己的工具，`tag` 写「看板」或「值班」；`verb`、`what`、`mono` 是一行里的动词和对象，`running`、`failed`、`waiting`，返回的第一行 `summary`，改了几个文件 `files`，还在等用户批准它时的 `asks`「等你审批」，没有时为空；还在运行时 `preview` 是装着它最新一帧的对话键，即实时流 `previews` 的键）、`artifact`（Agent 发布的页面：`artifact`、`version`、`title`、`description`、`meta`、`newest`，有更新的版本时 `status`，见 [Artifacts](../domains/20261209-artifacts.md#artifact_card)）。Agent 的回复和思考没有这一行。时间按 Janus 的时区（见[时区](20261031-http_api.md#time_zone)）写成「今天 20:16」。
- `cards` 是每个等用户处理的请求的卡片（`backend/crates/janus-view/src/cards.rs`），和 `inbox` 同序：`kind`（`question`、`decision`、`approval`、`link`、`form`、`session`）、`key`、`seq`、`ts`、徽标 `pill`、谁在问 `member`（成员 id）、`title`、问题或说明 `text`（审批的标题和说明用 Agent 在 `_meta.jetbrains.air.permission` 里给的 `title`、`description`）、请求里有看不见的字符时的警告 `warning`（这些字符在命令、标题和 diff 里写成 `<U+202E>` 这样）、转交的原因 `reason`、要审批的命令 `command`、要打开的 `url`、`facts`（`[标签, 值]` 的行：来自谁和哪里、审批的原因）、`options` 和 `recommend`、审批的选项 `actions`（同 `board.open`）、`impact`、`always`（「始终允许」是什么意思）、表单的字段 `fields`（`{key, title, description, required, kind, choices, custom}`，`kind` 是 `choice`、`multi`、`bool`、`number`、`line`、`text`，`choices` 每个是 `{value, label, desc}`，`custom` 是这一题的「自己写回答」字段 `{key, placeholder}`）、卡片底下的一句 `footnote`、等回话的会话 `session`（`subtask:<id>` 或 `member:<id>`）、现在能不能回答 `answerable`（回放位置都不能；Run 在服务里时都能；不在时只有负责人的决定能，回答会先把 Run 重新打开，见[提问的流转](../domains/20261031-goal_mode.md#question_routing)），以及回答怎样发 `reply`（审批没有，它的 `actions` 自带请求体）。`reply` 是 `{body, pick, text, free, form, needs}`：`body` 是 [Run 操作](20261206-http_api_runs.md#run_actions)的请求体，用户要填的值留空（提问是 `answer`，表单和链接是 `input` 且 `action` 为 `accept`，等回话的会话是 `message`）；`pick` 是选的项放进的字段，`text` 是写的字（去掉首尾空白）放进的字段，`free` 是没选项时写的字改放进的字段（提问和负责人的决定都是 `answer`），`form` 是表单的值放进的字段（去掉没填的：空值、空字符串、空列表）；`needs` 是发之前必须有值的字段，每个是 `{at, title}`，`at` 是在 `body` 里的路径（如 `["content", "name"]`），`title` 是卡片上的叫法。客户端放进值、`needs` 都有值时才能提交；表单的跳过和取消发 `body` 本身，只把 `action` 换成 `decline` 或 `cancel`。
- `diffs` 按事件的 `seq` 给出会话里事件带的每次文件改动（工具调用的 `diffs`，审批请求的 `content` 里的 diff）：`path`、增删行数和改动前后的行（`lines`，`mark` 是 `+`、`-` 或空格，只留改动和前后各 3 行，最多 400 行）。
- `leadReply` 是负责人在自己的会话里最新的一条回复（`member.message`，不在任何子任务里）`{seq, ts, text}`，还没有时为 `null`。

<a id="run_view_feed"></a>
### 团队动态和成员

- 团队动态（`backend/crates/janus-view/src/feed.rs`）每条是 `{seq, ts, kind, by, subtask, other, group, title, text, lines, meta, subtasks, key, settled, n, you, tone}`，文字都按 `lang` 写好：`kind` 是 `dispatch`（负责人派出子任务，`subtasks` 每项是 `{id, scope}`，`scope` 是「负责 … · 依赖 …」或「独立验证 …」）、`start`（一次尝试开始，`text` 写谁开始、第几次、收到谁的交接）、`result`（交了结果或验证判定，`title` 是「交了结果」「验证通过 T2」等，`text` 是总结，`meta` 是「验收 3/3 · 测试 2 条」，`lines` 是交接、风险和对不上的地方，验证的每条 check 在 `checks` 的同一个 `seq`）、`failed`、`rework`（负责人返工，`title` 写按谁的意见）、`lead`（负责人取消、修订结论或自己接受结果）、`conflict`、`stuck`（可能卡住、等的上游失败了）、`note`（协作者在看板上写的进展和备注，`title` 是哪一种）、`question`（协作者问负责人、提议拆分）、`message`（你或负责人发给协作者的话、对提问的回答）、`ask`（等你处理的提问、审批和表单，`key` 是 `cards` 里那张卡片；不再等你时 `settled` 写怎样了结的）、`delivery`（第 `n` 次交付，`text` 是结论的第一行）。`by` 是成员 id、`user` 或 `janus`；`subtask` 是它说的子任务，冲突另有 `other`；`group` 为真的也插进和负责人的对话（派工、开工、结果、返工、冲突、卡住、你发的话、等你处理的和交付），其余只在子任务的话题里；`you` 是它现在在等你（还开着的 `ask`、等你验收的那次交付）；`tone` 是卡片边框的颜色。
- `feed` 是对话旁边的东西：`topics` 按子任务 id 给出每个话题的团队动态（和它有关的全部，冲突两边的话题都有），`mentions` 是负责人对话里等你处理的消息的行 `id`，「@你」按顺序跳过去。
- `capsule` 是运行卡片的状态胶囊 `{text, tone}`（`tone`：`gray`、`blue`、`green`、`amber`、`red`、`violet`）；`members` 按成员快照的顺序给出每个成员一行 `{id, name, displayInitials, setup, lead, left, phase, pill, line, beat, stats, progress}`：`name` 是快照里的名字，`displayInitials` 是头像上的文字（规则同数字员工的 `displayInitials`），`left` 只在他[离开了队伍](../domains/20261031-run_lifecycle.md#crew_change)时有（`true`），这时排在最后，`pill` 是「已离开」，`setup` 是它怎样运行的一行（Agent、模型或「默认模型」、推理强度、权限模式或「Agent 没有权限模式」），没有进行中子任务的协作者 `phase` 是 `idle`，`pill` 是 `phase` 按 `lang` 写的文字和色调（`{text, tone}`），`line` 是在做什么或下一步等什么，`beat` 是干活时最新事件的时刻，`stats` 是协作者本次的首次通过率，`progress` 是进行中子任务报告的进度。

<a id="run_view_timeline"></a>
### 时间线

`timeline` 是每个成员什么时候在做什么（`backend/crates/janus-view/src/timeline.rs`），随事件增量折叠，`until` 回放时停在那个位置。只有目标 Run 有，Solo 和还没开始的 Run 为 `null`。时刻都是毫秒时间戳。

- `from`、`to` 是横轴的两头。进行中时 `to` 比现在多留画出来的长度的一成，画出来的长度最短两分半；结束后停在最后一段的末尾。`now` 是现在（回放时是那个位置的时刻），没有人会再动时为 `null`。客户端在两次读取之间自己把「现在」往后推，推过 `to` 时画在 `to`。
- `line` 是标题旁那句：「3 个人同时在做」「小研 在做，1 个人在等你」「已暂停」，结束后是「3 个人一共做了 12 分钟」（几个人同时做的时间只算一遍）。`ticks` 是刻度，每个 `{at, label}`，`label` 是从开始算起的时间，空闲里没有刻度。
- `gaps` 是要缩短了画的空闲，按先后排，每个 `{from, to, shown, label}`：这段时间没有人在干活（等人也算空闲），超过 10 分钟，并且超过全部干活时间的四分之一。`shown` 是它在横轴上占的长度，单位和别处的时间一样是毫秒：其余部分的十分之一，多于四段时合起来不超过其余部分的四成；`label` 是它有多长（「空闲 60 小时」）。跨过空闲的段（如一直在等审批）照常给出，客户端按同一把尺画。
- `tracks` 按成员快照的顺序，每个成员一行，分身各一行，负责人在最前，没做过事的成员也有一行（`segments` 为空）。`person` 是头像要的东西，`avatar` 是数字员工现在的头像，数字员工删掉后为空；`kind` 是它的 Agent 类型。
- 段是 `{subtask, attempt, title, startedAt, endedAt, state, pill}`，还在继续的 `endedAt` 为 `null`。`state` 是 `working`、`waiting`、`done`、`failed`、`cancelled`（用户停止，或负责人不要了）、`interrupted`（随服务或任务断掉）；`pill` 是它按 `lang` 写的文字和色调，等待的写明在等什么。
- 协作者的段来自它的尝试。等审批、等输入、等回答、你接管后等你的消息、等负责人回答时，尝试从那里切开，中间是 `waiting`；切开前的一截是 `done`，尝试最后怎样结束写在最后一截上。尝试开始前等空位也是 `waiting`，`attempt` 为 `null`。
- 负责人的段来自它的轮次，`subtask`、`attempt` 为 `null`，`title` 是「规划」「看结果」「收尾」「自己做」（没有派子任务）「处理你的消息」「处理合并」。它在 `wait` 里、或一轮结束后等看板叫醒时不画，`wait` 返回后真的做了什么才从返回那一刻起画。「收尾」和「自己做」到交付时才知道，交付后改写这一轮的段。
- 暂停后不派新的尝试，手上的做完就没有段了，所以暂停的时间不画成在干活。服务重启时才发现中断的，段停在断之前最后一条事件。

<a id="run_view_evidence"></a>
### 审计和验收证据

- `audit` 是审计页的五条系统规则，每条 `{text, ok, note}`：按 `lang` 写的规则、日志是否满足它、它检查了多少（「3 次尝试」）。`auditLine` 是规则上面的那一行 `{ok, text, note}`：是否全部满足（不满足时客户端展开规则列表），「系统规则全部满足」或「2 条系统规则没满足」，以及「5 条，基于 31 条事件」。
- `deliveries` 是每次交付 `{d, seq, ts, n, since, accepted}`，`d` 是 `run.delivered` 的 data；其中 `evidence` 的每条证据如果以子任务 id 开头（Janus 写成「T1：…」），id 拆出来放在 `subtask`，`text` 是去掉它的证据，客户端不拆文字。
- `evidence` 按子任务 id 给出验收证据：`criteria`、`passed`、方法计数 `counts`（按 `lang` 写好，如「测试 2 条、未说明 1 条」）、提醒 `reminders`，`rows` 是每条标准配上回答它的 check（`{n, line}`，`line` 是 `checkLines` 里的位置；没有回答的标准也有一行，标为未核对，多出的 check 排在后面），`verifications` 是独立验证这个子任务的子任务（`{subtask, status, label, verdict, verdictPill, passed, summary, lines, evidence, risks}`，`lines` 是它的 checks 在 `checkLines` 里的位置，`label` 是 `status` 按 `lang` 写的文字，`verdict` 在它完成后才有，`verdictPill` 和它同时出现，是按 `lang` 写好的判定胶囊 `{text, tone}`（「判定：通过」绿、「需要修改」红、「证据不足」琥珀），`passed` 是判定为 `approved`）。
- `checkLines` 是这个视图里每条 check 写成的一行，相同的一行只写一次；别处都按位置（从 0 起）指向它：`checks` 按事件的 `seq` 给出带 checks 的事件（结果、核对、子任务成功）的各行，验收证据的 `evidence.<子任务>.rows[].line`、`verifications[].lines`、`delivery.subtasks[].lines`（和其中 `verifications[].lines`）也是这些位置。同一组标准在 `result.submitted`、`verification.*`、`subtask.succeeded`、子任务的证据和交付里都会出现，按位置引用后只写一次。每行是 `{mark, method, criterion, evidence, noEvidence, folds, voice}`：`mark` 是 `passed`、`failed` 或 `unchecked`；`method` 是 `checkMethods` 里的位置，那里每种证据方法写一次 `{text, tone, icon, help}`；`noEvidence` 是没有给证据时那句话；`folds` 是证据长到要折起来；`voice` 是整行读出来的样子（`backend/crates/janus-view/src/checks.rs` 的 `CheckTable`）。
- `delivery` 是最新一次交付的证据（没有交付时为 `null`）：`facts` 是这一轮的一行数字，`subtasks` 是每个子任务一行，在交付记录的 `acceptance` 之外另有 `counts`、`reminders`、`strength`（`{ran, read, said, text}`）、`metrics`、`markers`（要注意的文字标记）和 `needsAttention`（默认展开），`lines` 是这个子任务的 checks 在 `checkLines` 里的位置（交付记录里原样的 `checks` 不再重复给出），`verifications` 的每一项都带 `passed`，有 `verdict` 的另带 `verdictPill`（同上），它的 checks 同样换成 `lines`，状态是这个版本认识的值时 `label` 按 `lang` 重写（记录里存的是交付时的中文）。

<a id="run_view_page"></a>
### 页面和操作

- `page` 是 Run 页在看板之外的文字和列表（`backend/crates/janus-view/src/page.rs`），都按 `lang` 写好：`title` 是页面的标题（目标和对话同列表的 `title`；整理写「整理项目记忆」；值班的会话是值班现在的名字（`LoopDef::title`），值班删掉后同列表的 `title`）；`subtitle` 是标题下的一行，只有服务不再持有、已经停止的目标有（「只读 · 这个任务已停止」，即 `readOnly` 的目标），其余为 `null`；`unfinished` 是整理没完成时整理页上的那句（失败或中断，已经改的记忆保留；失败带原话时客户端把 `run.problem` 显示在这句下面），整理完了、还在整理和别的 Run 为 `null`；`headings` 是交付卡片里「改了什么」和「子任务」两个小标题，有过更早的交付时写「这一轮改了什么」「这一轮的子任务」；`reviewLine` 是交付收成一行时那句话（`awaiting`、`blocked` 两个阶段整张审阅展开，这时为 `null`；`accepted` 带验收的时刻，按 Janus 的时区写成时分秒）；`summary` 是「复制交付摘要」复制的文字（没有交付时为 `null`）；`progress` 是运行卡片摘要行开头的「子任务 2 / 3」（还没有子任务时为 `null`）；`changes` 是这一轮要审阅的 diff 输出（`diff`）、其余交付物（`others`，交付记录里的原样）和负责人这一轮发布成 Artifact 的报告（`reports`：每个 `{artifact, version, title}`，取这一轮到达的最新版本，按第一次发布的先后），以及这一轮是否只交付了报告（`reportOnly`：有报告，没有子任务、改动的文件和其他交付物）；`earlier` 是更早的交付，最新的在前，每次 `{n, seq, line, accepted}`；`inspector` 是会话页面板「改动」和「产出」的清单：每个子任务最新的 diff（整个任务的 `run_changes` 在前）、最新的其他输出，和还没列在输出里的交付物文档；`subtasks` 按子任务 id 给出子任务的执行轨迹（`trace`，事件的 `seq`：它自己的，和点名它的 `target`、`subtasks`、`unlocked`）、下游（`downstream`）、「负责 … · 独立验证 …」（`structure`）和最近一次尝试的运行环境（`env`：运行时、隔离方式、会话、工作目录）；`git` 是在自己的 worktree 里的 Run 的代码从哪来（`from`）、结果在哪或放到哪（`to`），以及能改去的分支（`targets`，每个是 `{label, chosen, body}`）；结果在新分支上时，`look` 是怎么看它（`text` 是一句话，`command` 是命令），否则为 `null`。子任务的 `trace` 每行是 `{seq, ts, attempt, mark, who, text, detail}`：尝试开始的一行有 `attempt`（`title`「尝试 2」、`runtime` 连同说明、截短的 `session`、`place`），其余是事件：`mark` 是事件种类的符号和颜色 `{icon, tone}`（`icon` 是语义名，如 `start`、`fail`、`done`、`question`，客户端画成自己的符号；`tone` 没有时为 `null`），`who` 是谁做的，`detail` 是下面显示的东西（`kind` 为 `call` 调用和返回、`note` 一段说明和它的 `tone`、`code` 命令、`checks` 结果的逐条验收和风险：逐条验收是视图的 `checks` 在这一行的 `seq` 上的那些行，`text` 是风险）。
- `actions` 是对整个 Run 的操作现在能不能做：`pause`、`resume`（暂停后继续）、`cancel`、`start`、`accept`、`resumeRun`、`delete`，每个是 `{ok, why}`，`why` 是按 `lang` 写的原因。它和执行操作时的检查是同一条规则（记录种类自己的规则：目标 Run 是 `backend/crates/janus-model/src/run/ops.rs`，Solo 是 `backend/crates/janus-model/src/solo/ops.rs`，见 [Run 操作](20261206-http_api_runs.md#run_action_rules)）：Run 在服务内存里时按内存里的状态判断，否则按记录；带 `until` 的回放位置什么都不能做。客户端按它显示和禁用菜单、运行卡片和删除按钮，不自己按状态判断。
- `title`：和[列表](20261206-http_api_runs.md#run_list)每行的 `title` 相同。`readOnly`：服务不再持有、已经停止的 Run，什么都不能做了。`atWork`：在这个位置它在干活（同列表每行的 `atWork`），总时长按它往后数。`consolidated`：项目记忆的整理结束后它改了什么（`{saved, forgotten, summary, text}`，`text` 是整理页上按 `lang` 写好的那句，取最后一条 `memory.consolidated`），其余时候为 `null`。`resumeNote`：Run 中断或失败、能接着做时，运行卡片上写的说明；其余时候不出现。`pauseNote`：Janus 自己暂停 Run 时（重开的会话没有进展又断了，见 [Run 生命周期：重试](../domains/20261031-run_lifecycle.md#retry)），运行卡片上的说明，是一个[问题](20261031-http_api.md#errors)：标题写谁断了，`fix` 写错误能读出的原因和怎么处理，`detail` 是原始错误，第一个按钮是「继续」（`resume`）；用户暂停或回放时不出现。`tokenNote`：Run 创建时定了 token 用量参考值（`snapshot.tokenReference`）时，运行卡片下按 `lang` 写好的那一行（「Token 用量参考值：1,000」）；没有时不出现。

<a id="run_suggest"></a>
## 输入框的建议

`GET /api/runs/{id}/suggest?key=<subtask:<id>|member:<id>>&draft=<草稿>&lang=<zh|en>` 返回会话 `key` 的输入框对草稿的建议（`backend/crates/janus-view/src/suggest.rs`）：

```json
{ "rows": [{ "label": "/review", "detail": "审查改动 · 参数：要审查什么", "group": "Agent 命令", "source": "agent", "from": "Agent", "completion": "/review " }], "ghost": null, "note": null, "blocked": null, "janus": null }
```

- 草稿以 `/` 开头、还没有空白时，`rows` 是这个会话的 Agent 提供的斜杠命令，按来源分组（`source`：`agent` 是 Agent 自己的命令，`skill` 是它作为命令提供的 Skill，`janus` 是 Janus 自己的 `/janus:mcp` 和 `/janus:skills`，这两行带 `janus`：`mcp` 或 `skills`），每行的 `from` 是名字后面的灰字。Janus 命令总在，和 Agent 同名的命令（Agent 的 `/mcp`）各自列出，`/mcp`、`/skills` 也能匹配到它们。组内按 Lody 的六档排序，每组最多 30 条；最匹配的一条所在的组排在前面，只输入 `/` 时按 `agent`、`skill`、`janus` 的顺序；有两组以上时各组第一行带 `group`。最后一个词以 `@` 开头时，`rows` 是工作目录中路径包含后面那段的文件（Git 跟踪的和未被忽略的未跟踪文件，文件名以那段开头的在前），最多 8 个。工作目录的文件清单（`git ls-files`，连同每个路径的小写形式）在服务里留 3 秒（`Sessions` 的 `files`，`acp::updates::FileIndex`），边打字边问时不再每次列一遍整个仓库（5 万个文件：首次约 39 毫秒，之后约 1 毫秒）；列的时候不占着别的任务和对话，也不占着这个 Run 的视图（只在取 Agent 的命令时用一下），列失败的不留。其他草稿没有建议。
- `completion` 是选中这一行后的草稿，客户端直接换上。
- `ghost` 是草稿正好是选中的命令加一个空格（`/review `）时，这个命令还要的参数提示。
- 命令是这个会话最新的 `session.commands`。`note` 是列表上方的一行说明，命令不是开着的会话自己的时候才有：会话已关闭时用它上一次的命令（「上次会话的命令，接上后可能有变」）；这个会话还没给过命令时，用同一个 Agent 在本机任何 Run 里最近一次给的（「这个 Agent 上次会话的命令，会话打开后可能有变」）。`blocked` 是草稿发不出去的原因：以 `/` 开头、读得出命令（`/Users/...` 这样的路径不算），但名字不在命令里，客户端写在输入框下并禁用发送；没有命令时为 `null`。`janus` 是草稿整个就是一条 Janus 命令（后面可以有空格）时它是哪条，客户端打开它显示的内容（见[会话的资源](#run_resources)），什么都不发给 Agent。Run 不存在时返回 404。

<a id="run_resources"></a>
## 会话的资源

`GET /api/runs/{id}/resources?key=<subtask:<id>|member:<id>>&lang=<zh|en>` 返回会话 `key` 从资源库拿到了什么，供输入框的 `/janus:mcp` 和 `/janus:skills` 显示（`backend/crates/janus-view/src/resources.rs`）。鉴权和其他接口相同，没有本机令牌时返回 401；Run 或会话不存在时返回 404。

```json
{
  "mcp": { "title": "MCP 服务器", "caption": "经 janus-tools 接入，用到才启动", "empty": null, "footer": "Agent 自己配的服务器，用 /mcp 看",
           "rows": [{ "item": "<资源 id>", "name": "github", "status": { "text": "已准备好 · 12 个工具", "tone": "green", "badge": null, "rewarm": true },
                      "note": null, "calls": "本会话调用 3 次", "lastError": null, "toolsTitle": "12 个工具", "tools": [{ "name": "search", "description": "…" }] }] },
  "skills": { "title": "Skill", "caption": "经 janus-skills 交给会话，用到才读", "empty": null, "footer": null,
              "rows": [{ "item": "<资源 id>", "name": "notes", "description": "…", "origin": "在 Janus 中新建", "used": "本会话用过 2 次", "skipped": null }] },
  "manage": "在设置 › 资源库里管理"
}
```

- 给了哪些资源取这个会话最近一次打开时记下的 `config.resources`（子任务取 `attempt.started`，负责人取 `member.status`）。会话还没打开过时两块都是空的，`empty` 写「会话打开后才知道给了哪些」。
- MCP 服务器每行的 `status` 和资源库的 `warmStatus` 是同一段文字（`setup_view::library::warm_status`）；`tools` 是它上次列出的、路由能调用的工具；`calls` 和 `lastError` 只数这个会话的 `mcp.routed`。没给这个会话的写在 `note`（「没有给这个会话：原因」），已从资源库删除的也写在 `note`，这两种没有 `status`，删除的没有 `item`。
- Skill 每行的 `used` 只数这个会话的 `skill.used`，`skipped` 是没给这个会话的原因；`item` 在资源库还有它时给出，客户端用它读 `SKILL.md`（`GET /api/library/resources/{id}`）。
- `mcp.footer` 在 Agent 自己提供 `/mcp` 命令时给出，指向 Agent 自己配的服务器。
- 只读：这里不开关资源。任何字段都不含 MCP 的值或 Header。
<a id="inbox"></a>
## 收件箱

`GET /api/inbox?lang=<zh|en>` 返回所有项目、所有 Run 等用户处理的事（`Holding::inbox`），已经按用户的推迟和忽略分好：

```json
{
  "pending": [{ "key": "r1/o9approval", "run": "r1", "runKind": "goal", "owner": "run", "goal": "...", "runTitle": "...", "project": "ws", "projectName": "...", "kind": "approval", "label": "...", "title": "...", "text": "...", "sub": "...", "ts": 0, "canWait": false, "tone": "red", "actions": [] }],
  "later": [{ "key": "r2/delivered-1", "snoozedUntil": 1795700000000, "...": "..." }],
  "nextWake": 1795700000000,
  "byProject": { "ws": [{ "run": "r1", "owner": "run", "title": "...", "label": "...", "tone": "red", "entries": ["r1/o9approval"] }, { "run": "lr1", "owner": "solo", "loop": "l1", "title": "...", "label": "2 件事", "tone": "amber", "entries": ["..."] }] },
  "projectCounts": { "ws": 3 },
  "byRun": { "r1": { "count": 1, "label": { "text": "1 件待处理", "tone": "amber" }, "people": [{ "id": "...", "name": "...", "...": "..." }] } },
  "alerts": [{ "key": "r1/o9approval", "run": "r1", "owner": "run", "title": "...", "body": "..." }, { "key": "c1/reply-42", "run": "c1", "owner": "solo", "title": "Claude 回复了", "body": "对话标题 · 回复的第一行" }]
}
```

- 条目来自需要关注的 Run（排队、进行中、已交付、中断、失败），排队、进行中和已交付的目标、开着的对话、值班和项目记忆的整理读事件，其余只看 Run 的状态；中断和失败的目标的 `text` 是最后一条 `run.interrupted` 或 `run.failed` 说的原因。排队太久（`queue_wait`）、等空位太久（`seat_wait`）和负责人没有动静（`lead_stall`）的 `canWait` 为真；Janus 自己暂停的 Run（`run_paused`）和 Agent 的额度用完（`quota`）不能推迟，处理后消失；对话因为额度用完断掉、还没处理时，关着也读事件。条目和 Run 页的「待处理」出自同一个[视图](#run_view)。`key` 是 `<run id>/<什么>`，请求关闭前不变。
- 每个条目的 `tone` 是它的颜色（`InboxKind::tone`）：让 Agent 停着等的和失败的 Run 是 `red`，能等的是 `amber`，等你验收的交付和整理好的项目记忆是 `green`（交付有没完成的或结果先没合并时是 `amber`，和 Run 卡片同一条规则 `Review::left_unfinished`；项目里那一行的颜色随条目），中断的 Run 是 `gray`。
- `pending` 按到达时间从新到旧；`later` 是推迟的，按回来的时间排；`nextWake` 是下一条推迟的回来的时刻，客户端到时再读一次，不用定时轮询。
- 条目、`byProject` 的行和 `alerts` 都带 `owner`（`run` 或 `solo`）：它是目标 Run 的还是 Solo（对话、值班、整理）的，客户端按它打开 `/api/runs/{id}` 或 `/api/solos/{id}`，不从别的字段推断。
- `byProject` 按项目 id 给出 `pending` 里属于它的任务和值班的条目，每个 Run 一行，顺序和 `pending` 一致；每行带 `run`、`owner`、值班会话的 `loop`（值班 id）、`title`（任务或值班的名字）、`label`（只有一件时是它的徽标，多件时是「N 件事」）、`tone`（各条目的 `tone` 里最要紧的那个：红、黄、绿、灰依次）和按 `key` 列出的 `entries`。`projectCounts` 按项目 id 给出各行条目数之和。[侧栏](20261206-http_api_runs.md#sidebar)的数字用的是同一份，客户端不自己分组。
- `byRun` 按 Run id 给出 `pending` 里属于它的条目：`count`（条数）、`label`（`{text, tone}`，「N 件待处理」，警示色，和任务页状态胶囊的说法相同）和 `people`（谁在做，负责人在前，形状同[记录](20261206-http_api_runs.md#run_list)的 `people`）。没有条目的 Run 和项目不在这几张表里。它们随收件箱一起读，全局事件流有新事件或 `inbox` 通知时客户端重读收件箱，不另外轮询；客户端不自己数。
- `alerts` 是值得发系统通知的事和通知的文字（`Alert`）：`pending` 里的每一条（标题是条目的标题，正文是 Run 的标题和内容），加上每个对话里等用户接话的回复（`key` 是 `<run id>/reply-<回复的 seq>`，标题是「某某 回复了」，正文是对话标题和回复的第一行）。回复等着的意思是：对话的 Agent 停下了、不是被用户停住的，而且用户在它之后没再说话。客户端只判断要不要弹（见[系统通知](../architecture/20261031-frontend.md#notifications)），不自己挑事、不自己拼字；一条 `key` 从 `alerts` 里消失，就是在某个客户端处理掉了，客户端撤下已发的通知。
- `POST /api/inbox/marks` 的请求体是 `{"key", "snoozedUntil"?, "ignored"?}`：带 `snoozedUntil`（毫秒）是推迟到那时，只对 `canWait` 的条目生效；`ignored: true` 是不再提醒；两者都没有是拿回来；两者都带返回 400。推迟和忽略只能标收件箱里现在有的条目，没有这一条时返回 404。记录存在服务端的 `inbox_marks` 表，记下条目属于哪个 Run，同一个人在每个客户端看到同一个收件箱。读收件箱不改任何记录：条目消失（在别处处理了、Run 往前走了）后，服务端在后台把它的记录删掉（启动时查一遍全部，之后哪个 Run 的状态变了就查它的标记，每个有标记的 Run 都完整读一遍，不受列表每类 500 条的限制）；删除 Run 时它的记录一并删掉。之后全局事件流发一条 `inbox`。
- 某一个 Run 的条目读不出来（事件损坏）时只少它的条目，并写进 Janus 日志，收件箱的其余部分照常返回。
