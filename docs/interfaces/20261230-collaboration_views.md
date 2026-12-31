# 协作的显示

Agent 用协作工具做的事，在对话里显示成三档之一。哪件事是哪一档、写什么字，都由服务端定，两个应用只照着画。

<a id="tiers"></a>
## 三档

| 档 | 哪些事 | 类型 |
| --- | --- | --- |
| 卡片 | 派活、提问和审批、交结果、挑错、合并 | [`Line`](../../backend/crates/janus-view/src/lines.rs) 的 `dispatched`、`asked`、`submitted`、`found`、`merged`；团队任务的群聊里是 [`Post`](../../backend/crates/janus-view/src/feed.rs) 上的同名字段 |
| 一行话 | 对已有的活说话、回答、停下、返工、改结论、取消、报告或不改一个问题、收回提问、写进展 | [`Act`](../../backend/crates/janus-model/src/shown.rs) |
| 收进汇总 | 看进展、看问题、等待、被退回后自己改正的调用 | 一轮的那一行，数字由 [`Stats`](../../backend/crates/janus-view/src/turns.rs) 数 |

一个调用是哪一档看它要做什么，不看工具名，见 [`Purpose`](../../backend/crates/janus-model/src/calls.rs)。去掉的旧工具也在那里归类，所以旧会话照常显示。

<a id="rules"></a>
## 规则

- **一件事只说一次。** 有自己事件的（派出、提问、合并，以及团队任务里的全部动作）由事件显示，那次调用不再出现；没有事件的才由调用写成一行话。提问转给别人后只留最新的那张卡片。Agent 自己也会上报同一次调用，记录时由 [`whose`](../../backend/crates/janus-session/src/calls.rs) 按各家的写法认出来，写进 `data.mcp`；哪里都不画、不计数。批准或拒绝时附的话，同一页上送到的那条消息或「答复…的审批」那一行里写了，卡片上就不再写。
- **命令和原话照原样画。** 审批的命令、路径和用户说的话一个字都不变；`markdown` 为真的文字才按 Markdown 画，应用不猜（[`Asked`](../../backend/crates/janus-view/src/asked.rs)）。
- **谁做的记在谁名下。** 协作者的进展和提问在群聊里是它自己的一行或一张卡片，不进负责人那一轮；Janus 对 Agent 说的话不画成用户的气泡（[`left_out`](../../backend/crates/janus-view/src/state.rs)）。告诉协作者上游在返工、结论改了的那几句，在它自己的会话里写成一行（`of_upstream`）；群聊里另有自己的一行，不重复。换人重做以后，之前的开工和结果仍写当时的人；接手的人写「接手 T3」，「第几次做」只数本人做过的（[`own_attempts`](../../backend/crates/janus-view/src/state.rs)）；结果和失败写「尝试 4」，和会话里那次尝试的分隔线是同一个号。
- **一轮到会话重新开工或协作者提问为止。** 之后还没有动静时也先画出新的一轮，计时从重新开工或得到回答算起，做完以后也从那里算，前一轮不会又变成「正在工作」（[`starts_anew`](../../backend/crates/janus-view/src/turns.rs)）。
- **正在做什么总看得到。** 平时只写在这一轮的开头；开头滚出屏幕后，应用在页底再写一次（不带计数），回到屏幕里或这一轮结束就去掉。一行放不下时先截正在做的那段，「等谁审批」总留着。看不看得见只有应用知道，所以由应用判断。
- **工具名、参数和返回值不给人看。** 返回值是写给 Agent 的，负责人确认目标完成的记号也是（[`unmarked`](../../backend/crates/janus-model/src/session/goal_settle.rs)）。应用见到 `board: true` 的调用只画那一行，点不开。
- **没做成的要让人知道。** 一轮结束时仍没做成的写成琥珀色的一行，同一件反复被退回只写一次；后来自己改正了的只计入「退回 N 次」。对别的对象做成了不算改正：两边都要说一声、只说到一边时，另一边照样写出来；只有编号写错、没有那件活时，才按说的话相同认作改正。停一件已经停下的活被退回，不算没做成。拿不准就写出来（[`left_undone`](../../backend/crates/janus-model/src/calls.rs)）。找不到那件活时，界面上看得到的编号（`T3`、`C1`、`#4`）照写，写成话的也照写；记录自己的 id 用户看不懂，写「那件活」，后面附上原话。
- **谁做的就写谁。** 接口人、值班或管家停下的活，那件活自己的页上写着是谁停的、为什么（[`Stopper`](../../backend/crates/janus-model/src/dispatch.rs)）；没记着是别人的，就是用户自己停的。交回来的每件一行，对话和值班一样。派它的对话或值班删掉以后，开头仍写明来自哪里，不画成用户的气泡（[`Sender`](../../backend/crates/janus-view/src/lines.rs)）；值班派出的目标存着值班的名字，值班删掉后也写得出来。
- **负责人就写「负责人」。** 团队任务里提问和审批先问的一方、带话给协作者的一方，都写「负责人」，不混用名字；接口人、值班、管家照各自的写法（[`FirstAsked`](../../backend/crates/janus-model/src/session/first_asked.rs)）。只有等用户的用红色，等负责人或等别人的用平常的颜色。用量里等用户、等负责人、等接口人的时间分开算。
- **管家替用户说的，不画成用户说的。** 管家派出或转述的话，Agent 收到的是写给它的全文，界面写「管家派给…」和管家写的那段，用户的原话另起一段。写给 Agent 的全文和这两段分开存（[`Passed`](../../backend/crates/janus-model/src/dispatch.rs)），不从全文里拆。
- **话放不下就能展开。** 附的话一行画不完时由应用给出箭头，点开是全文：放不放得下只有应用知道，服务端不猜。有箭头的一行点哪里都能展开，行里的链接照旧打开它自己的东西。截的时候先截附的话和后面的字，子任务和问题的编号留着。
- **能点的地方由服务端标出。** 一行话是一串 `Span`，带 `open` 的那段可以点开，应用不从文字里认编号。
- **卡片显示现在的状态，不是当时的。** 提问的状态、活的进展和问题的处理都在读视图时算，事件里不存。等人批准的调用写「等谁审批」，没批准的不算运行过（[`held_back`](../../backend/crates/janus-view/src/asked.rs)）。
- **要用户回答的卡片分两半。** `Asked` 写谁问谁、问什么、结果如何；按钮和请求体在同一个 `key` 的 [`RequestCard`](../../backend/crates/janus-view/src/cards.rs) 上，`you` 为真时才有。会话的 `requests` 里有这个 `key`，卡片就停在输入框上方，原处只留一行；没有就画在问的地方。还在先问的一方手里的不进 `requests`，轮到用户才停过去。先问的一方正忙时，卡片也马上画在它的对话里；写给 Agent 的那段话不排在输入框上方，那里只有用户自己发的。

<a id="shared"></a>
## 管家用同一套

管家的对话不走这里的视图，但去向（`Destination`）、一行话、提问和合并卡片用 `janus-model` 里的同一组类型，所以同一件事在管家页、对话和值班里的说法相同。`janus-view` 是叶子包，管家不能依赖它，这些类型因此放在 `janus-model`。

一轮里看了几次进展、哪些没做成，规则和说法也只有一份（[`calls.rs`](../../backend/crates/janus-model/src/calls.rs)）。对话页从事件日志里读调用；管家没有事件日志，把每次调用记在自己的回答上（[`Message::calls`](../../backend/crates/janus-steward/src/store/mod.rs)），读视图时再写成字（[`view/calls.rs`](../../backend/crates/janus-steward/src/view/calls.rs)）。这一轮做了事却出错、没有答完时，Janus 替它写一条回答，做过的事才有地方显示。

派出的活现在怎样、提问答了没有，要读那条记录的日志，管家通过端口 [`WorkShown`](../../backend/crates/janus-ports/src/lib.rs) 问，由对话页的同一套代码回答（[`handed.rs`](../../backend/crates/janus-view/src/handed.rs)）。管家页右边的列表、回答下面的卡片和管家自己查到的状态都从这里取，所以三处的说法相同。管家页另外两处不同：提问的编号是管家对话里的，不是那条记录里的；接口人自己这一轮结束后，它派出去的活还在做，就仍算「干活中」。
