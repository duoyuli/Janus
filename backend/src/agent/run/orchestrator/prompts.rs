//! What sessions are told and what they answer: employee instructions, the subtask prompt, and the
//! result it hands in.

use super::*;
use crate::base::lang::{Lang, tr};

/// The person's standing rules for this member: the agent's custom prompt, then the employee's instructions.
/// Skills and MCP are not here: they reach the agent through its own mechanisms.
pub(crate) fn standing_instructions(m: &Member, lang: Lang) -> String {
    let mut parts = vec![];
    if !m.prompt.trim().is_empty() {
        let from = if m.agent_name.is_empty() { m.kind.as_str() } else { &m.agent_name };
        let prompt = m.prompt.trim();
        parts.push(tr!(lang, "Agent 设置（{from}）：\n{prompt}", "Agent settings ({from}):\n{prompt}"));
    }
    if !m.employee_prompt.trim().is_empty() {
        let (name, prompt) = (&m.name, m.employee_prompt.trim());
        parts.push(tr!(lang, "数字员工的指令（{name}）：\n{prompt}", "Employee instructions ({name}):\n{prompt}"));
    }
    if parts.is_empty() {
        return String::new();
    }
    let parts = parts.join("\n\n");
    tr!(
        lang,
        "以下是用户的长期要求，整个会话都有效。\n\n{parts}",
        "The following standing instructions from the user apply throughout the session.\n\n{parts}"
    )
}

/// Codex takes developer instructions, and its thread's approval and sandbox settings, only from
/// its config: merge `settings` into the one this runtime process starts with. Janus starts a
/// process per session, so each member gets its own.
fn with_codex_config(
    mut spec: crate::agent::acp::client::AgentSpec,
    settings: &[(&str, Value)],
) -> crate::agent::acp::client::AgentSpec {
    if settings.is_empty() {
        return spec;
    }
    let i = spec.env.iter().position(|(k, _)| k == "CODEX_CONFIG");
    let mut cfg: Value =
        i.and_then(|i| serde_json::from_str(&spec.env[i].1).ok()).filter(Value::is_object).unwrap_or_else(|| json!({}));
    for (k, v) in settings {
        cfg[*k] = v.clone();
    }
    let v = cfg.to_string();
    match i {
        Some(i) => spec.env[i].1 = v,
        None => spec.env.push(("CODEX_CONFIG".into(), v)),
    }
    spec
}

/// What a collaborator's session is told about its subtask: the subtask and its acceptance criteria
/// first, then where it sits (the goal, the working directory, the shared context), upstream
/// results, peers and the last failure. How to work with Janus is in the system layer
/// (`collaborator_rules`).
pub(crate) fn subtask_prompt(
    run: &Run,
    def: &SubtaskDef,
    collaboration: &str,
    upstream: &[String],
    peers: &[String],
    last_error: Option<&str>,
) -> String {
    let lang = run.hub.lang;
    let (goal, id, title, description) = (&run.goal, &def.id, &def.title, &def.description);
    let accept = criteria(&def.accept);
    let workdir = run.hub.workdir.display();
    let note = workdir_note(run, def.verifies.is_some());
    let shared_context = shared_context_section(&run.shared_context, Wins::Subtask, lang);
    let mut p = tr!(
        lang,
        "你的子任务 {id}：{title}
描述：{description}

验收标准：
{accept}{collaboration}

总目标：{goal}
工作目录：{workdir}{note}{shared_context}",
        "Your subtask {id}: {title}
Description: {description}

Acceptance criteria:
{accept}{collaboration}

Overall goal: {goal}
Working directory: {workdir}{note}{shared_context}"
    );
    if !upstream.is_empty() {
        let lines = upstream.join("\n");
        p.push_str(&tr!(
            lang,
            "\n\n上游子任务的结果（摘要）：\n{lines}",
            "\n\nResults of upstream subtasks (summaries):\n{lines}"
        ));
    }
    if !peers.is_empty() {
        let lines = peers.join("\n");
        p.push_str(&tr!(
            lang,
            "\n\n现在同时在这个目录里工作的其他子任务（改它们可能也在改的文件前，先读最新内容）：\n{lines}",
            "\n\nOther subtasks working in this directory now (read the latest content before you change a file they may also be changing):\n{lines}"
        ));
    }
    if let Some(err) = last_error {
        p.push_str(&last_failure(err, lang));
    }
    p
}

/// Acceptance criteria, one per line.
fn criteria(accept: &[String]) -> String {
    accept.iter().map(|a| format!("- {a}")).collect::<Vec<_>>().join("\n")
}

/// Why the last attempt failed, for the next one.
fn last_failure(err: &str, lang: Lang) -> String {
    let err = err.trim_end_matches(['。', '.']);
    tr!(lang, "\n\n上一次尝试失败：{err}。", "\n\nThe last attempt failed: {err}.")
}

/// Where the run's result goes (`target`, `App::merge_target`), for the lead: the user's branch,
/// or the run's own new one.
fn result_home(w: &WorktreeOf, target: &str, lang: Lang) -> String {
    match (w.branch.as_deref() == Some(target), lang) {
        (true, Lang::Zh) => format!("用户的 {target} 分支"),
        (true, Lang::En) => format!("the user's branch {target}"),
        (false, Lang::Zh) => format!("新分支 {target}"),
        (false, Lang::En) => format!("the new branch {target}"),
    }
}

/// How the lead pushes when the user asks: onto the latest of the user's branch, or, for the run's
/// own new branch (which may not exist yet), straight to it.
fn push_rule(w: &WorktreeOf, target: &str, lang: Lang) -> String {
    if w.branch.as_deref() == Some(target) {
        tr!(
            lang,
            "先 git rebase {target}（有冲突就解决并重新检查），再 git push origin HEAD:{target}",
            "first git rebase {target} (resolving any conflict and checking again), then git push origin HEAD:{target}"
        )
    } else {
        format!("git push origin HEAD:{target}")
    }
}

/// What the lead is told when the person sends the result somewhere else from the next merge-back
/// on (`App::set_merge_target`).
pub(super) fn merge_target_note(w: &WorktreeOf, target: &str, lang: Lang) -> String {
    let (home, push) = (result_home(w, target, lang), push_rule(w, target, lang));
    tr!(
        lang,
        "[Janus] 用户改了这个任务结果的去向：从下一次交付起，Janus 把结果合并到{home}。用户要求推送时，{push}。",
        "[Janus] The user changed where this run's result goes: from the next delivery on, Janus merges it into {home}. When the user asks to push, {push}."
    )
}

/// What the lead is told about the run's working directory, after its path: a worktree is the
/// run's own checkout, which delivery brings back to the user's branch.
// @project-doc docs/domains/20261206-run_workdir.md#workdir_model
pub(crate) fn workdir_collaboration(run: &Run, target: &str) -> String {
    let lang = run.hub.lang;
    match &run.worktree {
        Some(w) => {
            let (repo, home) = (w.repo.display(), result_home(w, target, lang));
            tr!(
                lang,
                "这是为这个任务单独建的 Git worktree，处于 detached HEAD；依赖和构建输出不在这里，运行前按项目的方式准备。交付时 Janus 把结果提交并合并回{home}。不要切换分支，也不要在用户的仓库目录 {repo} 里运行 git。",
                "It is a Git worktree made for this run alone, on a detached HEAD; dependencies and build outputs are not in it, so prepare them the way the project does before running anything. On delivery, Janus commits the result and merges it back into {home}. Do not check out a branch here, and do not run git in the user's repository at {repo}."
            )
        }
        None if run.git => lang.pick("这是一个 Git 仓库。", "It is a Git repository.").into(),
        None => lang.pick("这个目录不在 Git 仓库中。", "It is not in a Git repository.").into(),
    }
}

/// When the lead commits, pushes, deploys or releases: only as far as the user asked. In a
/// worktree, a commit or merge the user asks for is what delivery does, and a push goes out from
/// the latest branch.
pub(crate) fn commit_rule(run: &Run, target: &str) -> String {
    let lang = run.hub.lang;
    let rule = lang.pick(
        "只有用户要求时（在目标里、回答里或之后的消息里）才 commit、push、部署或发布，并且只做到要求的程度：要求提交不等于要求推送。照做时不再询问；子任务要做其中一件时，写进它的说明。",
        "Commit, push, deploy, or release only when the user asks (in the goal, an answer, or a later message), and only as far as asked: a request to commit is not one to push. Carry it out without asking again; when a subtask is to do one of them, say so in its instructions.",
    );
    let Some(w) = &run.worktree else { return rule.into() };
    let (home, push) = (result_home(w, target, lang), push_rule(w, target, lang));
    match lang {
        Lang::Zh => format!("{rule}要求提交或合并时，做完并交付即可，交付会把结果合并到{home}；要求推送时，{push}。"),
        Lang::En => format!(
            "{rule} When asked to commit or merge, finish and deliver: delivery merges the result into {home}. When asked to push, {push}."
        ),
    }
}

/// What a collaborator is told about the working directory, after its path in the subtask prompt. A
/// verifier changes nothing, so it hears only what is and is not in the worktree.
fn workdir_note(run: &Run, verifier: bool) -> String {
    if run.worktree.is_none() {
        return String::new();
    }
    let note = match (verifier, run.hub.lang) {
        (true, Lang::Zh) => "（为这个任务单独建的 Git worktree：依赖和构建输出不在这里，需要时按项目的方式准备。）",
        (true, Lang::En) => {
            " (a Git worktree made for this run: dependencies and build outputs are not here, so prepare them the way the project does when you need them.)"
        }
        (false, Lang::Zh) => {
            "（为这个任务单独建的 Git worktree，处于 detached HEAD：依赖和构建输出不在这里，需要时按项目的方式准备。说明没要求提交时不要提交，交付时由 Janus 统一提交；不要切换分支，也不要在用户的仓库目录里运行 git。）"
        }
        (false, Lang::En) => {
            " (a Git worktree made for this run, on a detached HEAD: dependencies and build outputs are not here, so prepare them the way the project does when you need them. Unless your instructions ask you to commit, do not: Janus commits on delivery. Do not check out a branch, and do not run git in the user's repository.)"
        }
    };
    note.into()
}

/// What a verification brought back, for the attempt that acts on it.
pub(crate) enum Review {
    /// The findings the lead's retry hands over (`from`), described like an upstream result.
    Findings(String),
    /// A verification checking its reworked target again: its own last verdict, the target's new
    /// result, and the target's diff outputs, newest first.
    Recheck { own: String, target: String, diffs: Vec<String> },
}

impl Review {
    fn section(&self, lang: Lang) -> String {
        match self {
            Review::Findings(line) => tr!(
                lang,
                "\n\n独立验证的意见（负责人要你据此返工）：\n{line}",
                "\n\nFindings of the independent verification (the lead wants you to rework on them):\n{line}"
            ),
            Review::Recheck { own, target, diffs } => {
                let mut p = tr!(
                    lang,
                    "\n\n这是一次复审：你验证过的子任务已经返工。\n你上一轮的判定：{own}\n它这次的结果：\n{target}",
                    "\n\nThis is a recheck: the subtask you verified has been reworked.\nYour verdict last round: {own}\nIts result this time:\n{target}"
                );
                match diffs.as_slice() {
                    [now, before, ..] => p.push_str(&tr!(
                        lang,
                        "\n现在的 diff：{now}\n你上一轮核对的 diff：{before}（两者的差别就是这次返工的改动）",
                        "\nThe diff now: {now}\nThe diff you checked last round: {before} (the difference is what the rework changed)"
                    )),
                    [now] => p.push_str(&tr!(lang, "\n现在的 diff：{now}", "\nThe diff now: {now}")),
                    [] => {}
                }
                p.push_str(lang.pick(
                    "\n没有受返工影响的验收标准可以沿用上一轮的证据，写明「沿用上一轮」。",
                    "\nCriteria the rework did not touch may keep last round's evidence, marked \"as last round\".",
                ));
                p
            }
        }
    }
}

/// A verification's own last verdict in a few lines: the judgment, the summary, and the criteria
/// it did not pass with their evidence.
pub(crate) fn previous_verdict(result: Option<&SubtaskResult>, lang: Lang) -> String {
    let Some(r) = result else {
        return lang.pick("没有记录", "none on record").into();
    };
    let summary = clip(&r.summary, INLINE_SUMMARY);
    let mut p = match (r.verdict, lang) {
        (Some(vd), Lang::Zh) => format!("{}（{}）：{summary}", vd.label(), vd.as_str()),
        (Some(vd), Lang::En) => format!("{}: {summary}", vd.as_str()),
        (None, _) => summary,
    };
    for c in r.checks.iter().filter(|c| !c.passed) {
        let (criterion, evidence) = (clip(&c.criterion, INLINE_ITEM), clip(&c.evidence, INLINE_SUMMARY));
        p.push_str(&tr!(lang, "\n  未通过：{criterion}：{evidence}", "\n  Not met: {criterion}: {evidence}"));
    }
    p
}

/// What a reopened subtask's attempt is told on top of its subtask when it starts in a new session:
/// the findings or its last verdict, and the lead's note.
pub(crate) fn reopen_section(reopen: &Reopen, review: Option<&Review>, lang: Lang) -> String {
    let mut p = review.map(|r| r.section(lang)).unwrap_or_default();
    if let Reopen::Retry { note: Some(note), .. } = reopen {
        p.push_str(&tr!(lang, "\n\n负责人的说明：{note}", "\n\nThe lead's note: {note}"));
    }
    p
}

/// The prompt for an attempt back in the subtask's own session. The session holds the subtask and the
/// work so far, so only what is new goes in: the findings, the lead's note, a revised subtask, the
/// last failure, and the criteria to report against.
pub(crate) fn continued_prompt(
    def: &SubtaskDef,
    n: i64,
    reopen: &Reopen,
    review: Option<&Review>,
    last_error: Option<&str>,
    notes: &str,
    lang: Lang,
) -> String {
    let id = &def.id;
    let mut p = match reopen {
        Reopen::Retry { .. } => tr!(
            lang,
            "负责人让你在原来的会话中接着做子任务 {id}（第 {n} 次尝试），之前的上下文和读过的文件都还在。",
            "The lead wants you to go on with subtask {id} in your original session (attempt {n}); the earlier context and the files you read are still here."
        ),
        Reopen::Reverify { target } => tr!(
            lang,
            "{target} 已经返工。请在原来的会话中重新验证（子任务 {id}，第 {n} 次尝试），之前的上下文和读过的文件都还在。仍然不要修改任何文件。",
            "{target} has been reworked. Verify it again in your original session (subtask {id}, attempt {n}); the earlier context and the files you read are still here. Still do not change any file."
        ),
    };
    p.push_str(&reopen_section(reopen, review, lang));
    if let Reopen::Retry { revised: true, .. } = reopen {
        let description = &def.description;
        p.push_str(&tr!(
            lang,
            "\n\n子任务描述已更新，以这一版为准：\n{description}",
            "\n\nThe subtask's description was revised; this version holds:\n{description}"
        ));
    }
    if let Some(err) = last_error {
        p.push_str(&last_failure(err, lang));
    }
    let accept = criteria(&def.accept);
    p.push_str(&tr!(lang, "\n\n验收标准：\n{accept}", "\n\nAcceptance criteria:\n{accept}"));
    if let (Reopen::Retry { .. }, Some(_)) = (reopen, review) {
        p.push_str(lang.pick(
            "\n\n不同意的意见、或和任务范围冲突的意见，在对应的 check 写 passed: false 和理由，或请负责人决定。",
            "\n\nFor a finding you disagree with, or one that conflicts with the subtask's scope, set passed: false on that check with your reason, or ask the lead to decide.",
        ));
    }
    p.push_str(notes);
    p
}

/// How a collaborator works with Janus, for the whole session: reporting against the criteria,
/// the working directory, questions and handing in. It goes in the system layer (every agent has
/// one, `InstructionChannel`). The board's tools explain themselves.
/// Like the lead's collaboration text, it is listed in `employees/recruiter.md`.
// @project-doc docs/domains/20261031-goal_mode.md#collaborator_rules
pub(crate) fn collaborator_rules(lang: Lang) -> String {
    lang.pick(
        "你是 Janus 团队的协作者，完成负责人交给你的子任务，按下面的约定回报。

工作方式：
- 直接在工作目录里工作，改动对其他成员立即可见；不要改工作目录之外的文件。Janus 会拿你的结果和你实际改过的文件对账。
- 只在子任务描述要求时 commit、push 或部署，并且只做到要求的程度。

需要决定时：遇到超出你权限的决定，向负责人提问，然后结束这一轮；回答会作为下一条消息送来。

完成时：交结果，按验收标准的顺序逐条回报是否达到和证据。没达到的写明原因；标准本身不合理或在这里无法核实时，向负责人提问请它修改。交上以后结束这一轮，子任务才算交了。",
        "You are a collaborator on the Janus team: do the subtask the lead gives you and report as below.

How you work:
- Work directly in the working directory; your changes are visible to other members at once. Do not change files outside it. Janus checks your result against the files you actually changed.
- Commit, push, or deploy only when your subtask's description asks for it, and only as far as it asks.

When you need a decision: If a decision is beyond your authority, ask the lead and end your turn; the answer comes as your next message.

When you finish: Hand in your result, reporting each acceptance criterion in order with whether it is met and the evidence. Say why an unmet one is not met; if a criterion is unreasonable or cannot be checked here, ask the lead to revise it. Once it is taken, end your turn: that hands the subtask in.",
    )
    .to_string()
}

/// A session's system layer: Janus's instructions for it (its collaboration text or rules), then the person's
/// standing rules.
pub(crate) fn system_layer(parts: &[&str]) -> String {
    parts.iter().map(|t| t.trim()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n\n")
}

/// How the runtime starts for `member`'s session: with the system layer when its agent takes it
/// from the environment (Codex's developer instructions; Claude Code takes it in `session/new`),
/// and with the settings its permission mode needs from the start (`AgentKind::mode_settings`).
pub(crate) fn member_spec(
    spec: crate::agent::acp::client::AgentSpec,
    member: &Member,
    system: &str,
) -> crate::agent::acp::client::AgentSpec {
    let mut settings: Vec<(&str, Value)> = vec![];
    if member.kind.instruction_channel() == InstructionChannel::Developer && !system.is_empty() {
        settings.push(("developer_instructions", json!(system)));
    }
    let mode = member.session["mode"].as_str().unwrap_or_default();
    settings.extend(member.kind.mode_settings(mode).iter().map(|(k, v)| (*k, json!(v))));
    with_codex_config(spec, &settings)
}

/// Read the checks of a result, with their evidence methods; a check without one reports 「未说明」.
pub(super) fn checks_from(d: &Value) -> Vec<Check> {
    d["checks"].as_array().map(|a| a.iter().map(Check::from_json).collect()).unwrap_or_default()
}

/// How the work of an attempt came to an end.
pub(crate) enum Ending {
    /// The session handed its result in with `janus.submit` (before the person ended it, too).
    Submitted(SubtaskResult),
    /// The person ended the subtask in its session before the agent handed anything in: there is no
    /// result to check against the criteria, so the lead decides whether what was done stands.
    PersonEnded,
}

impl Ending {
    /// The person ended the attempt from the session, with the result the agent handed in, if any.
    pub(crate) fn by_person(handed: Option<SubtaskResult>, lang: Lang) -> Ending {
        match handed {
            Some(mut r) => {
                r.evidence.push(person_trace(lang));
                Ending::Submitted(r)
            }
            None => Ending::PersonEnded,
        }
    }

    /// What is recorded as handed in: the agent's result, or, when the person ended the subtask
    /// first, a stand-in that says so and nothing more (the reply is not read for a summary).
    pub(crate) fn into_result(self, lang: Lang) -> SubtaskResult {
        match self {
            Ending::Submitted(r) => r,
            Ending::PersonEnded => SubtaskResult {
                summary: lang
                    .pick(
                        "你在会话中直接结束了这个子任务，Agent 没有交结果",
                        "You ended this subtask in its session before the agent handed in a result",
                    )
                    .into(),
                evidence: vec![person_trace(lang)],
                ..Default::default()
            },
        }
    }
}

fn person_trace(lang: Lang) -> String {
    lang.pick(
        "人工接管会话中的对话（见执行轨迹）",
        "The conversation in the session the person took over (see the trace)",
    )
    .into()
}

pub(crate) const HANDOFF_LIMIT: usize = 1200;

fn parse_verdict(raw: &Value) -> (Option<Verdict>, Option<String>) {
    if raw.is_null() {
        return (None, None);
    }
    let written = raw.as_str().map(str::trim).unwrap_or_default();
    if written.is_empty() && raw.is_string() {
        return (None, None);
    }
    let text = raw.as_str().map(|s| s.trim().to_string()).unwrap_or_else(|| raw.to_string());
    match raw.as_str().map(str::trim).and_then(Verdict::parse) {
        Some(v) => (Some(v), None),
        None => (None, Some(text)),
    }
}

fn parse_handoff(v: &Value) -> Option<String> {
    v["handoff"].as_str().map(str::trim).filter(|s| !s.is_empty()).map(|s| clip(s, HANDOFF_LIMIT))
}

/// A result as JSON: the arguments of `janus.submit`, or a result recorded in an event
/// (`result.submitted`, `subtask.succeeded`, which also keep the files it was made on).
// @project-doc docs/domains/20261031-run_lifecycle.md#structured_result
pub(crate) fn result_from_json(d: &Value) -> SubtaskResult {
    let strings = |v: &Value| -> Vec<String> {
        v.as_array()
            .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).filter(|s| !s.trim().is_empty()).collect())
            .unwrap_or_default()
    };
    let (verdict, verdict_error) = parse_verdict(&d["verdict"]);
    SubtaskResult {
        summary: d["summary"].as_str().unwrap_or("").trim().to_string(),
        handoff: parse_handoff(d),
        evidence: strings(&d["evidence"]),
        risks: strings(&d["risks"]),
        checks: checks_from(d),
        verdict,
        verdict_error,
        files: serde_json::from_value(d["files"].clone()).ok(),
    }
}

/// When bringing the result back stopped on something that takes judgement. Either way the lead
/// hears it as a message, and the turn that deals with it delivers the run again, which merges.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum MergeAt {
    /// The run was being delivered.
    Delivery,
    /// The person accepted a delivery that had not brought its result back.
    Acceptance,
}

/// A stop handed to the lead.
pub(crate) struct HandBack {
    /// What the lead is told.
    pub(super) prompt: String,
    /// What tells this stop from the next (`crate::agent::run::model::worktrees::Stop::key`).
    pub(super) key: String,
    /// What stopped it, for the person.
    pub(super) why: String,
}

/// What the lead is told when bringing the result back stopped on something that takes judgement
/// (`crate::agent::run::model::worktrees::Stop`): what happened, what to run in the worktree, and that a choice that
/// is the person's goes to them with `ask_user`. `None` for any other failure (the worktree or the
/// repository gone, git failing), which nobody in the run can deal with.
// @project-doc docs/domains/20261206-run_workdir.md#workdir_model
pub(super) fn merge_handback(err: &anyhow::Error, at: MergeAt, lang: Lang) -> Option<HandBack> {
    use crate::agent::run::model::worktrees::Stop;
    let stop = err.downcast_ref::<Stop>()?;
    let opening = match at {
        MergeAt::Delivery => lang.pick(
            "[Janus] 交付时没能把结果合并到用户的分支",
            "[Janus] Delivery could not merge the result into the user's branch",
        ),
        MergeAt::Acceptance => lang.pick(
            "[Janus] 用户点了验收，但没能合并",
            "[Janus] The user accepted the delivery, but it could not be merged",
        ),
    };
    let then = lang.pick(
        "需要用户决定的（保留哪一边、丢不丢某些改动），用 ask_user 问用户，不要替用户选。最后用几句话告诉用户发生了什么、怎么处理的。这一轮结束后 Janus 会再次交付并合并。",
        "Anything that is the user's call (which side to keep, whether to drop some changes) goes to the user with ask_user; do not choose for them. Then tell the user in a few sentences what happened and how you handled it. After this turn Janus delivers again and merges.",
    );
    let resolve = lang.pick(
        "- 逐个解决冲突：按两边的意图合在一起，不要丢掉任何一边。",
        "- Resolve each conflict by combining what both sides meant to do; do not drop either side.",
    );
    let list = |files: &[String]| match lang {
        Lang::Zh => files.join("、"),
        Lang::En => files.join(", "),
    };
    let short = |sha: &str| sha[..sha.len().min(8)].to_string();
    let prompt = match stop {
        Stop::Conflict { branch, onto, head, files } => {
            let files = match (files.is_empty(), lang) {
                (true, _) => String::new(),
                (false, Lang::Zh) => format!("（{}）", list(files)),
                (false, Lang::En) => format!(" ({})", list(files)),
            };
            let head = short(head);
            tr!(
                lang,
                "{opening}：分支 {branch} 在任务开始后有了新的提交，和这个任务的改动冲突{files}。用户的目录和分支都没有动；任务的结果已由 Janus 提交在这个 worktree 的 {head}。

在这个 worktree 里：
- 把任务自己的提交重放到 {branch} 的最新提交上：`GIT_EDITOR=true git rebase {onto}`
{resolve}
- 变基完成后，跑和这些文件相关的检查。不要改 {branch}，也不要把它 merge 进来。

{then}",
                "{opening}: branch {branch} got new commits after the run started, and they conflict with this run's changes{files}. The user's directory and branch are untouched; Janus has committed the run's result in this worktree at {head}.

In this worktree:
- Replay the run's own commits onto the latest commit of {branch}: `GIT_EDITOR=true git rebase {onto}`
{resolve}
- When the rebase is done, run the checks that concern these files. Do not change {branch} and do not merge it in.

{then}"
            )
        }
        Stop::Unfinished { what, files } => {
            let files = match (files.is_empty(), lang) {
                (true, _) => String::new(),
                (false, Lang::Zh) => format!("（还有冲突的文件：{}）", list(files)),
                (false, Lang::En) => format!(" (files still in conflict: {})", list(files)),
            };
            let what = what.label(lang);
            tr!(
                lang,
                "{opening}：这个 worktree 里还有没做完的{what}{files}，Janus 没有提交，也没有动用户的目录和分支。

在这个 worktree 里：
- 先把它做完，直到 git status 不再显示进行中的操作；确实做不下去时中止它（git rebase --abort 或 git merge --abort），改动仍在提交里。
{resolve}
- 然后跑和这些文件相关的检查。

{then}",
                "{opening}: this worktree has an unfinished {what}{files}. Janus committed nothing and left the user's directory and branch alone.

In this worktree:
- Finish it first, until git status shows no operation in progress; if it really cannot be done, abort it (git rebase --abort or git merge --abort), and the changes stay in the commits.
{resolve}
- Then run the checks that concern these files.

{then}"
            )
        }
        Stop::Rewritten { branch, onto, since, head } => {
            let (since8, head) = (short(since), short(head));
            tr!(
                lang,
                "{opening}：分支 {branch} 被改写过（回退、强推或重新建过），不再包含上次合并到的提交 {since8}。用户的目录和分支都没有动；任务的结果在这个 worktree 的 {head}。

在这个 worktree 里：
- 先看 {branch} 丢掉了什么：`git log --oneline {onto}..{since}`。看起来是用户有意丢掉的（例如这个任务之前合并的结果），先问用户还要不要把这次的改动合回去。
- 要合回去时，只把任务在 {since8} 之后的提交接到 {branch} 现在的提交上：`GIT_EDITOR=true git rebase --onto {onto} {since}`
{resolve}
- 然后跑相关的检查。不要改 {branch}。

{then}",
                "{opening}: branch {branch} was rewritten (reset, force-pushed or made again) and no longer has {since8}, where the last merge left it. The user's directory and branch are untouched; the run's result is in this worktree at {head}.

In this worktree:
- First see what {branch} dropped: `git log --oneline {onto}..{since}`. If it looks like the user dropped it on purpose (such as this run's earlier result), ask the user whether this round should still go back.
- To bring it back, put only the run's commits after {since8} onto {branch} as it is now: `GIT_EDITOR=true git rebase --onto {onto} {since}`
{resolve}
- Then run the related checks. Do not change {branch}.

{then}"
            )
        }
        Stop::WorktreeRewritten { branch, onto, since, head } => {
            let (since8, head) = (short(since), short(head));
            tr!(
                lang,
                "{opening}：这个 worktree 的历史被改写过（回退或重写了提交），不再包含任务开始时（或上次合并时）的提交 {since8}；任务的结果在 {head}。用户的目录和分支都没有动。

在这个 worktree 里：
- 把要交付的改动放到 {branch} 的最新提交上：`GIT_EDITOR=true git rebase {onto}`，只留下这个任务自己的改动。
{resolve}
- 然后跑相关的检查。

{then}",
                "{opening}: this worktree's history was rewritten (commits reset or rewritten) and no longer has {since8}, where the run started (or last merged); the run's result is at {head}. The user's directory and branch are untouched.

In this worktree:
- Put what is to be delivered onto the latest commit of {branch}: `GIT_EDITOR=true git rebase {onto}`, keeping only this run's own changes.
{resolve}
- Then run the related checks.

{then}"
            )
        }
        Stop::Uncommitted { dir, files } => {
            let (dir, files) = (dir.display(), list(files));
            tr!(
                lang,
                "{opening}：用户的目录 {dir} 里这些文件有还没提交的改动，和任务的改动冲突：{files}。Janus 不覆盖用户没提交的改动，用户的目录和分支都没有动（和任务改动不冲突的未提交改动，Janus 合并时会原样保留）。

- 看用户的改动：`git -C {dir} diff HEAD -- <文件>`（只读；不要在那里运行会改东西的 git 命令）。
- 问用户怎么处理，例如：把用户的这些改动并进任务的结果一起提交（你在这个 worktree 里把它们合进这些文件，两边的意图都保留；合并后用户目录里的这些文件就是结果，不再有未提交的改动）；或者用户自己先提交或暂存，处理完回复你，再合并。

{then}",
                "{opening}: these files in the user's directory {dir} have changes not committed yet that conflict with the run's: {files}. Janus does not overwrite the user's uncommitted changes; the user's directory and branch are untouched (uncommitted changes that do not conflict with the run's are kept as they are when Janus merges).

- See the user's changes: `git -C {dir} diff HEAD -- <file>` (read only; run nothing there that changes anything).
- Ask the user how to go on, for example: fold their changes into the run's result and commit them with it (you combine them into these files in this worktree, keeping what both sides meant; after the merge these files in their directory are the result, with nothing left uncommitted); or they commit or stash the changes themselves and tell you when done, then it merges.

{then}"
            )
        }
        Stop::Untracked { dir, files } => {
            let (dir, files) = (dir.display(), list(files));
            tr!(
                lang,
                "{opening}：用户的目录 {dir} 里有这些没纳入版本管理的文件（包括被忽略的），任务也新建了它们，内容不同：{files}。Janus 不覆盖它们，用户的目录和分支都没有动（内容相同的 Janus 会直接合并）。

- 对比两边（只读）。
- 问用户怎么处理：用户把自己的文件移走或改名，处理完回复你，再合并；或者用户的版本才是要的，你在这个 worktree 里把文件改成和它一样，用户再移走自己的那份。

{then}",
                "{opening}: the user's directory {dir} has these files not under version control (ignored ones included), and the run created them too, with other content: {files}. Janus does not overwrite them; the user's directory and branch are untouched (ones with the same content Janus merges as they are).

- Compare the two (read only).
- Ask the user how to go on: they move or rename their files and tell you when done, then it merges; or theirs is what is wanted, so you make the file in this worktree the same and they move theirs away.

{then}"
            )
        }
    };
    Some(HandBack { prompt, key: stop.key(), why: stop.to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::run::model::worktrees::{GitOp, Stop};
    use std::path::PathBuf;

    /// Each stop that takes judgement hands the lead what happened, the git command to run in the
    /// worktree and the files involved, opening with where the merge stopped; the key and the
    /// reason come from the stop. Any other failure is nobody's to fix in the run.
    #[test]
    fn a_merge_stop_hands_the_lead_what_to_run() {
        let sha = "0123456789abcdef";
        let files = vec!["a.rs".to_string(), "b.rs".to_string()];
        let (branch, onto) = ("main".to_string(), "c0ffee".to_string());
        let stops = [
            (
                Stop::Conflict { branch: branch.clone(), onto: onto.clone(), head: sha.into(), files: files.clone() },
                vec!["GIT_EDITOR=true git rebase c0ffee", " (a.rs, b.rs)", "at 01234567."],
            ),
            (
                Stop::Conflict { branch: branch.clone(), onto: onto.clone(), head: "abc".into(), files: vec![] },
                vec!["conflict with this run's changes. ", "at abc."],
            ),
            (
                Stop::Unfinished { what: GitOp::Rebase, files: files.clone() },
                vec!["(files still in conflict: a.rs, b.rs)"],
            ),
            (Stop::Unfinished { what: GitOp::Merge, files: vec![] }, vec!["git merge --abort"]),
            (
                Stop::Rewritten { branch: branch.clone(), onto: onto.clone(), since: sha.into(), head: sha.into() },
                vec![
                    "git log --oneline c0ffee..0123456789abcdef",
                    "--onto c0ffee 0123456789abcdef",
                    "no longer has 01234567",
                ],
            ),
            (
                Stop::WorktreeRewritten { branch, onto, since: sha.into(), head: sha.into() },
                vec!["this worktree's history was rewritten", "git rebase c0ffee"],
            ),
            (
                Stop::Uncommitted { dir: PathBuf::from("/p"), files: files.clone() },
                vec!["`git -C /p diff HEAD -- <file>`", ": a.rs, b.rs."],
            ),
            (Stop::Untracked { dir: PathBuf::from("/p"), files }, vec!["not under version control", ": a.rs, b.rs."]),
        ];
        for (stop, says) in stops {
            let (key, why) = (stop.key(), stop.to_string());
            let err = anyhow::Error::new(stop);
            let back = merge_handback(&err, MergeAt::Delivery, Lang::En).unwrap();
            assert!(back.prompt.starts_with("[Janus] Delivery could not merge"), "{}", back.prompt);
            assert!(back.prompt.ends_with("After this turn Janus delivers again and merges."), "{}", back.prompt);
            for said in says {
                assert!(back.prompt.contains(said), "{said:?} in {}", back.prompt);
            }
            assert_eq!((back.key, back.why), (key, why));
            let zh = merge_handback(&err, MergeAt::Acceptance, Lang::Zh).unwrap();
            assert!(zh.prompt.starts_with("[Janus] 用户点了验收，但没能合并："), "{}", zh.prompt);
        }
        let conflict = Stop::Conflict {
            branch: "m".into(),
            onto: "o".into(),
            head: "h".into(),
            files: vec!["x".into(), "y".into()],
        };
        assert!(
            merge_handback(&anyhow::Error::new(conflict), MergeAt::Delivery, Lang::Zh)
                .unwrap()
                .prompt
                .contains("冲突（x、y）")
        );
        assert!(merge_handback(&anyhow::anyhow!("git failed"), MergeAt::Delivery, Lang::En).is_none());
    }
}
