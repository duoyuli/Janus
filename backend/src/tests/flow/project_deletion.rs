//! Flow tests of deleting a project (`Holding::delete_all_of`): everything Janus kept for it
//! goes, what is the person's and what is of other places stays, work going on is stopped first, and
//! a deletion cut short is finished later.

use super::*;
use janus_base::lang::Lang;
use janus_base::testkit::input;
use janus_holding::projects::{Confirmation, Doomed};
use janus_kernel::records::RecordsDb;
use janus_kernel::testkit::TestRecords;
use janus_library::project::Project;
use janus_model::chat::NewChat;
use janus_model::record::{RecordKind, SoloKind};
use janus_model::who::One;
use janus_solos::memory::store::MemoryDb;
use janus_solos::testkit::{chat, cron, new_loop, remember, write_memory};

/// A second project, 「笔记」, in a folder of its own.
fn notes(h: &Harness) -> Project {
    let dir = h.dir.join("chats").join("notes");
    std::fs::create_dir_all(&dir).unwrap();
    let made = json!({ "name": "笔记", "path": dir, "who": { "agent": "fake" } });
    h.app.library.save_project(&input(made)).unwrap()
}

/// A chat with m1 in project `project`, after its first turn (what the scripted agent says in it
/// goes by the folder).
async fn chat_in(h: &Harness, project: &str) -> String {
    let req =
        NewChat {
            who: One::Employee("m1".into()), project: project.into(), text: "你好".into(), ..NewChat::default()
        };
    let id = h.app.solos.create_chat(req).await.unwrap();
    wait_until(&h.app, &id, "the first turn", |e| has(e, "member.message")).await;
    id
}

/// DELETE `path` of the served app, as the Mac app does.
async fn delete(app: &App, path: &str) -> (u16, Value) {
    let r = mac(app).delete(format!("http://{}{path}", app.k.cfg.addr)).send().await.unwrap();
    (r.status().as_u16(), r.json().await.unwrap())
}

async fn read(app: &App, path: &str) -> Value {
    let (status, body) = get(app, path).await;
    assert_eq!(status, 200, "{path}: {body}");
    serde_json::from_str(&body).unwrap()
}

async fn asked(app: &Arc<App>, id: &str) -> Confirmation {
    app.holding.deletion(&Doomed::Project(id.into()), Lang::Zh).await.unwrap().unwrap()
}

/// Every path of the Janus home that has one of `ids` in it.
fn kept_for(h: &Harness, ids: &[&str]) -> Vec<PathBuf> {
    fn walk(dir: &Path, ids: &[&str], found: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if ids.iter().any(|id| name.contains(id)) {
                found.push(e.path());
            } else if e.file_type().unwrap().is_dir() {
                walk(&e.path(), ids, found);
            }
        }
    }
    let mut found = vec![];
    walk(h.app.k.cfg.layout.home(), ids, &mut found);
    found
}

/// A project goes with its run, chat, Loop, consolidation, memory and what waited in the inbox: no
/// row, no file of the Janus home, no ref of Janus's in the repository and no list has anything of
/// it. The person's folder, branches and commits are as they were, and so are the other project's
/// and the temporary chat.
#[tokio::test(flavor = "multi_thread")]
async fn a_deleted_project_goes_with_everything_done_in_it() {
    let h = harness("project-delete", &[("lead", false), ("m1", true)], json!({ "T1": ["write:notes.md"] }));
    let db = &h.app.k.db;
    let other = notes(&h);
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    wait_status(&h.app, &run, "delivered").await;
    let talk = chat_in(&h, "ws").await;
    let (_, watch) = new_loop(&h.app.solos, "看看有什么新 issue", cron("0 * * * *"), false).await;
    let of_ws = json!({ "project": { "id": "ws", "name": "测试" }, "members": [] });
    db.insert_record("k-tidy", RecordKind::Solo(SoloKind::Consolidation), "整理", "/tmp", &of_ws, 1).unwrap();
    db.insert_record("r-failed", RecordKind::Goal, "没做成", "/tmp", &of_ws, 2).unwrap();
    db.set_run_status("r-failed", RecordStatus::Failed).unwrap();
    write_memory(db, "ws", "n1", "先装依赖");
    write_memory(db, &other.id, "n2", "买菜前先看清单");
    let theirs = chat_in(&h, &other.id).await;
    let loose = chat(&h.app.solos, "m1", "随口问一句").await;
    wait_until(&h.app, &loose, "the reply", |e| replied(e, "随口问一句")).await;

    let words = asked(&h.app, "ws").await;
    assert!(words.title.contains("删除项目「"), "{words:?}");
    assert!(words.text.contains("2 个任务、1 个对话、1 个值班和 1 条记忆"), "{words:?}");
    assert!(words.text.contains("不能恢复") && words.text.contains("项目文件夹"), "{words:?}");
    assert_eq!(words.warnings, Vec::<String>::new(), "its one result is on the branch, and nothing goes on");
    let inbox = read(&h.app, "/api/inbox").await;
    assert!(inbox.to_string().contains("r-failed"), "{inbox}");
    let (branches, tip) = (git_out(&h.repo, &["branch", "-a"]), git_out(&h.repo, &["rev-parse", "HEAD"]));

    let (status, said) = delete(&h.app, "/api/setup/projects/ws?lang=zh").await;
    assert_eq!((status, &said), (200, &json!({ "ok": true, "note": null })));

    let ids = [run.as_str(), &talk, &watch, "k-tidy", "r-failed"];
    for id in ids {
        assert!(db.record(id).unwrap().is_none() && db.events(id, 0).unwrap().is_empty(), "{id} is gone");
    }
    assert!(db.records_in("ws").unwrap().is_empty() && db.memories("ws").unwrap().is_empty());
    assert!(h.app.solos.loops(None).unwrap().is_empty() && h.app.library.deletions().unwrap().is_empty());
    assert_eq!(kept_for(&h, &ids), Vec::<PathBuf>::new());
    let (sidebar, inbox) = (read(&h.app, "/api/sidebar").await, read(&h.app, "/api/inbox").await);
    for id in ids.into_iter().chain(["\"ws\""]) {
        assert!(!sidebar.to_string().contains(id) && !inbox.to_string().contains(id), "{id}: {sidebar} {inbox}");
    }
    assert_eq!((&sidebar["leftovers"], &sidebar["kept"]), (&Value::Null, &json!([])));

    assert_eq!(git_out(&h.repo, &["branch", "-a"]), branches);
    assert_eq!(git_out(&h.repo, &["rev-parse", "HEAD"]), tip);
    assert!(h.repo.join("notes.md").is_file(), "the merged result stays");
    assert_eq!(git_out(&h.repo, &["for-each-ref", "refs/janus"]), "", "no ref of Janus's stays");
    assert_eq!(git_out(&h.repo, &["worktree", "list"]).lines().count(), 1, "git forgot the worktree");

    // The other places are as they were.
    assert_eq!(sidebar["projects"][0]["records"][0]["id"], json!(theirs));
    assert_eq!(sidebar["loose"][0]["id"], json!(loose));
    assert!(!db.events(&theirs, 0).unwrap().is_empty() && !db.events(&loose, 0).unwrap().is_empty());
    assert_eq!(db.memories(&other.id).unwrap().len(), 1);
    // Once more, there is nothing to delete; and nothing of the kind was deleted by asking.
    for path in ["/api/setup/projects/ws", "/api/setup/projects/nowhere", "/api/leftovers"] {
        assert_eq!(delete(&h.app, path).await.0, 404, "{path}");
    }
    assert!(h.app.library.find_project(&other.id).unwrap().is_some());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// With a run at work whose result is not on the branch, the confirmation says both apart. Deleted,
/// the run is stopped, its changes are kept as a patch the person is told of, and then it goes.
#[tokio::test(flavor = "multi_thread")]
async fn what_goes_on_is_stopped_and_unmerged_work_kept_as_a_patch() {
    let h = harness("project-delete-busy", &[("lead", false), ("m1", true)], json!({ "T1": ["write:notes.md"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let cwd = cwd_of(&h, &run);
    assert!(cwd.join("notes.md").is_file() && h.app.k.db.record(&run).unwrap().unwrap().status.is_active());

    let words = asked(&h.app, "ws").await;
    assert_eq!(words.warnings.len(), 2, "{words:?}");
    assert!(words.warnings[0].starts_with("1 件事还在进行，会先停下再删"), "{words:?}");
    assert!(words.warnings[1].starts_with("1 个任务的成果还没合进你的分支"), "{words:?}");

    let (status, said) = delete(&h.app, "/api/setup/projects/ws?lang=zh").await;
    assert_eq!(status, 200, "{said}");
    let patch = h.app.k.cfg.layout.deleted_runs().join(format!("{run}.patch"));
    assert!(said["note"].as_str().unwrap().contains(&patch.parent().unwrap().display().to_string()), "{said}");
    assert!(std::fs::read_to_string(&patch).unwrap().contains("notes.md"));
    assert!(h.app.k.db.record(&run).unwrap().is_none() && h.app.runs.run(&run).is_none());
    assert!(!cwd.exists() && !h.repo.join("notes.md").exists(), "nothing was merged on the way");
    let told = read(&h.app, "/api/sidebar").await["kept"].clone();
    assert_eq!(told[0]["files"], json!([patch]), "{told}");
    assert_eq!(kept_for(&h, &[&run]), [patch]);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// While a project is being deleted it is in no list, its open chat keeps no memory for it and
/// nothing new starts in it. What could not go is said, and goes after a restart.
#[tokio::test(flavor = "multi_thread")]
async fn a_deletion_cut_short_is_finished_after_a_restart() {
    use std::os::unix::fs::PermissionsExt;
    let h = harness("project-delete-short", &[("lead", false), ("m1", true)], json!({}));
    let (talk, also) = (chat_in(&h, "ws").await, chat_in(&h, "ws").await);
    let loose = chat(&h.app.solos, "m1", "随口问一句").await;
    write_memory(&h.app.k.db, "ws", "n1", "先装依赖");
    // Janus stops right after the project itself went.
    h.app.library.begin_deletion("ws").unwrap().unwrap();
    for (name, args) in [("remember", remember("清单在冰箱上")), ("recall", json!({}))] {
        let (text, err) = tool(&h.app, &talk, "lead", name, args).await;
        assert!(err && text.contains("已经删除这个项目"), "{name}: {text}");
    }
    for list in ["/api/sidebar", "/api/records", "/api/inbox"] {
        let list = read(&h.app, list).await.to_string();
        assert!(!list.contains(&talk) && !list.contains(&also), "{list}");
    }
    let anew = NewChat { who: One::Employee("m1".into()), project: "ws".into(), ..NewChat::default() };
    assert!(h.app.solos.create_chat(anew).await.is_err(), "no chat starts in it");
    // One that was let in just before the project went is refused by the write itself.
    let late = json!({ "project": { "id": "ws" } });
    let by = janus_kernel::records::RecordOrigin::User;
    let refused = h.app.k.db.insert_solo("late", (SoloKind::Chat, &by), "x", "/tmp", &late, 1).unwrap_err();
    assert!(refused.to_string().contains("已经删除"), "{refused}");
    stop(&h.app).await;

    let app = served_app(&h.dir, |_| {});
    app.solos.recover().unwrap();
    // A directory that cannot be removed holds one chat back; the rest goes.
    let locked = RecordKind::Solo(SoloKind::Chat).dirs(&app.k.cfg.layout, &talk).logs.join("locked");
    std::fs::create_dir_all(&locked).unwrap();
    std::fs::write(locked.join("lead.log"), "x").unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o500)).unwrap();
    let (status, said) = delete(&app, "/api/setup/projects/ws?lang=zh").await;
    assert!(status >= 400 && said.to_string().contains("还有 1 条记录没删掉"), "{status} {said}");
    assert_eq!(app.k.db.records_in("ws").unwrap(), [(LogOwner::Solo, talk.clone())]);
    assert_eq!(app.library.deletions().unwrap().len(), 1, "it is still to be finished");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).unwrap();
    stop(&app).await;

    let app = served_app(&h.dir, |_| {});
    app.solos.recover().unwrap();
    app.holding.finish_deletions().await.unwrap();
    assert!(app.k.db.records_in("ws").unwrap().is_empty() && app.k.db.memories("ws").unwrap().is_empty());
    assert!(app.library.deletions().unwrap().is_empty());
    assert_eq!(kept_for(&h, &[&talk, &also]), Vec::<PathBuf>::new());
    assert!(app.k.db.record(&loose).unwrap().is_some(), "a temporary chat is not touched");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What is left of projects removed before removing one deleted what was done in it is one group of
/// its own, apart from the temporary chats and from the lists by state, and goes at once when the
/// person confirms. Whoever has none has no such group.
#[tokio::test(flavor = "multi_thread")]
async fn what_removed_projects_left_is_one_group_deleted_at_once() {
    let h = harness("project-leftovers", &[("lead", false), ("m1", true)], json!({}));
    let db = &h.app.k.db;
    assert_eq!(read(&h.app, "/api/sidebar").await["leftovers"], Value::Null);
    let chat = RecordKind::Solo(SoloKind::Chat);
    for (id, kind, project) in [
        ("old-1", RecordKind::Goal, Some("gone-a")),
        ("old-2", chat, Some("gone-b")),
        ("here", chat, Some("ws")),
        ("loose", chat, None),
    ] {
        let mut kept = json!({ "members": [] });
        if let Some(project) = project {
            kept["project"] = json!({ "id": project, "name": format!("以前的 {project}") });
        }
        db.insert_record(id, kind, id, "/tmp", &kept, 1).unwrap();
        if kind == RecordKind::Goal {
            db.set_run_status(id, RecordStatus::Failed).unwrap();
        }
    }
    // One whose snapshot is no JSON is in no project, and stops nothing below.
    db.insert_record("torn", chat, "torn", "/tmp", &json!({}), 1).unwrap();
    db.conn().execute("UPDATE solos SET snapshot = 'not json' WHERE id = 'torn'", []).unwrap();
    let ids = |list: &Value| -> Vec<String> {
        let mut ids: Vec<String> =
            list.as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap().to_string()).collect();
        ids.sort();
        ids
    };
    let sidebar = read(&h.app, "/api/sidebar").await;
    let left = &sidebar["leftovers"];
    assert_eq!((ids(&left["records"]), &left["waiting"]), (vec!["old-1".into(), "old-2".into()], &json!(1)));
    assert_eq!(ids(&sidebar["loose"]), ["loose", "torn"]);
    assert!(!sidebar["byState"].to_string().contains("old-"), "{sidebar}");
    assert_eq!(ids(&read(&h.app, "/api/records?leftovers=1").await["records"]), ["old-1", "old-2"]);
    assert_eq!(get(&h.app, "/api/records?leftovers=1&loose=1").await.0, 400);

    let words = read(&h.app, "/api/leftovers/deletion?lang=zh").await;
    assert!(words["text"].as_str().unwrap().contains("1 个任务和 1 个对话"), "{words}");
    assert_eq!(delete(&h.app, "/api/leftovers").await.0, 200);
    assert_eq!(read(&h.app, "/api/sidebar").await["leftovers"], Value::Null);
    for (id, there) in [("old-1", false), ("old-2", false), ("here", true), ("loose", true)] {
        assert_eq!(db.record(id).unwrap().is_some(), there, "{id}");
    }
    assert_eq!(ids(&read(&h.app, "/api/records?project=ws").await["records"]), ["here"]);
    assert_eq!(delete(&h.app, "/api/setup/projects/ws").await.0, 200);
    assert_eq!((db.record("here").unwrap().is_some(), db.record("torn").unwrap().is_some()), (false, true));
    assert_eq!(get(&h.app, "/api/leftovers/deletion").await.0, 404);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Two runs of 「测试」 with a result on no branch, at work.
async fn two_unmerged(name: &str) -> (Harness, String, String) {
    let h = harness(name, &[("lead", false), ("m1", true)], json!({ "T1": ["write:notes.md"] }));
    let mut runs = vec![];
    for _ in 0..2 {
        let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
        wait_until(&h.app, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
        runs.push(run);
    }
    let (second, first) = (runs.pop().unwrap(), runs.pop().unwrap());
    (h, first, second)
}

/// The patch of run `run`, and what the sidebar says of the changes deletions kept.
fn patch_of(app: &App, run: &str) -> String {
    app.k.cfg.layout.deleted_runs().join(format!("{run}.patch")).display().to_string()
}

async fn kept(app: &App) -> Value {
    read(app, "/api/sidebar?lang=zh").await["kept"].clone()
}

/// Files of record `run` that cannot be removed until `open` is true, as when an agent holds them.
fn hold_back(app: &App, run: &str, open: bool) {
    use std::os::unix::fs::PermissionsExt;
    let locked = RecordKind::Goal.dirs(&app.k.cfg.layout, run).logs.join("locked");
    if !open {
        std::fs::create_dir_all(&locked).unwrap();
        std::fs::write(locked.join("lead.log"), "x").unwrap();
    }
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(if open { 0o700 } else { 0o500 })).unwrap();
}

/// Where a deletion kept unmerged changes is said in the app until the person has seen it, however
/// the deletion went: some of it could not go, Janus was restarted in it twice, and the rest went
/// later. Nothing kept, nothing said.
#[tokio::test(flavor = "multi_thread")]
async fn where_changes_were_kept_is_said_until_seen_however_the_deletion_went() {
    let (h, first, second) = two_unmerged("project-delete-kept").await;
    assert_eq!(kept(&h.app).await, json!([]));
    // The first is held back after its patch is written: the deletion fails, the patch is there.
    hold_back(&h.app, &first, false);
    let (status, said) = delete(&h.app, "/api/setup/projects/ws?lang=zh").await;
    assert!(status >= 400, "{said}");
    let both = [patch_of(&h.app, &first), patch_of(&h.app, &second)];
    let has_both = |kept: &Value| {
        let one = &kept[0];
        kept.as_array().unwrap().len() == 1
            && one["files"].as_array().unwrap().len() == 2
            && both.iter().all(|p| one["files"].to_string().contains(p.as_str()) && Path::new(p).is_file())
            && one["line"].as_str().unwrap().contains("2 个补丁")
            && one["line"].as_str().unwrap().contains("项目「ws」")
    };
    let told = kept(&h.app).await;
    assert!(has_both(&told), "{told}");

    // Restarted, still held back; restarted again, it goes: the paths are still said.
    stop(&h.app).await;
    let app = served_app(&h.dir, |_| {});
    app.holding.finish_deletions().await.unwrap();
    assert_eq!(app.library.deletions().unwrap().len(), 1, "still to be finished");
    let told = kept(&app).await;
    assert!(has_both(&told), "{told}");
    stop(&app).await;
    let app = served_app(&h.dir, |_| {});
    hold_back(&app, &first, true);
    app.holding.finish_deletions().await.unwrap();
    assert!(app.library.deletions().unwrap().is_empty());
    let told = kept(&app).await;
    assert!(has_both(&told), "{told}");

    // Seen, it goes; the patches stay.
    let (id, at) = (told[0]["id"].as_str().unwrap(), told[0]["keptAt"].as_i64().unwrap());
    assert_eq!(delete(&app, &format!("/api/kept-patches/{id}?until={}", at - 1)).await.0, 200);
    assert!(has_both(&kept(&app).await), "more was kept since the person looked: it stays");
    assert_eq!(delete(&app, &format!("/api/kept-patches/{id}?until={at}")).await.0, 200);
    assert_eq!(kept(&app).await, json!([]));
    assert!(both.iter().all(|p| Path::new(p).is_file()));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Seen while the deletion still tries, it is not said again by each try, only what is kept since.
#[tokio::test(flavor = "multi_thread")]
async fn what_was_seen_is_not_said_again_by_a_later_try() {
    let (h, first, _) = two_unmerged("project-delete-kept-seen").await;
    hold_back(&h.app, &first, false);
    assert!(delete(&h.app, "/api/setup/projects/ws").await.0 >= 400);
    let at = kept(&h.app).await[0]["keptAt"].as_i64().unwrap();
    assert_eq!(delete(&h.app, &format!("/api/kept-patches/ws?until={at}")).await.0, 200);
    h.app.holding.finish_deletions().await.unwrap();
    assert_eq!((h.app.library.deletions().unwrap().len(), kept(&h.app).await), (1, json!([])));
    hold_back(&h.app, &first, true);
    h.app.holding.finish_deletions().await.unwrap();
    assert_eq!((h.app.library.deletions().unwrap().len(), kept(&h.app).await), (0, json!([])));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A task deleted by itself says it the same way when it could not all go: its worktree is gone by
/// then, so no later try comes upon the changes again. Said until seen, and once seen not again,
/// neither by the task's next tries nor by its project's deletion.
#[tokio::test(flavor = "multi_thread")]
async fn a_task_that_could_not_all_go_says_where_its_changes_are() {
    let (h, first, second) = two_unmerged("task-delete-kept").await;
    let files = async || -> Vec<Value> {
        kept(&h.app).await.as_array().unwrap().iter().flat_map(|k| k["files"].as_array().unwrap().clone()).collect()
    };
    for run in [&first, &second] {
        act(&h, run, json!({ "type": "cancel" }));
        wait_status(&h.app, run, "cancelled").await;
        hold_back(&h.app, run, false);
        for _ in 0..2 {
            let (status, said) = delete(&h.app, &format!("/api/runs/{run}?lang=zh")).await;
            assert!(status >= 400, "{said}");
        }
    }
    let told = kept(&h.app).await;
    assert_eq!(files().await, [json!(patch_of(&h.app, &second)), json!(patch_of(&h.app, &first))], "each once: {told}");
    let line = told[1]["line"].as_str().unwrap();
    assert!(line.contains("删除任务「测试」") && line.contains("1 个补丁"), "{line}");

    // All gone at last, it is still said until seen.
    hold_back(&h.app, &second, true);
    assert_eq!(delete(&h.app, &format!("/api/runs/{second}")).await.0, 200);
    assert_eq!(files().await.len(), 2);
    let seen = async |run: &str| {
        let at = kept(&h.app).await.as_array().unwrap().iter().find(|k| k["id"] == run).unwrap()["keptAt"].clone();
        assert_eq!(delete(&h.app, &format!("/api/kept-patches/{run}?until={at}")).await.0, 200);
    };
    seen(&second).await;
    // Seen while the task is still there.
    seen(&first).await;
    assert_eq!(files().await, Vec::<Value>::new());
    assert!(delete(&h.app, &format!("/api/runs/{first}")).await.0 >= 400);
    assert!(delete(&h.app, "/api/setup/projects/ws").await.0 >= 400);
    assert_eq!(files().await, Vec::<Value>::new());
    hold_back(&h.app, &first, true);
    h.app.holding.finish_deletions().await.unwrap();
    assert!(h.app.k.db.record(&first).unwrap().is_none());
    assert_eq!(files().await, Vec::<Value>::new());
    assert!(h.app.k.db.list::<janus_library::deletion::KeptPatches>().unwrap().is_empty(), "nothing to remember");
    assert!([&first, &second].iter().all(|run| Path::new(&patch_of(&h.app, run)).is_file()));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Janus stopped right after a patch was written and its run was gone: the deletion, finished
/// after the restart, finds nothing of that run any more, and still says where its changes are.
#[tokio::test(flavor = "multi_thread")]
async fn a_patch_written_just_before_janus_stopped_is_said_too() {
    let (h, first, second) = two_unmerged("project-delete-kept-stopped").await;
    hold_back(&h.app, &second, false);
    let (status, said) = delete(&h.app, "/api/setup/projects/ws?lang=zh").await;
    assert!(status >= 400, "{said}");
    assert!(h.app.k.db.record(&first).unwrap().is_none());
    // As it stood before anything was said of it.
    let mut mark = h.app.library.deletions().unwrap().remove(0);
    mark.records.append(&mut mark.said);
    h.app.k.db.put(&mark, 1).unwrap();
    h.app.k.db.delete_config(janus_store::ConfigKind::KeptPatches, "ws").unwrap();
    stop(&h.app).await;
    let app = served_app(&h.dir, |_| {});
    hold_back(&app, &second, true);
    app.holding.finish_deletions().await.unwrap();
    let told = kept(&app).await.to_string();
    assert!(told.contains(&patch_of(&app, &first)), "{told}");
    let _ = std::fs::remove_dir_all(&h.dir);
}
