//! What the work left in the working directory, read back instead of taken on the agents' word.
//!
//! Collaborators share one working directory, so what each did is visible there: the files its
//! tool calls edited, and the working tree against HEAD. Janus keeps those traces per subtask and
//! uses them where a report could drift from reality: a subtask's diff covers its own files, a
//! finished subtask whose files someone changed afterwards is marked as possibly out of date, and
//! a result is checked against the files the subtask owns and edited (`gaps`). The board carries
//! intent and decisions; facts the working directory already holds are read from it.
// @project-doc docs/domains/20261031-goal_mode.md#traces

use crate::base::lang::{Lang, tr};
use crate::team::goal::model::subtasks::{SubtaskDef, covers};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// What two subtasks' edits overlap in, as reported to the lead (`subtask.conflict`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Overlap {
    /// Two subtasks running at the same time edited the same file; the pair has no order.
    Same,
    /// A subtask edited a file another open subtask owns (`owns`, or a claim).
    Owned,
}

/// Who edited a file in the working directory: the lead session or a specific board subtask. Kept as an enum
/// rather than a string so a subtask literally named `lead` never collides with the lead itself.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Actor {
    Lead,
    Subtask(String),
}

impl Actor {
    pub fn subtask(id: &str) -> Actor {
        Actor::Subtask(id.to_string())
    }

    /// Who it is, as an agent reads it.
    pub fn label(&self, lang: Lang) -> &str {
        match self {
            Actor::Lead => lang.pick("负责人", "the lead"),
            Actor::Subtask(id) => id.as_str(),
        }
    }
}

#[derive(Default)]
pub struct Traces {
    /// Files each subtask edited (relative to the working directory), from its tool calls.
    touched: HashMap<String, BTreeSet<String>>,
    /// Files the lead edited directly in its own session, each with the seq of its last edit.
    lead_touched: BTreeMap<String, i64>,
    /// Who edited each file last, and the seq of that tool call.
    last_edit: HashMap<String, (Actor, i64)>,
    /// Reports already made: (kind, actor, other, file).
    reported: HashSet<(Overlap, Actor, Actor, String)>,
    /// Files the lead edited in this round after handing out subtasks in it (`lead.edited`): then
    /// it only manages, so each is reported once a round (the delivery lists every file it edited
    /// itself).
    lead_after_plan: BTreeSet<String>,
    /// Library tools (routed names) the lead called in this round after handing out subtasks in
    /// it (`lead.routed`): reported once each a round, like its edits, since a call may change
    /// things outside any subtask.
    lead_tools_after_plan: BTreeSet<String>,
}

impl Traces {
    /// A tool call of `subtask`, recorded at `seq`, edited `paths`.
    pub fn record(&mut self, subtask: &str, paths: &[String], seq: i64) {
        self.touched.entry(subtask.into()).or_default().extend(paths.iter().cloned());
        let who = Actor::subtask(subtask);
        for p in paths {
            self.last_edit.insert(p.clone(), (who.clone(), seq));
        }
    }

    /// A tool call of the lead's own session, recorded at `seq`, edited `paths`.
    pub fn record_lead(&mut self, paths: &[String], seq: i64) {
        for p in paths {
            self.lead_touched.insert(p.clone(), seq);
            self.last_edit.insert(p.clone(), (Actor::Lead, seq));
        }
    }

    /// Files the lead edited itself after `since`: what a round of the run that ends at a delivery
    /// changed by the lead's own hand.
    pub fn lead_edited_since(&self, since: i64) -> Vec<String> {
        self.lead_touched.iter().filter(|(_, seq)| **seq > since).map(|(p, _)| p.clone()).collect()
    }

    /// The lead edited `paths` after handing out subtasks: the ones not reported before.
    pub fn record_lead_after_plan(&mut self, paths: &[String]) -> Vec<String> {
        paths.iter().filter(|p| self.lead_after_plan.insert((*p).clone())).cloned().collect()
    }

    /// The lead called the library tool `tool` after handing out subtasks: true the first time.
    pub fn record_lead_tool_after_plan(&mut self, tool: &str) -> bool {
        self.lead_tools_after_plan.insert(tool.to_string())
    }

    /// Library tools the lead called after handing out subtasks this round.
    pub fn lead_tools_after_plan(&self) -> &BTreeSet<String> {
        &self.lead_tools_after_plan
    }

    /// A delivery ended the round: what the lead does next is the next round's.
    pub fn new_round(&mut self) {
        self.lead_after_plan.clear();
        self.lead_tools_after_plan.clear();
    }

    pub fn files(&self, subtask: &str) -> BTreeSet<String> {
        self.touched.get(subtask).cloned().unwrap_or_default()
    }

    /// Whether this is the first report of `kind` for the pair and file. `Same` is one report
    /// for both orders of the pair; `Owned` is about the actor that stepped over.
    pub fn first_report(&mut self, kind: Overlap, subtask: &str, other: &str, path: &str) -> bool {
        self.first_actor_report(kind, Actor::subtask(subtask), Actor::subtask(other), path)
    }

    pub fn first_actor_report(&mut self, kind: Overlap, actor: Actor, other: Actor, path: &str) -> bool {
        let (a, b) = match kind {
            Overlap::Same if other < actor => (other, actor),
            _ => (actor, other),
        };
        self.reported.insert((kind, a, b, path.into()))
    }

    /// Files `subtask` edited that another subtask (or the lead) edited after `since` (the seq it
    /// finished at), with who did: its result describes them as they were.
    pub fn edited_after(&self, subtask: &str, since: i64) -> Vec<(String, Actor)> {
        let me = Actor::subtask(subtask);
        self.touched
            .get(subtask)
            .into_iter()
            .flatten()
            .filter_map(|p| match self.last_edit.get(p) {
                Some((by, seq)) if by != &me && *seq > since => Some((p.clone(), by.clone())),
                _ => None,
            })
            .collect()
    }
}

/// `edited_after` as a line for a prompt or the board; empty when nothing changed.
pub fn stale_note(stale: &[(String, Actor)], lang: Lang) -> String {
    if stale.is_empty() {
        return String::new();
    }
    let list: Vec<String> = stale
        .iter()
        .map(|(p, by)| {
            let by = by.label(lang);
            tr!(lang, "{p}（{by} 改）", "{p} (by {by})")
        })
        .collect();
    let list = list.join(lang.pick("、", ", "));
    tr!(
        lang,
        "它完成后 {list} 又被改过，结论可能已过期",
        "After it finished, {list} changed again; its conclusion may be out of date"
    )
}

/// The paths a subtask's diff is limited to: what it edited and what it owns. Empty when there is
/// no record of either; the diff then covers the whole working tree.
pub fn scope(def: &SubtaskDef, touched: &BTreeSet<String>) -> Vec<String> {
    let mut out: Vec<String> = def.owns.clone();
    out.extend(touched.iter().filter(|p| !def.owns.iter().any(|o| covers(o, p))).cloned());
    out
}

/// `git diff --shortstat` and the count of new files in words: "2 个文件 · +10 −3 · 1 个新文件".
pub fn diff_summary(shortstat: &str, new_files: usize) -> String {
    let num = |word: &str| -> usize {
        shortstat
            .split(',')
            .find(|part| part.contains(word))
            .and_then(|part| part.split_whitespace().next()?.parse().ok())
            .unwrap_or(0)
    };
    let (files, plus, minus) = (num("changed"), num("insertion"), num("deletion"));
    let mut out = vec![];
    if files > 0 {
        out.push(format!("{files} 个文件"));
        out.push(format!("+{plus} −{minus}"));
    }
    if new_files > 0 {
        out.push(format!("{new_files} 个新文件"));
    }
    out.join(" · ")
}

/// The files the working tree changed against HEAD: the output of
/// `git diff-index --name-only HEAD` and of `git ls-files --others --exclude-standard`.
pub fn changed_files(name_only: &str, untracked: &str) -> BTreeSet<String> {
    name_only.lines().chain(untracked.lines()).map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect()
}

/// Where a finished subtask's traces disagree with its role: a verifier that edited files, a subtask
/// that edited files outside what it owns, or owned files the working tree shows no change in.
/// `changed` is the working tree against HEAD; None outside a Git repository, where only the
/// tool calls are known.
pub fn gaps(
    def: &SubtaskDef,
    touched: &BTreeSet<String>,
    changed: Option<&BTreeSet<String>>,
    lang: Lang,
) -> Vec<String> {
    let sep = lang.pick("、", ", ");
    let list = |v: &[&String]| v.iter().map(|x| x.as_str()).collect::<Vec<_>>().join(sep);
    let mut out = vec![];
    if def.verifies.is_some() {
        if !touched.is_empty() {
            let files = list(&touched.iter().collect::<Vec<_>>());
            out.push(tr!(
                lang,
                "验证子任务改了文件：{files}，这些改动没有经过独立验证",
                "The verification subtask changed files: {files}; these changes went through no independent verification"
            ));
        }
        return out;
    }
    if def.owns.is_empty() {
        return out;
    }
    let owns = def.owns.join(sep);
    let outside: Vec<&String> = touched.iter().filter(|p| !def.owns.iter().any(|o| covers(o, p))).collect();
    if !outside.is_empty() {
        let outside = list(&outside);
        out.push(tr!(
            lang,
            "改了负责范围（{owns}）以外的文件：{outside}",
            "Changed files outside its scope ({owns}): {outside}"
        ));
    }
    let in_owns = |p: &String| def.owns.iter().any(|o| covers(o, p));
    let edited = touched.iter().any(in_owns);
    match changed {
        Some(changed) if !edited && !changed.iter().any(in_owns) => out.push(tr!(
            lang,
            "负责 {owns}，但工作目录里这些文件相对 HEAD 没有改动",
            "Owns {owns}, but the working directory shows no change to them against HEAD"
        )),
        None if !edited => out.push(tr!(
            lang,
            "负责 {owns}，但没有看到改动这些文件的工具调用（也可能是用命令改的）",
            "Owns {owns}, but no tool call changing them was seen (they may have been changed by a command)"
        )),
        _ => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def(owns: &[&str], verifies: Option<&str>) -> SubtaskDef {
        SubtaskDef {
            id: "T1".into(),
            title: "T1".into(),
            description: String::new(),
            deps: vec![],
            accept: vec![],
            member: "m1".into(),
            max_attempts: 2,
            owns: owns.iter().map(|x| x.to_string()).collect(),
            verifies: verifies.map(str::to_owned),
            continues: None,
        }
    }

    fn gaps_zh(def: &SubtaskDef, touched: &BTreeSet<String>, changed: Option<&BTreeSet<String>>) -> Vec<String> {
        gaps(def, touched, changed, Lang::Zh)
    }

    fn set(xs: &[&str]) -> BTreeSet<String> {
        xs.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn a_result_is_checked_against_what_the_subtask_left() {
        // Did what it owns, nothing else: no gap.
        assert!(gaps_zh(&def(&["src"], None), &set(&["src/a.rs"]), Some(&set(&["src/a.rs"]))).is_empty());
        // Changed its files by command (no tool call), the working tree shows it: no gap.
        assert!(gaps_zh(&def(&["src"], None), &set(&[]), Some(&set(&["src/b.rs"]))).is_empty());
        // Owned files untouched in the working tree.
        let g = gaps_zh(&def(&["src"], None), &set(&[]), Some(&set(&["docs/x.md"])));
        assert!(g.len() == 1 && g[0].contains("负责 src") && g[0].contains("没有改动"), "{g:?}");
        // Outside what it owns.
        let g = gaps_zh(&def(&["src"], None), &set(&["src/a.rs", "README.md"]), Some(&set(&["src/a.rs", "README.md"])));
        assert!(g.len() == 1 && g[0].contains("以外的文件：README.md"), "{g:?}");
        // No Git: only the tool calls are known.
        assert!(gaps_zh(&def(&["src"], None), &set(&[]), None)[0].contains("工具调用"));
        // A verifier changes nothing.
        let g = gaps_zh(&def(&[], Some("T0")), &set(&["src/a.rs"]), Some(&set(&["src/a.rs"])));
        assert!(g.len() == 1 && g[0].contains("验证子任务改了文件"), "{g:?}");
        assert!(
            gaps_zh(&def(&[], Some("T0")), &set(&[]), Some(&set(&["src/a.rs"]))).is_empty(),
            "another subtask's change is not the verifier's"
        );
        // In the run's language.
        let g = gaps(&def(&["src"], None), &set(&[]), Some(&set(&["docs/x.md"])), Lang::En);
        assert!(g[0].starts_with("Owns src, but"), "{g:?}");
        // Nothing declared: nothing to hold it to.
        assert!(gaps_zh(&def(&[], None), &set(&["x"]), Some(&set(&[]))).is_empty());
    }

    #[test]
    fn later_edits_by_others_mark_a_result_out_of_date() {
        let mut t = Traces::default();
        t.record("T1", &["a.rs".into(), "b.rs".into()], 10);
        // T1 finished at 20; T2 changes a.rs afterwards, b.rs stays T1's.
        t.record("T2", &["a.rs".into()], 30);
        assert_eq!(t.edited_after("T1", 20), vec![("a.rs".to_string(), Actor::subtask("T2"))]);
        assert!(t.edited_after("T1", 40).is_empty(), "edits before the result do not count");
        assert!(t.edited_after("T2", 20).is_empty(), "its own edits");
        assert!(stale_note(&t.edited_after("T1", 20), Lang::Zh).contains("a.rs（T2 改）"));
        assert!(stale_note(&t.edited_after("T1", 20), Lang::En).contains("a.rs (by T2)"));
        assert!(stale_note(&[], Lang::Zh).is_empty());
        assert!(
            t.first_report(Overlap::Same, "T1", "T2", "a.rs") && !t.first_report(Overlap::Same, "T1", "T2", "a.rs")
        );
        assert!(!t.first_report(Overlap::Same, "T2", "T1", "a.rs"), "the same pair the other way round");
        assert!(t.first_report(Overlap::Owned, "T2", "T1", "a.rs"), "another kind is another report");
        assert!(t.first_report(Overlap::Owned, "T1", "T2", "a.rs"), "stepping over is about who did");

        // The lead's own edits mark an earlier subtask's files stale, and never collide with a subtask named "lead".
        t.record("lead", &["c.rs".into()], 25);
        t.record_lead(&["b.rs".into(), "c.rs".into()], 35);
        assert_eq!(
            t.edited_after("T1", 20),
            vec![("a.rs".to_string(), Actor::subtask("T2")), ("b.rs".to_string(), Actor::Lead)]
        );
        assert_eq!(t.edited_after("lead", 30), vec![("c.rs".to_string(), Actor::Lead)]);
        assert!(stale_note(&t.edited_after("lead", 30), Lang::En).contains("c.rs (by the lead)"));
    }

    #[test]
    fn a_diff_covers_the_subtasks_own_files() {
        assert_eq!(scope(&def(&["src"], None), &set(&["src/a.rs", "README.md"])), vec!["src", "README.md"]);
        assert!(scope(&def(&[], None), &set(&[])).is_empty(), "no record: the whole tree");
        assert_eq!(changed_files(" a.rs\n\nb.rs\n", "new.txt\n"), set(&["a.rs", "b.rs", "new.txt"]));
        assert_eq!(
            diff_summary(" 2 files changed, 10 insertions(+), 3 deletions(-)\n", 1),
            "2 个文件 · +10 −3 · 1 个新文件"
        );
        assert_eq!(diff_summary(" 1 file changed, 1 deletion(-)\n", 0), "1 个文件 · +0 −1");
        assert_eq!(diff_summary("", 2), "2 个新文件");
    }
}
