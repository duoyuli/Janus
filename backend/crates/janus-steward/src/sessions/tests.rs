//! The sessions kept whole: what of them is, that a read goes on where it stopped, whose leave it needs, and how
//! the conversation's agent reads them.

use super::{Went, db, files, janus_session};
use crate::agent::work::{Job, Task, Wake};
use crate::sources::Pace;
use crate::store::channels::{ChannelKind, ChannelsDb, Lapse, Lapsed, OutboxKind};
use crate::store::wiki::WikiDb;
use crate::store::{Item, MessageKind, Place, StewardDb};
use crate::testkit::{link_wechat, typed};
use crate::tests::ready;
use crate::{Source, SourceKind, Steward};
use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;
use janus_kernel::testkit::TestRecords;
use janus_library::loops::LoopDef;
use janus_model::record::log::Event;
use janus_model::record::{LogOwner, RecordKind, SoloKind};
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn said(at: &str, text: &str) -> Value {
    json!({ "type": "user", "cwd": "/work/shop", "timestamp": at, "message": { "role": "user", "content": text } })
}

fn replied(at: &str, part: Value) -> Value {
    json!({ "type": "assistant", "timestamp": at, "message": { "content": [part] } })
}

fn text(t: &str) -> Value {
    json!({ "type": "text", "text": t })
}

fn back(at: &str, id: &str, text: &str, wrong: bool) -> Value {
    let content = json!([{ "type": "tool_result", "tool_use_id": id, "content": text, "is_error": wrong }]);
    json!({ "type": "user", "timestamp": at, "message": { "role": "user", "content": content } })
}

/// A session in which a login that failed was looked into: two turns, a call that worked and one that did not.
fn login() -> Vec<Value> {
    let call =
        |id: &str, cmd: &str| json!({ "type": "tool_use", "id": id, "name": "Bash", "input": { "command": cmd } });
    vec![
        said("2026-12-01T08:00:00.000Z", "登录一直返回 401，查一下"),
        replied("2026-12-01T08:00:10.000Z", text("先看日志")),
        replied("2026-12-01T08:00:20.000Z", call("t1", "cat auth.log")),
        back("2026-12-01T08:00:21.000Z", "t1", "token expired 校验口令 sk-in-the-log", false),
        replied("2026-12-01T08:00:30.000Z", call("t2", "cargo test auth")),
        back("2026-12-01T08:00:50.000Z", "t2", "assertion failed: clock skew", true),
        replied("2026-12-01T08:01:00.000Z", text("服务器时钟快了五分钟，已经改成用 NTP 校准")),
        said("2026-12-01T08:02:00.000Z", "好，顺便写进运维文档"),
        replied("2026-12-01T08:03:00.000Z", text("写好了，在 docs/ops.md")),
    ]
}

fn write(path: &Path, lines: &[Value]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, lines.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap();
}

fn append(path: &Path, text: &str) {
    std::fs::OpenOptions::new().append(true).open(path).unwrap().write_all(text.as_bytes()).unwrap();
}

/// A steward with a sessions source over one folder of sessions and Janus's own; the folder and the source's id.
fn reading(name: &str) -> (Arc<Steward>, PathBuf, String) {
    let (app, d) = ready(name);
    let folder = d.join("claude/projects");
    std::fs::create_dir_all(&folder).unwrap();
    let records = json!([{ "of": "claude", "path": folder }]);
    let v = app.add_steward_source(typed(json!({ "kind": "sessions", "records": records }))).unwrap();
    (app, folder.join("-work-shop"), v["id"].as_str().unwrap().to_string())
}

/// Read whatever is new, to the end.
fn read(app: &Arc<Steward>) {
    for mut r in app.sessions_to_read().unwrap() {
        while app.read_part(&mut r).unwrap() == Went::More {}
    }
}

fn kept(app: &Steward) -> Vec<db::Session> {
    app.sessions_db(|c| db::latest(c, (0, i64::MAX), 100)).unwrap().unwrap_or_default()
}

/// Everything kept of session `n`, a line an entry.
fn entries(app: &Steward, n: i64) -> Vec<String> {
    let of = |c: &mut rusqlite::Connection| {
        db::heads(c, n)?.iter().map(|h| Ok(format!("{} {}", h.kind.as_str(), db::words(c, h.n)?.text))).collect()
    };
    app.sessions_db(of).unwrap().unwrap()
}

async fn call(app: &Arc<Steward>, job: Job, args: Value) -> (String, bool) {
    app.steward_tool(&mut Wake::new(Task::of(job), None, None), "search_conversation", &args, Lang::Zh).await
}

async fn found(app: &Arc<Steward>, args: Value) -> String {
    let (text, wrong) = call(app, Job::Reply, args.clone()).await;
    assert!(!wrong, "{args}: {text}");
    text
}

/// The number of the entry whose line has `what`.
fn number(text: &str, what: &str) -> i64 {
    let mut head = "";
    for line in text.lines() {
        head = if line.trim_start().starts_with('#') { line.trim_start() } else { head };
        if line.contains(what) {
            return head[1..].split(' ').next().unwrap().parse().unwrap();
        }
    }
    panic!("no {what} in {text}")
}

/// A name the person gave a session stays when a later read finds one its agent made up; another of
/// theirs replaces it.
#[test]
fn a_name_the_person_gave_outlasts_the_read_that_found_it() {
    let (app, dir, _) = reading("named");
    let file = dir.join("s1.jsonl");
    write(&file, &login());
    let called = |line: Value| {
        append(&file, &format!("{line}\n"));
        read(&app);
        kept(&app)[0].title.clone()
    };
    assert_eq!(called(json!({ "type": "ai-title", "aiTitle": "登录排查" })), "登录排查");
    assert_eq!(called(json!({ "type": "custom-title", "customTitle": "我的" })), "我的");
    assert_eq!(called(json!({ "type": "ai-title", "aiTitle": "又一个" })), "我的");
    assert_eq!(called(json!({ "type": "custom-title", "customTitle": "改过的" })), "改过的");
}

#[test]
fn a_session_is_kept_whole_and_read_on_from_where_it_stopped() {
    let (app, dir, _) = reading("whole");
    let file = dir.join("s1.jsonl");
    write(&file, &login());
    read(&app);
    let all = kept(&app);
    assert_eq!(all.len(), 1);
    let s = &all[0];
    assert_eq!((s.title.as_str(), s.project.as_str(), s.turns), ("登录一直返回 401，查一下", "/work/shop", 2));
    let before = entries(&app, s.n);
    assert_eq!(before.len(), 9, "{before:?}");
    assert!(before.contains(&"went_wrong assertion failed: clock skew".to_string()), "{before:?}");
    // What a call gave back is only noted: it is read again when asked for.
    assert!(before.contains(&"came_back ".to_string()), "{before:?}");

    read(&app);
    assert_eq!(entries(&app, s.n), before, "nothing new, nothing kept twice");

    // Half a line is left for the next read; the call it answers was in the read before.
    let call = json!({ "type": "tool_use", "id": "t9", "name": "Bash", "input": { "command": "just lint" } });
    append(&file, &format!("{}\n", replied("2026-12-01T08:04:00.000Z", call)));
    read(&app);
    let line = back("2026-12-01T08:04:09.000Z", "t9", "一处格式不对", true).to_string();
    let half = line.char_indices().nth(40).unwrap().0;
    append(&file, &line[..half]);
    read(&app);
    assert_eq!(entries(&app, s.n).len(), 10);
    append(&file, &format!("{}\n", &line[half..]));
    read(&app);
    let after = entries(&app, s.n);
    assert_eq!((after.len(), after.last().unwrap().as_str()), (11, "went_wrong 一处格式不对"));
    let tools = app
        .sessions_db(|c| {
            let last = db::heads(c, s.n)?.last().unwrap().n;
            Ok(db::words(c, last)?.tool)
        })
        .unwrap();
    assert_eq!(tools.as_deref(), Some("Bash"), "whose it is was in an earlier read");
}

#[test]
fn a_long_session_cut_short_goes_on_without_a_gap_or_a_double() {
    let (app, dir, _) = reading("cut-short");
    let filler = "日志".repeat(20_000);
    let lines: Vec<Value> =
        (0..30).map(|i| said("2026-12-01T08:00:00.000Z", &format!("第 {i:02} 句 {filler}"))).collect();
    write(&dir.join("long.jsonl"), &lines);
    let mut all = app.sessions_to_read().unwrap();
    assert!(app.read_part(&mut all[0]).unwrap() == Went::More, "more than one part");
    drop(all);
    let n = kept(&app)[0].n;
    assert!(entries(&app, n).len() < 30);
    // Janus stopped there and is started again.
    read(&app);
    let got = entries(&app, n);
    assert_eq!(got.len(), 30);
    for (i, e) in got.iter().enumerate() {
        assert!(e.starts_with(&format!("said 第 {i:02} 句")), "{i}: {}", &e[..40]);
    }
}

#[test]
fn a_file_written_anew_is_read_again_and_one_that_is_gone_leaves_what_was_kept() {
    let (app, dir, _) = reading("anew");
    let file = dir.join("s1.jsonl");
    write(&file, &login());
    read(&app);
    let n = kept(&app)[0].n;
    // As long as before or longer, but another text; then shorter.
    let mut other = login();
    other[0] = said("2026-12-01T08:00:00.000Z", "登录一直返回 403，查一下");
    other.push(said("2026-12-01T09:00:00.000Z", "再看一眼"));
    write(&file, &other);
    read(&app);
    assert_eq!(kept(&app)[0].n, n, "its number stays");
    assert_eq!((entries(&app, n).len(), kept(&app)[0].title.as_str()), (10, "登录一直返回 403，查一下"));
    write(&file, &[said("2026-12-01T08:00:00.000Z", "只剩这一句")]);
    read(&app);
    assert_eq!(entries(&app, n), ["said 只剩这一句"]);
    std::fs::remove_file(&file).unwrap();
    read(&app);
    assert_eq!(entries(&app, n), ["said 只剩这一句"]);
    // A line that does not read is passed over.
    write(&dir.join("s2.jsonl"), &[said("2026-12-02T08:00:00.000Z", "第二个")]);
    append(&dir.join("s2.jsonl"), "{broken\n");
    append(&dir.join("s2.jsonl"), &format!("{}\n", said("2026-12-02T08:01:00.000Z", "后面的")));
    read(&app);
    assert_eq!(kept(&app)[0].turns, 2);
}

#[test]
fn nothing_is_read_without_consent_or_outside_the_source() {
    let (app, dir, id) = reading("scope");
    write(&dir.join("s1.jsonl"), &login());
    write(&dir.parent().unwrap().parent().unwrap().join("elsewhere/s2.jsonl"), &login());
    // Consent withdrawn while a read is under way: the part in hand is not written.
    let mut all = app.sessions_to_read().unwrap();
    assert_eq!(all.len(), 1, "only the folder picked");
    app.steward_consent(typed(json!({ "agree": false }))).unwrap();
    assert!(app.read_part(&mut all[0]).unwrap() == Went::Stop);
    assert!(kept(&app).is_empty() && app.sessions_to_read().unwrap().is_empty());
    app.steward_consent(typed(json!({ "agree": true }))).unwrap();
    // Paused, the same; what is kept stays.
    read(&app);
    app.update_steward_source(&id, typed(json!({ "enabled": false }))).unwrap();
    append(&dir.join("s1.jsonl"), &format!("{}\n", said("2026-12-01T09:00:00.000Z", "暂停以后说的")));
    read(&app);
    assert_eq!(kept(&app)[0].turns, 2);
    app.update_steward_source(&id, typed(json!({ "enabled": true }))).unwrap();
    read(&app);
    assert_eq!(kept(&app)[0].turns, 3);
    // The folder taken out while a read is under way: what was kept goes, and the read adds nothing.
    append(&dir.join("s1.jsonl"), &format!("{}\n", said("2026-12-01T09:01:00.000Z", "目录去掉以后")));
    let mut all = app.sessions_to_read().unwrap();
    app.update_steward_source(&id, typed(json!({ "records": [] }))).unwrap();
    assert!(app.read_part(&mut all[0]).unwrap() == Went::Done);
    assert!(kept(&app).is_empty());
}

#[tokio::test]
async fn a_deleted_session_is_not_read_again_and_its_item_goes() {
    let (app, dir, id) = reading("dropped");
    let file = dir.join("s1.jsonl");
    write(&file, &login());
    read(&app);
    app.collect_steward(&[SourceKind::Sessions], Pace::Now).await.unwrap();
    assert_eq!(app.k.db.find_items("", None, 10).unwrap().len(), 1);
    let n = kept(&app)[0].n;
    let mut going = {
        append(&file, &format!("{}\n", said("2026-12-01T09:00:00.000Z", "删掉以后说的")));
        app.sessions_to_read().unwrap()
    };
    assert!(app.drop_session(n).unwrap());
    assert!(!app.drop_session(n).unwrap(), "gone already");
    assert!(app.read_part(&mut going[0]).unwrap() == Went::Done, "the read under way keeps nothing");
    read(&app);
    app.collect_steward(&[SourceKind::Sessions], Pace::Now).await.unwrap();
    assert!(kept(&app).is_empty() && app.k.db.find_items("", None, 10).unwrap().is_empty());
    assert!(file.exists(), "the agent's own file is not touched");
    let (text, wrong) = call(&app, Job::Reply, json!({ "session": n })).await;
    assert!(wrong && !text.contains("401"), "{text}");
    // Taken out and added again, the source still leaves it out.
    app.remove_steward_source(&id).unwrap();
    let records = json!([{ "of": "claude", "path": dir.parent().unwrap() }]);
    app.add_steward_source(typed(json!({ "kind": "sessions", "records": records }))).unwrap();
    read(&app);
    assert!(kept(&app).is_empty());
}

#[test]
fn forgetting_the_steward_takes_the_sessions_and_only_the_person_reads_the_file() {
    let (app, dir, _) = reading("forget-sessions");
    write(&dir.join("s1.jsonl"), &login());
    read(&app);
    let path = app.k.cfg.layout.steward_sessions();
    assert!(janus_base::testkit::system::is_owner_only(&path));
    // SQLite makes these itself.
    for end in ["-wal", "-shm"] {
        let mut file = path.clone().into_os_string();
        file.push(end);
        let file = PathBuf::from(file);
        assert!(!file.exists() || janus_base::testkit::system::only_owner_reads(&file), "{end}");
    }
    let mut going = {
        append(&dir.join("s1.jsonl"), &format!("{}\n", said("2026-12-01T09:00:00.000Z", "还在读")));
        app.sessions_to_read().unwrap()
    };
    app.forget_steward().unwrap();
    assert!(!path.exists());
    assert!(app.read_part(&mut going[0]).unwrap() == Went::Stop);
    assert!(!path.exists(), "a read under way does not make it again");
}

fn event(app: &Steward, id: &str, seq: i64, actor: &str, kind: &str, data: Value) {
    let e = Event {
        owner: LogOwner::Run,
        record_id: id.into(),
        seq,
        ts: 1_764_576_000_000 + seq * 1000,
        kind: kind.into(),
        actor: actor.into(),
        to: None,
        subtask: None,
        attempt: None,
        text: String::new(),
        data: Some(data),
    };
    app.k.db.insert_event(&e).unwrap();
}

#[tokio::test]
async fn januss_own_records_are_kept_from_their_logs() {
    let (app, _, _) = reading("own");
    app.k.db.insert_record("g1", RecordKind::Goal, "把结账页改成两步", "/work/site", &json!({}), 800).unwrap();
    event(&app, "g1", 1, "user", "user.message", json!({ "id": "m1", "text": "/goal 把结账页改成两步（包装）" }));
    event(&app, "g1", 2, "janus", "user.message", json!({ "id": "m2", "text": "给负责人的说明" }));
    event(&app, "g1", 3, "lead", "member.message", json!({ "text": "先改表单" }));
    event(&app, "g1", 4, "user", "user.message", json!({ "id": "m3", "text": "撤回的话" }));
    event(&app, "g1", 5, "user", "user.message", json!({ "id": "m4", "text": "周五前上线" }));
    read(&app);
    let n = kept(&app)[0].n;
    assert_eq!(entries(&app, n), ["said 把结账页改成两步", "replied 先改表单", "said 撤回的话", "said 周五前上线"]);
    // Taken back after it was kept, it goes; the rest reads on.
    event(&app, "g1", 6, "user", "message.retracted", json!({ "id": "m3" }));
    event(&app, "g1", 7, "lead", "member.message", json!({ "text": "上线了" }));
    read(&app);
    assert_eq!(entries(&app, n), ["said 把结账页改成两步", "replied 先改表单", "said 周五前上线", "replied 上线了"]);
    assert!(!found(&app, json!({ "sessions": true, "words": "撤回的话" })).await.contains(&format!("会话 {n}")));
    // The record deleted, what was kept of it goes.
    app.forget_janus_session("g1").unwrap();
    assert!(kept(&app).is_empty());
    assert_eq!(janus_session("g1"), "janus:g1");
}

/// Delete record `id` as `Sessions::remove_record` does: the rows, then those who hear of it.
fn delete(app: &Steward, id: &str) {
    let owner = app.k.db.record(id).unwrap().unwrap().kind.owner();
    app.k.db.delete_record(id, owner).unwrap();
    app.forget_janus_session(id).unwrap();
}

fn begin(app: &Steward, id: &str, kind: RecordKind, goal: &str) {
    app.k.db.insert_record(id, kind, goal, "/work/site", &json!({}), 800).unwrap();
}

/// The titles of the items there are, in order.
fn items(app: &Steward) -> Vec<String> {
    let mut all: Vec<String> = app.k.db.find_items("", None, 100).unwrap().into_iter().map(|i| i.title).collect();
    all.sort();
    all
}

/// A chat or a run deleted takes the item collected of it, its words in the full-text index too, and
/// nothing else: not another record's, nor an agent's own session or a file that speaks of it.
/// So it does with the source paused.
#[tokio::test]
async fn a_deleted_record_takes_its_item_and_no_other() {
    let (app, dir, id) = reading("own-items");
    let notes = dir.ancestors().nth(3).unwrap().join("notes");
    std::fs::create_dir_all(&notes).unwrap();
    std::fs::write(notes.join("a.md"), "g1 那个任务说的 koalaword，janus:g1").unwrap();
    app.add_steward_source(typed(json!({ "kind": "folder", "path": notes }))).unwrap();
    write(&dir.join("s1.jsonl"), &[said("2026-12-01T09:00:00.000Z", "koalaword 在 Claude 里说的")]);
    begin(&app, "g1", RecordKind::Goal, "koalaword 任务");
    begin(&app, "g12", RecordKind::Goal, "koalaword 另一个任务");
    app.collect_steward(SourceKind::ALL, Pace::Now).await.unwrap();
    assert_eq!(app.k.db.find_items("koalaword", None, 10).unwrap().len(), 4, "{:?}", items(&app));
    let words = || -> i64 {
        let conn = app.k.db.conn();
        conn.query_row("SELECT COUNT(*) FROM steward_items_terms", [], |r| r.get(0)).unwrap()
    };
    assert_eq!(words(), 4);

    delete(&app, "g1");
    assert_eq!(words(), 3, "gone from the index at once, before the next search");
    let left = items(&app);
    assert!(left.len() == 3 && !left.iter().any(|t| t.ends_with("· koalaword 任务")), "{left:?}");

    app.update_steward_source(&id, typed(json!({ "enabled": false }))).unwrap();
    delete(&app, "g12");
    assert_eq!(items(&app).len(), 2, "{:?}", items(&app));
    app.update_steward_source(&id, typed(json!({ "enabled": true }))).unwrap();
    app.collect_steward(SourceKind::ALL, Pace::Now).await.unwrap();
    assert_eq!(items(&app).len(), 2, "nor is it collected again");
}

/// A record deleted after a collection read it and before that is written is not written: only the
/// others of the same collection are.
#[test]
fn a_record_deleted_while_it_is_collected_leaves_no_item() {
    let (app, _, id) = reading("own-collecting");
    begin(&app, "g1", RecordKind::Goal, "删掉的");
    begin(&app, "g2", RecordKind::Goal, "留着的");
    let read = app.janus_items(&id, crate::JanusRecords::ALL, &Default::default()).unwrap();
    assert_eq!(read.len(), 2);
    delete(&app, "g1");
    assert_eq!(app.k.db.keep_record_items(&id, &read).unwrap(), 1);
    assert!(items(&app).len() == 1 && items(&app)[0].ends_with("留着的"), "{:?}", items(&app));
}

/// A session deleted while a look has it in hand: the look writes nothing more, and what is left is
/// looked over again without it.
#[tokio::test]
async fn a_look_whose_session_is_deleted_begins_again_without_it() {
    let (app, dir, id) = reading("own-looking");
    let go = dir.ancestors().nth(3).unwrap().join("go");
    app.save_steward_settings(typed(json!({ "briefOn": false }))).unwrap();
    begin(&app, "g1", RecordKind::Goal, "koalaword 任务");
    // Read in this order: it waits, then writes.
    for (key, line) in
        [("a", format!("wait {}", go.display())), ("b", r#"call add_follow_up {"text":"记一条"}"#.to_string())]
    {
        let item = Item {
            id: format!("i-{key}"),
            source: id.clone(),
            key: key.into(),
            title: key.into(),
            body: line,
            summary: String::new(),
            at: 1,
            link: String::new(),
            place: Place::Whole,
        };
        app.k.db.keep_items(&id, &[item], &[]).unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(3)).await;
    }
    let prompt = || prompt(&app);
    app.steward_organize_now().unwrap();
    janus_base::testkit::until("the look has the session in hand", || prompt().contains("koalaword")).await;
    delete(&app, "g1");
    std::fs::write(&go, "").unwrap();
    app.back_done().await;
    assert!(prompt().contains("记一条") && !prompt().contains("koalaword"), "looked over again: {}", prompt());
    let noted = app.k.db.follow_ups(0).unwrap();
    assert_eq!(noted.len(), 1, "written by the second look alone: {noted:?}");
    assert!(app.organized_until().unwrap().is_some());
}

/// What the last wake was asked.
fn prompt(app: &Steward) -> String {
    let text = std::fs::read_to_string(app.k.cfg.layout.steward_tmp().join("start.json")).unwrap_or_default();
    let v: Option<Value> = serde_json::from_str(&text).ok();
    v.and_then(|v| v["prompt"].as_str().map(str::to_string)).unwrap_or_default()
}

/// A routine that has read a session the person deletes meanwhile drafts nothing from it: it is done
/// again with what is left, and with nothing left there is no draft.
#[tokio::test]
async fn a_routine_whose_session_is_deleted_is_done_again_without_it() {
    use crate::routines::RoutineAct;
    use crate::store::routines::{RoutineDb, RoutineOutcome};
    let (app, dir, _) = reading("own-routine");
    let go = dir.ancestors().nth(3).unwrap().join("go");
    app.save_steward_settings(typed(json!({ "briefOn": false }))).unwrap();
    begin(&app, "g1", RecordKind::Goal, "koalaword 甲");
    begin(&app, "g2", RecordKind::Goal, "koalaword 乙");
    app.collect_steward(SourceKind::ALL, Pace::Now).await.unwrap();
    let look = format!("看看\nwait {}\ncall write_draft {{\"text\":\"草稿\"}}", go.display());
    let terms = json!({ "name": "整理", "words": ["koalaword"], "look": look, "deliver": "一份草稿" });
    let said = crate::tests::say(&app, &format!("call propose_routine {terms}")).await;
    assert!(said.contains("已提议"), "{said}");
    let n = app.proposals().unwrap()[0].n;
    app.act_on_routine(n, RoutineAct::Agree).unwrap();
    let last = || app.k.db.routine_runs(n, false, 1).unwrap()[0].end.clone().unwrap().outcome;

    app.act_on_routine(n, RoutineAct::Run).unwrap();
    janus_base::testkit::until("both are in hand", || prompt(&app).contains("甲") && prompt(&app).contains("乙")).await;
    delete(&app, "g1");
    std::fs::write(&go, "").unwrap();
    app.back_done().await;
    assert!(prompt(&app).contains("乙") && !prompt(&app).contains("甲"), "done again: {}", prompt(&app));
    assert_eq!(last(), RoutineOutcome::Drafted);

    std::fs::remove_file(&go).unwrap();
    std::fs::remove_file(app.k.cfg.layout.steward_tmp().join("start.json")).unwrap();
    app.act_on_routine(n, RoutineAct::Run).unwrap();
    janus_base::testkit::until("the other is in hand", || prompt(&app).contains("乙")).await;
    delete(&app, "g2");
    std::fs::write(&go, "").unwrap();
    app.back_done().await;
    assert_eq!(last(), RoutineOutcome::Nothing);
    let drafts = app.k.db.messages(0).unwrap().into_iter().filter(|m| m.kind == crate::store::MessageKind::Routine);
    assert_eq!(drafts.count(), 1);
}

/// Once a session a background wake has seen is gone it writes neither the wiki nor a follow-up; the
/// conversation's agent, which answers the person, still does. A file gone from a folder stops nothing.
#[tokio::test]
async fn a_background_wake_writes_nothing_once_its_session_is_gone() {
    let (app, dir, _) = reading("own-wake");
    let notes = dir.ancestors().nth(3).unwrap().join("notes");
    std::fs::create_dir_all(&notes).unwrap();
    std::fs::write(notes.join("a.md"), "koalaword 文件").unwrap();
    app.add_steward_source(typed(json!({ "kind": "folder", "path": notes }))).unwrap();
    begin(&app, "g1", RecordKind::Goal, "koalaword 任务");
    app.collect_steward(SourceKind::ALL, Pace::Now).await.unwrap();
    let mut wakes: Vec<Wake> =
        [Job::Organize, Job::Routine, Job::Reply].map(|j| Wake::new(Task::of(j), None, None)).into();
    let note =
        async |w: &mut Wake, text: &str| app.steward_tool(w, "add_follow_up", &json!({ "text": text }), Lang::Zh).await;
    for w in &mut wakes {
        let (found, _) = app.steward_tool(w, "search_items", &json!({ "words": "koalaword" }), Lang::Zh).await;
        assert!(found.contains("任务") && found.contains("a.md"), "{found}");
    }
    std::fs::remove_file(notes.join("a.md")).unwrap();
    app.collect_steward(SourceKind::ALL, Pace::Now).await.unwrap();
    assert_eq!(items(&app).len(), 1);
    assert!(!note(&mut wakes[0], "文件没了").await.1, "a file gone stops nothing");
    delete(&app, "g1");
    for w in &mut wakes[..2] {
        let (text, wrong) = note(w, "从删掉的任务里来的").await;
        assert!(wrong && w.cut_short && text.contains("刚被用户删掉"), "{text}");
    }
    assert!(!note(&mut wakes[2], "用户让记的").await.1);
}

/// What the person answered, refused and stopped, and what a call came to, are each told apart, with what
/// was asked beside them; a member's answer to a question is not the person's.
#[test]
fn januss_own_records_tell_answers_refusals_and_calls_apart() {
    let (app, _, _) = reading("own-kinds");
    app.k.db.insert_record("g1", RecordKind::Goal, "把结账页改成两步", "/work/site", &json!({}), 800).unwrap();
    let log = [
        ("lead", "question.asked", json!({ "key": "q1", "question": "用哪个库？" })),
        ("user", "question.answered", json!({ "key": "q1", "answer": "sqlx" })),
        ("member:m1", "question.asked", json!({ "key": "q2", "question": "问负责人的" })),
        ("lead", "question.answered", json!({ "key": "q2", "answer": "负责人答的" })),
        ("lead", "approval.requested", json!({ "key": "a1", "title": "git push" })),
        ("user", "approval.denied", json!({ "key": "a1" })),
        (
            "lead",
            "tool.call",
            json!({ "callId": "t1", "tool": "Bash", "input": "cargo test", "output": "exit 1", "status": "failed" }),
        ),
        ("lead", "subagent.spawned", json!({ "id": "k1", "name": "查排序", "prompt": "查还有哪些列表用了同样的排序" })),
        ("lead", "subagent.ended", json!({ "id": "k1", "name": "查排序", "state": "completed", "said": "共 3 处" })),
        ("user", "run.cancelled", json!({})),
    ];
    for (i, (actor, kind, data)) in log.into_iter().enumerate() {
        event(&app, "g1", i as i64 + 1, actor, kind, data);
    }
    read(&app);
    let all = entries(&app, kept(&app)[0].n);
    assert_eq!(
        all,
        [
            "said 把结账页改成两步",
            "answered 用哪个库？ → sqlx",
            "refused git push",
            "called cargo test",
            "went_wrong exit 1",
            "called 查排序",
            "came_back ",
            "stopped "
        ]
    );
}

/// The goal of a run a chat dispatched is that chat's agent's, by name, and so is not the person's.
#[test]
fn the_goal_a_chat_gave_is_not_the_persons_word() {
    let (app, _, _) = reading("own-dispatched");
    let desk = json!({ "members": [{
        "id": "lead", "name": "项目主控", "duty": "", "agent": "fake", "agentName": "Codex", "lead": true, "model": "",
        "effort": "", "session": {}, "permission": "", "kind": "codex", "prompt": "", "employeePrompt": "",
        "resources": [], "employee": "project-hub", "employeeVersion": null, "fixed": "project-hub",
    }] });
    app.k.db.insert_record("c1", RecordKind::Solo(SoloKind::Chat), "对账", "/work/site", &desk, 700).unwrap();
    begin(&app, "g1", RecordKind::Goal, "把对账拆开做");
    app.k.db.conn().execute("UPDATE runs SET chat_id = 'c1', origin = 'chat' WHERE id = 'g1'", []).unwrap();
    event(&app, "g1", 1, "janus", "question.answered", json!({ "key": "q1", "answer": "按月", "by": "chat" }));
    read(&app);
    let run = kept(&app).into_iter().find(|s| s.key.contains("g1")).unwrap();
    assert_eq!(entries(&app, run.n), ["replied 把对账拆开做"]);
    assert_eq!(app.sessions_db(|c| Ok(db::heads(c, run.n)?.remove(0).who)).unwrap().unwrap(), "项目主控");
}

/// So it is with what a Loop dispatched and says there.
#[test]
fn what_a_loop_dispatched_and_says_is_not_the_persons_word() {
    let (app, _, _) = reading("own-looped");
    let watch = json!({
        "id": "l1", "project": "p", "name": "看看 CI", "by": { "agent": "fake" }, "prompt": "看 CI", "schedule": null,
        "to": null, "state": "active", "solo": "s1",
    });
    app.k.db.put(&serde_json::from_value::<LoopDef>(watch).unwrap(), 1).unwrap();
    begin(&app, "g1", RecordKind::Goal, "修好 lint");
    app.k
        .db
        .conn()
        .execute("UPDATE runs SET loop_id = 'l1', dispatch_key = 'ci', origin = 'loop' WHERE id = 'g1'", [])
        .unwrap();
    let said = json!({ "id": "m1", "text": "CI 又红了", "by": "loop", "byName": "看看 CI" });
    event(&app, "g1", 1, "janus", "user.message", said);
    read(&app);
    let run = kept(&app).into_iter().find(|s| s.key.contains("g1")).unwrap();
    assert_eq!(entries(&app, run.n), ["replied 修好 lint"]);
    assert_eq!(app.sessions_db(|c| Ok(db::heads(c, run.n)?.remove(0).who)).unwrap().unwrap(), "看看 CI");
}

/// A record deleted while a part of it is in hand, its first or a later one: that part is not written.
#[test]
fn a_record_deleted_while_it_is_read_is_not_kept() {
    let (app, _, _) = reading("own-gone");
    let begin = |id: &str| {
        app.k.db.insert_record(id, RecordKind::Goal, "把结账页改成两步", "/work/site", &json!({}), 800).unwrap();
        event(&app, id, 1, "lead", "member.message", json!({ "text": "先改表单" }));
    };
    // As `Sessions::remove_record` does: the rows, then those who hear of it.
    let delete = |id: &str| {
        app.k.db.delete_record(id, LogOwner::Run).unwrap();
        app.forget_janus_session(id).unwrap();
    };
    // Its record was read already, as when it goes between the reading and the writing.
    let in_hand = || {
        let mut part = app.sessions_to_read().unwrap().remove(0);
        let super::Of::Janus { id, row, .. } = &mut part.of else { panic!("one of Janus's") };
        let there = app.k.db.record(id).unwrap().unwrap();
        let of = super::janus::Of::new(&there);
        *row = Some(Box::new((there, of)));
        part
    };
    begin("g1");
    let mut part = in_hand();
    delete("g1");
    assert!(app.read_part(&mut part).unwrap() == Went::Done);
    assert!(kept(&app).is_empty(), "nothing to find until the next read settles it");

    // One kept in part before goes whole, and the part in hand does not bring it back.
    begin("g2");
    read(&app);
    assert_eq!(kept(&app).len(), 1);
    event(&app, "g2", 2, "lead", "member.message", json!({ "text": "上线了" }));
    let mut part = in_hand();
    delete("g2");
    assert!(app.read_part(&mut part).unwrap() == Went::Done && kept(&app).is_empty());
}

/// List, outline, everything, one in full: what a call gave back is read again from the file.
#[tokio::test]
async fn the_agent_reads_from_the_list_down_to_an_entry() {
    let (app, dir, _) = reading("lookup");
    let file = dir.join("s1.jsonl");
    write(&file, &login());
    write(&dir.join("s2.jsonl"), &[said("2026-12-03T08:00:00.000Z", "给首页换一张图")]);
    read(&app);
    let list = found(&app, json!({ "sessions": true })).await;
    let place = |what: &str| list.find(what).unwrap_or_else(|| panic!("no {what} in {list}"));
    assert!(place("给首页换一张图") < place("登录一直返回 401"), "the latest first: {list}");
    assert!(list.contains("shop") && list.contains("Claude Code") && list.contains("不是用户现在的要求"), "{list}");
    let n = kept(&app).iter().find(|s| s.turns == 2).unwrap().n;

    let hit = found(&app, json!({ "sessions": true, "words": "时钟 NTP" })).await;
    assert!(hit.contains(&format!("会话 {n}")) && hit.contains("五分钟") && !hit.contains("给首页"), "{hit}");
    let day = |from: &str, to: &str| json!({ "sessions": true, "from": from, "to": to });
    let on = found(&app, day("2026-12-02", "2026-12-04")).await;
    assert!(on.contains("给首页") && !on.contains("401"), "{on}");
    let (text, wrong) = call(&app, Job::Reply, day("上周", "")).await;
    assert!(wrong && text.contains("2026-12-01"), "{text}");

    let outline = found(&app, json!({ "session": n })).await;
    for there in ["登录一直返回 401", "时钟快了五分钟", "2 次调用，1 次失败", "写进运维文档", "docs/ops.md"]
    {
        assert!(outline.contains(there), "{there}: {outline}");
    }
    for not in ["先看日志", "cat auth.log", "clock skew"] {
        assert!(!outline.contains(not), "{not} is no part of an outline: {outline}");
    }
    let every = found(&app, json!({ "session": n, "every": true })).await;
    assert!(every.contains("cat auth.log") && every.contains("clock skew") && every.contains("先看日志"), "{every}");
    assert!(!every.contains("sk-in-the-log"), "what came back is only noted: {every}");
    let output = number(&every, "返回 Bash");
    let whole = found(&app, json!({ "entry": output, "session": n })).await;
    assert!(whole.contains("token expired 校验口令 sk-in-the-log"), "keys are not masked: {whole}");
    let later = found(&app, json!({ "session": n, "after": number(&outline, "五分钟") })).await;
    assert!(later.contains("写进运维文档") && !later.contains("返回 401，查一下\n"), "{later}");

    // Gone, or another text in its place: said so, and nothing else is shown for it.
    let mut other = login();
    other[3] = back("2026-12-01T08:00:21.000Z", "t1", "别的内容", false);
    write(&file, &other);
    let gone = found(&app, json!({ "session": n, "entry": output })).await;
    assert!(gone.contains("读不到了") && !gone.contains("别的内容"), "{gone}");
    std::fs::remove_file(&file).unwrap();
    assert!(found(&app, json!({ "session": n, "entry": output })).await.contains("读不到了"));
}

/// Background wakes read words from outside: they are not let into the sessions.
#[tokio::test]
async fn a_background_wake_does_not_reach_the_sessions() {
    let (app, dir, _) = reading("background");
    write(&dir.join("s1.jsonl"), &login());
    read(&app);
    for job in [Job::Organize, Job::Revisit] {
        let (text, wrong) = call(&app, job, json!({ "sessions": true, "words": "401" })).await;
        assert!(wrong && !text.contains("登录"), "{job:?}: {text}");
    }
    assert!(found(&app, json!({ "sessions": true, "words": "401" })).await.contains("登录"));
}

#[tokio::test]
async fn without_the_source_the_agent_is_told_there_is_none() {
    let (app, _) = ready("no-source");
    assert!(app.k.db.list::<Source>().unwrap().is_empty());
    let (text, wrong) = call(&app, Job::Reply, json!({ "sessions": true })).await;
    assert!(wrong && text.contains("没有加「Agent 会话」"), "{text}");
}

#[test]
fn the_card_lists_and_searches_what_is_kept() {
    let (app, dir, _) = reading("card");
    let view = || app.steward_view(Lang::Zh, None).unwrap()["sources"][0]["sessions"].clone();
    assert_eq!(view()["line"], "还没有存下会话");
    // The computer goes by the name the page's heading has for it.
    for lang in [Lang::Zh, Lang::En] {
        let page = app.steward_view(lang, None).unwrap();
        let (here, note) = (&page["setup"]["parts"][0]["title"], &page["sources"][0]["sessions"]["note"]);
        let (here, note) = (here.as_str().unwrap().to_lowercase(), note.as_str().unwrap().to_lowercase());
        assert!(!here.is_empty() && note.contains(&here), "{here}: {note}");
    }
    write(&dir.join("s1.jsonl"), &login());
    write(&dir.join("s2.jsonl"), &[said("2026-12-03T08:00:00.000Z", "给首页换一张图")]);
    read(&app);
    assert_eq!(view()["line"], "存了 2 个会话");
    let titles = |words: &str, most: usize| -> Vec<String> {
        let page = app.sessions_page(words, most, Lang::Zh).unwrap();
        page["rows"].as_array().unwrap().iter().map(|r| r["title"].as_str().unwrap().to_string()).collect()
    };
    assert_eq!(titles("", 0), ["给首页换一张图", "登录一直返回 401，查一下"]);
    assert_eq!(titles("", 1), ["给首页换一张图"]);
    assert_eq!(app.sessions_page("", 1, Lang::Zh).unwrap()["next"], 31, "there are more");
    assert!(app.sessions_page("", 0, Lang::Zh).unwrap()["next"].is_null());
    assert_eq!(titles("NTP", 0), ["登录一直返回 401，查一下"], "by what was said in it");
    assert_eq!(app.sessions_page("量子", 0, Lang::Zh).unwrap()["empty"], "没有找到");
    assert!(files::lines(&dir.join("none.jsonl"), 0).is_err());
}

/// As an upgrade leaves a person who agreed before whole sessions were kept.
fn agreed_before(app: &Steward) {
    let mut s = app.steward_settings().unwrap();
    s.sessions_untold = true;
    app.k.db.put_app_setting(&s, 1).unwrap();
}

/// What Janus told of the upgrade, by message id.
fn told(app: &Steward) -> Vec<(String, String)> {
    let all = app.k.db.messages(0).unwrap().into_iter();
    all.filter(|m| m.kind == MessageKind::Upgrade).map(|m| (m.id, m.text)).collect()
}

/// Told first, then read; once, however often it is read or Janus starts again.
#[test]
fn who_agreed_before_is_told_once_before_anything_is_read() {
    let (app, dir, _) = reading("told");
    write(&dir.join("s1.jsonl"), &login());
    let mut going = app.sessions_to_read().unwrap();
    assert!(told(&app).is_empty(), "who agrees now has read it already");
    agreed_before(&app);
    assert!(
        app.read_part(&mut going[0]).unwrap() == Went::Stop && kept(&app).is_empty(),
        "nothing before they are told"
    );
    let all = app.sessions_to_read().unwrap();
    let said = told(&app);
    assert_eq!((all.len(), said.len()), (1, 1));
    assert!(kept(&app).is_empty(), "told before the first is kept");
    for what in ["Agent 的回答和工具记录", "密钥不遮", "选的模型", "去掉某个目录", "删除某个存下的会话"]
    {
        assert!(said[0].1.contains(what), "{what}: {}", said[0].1);
    }
    assert!(!app.steward_settings().unwrap().sessions_untold, "kept on record, so a restart does not say it again");
    read(&app);
    read(&app);
    assert_eq!((kept(&app).len(), told(&app)), (1, said));
    // Nor does it come back once the person cleared the conversation.
    app.k.db.clear_conversation().unwrap();
    read(&app);
    assert!(told(&app).is_empty());
}

/// Could the message not be written, nothing is read, and it is told the next time.
#[test]
fn what_cannot_be_told_is_not_read() {
    let (app, dir, _) = reading("untold");
    write(&dir.join("s1.jsonl"), &login());
    agreed_before(&app);
    let run = |sql: &str| app.k.db.conn().execute_batch(sql).unwrap();
    run("CREATE TRIGGER full BEFORE INSERT ON steward_messages BEGIN SELECT RAISE(ABORT, 'disk full'); END;");
    assert!(app.sessions_to_read().is_err());
    assert!(app.steward_settings().unwrap().sessions_untold && told(&app).is_empty() && kept(&app).is_empty());
    run("DROP TRIGGER full;");
    read(&app);
    assert_eq!((told(&app).len(), kept(&app).len()), (1, 1));
}

#[test]
fn a_paused_source_is_told_of_when_it_goes_on_and_new_consent_needs_no_telling() {
    let (app, dir, id) = reading("told-paused");
    write(&dir.join("s1.jsonl"), &login());
    app.update_steward_source(&id, typed(json!({ "enabled": false }))).unwrap();
    agreed_before(&app);
    read(&app);
    assert!(told(&app).is_empty() && app.steward_settings().unwrap().sessions_untold, "still to be told");
    app.update_steward_source(&id, typed(json!({ "enabled": true }))).unwrap();
    read(&app);
    assert_eq!((told(&app).len(), kept(&app).len()), (1, 1));

    // Withdrawn before they were told: not told, and agreeing anew they read it there.
    let (app, dir, _) = reading("told-anew");
    write(&dir.join("s1.jsonl"), &login());
    agreed_before(&app);
    app.steward_consent(typed(json!({ "agree": false }))).unwrap();
    read(&app);
    assert!(told(&app).is_empty() && kept(&app).is_empty());
    app.steward_consent(typed(json!({ "agree": true }))).unwrap();
    read(&app);
    assert_eq!((told(&app).len(), kept(&app).len()), (0, 1));

    // Without the source there is nothing to tell of.
    let (app, _, id) = reading("told-none");
    app.remove_steward_source(&id).unwrap();
    agreed_before(&app);
    read(&app);
    assert!(told(&app).is_empty());
}

/// To WeChat as the other lines Janus writes: while it is connected.
#[test]
fn what_an_upgrade_changed_goes_to_wechat_while_connected() {
    let (app, _, _) = reading("told-wechat");
    link_wechat(&app);
    agreed_before(&app);
    read(&app);
    let (id, text) = told(&app).pop().unwrap();
    let (kind, m) = app.k.db.outbox_to_go(&id, ChannelKind::Wechat).unwrap().expect("waits to go to WeChat");
    assert_eq!((kind, m.text), (OutboxKind::Upgrade, text));

    let (app, _, _) = reading("told-lapsed");
    link_wechat(&app);
    let mut link = app.k.db.channel_link(ChannelKind::Wechat).unwrap().unwrap();
    link.lapse = Some(Lapsed { how: Lapse::Stopped, at: 1 });
    app.k.db.put_channel_link(&link).unwrap();
    agreed_before(&app);
    read(&app);
    let (id, _) = told(&app).pop().unwrap();
    assert!(app.k.db.outbox_to_go(&id, ChannelKind::Wechat).unwrap().is_none());
}

/// Agreeing starts the read by itself: a source added before is not left to its next turn.
#[tokio::test(flavor = "multi_thread")]
async fn agreeing_reads_what_was_added_before() {
    let (app, d, _) = reading("sessions-agreed");
    app.steward_consent(typed(json!({ "agree": false }))).unwrap();
    write(&d.join("s1.jsonl"), &login());
    app.read_sessions().await;
    assert!(kept(&app).is_empty(), "nothing before they agree");
    app.steward_consent(typed(json!({ "agree": true }))).unwrap();
    for _ in 0..500 {
        if !kept(&app).is_empty() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("what was added before is read once they agree");
}

/// What was deleted is in none of the files soon after, the full-text index and the log among them,
/// whichever way it went.
#[tokio::test(flavor = "multi_thread")]
async fn what_was_deleted_leaves_no_word_in_the_files() {
    let (app, dir, id) = reading("wiped");
    let at = "2026-12-01T08:00:00.000Z";
    for i in 0..5 {
        write(&dir.join(format!("other-{i}.jsonl")), &[said(at, &format!("staysword 第 {i} 个"))]);
    }
    write(&dir.join("one.jsonl"), &[said(at, "droppedword 要删的")]);
    write(&dir.join("anew.jsonl"), &[said(at, "rewrittenword 要改的")]);
    app.k.db.insert_record("g1", RecordKind::Goal, "goalword", "/work/site", &json!({}), 800).unwrap();
    event(&app, "g1", 1, "user", "user.message", json!({ "id": "m1", "text": "retractedword" }));
    app.read_sessions().await;
    let has = |word: &str| {
        let path = app.k.cfg.layout.steward_sessions();
        let mut log = path.clone().into_os_string();
        log.push("-wal");
        [path, PathBuf::from(log)].iter().any(|f| {
            let all = std::fs::read(f).unwrap_or_default();
            all.windows(word.len()).any(|w| w.eq_ignore_ascii_case(word.as_bytes()))
        })
    };
    // Whoever reads at the time does it: waited for, not called for here.
    let until = async |there: bool, words: &[&str]| {
        for _ in 0..500 {
            if words.iter().all(|w| has(w) == there) {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("in the files, wanted {there}: {:?}", words.iter().map(|w| has(w)).collect::<Vec<_>>());
    };
    until(true, &["staysword", "droppedword", "rewrittenword", "goalword", "retractedword"]).await;
    let n = kept(&app).iter().find(|s| s.title.starts_with("dropped")).unwrap().n;
    app.drop_session(n).unwrap();
    until(false, &["droppedword"]).await;
    write(&dir.join("anew.jsonl"), &[said(at, "另一句")]);
    event(&app, "g1", 2, "user", "message.retracted", json!({ "id": "m1" }));
    app.read_sessions().await;
    until(false, &["rewrittenword", "retractedword"]).await;
    assert!(has("goalword"));
    app.k.db.delete_record("g1", LogOwner::Run).unwrap();
    app.forget_janus_session("g1").unwrap();
    until(false, &["goalword"]).await;
    assert!(found(&app, json!({ "sessions": true, "words": "staysword" })).await.contains("最相关"));
    app.remove_steward_source(&id).unwrap();
    until(false, &["staysword"]).await;
}

/// The file damaged, the card of its source says so, and the steward's page and its conversation go on.
#[tokio::test]
async fn sessions_that_cannot_be_opened_leave_the_page_there() {
    let (app, _, _) = reading("damaged");
    let path = app.k.cfg.layout.steward_sessions();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"not a database ".repeat(500)).unwrap();
    let view = app.steward_view(Lang::Zh, None).unwrap();
    let line = view["sources"][0]["sessions"]["line"].as_str().unwrap().to_string();
    assert!(line.contains("打不开"), "{line}");
    let (text, wrong) = call(&app, Job::Reply, json!({ "sessions": true })).await;
    assert!(wrong && text.contains("打不开"), "{text}");
}

/// The person's own words are collected of a session as long as they come, a part at a time, whatever a
/// tool wrote in between.
#[tokio::test(flavor = "multi_thread")]
async fn a_long_session_with_a_broken_line_is_collected() {
    let (app, dir, _) = reading("collected-long");
    let file = dir.join("s1.jsonl");
    write(&file, &[said("2026-12-01T08:00:00.000Z", "开头说的话")]);
    let mut out = std::fs::OpenOptions::new().append(true).open(&file).unwrap();
    out.write_all(b"{\"type\":\"user\",\"text\":\"\xff\xfe\"}\n").unwrap();
    for i in 0..3 {
        let line = back("2026-12-01T08:00:01.000Z", &format!("t{i}"), &"x".repeat(1024 * 1024), false);
        writeln!(out, "{line}").unwrap();
    }
    writeln!(out, "{}", said("2026-12-01T08:02:00.000Z", "最后说的话")).unwrap();
    app.collect_steward(crate::SourceKind::ALL, Pace::Now).await.unwrap();
    let items = app.k.db.find_items("", None, 10).unwrap();
    assert!(
        items.len() == 1 && items[0].body.contains("开头说的话") && items[0].body.contains("最后说的话"),
        "{items:?}"
    );
}
