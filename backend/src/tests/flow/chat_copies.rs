//! Chats in a copy of the person's repository, as the person sees them: what the page, the lists, the
//! inbox and a project's deletion say of what is left there, and that a run others are brought into goes
//! on in the same copy.

use super::*;
use janus_base::paths::Written;
use janus_base::sys::RealPath;
use janus_kernel::records::RecordsDb;
use janus_model::chat::NewChat;
use janus_model::record::{RecordKind, SoloKind};
use janus_model::who::One;

async fn idle(h: &Harness, id: &str) {
    settle(&h.app, Duration::from_secs(10), || {
        h.app.solos.solo(id).is_some_and(|s| s.hub.st.lock().unwrap().main.idle_since().is_some())
    })
    .await;
}

/// A chat in project 「ws」, whose repository has `LEFT_OPEN` uncommitted, that was told `text`.
async fn talked(h: &Harness, who: &str, text: &str) -> String {
    let new = NewChat { who: One::Employee(who.into()), project: "ws".into(), text: text.into(), ..NewChat::default() };
    let id = h.app.solos.create_chat(new).await.unwrap();
    wait_until(&h.app, &id, "the first reply", |e| replied(e, "")).await;
    idle(h, &id).await;
    id
}

async fn left_is(h: &Harness, id: &str, files: u64) {
    let last = |e: &[Event]| e.iter().rfind(|e| e.kind.as_str() == "chat.changes").map(|e| e.data.clone().unwrap());
    wait_until(&h.app, id, "what is left", |e| last(e).is_some_and(|d| d["files"] == files)).await;
}

async fn read(h: &Harness, path: &str) -> Value {
    let (status, body) = get(&h.app, path).await;
    assert_eq!(status, 200, "{path}: {body}");
    serde_json::from_str(&body).unwrap()
}

/// What the chat's agent does once the person says to merge, their own files being as in the commit
/// they were brought in with.
fn merge(h: &Harness, copy: &Path) {
    sh(copy, &["add", "-A"]);
    sh(copy, &["commit", "-qm", "agent"]);
    let tip = git_out(copy, &["rev-parse", "HEAD"]);
    std::fs::remove_file(h.repo.join(LEFT_OPEN)).unwrap();
    sh(&h.repo, &["merge", "-q", "--ff-only", tip.trim()]);
}

/// The page says where it works and what is left there, whose diff has the person's own files apart; the
/// sidebar counts them. No path of Janus's own is in what is read. All of it is gone once it is merged.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_left_in_the_copy_is_shown_until_it_is_merged() {
    let h = harness("copy-shown", &[("lead", false), ("m1", true)], json!({}));
    let branch = janus_model::worktrees::current_branch(&h.repo).unwrap();
    let id = talked(&h, "m1", "[write agent.md] 改一下").await;
    left_is(&h, &id, 2).await;
    let view = read(&h, &format!("/api/solos/{id}/view?lang=zh")).await;
    let copy = &view["page"]["copy"];
    let words = format!("2 个文件还在副本里，没进 {branch}");
    assert_eq!((&copy["note"], &copy["left"]["text"]), (&json!("在副本里改"), &json!(words)));
    let opened = view["lines"].to_string();
    assert!(opened.contains(&format!("从 {branch} 切出副本，带上了 1 个没提交的文件")), "{opened}");
    let home = h.app.k.cfg.layout.chat_copies();
    let shown = |v: &Value| v["text"].to_string() + &v["sub"].to_string() + &v["title"].to_string();
    let lines = view["lines"].as_object().unwrap();
    assert!(lines.values().all(|l| !shown(l).contains(&home.written())), "{opened}");

    let path = copy["left"]["diff"]["path"].as_str().unwrap();
    let diff = reqwest::Url::parse_with_params("http://x", [("path", path)]).unwrap();
    let diff = read(&h, &format!("/api/solos/{id}/diff?{}", diff.query().unwrap())).await;
    let files: Vec<(&str, bool)> = diff["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| (f["path"].as_str().unwrap(), f["carried"].as_bool().unwrap_or(false)))
        .collect();
    assert_eq!(files, [("agent.md", false), (LEFT_OPEN, true)]);
    // A comment on a line of it names the file as the agent knows it.
    let line = &diff["files"][0]["hunks"][0]["lines"][0]["id"];
    let body = json!({ "path": path, "comments": [{ "line": line, "text": "改短一点" }] });
    let (status, said) = post(&h.app, &format!("/api/solos/{id}/diff/message"), body).await;
    assert!(
        status == 200 && said.to_string().contains("对副本里的改动") && said.to_string().contains("agent.md"),
        "{status} {said}"
    );

    let row = async || {
        let sidebar = read(&h, "/api/sidebar?lang=zh").await;
        let ws = sidebar["projects"].as_array().unwrap().iter().find(|p| p["id"] == "ws").unwrap().clone();
        ws["records"].as_array().unwrap().iter().find(|r| r["id"] == *id).unwrap()["inCopy"].clone()
    };
    let hint = format!("[write agent.md] 改一下\n{words}");
    assert_eq!(row().await, json!({ "files": 2, "hint": hint }));
    let words = read(&h, "/api/setup/projects/ws/deletion?lang=zh").await;
    assert!(words["warnings"].to_string().contains("1 件事的改动还没合进你的分支"), "{words}");

    merge(&h, &h.app.k.cfg.layout.chat_copy(&id));
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "好了吗" }));
    left_is(&h, &id, 0).await;
    let view = read(&h, &format!("/api/solos/{id}/view?lang=zh")).await;
    assert_eq!((&view["page"]["copy"]["left"], &view["page"]["copy"]["note"]), (&Value::Null, &json!("在副本里改")));
    assert_eq!(view["page"]["inspector"]["diffs"], json!([]));
    assert_eq!(row().await, Value::Null);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What a chat a Loop opened leaves in its copy waits in the inbox: again when there is more after the
/// person let it be, and no longer once it is merged. A chat of the person's own does not.
#[tokio::test(flavor = "multi_thread")]
async fn the_inbox_tells_of_what_a_dispatched_chat_left() {
    let h = harness("copy-inbox", &[("lead", false), ("m1", true)], json!({}));
    let left = async || -> Vec<Value> {
        let inbox = read(&h, "/api/inbox?lang=zh").await;
        inbox["pending"].as_array().unwrap().iter().filter(|e| e["kind"] == "left_in_copy").cloned().collect()
    };
    let id = talked(&h, "m1", "[write agent.md] 改").await;
    left_is(&h, &id, 2).await;
    assert!(left().await.is_empty(), "the person's own chat");
    let sql = "UPDATE solos SET origin = 'loop', loop_id = 'l1', dispatch_key = 'k' WHERE id = ?1";
    h.app.k.db.conn().execute(sql, [&id]).unwrap();
    let first = left().await;
    assert_eq!(first.len(), 1);
    assert!(first[0].to_string().contains("2 个文件还在副本里"), "{first:?}");
    let ignore = json!({ "key": first[0]["key"], "ignored": true });
    let (status, said) = post(&h.app, "/api/inbox/marks", ignore).await;
    assert_eq!(status, 200, "{said}");
    assert!(left().await.is_empty(), "let be");
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "[write more.md] 再改" }));
    left_is(&h, &id, 3).await;
    assert_eq!(left().await.len(), 1, "there is more");
    merge(&h, &h.app.k.cfg.layout.chat_copy(&id));
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "好了吗" }));
    left_is(&h, &id, 0).await;
    assert!(left().await.is_empty());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Others brought into a chat in a copy go on in that copy, moved to where a run's is: what the person
/// had not committed is in it, and so is what the chat did, committed or not. Its page has the run's own
/// place from there on, and its files open.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_goes_on_in_the_copy_of_the_chat_it_was() {
    let h = harness("copy-crew", &[("lead", false), ("m1", true)], json!({}));
    let before = git_out(&h.repo, &["status", "--porcelain"]);
    let id = talked(&h, "lead", "[write done.md] 先做一点").await;
    left_is(&h, &id, 2).await;
    let old = h.app.k.cfg.layout.chat_copy(&id);
    sh(&old, &["add", "done.md"]);
    sh(&old, &["commit", "-qm", "chat"]);
    std::fs::write(old.join("half.md"), "half\n").unwrap();
    let tip = git_out(&old, &["rev-parse", "HEAD"]);

    let team = json!({ "lead": { "employee": "lead" }, "seats": [{ "employee": "lead" }, { "employee": "m1" }] });
    // It cannot be handed over: the chat goes on where it was.
    let bring_in =
        async || post(&h.app, &format!("/api/solos/{id}/actions"), json!({ "type": "crew", "team": team })).await;
    let stop = "CREATE TRIGGER stopped BEFORE INSERT ON runs BEGIN SELECT RAISE(ABORT, 'stopped'); END";
    h.app.k.db.conn().execute_batch(stop).unwrap();
    assert_ne!(bring_in().await.0, 200);
    h.app.k.db.conn().execute_batch("DROP TRIGGER stopped").unwrap();
    assert!(old.join("half.md").exists());
    assert_eq!(git_out(&old, &["rev-parse", "HEAD"]), tip);

    let (status, said) = bring_in().await;
    assert_eq!(status, 200, "{said}");
    wait_until(&h.app, &id, "the goal", |e| e.iter().filter(|e| e.kind.as_str() == "run.created").count() == 2).await;
    let copy = PathBuf::from(h.app.k.db.record(&id).unwrap().unwrap().workdir);
    assert_eq!(copy, RecordKind::Goal.copy_dir(&h.app.k.cfg.layout, &id).real_path().unwrap());
    assert!(!old.exists());
    assert_eq!(git_out(&copy, &["rev-parse", "HEAD"]), tip);
    for file in [LEFT_OPEN, "done.md", "half.md"] {
        assert!(copy.join(file).exists(), "{file}");
    }
    assert_eq!(git_out(&h.repo, &["worktree", "list"]).lines().count(), 2);
    assert_eq!(git_out(&h.repo, &["status", "--porcelain"]), before);
    let view = read(&h, &format!("/api/runs/{id}/view?lang=zh")).await;
    assert_eq!((&view["page"]["copy"], view["page"]["git"].is_object()), (&Value::Null, true));
    assert!(!view.to_string().contains(&old.written()), "{view}");

    finish_lead(&h);
    wait_delivered(&h.app, &id).await;
    let row = h.app.k.db.record(&id).unwrap().unwrap();
    assert_eq!(row.kind, RecordKind::Goal);
    assert!(h.app.k.db.records(RecordKind::Solo(SoloKind::Chat)).unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Janus killed while a chat others were brought into moved to where a goal run's files are, its record still a
/// chat's: after the restart all of it is where the chat looks for it, and the chat goes on in its copy.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_cut_off_on_the_way_to_a_run_is_a_chat_again() {
    let mut h = harness("copy-crew-cut-off", &[("lead", false), ("m1", true)], json!({}));
    let id = talked(&h, "m1", "[write agent.md] 改一下").await;
    left_is(&h, &id, 2).await;
    stop(&h.app).await;
    let layout = h.app.k.cfg.layout.clone();
    let (chat, goal) = (RecordKind::Solo(SoloKind::Chat).dirs(&layout, &id), RecordKind::Goal.dirs(&layout, &id));
    let copy = layout.chat_copy(&id);
    std::fs::create_dir_all(&chat.data).unwrap();
    std::fs::write(chat.data.join("kept"), "").unwrap();
    for (from, to) in [(&chat.data, &goal.data), (&copy, &goal.work), (&chat.logs, &goal.logs)] {
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::rename(from, to).unwrap();
    }
    sh(&h.repo, &["worktree", "repair", &goal.work.written()]);

    h.app = served_app(&h.dir, |_| {});
    h.app.recover().unwrap();
    assert!(chat.data.join("kept").exists() && chat.logs.exists() && copy.join("agent.md").exists());
    assert!(!goal.data.exists() && !goal.work.exists() && !goal.logs.exists());
    assert!(!git_out(&copy, &["status", "--porcelain"]).is_empty(), "git reads the copy");
    let body = json!({ "type": "message", "member": "lead", "text": "还在吗" });
    h.app.holding.request_action(&id, &serde_json::from_value(body).unwrap()).await.unwrap();
    wait_until(&h.app, &id, "the reply after the restart", |e| replied(e, "还在吗")).await;
    stop(&h.app).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}
