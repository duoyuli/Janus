//! What a chat in a copy of the person's repository says of it: where it came from as the chat opens or is
//! put in a project, and paths that name no directory of Janus's own.

use super::page::page_of;
use super::*;

const COPY: &str = "/home/u/.janus/work/copies/c1";

/// A chat as it opens in `workdir`, with what else its event says.
fn opened(workdir: &str, more: Value) -> Log {
    let mut d = json!({ "kind": "chat", "workdir": workdir, "employee": { "id": "m1", "name": "小明" }, "project": { "id": "p", "name": "账本" } });
    d.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(d));
    log
}

fn copy(carried: &[&str], left_out: &[&str], why: &str) -> Value {
    json!({
        "worktree": { "repo": "/u/ledger", "branch": "main", "carried": carried, "leftOut": left_out },
        "baseRef": "0123456789abcdef", "place": { "why": why },
    })
}

fn sub(log: &Log) -> String {
    let said = |l: &crate::lines::Line| match l {
        crate::lines::Line::Divider { sub, .. } => sub.clone(),
        _ => None,
    };
    log.view().lines.values().rev().find_map(said).unwrap()
}

#[test]
fn a_chat_says_what_its_copy_was_made_from() {
    let said = |c: Value| sub(&opened(COPY, c));
    assert_eq!(said(copy(&["a", "b", "c"], &[], "uncommitted")), "从 main 切出副本，带上了 3 个没提交的文件");
    assert_eq!(said(copy(&[], &[], "at_work")), "从 main 切出副本");
    assert_eq!(said(copy(&[], &[], "dispatched")), "从 main 切出副本，没带你没提交的内容");
    assert_eq!(
        said(copy(&["a"], &["vendor/x"], "uncommitted")),
        "从 main 切出副本，带上了 1 个没提交的文件；1 个没带（各自是另一个仓库），还在你的文件夹里"
    );
    let mut detached = copy(&[], &[], "at_work");
    detached["worktree"]["branch"] = Value::Null;
    assert_eq!(said(detached), "从提交 01234567 切出副本");
    assert!(sub(&opened("/u/ledger", json!({}))).contains("直接改"));
}

/// A chat with a directory of its own put in a project says where it works from there on, and names
/// the files there from its top.
#[test]
fn a_chat_put_in_a_project_says_where_it_works_from_then_on() {
    let own = "/home/u/.janus/work/chats/c1";
    let mut log = opened(own, json!({ "project": null }));
    let read = |path: String| {
        ev("tool.call").actor("lead").data(json!({
            "tool": "read", "id": path, "title": "read", "input": path, "status": "completed", "files": [{ "path": path }]
        }))
    };
    log.add(read(format!("{own}/draft.md")));
    let mut moved = copy(&["a"], &[], "uncommitted");
    moved["from"] = json!(own);
    moved["workdir"] = json!(COPY);
    moved["project"] = json!({ "id": "p", "name": "账本" });
    moved["path"] = json!("/u/ledger");
    log.add(ev("run.in_project").actor("user").data(moved));
    log.add(read(format!("{COPY}/src/pay.ts")));
    assert_eq!(sub(&log), "从这里起在副本里改：从 main 切出副本，带上了 1 个没提交的文件");
    let view = serde_json::to_value(log.view()).unwrap();
    let mut shown = String::new();
    texts_of(&view["lines"], &mut shown);
    assert!(!shown.contains("work/copies") && shown.contains("src/pay.ts"), "{shown}");
}

/// A chat that dispatches what needs changing says so where it opens, in both languages: it works in
/// the folder without changing it.
#[test]
fn a_chat_that_dispatches_says_it_changes_nothing() {
    for lang in [Lang::Zh, Lang::En] {
        let log = opened("/u/ledger", json!({}));
        let mut words = Words::of(lang, &json!({}), jiff::tz::TimeZone::UTC);
        words.dispatches = true;
        let view = fold(&log.events).view(true, false, &words, Layout::default());
        let crate::lines::Line::Divider { sub: Some(sub), .. } = &view.lines[&1] else { panic!("{:?}", view.lines) };
        let says = lang.pick("里看，不改；要改的派出去", "changes nothing; what needs changing is dispatched");
        assert!(sub.contains(says) && !sub.contains("直接改") && !sub.contains("itself"), "{sub}");
    }
}

/// Everything a line shows; not where a click on it leads.
fn texts_of(v: &Value, out: &mut String) {
    match v {
        Value::Array(all) => all.iter().for_each(|v| texts_of(v, out)),
        Value::Object(o) => o.iter().filter(|(k, _)| *k != "path").for_each(|(_, v)| texts_of(v, out)),
        Value::String(s) => out.push_str(&format!("{s}\n")),
        _ => {}
    }
}

/// What is left is on the page with its diff until none is, and its diffs are not the run's it becomes.
#[test]
fn what_is_left_goes_with_the_merge_or_when_the_chat_becomes_a_run() {
    let mut log = opened(COPY, copy(&["a"], &[], "uncommitted"));
    let left = |files: usize, hash: &str| {
        let path = if files > 0 { format!("/d/run-{hash}.diff") } else { String::new() };
        let name = format!("run-{hash}.diff");
        let d = json!({ "files": files, "branch": "main", "name": name, "path": path, "hash": hash, "tip": "t" });
        ev("chat.changes").actor("janus").data(d)
    };
    assert!(page_of(&log, Lang::Zh).copy.unwrap().left.is_none());
    log.add(left(2, "aa"));
    log.add(left(1, "bb"));
    let page = page_of(&log, Lang::En);
    let said = page.copy.unwrap().left.unwrap();
    assert_eq!(
        (said.text.as_str(), said.diff.path.as_str()),
        ("1 file is still in the copy, not on main", "/d/run-bb.diff")
    );
    assert_eq!(page.inspector.diffs.iter().map(|d| d.path.as_str()).collect::<Vec<_>>(), ["/d/run-bb.diff"]);

    let mut run = Log { events: log.events.clone() };
    run.add(ev("run.crew").actor("user").data(json!({ "members": [] })));
    let page = page_of(&run, Lang::Zh);
    assert!(page.copy.is_none() && page.inspector.diffs.is_empty());

    log.add(left(0, ""));
    let page = page_of(&log, Lang::Zh);
    assert!(page.copy.unwrap().left.is_none() && page.inspector.diffs.is_empty());
}
