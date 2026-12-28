# 任务的工作目录

任务在哪里改文件，结果怎样回到用户的分支。为什么这样做见[决策：任务的结果怎样回到用户的分支](../decisions/20261223-result_to_branch.md)，任务本身怎样运行见[任务怎样运行](20261223-runs.md)，对用户仓库的写入边界见[安全边界](../operations/20261031-security.md#workdir_access)。全部 Git 操作在 [`worktrees/mod.rs`](../../backend/crates/janus-model/src/worktrees/mod.rs)，何时合并、放到哪在 [`orchestrator/merge.rs`](../../backend/crates/janus-runs/src/orchestrator/merge.rs)。

<a id="workdir_model"></a>
## 在哪里工作

- **有提交的 Git 仓库**：每个任务有自己的 worktree，从用户当前的提交开始，不检出任何分支。负责人和协作者共用它。同一仓库上的任务做的时候互不影响，合并到同一个分支时仍可能冲突。
- **其他目录**（非 Git、空仓库、裸仓库）：直接在用户的文件夹里改，没有 diff，也没有合并。同一个目录上已有任务在做时只提醒。
- **项目是仓库里的一个文件夹时**（`apps/client`），worktree 仍是整个仓库，会话从其中的那个文件夹开始。Git 列的文件从仓库根写，Agent 写的路径和 `owns` 从项目文件夹写，比较之前由 [`Tree`](../../backend/crates/janus-model/src/run/tree.rs) 统一换成从仓库根写。改动页、diff 和交付的 `changed` 从仓库根写；看板、提醒和说明从项目文件夹写，和 `owns` 一致。
- 用户没提交的改动默认不带进去，开始前提醒，用户可以选择带上（[`carry`](../../backend/crates/janus-model/src/worktrees/mod.rs)）。被忽略的文件只带用户在 `.worktreeinclude` 里列出的。依赖和构建产物由 Agent 按项目的方式准备。
- 隔离的只有文件。端口、本机数据库这类共享资源由项目自己避免冲突。

<a id="workdir_merge"></a>
## 交付时合并

每次交付，Janus 把 worktree 里没提交的改动做成一个提交，变基到分支最新的提交上，再快进分支（[`bring_back`](../../backend/crates/janus-model/src/worktrees/mod.rs)）。必须守住的：

- **只快进。** 不改写分支上已有的提交，也不把用户回退掉的提交带回来。
- **用户没提交的改动不能丢。** 和结果碰到同一个文件时先在内存里试算，能干净合并才暂存、快进、放回；放不回时留在 stash 里，并告诉用户怎样取回（[`SetAside`](../../backend/crates/janus-model/src/worktrees/mod.rs)）。
- **不运行仓库的钩子，不推送。** 钩子可能是 Agent 写的。
- **对 worktree 和仓库的写入依次进行**（[`WorktreeWrites`](../../backend/crates/janus-model/src/worktrees/mod.rs)），同时新建或合并会互相破坏。
- 结果回到任务开始时的分支；用户可以改到一个新分支，但不能选已有的其他分支（[`Runs::set_merge_target`](../../backend/crates/janus-runs/src/orchestrator/merge.rs)）。开始时没有检出分支，或原来的分支已被删除，就放到新分支 `janus/<任务>`。

**先不合并的情况**：上次合并之后的工作里，还有失败或没执行的子任务，或没解决的问题（[`Runs::unfinished_to_bring`](../../backend/crates/janus-runs/src/orchestrator/merge.rs)）。照常交付并写明原因，结果留在 worktree。看的是上次合并之后，不只是这一轮，否则之后一次无关的小改动会把留下的一起带进去。已知缺口和写明理由取消的子任务不挡。

<a id="workdir_handback"></a>
## 合并不下去

需要判断的停止点（冲突、分支被改写、用户的文件挡路，见 [`Stop`](../../backend/crates/janus-model/src/worktrees/mod.rs)）交给负责人在 worktree 里处理，用户的分支和目录不动；用户的文件挡路时，由它问用户怎么办。负责人的每一轮结束后再试一次；停在同一处就不再重复交给它，改请用户在对话里说怎么办。谁都处理不了的（仓库不在了、Git 出错）在交付里写明。

<a id="workdir_merge_asked"></a>
## 用户要求后合并

结果没进分支时，用户可以在任务的对话里要求合并。不要求也行：遗留的解决了，下一次交付照常自动合并。负责人判断那句话是不是要求合并，调用 `merge` 并指明是哪一句；Janus 核对那句话确实是用户本人在最近一次交付之后说的，再执行（[`Runs::board_merge`](../../backend/crates/janus-runs/src/orchestrator/merge_asked.rs)）。管家转告的、页面上的评论都不算。

- 交付之后成果又改过的，等下一次交付挑过错再合并；那时又有新问题没解决的，仍然先不合并。
- 合并时还列着的问题算用户已接受，不再挡后面的合并。

<a id="workdir_commit"></a>
## 提交和推送

负责人和协作者只在用户要求时提交、推送或部署。要推送时先合并再推，或先在 worktree 里变基到最新的分支再推，保证本地和远端一致。负责人不在用户的目录里运行会改东西的 Git 命令。

<a id="workdir_cleanup"></a>
## 清理和删除

- 交付之后 worktree 先留着，方便接着做。结果都已合并、一段时间（[`WORKTREE_KEPT_MS`](../../backend/crates/janus-runs/src/orchestrator/recovery.rs)）没有动静的，服务启动时移除（[`Runs::recover`](../../backend/crates/janus-runs/src/orchestrator/recovery.rs)）；再继续时从上次合并的结果重建。还有没合并的改动就不动它。
- worktree 被外部删掉时不当作「没有改动」，合并会报错。
- 删除任务时，还没进分支的改动先存成补丁，再移除 worktree；存不下来就不删（[`remove`](../../backend/crates/janus-model/src/worktrees/mod.rs)）。之后没删完的，侧栏写着补丁在哪，和[删除项目](20261031-agents_and_employees.md#project_delete)一样。补丁不含被忽略的文件，免得带出凭据。
