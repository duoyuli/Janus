//! What the lead does with a subtask that is on the board already: say something to it (`send`), which has
//! one that ended go on in its own session; have it redone by someone else, to other criteria or in a new
//! session (`orchestrate`, `redo`); and stop it (`stop`).

use crate::Runs;
use crate::attempts::session::*;
use crate::board::tools::*;
use crate::orchestrator::*;
use janus_base::lang::Lang;
use janus_base::tr;
use janus_base::zh;
use janus_model::quote::quoted;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::ev;
use janus_model::run::event_data::ReopenReason;
use janus_model::run::status::SubtaskStatus;
use janus_model::run::subtasks::{SubtaskDef, owns_clashes};
use janus_model::session::SessionKey;
use janus_model::session::delivery::Delivery;
use janus_model::session::message::{Upstream, UpstreamChange};
use janus_model::tools::common::{Addressee, SendArgs, StopArgs, read};
use janus_session::Ask;
use janus_session::Note;
use janus_session::Sender;
use janus_session::Steer;
use janus_session::acp::client::AcpConn;
use serde_json::Value;
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tokio::sync::mpsc;

/// One subtask to be done again, as `orchestrate` lists it in `redo` and `send` asks for one that ended.
pub struct Redo {
    pub id: String,
    pub session: SessionChoice,
    /// What the lead says of this round.
    pub note: String,
    /// Who it goes to instead of whoever had it.
    pub member: Option<String>,
    pub accept: Option<Vec<String>>,
    pub description: Option<String>,
}

impl Redo {
    /// The subtasks `args` of `orchestrate` list in `redo`, and what is wrong with how they are written.
    pub fn read(args: &Value, lang: Lang) -> (Vec<Redo>, Vec<String>) {
        let schema = &orchestration_schema(lang)["properties"]["redo"]["items"];
        let (mut all, mut errors): (Vec<Redo>, Vec<String>) = (vec![], vec![]);
        let items = match &args["redo"] {
            Value::Null => &[][..],
            Value::Array(items) => items,
            _ => return (all, vec![tr!(lang, "redo 要写成数组", "redo must be an array")]),
        };
        for (i, item) in items.iter().enumerate() {
            let text = |k: &str| item[k].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
            let n = i + 1;
            let Some(id) = text("id") else {
                errors.push(tr!(lang, "redo 第 {n} 项：缺少 id", "redo #{n}: id is missing"));
                continue;
            };
            errors.extend(unknown_fields(item, schema, &format!("redo {id}"), lang));
            if all.iter().any(|r| r.id == id) {
                errors.push(tr!(lang, "redo 里 {id} 写了两次", "redo lists {id} twice"));
                continue;
            }
            let session = text("session").and_then(|s| SessionChoice::parse(&s));
            if session.is_none() {
                errors.push(tr!(
                    lang,
                    "redo {id}：session 必填，写 continue 或 new",
                    "redo {id}: session is required, continue or new"
                ));
            }
            let note = text("note");
            if note.is_none() {
                errors.push(tr!(
                    lang,
                    "redo {id}：缺少 note，写明这一轮要做什么",
                    "redo {id}: note is missing; say what this round is to do"
                ));
            }
            let accept = item["accept"].is_array().then(|| strings(&item["accept"]));
            if accept.as_ref().is_some_and(Vec::is_empty) {
                errors.push(tr!(
                    lang,
                    "redo {id}：accept 不能是空数组，不填则沿用原来的",
                    "redo {id}: accept cannot be an empty array; leave it out to keep the current criteria"
                ));
            }
            let (Some(session), Some(note)) = (session, note) else { continue };
            let (member, description) = (text("member"), text("description"));
            all.push(Redo { id, session, note, member, accept, description });
        }
        (all, errors)
    }

    /// Who gets it from whoever has it now (`t`); `None` when that stays.
    fn given(&self, t: &Subtask) -> Option<&str> {
        self.member.as_deref().filter(|m| *m != t.member)
    }

    /// Why this cannot be done with the board as `st` has it, if so; `full` is how much of its context the
    /// session it goes back into has used, when that is too much.
    pub fn refused(&self, run: &Run, st: &RunSt, full: Option<f64>) -> Option<String> {
        let (lang, id) = (run.hub.lang, self.id.as_str());
        let Some(t) = st.subtasks.iter().find(|t| t.def.id == id) else { return Some(no_subtask(lang, id)) };
        if t.def.critique.is_some() {
            return Some(not_the_leads(lang, id));
        }
        let team = collaborators(run);
        if let Some(m) = self.member.as_deref().filter(|m| !team.iter().any(|c| c == m)) {
            let label = tr!(lang, "子任务 {id}", "Subtask {id}");
            return Some(not_collaborator(&label, m, &team, lang));
        }
        match self.given(t) {
            None if run.hub.member(&t.member).is_none() => {
                let choices = team.join(lang.list_sep());
                return Some(tr!(
                    lang,
                    "做 {id} 的人已经离开队伍：用 orchestrate 的 redo 交给别人，写明 member，可选：{choices}",
                    "Whoever did {id} left the team: give it to someone else with redo of orchestrate, naming member; choose from: {choices}"
                ));
            }
            None if !t.status().terminal() => {
                let status = t.status().label_in(lang);
                return Some(tr!(
                    lang,
                    "{id} 现在是「{status}」，还没有结束：要补充就用 send",
                    "{id} is {status} and has not ended: to add to it, use send"
                ));
            }
            Some(_) if t.status() == SubtaskStatus::Running => {
                return Some(tr!(
                    lang,
                    "{id} 正在执行，不能直接换人：先用 stop 停下它，再交给别人",
                    "{id} is running and cannot change hands: stop it with stop first, then give it to someone else"
                ));
            }
            Some(_) if self.session == SessionChoice::Continue => {
                return Some(tr!(
                    lang,
                    "{id} 换人做，回不到原来的会话：session 写 new，要那个人知道的写进 note",
                    "{id} goes to someone else, who cannot go back into the earlier session: make session new, with what they need to know in note"
                ));
            }
            None | Some(_) => {}
        }
        let (used, limit) = context_over(full?);
        Some(tr!(
            lang,
            "{id} 原来的会话上下文已用了 {used}（超过 {limit}），不能再接着用：用 orchestrate 的 redo 重做，session 写 new，note 里写清这一轮要知道的上下文",
            "{id}'s own session has used {used} of its context (over {limit}) and cannot go on: redo it with redo of orchestrate, session new, with the context this round needs in note"
        ))
    }
}

/// The subtasks that come back to work once those named `ids` do: they, and what was cancelled only
/// because of one of them (and theirs with them).
pub fn returning<'a>(st: &'a RunSt, ids: impl Iterator<Item = &'a str>) -> HashSet<&'a str> {
    let mut queue: Vec<&str> = ids.collect();
    let mut back: HashSet<&str> = queue.iter().copied().collect();
    while let Some(up) = queue.pop() {
        for t in st.subtasks.iter().filter(|t| t.skipped_because() == Some(up)) {
            if back.insert(&t.def.id) {
                queue.push(&t.def.id);
            }
        }
    }
    back
}

/// The first of `back` that owns files an open subtask it may run alongside does too: what
/// `orchestrate` checks of new ones, which a subtask handed out while this one was finished passed.
pub fn back_clash(st: &RunSt, back: &HashSet<&str>, lang: Lang) -> Option<String> {
    let open = st.subtasks.iter().filter(|t| !t.status().terminal() || back.contains(t.def.id.as_str()));
    let open: Vec<&SubtaskDef> = open.map(|t| &t.def).collect();
    let deps: HashMap<&str, &[String]> =
        st.subtasks.iter().map(|x| (x.def.id.as_str(), x.def.deps.as_slice())).collect();
    let (x, y, shared) = owns_clashes(&open, back, &deps).into_iter().next()?;
    let (one, other) = if back.contains(x) { (x, y) } else { (y, x) };
    let files = shared.join(lang.list_sep());
    Some(tr!(
        lang,
        "{one} 重新执行后会和还没结束的 {other} 同时改 {files}（都在两者的 owns 里）：等 {other} 结束后再返工，或者先取消它",
        "Run again, {one} would change {files} at the same time as {other}, which has not ended (both own them): rework it once {other} ends, or cancel {other} first"
    ))
}

/// The subtasks that took a finished subtask's result (they depend on it): the ones running now, with
/// their session channel, the ones between two attempts, and the ones already finished on it.
/// Changing that result, by `amend` or by sending the subtask back, leaves them on the
/// old one.
pub struct Takers {
    pub running: Vec<(String, String, mpsc::UnboundedSender<Steer>)>,
    /// Started on it, with no session open now (waiting to be tried again): the next attempt goes
    /// back into the old session, which has only the old result, so it is told with its notes.
    between: Vec<(String, String)>,
    pub done: Vec<String>,
}

impl Takers {
    pub fn of(st: &RunSt, subtask: &str) -> Takers {
        let downstream: Vec<&Subtask> =
            st.subtasks.iter().filter(|x| x.def.deps.iter().any(|d| d == subtask)).collect();
        Takers {
            running: downstream
                .iter()
                .filter_map(|x| {
                    st.sessions
                        .get(&SessionKey::subtask(&x.def.id))
                        .map(|s| (x.def.id.clone(), x.member.clone(), s.steer.clone()))
                })
                .collect(),
            between: downstream
                .iter()
                .filter(|x| {
                    x.attempts > 0
                        && matches!(x.status(), SubtaskStatus::Pending | SubtaskStatus::Running)
                        && !st.sessions.contains_key(&SessionKey::subtask(&x.def.id))
                })
                .map(|x| (x.def.id.clone(), x.member.clone()))
                .collect(),
            done: downstream
                .iter()
                .filter(|x| x.status() == SubtaskStatus::Succeeded)
                .map(|x| x.def.id.clone())
                .collect(),
        }
    }

    pub fn ids(running: &[(String, String, mpsc::UnboundedSender<Steer>)], lang: Lang) -> String {
        running.iter().map(|r| r.0.as_str()).collect::<Vec<_>>().join(lang.list_sep())
    }
}

impl Runs {
    /// The lead says something to subtask `to`, or answers the question or approval of that number: to one
    /// at work in its turn, to one that has not started when it does. One that ended goes on with it in its
    /// own session (`redo`). While a question of the subtask's is open this does not answer it, and what
    /// comes back says how to.
    // @project-doc docs/domains/20261223-runs.md#tools
    pub fn board_send(self: &Arc<Self>, run: &Arc<Run>, args: &Value) -> std::result::Result<String, String> {
        let lang = run.hub.lang;
        let args: SendArgs = read(args, lang)?;
        let text = args.text.trim();
        if text.is_empty() {
            return Err(tr!(lang, "text 不能为空", "text cannot be empty"));
        }
        let subtask = match args.addressee() {
            Addressee::Request(n) => return self.lead_answers(run, n, text),
            Addressee::Work(id) => id,
        };
        let (member, question, live) = {
            let st = run.hub.st.lock().unwrap();
            let Some(t) = st.subtasks.iter().find(|t| t.def.id == subtask) else {
                return Err(no_subtask(lang, subtask));
            };
            if t.def.critique.is_some() {
                return Err(not_the_leads(lang, subtask));
            }
            if t.status().terminal() || run.unassigned(t) {
                drop(st);
                return self.redo(
                    run,
                    &Redo {
                        id: subtask.to_string(),
                        session: SessionChoice::Continue,
                        note: text.to_string(),
                        member: None,
                        accept: None,
                        description: None,
                    },
                    None,
                );
            }
            let session = SessionKey::subtask(subtask);
            let question = st.pending.iter().find(|(_, p)| p.ask == Ask::Question && p.owner.session == session);
            let question = question.map(|(k, _)| k.clone());
            (t.member.clone(), question, st.sessions.get(&session).map(|s| s.steer.clone()))
        };
        let mut msg = self.sessions.post_message(run, Sender::Lead, &member, subtask, text, &[]);
        let Some(tx) = live else {
            msg.text = tr!(lang, "负责人：{text}", "The lead: {text}");
            self.sessions.route_message(run, &member, subtask, 0, &msg.id, Delivery::Next);
            run.hub.st.lock().unwrap().notes.entry(member.clone()).or_default().push(Note::new(msg, subtask));
            return Ok(tr!(
                lang,
                "{subtask} 现在没有在执行，{member} 开始做它时收到。",
                "{subtask} is not running now; {member} gets it when it starts on it."
            ));
        };
        msg.text = tr!(lang, "负责人说：\n{}", "The lead says:\n{}", quoted(text));
        tx.send(Steer::Redirect(msg)).map_err(|_| {
            tr!(
                lang,
                "{subtask} 的会话刚刚结束，没有送到：看它现在的状态再决定",
                "{subtask}'s session has just ended and this did not arrive: see where it stands, then decide"
            )
        })?;
        let mut said = tr!(lang, "已发给正在执行 {subtask} 的 {member}。", "Sent to {member}, working on {subtask}.");
        if let Some(key) = question {
            let n = self.sessions.named(&run.hub.id, &key);
            said.push_str(&tr!(
                lang,
                "这不算回答：它的提问 {n} 还在等你，要回答就把 to 写成 {n}。",
                " This is no answer: its question {n} still waits for you; to answer it, send to {n}."
            ));
        }
        Ok(said)
    }

    /// How much of its context the session `r` goes back into has used, when that is too much to go on:
    /// refused before anything is done, so the lead knows the next attempt would start without that
    /// context and writes what it needs into the note.
    pub fn redo_too_full(&self, run: &Run, r: &Redo) -> Option<f64> {
        match r.session {
            SessionChoice::Continue => {
                let sid = self.last_subtask_session(&run.hub.id, &r.id, &self.assignee(run, &r.id))?;
                self.session_too_full(run, &sid)
            }
            SessionChoice::New => None,
        }
    }

    /// Have an ended subtask done again with a full set of attempts: a failed or cancelled one, or a
    /// finished one sent back for rework; or give it to someone else, also one that has not started. The
    /// issues open in its work go with it. Subtasks blocked on it start once it succeeds.
    /// `call` is the `orchestrate` it is part of.
    // @project-doc docs/domains/20261223-runs.md#failures
    pub fn redo(self: &Arc<Self>, run: &Arc<Run>, r: &Redo, call: Option<&str>) -> std::result::Result<String, String> {
        let (lang, subtask) = (run.hub.lang, r.id.as_str());
        let full = self.redo_too_full(run, r);
        let given: Option<&str> = {
            let mut st = run.hub.st.lock().unwrap();
            if let Some(refused) = r.refused(run, &st, full) {
                return Err(refused);
            }
            if let Some(clash) = back_clash(&st, &returning(&st, std::iter::once(subtask)), lang) {
                return Err(clash);
            }
            let t = Run::subtask_mut(&mut st, subtask).expect("not refused");
            let given = r.given(t);
            // A new run of the subtask brings a new conclusion; earlier corrections were about the old one.
            let note = Some(r.note.clone());
            match given {
                Some(m) => t.give_to(m, note),
                None => {
                    let revised = r.description.is_some() || r.accept.is_some();
                    t.reopen(Reopen::Retry { session: r.session, note, revised });
                }
            }
            if let Some(d) = &r.description {
                t.def.description = d.clone();
            }
            if let Some(a) = &r.accept {
                t.def.accept = a.clone();
            }
            given
        };
        // What the lead's `stop` dropped only because of this one comes back with it (and theirs
        // with them); a subtask the lead cancelled by name stays cancelled.
        let mut revived: Vec<(String, String)> = vec![];
        {
            let mut st = run.hub.st.lock().unwrap();
            let mut queue = vec![subtask.to_string()];
            while let Some(up) = queue.pop() {
                for t in st.subtasks.iter_mut().filter(|t| t.skipped_because() == Some(up.as_str())) {
                    t.set_phase(SubtaskPhase::Pending);
                    t.retry_base = t.attempts;
                    revived.push((t.def.id.clone(), up.clone()));
                    queue.push(t.def.id.clone());
                }
            }
        }
        let reason = if given.is_some() { ReopenReason::Reassigned } else { ReopenReason::LeadRetry };
        let mut data = json!({ "reason": reason.as_str(), "session": r.session.as_str(), "note": r.note });
        if let Some(m) = given {
            data["member"] = json!(m);
        }
        if let Some(d) = &r.description {
            data["description"] = json!(d);
        }
        if let Some(a) = &r.accept {
            data["accept"] = json!(a);
        }
        if let Some(call) = call {
            data["call"] = json!(call);
        }
        let how = match r.session {
            SessionChoice::Continue => "在原会话中",
            SessionChoice::New => "在新会话中",
        };
        let given = given.map(|m| run.hub.member_name(m));
        let title = match &given {
            Some(name) => zh!("负责人把 {subtask} 交给 {name}"),
            None => format!("负责人要求 {subtask} {how}重新执行"),
        };
        self.sessions.emit(run, ev(EventKind::SubtaskReopened, Actor::Lead, title).subtask(subtask).data(data));
        for (id, up) in &revived {
            self.sessions.emit(
                run,
                ev(EventKind::SubtaskReopened, Actor::Janus, format!("{up} 重新执行，因它取消的 {id} 恢复等待"))
                    .subtask(id)
                    .data(json!({ "reason": ReopenReason::UpstreamRetry.as_str(), "upstream": up })),
            );
        }
        self.ensure_driver(run);
        run.wake.notify_one();
        let sep = lang.list_sep();
        let never_opened = r.session == SessionChoice::Continue
            && self.last_subtask_session(&run.hub.id, subtask, &self.assignee(run, subtask)).is_none();
        let mut reply = match (&given, r.session) {
            (Some(name), _) => tr!(
                lang,
                "{subtask} 交给了 {name}，在新会话里开始。",
                "{subtask} is {name}'s now and starts in a new session."
            ),
            (None, SessionChoice::Continue) if never_opened => tr!(
                lang,
                "{subtask} 重新开工。它之前没有开过会话，所以在新会话里开始。",
                "{subtask} starts again. It never opened a session, so it begins in a new one."
            ),
            (None, SessionChoice::Continue) => tr!(
                lang,
                "{subtask} 重新开工，在它原来的会话里接着做。",
                "{subtask} starts again and goes on in its own session."
            ),
            (None, SessionChoice::New) => {
                tr!(lang, "{subtask} 重新开工，在新会话里做。", "{subtask} starts again in a new session.")
            }
        };
        if !revived.is_empty() {
            let ids = revived.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>().join(sep);
            reply.push_str(&tr!(lang, "因它被取消的 {ids} 也恢复了。", " {ids}, cancelled because of it, are back."));
        }
        // What already took the old result: a running one is told the work under it is changing
        // (it may share files with the rework), a finished one is the lead's to redo or keep.
        let takers = Takers::of(&run.hub.st.lock().unwrap(), subtask);
        let heard = self.tell_takers(
            run,
            &takers,
            &Upstream { subtask: subtask.into(), change: UpstreamChange::Reworked },
            &tr!(
                lang,
                "上游子任务 {subtask} 正在返工，它的结果和改过的文件可能会变，用到时先读最新内容。必须等它返工完才能继续时，用 ask 问负责人。",
                "The upstream subtask {subtask} is being reworked; its result and the files it changed may change, so read the latest content where you use them. If you cannot go on until the rework is done, ask the lead with ask."
            ),
        );
        let Takers { running, done, .. } = takers;
        if !running.is_empty() {
            let ids = Takers::ids(&running, lang);
            reply.push_str(&tr!(
                lang,
                "{ids} 正在基于 {subtask} 的旧结果执行，已告诉它们上游在返工，它们可能和返工改同一批文件。",
                " {ids} are running on {subtask}'s old result and were told of the rework; they may change the same files as the rework."
            ));
        }
        reply.push_str(&heard);
        if !done.is_empty() {
            let ids = done.join(sep);
            reply.push_str(&tr!(
                lang,
                "{ids} 已经基于 {subtask} 的旧结果完成。",
                " {ids} already finished on {subtask}'s old result."
            ));
        }
        Ok(reply)
    }

    /// Tell the takers of a changed result: a running one in its turn, one between attempts with
    /// a note its next attempt reads. Returns what the lead is told about who heard.
    pub fn tell_takers(&self, run: &Arc<Run>, takers: &Takers, up: &Upstream, text: &str) -> String {
        let lang = run.hub.lang;
        let text = format!("[Janus] {text}");
        for (id, member, tx) in &takers.running {
            let msg = self.sessions.post_upstream(run, member, id, &text, up);
            let _ = tx.send(Steer::Redirect(msg));
        }
        for (id, member) in &takers.between {
            let msg = self.sessions.post_upstream(run, member, id, &text, up);
            self.sessions.route_message(run, member, id, 0, &msg.id, Delivery::Next);
            run.hub.st.lock().unwrap().notes.entry(member.clone()).or_default().push(Note::new(msg, id));
        }
        if takers.between.is_empty() {
            return String::new();
        }
        let ids = takers.between.iter().map(|b| b.0.as_str()).collect::<Vec<_>>().join(lang.list_sep());
        tr!(
            lang,
            "{ids} 在两次尝试之间，下次尝试开始时收到。",
            " {ids}, between attempts, get it when the next one starts."
        )
    }

    /// The lead drops a subtask it no longer needs; what depends on it is dropped too. One at work is
    /// stopped.
    pub fn board_stop(&self, run: &Arc<Run>, args: &Value) -> std::result::Result<String, String> {
        let lang = run.hub.lang;
        let args: StopArgs = read(args, lang)?;
        let (wanted, reason) = (args.id.trim(), args.reason.as_deref().unwrap_or_default().trim());
        let (dropped, conns) = {
            let mut st = run.hub.st.lock().unwrap();
            let Some(t) = st.subtasks.iter().find(|t| t.def.id == wanted) else {
                return Err(no_subtask(lang, wanted));
            };
            if t.def.critique.is_some() {
                return Err(not_the_leads(lang, wanted));
            }
            if matches!(t.status(), SubtaskStatus::Succeeded | SubtaskStatus::SkippedByDecision) {
                let status = t.status().label_in(lang);
                return Ok(tr!(
                    lang,
                    "{wanted} 现在是「{status}」，没有要停的。",
                    "{wanted} is {status}; there is nothing to stop."
                ));
            }
            let critiques = run.critiques.lock().unwrap();
            let mut dropped: Vec<(String, Option<String>)> = vec![];
            let mut queue: Vec<(String, Option<String>)> = vec![(wanted.to_string(), None)];
            while let Some((id, because)) = queue.pop() {
                let t = Run::subtask_mut(&mut st, &id).unwrap();
                if matches!(t.status(), SubtaskStatus::Succeeded | SubtaskStatus::SkippedByDecision)
                    || dropped.iter().any(|(d, _)| d == &id)
                {
                    continue;
                }
                t.set_phase(SubtaskPhase::SkippedByDecision { because: because.clone() });
                dropped.push((id.clone(), because));
                for d in st.subtasks.iter().filter(|x| critiques.builds_on(&x.def).contains(&id)) {
                    queue.push((d.def.id.clone(), Some(id.clone())));
                }
            }
            let conns: Vec<Arc<AcpConn>> = dropped
                .iter()
                .filter_map(|(id, _)| st.sessions.remove(&SessionKey::subtask(id)).map(|s| s.conn))
                .collect();
            drop(critiques);
            (dropped, conns)
        };
        for conn in conns {
            tokio::spawn(async move { conn.kill().await });
        }
        for (id, because) in &dropped {
            let text = match because {
                Some(dep) => format!("{id} 依赖的 {dep} 被负责人取消，一并取消"),
                None if reason.is_empty() => format!("负责人取消 {id}，没有写原因"),
                None => format!("负责人取消 {id}：{reason}"),
            };
            self.sessions.emit(
                run,
                ev(EventKind::SubtaskSkippedByDecision, Actor::Lead, text)
                    .subtask(id)
                    .data(json!({ "reason": reason, "dependency": because })),
            );
        }
        run.wake.notify_one();
        let others: Vec<&str> = dropped.iter().skip(1).map(|(id, _)| id.as_str()).collect();
        let mut said = tr!(lang, "已取消 {wanted}。", "Cancelled {wanted}.");
        if !others.is_empty() {
            let ids = others.join(lang.list_sep());
            said.push_str(&tr!(lang, "依赖它的 {ids} 一起取消。", " {ids}, which depend on it, are cancelled too."));
        }
        said.push_str(&tr!(
            lang,
            "已经改的留在工作目录里。之后又要做，用 send 发给 {wanted} 就接着做。",
            " What was changed stays in the working directory. If it is needed after all, send to {wanted} and it goes on."
        ));
        if reason.is_empty() {
            said.push_str(lang.pick("交付里会写「没有写原因」。", " The delivery will say that no reason was given."));
        }
        Ok(said)
    }
}

/// Critique `id` is Janus's: the lead reads what it finds, and does not direct it.
pub fn not_the_leads(lang: Lang, id: &str) -> String {
    tr!(
        lang,
        "{id} 是 Janus 安排的挑错，你不能指挥、重做、修订或取消它。对它发现的问题，用 send 让人改，或者用 issues 写明为什么不改。",
        "{id} is a critique Janus arranged; you cannot direct, redo, revise or cancel it. For what it found, have it fixed with send, or say with issues why it stays."
    )
}

/// A session's context share `ratio` and the limit for continuing in it, as percentages.
pub fn context_over(ratio: f64) -> (String, String) {
    (format!("{:.0}%", ratio * 100.0), format!("{:.0}%", CONTINUE_CONTEXT_LIMIT * 100.0))
}
