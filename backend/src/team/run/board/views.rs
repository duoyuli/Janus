//! What the board shows a session about its subtasks: one subtask in full (`board` with `subtask`),
//! and a collaborator's view of the others (`board`).

use crate::team::run::Runs;
use crate::team::run::board::entries::*;
use crate::team::run::board::tools::no_subtask;
use crate::team::run::orchestrator::*;
use janus_base::lang::Lang;
use janus_base::text::clip;
use janus_base::tr;
use janus_kernel::records::RecordsDb;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::run::event_data::BoardPostKind;
use janus_model::run::evidence::Summary;
use janus_model::run::status::SubtaskStatus;
use serde_json::Value;
use serde_json::json;

impl Runs {
    /// Everything the board knows about one subtask, by id: what the board messages and handoffs only
    /// summarise. Its upstream and downstream subtasks are named, so a caller can follow the chain
    /// one subtask at a time.
    // @project-doc docs/interfaces/20261031-board_mcp.md#task_detail
    pub(crate) fn subtask_detail(&self, run: &Run, subtask: &str) -> std::result::Result<String, String> {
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
                .map(|x| x.status().label_in(lang))
                .unwrap_or(lang.pick("不在看板上", "not on the board"));
            tr!(lang, "{id}（{status}）", "{id} ({status})")
        };
        let mine = |e: &&Event| e.subtask.as_deref() == Some(subtask);
        let (it, who, member, status, tried, description) = (
            titled(lang, subtask, &t.def.title),
            name(&t.member),
            &t.member,
            t.status().label_in(lang),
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
        let accept = bullets(&t.def.accept, "");
        out.push(tr!(lang, "验收标准：\n{accept}", "Acceptance criteria:\n{accept}"));
        if !t.def.owns.is_empty() {
            let owns = t.def.owns.join(sep);
            out.push(tr!(lang, "负责的文件：{owns}", "Owns: {owns}"));
        }
        if let Some(v) = &t.def.verifies {
            out.push(tr!(lang, "独立验证：{v}", "Independently verifies: {v}"));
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
            out.extend(result_lines(t, r, lang));
        }
        out.extend(verifier_lines(&st, &events, subtask, lang));
        if !t.amendments.is_empty() {
            let amendments = t.amendments.join(lang.item_sep());
            out.push(tr!(
                lang,
                "负责人的修订（以此为准）：{amendments}",
                "The lead's revisions (these stand): {amendments}"
            ));
        }
        if let Some(v) = verification_output(&events, subtask).filter(|_| t.status() != SubtaskStatus::Succeeded) {
            out.push(tr!(lang, "最近一次没通过验收核对：\n{v}", "Last failed acceptance check:\n{v}"));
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
            let files = files.into_iter().collect::<Vec<_>>().join(sep);
            out.push(tr!(lang, "改过的文件：{files}", "Files changed: {files}"));
        }
        if let Some(s) = t.success_seq() {
            let note = janus_model::run::traces::stale_note(&st.traces.edited_after(subtask, s), lang);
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

    /// A collaborator's view of the rest of the board: the other subtasks, how they relate to its
    /// own (upstream, downstream, the same files) and what they wrote back lately. With `subtask`,
    /// the full detail of that one.
    // @project-doc docs/interfaces/20261031-board_mcp.md#peers
    pub(crate) fn board_peers(&self, run: &Run, me: &str, args: &Value) -> std::result::Result<String, String> {
        if let Some(t) = args["subtask"].as_str().map(str::trim).filter(|t| !t.is_empty()) {
            return self.subtask_detail(run, t);
        }
        let lang = run.hub.lang;
        let sep = lang.list_sep();
        let events = self.k.db.events(&run.hub.id, 0).map_err(|e| format!("{e:#}"))?;
        let st = run.hub.st.lock().unwrap();
        let deps: Vec<String> =
            st.subtasks.iter().find(|t| t.def.id == me).map(|t| t.def.deps.clone()).unwrap_or_default();
        let my_files = st.traces.files(me);
        let lines: Vec<String> = st
            .subtasks
            .iter()
            .filter(|t| t.def.id != me)
            .map(|t| {
                let mut tags = vec![];
                if deps.contains(&t.def.id) {
                    tags.push(lang.pick("你的上游", "your upstream").to_string());
                }
                if t.def.deps.iter().any(|d| d == me) {
                    tags.push(lang.pick("依赖你", "depends on you").to_string());
                }
                let theirs = st.traces.files(&t.def.id);
                let common: Vec<String> = theirs.intersection(&my_files).cloned().collect();
                if !t.def.owns.is_empty() && !t.status().terminal() {
                    let owns = t.def.owns.join(sep);
                    tags.push(tr!(lang, "负责 {owns}", "owns {owns}"));
                }
                if !common.is_empty() {
                    let common = common.join(sep);
                    tags.push(tr!(lang, "和你都改了 {common}", "changed {common}, as you did"));
                } else if t.status() == SubtaskStatus::Running && !theirs.is_empty() {
                    let files = theirs.iter().take(5).cloned().collect::<Vec<_>>().join(sep);
                    tags.push(tr!(lang, "改过 {files}", "changed {files}"));
                }
                if let Some(s) = t.success_seq() {
                    let stale = st.traces.edited_after(&t.def.id, s);
                    if !stale.is_empty() {
                        let files = stale.iter().map(|(p, _)| p.as_str()).collect::<Vec<_>>().join(sep);
                        tags.push(tr!(
                            lang,
                            "完成后 {files} 又被改过，结论可能已过期",
                            "{files} changed again after it finished; its conclusion may be out of date"
                        ));
                    }
                }
                let who = run.hub.member_name(&t.member);
                let (it, status) = (titled(lang, &t.def.id, &t.def.title), t.status().label_in(lang));
                let tags = if tags.is_empty() { String::new() } else { format!(" · {}", tags.join(" · ")) };
                tr!(lang, "- {it}· {who} · {status}{tags}", "- {it} · {who} · {status}{tags}")
            })
            .collect();
        let posts: Vec<String> = events
            .iter()
            .filter(|e| e.kind() == EventKind::BoardPosted && e.subtask.as_deref() != Some(me))
            .rev()
            .take(5)
            .map(|e| {
                let subtask = e.subtask.as_deref().unwrap_or("?");
                let text = clip(e.data.as_ref().and_then(|d| d["text"].as_str()).unwrap_or(&e.text), INLINE_ITEM);
                tr!(lang, "- {subtask}：{text}", "- {subtask}: {text}")
            })
            .collect();
        let lines = if lines.is_empty() { lang.pick("（没有）", "(none)").into() } else { lines.join("\n") };
        let posts = if posts.is_empty() {
            String::new()
        } else {
            let posts = posts.join("\n");
            tr!(lang, "\n\n最近写回看板的内容：\n{posts}", "\n\nRecently written to the board:\n{posts}")
        };
        Ok(tr!(lang, "看板上的其他子任务：\n{lines}{posts}", "Other subtasks on the board:\n{lines}{posts}"))
    }
}

/// Each item on its own line after a dash, indented by `indent`.
fn bullets(items: &[String], indent: &str) -> String {
    items.iter().map(|x| format!("{indent}- {x}")).collect::<Vec<_>>().join("\n")
}

/// What a subtask handed in: its summary and verdict, its handoff, its checks against its
/// criteria, and the evidence and risks it reported.
fn result_lines(t: &Subtask, r: &SubtaskResult, lang: Lang) -> Vec<String> {
    let mut out = vec![];
    let summary = &r.summary;
    out.push(tr!(lang, "结果：{summary}", "Result: {summary}"));
    if let Some(vd) = t.verdict() {
        let label = vd.label_in(lang);
        out.push(tr!(lang, "验证判定：{label}", "Verdict: {label}"));
    }
    if let Some(h) = &r.handoff {
        out.push(tr!(lang, "交接说明：{h}", "Handoff: {h}"));
    }
    let totals = Summary::of_in(&t.def.accept, &r.checks, lang);
    let (passed, criteria) = (totals.passed, totals.criteria);
    let checks = r.checks.iter().map(|c| format!("\n  {}", c.line(lang))).collect::<String>();
    out.push(tr!(
        lang,
        "逐条验收（{criteria} 条，通过 {passed} 条）：{checks}",
        "Checks ({criteria} criteria, {passed} passed):{checks}"
    ));
    out.extend(totals.method_lines(&totals.reminders.join(lang.item_sep()), lang));
    if !r.evidence.is_empty() {
        let evidence = bullets(&r.evidence, "");
        out.push(tr!(lang, "其他证据：\n{evidence}", "Other evidence:\n{evidence}"));
    }
    if !r.risks.is_empty() {
        let risks = bullets(&r.risks, "");
        out.push(tr!(lang, "风险：\n{risks}", "Risks:\n{risks}"));
    }
    out
}

/// Those who verified `subtask` independently: their own conclusion, kept apart from the
/// evidence the executor reported.
fn verifier_lines(st: &RunState, events: &[Event], subtask: &str, lang: Lang) -> Vec<String> {
    let mut out = vec![];
    for v in st.subtasks.iter().filter(|v| v.def.verifies.as_deref() == Some(subtask)) {
        let verdict_tag = v
            .verdict()
            .map(|vd| {
                let label = vd.label_in(lang);
                tr!(lang, " · 判定「{label}」", " · verdict \"{label}\"")
            })
            .unwrap_or_default();
        let (id, status) = (&v.def.id, v.status().label_in(lang));
        out.push(tr!(
            lang,
            "独立验证 {id}：{status}{verdict_tag}",
            "Independent verification {id}: {status}{verdict_tag}"
        ));
        if let Some(r) = &v.result {
            out.push(format!("  {}", r.summary));
            for c in &r.checks {
                out.push(format!("  {}", c.line(lang)));
            }
            if !r.evidence.is_empty() {
                let evidence = bullets(&r.evidence, "  ");
                out.push(tr!(lang, "  独立证据：\n{evidence}", "  Its own evidence:\n{evidence}"));
            }
        }
        if let Some(f) = verification_output(events, &v.def.id).filter(|_| v.status() != SubtaskStatus::Succeeded) {
            out.push(tr!(lang, "  没通过核对：\n{f}", "  Failed its check:\n{f}"));
        }
    }
    out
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
            Some(format!("- [{label}] {text}"))
        }
        EventKind::QuestionAsked => {
            let q = d["question"].as_str().unwrap_or(&e.text);
            Some(tr!(lang, "- [提问] {q}", "- [Question] {q}"))
        }
        EventKind::QuestionAnswered => {
            let a = d["answer"].as_str().unwrap_or(&e.text);
            Some(tr!(lang, "- [回答] {a}", "- [Answer] {a}"))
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
            Some(tr!(
                lang,
                "- [请求拆分] {reason}（建议 {n} 个子任务）",
                "- [Split requested] {reason} ({n} subtasks proposed)"
            ))
        }
        _ => None,
    }
}

/// Why `subtask`'s last result did not pass its acceptance check, one line per gap; none once a later
/// result passed or the subtask was sent back. Read from the events, so a restart keeps it.
fn verification_output(events: &[Event], subtask: &str) -> Option<String> {
    let last = events.iter().rev().filter(|e| e.subtask.as_deref() == Some(subtask)).find(|e| {
        matches!(e.kind(), EventKind::VerificationFailed | EventKind::VerificationPassed | EventKind::SubtaskReopened)
    })?;
    let failures =
        last.data.as_ref().filter(|_| last.kind() == EventKind::VerificationFailed)?["failures"].as_array()?;
    Some(failures.iter().filter_map(Value::as_str).map(|f| format!("- {f}")).collect::<Vec<_>>().join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_model::run::subtasks::SubtaskDef;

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

    /// What a subtask handed in reads as its summary, its checks against its criteria with the
    /// count passed, then its other evidence and its risks, each as a list.
    #[test]
    fn a_result_lists_its_checks_evidence_and_risks() {
        let def: SubtaskDef = serde_json::from_value(json!({
            "id": "T1", "title": "Build", "accept": ["tests pass", "docs updated"],
        }))
        .unwrap();
        let t = Subtask::new(def, "m1".into(), 1);
        let r = SubtaskResult {
            summary: "Built it".into(),
            handoff: Some("See NOTES.md".into()),
            evidence: vec!["cargo test".into()],
            risks: vec!["slow".into(), "untested on Linux".into()],
            checks: vec![janus_model::run::evidence::Check::from_json(&json!({
                "criterion": "tests pass", "passed": true, "evidence": "cargo test", "method": "test",
            }))],
            ..Default::default()
        };
        let lines = result_lines(&t, &r, Lang::En);
        assert_eq!(lines[0], "Result: Built it");
        assert_eq!(lines[1], "Handoff: See NOTES.md");
        assert!(lines[2].starts_with("Checks (2 criteria, 1 passed):\n  "), "{lines:?}");
        assert!(lines.contains(&"Other evidence:\n- cargo test".to_string()), "{lines:?}");
        assert_eq!(lines.last().map(String::as_str), Some("Risks:\n- slow\n- untested on Linux"));
        let bare = result_lines(&t, &SubtaskResult { summary: "x".into(), ..Default::default() }, Lang::Zh);
        assert!(
            bare.iter().all(|l| !l.starts_with("其他证据") && !l.starts_with("风险") && !l.starts_with("交接")),
            "{bare:?}"
        );
        assert_eq!(bullets(&["a".into(), "b".into()], "  "), "  - a\n  - b");
    }

    /// The board's record of a subtask names what each entry was; a conflict reads from the side
    /// that sees it, and one another subtask's edit found shows on this one too.
    #[test]
    fn the_board_record_reads_each_entry_from_this_subtask() {
        let line = |e: Event| talk_line(&e, "T1", Lang::En);
        let paths = json!(["a.rs", "b.rs"]);
        assert_eq!(
            line(event("question.asked", "T1", json!({ "question": "Why?" }))).as_deref(),
            Some("- [Question] Why?")
        );
        assert_eq!(
            line(event("question.answered", "T1", json!({ "answer": "Because" }))).as_deref(),
            Some("- [Answer] Because")
        );
        let split = event("subtask.split_requested", "T1", json!({ "reason": "Too big", "subtasks": [{}, {}] }));
        assert_eq!(line(split).as_deref(), Some("- [Split requested] Too big (2 subtasks proposed)"));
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

    /// Each subtask verifying this one adds its status and verdict, its own summary, checks and
    /// evidence; one that did not succeed also says what failed its check. Others add nothing.
    #[test]
    fn each_verification_of_a_subtask_says_how_it_went() {
        let def = |id: &str, verifies: &str| -> SubtaskDef {
            serde_json::from_value(json!({ "id": id, "title": id, "verifies": verifies })).unwrap()
        };
        let mut approved = Subtask::new(def("V1", "T1"), "m2".into(), 1);
        approved.phase = SubtaskPhase::Succeeded { seq: Some(3) };
        approved.result = Some(SubtaskResult {
            summary: "Reproduced it".into(),
            evidence: vec!["python3 calc.py".into()],
            verdict: Some(janus_model::run::evidence::SaidVerdict::Known(
                janus_model::run::evidence::Verdict::Approved,
            )),
            ..Default::default()
        });
        let mut failed = Subtask::new(def("V2", "T1"), "m3".into(), 1);
        failed.phase = SubtaskPhase::Failed;
        let other = Subtask::new(def("V3", "T9"), "m3".into(), 1);
        let st = RunState { subtasks: vec![approved, failed, other], ..Default::default() };
        let events = [
            event("verification.failed", "V2", json!({ "failures": ["make check exited 2"] })),
            event("verification.failed", "V1", json!({ "failures": ["not shown: V1 succeeded"] })),
        ];
        let lines = verifier_lines(&st, &events, "T1", Lang::En);
        assert_eq!(
            lines,
            [
                "Independent verification V1: done · verdict \"approved\"",
                "  Reproduced it",
                "  Its own evidence:\n  - python3 calc.py",
                "Independent verification V2: failed",
                "  Failed its check:\n- make check exited 2",
            ]
        );
        assert!(verifier_lines(&st, &events, "T2", Lang::En).is_empty());
    }
}
