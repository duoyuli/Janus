# ADR：新建任务时可以带上未提交的改动

- 状态：已采纳（accepted），记录于 2026-11-28。
- 修订：[ADR：Git 仓库上的每个任务在自己的 worktree 中运行](20261119-run_worktrees.md) 中「用户目录里没提交的改动不带过去」：默认仍不带，用户可以选择带上。
- 相关文档：[Run 生命周期](../domains/20261031-run_lifecycle.md#workspace_model)、[创建前的提醒](../interfaces/20261206-http_api_runs.md#run_preflight)、[ADR：合并时保留用户未提交的改动](20261128-merge_over_uncommitted_changes.md)、[安全边界](../operations/20261031-security.md#workspace_access)。

## 背景

任务的 worktree 从用户的 `HEAD` 开始，用户目录里还没提交的改动不在里面，创建前只提醒一句「这些改动不会带进任务」。用户正在改的东西常常就是要交给任务接着做的，提醒之后只能先自己提交再建任务，或者让任务在没有这些改动的代码上干活。2026-11-28 用户要求建任务时如果本地有未提交的改动要提醒，并尽量减少人的参与。

## 决策

1. **问一次，两个选项**：工作区有未提交的改动时，创建前的提醒返回这些文件（`uncommitted`），应用问「带上还没提交的改动吗？」：「带上这些改动」、「不带，从最近的提交开始」，或取消。默认按钮是带上。
2. **带上时不动用户的目录**：Janus 用 `git stash create` 把跟踪文件的改动做成一个提交（不改文件，也不登记进 stash 列表），在 worktree 里 `git stash apply`；没纳入版本、没被忽略的新文件逐个复制（只复制普通文件）。带上了哪些记在 `run.created` 的 `data.worktree.carried`。
3. **合并回去时自然对上**：这些改动随交付进入任务的提交。用户目录里还是同样的改动，按 [ADR：合并时保留用户未提交的改动](20261128-merge_over_uncommitted_changes.md) 试算三方合并是干净的（两边改得一样），合并后用户目录里的这些文件就是结果，不再有未提交的改动；用户在任务期间又改了的部分照样保留。

## 取舍

- **问，而不是默认带上**：带上意味着这些改动会跟着任务的结果提交进分支，是不是要这样只有用户知道；问一次的成本很低。默认按钮是带上，因为用户正在改的通常就是要任务接着做的。
- **用 `stash create`，而不是复制整个目录**：只取 Git 认识的改动，被忽略的文件（依赖、构建产物、`.env`）仍按 `.worktreeinclude` 决定，不把用户目录里的大文件和凭据都复制进来。

## 后果

- `POST /api/runs` 多一个可选的 `carry`；`GET /api/runs/preflight` 多一个 `uncommitted`，提醒文字按应用的语言写。
- Mac 应用和 Web 客户端问法相同：Mac 用 `choose`（NSAlert 三个按钮），Web 的确认框多一个 `other` 按钮（`lib/confirm.ts` 的 `choose`）。
