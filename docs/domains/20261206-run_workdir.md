# Run 的工作目录

本文说明 Run 在哪里改文件：Git 仓库上的 Run 在自己的 worktree 里工作、worktree 里有什么、合并目标、交付时合并回分支和合并不下去时怎样处理、验收和整个 Run 的 diff，以及非 Git 目录上的 Run。Run 的状态机见 [Run 生命周期](20261031-run_lifecycle.md)。

<a id="workdir_model"></a>
## 工作目录

项目的文件夹是有提交的 Git 仓库时，Run 在自己的 worktree 中运行，每次交付把结果合并回分支，分在下面几节：[Git 仓库上的 worktree](#workdir_worktree)、[交付时合并回分支](#workdir_merge)、[合并不下去时交给负责人](#workdir_handback)、[验收](#workdir_accept)、[每轮挑错前的版本](#workdir_versions)、[删除 Run](#workdir_delete)、[提交、推送和权限](#workdir_commit)。其他目录没有 worktree：

- **非 Git 目录**（以及还没有提交的仓库、裸仓库）：负责人和所有子任务直接在项目的文件夹中运行，没有 diff 输出。同一个目录上已有进行中的 Run 时只提醒，不阻止。

设计取舍见 [ADR：Git 仓库上的每个任务在自己的 worktree 中运行](../decisions/20261119-run_worktrees.md)、[ADR：worktree 写入用户仓库的边界](../decisions/20261119-worktree_trust_boundary.md) 、[ADR：验收时把结果合并回任务开始时的分支](../decisions/20261120-merge_back_on_accept.md)、[ADR：交付时把结果合并回分支](../decisions/20261123-merge_back_on_delivery.md) 和 [ADR：合并不下去时由负责人处理](../decisions/20261128-lead_handles_merge_back.md)。

<a id="workdir_worktree"></a>
### Git 仓库上的 worktree

- **Git 仓库（有提交）**：每个 Run 在自己的 worktree 中运行（`janus_model::worktrees`），位置是 `<Janus home>/work/goals/<run>`，从创建时的 `HEAD` 开始、处于 detached HEAD、用 `git worktree lock` 锁住。Run 的负责人和所有子任务共用这个 worktree，改动彼此立即可见；同一个仓库上的其他 Run 和用户自己的目录都不受影响。`runs.workdir` 是 worktree 的路径（规范化后的真实路径，和 Agent 自己的工具报告的路径一致），`runs.snapshot.worktree.repo` 是原仓库，`runs.snapshot.worktree.branch` 是创建时检出的分支（处于 detached HEAD 时为 `null`）。
- **worktree 里有什么**：仓库跟踪的文件，加上原仓库根目录 `.worktreeinclude`（`.gitignore` 语法，用户自己维护）列出、并且被忽略的文件，创建时复制过去（跳过符号链接，不覆盖已有文件；文件名不限于 ASCII），复制了哪些记在 `run.created` 的 `data.worktree.included`。用户目录里没提交的改动默认不带过去，创建前提醒，用户可以选择带上（[开始之前](../interfaces/20261206-http_api_runs.md#start_draft)，`carry`）：Janus 用 `git stash create` 把跟踪文件的改动做成一个提交（不改用户的文件）在 worktree 里应用，再复制没纳入版本、没被忽略的新文件（只复制普通文件），带上了哪些记在 `run.created` 的 `data.worktree.carried`（`worktrees::carry`）。交付时用户目录里同样的改动和结果合并是干净的，合并后这些文件就是结果。依赖、构建产物等不复制，负责人说明和子任务提示告诉 Agent 按项目自己的方式在 worktree 里准备环境、改了依赖就重新安装。
- **项目的文件夹是仓库中的一个目录**（例如 `apps/client`）：worktree 仍是整个仓库的，会话从 worktree 里对应的目录开始（`runs.workdir` 是这个目录，worktree 的根是 `<Janus home>/work/goals/<run>`），所以项目文件夹里的相对路径在任务中指向同一个文件。合并、删除和重建都按整个 worktree 进行。
- **依次写入**：`git worktree add` 会读同一仓库所有 worktree 的元数据，另一个正在建的还没写完时会失败；两个任务同时合并进同一个分支会争它的提交。所以 Janus 里对 worktree 和原仓库的写操作（新建、重建、合并、移除、修复）都依次进行（`WorktreeWrites`）。
- **创建失败不留东西**：`git worktree add` 之后加锁或复制 `.worktreeinclude` 的文件失败时，worktree 当场收回；worktree 建好之后，资源包或图片保存失败时，这次的 worktree 和 `data/goals/<run>/` 目录一并收回，不留下没有记录的 worktree。用户另一个检出这个分支的 worktree 目录被手动删掉（没有 prune）时，Janus 当作分支没有检出，只移动分支。

<a id="workdir_merge"></a>
### 交付时合并回分支

- **合并目标**：结果回到创建时检出的分支，用户可以在交付之前改成新分支，或者改回来（`mergeTarget` 操作，`Runs::set_merge_target`，从下一次合并起生效）。新分支默认是任务自己的 `janus/<run>`，也可以另起名字：名字要 git 接受，不能和已有的分支重名（只有大小写不同也算），也不能和已有的分支互为目录（有 `a` 时建不了 `a/b`），见 `worktrees::check_new_branch`；用户已有的其他分支不能选。起好的名字到交付时已经被别人建出来的，不合并（`merge.state` 为 `blocked`），那个分支不动。负责人说明里的去向和推送规则按当前的合并目标写；负责人的会话开着时 Janus 告诉它，它在交付之后闲着时不为这件事开一轮，随用户的下一条消息一起读到（`Sessions::leave_note`）；创建时处于 detached HEAD 的 Run 回到新分支 `janus/<run>`，不移动用户的 HEAD；原来的分支被删除时改放到 `janus/<run>`，记一条 `run.merge_target`，之后都合并到那里（`Runs::merge_target`）。读不出用户选过的合并目标时这次不合并，报错，不按默认分支合并。新分支在第一次有改动可带回时建在结果上，没有改动时不建。每个分支各自记上次合并到的提交（`run.merged` 和 `run.accepted` 的 `data.branch`、`data.result`），合并到它时从那里开始。
- **交付时合并回分支**：Run 每次交付（`deliver`，以及交付之后对话里的一轮又改了文件或做了提交时的再次交付），Janus 都把结果带回合并目标（`Runs::bring_at_delivery` → `Runs::merge_at_delivery` → `worktrees::accept`），用户的目录里随即能看到，和不用 worktree 时一样；验收只表示用户认可、结束这次交付，不再是代码回到分支的时机。见 [ADR：交付时把结果合并回分支](../decisions/20261123-merge_back_on_delivery.md)。
- **先放到新分支**：交付了、结果却不在任何分支上（`merge.state` 为 `held`、`conflict` 或 `blocked`）时，用户可以不验收、也不让负责人再做，先把结果放到新分支：`mergeTarget` 带 `now: true`（`Runs::put_on_branch`）。Janus 在 worktree 里提交剩下的改动，把分支建在结果上，记一条 `run.merged`（`actor` 为 `user`），合并目标同时改成这个分支，之后的交付也放到那里。这次交付仍等用户验收，没完成的照样列着，只是不再算「没进分支」：视图、收件箱、列表、值班和整理读到的都是放到新分支之后的说明（`RecordsDb::last_delivery`、`put_by_person`），里面写着分支名和查看它的命令。之后把合并目标改回原来的分支，那边没有的改动仍按没合并算。用户的分支、目录和检出都不动。名字不合法、重名、是任务开始时的分支、分支正检出在某个目录里、不是 Git 仓库、还没交付、负责人这一轮没结束、worktree 里有没做完的 git 操作、没有新的改动时，都拒绝并写明原因，不记任何事件，也不交给负责人。见 [ADR：结果没进分支时，用户可以先放到新分支](../decisions/20261222-put_result_on_new_branch.md)。
- **有没完成的事时先不合并**：上次合并到现在的合并目标（`run.merged`）或用户验收（`run.accepted`）之后工作过的子任务（从那之后有派出、开始或改变状态的事件，和一轮的认法相同），按看板上的现状，用交付变琥珀色的同一条规则（`Unfinished`：失败、没执行的子任务，和还没解决的[问题](20261031-run_lifecycle.md#issues)，写明不改的也算；负责人取消的子任务不算，用户验收过的问题不算）还有没完成的，且 worktree 相对上次合并有新东西时，交付照常进行，但不合并（`Runs::unfinished_to_bring`），结果留在 worktree：`run.delivered` 的 `merge.state` 是 `held`，`merge.note` 写明没完成的数目、没放进哪个分支，以及验收、让负责人接着做、删除任务三条路。看的是上次合并之后而不只是这一轮，所以之后再次交付的一轮（负责人改了文件，那一轮可能一个子任务都没有）也不会把先前留下的改动悄悄合并；只是问问、副本里的改动还是那次交付列出的整个任务的 diff 时不再次交付，那次交付照旧等验收（`Runs::held_as_delivered`）。交付前提醒负责人的核对也看上次合并之后，先前交付留下的失败一并列出，并告诉它结果不会放进用户的分支（`tell_undone`），交付报告不会写成已经合并；返工成功、问题解决、负责人取消并写明理由之后，下一次交付照常合并。「挑错的和做的是同一种 Agent」这类轻提醒不影响合并。用户验收时合并，见下面的[验收](#workdir_accept)。见 [ADR：交付里有没完成的事时，结果等用户验收再放进分支](../decisions/20261217-hold_unfinished_off_branch.md)。合并的做法：Janus 在 worktree 里提交剩下的全部改动（提交说明是目标的第一行；Agent 按用户要求自己做的提交排在它前面，一起带回，见 [ADR：用户要求时 Agent 提交、推送和部署](../decisions/20261123-commit_push_on_request.md)），分支没动过时直接快进；有了新提交时先在 worktree 里把分支还没有的提交（任务开始或上次合并之后的）变基到最新的分支上再快进，历史是线性的。worktree 在这期间已经并入的分支提交（负责人解决冲突时变基过，或推送前变基到了最新的分支）不再重放。分支必须仍在任务开始时（或上次合并带到）的提交上，或者从那里往前走了；被回退、强推或重新建过时，只有在任务之后的提交已经接到分支现在的提交上（结果不再建立在被丢掉的提交上）时才快进，不会把用户删掉的历史带回来。分支检出在用户的目录（或用户的其他 worktree）时在那里 `git merge --ff-only`，文件随之更新，和任务无关的未提交改动保留；用户未提交的改动碰到任务也改了的文件时，先在内存里试算三方合并，干净就暂存（登记在 stash 列表里）、快进、再放回，暂存区原样保留，冲突才停下（`worktrees::set_aside`）；快进没成也照样放回，放不回时改动留在 stash 列表里，合并记录、交付摘要和验收的说明写明在哪个目录、用哪条 `git stash apply` 取回（`worktrees::SetAside`，见 [ADR：合并时保留用户未提交的改动](../decisions/20261128-merge_over_uncommitted_changes.md)）；任务新建的文件在用户目录里有内容完全相同的同名文件时不算挡路；没有检出时只移动分支。带回了提交时记一条 `run.merged`（`actor` 为 `janus`），之后的合并从它的 `data.result` 开始；交付摘要写明合并到了哪个提交、没有新的改动，或没能合并的原因。
- **整个 Run 的 diff**（`run_changes`）：比较的起点是上次合并带到的提交（没有时是任务开始的提交），并跳过 worktree 并入的分支提交（`worktrees::fork_point`），所以它就是下一次交付要带回的改动；负责人每一轮结束时保存，没有新的改动时交付里不再列出它。

<a id="workdir_handback"></a>
### 合并不下去时交给负责人

- **合并不下去时交给负责人**：要判断的停止点（`worktrees::Stop`）一律交给负责人（`hand_merge_to_lead`，见 [ADR：合并不下去时由负责人处理](../decisions/20261128-lead_handles_merge_back.md)），用户的目录和分支不动，照常交付：变基冲突（Janus 先中止变基）、worktree 里有没做完的变基、合并、拣选、还原或还有冲突的文件（Janus 什么都不提交）、分支被改写、worktree 的历史被改写、用户目录里未提交的改动和任务的改动冲突、任务新建的文件在用户目录里已经有一个内容不同、没纳入版本管理的同名文件（包括被忽略的，例如 `.env`；git 快进时会悄悄覆盖被忽略的文件，所以 Janus 先查）。Janus 记一条 `run.merge_handed_back`（`data.stop` 是停止点的 `Stop::key`），再给负责人发一条消息（`merge_handback`），写明发生了什么、在 worktree 里运行的确切命令（`git rebase <分支现在的提交>`，分支被改写时 `git rebase --onto <分支现在的提交> <上次合并到的提交>`），用户自己的东西和意图不明的选择用 `ask_user` 问用户；负责人只读用户的目录，不在那里运行会改东西的 git。之后负责人的每一轮结束都再次交付、再合并一次，直到合并成功；交给它的停止点从事件推出（`merge_stop`：最后一条 `run.merge_handed_back` 之后没有合并成功（`run.merged`、带回结果的 `run.accepted`）或没有新改动的交付），停放或重启之后仍然记得；这一轮结束时仍是同一个停止点（`Stop::key`），就不再重复交给它，交付说明请用户在对话里告诉负责人怎么做，或点验收再交一次。worktree 或仓库不在了、git 出错这类谁都处理不了的，交付说明写明原因（`merge.state` 为 `blocked`）。Janus 的所有 Git 写操作都带 `-c core.hooksPath=/dev/null`，不运行仓库的钩子。worktree 始终 detached。

<a id="workdir_merge_asked"></a>
### 用户要求后合并

结果没进分支（有没解决的问题，或之前没合并成）时，用户在任务的对话里要求了才合并。读懂用户那句话的是负责人，动用户仓库的只有 Janus：负责人调用 `merge`（`Runs::board_merge`），自己不在用户的仓库里运行 git。见 [ADR：去掉验收，用户在对话里要求了才合并](../decisions/20261222-merge_when_asked.md)。

- **依据**：`message` 指明用户的哪一句话，是用户发给负责人的消息的编号，或用户回答的那个提问的编号。Janus 核对它是用户本人在这个任务的对话里说的、在最近一次交付之后、没有撤回。管家转告的（`data.by` 为 `steward`）、页面上的评论和表单（`page`）、值班、Janus 和其他 Agent 的都不算。不符合时拒绝，写明原因，列出交付之后用户说过的话和编号。Janus 不判断那句话是不是要求合并，见[安全边界](../operations/20261031-security.md#merge_on_request)。
- **编号从哪来**：结果没进分支时，用户的每条消息（和对提问的回答）送到负责人时，末尾附一句「明确要求合并时才用 merge」和它的编号（`messages::goes_by`）；应用里看到的仍是用户的原话。
- **合并到哪里**：不带 `branch` 时放进这次交付说明里写的分支（当前的合并目标）；那里已经有这个结果的，合并回任务开始时的分支。带 `branch` 时放到这个新分支，之后的交付也放到那里：名字由用户说，规则和[选合并目标](#workdir_merge)一样，分支正检出在某个目录里时拒绝，用户的分支、目录和检出都不动。
- **当场合并**：成果和交付时一样，就按交付时的做法合并，记一条 `run.merged`（`actor` 为 `lead`），带依据的编号和原话（`data.asked`）和当时没解决的问题（`data.acceptedIssues`）。这次交付从此写着结果在哪里（`RecordsDb::last_delivery`、`merge::follow_up`），不再算有没完成的事。
- **等下一次交付再合并**：负责人在交付之后又改过成果（还没人挑过错），或合并停在要判断的地方时，记一条 `run.merge_asked`。停在要判断的地方时，处理的办法就是工具的返回，和[交给负责人](#workdir_handback)的内容相同。这一轮结束后再次交付，按用户的要求合并，`run.merged` 和这次交付带着同一个依据；之后新发现的问题没解决时，仍然先不合并。
- **问题**：用户要求合并时列着的问题标为用户已接受，不再挡住后面的合并。
- **推送**：用户说了才推，先合并再推，工具的返回写明怎样推。

<a id="workdir_accept"></a>
### 验收

- **验收**：用户核对交付后验收（`run.accepted`）。交付时已经合并的，验收不再提交，说明写明结果已在哪个提交；交付时没能合并的，或因为有没完成的事先没合并的（`held`），验收时按上面的做法再合并（停止点同样交给负责人，`run.merge_handed_back` 的 `data.at` 为 `acceptance`；负责人处理完再次交付时照常合并，不再因为有没完成的事先不合并，用户已经验收过）。负责人的对话还开着时 worktree 保留，继续对话就接着在里面改，这一轮结束时再次交付并合并；没有会话在用时（例如服务重启后验收）验收后移除，移除失败只记日志（结果已经带回）。服务启动时（`recover`）移除已验收 Run 留下的 worktree，并修复 git 读不了的 worktree（Janus home 移动时没修好的，`worktrees::heal`）；已验收 Run 的 worktree 里有上次合并之后的改动或提交（验收后的一轮被重启打断）时不移除，Run 再次交付并合并（`redeliver_after_restart`；停下时等用户验收再交给负责人）。之后继续这个 Run 时，`resume_run` 从最后一次合并的结果所在的提交（`run.merged` 或 `run.accepted` 的 `data.result`；分支早已包含结果、这次没带回提交时也是它；没有就从基线）重建 worktree（`worktrees::ensure`）。worktree 目录被外部删掉时，重建先清掉仓库里那一条（加了锁的）残留记录再建，只动这一条，不 `prune` 整个仓库，用户自己的其他 worktree 记录不受影响。
- **合并的前提**：worktree 必须还在。它被外部删除时不合并，验收失败，Run 保持 `delivered`，提示到 `data/deleted-runs/` 找补丁；不会当作「没有改动」验收通过。

<a id="workdir_versions"></a>
### 每轮挑错前的版本

返工可能越改越坏。Run 在 worktree 里工作时，Janus 在每一轮挑错开始前把 worktree 里现在的文件存成一个版本（`worktrees::keep_version`），后面改坏了能拿它比较和取回。

- **存在哪**：用户仓库里的一个 Git 提交，由引用 `refs/janus/<run>/<挑错的子任务>` 指着，例如 `refs/janus/<run>/C1`。引用写进 `critique.opened` 的 `data.version`。
- **不影响什么**：worktree 的文件和索引、用户的检出、所有分支都不变，普通的 `git push` 也不会推送它。`git log --all` 会显示它，`git push --mirror` 会推送它。
- **有什么**：没被忽略的全部文件，新文件也在内；被忽略的（例如复制进来的 `.env`）不进版本。
- **谁用**：连续两轮没有减少时，Janus 告诉负责人有哪些版本；负责人用 `board` 看挑错的子任务时也看得到。取不取回由负责人决定，Janus 不自动退回。
- **做不到时不说有**：直接在用户文件夹里工作的 Run 不留版本；存不下来时只记日志，挑错照常进行。这两种情况事件里没有 `version`，给负责人的提示里也不提。

引用随 [Run 删除](#workdir_delete)，之后这些对象由 Git 自己的垃圾回收清理。边界见[安全边界](../operations/20261031-security.md)。

<a id="workdir_delete"></a>
### 删除 Run

- **删除 Run**：删掉[每轮挑错前的版本](#workdir_versions)，移除 worktree，分支上还没有的改动先存成补丁 `<Janus home>/data/deleted-runs/<run>.patch`：从上次合并回去的结果（没合并过时从 Run 开始的提交）到 worktree 的全部差异，worktree 里已经提交、还没合并回去的提交（例如交付被扣在副本里时负责人按要求做的提交）也在内，删除后它们没有引用指向，只能从补丁找回；补丁不含被忽略的文件（例如复制进来的 `.env`），以免凭据进补丁。暂存、读出改动、写补丁或移除 worktree 任何一步失败时，worktree 和 Run 都保留，删除返回失败原因，排除后再删一次（`worktrees::remove`）。原仓库被移动或删除、git 读不了这个 worktree 时，整个目录原样移到 `data/deleted-runs/<run>/`，Run 照样能删；这样的 Run 也不能再从中断处继续（重建 worktree 时说明仓库不在了）。停止的 Run 保留 worktree，可以查看，但不能从中断处继续；失败和中断的 Run 保留 worktree，可以从中断处继续。

<a id="workdir_commit"></a>
### 提交、推送和权限

- **提交和推送**：用户要求提交时，负责人可以在 worktree 里自己提交，也可以留给交付时由 Janus 提交；Agent 的沙箱不让它写 worktree 的 Git 数据时（例如 Codex 的 `workspace-write`，它把 linked worktree 的 gitdir 设为只读）只能是后者。用户要求推送或发布时，负责人先在 worktree 里 `git rebase <分支>` 把工作放到最新的分支上（冲突在这里解决，再跑检查），再推 `HEAD`；交付时用户的分支快进到同一个提交，本地和远端一致。负责人不在用户的仓库目录里运行 git，也不在 worktree 里切换分支。
- 一个子任务能否修改文件，完全由它的 Agent 权限模式决定，见 [Agent、数字员工、项目与团队](20261031-agents_and_employees.md#permission_modes)。负责人和协作者只在用户要求时提交、推送或部署；没有要求时改动保持未提交，交付时由 Janus 提交并合并回源分支。Janus 自己从不推送。Janus 只隔离文件，端口、本机数据库这类共享资源由项目自己避免冲突。
