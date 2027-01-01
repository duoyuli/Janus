//! What a chat dispatches to a team: a goal run like any other, whose delivery comes back to the chat, and
//! what the chat's page hears of it as it goes on.

use super::*;
use janus_kernel::records::{RecordOrigin, RecordsDb};
use janus_model::chat::NewChat;
use janus_model::record::RecordKind;
use janus_model::who::One;
use janus_session::messages::HandedBy;
use janus_session::testkit::flow::quota_out;

/// A chat with 「lead」, who is 项目主控, in project 「ws」, its first turn over.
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
    lead["seed"] = janus_library::testkit::seed("project-hub");
    db.put_config(ConfigKind::Employee, "lead", &lead, now_ms()).unwrap();
    h.app.solos.follow_dispatched();
    // A team by another name than the project's: work is dispatched to a team by its name.
    let mut crew = db.get_config(ConfigKind::Preset, WS_TEAM).unwrap().unwrap();
    (crew["id"], crew["name"]) = (json!("crew"), json!("小队"));
    db.put_config(ConfigKind::Preset, "crew", &crew, now_ms()).unwrap();
    let who = One::Employee("lead".into());
    let c = NewChat { who, project: "ws".into(), text: "你好".into(), ..NewChat::default() };
    let id = h.app.solos.create_chat(c).await.unwrap();
    wait_until(&h.app, &id, "the first reply", |e| replied(e, "你好")).await;
    id
}

async fn call(h: &Harness, chat: &str, name: &str, args: Value) -> String {
    let (text, err) = tool(&h.app, chat, "lead", name, args).await;
    assert!(!err, "{text}");
    text
}

/// The chat hands `goal` to `to`: the id of the work.
async fn hand_out(h: &Harness, chat: &str, to: &str, goal: &str) -> String {
    let told = call(h, chat, "dispatch", json!({ "goal": goal, "to": to })).await;
    told.strip_prefix("派出去了：").and_then(|t| t.split_once('，')).unwrap_or_else(|| panic!("{told}")).0.to_string()
}

/// What the main conversation on the page of `id` says, in lines.
async fn lines_of(h: &Harness, id: &str) -> String {
    let kind = if h.app.solos.solo(id).is_some() { "solos" } else { "runs" };
    let (status, body) = get(&h.app, &format!("/api/{kind}/{id}/view?session=member:lead&lang=zh")).await;
    assert_eq!(status, 200, "{body}");
    serde_json::from_str::<Value>(&body).unwrap()["lines"].to_string()
}

/// Nobody is brought into a chat with 项目主控, idle and with nothing handed out: it stays the chat it was, its
/// session open, and its page and the start page say so. Anyone else's chat there takes others.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_is_brought_into_a_chat_with_the_project_hub() {
    let mut h = harness("dispatch-crew", &[("lead", true), ("m1", true), ("m2", true)], json!({}));
    let hub = hub_chat(&mut h).await;
    let c =
        NewChat { who: One::Employee("m1".into()), project: "ws".into(), text: "你好".into(), ..NewChat::default() };
    let other = h.app.solos.create_chat(c).await.unwrap();
    wait_until(&h.app, &other, "the first reply", |e| replied(e, "你好")).await;
    for id in [&hub, &other] {
        settle(&h.app, Duration::from_secs(10), || {
            h.app.solos.solo(id).is_some_and(|s| s.hub.st.lock().unwrap().main.idle_since().is_some())
        })
        .await;
    }
    let may = async |id: &str| {
        let (_, view) = get(&h.app, &format!("/api/solos/{id}/view?lang=zh")).await;
        serde_json::from_str::<Value>(&view).unwrap()["actions"]["crew"].clone()
    };
    let others = async |who: &str| {
        let body = json!({ "project": "ws", "who": { "employee": who } });
        post_ok(&h, "/api/start/draft?lang=zh", body).await["takesOthers"].clone()
    };
    assert_eq!((others("lead").await, others("m1").await), (json!(false), json!(true)));
    assert!(may(&hub).await.to_string().contains("不能拉人进来"), "{}", may(&hub).await);

    let bring_in = async |id: &str, lead: &str| {
        let team = json!({ "lead": { "employee": lead }, "seats": [{ "employee": lead }, { "employee": "m1" }] });
        post(&h.app, &format!("/api/solos/{id}/actions"), json!({ "type": "crew", "team": team })).await
    };
    let (status, said) = bring_in(&hub, "lead").await;
    assert!(status == 400 && said.to_string().contains("不能拉人进来"), "{status} {said}");
    assert!(h.app.solos.solo(&hub).is_some(), "still open");
    let row = h.app.k.db.record(&hub).unwrap().unwrap();
    assert_eq!(row.kind, RecordKind::Solo(janus_model::record::SoloKind::Chat));
    assert!(call(&h, &hub, "status", json!({})).await.contains("可以派给"), "it still hands work out");

    // Nor is it brought into someone else's chat, which others can join.
    let (status, said) = bring_in(&other, "lead").await;
    assert!(status == 400 && said.to_string().contains("「lead」在「对话」分组里"), "{status} {said}");
    let mut m2 = h.app.k.db.get_config(ConfigKind::Employee, "m2").unwrap().unwrap();
    m2["lead"] = json!(true);
    h.app.k.db.put_config(ConfigKind::Employee, "m2", &m2, 0).unwrap();
    let (status, said) = bring_in(&other, "m2").await;
    assert_eq!(status, 200, "{said}");
    assert_eq!(h.app.k.db.record(&other).unwrap().unwrap().kind, RecordKind::Goal);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Someone else hands out nothing in the same project and proposes nobody, whatever the settings are
/// told of them or an earlier version of them said.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_is_given_what_the_project_hub_does() {
    let mut h = harness("dispatch-given", &[("lead", false), ("m1", true)], json!({}));
    let hub = hub_chat(&mut h).await;
    assert!(call(&h, &hub, "status", json!({})).await.contains("可以派给"));

    let mut m1 = h.app.k.db.get_config(ConfigKind::Employee, "m1").unwrap().unwrap();
    m1["duty"] = json!("改过");
    for (field, value) in
        [("proposeEmployees", json!(true)), ("canDispatch", json!(true)), ("fixed", json!("project-hub"))]
    {
        m1[field] = value;
    }
    m1["seed"] = janus_library::testkit::seed("project-hub");
    post_ok(&h, "/api/setup/employees", m1).await;
    post_ok(&h, "/api/employees/m1/history/1/restore", json!({})).await;
    let saved = h.app.k.db.get_config(ConfigKind::Employee, "m1").unwrap().unwrap();
    for field in ["proposeEmployees", "canDispatch", "fixed", "seed"] {
        assert!(saved.get(field).is_none(), "{field} in {saved}");
    }
    let who = One::Employee("m1".into());
    let c = NewChat { who, project: "ws".into(), text: "你好".into(), ..NewChat::default() };
    let id = h.app.solos.create_chat(c).await.unwrap();
    wait_until(&h.app, &id, "the first reply", |e| replied(e, "你好")).await;
    for name in ["dispatch", "send", "status", "stop", "ask", "propose_employees", "propose_tidy", "list_employees"] {
        let (text, err) = tool(&h.app, &id, "lead", name, json!({ "goal": "x", "to": "fake" })).await;
        assert!(err && text.contains("没有这个工具"), "{name}: {text}");
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

fn heard(h: &Harness, chat: &str, id: &str) -> Vec<Value> {
    let said = data_of(&events(&h.app, chat), "user.message");
    said.into_iter().filter(|d| d["handed"]["id"] == id).collect()
}

/// A team gets it as a goal run. Its delivery is told the chat, more is for the same run,
/// also after it, and its answer comes back too; the chat's page hears of the run without asking.
#[tokio::test(flavor = "multi_thread")]
async fn a_team_delivers_to_the_chat_that_dispatched_it_and_goes_on_when_told_more() {
    let mut h = harness("dispatch-team", &[("lead", false), ("m1", false)], json!({}));
    let hub = hub_chat(&mut h).await;
    let mut notices = Notices::new(&h.app);
    let run = hand_out(&h, &hub, "crew", "导出\n把导出做完").await;
    let row = h.app.k.db.record(&run).unwrap().unwrap();
    assert_eq!((row.kind, &row.origin), (RecordKind::Goal, &RecordOrigin::Chat { chat_id: hub.clone() }));
    wait_until(&h.app, &run, "its lead works", |e| {
        e.iter().any(|e| e.kind.as_str() == "session.prompt" && e.text.contains("目标提示"))
    })
    .await;
    told(&h.app, &mut notices, &hub, 1, "its work goes on").await;
    let seen = call(&h, &hub, "status", json!({})).await;
    assert!(seen.starts_with(&format!("- 「导出」（{run}，团队「小队」）：在做")), "{seen}");

    finish_lead(&h);
    wait_until(&h.app, &hub, "the delivery", |_| heard(&h, &hub, &run).len() == 1).await;
    let told_it = heard(&h, &hub, &run).remove(0);
    assert_eq!(told_it["handed"]["why"], "done");
    assert!(told_it["text"].as_str().unwrap().contains("目标已完成"), "{told_it}");

    call(&h, &hub, "send", json!({ "to": run, "text": "再补一个测试" })).await;
    let said = events(&h.app, &run).into_iter().rfind(|e| e.kind.as_str() == "user.message").unwrap();
    assert_eq!((said.actor.as_str(), &said.data.unwrap()["by"]), ("janus", &json!("chat")));
    finish_lead(&h);
    wait_until(&h.app, &hub, "what came of it", |_| heard(&h, &hub, &run).len() == 2).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(heard(&h, &hub, &run).len(), 2, "told once each");
    assert_eq!(h.app.k.db.dispatched_by_chat(&hub).unwrap().len(), 1);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A turn of a team's after its delivery breaks off: the chat that asked for it is told once, with why, its card
/// says so, and telling it more goes on.
#[tokio::test(flavor = "multi_thread")]
async fn a_team_that_breaks_off_after_its_delivery_tells_the_chat() {
    let mut h = harness("dispatch-broken", &[("lead", false), ("m1", false)], json!({}));
    let hub = hub_chat(&mut h).await;
    let run = hand_out(&h, &hub, "crew", "导出\n把导出做完").await;
    let shown = async || {
        let (_, body) = get(&h.app, &format!("/api/solos/{hub}/view?lang=zh")).await;
        serde_json::from_str::<Value>(&body).unwrap()["page"]["dispatched"]["items"][0]["state"]["text"].clone()
    };
    wait_until(&h.app, &run, "its lead works", |e| has(e, "session.prompt")).await;
    finish_lead(&h);
    wait_until(&h.app, &hub, "the delivery", |_| heard(&h, &hub, &run).len() == 1).await;
    lead_idle(&h.app, &run).await;

    call(&h, &hub, "send", json!({ "to": run, "text": "合并吧 [fail]" })).await;
    wait_until(&h.app, &hub, "that it broke off", |_| heard(&h, &hub, &run).len() == 2).await;
    let told_it = heard(&h, &hub, &run).remove(1);
    assert_eq!(told_it["handed"]["why"], "failed");
    assert!(told_it["text"].as_str().unwrap().contains("Model is unavailable"), "{told_it}");
    eventually("its session closed", || h.app.runs.run(&run).is_none()).await;
    assert_eq!(shown().await, "中断了");
    assert_eq!(h.app.k.db.record(&run).unwrap().unwrap().status, RecordStatus::Delivered);

    finish_lead(&h);
    call(&h, &hub, "send", json!({ "to": run, "text": "接着做" })).await;
    wait_until(&h.app, &hub, "what came of it", |_| heard(&h, &hub, &run).len() == 3).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let whys: Vec<_> = heard(&h, &hub, &run).iter().map(|d| d["handed"]["why"].clone()).collect();
    assert_eq!(whys, ["done", "failed", "done"], "told once each");
    assert_ne!(shown().await, "中断了");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Janus restarts, as every update does, in the middle of a turn of a team's after its delivery: the chat that
/// asked for it hears that it broke off, once, instead of waiting for good.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_in_a_turn_after_the_delivery_tells_the_chat() {
    let mut h = harness("dispatch-restart", &[("lead", false), ("m1", false)], json!({}));
    let hub = hub_chat(&mut h).await;
    let run = hand_out(&h, &hub, "crew", "导出\n把导出做完").await;
    wait_until(&h.app, &run, "its lead works", |e| has(e, "session.prompt")).await;
    finish_lead(&h);
    wait_until(&h.app, &hub, "the delivery", |_| heard(&h, &hub, &run).len() == 1).await;
    lead_idle(&h.app, &run).await;

    call(&h, &hub, "send", json!({ "to": run, "text": "合并吧 [stay]" })).await;
    wait_logged(&h, "stays").await;
    for _ in 0..2 {
        stop(&h.app).await;
        h.app = served_app(&h.dir, |_| {});
        h.app.recover().unwrap();
        h.app.solos.follow_dispatched();
        wait_until(&h.app, &hub, "that it broke off", |_| heard(&h, &hub, &run).len() == 2).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        let told = heard(&h, &hub, &run);
        assert_eq!((told.len(), &told[1]["handed"]["why"]), (2, &json!("failed")));
        assert!(told[1]["text"].as_str().unwrap().contains("重启"), "{}", told[1]);
    }
    let (_, body) = get(&h.app, &format!("/api/solos/{hub}/view?lang=zh")).await;
    let page: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(page["page"]["dispatched"]["items"][0]["state"]["text"], "中断了");

    // It was told after the first restart, so nothing opens it again after the second but the person.
    h.app.holding.request_action(&hub, &req(json!({ "type": "open" }))).await.unwrap();
    eventually("the chat is open again", || h.app.holding.live(&hub)).await;
    call(&h, &hub, "send", json!({ "to": run, "text": "接着做" })).await;
    wait_until(&h.app, &hub, "what came of it", |_| heard(&h, &hub, &run).len() == 3).await;
    assert_eq!(heard(&h, &hub, &run)[2]["handed"]["why"], "done");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A team out of quota after its delivery is told the chat that asked, each time it asks for more, with the wait
/// for the quota open all along.
#[tokio::test(flavor = "multi_thread")]
async fn a_team_still_out_of_quota_tells_the_chat_that_asks_for_more() {
    let mut h = harness("dispatch-quota", &[("lead", false), ("m1", false)], json!({}));
    let hub = hub_chat(&mut h).await;
    let run = hand_out(&h, &hub, "crew", "导出\n把导出做完").await;
    wait_until(&h.app, &run, "its lead works", |e| has(e, "session.prompt")).await;
    finish_lead(&h);
    wait_until(&h.app, &hub, "the delivery", |_| heard(&h, &hub, &run).len() == 1).await;
    lead_idle(&h.app, &run).await;
    // The chat stays on its own, which has some.
    quota_out(&h, "fake", true);
    let ports: Arc<dyn janus_ports::GoalRuns> = h.app.runs.clone();
    for n in 2..=3 {
        ports.tell_from_dispatcher(&run, HandedBy::Chat("项目主控"), "再补一个测试").await.unwrap();
        wait_until(&h.app, &hub, "that it ran out", |_| heard(&h, &hub, &run).len() == n).await;
        let last = heard(&h, &hub, &run).remove(n - 1);
        assert_eq!(last["handed"]["why"], "out_of_quota", "{last}");
        eventually("its session closed", || h.app.runs.run(&run).is_none()).await;
    }
    assert_eq!(data_of(&events(&h.app, &run), "quota.ran_out").len(), 1);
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
        runs.push(hand_out(&h, &hub, "crew", goal).await);
    }
    call(&h, &hub, "stop", json!({ "id": runs[0], "reason": "先不改了" })).await;
    let who = |run: &str| data_of(&events(&h.app, run), "run.cancelled")[0]["byName"].clone();
    assert_eq!(who(&runs[0]), "lead");
    assert!(lines_of(&h, &runs[0]).await.contains("lead 停下了这个任务：先不改了"));
    h.app.holding.request_action(&runs[1], &req(json!({ "type": "cancel" }))).await.unwrap();
    wait_until(&h.app, &hub, "the person stopped it", |_| heard(&h, &hub, &runs[1]).len() == 1).await;
    assert_eq!(heard(&h, &hub, &runs[1])[0]["handed"]["why"], "stopped");
    assert!(heard(&h, &hub, &runs[0]).is_empty() && who(&runs[1]).is_null());
    for run in &runs {
        let (text, err) = tool(&h.app, &hub, "lead", "send", json!({ "to": run, "text": "接着" })).await;
        assert!(err && text.contains("已经停止"), "{text}");
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Work sent back after its delivery can be stopped at any time, by the chat and by the person on its
/// page: that round ends with all that was at work in it, what was delivered stands, and it goes on when
/// told more.
#[tokio::test(flavor = "multi_thread")]
async fn a_team_sent_back_after_its_delivery_is_stopped_for_that_round_alone() {
    let mut h = harness("dispatch-rework", &[("lead", false), ("m1", true)], json!({ "T1": ["slow"], "T2": ["slow"] }));
    let hub = hub_chat(&mut h).await;
    let run = hand_out(&h, &hub, "crew", "导出\n把导出做完").await;
    let shown = async || {
        let (status, body) = get(&h.app, &format!("/api/solos/{hub}/view?lang=zh")).await;
        assert_eq!(status, 200, "{body}");
        let item = serde_json::from_str::<Value>(&body).unwrap()["page"]["dispatched"]["items"][0].clone();
        (item["state"]["text"].as_str().unwrap().to_string(), item["canStop"].as_bool().unwrap())
    };
    let status = || h.app.k.db.record(&run).unwrap().unwrap().status;
    let deliveries = || count(&events(&h.app, &run), "run.delivered");
    let prompts = || count(&events(&h.app, &run), "session.prompt");
    let gone = async || eventually("its sessions closed", || h.app.runs.run(&run).is_none()).await;
    wait_until(&h.app, &run, "its lead works", |e| has(e, "session.prompt")).await;
    finish_lead(&h);
    wait_until(&h.app, &hub, "the delivery", |_| heard(&h, &hub, &run).len() == 1).await;
    lead_idle(&h.app, &run).await;
    let delivered = shown().await;
    assert!(!delivered.1, "{delivered:?}");
    let (text, err) = tool(&h.app, &hub, "lead", "stop", json!({ "id": run })).await;
    assert!(err && text.contains("现在没有在做"), "{text}");

    // Its lead is in a turn: the chat stops it, and hears nothing of what it did itself.
    let before = prompts();
    call(&h, &hub, "send", json!({ "to": run, "text": "再补一个测试" })).await;
    wait_until(&h.app, &run, "its lead goes on", |_| prompts() > before).await;
    assert_eq!(shown().await, ("干活中".into(), true));
    call(&h, &hub, "stop", json!({ "id": run })).await;
    assert_eq!((shown().await, status()), (("已停止".into(), false), RecordStatus::Delivered));
    gone().await;
    let seen = call(&h, &hub, "status", json!({ "id": run })).await;
    assert!(seen.starts_with(&format!("「导出」（{run}）：派它的一方停掉的")), "{seen}");

    // So it is before its session opened: what it was told waits for the next word.
    call(&h, &hub, "send", json!({ "to": run, "text": "还没读到" })).await;
    call(&h, &hub, "stop", json!({ "id": run })).await;
    assert_eq!(shown().await, ("已停止".into(), false));
    gone().await;

    // Told more, it goes on; a member is at work when the person stops it on the chat's page.
    let before = prompts();
    call(&h, &hub, "send", json!({ "to": run, "text": "接着补" })).await;
    wait_until(&h.app, &run, "its lead goes on again", |_| prompts() > before).await;
    let subtasks = json!([subtask("T1", "m1", json!({})), subtask("T2", "m1", json!({ "deps": ["T1"] }))]);
    let (text, err) = tool(&h.app, &run, "lead", "orchestrate", json!({ "subtasks": subtasks })).await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "T1 at work", |e| subtask_event(e, "attempt.started", "T1")).await;
    wait_status(&h.app, &run, "running").await;
    assert_eq!(shown().await, ("干活中".into(), true));
    h.app.holding.request_action(&run, &req(json!({ "type": "cancel" }))).await.unwrap();
    assert_eq!((shown().await, status()), (("已停止".into(), false), RecordStatus::Delivered));
    wait_until(&h.app, &hub, "the person stopped it", |_| heard(&h, &hub, &run).len() == 2).await;
    assert_eq!(heard(&h, &hub, &run)[1]["handed"]["why"], "stopped");
    gone().await;
    let evs = events(&h.app, &run);
    for id in ["T1", "T2"] {
        assert!(subtask_event(&evs, "subtask.skipped_by_decision", id), "{id}");
    }
    assert!(!has(&evs, "run.cancelled") && deliveries() == 1, "what it delivered stands");

    // What was stopped does not start again by itself.
    let before = prompts();
    call(&h, &hub, "send", json!({ "to": run, "text": "只回答：测试在哪里" })).await;
    wait_until(&h.app, &run, "its lead answers", |_| prompts() > before).await;
    finish_lead(&h);
    wait_until(&h.app, &hub, "what came of it", |_| heard(&h, &hub, &run).len() == 3).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(heard(&h, &hub, &run).len(), 3, "told once each");
    let evs = events(&h.app, &run);
    let starts = evs.iter().filter(|e| e.kind == "attempt.started").count();
    assert_eq!((heard(&h, &hub, &run)[2]["handed"]["why"].as_str(), starts), (Some("done"), 1));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What a lead says while its work is critiqued is not its result: the chat is told of that round once, at its
/// delivery.
#[tokio::test(flavor = "multi_thread")]
async fn a_word_while_the_work_is_critiqued_is_not_its_result() {
    let members = &[("lead", false), ("m1", true), ("m2", true)];
    let mut h = harness("dispatch-word", members, json!({ "T1": ["write:a.txt"], "C1": ["hold:C1-go"] }));
    let hub = hub_chat(&mut h).await;
    let run = hand_out(&h, &hub, "crew", "导出\n把导出做完").await;
    let prompts = || count(&events(&h.app, &run), "session.prompt");
    wait_until(&h.app, &run, "its lead works", |e| has(e, "session.prompt")).await;
    finish_lead(&h);
    wait_until(&h.app, &hub, "the delivery", |_| heard(&h, &hub, &run).len() == 1).await;

    let before = prompts();
    call(&h, &hub, "send", json!({ "to": run, "text": "补上 a.txt" })).await;
    wait_until(&h.app, &run, "its lead goes on", |_| prompts() > before).await;
    let subtasks = json!([subtask("T1", "m1", json!({}))]);
    let (text, err) = tool(&h.app, &run, "lead", "orchestrate", json!({ "subtasks": subtasks })).await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_until(&h.app, &run, "the critique at work", |e| subtask_event(e, "attempt.started", "C1")).await;

    let overs = || data_of(&events(&h.app, &run), "member.status").iter().filter(|d| d["note"] == "turn_over").count();
    let before = overs();
    call(&h, &hub, "send", json!({ "to": run, "text": "到哪一步了" })).await;
    wait_until(&h.app, &run, "its word", |_| overs() > before).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(heard(&h, &hub, &run).len(), 1, "{:?}", heard(&h, &hub, &run));
    let seen = call(&h, &hub, "status", json!({ "id": run })).await;
    assert!(seen.starts_with(&format!("「导出」（{run}）：在做")), "{seen}");

    release(&h, "C1-go", "");
    wait_until(&h.app, &run, "its delivery", |e| count(e, "run.delivered") == 2).await;
    wait_until(&h.app, &hub, "the chat told of it", |_| heard(&h, &hub, &run).len() == 2).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Stopped while others find fault with what it did, that critique is over too: the next round is
/// critiqued anew and delivered.
#[tokio::test(flavor = "multi_thread")]
async fn a_critique_that_was_stopped_holds_no_later_round() {
    let members = &[("lead", false), ("m1", true), ("m2", true)];
    let mut h = harness("dispatch-critique", members, json!({ "T1": ["write:a.txt"], "C1": ["slow"], "C2": ["ok"] }));
    let hub = hub_chat(&mut h).await;
    let run = hand_out(&h, &hub, "crew", "导出\n把导出做完").await;
    let prompts = || count(&events(&h.app, &run), "session.prompt");
    wait_until(&h.app, &run, "its lead works", |e| has(e, "session.prompt")).await;
    finish_lead(&h);
    wait_until(&h.app, &hub, "the delivery", |_| heard(&h, &hub, &run).len() == 1).await;

    let before = prompts();
    call(&h, &hub, "send", json!({ "to": run, "text": "补上 a.txt" })).await;
    wait_until(&h.app, &run, "its lead goes on", |_| prompts() > before).await;
    let subtasks = json!([subtask("T1", "m1", json!({}))]);
    let (text, err) = tool(&h.app, &run, "lead", "orchestrate", json!({ "subtasks": subtasks })).await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_until(&h.app, &run, "the critique at work", |e| subtask_event(e, "attempt.started", "C1")).await;
    call(&h, &hub, "stop", json!({ "id": run })).await;
    eventually("its sessions closed", || h.app.runs.run(&run).is_none()).await;

    let before = prompts();
    call(&h, &hub, "send", json!({ "to": run, "text": "可以了，交付吧" })).await;
    wait_until(&h.app, &run, "its lead goes on again", |_| prompts() > before).await;
    finish_lead(&h);
    wait_until(&h.app, &hub, "the second delivery", |_| heard(&h, &hub, &run).len() == 2).await;
    let evs = events(&h.app, &run);
    assert_eq!((count(&evs, "run.delivered"), count(&evs, "critique.opened")), (2, 2));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What the chat's page says of a piece of one Agent's work, and whether it can be stopped, is so at each
/// moment: its session still opening, stopped before it began, stopped in a turn with more waiting, done.
#[tokio::test(flavor = "multi_thread")]
async fn the_page_offers_to_stop_work_just_when_it_can_be_stopped() {
    let mut h = harness("dispatch-page", &[("lead", false), ("m1", true)], json!({}));
    let hub = hub_chat(&mut h).await;
    release(&h, "open-hold", "");
    let id = hand_out(&h, &hub, "fake", "甲").await;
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

    call(&h, &hub, "send", json!({ "to": id, "text": "[slow] 接着做" })).await;
    let begun = |e: &[Event]| data_of(e, "session.prompt").iter().any(|d| d["via"] != "system");
    wait_until(&h.app, &id, "at work", begun).await;
    assert_eq!(shown().await, ("干活中".into(), true));
    call(&h, &hub, "send", json!({ "to": id, "text": "还有一处" })).await;
    h.app.holding.request_action(&id, &interrupt).await.unwrap();
    rested("stopped").await;
    assert_eq!(shown().await, ("已停止".into(), false));

    call(&h, &hub, "send", json!({ "to": id, "text": "做完它" })).await;
    wait_until(&h.app, &id, "its reply to both", |e| {
        let replies = data_of(e, "member.message");
        let both = |t: &str| t.contains("做完它") && t.contains("还有一处");
        replies.iter().any(|d| d["text"].as_str().is_some_and(both))
    })
    .await;
    rested("done").await;
    assert_eq!(shown().await, ("做完了".into(), false));
    // The chat stops it: its own page says who did, and why.
    let turns = || count(&events(&h.app, &id), "session.prompt");
    let before = turns();
    call(&h, &hub, "send", json!({ "to": id, "text": "[slow] 再做" })).await;
    wait_until(&h.app, &id, "at work again", |_| turns() > before).await;
    call(&h, &hub, "stop", json!({ "id": id, "reason": "先不改了" })).await;
    rested("stopped by the chat").await;
    let page = lines_of(&h, &id).await;
    assert!(page.contains("lead 停下了这一轮：先不改了") && page.contains("你：停下这一轮"), "{page}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Work that failed still reads as broken off after the person looked into its chat, which opens its session
/// again.
#[tokio::test(flavor = "multi_thread")]
async fn work_that_failed_reads_as_broken_off_once_looked_at() {
    let mut h = harness("dispatch-failed-seen", &[("lead", false), ("m1", false)], json!({}));
    let hub = hub_chat(&mut h).await;
    let id = hand_out(&h, &hub, "fake", "[fail] 改一下").await;
    let id = id.as_str();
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

    // Its sign-in expired since: the card and the line that comes back say so as the app does, not in the
    // protocol's words.
    std::fs::write(h.dir.join("fake/signed-out-fake"), "").unwrap();
    call(&h, &hub, "send", json!({ "to": id, "text": "接着做" })).await;
    let known = "没有登录，或凭据失效了";
    let page = || async {
        let (_, body) = get(&h.app, &format!("/api/solos/{hub}/view?session=member:lead&events=1&lang=zh")).await;
        serde_json::from_str::<Value>(&body).unwrap()
    };
    wait_until(&h.app, &hub, "that it could not sign in", |_| heard(&h, &hub, id).len() == 2).await;
    let detail = page().await["page"]["dispatched"]["items"][0]["detail"].as_str().unwrap().to_string();
    assert!(detail.ends_with(known), "{detail}");
    // What came back goes in with the chat's next turn, which needs the same agent signed in.
    std::fs::remove_file(h.dir.join("fake/signed-out-fake")).unwrap();
    let row = h.app.k.db.record(&hub).unwrap().unwrap();
    let says = json!({ "type": "message", "member": "lead", "text": "再看看" });
    h.app.solos.act_on_solo(&row, &action_of(says)).await.unwrap();
    wait_until(&h.app, &hub, "what came back goes in", |e| {
        data_of(e, "message.routed").iter().filter(|d| d["delivery"] == "prompt").count() >= 3
    })
    .await;
    let page = page().await;
    let back = |l: &Value| l["kind"] == "handedBack" && l["line"].as_str().unwrap().ends_with(known);
    assert!(page["lines"].as_object().unwrap().values().any(back), "{}", page["lines"]);
    let _ = std::fs::remove_dir_all(&h.dir);
}
