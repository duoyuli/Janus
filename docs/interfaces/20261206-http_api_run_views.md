# HTTP API：Run 的视图与用量

本文是服务端由事件推出、客户端只展示的几种结果的接口参考：一个 Run 的视图、输入框的建议、跨 Run 的收件箱和用量账本，以及按时间段的用量和模型价格。Run 的创建、事件流和操作见 [HTTP API：Run](20261206-http_api_runs.md)，客户端怎样画它们见 [macOS 应用的任务页](../architecture/20261206-macos_run_page.md)。

## 导航

- [Run 的视图](#run_view)：修改 `GET /api/runs/{id}/view` 或 `backend/src/engine/view/mod.rs` 给出的字段时阅读。
- [输入框的建议](#run_suggest)：修改会话输入框对草稿的建议时阅读。
- [会话的资源](#run_resources)：修改 `/janus:mcp`、`/janus:skills` 读的会话资源时阅读。
- [收件箱](#inbox)：修改收件箱的接口、条目或已读时阅读。
- [用量账本](#run_usage)：修改一个 Run 的用量接口时阅读。
- [时间段用量](#period_usage)：修改按时间段的用量接口时阅读。
- [模型价格](#prices)：修改价格表时阅读。

<a id="run_view"></a>
## Run 的视图

`GET /api/runs/{id}/view?until=<seq>&lang=<zh|en>&detail=<0|1>&session=<会话>&events=<0|1>&open=<行 id,…>` 返回这个 Run 由事件推出的一切（`backend/src/engine/view/mod.rs`），应用和以后的其他客户端只展示它，不自己从事件推导，见 [ADR：由事件推导的状态只在服务端算](../decisions/20261126-backend_owns_derived_state.md)。不带 `until` 时是全部事件，服务端为每个 Run 记着推到哪一条事件，只把新事件折叠进去；带 `until` 时是回放到那个位置的状态，审阅阶段和会话按不在内存里算（回放时什么都不能发）。`lang` 是文字用的语言，不带时用应用最近告诉服务的语言（`PUT /api/language`）。`detail=1` 时会话按「详细」档排行（每一轮、每组调用都展开），不带时是「摘要」档。负责人的会话插进团队动态（Mac 应用的工作台，见 [macOS 应用：任务页](../architecture/20261206-macos_run_page.md#run_group)）：团队动态（`post` 行）按事件顺序插进它的 `rows`，看板推进负责人这一轮的消息（`session.prompt` 的 `board`）不再单列，因为团队动态说的是同一件事。`session` 是客户端屏幕上的那个会话（`member:lead`、`subtask:T1`）：只有它排出 `rows`，只给它的事件写 `lines`、给 `diffs`（另加等你处理的请求卡指着的事件），子任务页的执行轨迹（`page.subtasks.<id>.trace`）只给这个会话的子任务；别的会话只有状态（开着没有、轮到谁、输入框），没有 `rows` 和 `events`；团队动态只插进负责人的会话，屏幕上不是它时不插。一个 1.3 万事件的 Run，整份 6.1 MB、服务端约 34 毫秒，只要负责人的会话时 2.2 MB、约 10 毫秒。不带 `session` 时是全部。带 `session` 和 `events=1` 时，视图另带 `events`：这个会话一开始看得见的行用到的事件和它最新的一条，按 `seq` 排好，格式同 `GET /api/runs/{id}` 的 `events`；`lines` 也只给这些事件（`turns::in_view`）。收起的轮里的行、收起的一组调用（只显示组头那一行）不算，只有一个调用的组算；`open` 是用户点开的行的 `id`，它们露出来的事件一并带上。一个 1.4 万事件的 Run，负责人会话这样读约 0.8 MB。`GET /api/runs/{id}/drawn` 的参数和视图相同（`session` 必带，不带时返回 400），另有 `had`：点开之前已经展开的行；返回 `{seq, events, lines}`，只有按 `open` 画出、按 `had` 没画出的那些（`run_view::Drawn`），客户端把它们并进手上的视图，不必为几 KB 重读约 0.5 MB 的整份视图和用量。计算在专门做阻塞工作的线程上做（`spawn_blocking`），每个 Run 的折叠有自己的锁，一个大 Run 算视图时不挡别的请求。Run 不存在时返回 404。

```json
{
  "run": { "status": "running", "goal": "...", "goalNow": null, "kind": "goal", "start": 0, "now": 0, "paused": false, "workdir": "...", "repo": "", "branch": "", "merged": false, "git": true, "baseRef": "...", "error": "", "problem": null, "images": [] },
  "subtasks": [{ "id": "T1", "title": "...", "member": "m1", "status": "running", "attempts": [{ "n": 1, "status": "running", "start": 0, "end": null, "seq": 4 }], "session": { "person": false, "idle": false }, "checks": [], "question": null, "...": "..." }],
  "agents": { "lead": { "phase": "coordinating", "note": "", "progress": null, "beat": 0, "session": "s1" } },
  "inbox": [{ "kind": "approval", "key": "a-1", "seq": 9, "ts": 0, "subtask": "T1", "member": "m1", "d": {} }],
  "outputs": [], "answers": {}, "msgs": [], "deliveries": [{ "d": {}, "seq": 30, "ts": 0, "n": 1, "since": 0, "accepted": null }],
  "seq": 31,
  "board": { "pending": [] },
  "review": { "stage": "awaiting", "conflict": false, "full": true, "tone": "green", "mergeWaits": false, "signals": [], "requests": [] },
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
  "auditLine": { "ok": true, "text": "系统规则全部满足", "note": "5 条，基于 31 条事件" },
  "page": { "title": "给 divide 增加除零保护", "subtitle": null, "unfinished": null, "headings": { "changes": "改了什么", "subtasks": "子任务" }, "reviewLine": null, "summary": "已完成：…", "progress": "子任务 1 / 2", "changes": { "diff": null, "others": [], "reports": [], "reportOnly": false }, "earlier": [], "inspector": { "diffs": [], "files": [], "delivered": [] }, "subtasks": { "T1": { "trace": [3, 4], "downstream": ["T2"], "structure": "", "env": [{ "label": "Agent", "value": "Codex" }] } }, "git": null }
}
```

- `run.goal` 是创建时的目标；`run.goalNow` 是用户之后给负责人的新目标（`goal` 操作，或直接发给负责人的 `/goal …` 消息），取最新的一个、去掉命令，没有时为 `null`。
- `run.error`、子任务的 `error` 和每次尝试的 `error` 是失败的原话；同级的 `problem` 是读好的 [Problem](20261031-http_api.md#errors)（`RunWords::problems`）：Agent 没登录、额度用完这类认得出的，标题点名是哪个数字员工，按钮去「设置 › 数字员工」；认不出的用原话第一行做标题。Run 失败、子任务和尝试有原话时才有，其余为 `null`。客户端显示 `problem`。
- `subtasks` 按负责人放上看板的顺序；`status` 除了调度器的 7 个状态，还有只用于显示的 `ready`、`assigned`、`verifying`、`verification_failed`、`waiting_for_input`、`waiting_for_approval`。
- `inbox` 是这个 Run 里等人处理的请求：`question`、`approval`、`input` 带 `key`（回答时用），`session` 是某个会话这一轮结束、等用户回话（`subtask`，或子任务之外的 `member`），另带它所在对话的键 `session`（`subtask:<id>` 或 `member:<id>`）。
- `board.pending` 是挡着工作的事，每条带 `key`、`kind`、`you`（用户处理，否则是负责人）、按 `lang` 写好的 `title`、`text`、`sub`、`label`，以及只是选择题时的 `actions`：每个是 `{label, help, prominent, body}`，`body` 是原样发给 `POST /api/runs/{id}/actions` 的请求体；审批的选项另有 `kind`（Agent 给的选项种类），`deny` 为真的是「拒绝这一次」（Mac 应用的 ⌘⌫），`disabled` 为真的不能选，原因在 `help`（请求里有看不见的字符时的「始终允许」）。`prominent` 是服务端建议的一项（Mac 应用的 ⌘↩）：审批是第一个「允许一次」，Agent 建议拒绝（`defaultToNo`）时是第一个「拒绝」，「始终」的选项从不是建议项。看板上的结论、交接和决定不在 `board` 里，它们是团队动态的帖子。
- `review` 是最新一次交付的审阅（还没有交付、对话和值班时为 `null`）：`stage` 是 `awaiting`、`resolving`、`blocked`（`conflict` 区分冲突和用户那边挡住）、`lead_working`、`team_working`、`accepted`、`asking`、`held`、`stopped`；`full` 是整张审阅展开并带按钮（`awaiting`、`blocked`），其余阶段收成一行；`tone` 是卡片的颜色（等你验收是 `green`，`blocked` 和 `held` 是 `amber`，其余 `gray`）；`mergeWaits` 是合并没把结果带到用户的分支、等用户决定（`merge.state` 为 `conflict` 或 `blocked`），合并说明按警示色显示；`signals` 是需要用户看的，`requests` 是这一轮用户的追加要求。客户端不认识的 `stage` 按 `full`、`tone` 和服务端写的那一行显示，不当成别的阶段。
- `sessions` 按 `subtask:<id>`、`member:<id>` 给出每个会话显示的事件（`seq`）、会话开着没有、轮到谁、是不是对话，以及输入框现在提供什么（`composer`：`replay`、`human`、`managed`、`interrupted`、`converse`、`leave`、`ended`）。`busy` 是最新一轮还在进行。会话旁边的东西（`backend/src/engine/view/aside.rs`）：Agent 最新的计划（`plan`），它提供的控制项和当前值（`controls`：只有一个选项的不给，`via` 是切换时 `control` 操作的 `via`，`label` 写好名字和当前选项），控制项显示在输入框下没有、能不能切换（`controlsState`：`ready` 显示并能切换；`opening` 是对话的会话还没打开，按上次的值显示、不能切换；`hidden` 不显示：回放、已停止的对话，或其他会话不在运行、没有打开），斜杠命令（`commands`），这个会话的上下文用量（`usage`：圆环的 `meter`、标签 `labels` 和悬停提示 `help` 已写好，圆环的颜色 `tone` 在用到上限的八成起为 `amber`、之前为 `gray`；没有上报时为 `null`），子任务最近一次尝试的 Git 信息（`git`），每段开头事件（`attempt.started`、`run.created`）的说明（`notes`：尝试标题后面加的说明，和 Git 信息），还没送到 Agent 的消息（`pending`，徽标文字在 `label`、颜色在 `tone`；撤回的不在内），用户可以撤回的那条消息（`retract`：`{id, text, images}`，`text` 是用户写的原话，`images` 是图片的存放路径；输入框不能发消息时为 `null`，见[撤回消息](../domains/20261031-run_lifecycle.md#retract)），停在输入框上方、等用户处理的审批和表单（`requests`，每个是 `{key, row}`：`row` 是对话里它对应的那一行的 `id`，审批是它要批准的那次工具调用所在的行，找不到时是请求自己那一行，这个会话没有排出 `rows` 时为 `null`），输入框的样子（`mode`：标题栏的状态 `state` 和 `tone`，按钮 `buttons`，每个是 `{act, label, primary, danger}`，`act` 是 `message`、`interrupt`、`takeover`、`release`、`finish`、`resumeRun`；占位文字 `placeholder`，`keys` 为真时客户端在后面加上自己怎样贴图和发送；`enabled` 是能不能发）。
- 每个会话的 `rows` 是它按轮排好的行（`backend/src/engine/view/turns.rs`），客户端只按用户自己的点按展开收起，不自己分组：
  - 每行有 `kind`、`id`（事件的 `seq`，或由起始 `seq` 算出的负数，事件到来时不变）和 `gap`（上方的间距：`none`、`round`、`block`、`half`、`line`、`loose`）。`section`（`seq`，`injected` 是注入系统层的事件）、`item`（`seq`）、`text`（`events`，`reply` 是结束这一轮的回复；「摘要」档里更早几轮的长回复另有截好的开头一段 `brief` 和开始时的 `open: false`，最新一条回复没有）、`edits`（`files`：每个文件的 `path`、`added`、`removed` 和 `changes`，每次改动是事件的 `seq` 和它在 `diffs` 中的序号 `index`）。
  - `head` 是 Agent 的一行：`turn`（这一轮第一条事件的 `seq`）、`member`、`running`、`start`、`end`、`stats`（这一轮的工具做了什么），结束的一轮另有写好的 `summary`（「工作了 2 分 13 秒 · …」）。`open` 是开始时展开没有，`null` 表示这一轮只有回复、没有可收起的。
  - `activity` 是一组工具调用和思考：`events`、写好的组头 `summary`、开始时的 `open`（`null` 表示不另起组头）。
  - `post` 只出现在负责人的会话里：`post` 是一条团队动态（见下面的 `feed`），它和一轮一样单独成段，从不随一轮收起。「摘要」档里的交结果和验证判定（`kind: result`，没通过验证的除外）带开始时的 `open: false`：收起时只画标题、开头一段（总结长时另有 `brief`）和 `meta`，每条 check 和 `lines` 点开再看；没有可收起的内容时不带。
  - 行带 `turn` 和 `fold` 时，这一轮的 `head` 被收起后不显示。进行中的一轮在「摘要」档把最新一组拆出它正在做的最后一步：拆出的行带 `partOf`（原来那组的 `id`），原来那组带 `whole`（全部调用）和 `sole`；用户点了那一组时，拆出的行不显示，那一组显示 `whole`，`sole` 时不另起组头。
- `lines` 按事件的 `seq` 给出会话里每条事件写成的一行（`backend/src/engine/view/lines.rs`），按 `kind`：`divider`（一段开头的分隔线 `text`，对话的工作目录 `sub`，`git`，目标的图片 `images`）、`attempt`（尝试的 `title`、`git` 和 Janus 发的说明叫什么 `brief`，说明本身是事件的 `prompt`）、`note`（Janus 的旁注 `text` 和 `tone`）、`prompt`（注入或发出的提示叫什么 `label` 和一句说明 `hint`）、`bubbles`（消息气泡 `items`：`{text, images, via, insert}`，`insert` 是插进这一轮的）、`result`（提交结果的 `title`、`pills`、`evidence`、`risks`，每条标准是事件的 `checks`）、`request`（审批或表单：`open` 时用 `cards` 里同一个 `seq` 的卡片，停在输入框上方时写 `docked`，处理完写 `text`）、`tool`（`board` 是 Janus 自己的工具，`tag` 写「看板」或「值班」；`verb`、`what`、`mono` 是一行里的动词和对象，`running`、`failed`、`waiting`，返回的第一行 `summary`，改了几个文件 `files`，还在等用户批准它时的 `asks`「等你审批」，没有时为空；还在运行时 `preview` 是装着它最新一帧的对话键，即实时流 `previews` 的键）、`artifact`（Agent 发布的页面：`artifact`、`version`、`title`、`description`、`meta`、`newest`，有更新的版本时 `status`，见 [Artifacts](../domains/20261209-artifacts.md#artifact_card)）。Agent 的回复和思考没有这一行。时间按 Janus 的时区（见[时区](20261031-http_api.md#time_zone)）写成「今天 20:16」。
- `cards` 是每个等用户处理的请求的卡片（`backend/src/engine/view/cards.rs`），和 `inbox` 同序：`kind`（`question`、`decision`、`approval`、`link`、`form`、`session`）、`key`、`seq`、`ts`、徽标 `pill`、谁在问 `member`（成员 id）、`title`、问题或说明 `text`（审批的标题和说明用 Agent 在 `_meta.jetbrains.air.permission` 里给的 `title`、`description`）、请求里有看不见的字符时的警告 `warning`（这些字符在命令、标题和 diff 里写成 `<U+202E>` 这样）、转交的原因 `reason`、要审批的命令 `command`、要打开的 `url`、`facts`（`[标签, 值]` 的行：来自谁和哪里、审批的原因）、`options` 和 `recommend`、审批的选项 `actions`（同 `board.open`）、`impact`、`always`（「始终允许」是什么意思）、表单的字段 `fields`（`{key, title, description, required, kind, choices, custom}`，`kind` 是 `choice`、`multi`、`bool`、`number`、`line`、`text`，`choices` 每个是 `{value, label, desc}`，`custom` 是这一题的「自己写回答」字段 `{key, placeholder}`）、卡片底下的一句 `footnote`、等回话的会话 `session`（`subtask:<id>` 或 `member:<id>`）、现在能不能回答 `answerable`（回放位置都不能；Run 在服务里时都能；不在时只有负责人的决定能，回答会先把 Run 重新打开，见[提问的流转](../domains/20261031-goal_mode.md#question_routing)），以及回答怎样发 `reply`（审批没有，它的 `actions` 自带请求体）。`reply` 是 `{body, pick, text, free, form, needs}`：`body` 是 [Run 操作](20261206-http_api_runs.md#run_actions)的请求体，用户要填的值留空（提问是 `answer`，表单和链接是 `input` 且 `action` 为 `accept`，等回话的会话是 `message`）；`pick` 是选的项放进的字段，`text` 是写的字（去掉首尾空白）放进的字段，`free` 是没选项时写的字改放进的字段（提问和负责人的决定都是 `answer`），`form` 是表单的值放进的字段（去掉没填的：空值、空字符串、空列表）；`needs` 是发之前必须有值的字段，每个是 `{at, title}`，`at` 是在 `body` 里的路径（如 `["content", "name"]`），`title` 是卡片上的叫法。客户端放进值、`needs` 都有值时才能提交；表单的跳过和取消发 `body` 本身，只把 `action` 换成 `decline` 或 `cancel`。
- `diffs` 按事件的 `seq` 给出会话里事件带的每次文件改动（工具调用的 `diffs`，审批请求的 `content` 里的 diff）：`path`、增删行数和改动前后的行（`lines`，`mark` 是 `+`、`-` 或空格，只留改动和前后各 3 行，最多 400 行）。
- `leadReply` 是负责人在自己的会话里最新的一条回复（`member.message`，不在任何子任务里）`{seq, ts, text}`，还没有时为 `null`；Web 客户端的任务页显示它。
- 团队动态（`backend/src/engine/view/feed.rs`）每条是 `{seq, ts, kind, by, subtask, other, group, title, text, lines, meta, subtasks, key, settled, n, you, tone}`，文字都按 `lang` 写好：`kind` 是 `dispatch`（负责人派出子任务，`subtasks` 每项是 `{id, scope}`，`scope` 是「负责 … · 依赖 …」或「独立验证 …」）、`start`（一次尝试开始，`text` 写谁开始、第几次、收到谁的交接）、`result`（交了结果或验证判定，`title` 是「交了结果」「验证通过 T2」等，`text` 是总结，`meta` 是「验收 3/3 · 测试 2 条」，`lines` 是交接、风险和对不上的地方，验证的每条 check 在 `checks` 的同一个 `seq`）、`failed`、`rework`（负责人返工，`title` 写按谁的意见）、`lead`（负责人取消、修订结论或自己接受结果）、`conflict`、`stuck`（可能卡住、等的上游失败了）、`note`（协作者在看板上写的进展和备注，`title` 是哪一种）、`question`（协作者问负责人、提议拆分）、`message`（你或负责人发给协作者的话、对提问的回答）、`ask`（等你处理的提问、审批和表单，`key` 是 `cards` 里那张卡片；不再等你时 `settled` 写怎样了结的）、`delivery`（第 `n` 次交付，`text` 是结论的第一行）。`by` 是成员 id、`user` 或 `janus`；`subtask` 是它说的子任务，冲突另有 `other`；`group` 为真的也插进和负责人的对话（派工、开工、结果、返工、冲突、卡住、你发的话、等你处理的和交付），其余只在子任务的话题里；`you` 是它现在在等你（还开着的 `ask`、等你验收的那次交付）；`tone` 是卡片边框的颜色。
- `feed` 是对话旁边的东西：`topics` 按子任务 id 给出每个话题的团队动态（和它有关的全部，冲突两边的话题都有），`mentions` 是负责人对话里等你处理的消息的行 `id`，「@你」按顺序跳过去。
- `capsule` 是运行卡片的状态胶囊 `{text, tone}`（`tone`：`gray`、`blue`、`green`、`amber`、`red`、`violet`）；`members` 按团队快照的顺序给出每个成员一行 `{id, name, displayInitials, setup, lead, phase, pill, line, beat, stats, progress}`：`name` 是快照里的名字，`displayInitials` 是头像上的文字（规则同数字员工的 `displayInitials`），`setup` 是它怎样运行的一行（Agent、模型或「默认模型」、推理强度、权限模式或「Agent 没有权限模式」），没有进行中子任务的协作者 `phase` 是 `idle`，`pill` 是 `phase` 按 `lang` 写的文字和色调（`{text, tone}`），`line` 是在做什么或下一步等什么，`beat` 是干活时最新事件的时刻，`stats` 是协作者本次的首次通过率，`progress` 是进行中子任务报告的进度。
- `subtasks` 的每一项和其中 `attempts` 的每一项带 `pill`：它的状态按 `lang` 写的文字和色调（`{text, tone}`，`backend/src/engine/view/words.rs` 的 `subtask_pill`、`attempt_pill`），客户端照着画，不自己按 `status` 配词和颜色。
- `audit` 是审计页的五条系统规则，每条 `{text, ok, note}`：按 `lang` 写的规则、日志是否满足它、它检查了多少（「3 次尝试」）。`auditLine` 是规则上面的那一行 `{ok, text, note}`：是否全部满足（不满足时客户端展开规则列表），「系统规则全部满足」或「2 条系统规则没满足」，以及「5 条，基于 31 条事件」。
- `deliveries` 是每次交付 `{d, seq, ts, n, since, accepted}`，`d` 是 `run.delivered` 的 data；其中 `evidence` 的每条证据如果以子任务 id 开头（Janus 写成「T1：…」），id 拆出来放在 `subtask`，`text` 是去掉它的证据，客户端不拆文字。
- `evidence` 按子任务 id 给出验收证据：`criteria`、`passed`、方法计数 `counts`（按 `lang` 写好，如「测试 2 条、未说明 1 条」）、提醒 `reminders`，`rows` 是每条标准配上回答它的 check（`{n, line}`，`line` 是 `checkLines` 里的位置；没有回答的标准也有一行，标为未核对，多出的 check 排在后面），`verifications` 是独立验证这个子任务的子任务（`{subtask, status, label, verdict, verdictPill, passed, summary, lines, evidence, risks}`，`lines` 是它的 checks 在 `checkLines` 里的位置，`label` 是 `status` 按 `lang` 写的文字，`verdict` 在它完成后才有，`verdictPill` 和它同时出现，是按 `lang` 写好的判定胶囊 `{text, tone}`（「判定：通过」绿、「需要修改」红、「证据不足」琥珀），`passed` 是判定为 `approved`）。
- `page` 是 Run 页在看板之外的文字和列表（`backend/src/engine/view/page.rs`），都按 `lang` 写好：`title` 是页面的标题（目标和对话同列表的 `title`；整理写「整理团队记忆」；值班的会话是值班现在的名字（`LoopDef::title`），值班删掉后同列表的 `title`）；`subtitle` 是标题下的一行，只有服务不再持有、已经停止的目标有（「只读 · 这个任务已停止」，即 `readOnly` 的目标），其余为 `null`；`unfinished` 是整理没完成时整理页上的那句（失败或中断，已经改的记忆保留；失败带原话时客户端把 `run.problem` 显示在这句下面），整理完了、还在整理和别的 Run 为 `null`；`headings` 是交付卡片里「改了什么」和「子任务」两个小标题，有过更早的交付时写「这一轮改了什么」「这一轮的子任务」；`reviewLine` 是交付收成一行时那句话（`awaiting`、`blocked` 两个阶段整张审阅展开，这时为 `null`；`accepted` 带验收的时刻，按 Janus 的时区写成时分秒）；`summary` 是「复制交付摘要」复制的文字（没有交付时为 `null`）；`progress` 是运行卡片摘要行开头的「子任务 2 / 3」（还没有子任务时为 `null`）；`changes` 是这一轮要审阅的 diff 输出（`diff`）、其余交付物（`others`，交付记录里的原样）和负责人这一轮发布成 Artifact 的报告（`reports`：每个 `{artifact, version, title}`，取这一轮到达的最新版本，按第一次发布的先后），以及这一轮是否只交付了报告（`reportOnly`：有报告，没有子任务、改动的文件和其他交付物）；`earlier` 是更早的交付，最新的在前，每次 `{n, seq, line, accepted}`；`inspector` 是负责人对话旁的三栏：每个子任务最新的 diff（整个任务的 `run_changes` 在前）、最新的其他输出，和还没列在输出里的交付物文档；`subtasks` 按子任务 id 给出子任务页的执行轨迹（`trace`，事件的 `seq`：它自己的，和点名它的 `target`、`subtasks`、`unlocked`）、下游（`downstream`）、「负责 … · 独立验证 …」（`structure`）和最近一次尝试的运行环境（`env`：运行时、隔离方式、会话、工作目录）；`git` 是在自己的 worktree 里的 Run 的代码从哪来、结果合并到哪里，以及能改去的分支。子任务页的 `trace` 每行是 `{seq, ts, attempt, mark, who, text, detail}`：尝试开始的一行有 `attempt`（`title`「尝试 2」、`runtime` 连同说明、截短的 `session`、`place`），其余是事件：`mark` 是事件种类的符号和颜色 `{icon, tone}`（`icon` 是语义名，如 `start`、`fail`、`done`、`question`，两个客户端各自画成自己的符号；`tone` 没有时为 `null`），`who` 是谁做的，`detail` 是下面显示的东西（`kind` 为 `call` 调用和返回、`note` 一段说明和它的 `tone`、`code` 命令、`checks` 结果的逐条验收和风险：逐条验收是视图的 `checks` 在这一行的 `seq` 上的那些行，`text` 是风险）。
- `checkLines` 是这个视图里每条 check 写成的一行，相同的一行只写一次；别处都按位置（从 0 起）指向它：`checks` 按事件的 `seq` 给出带 checks 的事件（结果、核对、子任务成功）的各行，验收证据的 `evidence.<子任务>.rows[].line`、`verifications[].lines`、`delivery.subtasks[].lines`（和其中 `verifications[].lines`）也是这些位置。同一组标准在 `result.submitted`、`verification.*`、`subtask.succeeded`、子任务的证据和交付里都会出现，按位置引用后只写一次。每行是 `{mark, method, criterion, evidence, noEvidence, folds, voice}`：`mark` 是 `passed`、`failed` 或 `unchecked`；`method` 是 `checkMethods` 里的位置，那里每种证据方法写一次 `{text, tone, icon, help}`；`noEvidence` 是没有给证据时那句话；`folds` 是证据长到要折起来；`voice` 是整行读出来的样子（`backend/src/engine/view/checks.rs` 的 `CheckTable`）。
- `delivery` 是最新一次交付的证据（没有交付时为 `null`）：`facts` 是这一轮的一行数字，`subtasks` 是每个子任务一行，在交付记录的 `acceptance` 之外另有 `counts`、`reminders`、`strength`（`{ran, read, said, text}`）、`metrics`、`markers`（要注意的文字标记）和 `needsAttention`（默认展开），`lines` 是这个子任务的 checks 在 `checkLines` 里的位置（交付记录里原样的 `checks` 不再重复给出），`verifications` 的每一项都带 `passed`，有 `verdict` 的另带 `verdictPill`（同上），它的 checks 同样换成 `lines`，状态是这个版本认识的值时 `label` 按 `lang` 重写（记录里存的是交付时的中文）。
- `actions` 是对整个 Run 的操作现在能不能做：`pause`、`resume`（暂停后继续）、`cancel`、`start`、`accept`、`resumeRun`、`delete`，每个是 `{ok, why}`，`why` 是按 `lang` 写的原因。它和执行操作时的检查是同一条规则（记录种类自己的规则：目标 Run 是 `backend/src/team/run/model/ops.rs`，Solo 是 `backend/src/engine/solo/ops.rs`，见 [Run 操作](20261206-http_api_runs.md#run_actions)）：Run 在服务内存里时按内存里的状态判断，否则按记录；带 `until` 的回放位置什么都不能做。客户端按它显示和禁用菜单、运行卡片和删除按钮，不自己按状态判断。
- `title`：和[列表](20261206-http_api_runs.md#run_list)每行的 `title` 相同。`readOnly`：服务不再持有、已经停止的 Run，什么都不能做了。`atWork`：在这个位置它在干活（同列表每行的 `atWork`），总时长按它往后数。`consolidated`：团队记忆的整理结束后它改了什么（`{saved, forgotten, summary, text}`，`text` 是整理页上按 `lang` 写好的那句，取最后一条 `memory.consolidated`），其余时候为 `null`。`resumeNote`：Run 中断或失败、能接着做时，运行卡片上写的说明；其余时候不出现。`tokenNote`：Run 创建时定了 token 用量参考值（`snapshot.tokenReference`）时，运行卡片下按 `lang` 写好的那一行（「Token 用量参考值：1,000」）；没有时不出现。

<a id="run_suggest"></a>
## 输入框的建议

`GET /api/runs/{id}/suggest?key=<subtask:<id>|member:<id>>&draft=<草稿>&lang=<zh|en>` 返回会话 `key` 的输入框对草稿的建议（`backend/src/engine/view/suggest.rs`）：

```json
{ "rows": [{ "label": "/review", "detail": "审查改动 · 参数：要审查什么", "group": "Agent 命令", "source": "agent", "from": "Agent", "completion": "/review " }], "ghost": null, "note": null, "blocked": null, "janus": null }
```

- 草稿以 `/` 开头、还没有空白时，`rows` 是这个会话的 Agent 提供的斜杠命令，按来源分组（`source`：`agent` 是 Agent 自己的命令，`skill` 是它作为命令提供的 Skill，`janus` 是 Janus 自己的 `/janus:mcp` 和 `/janus:skills`，这两行带 `janus`：`mcp` 或 `skills`），每行的 `from` 是名字后面的灰字。Janus 命令总在，和 Agent 同名的命令（Agent 的 `/mcp`）各自列出，`/mcp`、`/skills` 也能匹配到它们。组内按 Lody 的六档排序，每组最多 30 条；最匹配的一条所在的组排在前面，只输入 `/` 时按 `agent`、`skill`、`janus` 的顺序；有两组以上时各组第一行带 `group`。最后一个词以 `@` 开头时，`rows` 是工作目录中路径包含后面那段的文件（Git 跟踪的和未被忽略的未跟踪文件，文件名以那段开头的在前），最多 8 个。工作目录的文件清单（`git ls-files`，连同每个路径的小写形式）在服务里留 3 秒（`App::files`，`acp_view::FileIndex`），边打字边问时不再每次列一遍整个仓库（5 万个文件：首次约 39 毫秒，之后约 1 毫秒）；列的时候不占着别的团队，也不占着这个 Run 的视图（只在取 Agent 的命令时用一下），列失败的不留。其他草稿没有建议。
- `completion` 是选中这一行后的草稿，客户端直接换上。
- `ghost` 是草稿正好是选中的命令加一个空格（`/review `）时，这个命令还要的参数提示。
- 命令是这个会话最新的 `session.commands`。`note` 是列表上方的一行说明，命令不是开着的会话自己的时候才有：会话已关闭时用它上一次的命令（「上次会话的命令，接上后可能有变」）；这个会话还没给过命令时，用同一个 Agent 在本机任何 Run 里最近一次给的（「这个 Agent 上次会话的命令，会话打开后可能有变」）。`blocked` 是草稿发不出去的原因：以 `/` 开头、读得出命令（`/Users/...` 这样的路径不算），但名字不在命令里，客户端写在输入框下并禁用发送；没有命令时为 `null`。`janus` 是草稿整个就是一条 Janus 命令（后面可以有空格）时它是哪条，客户端打开它显示的内容（见[会话的资源](#run_resources)），什么都不发给 Agent。Run 不存在时返回 404。

<a id="run_resources"></a>
## 会话的资源

`GET /api/runs/{id}/resources?key=<subtask:<id>|member:<id>>&lang=<zh|en>` 返回会话 `key` 从资源库拿到了什么，供输入框的 `/janus:mcp` 和 `/janus:skills` 显示（`backend/src/engine/view/resources.rs`）。鉴权和其他 Run 接口相同，没有本机令牌或设备凭据时返回 401；Run 或会话不存在时返回 404。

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

`GET /api/inbox?lang=<zh|en>` 返回所有团队、所有 Run 等用户处理的事（`App::inbox`），已经按用户的推迟和忽略分好：

```json
{
  "pending": [{ "key": "r1/o9approval", "run": "r1", "runKind": "goal", "owner": "run", "goal": "...", "runTitle": "...", "team": "ws", "teamName": "...", "kind": "approval", "label": "...", "title": "...", "text": "...", "sub": "...", "ts": 0, "canWait": false, "tone": "red", "actions": [] }],
  "later": [{ "key": "r2/delivered-1", "snoozedUntil": 1795700000000, "...": "..." }],
  "nextWake": 1795700000000,
  "byTeam": { "ws": [{ "run": "r1", "owner": "run", "title": "...", "label": "...", "tone": "red", "entries": ["r1/o9approval"] }, { "run": "lr1", "owner": "solo", "loop": "l1", "title": "...", "label": "2 件事", "tone": "amber", "entries": ["..."] }] },
  "teamCounts": { "ws": 3 },
  "byRun": { "r1": { "count": 1, "label": { "text": "1 件待处理", "tone": "amber" } } },
  "alerts": [{ "key": "r1/o9approval", "run": "r1", "owner": "run", "title": "...", "body": "..." }, { "key": "c1/reply-42", "run": "c1", "owner": "solo", "title": "Claude 回复了", "body": "对话标题 · 回复的第一行" }]
}
```

- 条目来自需要关注的 Run（进行中、已交付、中断、失败），进行中和已交付的目标、开着的对话、值班和团队记忆的整理读事件，其余只看 Run 的状态。条目和 Run 页的「待处理」出自同一个[视图](#run_view)。`key` 是 `<run id>/<什么>`，请求关闭前不变。
- 每个条目的 `tone` 是它的颜色（`InboxKind::tone`）：让 Agent 停着等的和失败的 Run 是 `red`，能等的是 `amber`，等你验收的交付和整理好的团队记忆是 `green`，中断的 Run 是 `gray`。
- `pending` 按到达时间从新到旧；`later` 是推迟的，按回来的时间排；`nextWake` 是下一条推迟的回来的时刻，客户端到时再读一次，不用定时轮询。
- 条目、`byTeam` 的行和 `alerts` 都带 `owner`（`run` 或 `solo`）：它是目标 Run 的还是 Solo（对话、值班、整理）的，客户端按它打开 `/api/runs/{id}` 或 `/api/solos/{id}`，不从别的字段推断。
- `byTeam` 按团队 id 给出这个团队的「待处理」：`pending` 里属于它的目标（记录里的团队是它，没有记录团队的按工作目录对上它的目录）和它的值班的条目，每个 Run 一行，顺序和 `pending` 一致；每行带 `run`、`owner`、值班会话的 `loop`（值班 id）、`title`（目标或值班的名字）、`label`（只有一件时是它的徽标，多件时是「N 件事」）、`tone`（各条目的 `tone` 里最要紧的那个：红、黄、绿、灰依次）和按 `key` 列出的 `entries`。对话和团队记忆的整理不归任何团队。团队页、侧栏的数字和收件箱据此一致，客户端不自己分组。
- `teamCounts` 按团队 id 给出 `byTeam` 各行条目数之和，是侧栏团队旁和团队页「待处理」标题旁的数字。`byRun` 按 Run id 给出 `pending` 里属于它的条目：`count`（条数，侧栏对话旁的数字）和 `label`（`{text, tone}`，「N 件待处理」，警示色，和任务页状态胶囊的说法相同），有条目的 Run 在列表里显示这个胶囊，代替列表行自己的 `label`。没有条目的 Run 和团队不在这两张表里。两者都随收件箱一起读，全局事件流有新事件或 `inbox` 通知时客户端重读收件箱，不另外轮询；客户端不自己数。
- `alerts` 是值得发系统通知的事和通知的文字（`Alert`）：`pending` 里的每一条（标题是条目的标题，正文是 Run 的标题和内容），加上每个对话里等用户接话的回复（`key` 是 `<run id>/reply-<回复的 seq>`，标题是「某某 回复了」，正文是对话标题和回复的第一行）。回复等着的意思是：对话的 Agent 停下了、不是被用户停住的，而且用户在它之后没再说话。客户端只判断要不要弹（见[系统通知](../architecture/20261031-frontend.md#notifications)），不自己挑事、不自己拼字；一条 `key` 从 `alerts` 里消失，就是在某个客户端处理掉了，客户端撤下已发的通知。
- `POST /api/inbox/marks` 的请求体是 `{"key", "snoozedUntil"?, "ignored"?}`：带 `snoozedUntil`（毫秒）是推迟到那时，只对 `canWait` 的条目生效；`ignored: true` 是不再提醒；两者都没有是拿回来。记录存在服务端的 `inbox_marks` 表，同一个人在每个客户端看到同一个收件箱；条目消失（在别处处理了、Run 往前走了）时它的记录一并删掉。之后全局事件流发一条 `inbox`。

<a id="run_usage"></a>
## 用量账本

`GET /api/runs/{id}/usage?until=<seq>&lang=` 按这个 Run 到 `seq` 为止的事件（不带 `until` 时是全部事件）算出只读的用量账本（`backend/src/usage/mod.rs`），Run 不存在时返回 404。不带 `until`，或 `until` 正是服务端为这个 Run 留着的折叠推到的那一条（实时页面带的就是最新事件的 `seq`）时，读服务端随事件更新的账本（`usage::Running`，和视图的折叠放在一起），不再每次从第一条事件读 SQLite 重算；某个会话第一次出现它自己的用量记录时，记录之前它的回复用量不能再算，这时从整份日志重算一次（每个这样的会话一次）。随事件更新的账本需要重建时（某个会话第一次出现它自己的用量记录），从日志重建到折叠所在的那一条并留下，之后的请求不论带不带 `until` 都直接用它。其他位置（回放，或者读取期间又写入了新事件）照旧从日志算到 `until` 那一条，结果只含到这一条为止的事件：

```json
{
  "text": "用量：15,400 tokens（部分上报） · 费用：未上报 · 耗时 3 分 12 秒（总时长）",
  "run": {
    "id": "run",
    "tokens": { "total": 15400, "input": 12000, "output": 3400, "cachedRead": null, "cachedWrite": null, "thought": null },
    "turns": 6,
    "context": { "used": 52000, "peak": 61000, "size": 200000, "reports": 3 },
    "cost": { "lines": [], "reportedSessions": 0, "missingSessions": 4 },
    "durationMs": 192000,
    "waitMs": null,
    "sessions": 4,
    "reportedSessions": 2,
    "missingSessions": 2,
    "completeness": "partial"
  },
  "lead": {}, "collaborators": {}, "subtasks": [], "members": [], "attempts": [], "sessions": [],
  "reminders": []
}
```

`run`、`lead`、`collaborators` 是 Run、负责人和协作者小计三个范围，`subtasks`、`members`、`attempts`、`sessions` 是其余四个维度；`reminders` 是只读提醒，每条带 `kind` 和它的数字：`tokens`（`total`、`threshold`）、`oneSubtask`（`subtask`、`total`、`share`）、`idleTeam`（`collaborators`、`minutes`）、`costUnknown`。`words` 是按 `lang`（不带时用应用的语言）写好的文字（`backend/src/usage/words.rs`）：`hasUsage`（有会话上报过用量，运行卡片才给「用量明细」），`card` 和 `voice` 是运行卡片摘要行里子任务进度之后的各项（紧凑写法和全部数字两种），`elapsed` 是其中总时长那一项的位置（进行中的 Run 由客户端从开始时刻往后数），`reminders` 是一行提醒（没有时为 `null`），`rows` 是展开后的各行 `{label, value, help}`（含「子任务」和「小计」），`sessions` 是「N 个会话」，`subtasks`、`members` 是二级明细每行的 `{id, text, help}`。`tokens` 的每一项是 `null` 或数字；`completeness` 是 `missing`、`complete`、`partial`；`cost.lines` 为空表示「未上报」，每条带 `currency`（空字符串表示未标注）、`amount` 和 `sessions`；`durationMs`、`waitMs` 没有记录时是 `null`，不是 0。规则见[用量口径](20261031-events.md#usage_accounting)。应用在读入 Run、每批新事件之后和回放位置改变时读它（回放时带 `until`），账本只在服务端算一份。

<a id="period_usage"></a>
## 时间段用量

时间段用量汇总 `[from, to)` 里所有 Run 的用量（`backend/src/usage/period_usage.rs`），经 `GET /api/usage`（见下）的 `usage` 给设置里的「用量」一栏。天数和活跃天数按 Janus 的时区（`GET /api/time-zone` 的 `using`）的日期算：`days` 是区间碰到的日期数，`activeDays` 是其中有轮次的。

```json
{
  "from": 1760000000000, "to": 1762592000000,
  "runs": 12, "turns": 3192, "sessions": 40, "unreportedSessions": 3,
  "activeDays": 21, "days": 30,
  "tokens": { "total": 6450000000, "input": 200000000, "output": 21400000, "cachedRead": 6228600000, "cachedWrite": null, "thought": null },
  "cacheHitRate": 0.97,
  "cost": { "lines": [{ "currency": "USD", "amount": 12.5, "sessions": 4 }], "reportedSessions": 4, "missingSessions": 36 },
  "estimate": { "amount": 6389.62, "unpricedTurns": 12, "unpricedModels": ["qwen3.8-27b-mlx"], "source": "https://models.dev/api.json", "fetchedAt": 1762580000000 },
  "agents": [
    { "id": "codex", "name": "Codex", "tokens": {}, "turns": 2900, "cost": {}, "estimate": 5213.22,
      "models": [{ "model": "gpt-6-astra", "tokens": {}, "turns": 2500, "estimate": 4418.29 }] }
  ]
}
```

- 只读区间里有会话活动的 Run：有 `session.usage`、`session.prompt` 或 `member.message` 落在区间里（按 `events_type_ts` 索引查找），所以完全没上报用量的会话也计入 `sessions` 和 `unreportedSessions`，和单个 Run 的账本一致；对每个 Run 用和 Run 账本相同的规则，只计区间里的轮次。每个 Run 只读会话用到的几类事件（`usage::SESSION_KINDS`：`attempt.started`、`member.status`、`session.usage`、`session.controls`、`session.control`），不读对话，算出的会话和读整份日志的相同；费用取每个会话在区间结束时的累计减去区间开始时的累计。
- `agents` 按成员用的 Agent（Run 快照成员的 `agent` 和 `agentName`，例如 Codex、Claude Code）归集，每个 Agent 下按模型列出，token 多的在前。
- `turns` 是上报了 token 的轮数；`sessions` 是区间里有活动的会话，`unreportedSessions` 是其中没有上报 token 的。`cacheHitRate` 是缓存读取占输入、缓存读取和缓存写入之和的比例，Agent 没有上报缓存读取时为 `null`。
- `cost` 只有 Agent 上报的金额。`estimate` 是按 models.dev 的 API 价格算出的估算（美元），同步过价格后才有，否则为 `null`；每个 Agent 和模型的 `estimate` 是各自的部分，没有价格的模型为 `null`，它们的轮数和名字列在 `unpricedTurns`、`unpricedModels`。估算不计长上下文的加价，仅供参考。

`GET /api/usage?period=&lang=` 返回设置页显示的用量摘要（`backend/src/usage/view.rs`，`backend/src/api/usage.rs`）：`period` 是 `week`、`days30`、`thisMonth` 或 `lastMonth`，服务端按 Janus 的时区算出从午夜到午夜的整天区间（跨夏令时切换的那天是 23 或 25 小时），摘要上的日期也按这个时区写，再按 `lang` 写好每一行。`period` 不是这四个时返回 400。返回 `{summary, usage}`，`usage` 是上面的时间段用量；`summary` 是 `{title, meta, headline, headlineCaption, headlineDetail, headlineHelp, priced, stats, groupsTitle, amountTitle, groups, totals, notes, text}`，`meta`、`stats`、`totals` 是 `[{label, value}]`，`groups` 是每个 Agent 的 `{name, cost, amount: {tokens, estimate, help}, totalText, models: [{model, amount, totalText}]}`（`cost` 是它上报的费用，没上报时 `null`），`text` 是「复制用量」的纯文本。

<a id="prices"></a>
## 模型价格

`POST /api/prices/sync` 立即从 models.dev 下载 API 价格（`backend/src/usage/prices.rs`），不等每天的同步，返回来源、下载时间和有价格的模型数：

```json
{ "source": "https://models.dev/api.json", "fetchedAt": 1794769184902, "count": 2450 }
```

价格是美元 / 百万 token，只在服务端给[时间段用量](#period_usage)估算花费，不单独提供查询。同步的时机、来源和选价规则见 [ADR：按 models.dev 的价格估算用量](../decisions/20261115-model_prices.md)。
