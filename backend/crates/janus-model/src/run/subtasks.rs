//! How the lead divides the work when it orchestrates: which files each subtask owns, and what
//! waits on what.
//!
//! Collaborators all work in the same directory. Ownership is declared up front (`owns`), so two
//! subtasks that may run at the same time cannot be given the same files; the conflict detection in
//! `record_edits` stays as the backstop for what was not declared. A subtask whose work the rest
//! builds on may be marked to have someone find fault with it first (`critiqued`): what depends on it waits
//! until that is over (`run::critique`). None of this adds subtask states; it is the
//! orchestration's own data, checked when it is submitted.

use crate::run::critique::Critique;
use crate::run::status::SubtaskStatus;
use crate::run::tree::{Tree, TreePath};
use janus_base::lang::Lang;
use janus_base::tr;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// Attempts per delegated subtask before it fails and the lead decides what to do next.
pub const MAX_ATTEMPTS: i64 = 2;

/// A subtask on the board, as the lead orchestrated it (see `validate_orchestration`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SubtaskDef {
    pub id: String,
    pub title: String,
    /// What the assignee is to do, as the lead wrote it for them: the context, the work, what to
    /// watch for.
    #[serde(default)]
    pub description: String,
    /// Subtasks that must succeed before this one starts.
    #[serde(default)]
    pub deps: Vec<String>,
    #[serde(default)]
    pub accept: Vec<String>,
    #[serde(default)]
    pub member: String,
    #[serde(default = "default_max_attempts", rename = "maxAttempts")]
    pub max_attempts: i64,
    /// Files and directories the subtask may change (see `subtasks`).
    #[serde(default)]
    pub owns: Vec<String>,
    /// The lead asked to have its work critiqued before what depends on it starts.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub critiqued: bool,
    /// It is a critique Janus put on the board, not work the lead handed out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub critique: Option<Critique>,
    /// An earlier subtask of the same assignee whose ACP session this subtask continues via `session/load`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub continues: Option<String>,
}

fn default_max_attempts() -> i64 {
    MAX_ATTEMPTS
}

/// The `owns` of one submitted subtask: paths relative to the working directory, a directory covering
/// everything under it. Leading `./` and trailing `/` are dropped; `..` and absolute paths are
/// reported, since a subtask may only change files inside the working directory.
pub fn read_owns(v: &Value, label: &str, errors: &mut Vec<String>, lang: Lang) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for raw in v.as_array().into_iter().flatten().filter_map(|x| x.as_str()) {
        let raw_path = janus_base::paths::read(raw.trim());
        // One spelling per path: `src/./a.rs` and `src//a.rs` are `src/a.rs` (AT-09).
        let parts: Vec<&str> = raw_path.split('/').filter(|s| !s.is_empty() && *s != ".").collect();
        if raw_path.starts_with('/') || std::path::Path::new(&raw_path).is_absolute() || parts.contains(&"..") {
            errors.push(tr!(
                lang,
                "{label}：owns 里的 `{raw}` 不在工作目录内，写相对工作目录的路径",
                "{label}: `{raw}` in owns is outside the working directory; give paths relative to it"
            ));
            continue;
        }
        let p = parts.join("/");
        if p.is_empty() {
            continue;
        }
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// Two owned paths cover a common file: the same path, or one is a directory holding the other.
pub fn overlaps(a: &str, b: &str) -> bool {
    covers(a, b) || covers(b, a)
}

/// `path` is `owned` or lies under it. Letter case does not tell two paths apart: on macOS's
/// usual file system `src/Utils.rs` and `src/utils.rs` are the same file (AT-09).
pub fn covers(owned: &str, path: &str) -> bool {
    let (owned, path) = (owned.to_lowercase(), path.to_lowercase());
    path.strip_prefix(&owned).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// Check the team structure of the new subtasks against each other and against the open subtasks
/// already on the board, after the basic checks of `validate_orchestration`. A continuation subtask
/// gets the subtask whose session it reuses added to its dependencies.
pub fn check(new: &mut [SubtaskDef], board: &[(SubtaskDef, SubtaskStatus)], errors: &mut Vec<String>, lang: Lang) {
    let mut add_deps: Vec<(usize, String)> = vec![];
    {
        let all: HashMap<&str, &SubtaskDef> =
            board.iter().map(|(d, _)| (d.id.as_str(), d)).chain(new.iter().map(|d| (d.id.as_str(), d))).collect();
        for (i, d) in new.iter().enumerate() {
            let id = &d.id;
            let label = tr!(lang, "子任务 {id}", "Subtask {id}");
            if let Some(prev) = d.continues.as_deref() {
                match all.get(prev) {
                    None => errors.push(tr!(
                        lang,
                        "{label}：continues 指向的子任务 {prev} 不存在",
                        "{label}: continues names subtask {prev}, which does not exist"
                    )),
                    Some(_) if prev == d.id => {
                        errors.push(tr!(lang, "{label}：不能续接自己", "{label}: a subtask cannot continue itself"))
                    }
                    Some(t) => {
                        if t.member != d.member {
                            let (theirs, mine) = (&t.member, &d.member);
                            errors.push(tr!(
                                lang,
                                "{label}：continues 指向的 {prev} 由 {theirs} 执行，只有同一个协作者能续接原会话（当前是 {mine}）",
                                "{label}: {prev}, named in continues, was done by {theirs}; only the same collaborator can continue its session (this one goes to {mine})"
                            ));
                        }
                        if !d.deps.iter().any(|x| x == prev) {
                            add_deps.push((i, prev.to_string()));
                        }
                    }
                }
            }
        }
    }
    for (i, dep) in add_deps {
        if !new[i].deps.contains(&dep) {
            new[i].deps.push(dep);
        }
    }

    let all: HashMap<&str, &SubtaskDef> =
        board.iter().map(|(d, _)| (d.id.as_str(), d)).chain(new.iter().map(|d| (d.id.as_str(), d))).collect();
    // Subtasks that may run at the same time: neither is upstream of the other. Finished subtasks are
    // no longer changing anything.
    let open: Vec<&SubtaskDef> =
        board.iter().filter(|(_, s)| !s.terminal()).map(|(d, _)| d).chain(new.iter()).collect();
    let deps: HashMap<&str, &[String]> = all.iter().map(|(id, d)| (*id, d.deps.as_slice())).collect();
    let upstream = |id: &str| upstream_of(id, &deps);
    // No new subtask may be its own upstream, through the dependencies it names or the one a
    // continuation gets on its target; only new subtasks can close a loop, as the
    // board's earlier subtasks never depend on them. One check for both (TA-35).
    for d in new.iter().filter(|d| upstream(&d.id).contains(&d.id)) {
        let id = &d.id;
        errors.push(match d.continues.as_deref().filter(|t| t != id && upstream(t).contains(id)) {
            Some(target) => tr!(
                lang,
                "子任务 {id}：它关联的 {target} 依赖它，依赖之间有环",
                "Subtask {id}: {target}, which it refers to, depends on it, so the dependencies form a cycle"
            ),
            None => tr!(lang, "子任务 {id}：依赖之间有环", "Subtask {id}: the dependencies form a cycle"),
        });
    }
    let fresh: HashSet<&str> = new.iter().map(|d| d.id.as_str()).collect();
    for (x, y, shared) in owns_clashes(&open, &fresh, &deps) {
        let files = shared.join(lang.pick("、", ", "));
        errors.push(tr!(
            lang,
            "子任务 {x} 和 {y} 可能同时执行，却都负责 {files}：用 deps 让一个等另一个完成，或者重新划分 owns",
            "Subtasks {x} and {y} may run at the same time but both own {files}: make one wait for the other with deps, or divide owns again"
        ));
    }
}

/// Pairs of `open` subtasks, at least one of them `fresh` (handed out or coming back now), that
/// may run at the same time (neither is upstream of the other, by `deps`) and own a common file,
/// with the files they share. Finished subtasks are left out of `open`: they change nothing.
pub fn owns_clashes<'a>(
    open: &[&'a SubtaskDef],
    fresh: &HashSet<&str>,
    deps: &HashMap<&str, &[String]>,
) -> Vec<(&'a str, &'a str, Vec<&'a str>)> {
    let ups: HashMap<&str, HashSet<String>> = open.iter().map(|d| (d.id.as_str(), upstream_of(&d.id, deps))).collect();
    let mut out = vec![];
    for (i, a) in open.iter().enumerate() {
        for b in &open[i + 1..] {
            if !fresh.contains(a.id.as_str()) && !fresh.contains(b.id.as_str()) {
                continue;
            }
            if ups[a.id.as_str()].contains(&b.id) || ups[b.id.as_str()].contains(&a.id) {
                continue;
            }
            let shared: Vec<&str> =
                a.owns.iter().filter(|x| b.owns.iter().any(|y| overlaps(x, y))).map(String::as_str).collect();
            if !shared.is_empty() {
                out.push((a.id.as_str(), b.id.as_str(), shared));
            }
        }
    }
    out
}

/// Every subtask upstream of `id`, following dependencies transitively.
pub fn upstream_of(id: &str, deps: &HashMap<&str, &[String]>) -> HashSet<String> {
    let mut seen = HashSet::new();
    let mut todo = vec![id.to_string()];
    while let Some(x) = todo.pop() {
        for d in deps.get(x.as_str()).copied().unwrap_or_default() {
            if seen.insert(d.clone()) {
                todo.push(d.clone());
            }
        }
    }
    seen
}

/// The open subtask, other than `me`, that owns `path` and may be running alongside `me`: neither
/// is upstream of the other. A subtask upstream or downstream works before or after `me`, and a
/// finished subtask's ownership has lapsed, so changing its files is not stepping on anyone.
pub fn owner_of<'a>(
    tree: &Tree,
    path: &TreePath,
    me: &str,
    board: &[(&'a SubtaskDef, SubtaskStatus)],
) -> Option<&'a str> {
    let deps: HashMap<&str, &[String]> = board.iter().map(|(d, _)| (d.id.as_str(), d.deps.as_slice())).collect();
    let mine = upstream_of(me, &deps);
    board
        .iter()
        .filter(|(d, s)| d.id != me && !s.terminal() && !mine.contains(&d.id))
        .filter(|(d, _)| !upstream_of(&d.id, &deps).contains(me))
        .find(|(d, _)| tree.touches_owned(d, path))
        .map(|(d, _)| d.id.as_str())
}

/// What a collaborator's subtask prompt adds for the team structure: the files it owns.
pub fn owns_section(def: &SubtaskDef, lang: Lang) -> String {
    if def.owns.is_empty() {
        return String::new();
    }
    let owns = def.owns.join(lang.pick("、", ", "));
    tr!(
        lang,
        "\n\n你负责的文件：{owns}。只改这些；要改别的文件，先问负责人。",
        "\n\nFiles you own: {owns}. Change only these; ask the lead before you change another file."
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn def(id: &str, member: &str, deps: &[&str], owns: &[&str]) -> SubtaskDef {
        SubtaskDef {
            id: id.into(),
            title: id.into(),
            description: id.into(),
            deps: deps.iter().map(|x| x.to_string()).collect(),
            accept: vec![format!("{id} 做完")],
            member: member.into(),
            max_attempts: 2,
            owns: owns.iter().map(|x| x.to_string()).collect(),
            critiqued: false,
            critique: None,
            continues: None,
        }
    }

    fn errors(new: &mut [SubtaskDef], board: &[(SubtaskDef, SubtaskStatus)]) -> Vec<String> {
        let mut e = vec![];
        check(new, board, &mut e, Lang::Zh);
        e
    }

    #[test]
    fn owns_are_workdir_paths() {
        let mut e = vec![];
        let owns = read_owns(
            &json!(["./src/", "src", "README.md", "/etc/passwd", "../x", "a/../../b", ""]),
            "子任务 T1",
            &mut e,
            Lang::Zh,
        );
        assert_eq!(owns, vec!["src", "README.md"]);
        assert_eq!(e.len(), 3, "{e:?}");
        assert!(overlaps("src", "src/a.rs") && overlaps("src/a.rs", "src") && overlaps("a", "a"));
        assert!(!overlaps("src", "src2/a.rs") && !overlaps("src/a.rs", "src/b.rs"));
        // Other spellings of the same file (AT-09).
        let owns = read_owns(&json!(["src/./parser.rs", "src//parser.rs", "lib/"]), "子任务 T2", &mut e, Lang::Zh);
        assert_eq!(owns, vec!["src/parser.rs", "lib"]);
        assert!(overlaps("src/Utils.rs", "src/utils.rs") && overlaps("SRC", "src/a.rs"));
    }

    #[test]
    fn subtasks_that_may_overlap_in_time_cannot_share_files() {
        // Parallel and overlapping: refused.
        let e = errors(&mut [def("T1", "m1", &[], &["src"]), def("T2", "m2", &[], &["src/main.rs"])], &[]);
        assert!(e.len() == 1 && e[0].contains("T1 和 T2") && e[0].contains("deps"), "{e:?}");
        // Ordered through a chain of deps, or disjoint: fine.
        assert!(errors(&mut [def("T1", "m1", &[], &["src"]), def("T2", "m2", &["T1"], &["src"])], &[]).is_empty());
        let board = [(def("T0", "m1", &[], &["src"]), SubtaskStatus::Running)];
        assert!(
            errors(&mut [def("T1", "m2", &["T0"], &[]), def("T2", "m3", &["T1"], &["src/a.rs"])], &board).is_empty()
        );
        assert!(errors(&mut [def("T1", "m1", &[], &["src"]), def("T2", "m2", &[], &["docs"])], &[]).is_empty());
        // Against an open subtask on the board, but not a finished one.
        let e = errors(&mut [def("T2", "m2", &[], &["src/a.rs"])], &board);
        assert!(e.len() == 1 && e[0].contains("T0 和 T2"), "{e:?}");
        let done = [(def("T0", "m1", &[], &["src"]), SubtaskStatus::Succeeded)];
        assert!(errors(&mut [def("T2", "m2", &[], &["src/a.rs"])], &done).is_empty());
        // Two open subtasks already on the board are not this orchestration's problem.
        let both = [
            (def("A", "m1", &[], &["x"]), SubtaskStatus::Running),
            (def("B", "m2", &[], &["x"]), SubtaskStatus::Pending),
        ];
        assert!(errors(&mut [def("T3", "m3", &[], &["y"])], &both).is_empty());
    }

    /// A loop through the dependencies the subtasks name is refused.
    #[test]
    fn dependencies_form_no_cycle() {
        let e = errors(&mut [def("T1", "m1", &["T2"], &[]), def("T2", "m2", &["T1"], &[])], &[]);
        assert!(e.iter().any(|x| x.contains("T1") && x.contains("依赖之间有环")), "{e:?}");
    }

    #[test]
    fn a_file_belongs_to_an_open_subtask_that_may_run_alongside() {
        let (a, b, c, d) = (
            def("A", "m1", &[], &["src"]),
            def("B", "m2", &[], &[]),
            def("C", "m3", &["A"], &["docs"]),
            def("D", "m1", &[], &["lib.rs"]),
        );
        let board = [
            (&a, SubtaskStatus::Running),
            (&b, SubtaskStatus::Running),
            (&c, SubtaskStatus::Pending),
            (&d, SubtaskStatus::Succeeded),
        ];
        let tree = Tree::default();
        let owner = |path: &str, me: &str| owner_of(&tree, &tree.file(path), me, &board);
        assert_eq!(owner("src/main.rs", "B"), Some("A"));
        assert_eq!(owner("src", "B"), Some("A"), "a whole directory touches A's files");
        assert_eq!(owner("src/main.rs", "A"), None, "its own files");
        assert_eq!(owner("docs/x.md", "A"), None, "C runs after A: not alongside");
        assert_eq!(owner("docs/x.md", "B"), Some("C"), "pending but unordered with B");
        assert_eq!(owner("lib.rs", "B"), None, "a finished subtask's ownership has lapsed");
        assert_eq!(owner("srcx/a.rs", "B"), None);
    }

    #[test]
    fn prompts_name_the_owned_files() {
        let p = owns_section(&def("T1", "m1", &[], &["src", "README.md"]), Lang::Zh);
        assert!(p.contains("你负责的文件：src、README.md"), "{p}");
        assert!(owns_section(&def("T2", "m1", &[], &[]), Lang::Zh).is_empty());
    }

    #[test]
    fn continuation_requires_the_same_assignee_and_orders_after_target() {
        let mut fix = def("T2", "m1", &[], &["src"]);
        fix.continues = Some("T1".into());
        let mut batch = [def("T1", "m1", &[], &["src"]), fix];
        assert!(errors(&mut batch, &[]).is_empty());
        assert_eq!(batch[1].deps, vec!["T1"], "continues adds target to deps so owns do not clash");

        let mut wrong_member = def("T2", "m2", &[], &[]);
        wrong_member.continues = Some("T1".into());
        let mut self_cont = def("T3", "m1", &[], &[]);
        self_cont.continues = Some("T3".into());
        let e = errors(&mut [def("T1", "m1", &[], &[]), wrong_member, self_cont], &[]);
        assert!(e.iter().any(|x| x.contains("T2") && x.contains("同一个协作者")), "{e:?}");
        assert!(e.iter().any(|x| x.contains("T3") && x.contains("不能续接自己")), "{e:?}");
    }
}
