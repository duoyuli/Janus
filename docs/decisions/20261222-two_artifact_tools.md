# ADR：Artifact 的工具并成两个，只由负责人发布

- 状态：已采纳（accepted），记录于 2026-12-22。部分取代 [ADR：Agent 发布 Artifacts](20261209-agent_artifacts.md)：第 1 条中有哪些工具、协作者也有这组工具；和 [ADR：给人读的交付报告，负责人发布成 Artifact](20261209-lead_report_as_artifact.md)：第 2 条中页面一律代替结论。同一天由 [ADR：交付前有人挑错，改到挑不出新问题](20261222-critique_until_sound.md) 修订两处：除了负责人，Janus 自己也发布一页，列出交付时没解决的问题，负责人只能读；第 5 条的 `reportOnly` 去掉，交付卡片始终是结论加页面的卡片。沿用 [ADR：精简 Agent 的协作工具](20261125-fewer_agent_tools.md) 的原则。
- 相关文档：[Artifacts](../domains/20261209-artifacts.md)、[看板 MCP 工具：Artifacts](../interfaces/20261031-board_mcp.md#artifact_tools)、[数据升级](../architecture/20261213-data_migrations.md#migration_history)。

## 背景

用户觉得团队协作的工具有太多冗余，要求看看哪些可以合并。每个工具的说明都占 Agent 的上下文，也是它每次要做选择的一个分支。Artifact 有四个工具：`publish_artifact`、`edit_artifact`、`list_artifacts`、`read_artifact`，对话、值班、负责人和协作者都带着它们。

- `edit_artifact` 做的也是发布一个新版本，和 `publish_artifact` 只差文件给的是整份还是替换。一次既要改一个文件的几处文字、又要换掉另一个文件时，两个工具各做不完，得发布两版。
- `list_artifacts` 和 `read_artifact` 都是看发布过的东西，只差有没有指定一个，和 `board` 带不带 `subtask` 一样。

10 个真实任务的工具调用里，负责人用过 `publish_artifact` 4 次、`read_artifact` 3 次、`edit_artifact` 1 次、`list_artifacts` 1 次；43 个协作者会话一次都没有用过。

协作者发布的页面还把用户引到了协作者那里：用户的评论发给那个子任务的会话，负责人不知道用户说了什么，而对整个目标和交付负责的是它。

## 决策

原则仍是如无必要勿增实体：一个工具只在它做的事无法由已有工具完成时才存在。

1. **`publish_artifact` 兼管改几处文字**：`files` 的每一项除了 `text`、`base64`、`from`，还可以给 `edits`，在 `base_version` 那一版的这个文件上按顺序替换。每个文件要么给整份内容，要么给替换；替换的规则和原来的 `edit_artifact` 一样，有一处做不成就整次不发布。`edits` 写在 `files` 外面时退回并说明该写在哪，不当作没有修改再发布一版；新版本和上一版完全一样时也退回。
2. **`read_artifact` 兼管列出**：不写 `artifact` 时列出这里发布过的全部。没写 `artifact` 却写了 `version`、`path` 等参数时返回错误：Agent 想读的是某一版，给它清单会被当成那一版的内容。
3. **协作者不带 Artifact 工具**：团队的任务里只有负责人发布。协作者把 HTML 写进工作目录，负责人用 `from` 发布，用户的评论也就回到负责人那里。负责人的说明里写明这一条，否则它会让协作者去发布。
4. **协作者以前发布的页面归负责人**：照常打开、显示卡片，负责人能读、能出新版本；用户在上面写的评论发给负责人，因为协作者已经改不了它。
5. **交付卡片保留结论**：负责人发布的页面现在可能是协作者做的原型，不一定是报告，一律用它代替结论会把「做完了、但支付还没接」这样的话藏起来。只有这一轮只交付了报告（`reportOnly`）时报告才代替结论，其他时候结论在上、页面列在下面。不让 Agent 标明哪一页是报告：多一个参数，也多一处会填错的地方。
6. **已经记下的调用**：`janus.list_artifacts` 由迁移（数据版本 130）改为 `janus.read_artifact`，一轮的汇总照旧把它算作其他操作。`janus.edit_artifact` 不改：视图没有单独认它，改成发布会让以前的轮次多出发布的次数。

## 看过但不合并的

- **`board` 和 `wait`**：`board` 看现在的状态，随时返回；`wait` 取走发给负责人的新消息，会一直等，并且记下读到了哪里。合并后，看一眼状态也可能把消息算作读过，或者让 Agent 停在那里等。
- **`reply`、`retry`、`amend`、`cancel`**：四个都针对一个子任务，但后果不同（带话、重做、改结论、停掉），要的参数也不同。并成一个带动作参数的工具，说明一个字都少不了，还让选错动作更容易。
- **`board_post` 和 `ask`**：前者写完接着做，后者结束这一轮等回答。协作者把要等的事写成进展，正是以前出过的问题，两个工具分开才分得清。
- **`ask_user` 和 `settle_questions`**：一个交出问题，一个撤回用户在对话里答过的问题，方向相反。

## 取舍

- **`publish_artifact` 的参数更多**：一项文件有四种给法，说明要写清只给一种。换来的是 Agent 不用先判断改动大小再选工具，一次发布能同时改几处和换整份文件。两个工具的说明合起来比原来四个的短。
- **一个工具按参数做两件事**：和 `board` 一样，`read_artifact` 带不带 `artifact` 结果不同，参数本身说明了意图。

- **协作者不能直接给用户发页面**：多了负责人转一手，页面要等负责人发布才看得到。换来的是 43 个会话都没用过的说明不再占协作者的上下文，用户看到的页面都由对目标负责的那一位过目，说的话也只有一个去处。
- **页面的源文件留在工作目录里**：协作者写的 HTML 和它的其他改动一样会随交付提交；不想留的由负责人让它删掉。

## 后果

- `janus_runs::tools` 只给负责人的席位 `artifacts: true`；`Sessions::artifact_comments` 总是发给主会话，不再看事件带不带子任务。
- `ArtifactTool` 去掉 `EditArtifact`、`ListArtifacts`，`JanusTool` 去掉 `ListArtifacts`；替换由 `janus_library::artifacts::publish` 做，和「是不是最新的版本」用同一处检查。
- 升级时还开着的会话，历史里可能有旧的工具名；再调用时返回「没有这个工具」，工具清单里是新的两个。
- 不扩大信任边界：没有新的下载来源、网络监听、用户目录读写或凭据存放变化。
