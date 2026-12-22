//! The board messages the lead reads: which board events wake or end its `wait`, and each event as
//! one entry in the lead's words.

use crate::attempts::session::*;
use crate::orchestrator::prompts::result_from_json;
use crate::orchestrator::*;
use janus_base::lang::Lang;
use janus_base::text::span;
use janus_base::text::{clip, compact};
use janus_base::tr;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::run::event_data::AfterAttempt;
use janus_model::run::event_data::BoardPostKind;
use janus_model::run::event_data::FailReason;
use janus_model::run::event_data::ReopenReason;
use janus_model::run::evidence::Summary;
use janus_model::run::evidence::Verdict;
use janus_model::run::status::SubtaskStatus;
use janus_model::session::delivery::Delivery;
use janus_session::LOOP_REPEAT;
use janus_session::watch::StallReason;
use serde_json::Value;

/// Events that wake an active `janus.wait` call to look at the board again, so the lead never
/// polls in a sleep loop: those that end it (`ends_board_wait`), and a subtask dropped by a cancel,
/// which may leave nothing open on the board.
pub fn wakes_board_wait(e: &Event) -> bool {
    ends_board_wait(e) || calls_lead(e) || voids_board_wait(e) || e.kind() == EventKind::SubtaskSkippedByDecision
}

/// The person stopped the lead's turn: the `wait` it was in has nobody to return to, so it ends
/// without taking what the board holds.
pub fn voids_board_wait(e: &Event) -> bool {
    e.subtask.is_none() && e.to() == Some(Actor::Lead) && e.kind() == EventKind::SessionInterrupted
}

/// A message steered into the lead's turn: the agent reads it at its next call's end.
pub fn steered_to_lead(e: &Event) -> bool {
    e.subtask.is_none()
        && e.to() == Some(Actor::Lead)
        && e.kind() == EventKind::MessageRouted
        && e.data.as_ref().and_then(|d| d["delivery"].as_str()).and_then(Delivery::parse) == Some(Delivery::Steer)
}

/// Events that end a `wait` at once without being board entries: a message for the lead, steered
/// into its turn or waiting for it to end, and the person taking its session over. An agent reads
/// a steered message, or ends its turn for the person, only once the call returns.
pub fn calls_lead(e: &Event) -> bool {
    e.subtask.is_none()
        && e.to() == Some(Actor::Lead)
        && matches!(e.kind(), EventKind::MessageRouted | EventKind::SessionTakenOver)
}

/// Board events that end an active `janus.wait` at once: what the lead has to act on
/// (`needs_lead`), a finished subtask (what comes next may depend on it) and the Run being
/// cancelled. Entries that only inform (a start, progress, a note, a failed attempt
/// that is retried, a wait on the person, the lead's own answer or cancel) are handed over with
/// the next of these, or when the wait times out, so they cost the lead no turn of their own.
// @project-doc docs/interfaces/20261031-board_mcp.md#wait
pub fn ends_board_wait(e: &Event) -> bool {
    needs_lead(e) || matches!(e.kind(), EventKind::SubtaskSucceeded | EventKind::RunCancelled)
}

/// Board events the lead has to act on, pushed into its session as they come (`push_board`).
pub fn needs_lead(e: &Event) -> bool {
    let d = e.data.as_ref();
    let field = |k: &str| d.map(|d| d[k].clone()).unwrap_or_default();
    match e.kind() {
        EventKind::QuestionAsked
        | EventKind::SubtaskFailed
        | EventKind::SubtaskBlocked
        | EventKind::SubtaskConflict
        | EventKind::SubtaskSplitRequested
        | EventKind::LeadEdited
        | EventKind::LeadRouted => true,
        EventKind::SubtaskStalled => field("resolved") != true,
        // A result that disagrees with the working directory, or an independent verification that rejected/questioned the target.
        EventKind::SubtaskSucceeded => {
            field("traceGaps").as_array().is_some_and(|g| !g.is_empty())
                || matches!(
                    field("verdict").as_str().and_then(Verdict::parse),
                    Some(Verdict::Rejected | Verdict::Inconclusive)
                )
        }
        // The person's answer, to the lead's own question or to a collaborator's; not the lead's,
        // and not one the lead was sent as a message.
        EventKind::QuestionAnswered => e.actor() != Actor::Lead && field("asMessage") != true,
        _ => false,
    }
}

/// A subtask as the board names it: `T1「标题」` or `T1 "title"`.
pub fn titled(lang: Lang, subtask: &str, title: &str) -> String {
    tr!(lang, "{subtask}「{title}」", "{subtask} \"{title}\"")
}

/// The paths of a board event (`data.paths`), as one list.
fn paths(d: &Value, lang: Lang) -> String {
    d["paths"].as_array().into_iter().flatten().filter_map(|p| p.as_str()).collect::<Vec<_>>().join(lang.list_sep())
}

/// The first few items of a list, each clipped, and whether anything was left out.
pub fn inline_list(items: &[String], lang: Lang) -> (String, bool) {
    let shown: Vec<String> = items.iter().take(INLINE_ITEMS).map(|x| clip(x, INLINE_ITEM)).collect();
    let clipped =
        items.len() > INLINE_ITEMS || items.iter().take(INLINE_ITEMS).any(|x| x.chars().count() > INLINE_ITEM);
    let mut text = shown.join(lang.item_sep());
    if items.len() > INLINE_ITEMS {
        let n = items.len();
        text.push_str(&tr!(lang, "；等共 {n} 条", "; {n} in all"));
    }
    (text, clipped)
}

/// The person's step into a collaborator's session (a message, a takeover, handing it back, an
/// interrupt or ending the subtask with the result so far) as the lead reads it; `None` for
/// anything else, and for the lead's own session.
fn user_intervention(run: &Run, e: &Event, d: &Value) -> Option<String> {
    let lang = run.hub.lang;
    let subtask = e.subtask.as_deref();
    let member = match (e.to(), subtask) {
        (Some(to), _) if to != Actor::Lead => to.as_str().to_string(),
        (None, Some(t)) => run.hub.st.lock().unwrap().subtasks.iter().find(|x| x.def.id == t)?.member.clone(),
        _ => return None,
    };
    let name = run.hub.member_name(&member).to_string();
    let what = match e.kind() {
        EventKind::UserMessage => {
            let text = clip(d["text"].as_str().unwrap_or(&e.text), INLINE_SUMMARY);
            tr!(lang, "对 {name} 说：{text}", "said to {name}: {text}")
        }
        EventKind::SessionTakenOver => tr!(lang, "接管了 {name} 的会话", "took over {name}'s session"),
        EventKind::SessionHandedBack => tr!(
            lang,
            "把会话交还给 {name}，它继续自主完成",
            "handed the session back to {name}, which carries on by itself"
        ),
        EventKind::SessionInterrupted if d["finish"] == true => {
            tr!(lang, "让 {name} 以当前结果结束这个子任务", "had {name} end this subtask with its current result")
        }
        EventKind::SessionInterrupted => {
            tr!(lang, "打断了 {name} 这一轮，转为人工接管", "interrupted {name}'s turn and took over by hand")
        }
        _ => return None,
    };
    let at = match subtask {
        Some(t) => {
            let title = run.hub.st.lock().unwrap().subtasks.iter().find(|x| x.def.id == t).map(|x| x.def.title.clone());
            let it = titled(lang, t, &title.unwrap_or_default());
            tr!(lang, "{it}· ", "{it} · ")
        }
        None => String::new(),
    };
    Some(tr!(
        lang,
        "- [用户介入] {at}用户{what}。以用户的意思为准，不要改回去。",
        "- [User stepped in] {at}The user {what}. The user's intent stands; do not undo it."
    ))
}

/// The note the person added to a picked option, as an answer's board entry carries it.
fn answer_note(lang: Lang, d: &Value) -> String {
    d["note"].as_str().filter(|n| !n.is_empty()).map(|n| tr!(lang, "（补充：{n}）", " (note: {n})")).unwrap_or_default()
}

/// The person's answer to a question the lead handed them (`question.answered` `data`), as the
/// message the lead gets when it is off duty and reads no board.
pub fn answer_for_lead(lang: Lang, question: &str, d: &Value) -> String {
    let answer = d["answer"].as_str().unwrap_or("");
    let note = answer_note(lang, d);
    tr!(
        lang,
        "你交给用户的问题「{question}」有了回答：{answer}{note}",
        "The user answered the question you handed them, \"{question}\": {answer}{note}"
    )
}

/// One board event as the lead reads it in `wait`, or nothing if it is not for the lead. Every
/// entry has one shape: `- [tag] subtask · who: fact`, then indented detail lines. Entries state
/// facts, plus the next step only where it needs this entry's ids (the subtask to rework from, where
/// the full result is, who lost its context); how the lead works in general is in its collaboration text and
/// the tools' descriptions, not repeated here (TA-26).
pub fn board_entry(run: &Run, e: &Event) -> Option<String> {
    let lang = run.hub.lang;
    let d = e.data.clone().unwrap_or_default();
    if let Some(entry) = lead_entry(run, e, &d) {
        return Some(entry);
    }
    let subtask = e.subtask.as_deref()?;
    let who = |member: &str| run.hub.member_name(member).to_string();
    let (member, title, verifies) = {
        let st = run.hub.st.lock().unwrap();
        let t = st.subtasks.iter().find(|t| t.def.id == subtask)?;
        (t.member.clone(), t.def.title.clone(), t.def.verifies.clone())
    };
    let name = who(&member);
    let it = titled(lang, subtask, &title);
    Some(match e.kind() {
        EventKind::AttemptStarted => {
            let n = e.attempt.unwrap_or(1);
            let mut line = tr!(lang, "- [开始] {it}· {name}，第 {n} 次尝试", "- [Started] {it} · {name}, attempt {n}");
            // Asked to continue an earlier session, it could not: the lead learns it starts afresh.
            if let Some(why) = d["continuation"]["fallback"].as_str().and_then(Fallback::parse).map(|f| f.reason(lang))
            {
                let from = d["continuation"]["from"].as_str().unwrap_or(subtask);
                line.push_str(&tr!(
                    lang,
                    "\n  没能回到 {from} 原来的会话（{why}），新会话不记得之前的工作；它需要的上下文用 janus.reply 补给它。",
                    "\n  It could not go back into {from}'s session ({why}); the new session remembers nothing of the earlier work. Give it the context it needs with janus.reply."
                ));
            }
            line
        }
        // Inlined up to a budget: enough to decide what to do next; the full result stays one
        // `janus.board` call away, so a long run does not fill the lead's context.
        EventKind::SubtaskSucceeded => succeeded_entry(run, e, &d, subtask, &it, &name, &verifies)?,
        EventKind::SubtaskConflict if d["byLead"] == true => {
            let paths = paths(&d, lang);
            tr!(
                lang,
                "- [冲突] {it}· {name}：你改了它负责或正在改的 {paths}。",
                "- [Conflict] {it} · {name}: you changed {paths}, which it owns or is changing."
            )
        }
        EventKind::SubtaskConflict if d["owned"] == true => {
            let (other, paths) = (d["other"].as_str().unwrap_or("?"), paths(&d, lang));
            tr!(
                lang,
                "- [越界] {it}· {name} 改了 {other} 负责的 {paths}，两个子任务可能同时在改。确认分工后告诉它。",
                "- [Out of scope] {it} · {name} changed {paths}, which {other} owns; both subtasks may be changing them at once. Settle the split and tell it."
            )
        }
        EventKind::SubtaskConflict => {
            let (other, files) = (d["other"].as_str().unwrap_or("?"), paths(&d, lang));
            tr!(
                lang,
                "- [冲突] {it}· {name} 和 {other} 同时在改 {files}，可能覆盖彼此的改动。确认分工后告诉它们。",
                "- [Conflict] {it} · {name} and {other} are changing {files} at the same time and may overwrite each other. Settle the split and tell them."
            )
        }
        EventKind::AttemptFailed => {
            let (n, error) = (e.attempt.unwrap_or(1), d["error"].as_str().unwrap_or(&e.text));
            // What Janus does next, so the lead does not take a subtask waiting for its retry
            // for one that is stuck.
            let next = match d["next"].as_str().and_then(AfterAttempt::parse) {
                Some(AfterAttempt::Retry) => tr!(
                    lang,
                    "（Janus 稍后会让它回到原会话自动重试，不用处理）",
                    " (Janus will retry it in its own session shortly; nothing to do)"
                ),
                Some(AfterAttempt::Paused) => tr!(
                    lang,
                    "（重试也没有进展，Janus 暂停了任务，等用户处理）",
                    " (its retry got nowhere either; Janus paused the run for the person)"
                ),
                Some(AfterAttempt::Quota) => tr!(
                    lang,
                    "（{name} 暂时停下，用户正在处理，处理好了它回来接着做；不用重派，先推进不依赖它的工作）",
                    " ({name} is stopped for now while the user deals with it, and carries on after that; do not reassign it, go on with work that does not depend on it)"
                ),
                _ => String::new(),
            };
            tr!(
                lang,
                "- [尝试失败] {it}· {name}，第 {n} 次尝试：{error}{next}",
                "- [Attempt failed] {it} · {name}, attempt {n}: {error}{next}"
            )
        }
        EventKind::SubtaskFailed if d["reason"] == FailReason::Verification.as_str() => {
            let output = d["failures"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(|f| format!("\n  - {f}"))
                .collect::<String>();
            tr!(
                lang,
                "- [没通过验收] {it}· {name} 交的结果有标准没达到：{output}",
                "- [Acceptance not met] {it} · {name} handed in a result with criteria unmet:{output}"
            )
        }
        EventKind::SubtaskFailed if d["reason"] == FailReason::NoResult.as_str() => {
            let error = d["error"].as_str().unwrap_or(&e.text);
            tr!(lang, "- [没交结果] {it}· {name}：{error}", "- [No result] {it} · {name}: {error}")
        }
        EventKind::SubtaskFailed => {
            let error = d["error"].as_str().unwrap_or(&e.text);
            tr!(
                lang,
                "- [失败] {it}· {name} 用完了尝试次数：{error}",
                "- [Failed] {it} · {name} used up its attempts: {error}"
            )
        }
        EventKind::SubtaskBlocked => {
            let dep = d["dependency"].as_str().unwrap_or("?");
            match d["verdict"].as_str().and_then(Verdict::parse) {
                Some(vd) => {
                    let label = vd.label_in(lang);
                    tr!(
                        lang,
                        "- [无法开始] {it}· {name}：它依赖的验证 {dep} 判定「{label}」，{dep} 复审通过后自动开始。",
                        "- [Cannot start] {it} · {name}: the verification {dep} it depends on returned \"{label}\"; it starts once {dep} approves on review."
                    )
                }
                None => tr!(
                    lang,
                    "- [无法开始] {it}· {name}：依赖 {dep} 失败，{dep} 处理好后自动继续。",
                    "- [Cannot start] {it} · {name}: its dependency {dep} failed; it continues once {dep} is settled."
                ),
            }
        }
        // A collaborator's question the person answered in its session: the lead must not answer again.
        EventKind::QuestionAnswered if e.actor() != Actor::Lead => {
            let answer = d["answer"].as_str().unwrap_or("");
            let note = answer_note(lang, &d);
            tr!(
                lang,
                "- [用户已回答] {it}· {name} 的提问由用户直接回答了：{answer}{note}。你不用再回答。",
                "- [User answered] {it} · The user answered {name}'s question directly: {answer}{note}. You need not answer it."
            )
        }
        EventKind::BoardPosted => {
            let label = BoardPostKind::of(&d).label(lang);
            let text = d["text"].as_str().unwrap_or(&e.text);
            tr!(lang, "- [{label}] {it}· {name}：{text}", "- [{label}] {it} · {name}: {text}")
        }
        // A verification Janus sends back to check its target's newer result: its earlier verdict
        // no longer stands. The lead's own retry is its own call, and a subtask brought back with
        // an upstream retry is in that retry's reply.
        EventKind::SubtaskReopened if d["reason"] == ReopenReason::TargetReworked.as_str() => {
            let target = d["target"].as_str().unwrap_or("?");
            tr!(
                lang,
                "- [重新验证] {it}· {name}：它的结论针对 {target} 之前的结果，会在 {target} 的新结果上重新验证，之前的判定不再算数。",
                "- [Verifying again] {it} · {name}: its conclusion was about {target}'s earlier result; it verifies {target}'s new result again, and its earlier verdict no longer stands."
            )
        }
        EventKind::SubtaskSplitRequested => split_entry(lang, e, &d, &it, &name),
        EventKind::QuestionAsked => question_entry(lang, e, &d, &it, &name),
        EventKind::ApprovalRequested | EventKind::InputRequested => {
            let text = janus_model::record::said::said(e, lang);
            tr!(
                lang,
                "- [等用户] {it}· {name} 在等用户处理：{text}",
                "- [Waiting for the user] {it} · {name} is waiting for the user: {text}"
            )
        }
        EventKind::SubtaskStalled if d["resolved"] == true => return None,
        EventKind::SubtaskStalled
            if d["reason"] == StallReason::Loop.as_str() && d["period"].as_u64().unwrap_or(1) > 1 =>
        {
            let (repeats, tool) = (d["repeats"].as_i64().unwrap_or(4), clip(d["tool"].as_str().unwrap_or(""), 80));
            tr!(
                lang,
                "- [停滞] {it}· {name} 连续 {repeats} 轮重复同一组调用（{tool}），可能在来回打转。",
                "- [Stalled] {it} · {name} repeated the same sequence of calls {repeats} times in a row ({tool}); it may be going back and forth."
            )
        }
        EventKind::SubtaskStalled if d["reason"] == StallReason::Loop.as_str() => {
            let (repeats, tool) =
                (d["repeats"].as_i64().unwrap_or(LOOP_REPEAT as i64), clip(d["tool"].as_str().unwrap_or(""), 60));
            tr!(
                lang,
                "- [停滞] {it}· {name} 连续 {repeats} 次做同样的调用（{tool}），可能在原地打转。",
                "- [Stalled] {it} · {name} made the same call {repeats} times in a row ({tool}); it may be going in circles."
            )
        }
        EventKind::SubtaskStalled => {
            let idle = span(d["idleMs"].as_i64().unwrap_or(0), lang);
            tr!(
                lang,
                "- [停滞] {it}· {name} 已有 {idle} 没有输出或工具调用，可能在做耗时的操作，也可能卡住了。",
                "- [Stalled] {it} · {name} has shown no output or tool call for {idle}; it may be on a long operation, or stuck."
            )
        }
        _ => return None,
    })
}

/// The entries about the lead itself, or about the person stepping in: the answer to a decision
/// the lead handed the person, the person in a collaborator's session, and the lead's own edits
/// and library calls after it handed out subtasks.
fn lead_entry(run: &Run, e: &Event, d: &Value) -> Option<String> {
    let lang = run.hub.lang;
    // The person's answer to a decision the lead handed them (`ask_user`): addressed to the lead,
    // about no subtask.
    if e.kind() == EventKind::QuestionAnswered && e.subtask.is_none() && e.to() == Some(Actor::Lead) {
        if d["asMessage"] == true {
            return None;
        }
        let note = answer_note(lang, d);
        let answer = d["answer"].as_str().unwrap_or("");
        return Some(tr!(
            lang,
            "- [用户决定] 用户回答了你交出的问题：{answer}{note}",
            "- [User decision] The user's answer to the question you handed them: {answer}{note}"
        ));
    }
    // The person stepping into a collaborator's session: the lead runs the board, so it hears of
    // it, with its next wake-up (this does not wake it by itself).
    // @project-doc docs/domains/20261031-goal_mode.md#board_flow
    if e.actor() == Actor::User
        && let Some(entry) = user_intervention(run, e, d)
    {
        return Some(entry);
    }
    // The lead's own edit after it handed out subtasks: from then on it only manages.
    if e.kind() == EventKind::LeadEdited {
        let paths = paths(d, lang);
        return Some(tr!(
            lang,
            "- [负责人改了文件] 派出子任务后你改了 {paths}，这些改动没有经过任何子任务的验收。",
            "- [Lead changed files] After handing out subtasks you changed {paths}; no subtask's acceptance covered these changes."
        ));
    }
    // The lead's own call to a library tool after it handed out subtasks: noted, never blocked.
    if e.kind() == EventKind::LeadRouted {
        let tool = d["tool"].as_str().unwrap_or_default();
        return Some(tr!(
            lang,
            "- [负责人用了资源库工具] 派出子任务后你调用了 {tool}，这次调用会列为交付风险。",
            "- [Lead used a library tool] After handing out subtasks you called {tool}; the call is listed as a delivery risk."
        ));
    }
    None
}

/// A subtask's result as `board_entry` gives it, inlined up to a budget; `it` and `name` name the
/// subtask and its member, `verifies` the subtask it verifies.
fn succeeded_entry(
    run: &Run,
    e: &Event,
    d: &Value,
    subtask: &str,
    it: &str,
    name: &str,
    verifies: &Option<String>,
) -> Option<String> {
    let (lang, sep) = (run.hub.lang, run.hub.lang.list_sep());
    // The result and verdict this event recorded: the subtask may have been reopened since (a
    // rework, a verification checking again), and the lead reads what was handed in then.
    let r = result_from_json(d);
    let verdict = d["verdict"].as_str().and_then(Verdict::parse).filter(|_| verifies.is_some());
    let st = run.hub.st.lock().unwrap();
    let t = st.subtasks.iter().find(|t| t.def.id == subtask)?;
    // Only what was handed in by then: a later attempt's diff replaces this one's in `outputs`.
    let arts: Vec<String> = t.outputs.iter().filter(|a| a.seq < e.seq).map(|a| a.path.clone()).collect();
    let checks: Vec<String> = r.checks.iter().map(|c| clip(&c.line(lang), 60 + INLINE_ITEM)).collect();
    let (evidence, more_evidence) = inline_list(&r.evidence, lang);
    let (risks, more_risks) = inline_list(&r.risks, lang);
    let totals = Summary::of_in(&t.def.accept, &r.checks, lang);
    let (reminders, more_reminders) = inline_list(&totals.reminders, lang);
    // Who checked this subtask independently, once they are done: their verdict is separate
    // from the executor's own evidence.
    let verifiers: Vec<String> = st
        .subtasks
        .iter()
        .filter(|v| v.def.verifies.as_deref() == Some(subtask) && v.status().terminal())
        .map(|v| {
            let id = &v.def.id;
            match v.verdict() {
                Some(vd) => {
                    let label = vd.label_in(lang);
                    tr!(lang, "{id} 判定「{label}」", "{id} verdict \"{label}\"")
                }
                None => format!("{id} {}", v.status().label_in(lang)),
            }
        })
        .collect();
    let clipped = more_evidence
        || more_risks
        || more_reminders
        || r.summary.chars().count() > INLINE_SUMMARY
        || r.checks.iter().any(|c| c.line(lang).chars().count() > 60 + INLINE_ITEM);
    let gaps: Vec<&str> = d["traceGaps"].as_array().into_iter().flatten().filter_map(|g| g.as_str()).collect();
    let notes: Vec<&str> = d["traceNotes"].as_array().into_iter().flatten().filter_map(|g| g.as_str()).collect();
    let summary = clip(&r.summary, INLINE_SUMMARY);
    let mut msg = match (&verifies, verdict) {
        (Some(target), Some(vd)) => {
            let label = vd.label_in(lang);
            let tag = match vd {
                Verdict::Approved => lang.pick("完成", "Done"),
                Verdict::Rejected | Verdict::Inconclusive => lang.pick("验证未通过", "Verification not passed"),
            };
            tr!(
                lang,
                "- [{tag}] {it}· {name} 验证 {target}，判定「{label}」：{summary}",
                "- [{tag}] {it} · {name} verified {target}, verdict \"{label}\": {summary}"
            )
        }
        _ => tr!(lang, "- [完成] {it}· {name}：{summary}", "- [Done] {it} · {name}: {summary}"),
    };
    if let Some(ms) = d["durationMs"].as_i64() {
        // The tokens the session carries into a follow-up, and their share of the window.
        let context = match (d["contextUsed"].as_i64(), d["contextSize"].as_i64(), d["contextRatio"].as_f64()) {
            (Some(used), Some(size), Some(r)) => {
                let (used, size, pct) = (compact(used), compact(size), format!("{:.0}%", r * 100.0));
                tr!(lang, " · 会话上下文 {used} / {size}（{pct}）", " · session context {used} / {size} ({pct})")
            }
            _ => String::new(),
        };
        let took = janus_base::text::duration(ms, lang);
        msg.push_str(&tr!(lang, "\n  用时：{took}{context}", "\n  Time: {took}{context}"));
    }
    let (criteria, passed) = (totals.criteria, totals.passed);
    msg.push_str(&tr!(
        lang,
        "\n  验收标准：{criteria} 条，通过 {passed} 条",
        "\n  Acceptance criteria: {criteria}, {passed} passed"
    ));
    for line in totals.method_lines(&reminders, lang) {
        msg.push_str(&format!("\n  {line}"));
    }
    if !checks.is_empty() {
        let checks = checks.join(lang.item_sep());
        msg.push_str(&tr!(lang, "\n  逐条验收：{checks}", "\n  Checks: {checks}"));
    }
    if !evidence.is_empty() {
        msg.push_str(&tr!(lang, "\n  其他证据：{evidence}", "\n  Other evidence: {evidence}"));
    }
    if !verifiers.is_empty() {
        let verifiers = verifiers.join(sep);
        msg.push_str(&tr!(lang, "\n  独立验证：{verifiers}", "\n  Independent verification: {verifiers}"));
    }
    // A verification says whether it checked the files the verified subtask handed in.
    if let Some(target) = &verifies
        && let Some(now) = &r.files
        && let Some(earlier) =
            st.subtasks.iter().find(|x| &x.def.id == target).and_then(|x| x.result.as_ref()?.files.as_ref())
    {
        msg.push_str(&format!(
            "\n  {}",
            janus_model::run::subtasks::FilesSince::of(earlier, now).for_lead(target, lang)
        ));
    }
    if !risks.is_empty() {
        msg.push_str(&tr!(lang, "\n  风险：{risks}", "\n  Risks: {risks}"));
    }
    if !arts.is_empty() {
        let arts = arts.join(sep);
        msg.push_str(&tr!(lang, "\n  输出：{arts}", "\n  Outputs: {arts}"));
    }
    if verifies.is_some() && matches!(verdict, Some(Verdict::Rejected | Verdict::Inconclusive)) {
        msg.push_str(&tr!(
            lang,
            "\n  返工用 janus.retry 发回有问题的子任务，from 填 {subtask}。",
            "\n  To rework, send the subtask at fault back with janus.retry, from set to {subtask}."
        ));
        let downstream: Vec<_> = st
            .subtasks
            .iter()
            .filter(|d| {
                matches!(d.status(), SubtaskStatus::Pending | SubtaskStatus::Blocked)
                    && d.def.deps.iter().any(|dep| dep == subtask)
                    && d.planned_seq < e.seq
            })
            .map(|d| d.def.id.as_str())
            .collect();
        if !downstream.is_empty() {
            let downstream = downstream.join(sep);
            msg.push_str(&tr!(
                lang,
                "\n  受这个判定阻塞的下游：{downstream}",
                "\n  Downstream blocked by this verdict: {downstream}"
            ));
        }
    }
    if !gaps.is_empty() {
        let gaps = gaps.join(lang.item_sep());
        msg.push_str(&tr!(
            lang,
            "\n  痕迹核对（结果和工作目录对不上）：{gaps}",
            "\n  Trace check (the result and the working directory disagree): {gaps}"
        ));
    }
    for note in notes {
        msg.push_str(&format!("\n  {note}"));
    }
    if clipped {
        msg.push_str(&tr!(
            lang,
            "\n  （有删节，完整结果见 janus.board {subtask}）",
            "\n  (Clipped; janus.board {subtask} has the full result)"
        ));
    }
    Some(msg)
}

/// A collaborator asking for its subtask to be split, with the subtasks it proposes.
fn split_entry(lang: Lang, e: &Event, d: &Value, it: &str, name: &str) -> String {
    let sep = lang.list_sep();
    let items: Vec<String> = d["subtasks"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(i, s)| {
            let owns = s["owns"]
                .as_array()
                .map(|a| a.iter().filter_map(|p| p.as_str()).collect::<Vec<_>>().join(sep))
                .filter(|o| !o.is_empty())
                .map(|o| tr!(lang, "（负责 {o}）", " (owns {o})"))
                .unwrap_or_default();
            let title = s["title"].as_str().unwrap_or(lang.pick("子任务", "subtask"));
            format!("{}. {title}{owns}", i + 1)
        })
        .collect();
    let completed = d["completed"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(|s| {
            let s = clip(s, INLINE_ITEM);
            tr!(lang, "\n  已完成部分：{s}", "\n  Done so far: {s}")
        })
        .unwrap_or_default();
    let (reason, items) = (clip(d["reason"].as_str().unwrap_or(&e.text), INLINE_ITEM), items.join(lang.item_sep()));
    tr!(
        lang,
        "- [请求拆分] {it}· {name}：{reason}{completed}\n  建议拆出：{items}",
        "- [Split requested] {it} · {name}: {reason}{completed}\n  Proposed subtasks: {items}"
    )
}

/// A collaborator's question waiting for the lead, with its options.
fn question_entry(lang: Lang, e: &Event, d: &Value, it: &str, name: &str) -> String {
    let options: Vec<String> = d["options"]
        .as_array()
        .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect())
        .unwrap_or_default();
    let question = d["question"].as_str().unwrap_or(&e.text);
    let options = if options.is_empty() {
        String::new()
    } else {
        let options = options.join(" / ");
        tr!(lang, "（选项：{options}）", " (options: {options})")
    };
    let options = match d["recommend"].as_str() {
        Some(r) => options + &tr!(lang, "，建议：{r}", "; recommends: {r}"),
        None => options,
    };
    tr!(
        lang,
        "- [提问] {it}· {name} 等你回答：{question}{options}",
        "- [Question] {it} · {name} waits for your answer: {question}{options}"
    )
}
