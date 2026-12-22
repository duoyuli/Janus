//! The tools on the list of issues (`run::issues`): whoever critiques the work hands in what they
//! found (`report_issues`), and the lead reads the list, adds to it and says why one stays as it is
//! (`issues`). Neither deletes one.

use crate::Runs;
use crate::board::member::{Handed, Report};
use crate::board::views::stands;
use crate::orchestrator::Run;
use janus_base::lang::Lang;
use janus_base::text::clip;
use janus_base::tr;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::ev;
use janus_model::run::issues::{Found, Issue};
use serde_json::{Value, json};
use std::collections::BTreeMap;

impl Runs {
    /// `janus.report_issues`: take what critique `critique` came to. A new issue without a basis
    /// or an earlier one left unanswered sends it back with everything that is missing; the
    /// attempt puts it on record when the turn ends.
    // @project-doc docs/interfaces/20261031-board_mcp.md#critic_tools
    pub fn board_report_issues(&self, run: &Run, critique: &str, args: &Value) -> Result<String, String> {
        let lang = run.hub.lang;
        let (attempt, def) = self.running(run, critique)?;
        let target = def.critique.and_then(|c| c.target);
        let mut errors = vec![];
        let mut found = Found::read(&args["found"], "found", lang).unwrap_or_else(|e| {
            errors.extend(e);
            vec![]
        });
        match &target {
            Some(target) => found.iter_mut().for_each(|f| f.subtask = Some(target.clone())),
            None => errors.extend(self.not_work(run, &found, "found")),
        }
        let gone = {
            let critiques = run.critiques.lock().unwrap();
            let open: Vec<&Issue> = critiques.open_in(target.as_deref()).collect();
            earlier(&args["earlier"], &open, lang).unwrap_or_else(|e| {
                errors.extend(e);
                vec![]
            })
        };
        if !errors.is_empty() {
            let list = errors.iter().map(|e| format!("- {e}")).collect::<Vec<_>>().join("\n");
            return Err(tr!(lang, "没有收下：\n{list}", "Not taken:\n{list}"));
        }
        let handed = Handed::Critique { attempt, report: Report { found, gone }, at: std::time::Instant::now() };
        run.hub.st.lock().unwrap().handed.insert(critique.to_string(), handed);
        Ok(lang.pick("已收下，结束这一轮就算交了。", "Taken; ending your turn hands it in.").into())
    }

    /// What is wrong with the subtasks `found` names (argument `label`): one not on the board, or a
    /// critique, which is nobody's work.
    fn not_work(&self, run: &Run, found: &[Found], label: &str) -> Vec<String> {
        let lang = run.hub.lang;
        let st = run.hub.st.lock().unwrap();
        let work: Vec<&str> =
            st.subtasks.iter().filter(|t| t.def.critique.is_none()).map(|t| t.def.id.as_str()).collect();
        let wrong = found.iter().enumerate().filter_map(|(i, f)| Some((i + 1, f.subtask.as_deref()?)));
        wrong
            .filter(|(_, id)| !work.contains(id))
            .map(|(n, id)| {
                let choices = work.join(lang.list_sep());
                tr!(
                    lang,
                    "{label} 第 {n} 条的 subtask `{id}` 不是看板上的子任务，说不清是谁的就不写；可选：{choices}",
                    "{label} #{n}: subtask `{id}` is not one on the board; leave it out when it is not clear whose it is, or choose from: {choices}"
                )
            })
            .collect()
    }

    /// `janus.issues`: the list, with what the lead adds to it (`raise`) and the issues it leaves
    /// as they are (`decline`), all of them or none.
    // @project-doc docs/interfaces/20261031-board_mcp.md#lead_tools
    pub fn board_issues(&self, run: &Run, args: &Value) -> Result<String, String> {
        let lang = run.hub.lang;
        let given = |k: &str| args[k].as_array().is_none_or(|a| !a.is_empty()) && !args[k].is_null();
        if !given("raise") && !given("decline") {
            let critiques = run.critiques.lock().unwrap();
            return Ok(match critiques.issues.all() {
                [] => lang.pick("还没有问题。", "No issues so far.").into(),
                all => all.iter().map(|i| for_lead(i, run)).collect::<Vec<_>>().join("\n"),
            });
        }
        let _one_at_a_time = run.orchestrating.lock().unwrap();
        let mut errors = vec![];
        let raised = match given("raise") {
            true => Found::read(&args["raise"], "raise", lang).unwrap_or_else(|e| {
                errors.extend(e);
                vec![]
            }),
            false => vec![],
        };
        errors.extend(self.not_work(run, &raised, "raise"));
        let mut declined = vec![];
        for (i, d) in args["decline"].as_array().into_iter().flatten().enumerate() {
            let n = i + 1;
            let text = |k: &str| d[k].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
            let critiques = run.critiques.lock().unwrap();
            match (text("issue"), text("reason")) {
                (Some(id), _) if !critiques.issues.get(&id).is_some_and(Issue::open) => errors.push(tr!(
                    lang,
                    "decline 第 {n} 条：{id} 不是没解决的问题",
                    "decline #{n}: {id} is not an open issue"
                )),
                (Some(id), Some(reason)) => declined.push((id, reason)),
                _ => errors.push(tr!(
                    lang,
                    "decline 第 {n} 条要写 issue 和 reason",
                    "decline #{n} needs both issue and reason"
                )),
            }
        }
        if !errors.is_empty() {
            let list = errors.iter().map(|e| format!("- {e}")).collect::<Vec<_>>().join("\n");
            return Err(tr!(lang, "没有记下：\n{list}", "Nothing was recorded:\n{list}"));
        }
        let mut done = vec![];
        for f in &raised {
            let id = self.raise_issue(run, Actor::Lead, f, None);
            done.push(tr!(lang, "记下了 {id}", "recorded {id}"));
        }
        for (id, reason) in &declined {
            self.sessions.emit(
                run,
                ev(EventKind::IssueDeclined, Actor::Lead, format!("{id} 不改：{reason}"))
                    .data(json!({ "id": id, "reason": reason })),
            );
            done.push(tr!(
                lang,
                "{id} 不再发回去改，仍列为没解决",
                "{id} is not sent back any more and stays listed as unresolved"
            ));
        }
        // What waited for the last issue of a subtask may start.
        run.wake.notify_one();
        let done = done.join(lang.item_sep());
        Ok(tr!(lang, "{done}。", "{done}."))
    }

    /// Put issue `f` on the list, found by `by` (in `critique`, when one found it), under the next
    /// id, which is returned. The caller holds `run.orchestrating`: ids are given one at a time.
    pub fn raise_issue(&self, run: &Run, by: Actor, f: &Found, critique: Option<&str>) -> String {
        let id = run.critiques.lock().unwrap().issues.next_id();
        let title = format!("{id}：{}", clip(&f.what, 80));
        self.sessions.emit(run, ev(EventKind::IssueRaised, by, title).data(f.data(&id, critique)));
        id
    }
}

/// The earlier issues that are gone, from the tool's `earlier`: it answers for each of `open` once,
/// and for nothing else.
fn earlier(v: &Value, open: &[&Issue], lang: Lang) -> Result<Vec<String>, Vec<String>> {
    let Some(items) = v.as_array() else {
        return Err(vec![tr!(
            lang,
            "earlier 必须是数组，没有就交空数组",
            "earlier must be an array; hand in an empty one when there are none"
        )]);
    };
    let (mut answers, mut errors) = (BTreeMap::new(), vec![]);
    for (i, item) in items.iter().enumerate() {
        let n = i + 1;
        match (item["issue"].as_str().map(str::trim), item["still"].as_bool()) {
            (Some(id), Some(still)) if open.iter().any(|x| x.id == id) => {
                answers.insert(id.to_string(), still);
            }
            (Some(id), Some(_)) => errors.push(tr!(
                lang,
                "earlier 第 {n} 条：{id} 不在要核对的问题里",
                "earlier #{n}: {id} is not one of the issues to answer for"
            )),
            _ => errors.push(tr!(
                lang,
                "earlier 第 {n} 条要写 issue 和 still（true 或 false）",
                "earlier #{n} needs issue and still (true or false)"
            )),
        }
    }
    let missing: Vec<&str> = open.iter().map(|i| i.id.as_str()).filter(|id| !answers.contains_key(*id)).collect();
    if !missing.is_empty() {
        let missing = missing.join(lang.list_sep());
        errors.push(tr!(
            lang,
            "earlier 没有说明 {missing} 还在不在",
            "earlier does not say whether {missing} still holds"
        ));
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(answers.into_iter().filter(|(_, still)| !still).map(|(id, _)| id).collect())
}

/// An issue as the lead reads it on the list: where it stands, whose work it is about, who found it
/// and, for one the lead leaves as it is, the reason it gave.
fn for_lead(i: &Issue, run: &Run) -> String {
    let lang = run.hub.lang;
    let by = if i.by == Actor::Janus.as_str() { "Janus".to_string() } else { run.hub.member_name(&i.by) };
    let about = match (&i.subtask, by) {
        (Some(s), by) => tr!(lang, "{s}，{by} 发现", "{s}, found by {by}"),
        (None, by) => tr!(lang, "{by} 发现", "found by {by}"),
    };
    let mut line = tr!(lang, "{}（{}，{about}）", "{} ({}, {about})", i.line(lang), stands(i, lang));
    if let Some(reason) = &i.declined {
        line.push_str(&tr!(lang, "\n  你写的理由：{reason}", "\n  Your reason: {reason}"));
    }
    line
}
