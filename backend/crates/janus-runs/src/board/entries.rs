//! The board messages the lead reads: which board events wake or end its `wait`, and each event as
//! one entry in the lead's words.

use crate::attempts::session::*;
use crate::orchestrator::*;
use janus_base::lang::Lang;
use janus_base::text::span;
use janus_base::text::{clip, compact};
use janus_base::tr;
use janus_kernel::records::numbers::NumbersDb;
use janus_model::pending::Approval;
use janus_model::quote::quoted_under;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::run::event_data::AfterAttempt;
use janus_model::run::event_data::BoardPostKind;
use janus_model::run::event_data::FailReason;
use janus_model::run::issues::Issue;
use janus_model::session::delivery::Delivery;
use janus_model::session::first_asked::FirstAsked;
use janus_model::session::{number, permission};
use janus_session::LOOP_REPEAT;
use janus_session::action::By;
use janus_session::watch::StallReason;
use serde_json::Value;

/// Events that wake an active `wait` call to look at the board again, so the lead never
/// polls in a sleep loop: those that end it (`ends_board_wait`), and a subtask dropped by a cancel
/// or a critique that ended, which may leave nothing open on the board.
pub fn wakes_board_wait(e: &Event) -> bool {
    ends_board_wait(e)
        || calls_lead(e)
        || voids_board_wait(e)
        || e.kind() == EventKind::SubtaskSkippedByDecision
        || of_critique(e)
}

/// How a critique ended, or was given up: what it found is acted on by Janus first, and the lead
/// hears what is left to it (`issue.sent_back`).
fn of_critique(e: &Event) -> bool {
    matches!(e.kind(), EventKind::SubtaskSucceeded | EventKind::SubtaskFailed)
        && e.data.as_ref().is_some_and(|d| d["critique"].is_object())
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

/// Board events that end an active `wait` at once: what the lead has to act on
/// (`needs_lead`), a finished subtask (what comes next may depend on it) and the Run being
/// cancelled. Entries that only inform (a start, progress, a note, a failed attempt
/// that is retried, a wait on the person, the lead's own answer or cancel) are handed over with
/// the next of these, or when the wait times out, so they cost the lead no turn of their own.
pub fn ends_board_wait(e: &Event) -> bool {
    needs_lead(e) || (matches!(e.kind(), EventKind::SubtaskSucceeded | EventKind::RunCancelled) && !of_critique(e))
}

/// Board events the lead has to act on, pushed into its session as they come (`push_board`).
pub fn needs_lead(e: &Event) -> bool {
    let d = e.data.as_ref();
    let field = |k: &str| d.map(|d| d[k].clone()).unwrap_or_default();
    match e.kind() {
        _ if of_critique(e) => false,
        EventKind::QuestionAsked
        | EventKind::SubtaskFailed
        | EventKind::SubtaskBlocked
        | EventKind::SubtaskConflict
        | EventKind::SubtaskSplitRequested
        | EventKind::LeadEdited
        | EventKind::LeadRouted => true,
        EventKind::SubtaskStalled => field("resolved") != true,
        // A result that disagrees with the working directory.
        EventKind::SubtaskSucceeded => field("traceGaps").as_array().is_some_and(|g| !g.is_empty()),
        // Issues left to it, unless they went to it as a message.
        EventKind::IssueSentBack => {
            field("lead").as_array().is_some_and(|l| !l.is_empty()) && field("asMessage") != true
        }
        // The person's answer, to the lead's own question or to a collaborator's; not the lead's,
        // and not one the lead was sent as a message.
        EventKind::QuestionAnswered => e.actor() != Actor::Lead && field("asMessage") != true,
        // An approval the lead decides before the person does.
        EventKind::ApprovalRequested => lead_first(d),
        _ => false,
    }
}

/// Whether the approval asked with `d` goes to the lead first.
fn lead_first(d: Option<&Value>) -> bool {
    d.and_then(FirstAsked::of).is_some_and(|first| first.chat.is_none())
}

/// A subtask as the board names it: `T1「标题」` or `T1 "title"`.
pub fn titled(lang: Lang, subtask: &str, title: &str) -> String {
    tr!(lang, "{subtask}「{title}」", "{subtask} \"{title}\"")
}

/// The paths of a board event (`data.paths`), as one list.
fn paths(d: &Value, lang: Lang) -> String {
    d["paths"].as_array().into_iter().flatten().filter_map(|p| p.as_str()).collect::<Vec<_>>().join(lang.list_sep())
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
            let text = clip(d["text"].as_str().unwrap_or(&e.text), INLINE_SAID);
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
    if By::agent_said(d) {
        let said = quoted_under(&format!("{answer}{note}"), lang);
        return tr!(
            lang,
            "你问的「{question}」，派出这个任务的 Agent 回答了，不是用户说的{said}",
            "The Agent that dispatched this run answered the question you asked, \"{question}\"; these are not the user's words{said}"
        );
    }
    tr!(
        lang,
        "你交给用户的问题「{question}」有了回答：{answer}{note}",
        "The user answered the question you handed them, \"{question}\": {answer}{note}"
    )
}

/// One board event as the lead reads it in `wait`, or nothing if it is not for the lead. Every
/// entry has one shape: `- [tag] subtask · who: fact`, then indented detail lines. Entries state
/// facts, plus the next step only where it needs this entry's ids (where the full result is, who lost
/// its context); how the lead works in general is in its collaboration text and
/// the tools' descriptions, not repeated here (TA-26).
pub fn board_entry(run: &Run, e: &Event) -> Option<String> {
    let lang = run.hub.lang;
    let d = e.data.clone().unwrap_or_default();
    if let Some(entry) = lead_entry(run, e, &d) {
        return Some(entry);
    }
    let subtask = e.subtask.as_deref()?;
    let who = |member: &str| run.hub.member_name(member).to_string();
    let (member, title, critique) = {
        let st = run.hub.st.lock().unwrap();
        let t = st.subtasks.iter().find(|t| t.def.id == subtask)?;
        (t.member.clone(), t.def.title.clone(), t.def.critique.is_some())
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
                    "\n  没能回到 {from} 原来的会话（{why}），新会话不记得之前的工作；它需要的上下文用 send 补给它。",
                    "\n  It could not go back into {from}'s session ({why}); the new session remembers nothing of the earlier work. Give it the context it needs with send."
                ));
            }
            line
        }
        EventKind::SubtaskSucceeded if critique => critique_entry(run, &d, subtask, &it, &name),
        EventKind::SubtaskFailed if critique => {
            let error = d["error"].as_str().unwrap_or(&e.text);
            tr!(lang, "- [挑错没做成] {it}· {name}：{error}", "- [Critique failed] {it} · {name}: {error}")
        }
        EventKind::SubtaskSucceeded => succeeded_entry(run, e, &d, subtask, &it, &name)?,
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
            tr!(
                lang,
                "- [无法开始] {it}· {name}：依赖 {dep} 失败，{dep} 处理好后自动继续。",
                "- [Cannot start] {it} · {name}: its dependency {dep} failed; it continues once {dep} is settled."
            )
        }
        // A collaborator's question the person answered in its session: the lead must not answer again.
        EventKind::QuestionAnswered if e.actor() != Actor::Lead => {
            let answer = d["answer"].as_str().unwrap_or("");
            let note = answer_note(lang, &d);
            if By::agent_said(&d) {
                let said = quoted_under(&format!("{answer}{note}"), lang);
                return Some(tr!(
                    lang,
                    "- [已回答] {it}· 派出这个任务的 Agent 回答了 {name} 的提问，你不用再回答{said}",
                    "- [Answered] {it} · The Agent that dispatched this run answered {name}'s question, so you need not{said}"
                ));
            }
            tr!(
                lang,
                "- [用户已回答] {it}· {name} 的提问由用户直接回答了：{answer}{note}。你不用再回答。",
                "- [User answered] {it} · The user answered {name}'s question directly: {answer}{note}. You need not answer it."
            )
        }
        EventKind::BoardPosted => {
            let label = BoardPostKind::of(&d).label(lang);
            let text = d["text"].as_str().unwrap_or(&e.text);
            let text = quoted_under(text, lang);
            tr!(lang, "- [{label}] {it}· {name}{text}", "- [{label}] {it} · {name}{text}")
        }
        EventKind::SubtaskSplitRequested => split_entry(lang, e, &d, &it, &name),
        EventKind::QuestionAsked => question_entry(lang, e, &d, &it, &name, &numbered(run, &d)),
        EventKind::ApprovalRequested if lead_first(Some(&d)) => {
            approval_entry(lang, &d, &it, &name, &numbered(run, &d))
        }
        // An approval the lead had, decided by someone else or come to the person.
        EventKind::ApprovalGranted | EventKind::ApprovalDenied | EventKind::QuestionReturned => {
            let key = d["key"].as_str()?;
            let q = run.runs()?.sessions.heard_first(&run.hub.id, key).ok()??;
            if q.first.chat.is_some() || e.actor() == Actor::Lead {
                return None;
            }
            let n = numbered(run, &d);
            if e.kind() == EventKind::QuestionReturned {
                return Some(tr!(
                    lang,
                    "- [转给用户] {it}· {name} 的审批{n}交给用户决定了。",
                    "- [With the user] {it} · {name}'s approval{n} is with the user now."
                ));
            }
            let said = janus_model::record::said::said(e, lang);
            tr!(
                lang,
                "- [用户已决定] {it}· {name} 的审批{n}由用户决定了：{said}。你不用再答。",
                "- [User decided] {it} · The user decided {name}'s approval{n}: {said}. You need not answer it."
            )
        }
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
            if let Some(why) = d["retrying"].as_str() {
                let why = clip(why, 160);
                return Some(tr!(
                    lang,
                    "- [停滞] {it}· {name} 已有 {idle} 没有输出或工具调用：模型请求一直失败，Agent 自己在重试（{why}）。",
                    "- [Stalled] {it} · {name} has shown no output or tool call for {idle}: its model requests keep failing and the Agent keeps trying again ({why})."
                ));
            }
            tr!(
                lang,
                "- [停滞] {it}· {name} 已有 {idle} 没有输出或工具调用，可能在做耗时的操作，也可能卡住了。",
                "- [Stalled] {it} · {name} has shown no output or tool call for {idle}; it may be on a long operation, or stuck."
            )
        }
        _ => return None,
    })
}

/// A critique that ended, as `board_entry` gives it: every issue it found with its basis, and the
/// earlier ones it found gone.
fn critique_entry(run: &Run, d: &Value, subtask: &str, it: &str, name: &str) -> String {
    let lang = run.hub.lang;
    if d["skipped"] == true {
        return tr!(
            lang,
            "- [挑错提前结束] {it}· {name}：用户结束了它。",
            "- [Critique ended early] {it} · {name}: the user ended it."
        );
    }
    let critiques = run.critiques.lock().unwrap();
    let issues = critiques.issues.all();
    let found: Vec<String> =
        issues.iter().filter(|i| i.critique.as_deref() == Some(subtask)).map(|i| i.told(lang)).collect();
    let gone: Vec<&str> =
        issues.iter().filter(|i| i.resolved.as_deref() == Some(subtask)).map(|i| i.id.as_str()).collect();
    let required = |i: &&Issue| i.required.as_ref().is_some_and(|r| r.critique == subtask);
    let close: Vec<String> = issues.iter().filter(required).map(|i| i.told(lang)).collect();
    let mut entry = match found.len() {
        0 => tr!(lang, "- [挑错] {it}· {name}：没有发现新问题", "- [Critique] {it} · {name}: found nothing new"),
        n => {
            let found = found.join("\n").replace('\n', "\n  ");
            tr!(
                lang,
                "- [挑错] {it}· {name}：发现 {n} 个问题\n  {found}",
                "- [Critique] {it} · {name}: found {n} issue(s)\n  {found}"
            )
        }
    };
    if !close.is_empty() {
        let (n, close) = (close.len(), close.join("\n").replace('\n', "\n  "));
        entry.push_str(&tr!(
            lang,
            "\n  {n} 个已知缺口要补上：\n  {close}",
            "\n  Known gaps to be closed: {n}\n  {close}"
        ));
    }
    if !gone.is_empty() {
        let gone = gone.join(lang.list_sep());
        entry.push_str(&tr!(lang, "\n  已经解决：{gone}", "\n  Resolved: {gone}"));
    }
    entry
}

/// The entries about the lead itself, or about the person stepping in: the answer to a decision
/// the lead handed the person, the person in a collaborator's session, and the lead's own edits
/// and library calls after it handed out subtasks.
fn lead_entry(run: &Run, e: &Event, d: &Value) -> Option<String> {
    let lang = run.hub.lang;
    // The person's answer to a decision the lead handed them (`ask`): addressed to the lead,
    // about no subtask.
    if e.kind() == EventKind::QuestionAnswered && e.subtask.is_none() && e.to() == Some(Actor::Lead) {
        if d["asMessage"] == true {
            return None;
        }
        let note = answer_note(lang, d);
        let answer = d["answer"].as_str().unwrap_or("");
        if By::agent_said(d) {
            let said = quoted_under(&format!("{answer}{note}"), lang);
            return Some(tr!(
                lang,
                "- [已回答] 派出这个任务的 Agent 回答了你问的问题，不是用户说的{said}",
                "- [Answered] The Agent that dispatched this run answered the question you asked; these are not the user's words{said}"
            ));
        }
        return Some(tr!(
            lang,
            "- [用户决定] 用户回答了你交出的问题：{answer}{note}",
            "- [User decision] The user's answer to the question you handed them: {answer}{note}"
        ));
    }
    // The person stepping into a collaborator's session: the lead runs the board, so it hears of
    // it, with its next wake-up (this does not wake it by itself).
    if e.actor() == Actor::User
        && let Some(entry) = user_intervention(run, e, d)
    {
        return Some(entry);
    }
    match e.kind() {
        EventKind::IssueSentBack if d["asMessage"] != true => {
            let parts = [run.sent_back_words(d), run.for_lead_words(d), run.unsent_words(d)];
            let parts: Vec<String> = parts.into_iter().flatten().collect();
            return Some(format!("- {}", parts.join("\n- ")));
        }
        _ => {}
    }
    // The lead's own edit after it handed out subtasks: from then on it only manages.
    if e.kind() == EventKind::LeadEdited {
        let paths = paths(d, lang);
        return Some(tr!(
            lang,
            "- [负责人改了文件] 派出子任务后你改了 {paths}。派出去的工作由协作者来改。",
            "- [Lead changed files] After handing out subtasks you changed {paths}. Work handed out is the collaborators' to change."
        ));
    }
    // The lead's own call to a library tool after it handed out subtasks: noted, never blocked.
    if e.kind() == EventKind::LeadRouted {
        let tool = d["tool"].as_str().unwrap_or_default();
        return Some(tr!(
            lang,
            "- [负责人用了资源库工具] 派出子任务后你调用了 {tool}。派出去的工作由协作者来做。",
            "- [Lead used a library tool] After handing out subtasks you called {tool}. Work handed out is the collaborators' to do."
        ));
    }
    None
}

/// A subtask's result as `board_entry` gives it: what it handed in, as this event recorded it (the
/// subtask may have been reopened since), what it left unresolved, and what Janus saw of the work;
/// `it` and `name` name the subtask and its member.
fn succeeded_entry(run: &Run, e: &Event, d: &Value, subtask: &str, it: &str, name: &str) -> Option<String> {
    let (lang, sep) = (run.hub.lang, run.hub.lang.list_sep());
    // Only what was handed in by then: a later attempt's diff replaces this one's in `outputs`.
    let outputs: Vec<String> = {
        let st = run.hub.st.lock().unwrap();
        let t = st.subtasks.iter().find(|t| t.def.id == subtask)?;
        t.outputs.iter().filter(|a| a.seq < e.seq).map(|a| a.path.clone()).collect()
    };
    let texts = |k: &str| -> Vec<&str> { d[k].as_array().into_iter().flatten().filter_map(Value::as_str).collect() };
    let summary = d["summary"].as_str().unwrap_or_default();
    let summary = quoted_under(summary, lang);
    let mut msg = tr!(lang, "- [完成] {it}· {name}{summary}", "- [Done] {it} · {name}{summary}");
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
    let left: Vec<String> = texts("issues").into_iter().map(str::to_owned).collect();
    if !left.is_empty() {
        let left = run.issue_text(&left).replace('\n', "\n  ");
        msg.push_str(&tr!(
            lang,
            "\n  它写明的已知缺口，会原样告诉用户，不用为它们返工：\n  {left}",
            "\n  Known gaps it reported; the user is told of them as they are, and nothing has to be redone for them:\n  {left}"
        ));
    }
    if !outputs.is_empty() {
        let outputs = outputs.join(sep);
        msg.push_str(&tr!(lang, "\n  输出：{outputs}", "\n  Outputs: {outputs}"));
    }
    let gaps = texts("traceGaps");
    if !gaps.is_empty() {
        let gaps = gaps.join(lang.item_sep());
        msg.push_str(&tr!(
            lang,
            "\n  痕迹核对（和工作目录对不上）：{gaps}",
            "\n  Trace check (it and the working directory disagree): {gaps}"
        ));
    }
    for note in texts("traceNotes") {
        msg.push_str(&format!("\n  {note}"));
    }
    Some(msg)
}

/// A collaborator asking for its subtask to be split, with the subtasks it proposes, as older runs have it;
/// it is a question now.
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
            let s = quoted_under(&clip(s, INLINE_ITEM), lang);
            tr!(lang, "\n  已完成部分{s}", "\n  Done so far{s}")
        })
        .unwrap_or_default();
    let reason = quoted_under(&clip(d["reason"].as_str().unwrap_or(&e.text), INLINE_ITEM), lang);
    let items = quoted_under(&items.join("\n"), lang);
    tr!(
        lang,
        "- [请求拆分] {it}· {name}{reason}{completed}\n  建议拆出{items}",
        "- [Split requested] {it} · {name}{reason}{completed}\n  Proposed subtasks{items}"
    )
}

/// The number of the request of `d` in its run, as an entry adds it to the request's name; empty when it
/// has none.
fn numbered(run: &Run, d: &Value) -> String {
    let id = &run.hub.id;
    let n = run.runs().zip(d["key"].as_str()).and_then(|(runs, key)| runs.k.db.number_of(id, id, key).ok()?);
    n.map(|n| format!(" {}", number::named(n))).unwrap_or_default()
}

/// A collaborator's approval that waits for the lead: what it wants to do, and what may be answered.
fn approval_entry(lang: Lang, d: &Value, it: &str, name: &str, n: &str) -> String {
    let approval = Approval::of(d);
    let asks = quoted_under(&approval.as_read(d, lang), lang);
    let options: Vec<String> = permission::offered(&d["options"], lang)
        .into_iter()
        .filter(|o| !o.disabled(approval.hidden))
        .map(|o| o.label)
        .collect();
    let options = options.join(" / ");
    tr!(
        lang,
        "- [审批] {it}· {name} 等你决定{n}{asks}\n  选项：{options}。用 send 回答：to 写它的编号，text 开头写选哪一项。你定不了就不答，会转给用户。",
        "- [Approval] {it} · {name} waits for you to decide{n}{asks}\n  Options: {options}. Answer with send: its number in to, and text that begins with the option you pick. Leave it if you cannot decide; it goes to the user."
    )
}

/// A collaborator's question waiting for the lead, with its options.
fn question_entry(lang: Lang, e: &Event, d: &Value, it: &str, name: &str, n: &str) -> String {
    let options: Vec<String> = d["options"]
        .as_array()
        .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect())
        .unwrap_or_default();
    let mut question = d["question"].as_str().unwrap_or(&e.text).to_string();
    if !options.is_empty() {
        let options = options.join(" / ");
        question.push_str(&tr!(lang, "\n选项：{options}", "\nOptions: {options}"));
    }
    if let Some(r) = d["recommend"].as_str() {
        question.push_str(&tr!(lang, "\n建议：{r}", "\nRecommends: {r}"));
    }
    let question = quoted_under(&question, lang);
    tr!(
        lang,
        "- [提问] {it}· {name} 等你回答{n}{question}",
        "- [Question] {it} · {name} waits for your answer{n}{question}"
    )
}
