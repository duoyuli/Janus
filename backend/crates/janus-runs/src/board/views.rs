//! What the board shows a session about its subtasks: what `status` lists of them all, and one
//! in full. How one is being done is in `activity`.

use crate::Runs;
use crate::board::entries::*;
use crate::board::tools::no_subtask;
use crate::orchestrator::prompts::criteria;
use crate::orchestrator::*;
use janus_base::lang::Lang;
use janus_base::text::clip;
use janus_base::tr;
use janus_kernel::records::RecordsDb;
use janus_model::quote::quoted_under;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::run::critique::Critiques;
use janus_model::run::event_data::BoardPostKind;
use janus_model::run::issues::{Issue, Standing};
use janus_model::run::status::SubtaskStatus;
use janus_model::session::SessionKey;
use janus_session::action::By;
use serde_json::json;

impl Runs {
    /// Everything the board knows about one subtask, by id: what the board messages and handoffs only
    /// summarise. Its upstream and downstream subtasks are named, so a caller can follow the chain
    /// one subtask at a time.
    pub fn subtask_detail(&self, run: &Run, subtask: &str) -> std::result::Result<String, String> {
        let lang = run.hub.lang;
        let sep = lang.list_sep();
        let events = self.k.db.events(&run.hub.id, 0).map_err(|e| format!("{e:#}"))?;
        // The usage ledger is read-only and never a reason to fail: a subtask without usage still
        // answers, saying 「未上报」.
        let usage = janus_agents::usage::ledger(&events);
        let st = run.hub.st.lock().unwrap();
        let Some(t) = st.subtasks.iter().find(|t| t.def.id == subtask) else {
            return Err(no_subtask(lang, subtask));
        };
        let name = |member: &str| run.hub.member_name(member).to_string();
        let label = |id: &str| {
            let status = st
                .subtasks
                .iter()
                .find(|x| x.def.id == id)
                .map(|x| run.stands(x))
                .unwrap_or(lang.pick("不在看板上", "not on the board"));
            tr!(lang, "{id}（{status}）", "{id} ({status})")
        };
        let mine = |e: &&Event| e.subtask.as_deref() == Some(subtask);
        let (it, who, member, status, tried, description) = (
            titled(lang, subtask, &t.def.title),
            name(&t.member),
            &t.member,
            run.stands(t),
            t.attempts,
            &t.def.description,
        );
        let mut out = vec![
            tr!(
                lang,
                "子任务 {it}· 执行者 {who}（{member}）· {status} · 已尝试 {tried} 次",
                "Subtask {it} · assignee {who} ({member}) · {status} · {tried} attempts so far"
            ),
            tr!(lang, "描述：{description}", "Description: {description}"),
        ];
        let accept = criteria(&t.def.accept);
        out.push(tr!(lang, "验收标准：\n{accept}", "Acceptance criteria:\n{accept}"));
        if !t.def.owns.is_empty() {
            let owns = t.def.owns.join(sep);
            out.push(tr!(lang, "负责的文件：{owns}", "Owns: {owns}"));
        }
        if t.def.critiqued {
            out.push(lang.pick("完成后先挑错，再开始它的下游", "Critiqued before its downstream starts").to_string());
        }
        if let Some(c) = &t.def.continues {
            out.push(tr!(lang, "续接会话：{c}", "Continues the session of: {c}"));
        }
        let downstream: Vec<String> =
            st.subtasks.iter().filter(|x| x.def.deps.iter().any(|d| d == subtask)).map(|x| label(&x.def.id)).collect();
        if !t.def.deps.is_empty() {
            let up = t.def.deps.iter().map(|d| label(d)).collect::<Vec<_>>().join(sep);
            out.push(tr!(lang, "上游：{up}", "Upstream: {up}"));
        }
        if !downstream.is_empty() {
            let down = downstream.join(sep);
            out.push(tr!(lang, "下游：{down}", "Downstream: {down}"));
        }
        if let Some(r) = &t.result {
            let r = quoted_under(r, lang);
            out.push(tr!(lang, "结果{r}", "Result{r}"));
        }
        {
            let critiques = run.critiques.lock().unwrap();
            out.extend(issue_lines(&critiques, subtask, lang));
        }
        if !t.amendments.is_empty() {
            let amendments = quoted_under(&t.amendments.join("\n"), lang);
            out.push(tr!(
                lang,
                "负责人的修订（以此为准）{amendments}",
                "The lead's revisions (these stand){amendments}"
            ));
        }
        if let Some(e) = events
            .iter()
            .rev()
            .filter(mine)
            .find(|e| e.kind() == EventKind::AttemptFailed)
            .filter(|_| t.status() != SubtaskStatus::Succeeded)
        {
            let error = e.data.as_ref().and_then(|d| d["error"].as_str()).unwrap_or(&e.text);
            out.push(tr!(lang, "最近一次尝试失败：{error}", "Last failed attempt: {error}"));
        }
        let files = st.traces.files(subtask);
        if !files.is_empty() {
            let files = run.tree.all_said(&files).join(sep);
            out.push(tr!(lang, "改过的文件：{files}", "Files changed: {files}"));
        }
        if let Some(s) = t.success_seq() {
            let note = janus_model::run::traces::stale_note(&run.tree, &st.traces.edited_after(subtask, s), lang);
            if !note.is_empty() {
                out.push(note);
            }
        }
        if let Some(gaps) = events
            .iter()
            .rev()
            .filter(mine)
            .find(|e| e.kind() == EventKind::SubtaskSucceeded)
            .filter(|_| t.status() == SubtaskStatus::Succeeded)
            .and_then(|e| e.data.as_ref()?["traceGaps"].as_array().cloned())
            .filter(|g| !g.is_empty())
        {
            let gaps = gaps.iter().filter_map(|g| g.as_str()).map(|g| format!("- {g}")).collect::<Vec<_>>().join("\n");
            out.push(tr!(
                lang,
                "痕迹核对（结果和工作目录对不上的地方）：\n{gaps}",
                "Trace check (where the result and the working directory disagree):\n{gaps}"
            ));
        }
        if t.status() == SubtaskStatus::Succeeded {
            out.extend(t.trace_notes.iter().cloned());
        }
        let arts: Vec<String> = t.outputs.iter().map(|a| a.path.clone()).collect();
        if !arts.is_empty() {
            let arts = arts.join(sep);
            out.push(tr!(lang, "输出：{arts}", "Outputs: {arts}"));
        }
        let talk: Vec<String> = events
            .iter()
            .filter(|e| mine(e) || conflict_found_by_other(e, subtask))
            .filter_map(|e| talk_line(e, subtask, lang))
            .collect();
        if !talk.is_empty() {
            let talk = talk.join("\n");
            out.push(tr!(lang, "看板记录：\n{talk}", "On the board:\n{talk}"));
        }
        out.extend(usage.subtask_lines(subtask, &Self::usage_names(run), lang));
        Ok(out.join("\n"))
    }

    /// The subtasks on the board and what was written to it lately: for the lead (`me` none) all of them, with who
    /// waits for its answer; for a collaborator the others, and how they relate to its own (upstream,
    /// downstream, the same files).
    pub fn board_subtasks(&self, run: &Run, me: Option<&str>) -> std::result::Result<String, String> {
        let lang = run.hub.lang;
        let sep = lang.list_sep();
        let events = self.k.db.events(&run.hub.id, 0).map_err(|e| format!("{e:#}"))?;
        let st = run.hub.st.lock().unwrap();
        let deps: Vec<String> =
            st.subtasks.iter().find(|t| Some(t.def.id.as_str()) == me).map(|t| t.def.deps.clone()).unwrap_or_default();
        let my_files = me.map(|me| st.traces.files(me)).unwrap_or_default();
        let asks = |t: &Subtask| {
            let session = SessionKey::subtask(&t.def.id);
            let mut keys: Vec<String> =
                st.pending.iter().filter(|(_, p)| p.owner.session == session).map(|(k, _)| k.clone()).collect();
            keys.sort();
            keys.iter().map(|k| self.sessions.named(&run.hub.id, k)).collect::<Vec<_>>().join(sep)
        };
        let lines: Vec<String> = st
            .subtasks
            .iter()
            .filter(|t| Some(t.def.id.as_str()) != me)
            .map(|t| {
                let mut tags = vec![];
                if deps.contains(&t.def.id) {
                    tags.push(lang.pick("你的上游", "your upstream").to_string());
                }
                if me.is_none() {
                    let asks = asks(t);
                    if !asks.is_empty() {
                        tags.push(tr!(lang, "{asks} 还没有回答", "{asks} not answered yet"));
                    }
                }
                if t.def.deps.iter().any(|d| Some(d.as_str()) == me) {
                    tags.push(lang.pick("依赖你", "depends on you").to_string());
                }
                let theirs = st.traces.files(&t.def.id);
                let common = run.tree.all_said(theirs.intersection(&my_files));
                if !t.def.owns.is_empty() && !t.status().terminal() {
                    let owns = t.def.owns.join(sep);
                    tags.push(tr!(lang, "负责 {owns}", "owns {owns}"));
                }
                if !common.is_empty() {
                    let common = common.join(sep);
                    tags.push(tr!(lang, "和你都改了 {common}", "changed {common}, as you did"));
                } else if t.status() == SubtaskStatus::Running && !theirs.is_empty() {
                    let files = run.tree.all_said(theirs.iter().take(5)).join(sep);
                    tags.push(tr!(lang, "改过 {files}", "changed {files}"));
                }
                if let Some(s) = t.success_seq() {
                    let stale = st.traces.edited_after(&t.def.id, s);
                    if !stale.is_empty() {
                        let files = run.tree.all_said(stale.iter().map(|(p, _)| p)).join(sep);
                        tags.push(tr!(
                            lang,
                            "完成后 {files} 又被改过，结论可能已过期",
                            "{files} changed again after it finished; its conclusion may be out of date"
                        ));
                    }
                }
                let who = run.hub.member_name(&t.member);
                let (it, status) = (titled(lang, &t.def.id, &t.def.title), run.stands(t));
                let tags = if tags.is_empty() { String::new() } else { format!(" · {}", tags.join(" · ")) };
                tr!(lang, "- {it}· {who} · {status}{tags}", "- {it} · {who} · {status}{tags}")
            })
            .collect();
        let posts: Vec<String> = events
            .iter()
            .filter(|e| e.kind() == EventKind::BoardPosted && (me.is_none() || e.subtask.as_deref() != me))
            .rev()
            .take(5)
            .map(|e| {
                let subtask = e.subtask.as_deref().unwrap_or("?");
                let text = clip(e.data.as_ref().and_then(|d| d["text"].as_str()).unwrap_or(&e.text), INLINE_ITEM);
                format!("- {subtask}{}", quoted_under(&text, lang))
            })
            .collect();
        let lines = if lines.is_empty() { lang.pick("（没有）", "(none)").into() } else { lines.join("\n") };
        let posts = if posts.is_empty() {
            String::new()
        } else {
            let posts = posts.join("\n");
            tr!(lang, "\n\n最近写回看板的内容：\n{posts}", "\n\nRecently written to the board:\n{posts}")
        };
        Ok(match me {
            Some(_) => {
                tr!(lang, "看板上的其他子任务：\n{lines}{posts}", "Other subtasks on the board:\n{lines}{posts}")
            }
            None => tr!(lang, "看板上的子任务：\n{lines}{posts}", "Subtasks on the board:\n{lines}{posts}"),
        })
    }
}

/// The issues in `subtask`'s work, resolved ones as well; for a critique, the ones it found.
fn issue_lines(critiques: &Critiques, subtask: &str, lang: Lang) -> Option<String> {
    let about = |i: &&Issue| [&i.subtask, &i.critique].contains(&&Some(subtask.to_string()));
    let lines: Vec<String> = critiques
        .issues
        .all()
        .iter()
        .filter(about)
        .map(|i| {
            let (id, stands, what, basis) = (&i.id, stands(i, lang), &i.what, &i.basis);
            let said = quoted_under(&tr!(lang, "{what}\n依据：{basis}", "{what}\nBasis: {basis}"), lang);
            tr!(lang, "- {id}（{stands}）{said}", "- {id} ({stands}){said}")
        })
        .collect();
    let lines = (!lines.is_empty()).then(|| lines.join("\n"))?;
    Some(tr!(lang, "问题：\n{lines}", "Issues:\n{lines}"))
}

/// Where an issue stands, in a word.
pub fn stands(i: &Issue, lang: Lang) -> &'static str {
    match i.standing() {
        Standing::Resolved => lang.pick("已解决", "resolved"),
        Standing::Accepted => lang.pick("用户已接受", "accepted by the user"),
        Standing::Known => lang.pick("已知缺口，会告诉用户", "known gap, the user is told"),
        Standing::Declined => lang.pick("没解决，写明不改", "unresolved, stays as it is"),
        Standing::Reworked => Issue::reworked_words(lang),
        Standing::Open => lang.pick("没解决", "unresolved"),
    }
}

/// A conflict another subtask's edit found with `subtask`: recorded on that one, seen on both.
fn conflict_found_by_other(e: &Event, subtask: &str) -> bool {
    e.kind() == EventKind::SubtaskConflict
        && e.data.as_ref().is_some_and(|d| d["byLead"] != true && d["other"] == subtask)
}

/// One entry of the board about `subtask`, as its detail lists it; none for an event the board
/// does not show.
fn talk_line(e: &Event, subtask: &str, lang: Lang) -> Option<String> {
    let sep = lang.list_sep();
    let theirs = conflict_found_by_other(e, subtask);
    let mut d = e.data.clone().unwrap_or_default();
    if theirs {
        d["other"] = json!(e.subtask.clone().unwrap_or_default());
    }
    let paths = d["paths"].as_array().into_iter().flatten().filter_map(|p| p.as_str()).collect::<Vec<_>>().join(sep);
    let other = d["other"].as_str().unwrap_or("?");
    match e.kind() {
        EventKind::BoardPosted => {
            let (label, text) = (BoardPostKind::of(&d).label(lang), d["text"].as_str().unwrap_or(&e.text));
            Some(format!("- [{label}]{}", quoted_under(text, lang)))
        }
        EventKind::QuestionAsked => {
            let q = d["question"].as_str().unwrap_or(&e.text);
            let q = quoted_under(q, lang);
            Some(tr!(lang, "- [提问]{q}", "- [Question]{q}"))
        }
        EventKind::QuestionAnswered => {
            let a = d["answer"].as_str().unwrap_or(&e.text);
            if e.actor() == Actor::User && !By::agent_said(&d) {
                return Some(tr!(lang, "- [用户的回答] {a}", "- [The user's answer] {a}"));
            }
            let a = quoted_under(a, lang);
            Some(tr!(lang, "- [回答]{a}", "- [Answer]{a}"))
        }
        EventKind::SubtaskConflict if d["byLead"] == true => Some(tr!(
            lang,
            "- [冲突] 负责人改了这个子任务的文件：{paths}",
            "- [Conflict] The lead changed this subtask's files: {paths}"
        )),
        EventKind::SubtaskConflict if d["owned"] == true && theirs => Some(tr!(
            lang,
            "- [越界] {other} 改了这个子任务负责的 {paths}",
            "- [Out of scope] {other} changed {paths}, which this subtask owns"
        )),
        EventKind::SubtaskConflict if d["owned"] == true => Some(tr!(
            lang,
            "- [越界] 改了 {other} 负责的 {paths}",
            "- [Out of scope] Changed {paths}, which {other} owns"
        )),
        EventKind::SubtaskConflict => Some(tr!(
            lang,
            "- [冲突] 和 {other} 同时改了 {paths}",
            "- [Conflict] Changed {paths} at the same time as {other}"
        )),
        EventKind::SubtaskSplitRequested => {
            let reason = d["reason"].as_str().unwrap_or(&e.text);
            let n = d["subtasks"].as_array().map(Vec::len).unwrap_or(0);
            let reason = quoted_under(reason, lang);
            Some(tr!(
                lang,
                "- [请求拆分，建议 {n} 个子任务]{reason}",
                "- [Split requested, {n} subtasks proposed]{reason}"
            ))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn event(kind: &str, subtask: &str, data: Value) -> Event {
        Event {
            owner: janus_model::record::LogOwner::Run,
            record_id: "r".into(),
            seq: 1,
            ts: 1,
            kind: kind.into(),
            actor: "m1".into(),
            to: None,
            subtask: Some(subtask.into()),
            attempt: None,
            text: "said".into(),
            data: Some(data),
        }
    }

    /// The board's record of a subtask names what each entry was; a conflict reads from the side
    /// that sees it, and one another subtask's edit found shows on this one too.
    #[test]
    fn the_board_record_reads_each_entry_from_this_subtask() {
        let line = |e: Event| talk_line(&e, "T1", Lang::En);
        let paths = json!(["a.rs", "b.rs"]);
        assert_eq!(
            line(event("question.asked", "T1", json!({ "question": "Why?" }))).as_deref(),
            Some("- [Question]:\n  > Why?")
        );
        assert_eq!(
            line(event("question.answered", "T1", json!({ "answer": "Because" }))).as_deref(),
            Some("- [Answer]:\n  > Because")
        );
        let split = event("subtask.split_requested", "T1", json!({ "reason": "Too big", "subtasks": [{}, {}] }));
        assert_eq!(line(split).as_deref(), Some("- [Split requested, 2 subtasks proposed]:\n  > Too big"));
        let by_lead = event("subtask.conflict", "T1", json!({ "byLead": true, "paths": paths }));
        assert_eq!(line(by_lead).as_deref(), Some("- [Conflict] The lead changed this subtask's files: a.rs, b.rs"));
        let same_time = event("subtask.conflict", "T1", json!({ "other": "T2", "paths": paths }));
        assert_eq!(line(same_time).as_deref(), Some("- [Conflict] Changed a.rs, b.rs at the same time as T2"));
        let mine_out = event("subtask.conflict", "T1", json!({ "other": "T2", "owned": true, "paths": paths }));
        assert_eq!(line(mine_out).as_deref(), Some("- [Out of scope] Changed a.rs, b.rs, which T2 owns"));
        let theirs = event("subtask.conflict", "T2", json!({ "other": "T1", "owned": true, "paths": paths }));
        assert!(conflict_found_by_other(&theirs, "T1") && !conflict_found_by_other(&theirs, "T2"));
        assert_eq!(line(theirs).as_deref(), Some("- [Out of scope] T2 changed a.rs, b.rs, which this subtask owns"));
        let lead_found = event("subtask.conflict", "T2", json!({ "other": "T1", "byLead": true }));
        assert!(!conflict_found_by_other(&lead_found, "T1"), "the lead's edit is the lead's, not T2's");
        assert_eq!(line(event("tool.call", "T1", json!({}))), None);
    }

    /// A subtask's detail lists the issues found in its work with where each stands; a critique's,
    /// the ones it found. Why one stays as it is is not in it: that goes to the person.
    #[test]
    fn a_subtask_lists_its_issues() {
        let mut log = janus_model::testkit::Log::default();
        for (id, subtask) in [("I1", "T1"), ("I2", "T1"), ("I3", "T2")] {
            let data = json!({ "id": id, "kind": "fault", "what": format!("{id} is wrong"), "basis": "run it", "subtask": subtask, "critique": "C1" });
            log.add(janus_model::testkit::ev("issue.raised").data(data));
        }
        log.add(janus_model::testkit::ev("issue.resolved").data(json!({ "id": "I1", "critique": "C2" })));
        log.add(janus_model::testkit::ev("issue.declined").data(json!({ "id": "I2", "reason": "by design" })));
        let critiques = Critiques::of(&log.events);
        assert_eq!(
            issue_lines(&critiques, "T1", Lang::En).unwrap(),
            "Issues:\n- I1 (resolved):\n  > I1 is wrong\n  > Basis: run it\n- I2 (unresolved, stays as it is):\n  > I2 is wrong\n  > Basis: run it"
        );
        assert_eq!(issue_lines(&critiques, "C1", Lang::En).unwrap().lines().count(), 10);
        assert_eq!(issue_lines(&critiques, "T3", Lang::En), None);
    }
}
