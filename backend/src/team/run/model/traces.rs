//! What the work left in the working directory, read back instead of taken on the agents' word.
//!
//! Collaborators share one working directory, so what each did is visible there: the files its
//! tool calls edited, and the working tree against HEAD. Janus keeps those traces per subtask and
//! uses them where a report could drift from reality: a subtask's diff covers its own files, a
//! finished subtask whose files someone changed afterwards is marked as possibly out of date, and
//! a result is checked against the files the subtask owns and edited (`gaps`). The board carries
//! intent and decisions; facts the working directory already holds are read from it.

use crate::team::run::model::subtasks::{SubtaskDef, covers};
use janus_base::lang::Lang;
use janus_base::tr;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Component, Path};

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

/// Where an edited path lies: in the working directory (relative to it, normalized) or outside it
/// (as the tool call gave it). Only the first is part of the work the delivery brings back.
#[derive(Debug, PartialEq, Eq)]
enum Place {
    Inside(String),
    Outside(String),
}

/// `path` from a tool call (`edited_paths`: relative when it was in the working directory,
/// absolute when not), placed against the working directory. None for the directory itself.
fn place(path: &str) -> Option<Place> {
    let p = Path::new(path);
    if p.is_absolute() {
        return Some(Place::Outside(path.to_string()));
    }
    let mut parts: Vec<&str> = vec![];
    for c in p.components() {
        match c {
            Component::Normal(x) => parts.push(x.to_str()?),
            Component::ParentDir if parts.pop().is_none() => return Some(Place::Outside(path.to_string())),
            _ => {}
        }
    }
    (!parts.is_empty()).then(|| Place::Inside(parts.join("/")))
}

/// `paths` split by place: (inside, outside).
fn split(paths: &[String]) -> (Vec<String>, Vec<String>) {
    let (mut inside, mut outside) = (vec![], vec![]);
    for p in paths.iter().filter_map(|p| place(p)) {
        match p {
            Place::Inside(p) if !inside.contains(&p) => inside.push(p),
            Place::Outside(p) if !outside.contains(&p) => outside.push(p),
            _ => {}
        }
    }
    (inside, outside)
}

// @project-doc docs/domains/20261031-goal_mode.md#traces
#[derive(Default)]
pub struct Traces {
    /// Files each subtask edited in the working directory (relative to it), from its tool calls.
    touched: HashMap<String, BTreeSet<String>>,
    /// Files each subtask edited outside the working directory: not part of what the delivery
    /// brings back, so never in its diff or a conflict, only reported (`gaps`).
    outside: HashMap<String, BTreeSet<String>>,
    /// Files the lead edited directly in its own session, each with the seq of its last edit.
    lead_touched: BTreeMap<String, i64>,
    /// Files the lead edited outside the working directory, each with the seq of its last edit:
    /// not part of the work, so only listed on the delivery.
    lead_outside: BTreeMap<String, i64>,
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
    /// A tool call of `subtask`, recorded at `seq`, edited `paths`. Returns the ones in the working
    /// directory, relative to it: the files that can overlap another's work.
    pub fn record(&mut self, subtask: &str, paths: &[String], seq: i64) -> Vec<String> {
        let (inside, outside) = split(paths);
        self.touched.entry(subtask.into()).or_default().extend(inside.iter().cloned());
        if !outside.is_empty() {
            self.outside.entry(subtask.into()).or_default().extend(outside);
        }
        let who = Actor::subtask(subtask);
        for p in &inside {
            self.last_edit.insert(p.clone(), (who.clone(), seq));
        }
        inside
    }

    /// A tool call of the lead's own session, recorded at `seq`, edited `paths`. Returns the ones in
    /// the working directory, as `record`.
    pub fn record_lead(&mut self, paths: &[String], seq: i64) -> Vec<String> {
        let (inside, outside) = split(paths);
        for p in &inside {
            self.lead_touched.insert(p.clone(), seq);
            self.last_edit.insert(p.clone(), (Actor::Lead, seq));
        }
        for p in outside {
            self.lead_outside.insert(p, seq);
        }
        inside
    }

    /// Files the lead edited outside the working directory after `since`.
    pub fn lead_outside_since(&self, since: i64) -> Vec<String> {
        self.lead_outside.iter().filter(|(_, seq)| **seq > since).map(|(p, _)| p.clone()).collect()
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

    /// Files `subtask` edited in the working directory.
    pub fn files(&self, subtask: &str) -> BTreeSet<String> {
        self.touched.get(subtask).cloned().unwrap_or_default()
    }

    /// Files edited in the working directory by anyone but `subtask`: the other subtasks and the
    /// lead.
    pub fn edited_by_others(&self, subtask: &str) -> BTreeSet<String> {
        let subtasks = self.touched.iter().filter(|(t, _)| t.as_str() != subtask).flat_map(|(_, f)| f.iter().cloned());
        subtasks.chain(self.lead_touched.keys().cloned()).collect()
    }

    /// Files `subtask` edited outside the working directory.
    pub fn outside_files(&self, subtask: &str) -> BTreeSet<String> {
        self.outside.get(subtask).cloned().unwrap_or_default()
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

/// The paths a subtask's diff is limited to: what it edited in the working directory and what it
/// owns. Empty when there is no record of either; the diff then covers what no one else claims
/// (`unclaimed`).
pub fn scope(def: &SubtaskDef, touched: &BTreeSet<String>) -> Vec<String> {
    let mut out: Vec<String> = def.owns.clone();
    out.extend(touched.iter().filter(|p| !def.owns.iter().any(|o| covers(o, p))).cloned());
    out
}

/// What a subtask with no record of its own files is taken to have changed: the working tree's
/// changes (`changed`) no one else claims, that is, not edited by another subtask or the lead
/// (`others_edited`) and not owned by another subtask that has started (`others_own`).
pub fn unclaimed(changed: &BTreeSet<String>, others_edited: &BTreeSet<String>, others_own: &[String]) -> Vec<String> {
    changed
        .iter()
        .filter(|p| !others_edited.contains(*p) && !others_own.iter().any(|o| covers(o, p)))
        .cloned()
        .collect()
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

/// What a finished subtask's traces show that is worth knowing but no mismatch (`traceNotes`):
/// files it edited outside the working directory (`outside`), which the delivery does not bring
/// back. A note never makes the subtask wait on the lead or count against its result.
pub fn notes(outside: &BTreeSet<String>, lang: Lang) -> Vec<String> {
    if outside.is_empty() {
        return vec![];
    }
    let files = outside.iter().map(String::as_str).collect::<Vec<_>>().join(lang.pick("、", ", "));
    vec![tr!(
        lang,
        "改了工作目录之外的文件：{files}（不会随交付合并）",
        "Changed files outside the working directory: {files} (not merged with the delivery)"
    )]
}

/// Where a finished subtask's traces disagree with its role: a verifier that edited files, a subtask
/// that edited files outside what it owns, or owned files the working tree shows no change in.
/// `touched` is what it edited in the working directory; `changed` is the working tree against
/// HEAD, None outside a Git repository, where only the tool calls are known. Files it edited
/// outside the working directory are no mismatch: `notes` says so on its own.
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

    /// A subtask with no record of its own files is given the changes no one else claims: not
    /// another subtask's or the lead's edits, not what another started subtask owns (review B6).
    #[test]
    fn a_subtask_without_a_record_is_given_only_unclaimed_changes() {
        let mut t = Traces::default();
        t.record("T1", &["a.rs".into()], 10);
        t.record("T3", &["mine.rs".into()], 11);
        t.record_lead(&["notes.md".into()], 12);
        assert_eq!(t.edited_by_others("T3"), set(&["a.rs", "notes.md"]));
        let changed = set(&["a.rs", "notes.md", "src/b.rs", "mine.rs", "out.txt"]);
        let others = t.edited_by_others("T2");
        assert_eq!(unclaimed(&changed, &others, &["src".to_string()]), ["out.txt"]);
        assert!(unclaimed(&set(&["a.rs"]), &others, &[]).is_empty(), "all of it someone else's");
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
    fn edits_outside_the_working_directory_are_kept_apart() {
        let mut t = Traces::default();
        let paths: Vec<String> = ["src/a.rs", "/tmp/recheck.py", "./src/b.rs", "../sibling/x.md", "src/../c.rs", "."]
            .iter()
            .map(|x| x.to_string())
            .collect();
        assert_eq!(t.record("T1", &paths, 10), vec!["src/a.rs", "src/b.rs", "c.rs"], "only these can conflict");
        assert_eq!(t.files("T1"), set(&["src/a.rs", "src/b.rs", "c.rs"]));
        assert_eq!(t.outside_files("T1"), set(&["/tmp/recheck.py", "../sibling/x.md"]));
        // Another subtask writing the same scratch file is no overlap in the work.
        t.record("T2", &["/tmp/recheck.py".into()], 30);
        assert!(t.edited_after("T1", 20).is_empty(), "{:?}", t.edited_after("T1", 20));
        assert!(t.files("T2").is_empty());
        // The lead's edits outside it are not the work either, but are not lost.
        assert_eq!(t.record_lead(&["/tmp/notes.md".into(), "d.rs".into()], 40), vec!["d.rs"]);
        assert_eq!(t.lead_edited_since(0), vec!["d.rs"]);
        assert_eq!(t.lead_outside_since(0), vec!["/tmp/notes.md"], "kept apart, for the delivery");
        assert!(t.lead_outside_since(40).is_empty());

        // The diff stays in the repository.
        assert_eq!(scope(&def(&["src"], None), &t.files("T1")), vec!["src", "c.rs"]);
        assert!(scope(&def(&[], None), &t.files("T2")).is_empty());

        // A note of its own, for a verifier as for any subtask, and neither an unverified change
        // nor outside what it owns: no mismatch at all.
        let tmp = set(&["/tmp/recheck.py"]);
        assert!(gaps(&def(&[], Some("T0")), &set(&[]), Some(&set(&["src/a.rs"])), Lang::Zh).is_empty());
        assert!(gaps(&def(&["src"], None), &set(&["src/a.rs"]), Some(&set(&["src/a.rs"])), Lang::Zh).is_empty());
        let g = gaps(&def(&[], Some("T0")), &set(&["docs/verify.md"]), Some(&set(&["docs/verify.md"])), Lang::Zh);
        assert!(g.len() == 1 && g[0].contains("验证子任务改了文件：docs/verify.md"), "{g:?}");
        assert_eq!(notes(&tmp, Lang::Zh), vec!["改了工作目录之外的文件：/tmp/recheck.py（不会随交付合并）"]);
        assert_eq!(
            notes(&tmp, Lang::En),
            vec!["Changed files outside the working directory: /tmp/recheck.py (not merged with the delivery)"]
        );
        assert!(notes(&set(&[]), Lang::Zh).is_empty());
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
