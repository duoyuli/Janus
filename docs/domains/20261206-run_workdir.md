# 任务的工作目录

任务在哪里改文件，结果怎样到用户的分支上。为什么这样做见[决策：活在哪里改，谁提交](../decisions/20261228-where_work_happens.md)和[决策：任务的结果怎样回到用户的分支](../decisions/20261223-result_to_branch.md)，任务本身怎样运行见[任务怎样运行](20261223-runs.md)，对用户仓库的写入边界见[安全边界](../operations/20261031-security.md#workdir_access)。全部 Git 操作在 [`worktrees/mod.rs`](../../backend/crates/janus-model/src/worktrees/mod.rs)，何时合并、放到哪在 [`orchestrator/merge.rs`](../../backend/crates/janus-runs/src/orchestrator/merge.rs)。

<a id="workdir_model"></a>
## 在哪里工作

开始时由 [`judge`](../../backend/crates/janus-model/src/worktrees/place.rs) 判断一次，和理由一起记在 `run.created`，中途不换：

- **直接改**：Git 仓库里没有未提交的内容，也没有别的活在直接改。交付时 Janus 提交文件夹里没提交的全部改动。
- **在副本里改**：其余有提交的 Git 仓库，包括值班派出的和从对话接着做的。每个任务有自己的 worktree，从用户当前的提交开始，不检出任何分支。负责人和协作者共用它。
- **其他目录**（非 Git、没有提交、裸仓库）：直接改，没有 diff，Janus 不提交。同一个目录上已有任务在做时只提醒。
- **项目是仓库里的一个文件夹时**（`apps/client`），worktree 仍是整个仓库，会话从其中的那个文件夹开始。Git 列的文件从仓库根写，Agent 写的路径和 `owns` 从项目文件夹写，比较之前由 [`Tree`](../../backend/crates/janus-model/src/run/tree.rs) 统一换成从仓库根写。改动页、diff 和交付的 `changed` 从仓库根写；看板、提醒和说明从项目文件夹写，和 `owns` 一致。
- 用户没提交的改动默认不带进去，开始前提醒，用户可以选择带上（[`carry`](../../backend/crates/janus-model/src/worktrees/mod.rs)）。被忽略的文件只带用户在 `.worktreeinclude` 里列出的。依赖和构建产物由 Agent 按项目的方式准备。
- 隔离的只有文件。端口、本机数据库这类共享资源由项目自己避免冲突。

<a id="mentions"></a>
## 用 @ 引用文件

输入框里打 `@` 列出工作目录里的文件和文件夹，选中的写进消息，发出去时作为 ACP 的 `resource_link` 交给 Agent，由它自己读，内容不拼进提示词。菜单怎么写和发送时怎么读在同一个文件里（[`resource_links`](../../backend/crates/janus-session/src/acp/mentions.rs)），改一边就要看另一边。

- **只到项目的文件夹为止。** 还没开始时按项目的 id 列，没有列任意目录的接口；`..`、绝对路径和指向外面的符号链接都不列，写了也不算引用。
- `@` 前面是空白、标点或中文都算，邮箱和网址里的不算。路径取存在的最长一个，所以带空格的名字和紧跟在后面的中文标点都对；有空格的由菜单加引号（`@"预算 终稿.md"`），和 Claude Code 一样。
- Git 仓库列没被忽略的文件。Git 说不出来的文件夹自己走一遍，限数量和时间，不跟目录链接；没列全时，再按已经写出的文件夹去看。
- **副本里没有的，引用用户文件夹里的原文件**，菜单上注明。不拷进副本：用户没选带上的内容不该混进交付。副本是从哪个文件夹来的记在 Git 给它的登记旁边（[`made_from`](../../backend/crates/janus-model/src/worktrees/mod.rs)），更早建的副本没有，照旧只看副本。两边都有的用副本里的。

<a id="workdir_direct"></a>
## 直接改时，交付把文件夹里没提交的一起提交

不分是谁写的，[为什么](../decisions/20261228-where_work_happens.md#one_space)。提交在 [`commit_all`](../../backend/crates/janus-model/src/worktrees/direct.rs)：

- 用临时的暂存区，不跑钩子。交付后的一轮有没有改动文件夹，看 [`Direct`](../../backend/crates/janus-runs/src/orchestrator/in_folder.rs)。
- 任何一个条件不满足（[`NotCommitted`](../../backend/crates/janus-model/src/worktrees/direct.rs)）就整次不提交，改动留在文件夹里，交付写明原因。没解决完的按下面「先不合并的情况」处理，用户要求后提交。
- 没提交的改动，用户或负责人之后自己提交了，交付改为「已提交」（[`Runs::find_committed`](../../backend/crates/janus-runs/src/orchestrator/committed_later.rs)）。
- 分支检出的文件夹里有任务在直接改时，别的任务的结果等它结束再合并；有对话或别的任务在里面改时，交付也等它结束再提交（[`Runs::merge_waiting`](../../backend/crates/janus-runs/src/orchestrator/merge.rs)）。

<a id="workdir_merge"></a>
## 副本里的结果，交付时合并

每次交付，Janus 把 worktree 里没提交的改动做成一个提交，变基到分支最新的提交上，再快进分支（[`bring_back`](../../backend/crates/janus-model/src/worktrees/mod.rs)）。必须守住的：

- **只快进。** 不改写分支上已有的提交，也不把用户回退掉的提交带回来。
- **用户没提交的改动不能丢。** 和结果碰到同一个文件时先在内存里试算，能干净合并才暂存、快进、放回；放不回时留在 stash 里，并告诉用户怎样取回（[`SetAside`](../../backend/crates/janus-model/src/worktrees/mod.rs)）。
- **不运行仓库的钩子，不推送。** 钩子可能是 Agent 写的。
- **对 worktree 和仓库的写入依次进行**（[`WorktreeWrites`](../../backend/crates/janus-model/src/worktrees/mod.rs)），同时新建或合并会互相破坏。
- 结果回到任务开始时的分支；用户可以改到一个新分支，但不能选已有的其他分支（[`Runs::set_merge_target`](../../backend/crates/janus-runs/src/orchestrator/merge.rs)）。开始时没有检出分支，或原来的分支已被删除，就放到新分支 `janus/<任务>`。

**先不合并的情况**：上次合并之后的工作里，还有失败或没执行的子任务，或没解决的问题（[`Runs::unfinished_to_bring`](../../backend/crates/janus-runs/src/orchestrator/merge.rs)）。照常交付并写明原因，结果留在原处。看的是上次合并之后，不只是这一轮，否则之后一次无关的小改动会把留下的一起带进去。已知缺口和写明理由取消的子任务不挡。

<a id="workdir_handback"></a>
## 合并不下去

需要判断的停止点（冲突、分支被改写、用户的文件挡路，见 [`Stop`](../../backend/crates/janus-model/src/worktrees/mod.rs)）交给负责人在 worktree 里处理，用户的分支和目录不动；用户的文件挡路时，由它问用户怎么办。负责人的每一轮结束后再试一次；停在同一处就不再重复交给它，改请用户在对话里说怎么办。谁都处理不了的（仓库不在了、Git 出错）在交付里写明。

<a id="workdir_found"></a>
## 用户要求后，负责人用 Git 合并

结果没进分支时，用户可以在任务的对话里要求合并，由负责人用 Git 合进本机的分支，Janus 不代做，也没有合并的工具，[为什么](../decisions/20261223-result_to_branch.md#unresolved)。不要求也行：遗留的解决了，下一次交付照常自动合并。

- 怎样合、不动用户没提交的改动、写不进去时怎么办，只写在给负责人的说明里（[`merge_rule`](../../backend/crates/janus-runs/src/orchestrator/prompts.rs)）。合到哪个分支、差几个提交、有没有别的活在直接改那个文件夹，由 `status` 告诉它（[`Runs::where_result_is`](../../backend/crates/janus-runs/src/orchestrator/merged_with_git.rs)）。
- Janus 在负责人的每一轮前后从 Git 看结果进没进分支（[`Runs::find_merged`](../../backend/crates/janus-runs/src/orchestrator/merged_with_git.rs)），进了就记下谁合的、哪个提交、改了几个文件，之后的工作从那里接着。这一轮之前就在的算用户合的。
- 快进、合并提交、挤压和逐个挑提交都认得出。**认不出的**：挤压或挑提交时在分支上现场改了冲突，内容和副本里的不一样，仍算没合并；所以说明让负责人先在副本里解决冲突。
- 分支上夹着别人的提交、分不出哪些是这次合进来的，只记合进来了，不给撤回的命令。
- 合并时还列着的问题算用户已接受，不再挡后面的合并。

<a id="workdir_commit"></a>
## 提交和推送

负责人和协作者只在用户要求时提交、推送或部署。要推送时先合并再推，或先在 worktree 里变基到最新的分支再推，保证本地和远端一致。在副本里改时，负责人只在用户要求合并后，才在用户的目录里运行会改东西的 Git 命令；直接改时不切分支、不暂存用户的文件，也不丢弃改动。

<a id="workdir_cleanup"></a>
## 清理和删除

- 交付之后 worktree 先留着，方便接着做。结果都已合并、一段时间（[`WORKTREE_KEPT_MS`](../../backend/crates/janus-runs/src/orchestrator/recovery.rs)）没有动静的，服务启动时移除（[`Runs::recover`](../../backend/crates/janus-runs/src/orchestrator/recovery.rs)）；再继续时从上次合并的结果重建。还有没合并的改动就不动它。
- worktree 被外部删掉时不当作「没有改动」，合并会报错。
- 删除任务时，还没进分支的改动先存成补丁，再移除 worktree；存不下来就不删（[`remove`](../../backend/crates/janus-model/src/worktrees/mod.rs)）。之后没删完的，侧栏写着补丁在哪，和[删除项目](20261031-agents_and_employees.md#project_delete)一样。补丁不含被忽略的文件，免得带出凭据。
