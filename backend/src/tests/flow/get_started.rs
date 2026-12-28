//! Flow tests of 「开始使用 Janus」 (`Holding::get_started`): its steps follow from what is there,
//! however it came to be, and once done or closed it stays away until Help brings it back.

use super::replies::Stream;
use super::*;
use janus_base::sys::RealPath;
use janus_holding::inbox::marks::InboxMark;
use janus_kernel::records::RecordsDb;
use janus_kernel::testkit::TestRecords;
use janus_model::chat::NewChat;
use janus_model::record::RecordKind;
use janus_model::who::One;

/// The list as the sidebar of `app` has it.
async fn list(app: &App) -> Value {
    let (status, body) = get(app, "/api/sidebar?lang=zh").await;
    assert_eq!(status, 200, "{body}");
    serde_json::from_str::<Value>(&body).unwrap()["getStarted"].take()
}

/// The person closes the list, or asks Help for it, as the apps do.
async fn open(app: &App, open: bool) {
    let url = format!("http://{}/api/get-started", app.k.cfg.addr);
    let r = mac(app).put(url).json(&json!({ "open": open })).send().await.unwrap();
    assert_eq!(r.status(), 200);
}

/// The step `list` says to take next, and where.
fn next(list: &Value) -> (&str, &Value) {
    let steps = list["steps"].as_array().unwrap_or_else(|| panic!("the list shows: {list}"));
    let step = steps.iter().find(|s| s["next"] == true).unwrap_or_else(|| panic!("something is left: {list}"));
    (step["id"].as_str().unwrap(), &step["go"])
}

/// A new home: nothing connected, no project.
fn empty(h: &Harness) {
    let db = &h.app.k.db;
    db.delete_config(ConfigKind::Project, "ws").unwrap();
    db.delete_config(ConfigKind::Agent, "fake").unwrap();
}

/// From nothing to the first delivery the person looked at. Working and delivered are not yet
/// done; looking is, for good: deleting the project brings nothing back, and nor does a restart.
#[tokio::test(flavor = "multi_thread")]
async fn the_steps_lead_to_the_first_delivery_and_do_not_come_back() {
    let h = harness("get-started", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let db = &h.app.k.db;
    let kept = |kind, id: &str| db.get_config(kind, id).unwrap().unwrap();
    let (agent, project) = (kept(ConfigKind::Agent, "fake"), kept(ConfigKind::Project, "ws"));
    empty(&h);

    let new = list(&h.app).await;
    assert_eq!((&new["count"], next(&new)), (&json!("0 / 4"), ("agent", &json!({ "to": "agents" }))));
    db.put_config(ConfigKind::Agent, "fake", &agent, 1).unwrap();
    assert_eq!(next(&list(&h.app).await), ("project", &json!({ "to": "newProject" })));
    db.put_config(ConfigKind::Project, "ws", &project, 1).unwrap();
    assert_eq!(next(&list(&h.app).await), ("task", &json!({ "to": "start", "project": "ws" })));

    let run = delivered_run(&h).await;
    let delivered = list(&h.app).await;
    let here = json!({ "to": "record", "owner": "run", "id": run });
    assert_eq!((&delivered["count"], next(&delivered)), (&json!("3 / 4"), ("result", &here)), "not looked at yet");
    assert!(delivered["steps"][3]["note"].as_str().unwrap().contains("已经交付"), "{delivered}");

    h.app.holding.mark_inbox(&format!("{run}/delivered-1"), Some(InboxMark::Ignored)).unwrap();
    assert_eq!(list(&h.app).await, Value::Null, "everything is done");
    empty(&h);
    assert_eq!(list(&h.app).await, Value::Null, "what was done is not asked for again");
    stop(&h.app).await;
    let app = served_app(&h.dir, |_| {});
    assert_eq!(list(&app).await, Value::Null, "nor after a restart");
    stop(&app).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Closed, it stays away through a restart; Help brings it back where it was. Asked for with
/// everything done, it stays until it is closed again.
#[tokio::test(flavor = "multi_thread")]
async fn the_list_closed_comes_back_only_when_asked_for() {
    let h = harness("get-started-closed", &[("lead", false), ("m1", true)], json!({}));
    open(&h.app, false).await;
    assert_eq!(list(&h.app).await, Value::Null);
    stop(&h.app).await;
    let app = served_app(&h.dir, |_| {});
    assert_eq!(list(&app).await, Value::Null, "still closed after a restart");
    open(&app, true).await;
    assert_eq!(next(&list(&app).await).0, "task");

    // A chat answered in a project is a first result too.
    let req =
        NewChat { who: One::Employee("m1".into()), project: "ws".into(), text: "你好".into(), ..NewChat::default() };
    let chat = app.solos.create_chat(req).await.unwrap();
    wait_until(&app, &chat, "the answer", |e| has(e, "member.message")).await;
    let mut done = false;
    for _ in 0..100 {
        done = list(&app).await.is_null();
        if done {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(done, "the chat's turn is over");

    open(&app, true).await;
    for _ in 0..2 {
        let all = list(&app).await;
        assert_eq!(all["count"], "4 / 4", "it stays, everything done");
        assert!(all["steps"].as_array().unwrap().iter().all(|s| s["go"].is_null() && s["next"] == false), "{all}");
    }
    open(&app, false).await;
    assert_eq!(list(&app).await, Value::Null);
    stop(&app).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A turn the person stopped is no result, though its agent had begun to answer: the step says that
/// it was not done and leads to the chat. The next turn answered is one.
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_the_person_stopped_is_not_the_first_result() {
    let h = harness("get-started-stopped", &[("lead", false), ("m1", true)], json!({}));
    let db = &h.app.k.db;
    // The stand-in talks as in a chat only in a folder under chats/.
    let folder = h.dir.join("chats/ws");
    std::fs::create_dir_all(&folder).unwrap();
    let mut project = db.get_config(ConfigKind::Project, "ws").unwrap().unwrap();
    project["path"] = json!(folder.real_path().unwrap());
    db.put_config(ConfigKind::Project, "ws", &project, 1).unwrap();

    let text = "[stream] 说说这个项目".into();
    let req = NewChat { who: One::Employee("m1".into()), project: "ws".into(), text, ..NewChat::default() };
    let chat = h.app.solos.create_chat(req).await.unwrap();
    let here = json!({ "to": "record", "owner": "solo", "id": chat });
    wait_until(&h.app, &chat, "the agent at work", |e| has(e, "session.prompt")).await;
    let mut stream = Stream::open(&h, &format!("/api/solos/{chat}/stream?after=0")).await;
    stream.next(|name, d| name == "live" && d["previews"]["member:lead"]["text"].is_string()).await;
    act(&h, &chat, json!({ "type": "interrupt", "member": "lead" }));
    wait_until(&h.app, &chat, "the turn is over", |e| has(e, "session.interrupted") && has(e, "member.message")).await;
    let idle = || !h.app.holding.at_work().contains(&chat);
    assert!(settle(&h.app, Duration::from_secs(20), idle).await, "the chat waits");
    let stopped = list(&h.app).await;
    assert_eq!((&stopped["count"], next(&stopped)), (&json!("3 / 4"), ("result", &here)));
    assert!(stopped["steps"][3]["note"].as_str().unwrap().contains("没做完"), "{stopped}");

    act(&h, &chat, json!({ "type": "message", "member": "lead", "text": "接着说" }));
    let answered = |e: &[Event]| e.iter().filter(|x| x.kind.as_str() == "member.message").count() > 1;
    wait_until(&h.app, &chat, "the next answer", answered).await;
    assert!(settle(&h.app, Duration::from_secs(20), idle).await, "the turn is over");
    assert_eq!(list(&h.app).await, Value::Null, "answered: everything is done");
    stop(&h.app).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A temporary chat is no work in a project, and work that failed is no result: the step says so
/// and leads to it. Without what lets this Mac's apps in, the list cannot be closed.
#[tokio::test(flavor = "multi_thread")]
async fn only_work_in_a_project_counts_and_only_the_apps_close_it() {
    let h = harness("get-started-counts", &[("lead", false), ("m1", true)], json!({}));
    let db = &h.app.k.db;
    janus_solos::testkit::chat(&h.app.solos, "m1", "你好").await;
    assert_eq!(next(&list(&h.app).await).0, "task", "a temporary chat");

    let snapshot = json!({ "members": [], "project": { "id": "ws", "name": "ws" } });
    db.insert_record("g1", RecordKind::Goal, "做一件事", "/tmp", &snapshot, 1).unwrap();
    db.set_run_status("g1", RecordStatus::Failed).unwrap();
    let failed = list(&h.app).await;
    assert_eq!(next(&failed), ("result", &json!({ "to": "record", "owner": "run", "id": "g1" })));
    assert!(failed["steps"][3]["note"].as_str().unwrap().contains("没做完"), "{failed}");

    let url = format!("http://{}/api/get-started", h.app.k.cfg.addr);
    let r = reqwest::Client::new().put(url).json(&json!({ "open": false })).send().await.unwrap();
    assert_eq!(r.status(), 401);
    assert_eq!(next(&list(&h.app).await).0, "result", "it was not closed");
    stop(&h.app).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}
