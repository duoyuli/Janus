//! Flow tests of the person's actions as the HTTP API receives them (`Holding::request_action`).

use super::*;
use janus_base::lang::Lang;
use janus_kernel::Change;
use janus_kernel::records::RecordsDb;
use janus_model::chat::NewChat;
use janus_model::who::One;
use janus_session::action::ActionReply;
use janus_view::Layout;

/// Requests for a run that is not live take turns: two messages sent at once to a delivered run
/// whose session is gone bring it back once (one lead session, both messages said), and once
/// the run is deleted, nothing its closing session says is written for it.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_is_not_live_comes_back_once() {
    let h = harness("actions-revive", &[("lead", false), ("m1", false)], json!({ "T1": ["ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;

    // Only the event log is left, as after a restart.
    let old = h.app.runs.registry.remove(&run).unwrap();
    let conns: Vec<Arc<AcpConn>> = old.hub.st.lock().unwrap().sessions.drain().map(|(_, s)| s.conn).collect();
    for c in conns {
        c.kill().await;
    }
    tokio::time::sleep(Duration::from_secs(1)).await;
    let loads = || h.calls().lines().filter(|l| l.starts_with("load ")).count();
    let loaded_before = loads();

    let send = |text: &'static str| {
        let (app, run) = (h.app.clone(), run.clone());
        tokio::spawn(async move {
            app.holding.request_action(&run, &req(json!({ "type": "message", "member": "lead", "text": text }))).await
        })
    };
    let (a, b) = (send("第一条"), send("第二条"));
    assert!(matches!(a.await.unwrap(), Ok(ActionReply::Done)));
    assert!(matches!(b.await.unwrap(), Ok(ActionReply::Done)));
    wait_until(&h.app, &run, "both messages said", |evs| {
        ["第一条", "第二条"].iter().all(|t| {
            evs.iter().any(|e| {
                e.kind.as_str() == "session.prompt"
                    && e.data.as_ref().is_some_and(|d| d["prompt"].as_str().is_some_and(|p| p.contains(t)))
            })
        })
    })
    .await;
    assert_eq!(loads() - loaded_before, 1, "one lead session reopened");

    h.app.holding.delete_record(&run).await.unwrap();
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(h.app.k.db.events(&run, 0).unwrap().is_empty(), "nothing written after the delete");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Every status a run moves through (from the queue to its delivery) reaches the global stream's subscribers once, in order, so the
/// app's lists follow without polling; a status set again without changing is not announced.
#[tokio::test(flavor = "multi_thread")]
async fn status_changes_reach_the_global_stream() {
    let h = harness("actions-changes", &[("lead", false), ("m1", false)], json!({ "T1": ["ok"] }));
    let mut rx = h.app.k.changes.subscribe();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    // A status is stored before it is announced: the last one may still be on its way here.
    let mut seen = vec![];
    settle(&h.app, Duration::from_secs(60), || {
        while let Ok(c) = rx.try_recv() {
            let Change::Run { run: changed, owner, status, loop_id } = c else { continue };
            assert_eq!((changed.as_str(), owner, loop_id), (run.as_str(), LogOwner::Run, None));
            seen.push(status.as_str());
        }
        seen.last() == Some(&"delivered")
    })
    .await;
    assert_eq!(seen, ["queued", "starting", "running", "delivered"]);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The lists hear of a chat when it is made and when its first message titles it, though its
/// status stays: the global stream sends `run` for both, so the clients read the lists again on
/// it instead of guessing from the chat's events.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_chat_and_its_title_reach_the_global_stream() {
    let h = harness("actions-relisted", &[("lead", false), ("m1", true)], json!({}));
    let mut rx = h.app.k.changes.subscribe();
    let id = h.app.solos.create_chat(NewChat { who: One::Employee("m1".into()), ..NewChat::default() }).await.unwrap();
    let told = |rx: &mut tokio::sync::broadcast::Receiver<Change>| -> Vec<&'static str> {
        std::iter::from_fn(|| rx.try_recv().ok())
            .filter_map(|c| match c {
                Change::Run { run, status, .. } if run == id => Some(status.as_str()),
                _ => None,
            })
            .collect()
    };
    assert_eq!(told(&mut rx).first(), Some(&"starting"), "made, before its session opens");
    wait_until(&h.app, &id, "the session waiting for the person", |evs| {
        evs.iter().any(|e| {
            e.kind.as_str() == "member.status" && e.data.as_ref().is_some_and(|d| d["status"] == "waiting_for_input")
        })
    })
    .await;
    told(&mut rx);
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "你好" }));
    assert_eq!(told(&mut rx), ["running"], "titled by its first message");
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "第二条" }));
    assert!(told(&mut rx).is_empty(), "a later message leaves the lists as they are");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A chat or a goal run the person renames is called so on its page and in the lists, which hear
/// of it on the global stream; nothing in the conversation says so. A goal run keeps its goal, and
/// its lead is told nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_renamed_record_reaches_its_page_and_the_lists() {
    let h = harness("actions-rename", &[("lead", false), ("m1", true)], json!({ "T1": ["slow"] }));
    let chat = janus_solos::testkit::chat(&h.app.solos, "m1", "你好").await;
    wait_until(&h.app, &chat, "the first reply", |e| replied(e, "你好")).await;
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 running", |e| subtask_event(e, "attempt.started", "T1")).await;
    let goal = h.app.k.db.record(&run).unwrap().unwrap().goal;
    let prompts = |id: &str| events(&h.app, id).iter().filter(|e| e.kind.as_str() == "user.message").count();
    let before = prompts(&run);
    for (id, title) in [(&chat, "旅行计划"), (&run, "支付页改版")] {
        let mut rx = h.app.k.changes.subscribe();
        let body = json!({ "type": "rename", "title": title });
        assert!(matches!(h.app.holding.request_action(id, &req(body)).await, Ok(ActionReply::Done)));
        let told: Vec<String> = std::iter::from_fn(|| rx.try_recv().ok())
            .filter_map(|c| match c {
                Change::Run { run, .. } => Some(run),
                _ => None,
            })
            .collect();
        assert_eq!(told, [id.as_str()], "the lists hear of it");
        let row = h.app.k.db.record(id).unwrap().unwrap();
        assert_eq!(janus_session::row_title(&row, Lang::Zh), title);
        let view = h.app.pages.record_view(id, None, Lang::Zh, Layout::default()).unwrap().unwrap();
        assert_eq!(view.page.title, title);
        let view = serde_json::to_value(&view).unwrap();
        assert!(!view["lines"].to_string().contains(title), "the conversation does not say so: {}", view["lines"]);
    }
    assert_eq!(h.app.k.db.record(&run).unwrap().unwrap().goal, goal, "the goal stays as it was");
    assert_eq!(prompts(&run), before, "the lead is told nothing");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// An agent a running run uses cannot be deleted; once that run is stopped and its
/// sessions are gone, it can, without a restart (FL-13).
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_run_lets_its_agent_go() {
    let h = harness("actions-agent", &[("lead", false), ("m1", false)], json!({ "T1": ["slow"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 running", |e| subtask_event(e, "attempt.started", "T1")).await;
    let refused = h.app.holding.delete_agent("fake").unwrap_err();
    assert!(format!("{refused:#}").contains("正在运行"), "{refused:#}");
    act(&h, &run, json!({ "type": "cancel" }));
    for _ in 0..100 {
        if !h.app.runs.run(&run).unwrap().holds_agents() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // A preset it is in itself, not through an employee, keeps it: the team could not start.
    let team =
        json!({ "name": "队", "lead": { "employee": "lead" }, "seats": [{ "employee": "lead" }, { "agent": "fake" }] });
    let preset = h.app.library.save_preset(&janus_base::testkit::input(team)).unwrap();
    let refused = format!("{:#}", h.app.holding.delete_agent("fake").unwrap_err());
    assert!(refused.contains("团队预设「队」里还有它"), "{refused}");
    h.app.library.delete_preset(&preset.id).unwrap();
    // And so does the project whose work goes to it.
    let refused = format!("{:#}", h.app.holding.delete_agent("fake").unwrap_err());
    assert!(refused.contains("项目「ws」还在用它"), "{refused}");
    let db = &h.app.k.db;
    let mut other = db.get_config(ConfigKind::Agent, "fake").unwrap().unwrap();
    other["id"] = json!("other");
    db.put_config(ConfigKind::Agent, "other", &other, 0).unwrap();
    let mut project = db.get_config(ConfigKind::Project, "ws").unwrap().unwrap();
    project["who"] = json!({ "agent": "other" });
    db.put_config(ConfigKind::Project, "ws", &project, 0).unwrap();
    h.app.holding.delete_agent("fake").unwrap();
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A driver that decided its next status before the person cancelled cannot undo the cancel: the
/// run stays cancelled, in memory and in the database.
#[tokio::test(flavor = "multi_thread")]
async fn a_move_decided_before_a_cancel_does_not_undo_it() {
    let h = harness("actions-cancel-race", &[("lead", false), ("m1", false)], json!({ "T1": ["slow"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 running", |e| subtask_event(e, "attempt.started", "T1")).await;
    act(&h, &run, json!({ "type": "cancel" }));
    let r = h.app.runs.run(&run).unwrap();
    for late in [RecordStatus::Running, RecordStatus::Delivered, RecordStatus::Failed] {
        h.app.sessions.set_status(&r, late).unwrap();
        assert_eq!(r.hub.st.lock().unwrap().status, RecordStatus::Cancelled, "{late:?}");
        assert_eq!(h.app.k.db.record(&run).unwrap().unwrap().status, RecordStatus::Cancelled, "{late:?}");
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A cancel the database does not take stops nothing: the person is told it failed, and the run
/// stays running in memory, in the database and in its sessions, so a restart does not carry on
/// with a run the person thinks stopped.
#[tokio::test(flavor = "multi_thread")]
async fn a_cancel_that_cannot_be_stored_changes_nothing() {
    let h = harness("actions-cancel-unstored", &[("lead", false), ("m1", false)], json!({ "T1": ["slow"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 running", |e| subtask_event(e, "attempt.started", "T1")).await;
    h.app
        .k
        .db
        .conn()
        .execute_batch(
            "CREATE TRIGGER no_cancel BEFORE UPDATE OF status ON runs WHEN NEW.status = 'cancelled'
             BEGIN SELECT RAISE(ABORT, 'disk full'); END;",
        )
        .unwrap();
    let r = h.app.runs.run(&run).unwrap();
    let refused = h.app.runs.action(&r, &action_of(json!({ "type": "cancel" }))).unwrap_err();
    assert!(format!("{refused:#}").contains("disk full"), "{refused:#}");
    assert_eq!(r.hub.st.lock().unwrap().status, RecordStatus::Running);
    assert!(!r.hub.st.lock().unwrap().sessions.is_empty(), "its sessions go on");
    assert_eq!(h.app.k.db.record(&run).unwrap().unwrap().status, RecordStatus::Running);
    let events = h.app.k.db.events(&run, 0).unwrap();
    assert!(!events.iter().any(|e| e.kind == "run.cancelled"), "no cancel on record");
    h.app.k.db.conn().execute_batch("DROP TRIGGER no_cancel;").unwrap();
    act(&h, &run, json!({ "type": "cancel" }));
    assert_eq!(h.app.k.db.record(&run).unwrap().unwrap().status, RecordStatus::Cancelled);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A new goal stops the lead's running turn on the old one and goes to the agent at once as its
/// own `/goal` command, alone, and the view reads it back as the goal now; an empty one, or one for
/// a chat, is refused.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_goal_stops_the_leads_turn_and_goes_in_as_its_goal_command() {
    let h = harness("actions-goal", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1", |e| has(e, "subtask.succeeded")).await;

    let goal = json!({ "type": "goal", "text": "只加除法，\n先不做乘方" });
    assert!(matches!(h.app.holding.request_action(&run, &req(goal)).await, Ok(ActionReply::Done)));
    let sent: Vec<String> = events(&h.app, &run)
        .iter()
        .filter(|e| e.kind.as_str() == "user.message" && e.to.as_deref() == Some("lead"))
        .filter_map(|e| e.data.as_ref().map(|d| d["text"].as_str().unwrap_or_default().to_string()))
        .collect();
    assert_eq!(sent, ["/goal 只加除法， 先不做乘方"], "one line, as the first goal went");
    // The fake lead was still on its first goal (no lead-go yet): that turn is stopped, and the
    // agent gets the new goal as a prompt of its own.
    for _ in 0..100 {
        if h.calls().contains("goal 只加除法， 先不做乘方") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let log = h.calls();
    assert!(
        log.lines().any(|l| l == "goal 只加除法， 先不做乘方"),
        "the agent's own /goal, not words in a message: {log}"
    );
    let evs = events(&h.app, &run);
    let routed = evs.iter().find(|e| e.kind.as_str() == "message.routed" && e.to.as_deref() == Some("lead")).unwrap();
    assert_eq!(routed.data.as_ref().unwrap()["delivery"], "interrupt", "it did not wait for the turn to end");
    assert!(evs.iter().any(|e| e.kind.as_str() == "message.delivered" && e.text.contains("新目标")));
    let view = h
        .app
        .pages
        .record_view(&run, None, janus_base::lang::Lang::Zh, janus_view::Layout::default())
        .unwrap()
        .unwrap();
    assert_eq!(view.state.run.goal_now.as_deref(), Some("只加除法， 先不做乘方"));
    assert_ne!(view.state.run.goal, "只加除法， 先不做乘方", "the run's first goal stays as it was");

    let empty = json!({ "type": "goal", "text": "  " });
    assert!(matches!(h.app.holding.request_action(&run, &req(empty)).await, Err(Refused::Invalid(_))));
    let chat =
        h.app.solos.create_chat(NewChat { who: One::Employee("m1".into()), ..NewChat::default() }).await.unwrap();
    let to_chat = json!({ "type": "goal", "text": "换个目标" });
    assert!(matches!(h.app.holding.request_action(&chat, &req(to_chat)).await, Err(Refused::Invalid(_))));
    h.app.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}
