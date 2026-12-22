# HTTP API：Solo

> 上级索引：[接口文档](index.md)

本文是对话、值班和项目记忆各自的接口：新建对话和它的会话选项、值班的增删改和开工，项目记忆的读写、历史和整理。对话、值班的会话和整理都是 [Solo](../decisions/20261210-solos_and_session_layer.md)，它们的列表（`GET /api/solos?kind=`）、详情、事件流、操作、删除和导出与目标 Run 是同一份接口，只是路径在 `/api/solos/{id}/…` 下，见 [HTTP API：Run](20261206-http_api_runs.md)；规则见[对话](../domains/20261120-chats.md)、[团队值班](../domains/20261121-loops.md)和[项目记忆](../domains/20261123-project_memory.md)。

<a id="chats"></a>
## 对话

```http
POST /api/chats
Content-Type: application/json

{ "agent": "codex", "project": "~/code/notes", "controls": { "model": "gpt-5.5", "mode": "full-access" }, "text": "把 README 改短", "images": [] }
```

和谁聊二选一：`agent` 是 Agent 的 id（Agent 本身，不带数字员工的指令），`employee` 是数字员工 id（必须绑定了 Agent）；两个都给或都不给返回 400。`project` 是用户的项目文件夹（`~` 开头按用户主目录展开），对话直接在里面干活，不另建副本；不给时对话在自己的目录里。`controls` 是新对话页上选的会话选项，按选项 id（模型和推理强度也按 Agent 给它们的 id）：会话一打开就用它们，盖过数字员工自己的选择，只对这个对话有效，不改数字员工；Agent 不提供的值不用。`text` 和 `images`（同 `message` 操作）是可选的第一条消息，给了就在会话打开后发出，成为对话的标题（`run.goal`，之前为空；用户先用 `rename` 改过名时不再改）；不给时用户之后用 `message` 操作发送。返回 `{"id": "<对话的 Solo id>"}`，这时会话已经开始打开。对话是 `kind` 为 `chat` 的 Solo：`GET /api/solos/{id}`、事件流、`message` 和 `rename` 等操作、用量账本、[读文件](20261031-http_api.md#run_files_read)和删除都和目标 Run 用同一组接口，只是前缀是 `/api/solos/`；`GET /api/solos?kind=chat` 列出对话。规则见[对话](../domains/20261120-chats.md)。数字员工或 Agent 不存在、没有绑定 Agent、Agent 的运行环境不完整、`project` 不是已有的目录时返回 400，不创建任何东西；对话建好了而第一条消息没有发出时也返回 400，说明对话已经开始。

`POST /api/chats/draft` 收和 `POST /api/chats` 一样的 `employee`、`agent` 和 `controls`，返回 `{"controls": [{id, name, via, current, options, value, label}]}`：这个对话开始时的模型、推理强度、模式等会话选项，和对话里输入框下的控件同一个形状，`current` 是开始时会用的值（选了的、否则数字员工自己的、否则 Agent 的默认值），`value` 是当前选项的名字，`label` 按应用的语言写好（「模型：GPT-5」）。只有一个可选值的选项不列；Agent 还没通过检查时是空列表。

`GET /api/chats/projects` 返回 `{"projects": [{path, name}]}`：新对话页「选项目」菜单里的项目文件夹，先是最近开过对话的项目文件夹（新的在前），再是团队的目录，去掉重复和已经不存在的，最多 6 个；`name` 是同目录团队的名字，没有时是文件夹名。

`GET /api/chats/project?path=<目录>` 返回 `{path, name, line, warnings}`，是选了这个项目文件夹后输入框下面显示的东西，按应用的语言写好：`line` 一行说明对话直接在里面改、Git 分支和有几个文件没提交（不是 Git 仓库时写明），`warnings` 是正在这个文件夹里干活的对话和目标 Run，每个一条，说明会改同一批文件，只是提醒。目录不存在时返回 400。

<a id="loops"></a>
## 值班（Loop）

团队的值班见 [团队值班](../domains/20261121-loops.md)。

`GET /api/loops`（`?team=` 只列一个团队的）按要不要用户看排好：出错了的在最前，然后是干活中，再按下次开工的时刻（没有时刻的排在有时刻的后面），已暂停的在最后，同类按创建的顺序。客户端照这个顺序显示，不自己排。

```http
POST /api/teams/w123/loops
Content-Type: application/json

{ "name": "看 issue", "prompt": "用 gh 看 owner/repo 新开和更新的 issue……", "schedule": { "cron": "0 9 * * 1-5" }, "wakeNow": true }
```

| 字段 | 说明 |
| --- | --- |
| `name` | 可选，值班的名字：取第一行，最多 40 个字符。不填或为空时用提示的第一行（最多 30 个字符）称呼，见[值班是什么](../domains/20261121-loops.md#loop_model)。`PUT` 时同样按请求里的值改，省略就是清空 |
| `prompt` | 不能为空，每次醒来原样交给值班 |
| `schedule` | `{"cron": "<5 段 cron>"}`，按 Janus 的时区读（见 [时区](20261031-http_api.md#time_zone)）；`null` 表示只在叫它时醒。表达式不对或永远不会到点时返回 400，见[时间表](../domains/20261121-loops.md#schedule) |
| `wakeNow` | 只用于新建：为真时立即醒来一次，否则等时间表到点 |

团队没有负责人、负责人的 Agent 不能运行或工作目录不存在时返回 400。返回值班：存储的字段（`id`、`team`、`name`（没起名时为空）、`prompt`、`schedule`、`state`、`solo`），加上 `title`（`name`，没有时是提示的第一行）和 `status`：`phase`（`sleeping`、`awake`、`paused`、`failed`）、`nextWakeAt`（毫秒，没有时为 `null`）、`nextWakeReason`（`timer` 是时间表，`self` 是它自己约的）、`nextWakeWhy`（它约的时候说的原因）、`lastWokeAt`、`wakes`（醒来次数）、`lastSummary`（上次醒来最后一条消息的第一行）和 `dispatched`（派出的 Run 按状态计数）。`GET /api/loops` 返回 `{"loops": [...]}`。`GET /api/loops` 带 `?lang=`，每个值班另有按这种语言写好、客户端照着显示的（`backend/crates/janus-solos/src/loops/words.rs`）：`scheduleText`（时间表的说法，如「工作日 09:00」，没有时间表时是「只在你叫它时」）、`scheduleShape`（表单里的样子：`{kind: minutes|hours|daily|weekdays|weekly|monthly|cron, minutes?, hours?, hour?, minute?, day?, cron?}`，没有时间表时为 `null`）、`pill`（状态胶囊 `{text, tone}`：干活中、已暂停、出错了、摸鱼中）、`wakesAt`（摸鱼中时下次开工的时刻，否则 `null`）和 `wakes`（同一时刻按 Janus 的时区写好的「明天 09:00 开工」，否则 `null`）、`phaseLine`（状态加下次开工，如「摸鱼中 · 明天 09:00 开工」，不在摸鱼时同 `pill.text`）、`asked`（下次开工是它自己约的时为 `{at, why, text}`，`text` 是「它约了 明天 09:00 再看一次：…」，否则 `null`）、`dispatchedCount`（派出的 Run 总数）和 `canWake`（能不能「现在开工」：干活中时为 `false`）。

`GET /api/loops/schedule?cron=<表达式>` 按新建时的规则检查一个时间表，返回 `{"cron", "tz", "next", "upcoming", "shape", "words"}`：整理过空白的表达式、用的时区、接下来三次到点的时刻（毫秒）、这三次按 Janus 的时区和 `?lang=` 写好的一行（「接下来：今天 09:00 · …」）、表单里的样子（同 `scheduleShape`）和按 `?lang=` 写的说法；不对时返回 400 和原因。客户端的表单显示 `upcoming`，不自己解析 cron，也不自己写时刻。

`PUT` 带同样的 `prompt`、`schedule`，时间表变了从现在重新排（它约的还没到的时间保留）。`wake` 立即醒来（暂停时也可以），正醒着时等这一轮结束再醒；`pause`、`resume` 返回值班。`DELETE` 删除值班和它的会话，派出的 Run 保留，删到一半失败时可以重试；删除团队时它的值班一并删除。`status` 另有 `watchesFiles`：团队目录在 Git 仓库里、能看出值班改了哪些文件时为真，还没醒过时为 `null`。

值班的会话是 `kind` 为 `loop` 的 Solo（`solo` 字段是它的 id），`GET /api/solos/{id}`、事件流、`message`、`interrupt`、`answer` 等操作都和对话一样，`pause`、`resume`、`cancel` 返回 400（值班在值班的接口暂停或删除）；`GET /api/solos?kind=loop` 列出值班的会话。值班派出的目标 Run 用 `GET /api/runs?loop=<Loop id>` 列出。

<a id="memories"></a>
## 项目记忆

项目记忆见[项目记忆](../domains/20261123-project_memory.md)。Agent 只经 `janus` MCP 工具读写记忆，这里是给应用的接口；历史版本、恢复和撤销整理只在这里，Agent 读不到。

- `GET /api/teams/{id}/memories?lang=` 返回 `{"memories": [...], "takenOut": [...], "status", "kinds", "consolidation": {...}}`。`memories` 按最近修改排序，每条：`id`、`team`、`kind`、`title`、`hook`、`body`、`refs`（依据的文件 `[{path, hash}]`）、`external`（写的时候读过外部内容）、`basis`（`said`、`checked`、`inferred`）、`recordId`（最后写它的 Run，或整理时写它的 Solo，用户改的为 `null`）、`who`（成员 id 或 `user`）、`author`、`createdAt`、`updatedAt`，以及 `recordTitle`（那条记录在列表里的称呼，见[列表](20261206-http_api_runs.md#run_list)的 `title`）和 `recordStatus`（它的状态），记录已删除时都为 `null`，以及按 `lang` 写好的 `kindLabel`（类型的名字）和它的颜色 `kindTone`（坑是 `amber`，偏好是 `violet`，其余 `gray`）、`basisLabel`（从哪来：「用户说的」「核对过」「推断的，没核对过」）、`source`（谁在哪个任务里最后写的：「你」「成员 · 任务」「成员 · 来自已取消的任务」，客户端在后面加上 `updatedAt` 的时间）、`sharedContextLine`（加进共享资料的一行：标题、冒号、正文合成一行）、`origin`（最初由谁在哪个任务里写下、整理时并入了几条，都没有时为空）、`recalls`（工作会话被交给它的次数）和 `recalledAt`（最近一次的时刻，毫秒，没有时为 `null`）、`usage`（「被检索 N 次，最近 <日期>」或「还没被检索过」）、`attention`（[需要关注](../domains/20261123-project_memory.md#memory_attention)的原因：`refs_gone`、`refs_changed`、`never_used`、`long_unused` 或 `none`）和按 `lang` 写好的 `attentionLabel`（如「依据的文件没了」，`none` 时为空）、`attentionTone`（`red`、`amber` 或 `gray`）、`refsLine`（依据的文件和团队目录里的比，变没变，没有依据时为空）和 `externalLabel`（「写的时候读过外部内容」，没有时为空）。`takenOut` 是整理删掉、30 天内还能恢复的记忆，最近删掉的在前，字段和记忆相同，另有 `takenOut`（哪天哪次整理怎样删掉、原因）和 `keptUntil`（「<日期> 前可以恢复」）。`status` 是团队页项目记忆一格的状态（「整理中」「还没有记忆」「N 条记忆」），`kinds` 是记忆编辑里可选的类型 `[{id, label}]`。`consolidation`：`running`（正在进行的整理的 Solo id，没有时为 `null`）、`last`（上一次整理的 `run`、`at`、`status`，没有时为 `null`）、`deliveredSince`（上次整理以来交付或验收的目标 Run 数）、`canStart`（现在能不能开始整理，和开始时用同一个判断：没有正在进行的，而且有记忆、`deliveredSince` 大于 0，或团队开着 `readCommits`、有要告诉整理的提交，即[读仓库的提交记录](../domains/20261123-project_memory.md#consolidation_commits)去掉 Janus 任务的提交之后还有的；前两项都没有时才读 git，为 `true` 时开始不会因为没有可整理的返回 400）、`repository`（团队目录在不在 Git 仓库里，应用据此显示读提交记录的开关）。团队不存在时返回 400。
- `PUT /api/memories/{id}` 带 `kind`、`title`、`hook`、`body` 中要改的几项，返回改后的记忆，来源变为用户（`who` 为 `user`，`recordId` 为 `null`，`external` 为 `false`，`basis` 为 `said`），改之前的版本存进历史。空字段、未知类型、超过长度返回 400，记忆不存在返回 404。
- `DELETE /api/memories/{id}` 彻底删除一条记忆和它的历史，只留标题告诉下一次整理；不存在返回 404。
- `GET /api/memories/{id}/history?lang=` 返回 `{"current", "versions"}`：`current` 是记忆现在的样子（整理删掉的为 `null`），`versions` 是更早的版本，最近的在前，字段和记忆相同，另有 `seq`（恢复时用）和 `ended`（哪天谁怎样结束了这一版：「你改写」「整理把它并进「…」：原因」等）。没有这条记忆（或用户已删除）时返回 404。
- `POST /api/memories/{id}/restore` 带 `{"seq"}` 时把那个版本恢复成记忆（保留它原来的作者和 Run），不带时恢复整理删掉的记忆的最后一版；被替换的版本存进历史。返回恢复后的记忆；没有这个版本返回 404，记忆还在却不带 `seq` 返回 400。
- `GET /api/memories/consolidations/{solo}?lang=` 返回 `{"changes", "canUndo", "undone"}`：`changes` 按整理首次改它的顺序列出记忆，每条 `id`、`title`、`did`（「新写」「改写」「并进「…」」「删掉」）和它的颜色 `tone`（新写、改写为 `blue`，并进、删掉为 `red`）、`reason`、`before`（这次整理第一次改它之前的版本，新写的为 `null`）、`after`（整理留下的记忆，删掉的为 `null`）、`still`（还和整理留下的一样）和 `state`（不一样时写「之后又改过，撤销时不动它」）；`canUndo`（整理已结束、没撤销过、还有能撤销的）；`undone`（撤销后 `memory.undone` 的文字，没撤销时为 `null`）。不是整理的 Solo 返回 404。
- `POST /api/memories/consolidations/{solo}/undo` 撤销这次整理，返回 `{"restored", "left", "text"}`；整理还在进行或已经撤销过返回 409，不是整理的 Solo 返回 404。见[历史版本与恢复](../domains/20261123-project_memory.md#memory_history)。
- `POST /api/teams/{id}/memories/consolidate` 现在开始整理，返回 `{"solo": "<整理的 Solo id>"}`。已经在整理时返回 409，既没有记忆、上次整理以来也没有交付的目标 Run，或负责人不能运行时返回 400。整理是 `kind` 为 `consolidation` 的 Solo，用 `GET /api/solos/{id}` 和事件流读，`GET /api/solos?kind=consolidation` 列出。
