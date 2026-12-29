//! What a chat dispatches to a team: a goal run like any other, whose delivery comes back to the chat, and
//! what the chat's page hears of it as it goes on.

use super::*;
use janus_kernel::records::{RecordOrigin, RecordsDb};
use janus_model::chat::NewChat;
use janus_model::record::RecordKind;
use janus_model::who::One;

/// A chat with 「lead」, who may dispatch work, in project 「ws」, its first turn over.
async fn hub_chat(h: &mut Harness) -> String {
    let at = h.dir.join("chats/repo");
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::rename(&h.repo, &at).unwrap();
    h.repo = at;
    let db = &h.app.k.db;
    let mut project = db.get_config(ConfigKind::Project, "ws").unwrap().unwrap();
    project["path"] = json!(janus_base::sys::RealPath::real_path(h.repo.as_path()).unwrap());
    db.put_config(ConfigKind::Project, "ws", &project, now_ms()).unwrap();
    let mut lead = db.get_config(ConfigKind::Employee, "lead").unwrap().unwrap();
    lead["canDispatch"] = json!(true);
    db.put_config(ConfigKind::Employee, "lead", &lead, now_ms()).unwrap();
    h.app.solos.follow_dispatched();
    let who = One::Employee("lead".into());
    let c = NewChat { who, project: "ws".into(), text: "你好".into(), ..NewChat::default() };
    let id = h.app.solos.create_chat(c).await.unwrap();
    wait_until(&h.app, &id, "the first reply", |e| replied(e, "你好")).await;
    id
}

async fn call(h: &Harness, chat: &str, name: &str, args: Value) -> Value {
    let (text, err) = tool(&h.app, chat, "lead", name, args).await;
    assert!(!err, "{text}");
    serde_json::from_str(&text).unwrap()
}

fn heard(h: &Harness, chat: &str, id: &str) -> Vec<Value> {
    let said = data_of(&events(&h.app, chat), "user.message");
    said.into_iter().filter(|d| d["handed"]["id"] == id).collect()
}

/// With nobody named the project's team gets it. Its delivery is told the chat, more is for the same run,
/// also after it, and its answer comes back too; the chat's page hears of the run without asking.
#[tokio::test(flavor = "multi_thread")]
async fn a_team_delivers_to_the_chat_that_dispatched_it_and_goes_on_when_told_more() {
    let mut h = harness("dispatch-team", &[("lead", false), ("m1", false)], json!({}));
    let hub = hub_chat(&mut h).await;
    let mut notices = Notices::new(&h.app);
    let made = call(&h, &hub, "dispatch", json!({ "goal": "把导出做完", "title": "导出" })).await;
    let run = made["id"].as_str().unwrap().to_string();
    let row = h.app.k.db.record(&run).unwrap().unwrap();
    assert_eq!((row.kind, &row.origin), (RecordKind::Goal, &RecordOrigin::Chat { chat_id: hub.clone() }));
    wait_until(&h.app, &run, "its lead works", |e| {
        e.iter().any(|e| e.kind.as_str() == "session.prompt" && e.text.contains("目标提示"))
    })
    .await;
    told(&h.app, &mut notices, &hub, 1, "its work goes on").await;
    let seen = call(&h, &hub, "dispatched", json!({})).await;
    let work = &seen["work"][0];
    assert_eq!((&work["title"], &work["state"], &work["team"]), (&json!("导出"), &json!("working"), &json!(true)));

    finish_lead(&h);
    wait_until(&h.app, &hub, "the delivery", |_| heard(&h, &hub, &run).len() == 1).await;
    let told_it = heard(&h, &hub, &run).remove(0);
    assert_eq!(told_it["handed"]["why"], "done");
    assert!(told_it["text"].as_str().unwrap().contains("目标已完成"), "{told_it}");

    call(&h, &hub, "dispatch", json!({ "id": run, "goal": "再补一个测试" })).await;
    let said = events(&h.app, &run).into_iter().rfind(|e| e.kind.as_str() == "user.message").unwrap();
    assert_eq!((said.actor.as_str(), &said.data.unwrap()["by"]), ("janus", &json!("chat")));
    finish_lead(&h);
    wait_until(&h.app, &hub, "what came of it", |_| heard(&h, &hub, &run).len() == 2).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(heard(&h, &hub, &run).len(), 2, "told once each");
    assert_eq!(h.app.k.db.dispatched_by_chat(&hub).unwrap().len(), 1);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A run the chat stops is over and nothing comes back of it; one the person stops is told as their
/// decision, and neither takes more.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_was_stopped_takes_no_more() {
    let mut h = harness("dispatch-team-stop", &[("lead", false), ("m1", false)], json!({}));
    let hub = hub_chat(&mut h).await;
    let mut runs = vec![];
    for goal in ["甲", "乙"] {
        let made = call(&h, &hub, "dispatch", json!({ "goal": goal })).await;
        runs.push(made["id"].as_str().unwrap().to_string());
    }
    call(&h, &hub, "stop", json!({ "id": runs[0] })).await;
    h.app.holding.request_action(&runs[1], &req(json!({ "type": "cancel" }))).await.unwrap();
    wait_until(&h.app, &hub, "the person stopped it", |_| heard(&h, &hub, &runs[1]).len() == 1).await;
    assert_eq!(heard(&h, &hub, &runs[1])[0]["handed"]["why"], "stopped");
    assert!(heard(&h, &hub, &runs[0]).is_empty());
    for run in &runs {
        let (text, err) = tool(&h.app, &hub, "lead", "dispatch", json!({ "id": run, "goal": "接着" })).await;
        assert!(err && text.contains("已经停止"), "{text}");
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What the chat's page says of a piece of one person's work, and whether it can be stopped, is so at each
/// moment: its session still opening, stopped before it began, stopped in a turn with more waiting, done.
#[tokio::test(flavor = "multi_thread")]
async fn the_page_offers_to_stop_work_just_when_it_can_be_stopped() {
    let mut h = harness("dispatch-page", &[("lead", false), ("m1", true)], json!({}));
    let hub = hub_chat(&mut h).await;
    release(&h, "open-hold", "");
    let made = call(&h, &hub, "dispatch", json!({ "goal": "甲", "to": "m1" })).await;
    let id = made["id"].as_str().unwrap().to_string();
    let shown = async || {
        let (status, body) = get(&h.app, &format!("/api/solos/{hub}/view?lang=zh")).await;
        assert_eq!(status, 200, "{body}");
        let item = serde_json::from_str::<Value>(&body).unwrap()["page"]["dispatched"]["items"][0].clone();
        (item["state"]["text"].as_str().unwrap().to_string(), item["canStop"].as_bool().unwrap())
    };
    let rested = async |what: &str| {
        let resting = || h.app.solos.solo(&id).is_some_and(|s| s.hub.st.lock().unwrap().main.idle_since().is_some());
        eventually(what, resting).await;
    };
    let interrupt = req(json!({ "type": "interrupt", "member": "lead" }));
    wait_logged(&h, "open held").await;
    assert_eq!(shown().await, ("干活中".into(), true));
    h.app.holding.request_action(&id, &interrupt).await.unwrap();
    assert_eq!(shown().await, ("已停止".into(), false));
    assert!(h.app.holding.request_action(&id, &interrupt).await.is_err(), "nothing is left to stop");
    std::fs::remove_file(h.dir.join("fake/open-hold")).unwrap();
    rested("open, and waiting").await;
    assert_eq!(shown().await, ("已停止".into(), false));

    call(&h, &hub, "dispatch", json!({ "id": id, "goal": "[slow] 接着做" })).await;
    let begun = |e: &[Event]| data_of(e, "session.prompt").iter().any(|d| d["via"] != "system");
    wait_until(&h.app, &id, "at work", begun).await;
    assert_eq!(shown().await, ("干活中".into(), true));
    call(&h, &hub, "dispatch", json!({ "id": id, "goal": "还有一处" })).await;
    h.app.holding.request_action(&id, &interrupt).await.unwrap();
    rested("stopped").await;
    assert_eq!(shown().await, ("已停止".into(), false));

    call(&h, &hub, "dispatch", json!({ "id": id, "goal": "做完它" })).await;
    wait_until(&h.app, &id, "its reply to both", |e| {
        let replies = data_of(e, "member.message");
        let both = |t: &str| t.contains("做完它") && t.contains("还有一处");
        replies.iter().any(|d| d["text"].as_str().is_some_and(both))
    })
    .await;
    rested("done").await;
    assert_eq!(shown().await, ("做完了".into(), false));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Work that failed still reads as broken off after the person looked into its chat, which opens its session
/// again.
#[tokio::test(flavor = "multi_thread")]
async fn work_that_failed_reads_as_broken_off_once_looked_at() {
    let mut h = harness("dispatch-failed-seen", &[("lead", false), ("m1", false)], json!({}));
    let hub = hub_chat(&mut h).await;
    let made = call(&h, &hub, "dispatch", json!({ "goal": "[fail] 改一下", "to": "m1" })).await;
    let id = made["id"].as_str().unwrap();
    wait_until(&h.app, id, "it fails", |e| has(e, "run.failed")).await;
    let row = h.app.k.db.record(id).unwrap().unwrap();
    h.app.solos.act_on_solo(&row, &action_of(json!({ "type": "open" }))).await.unwrap();
    wait_until(&h.app, id, "its session opened again", |e| {
        data_of(e, "member.status").iter().any(|d| d["note"] == "session_open")
    })
    .await;
    let (status, body) = get(&h.app, &format!("/api/solos/{hub}/view?session=member:lead&events=1&lang=zh")).await;
    assert_eq!(status, 200, "{body}");
    let page: Value = serde_json::from_str(&body).unwrap();
    let item = &page["page"]["dispatched"]["items"][0];
    assert_eq!((&item["id"], &item["state"]["text"]), (&json!(id), &json!("中断了")), "{item}");
    let _ = std::fs::remove_dir_all(&h.dir);
}
