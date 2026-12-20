//! Flow tests of the person's actions as the HTTP API receives them (`App::request_action`,
//! docs/interfaces/20261206-http_api_runs.md#run_actions).

use super::*;
use crate::chat::NewChat;
use janus_base::lang::Lang;
use janus_kernel::Change;
use janus_kernel::records::RecordsDb;
use janus_session::action::ActionReply;
use janus_session::action::ActionRequest;
use janus_session::action::Settled;
use janus_session::action::store::CommandsDb;

/// One `commandId` acts once even when two requests carry it at the same time, a repeat after it
/// took effect is a duplicate, one whose first request a restart cut off is refused instead of
/// reported as done, an action that fails gives its id back for a retry, and an unknown run is
/// refused before anything is claimed.
#[tokio::test(flavor = "multi_thread")]
async fn a_command_id_acts_once_and_a_failed_action_can_be_retried() {
    let h = harness("actions-once", &[("lead", false), ("m1", false)], json!({ "T1": ["ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1", |e| has(e, "subtask.succeeded")).await;

    let body = json!({ "type": "message", "member": "lead", "text": "只说一次", "commandId": "c-1" });
    let spawn = |body: Value| {
        let (app, run) = (h.app.clone(), run.clone());
        tokio::spawn(async move { app.request_action(&run, &req(body)).await })
    };
    let (a, b) = (spawn(body.clone()), spawn(body.clone()));
    let replies = [a.await.unwrap(), b.await.unwrap()];
    let done = replies.iter().filter(|r| matches!(r, Ok(ActionReply::Done))).count();
    // The other one finds the action running (refused) or finished (a duplicate), and does nothing.
    let other = replies.iter().filter(|r| matches!(r, Ok(ActionReply::Duplicate) | Err(Refused::Conflict(_)))).count();
    assert_eq!((done, other), (1, 1), "the second request with the id does nothing");
    assert!(matches!(h.app.request_action(&run, &req(body.clone())).await, Ok(ActionReply::Duplicate)));
    let said = |text: &str| {
        events(&h.app, &run)
            .iter()
            .filter(|e| e.kind.as_str() == "user.message" && e.data.as_ref().is_some_and(|d| d["text"] == text))
            .count()
    };
    assert_eq!(said("只说一次"), 1);

    // An action that fails releases its id: the same id then acts.
    let failing = json!({ "type": "answer", "key": "nobody-asked", "commandId": "c-2" });
    assert!(matches!(h.app.request_action(&run, &req(failing)).await, Err(Refused::Invalid(_))));
    let retry = json!({ "type": "message", "member": "lead", "text": "第二次", "commandId": "c-2" });
    assert!(matches!(h.app.request_action(&run, &req(retry)).await, Ok(ActionReply::Done)));
    assert_eq!(said("第二次"), 1);

    // A restart between claiming an id and the action taking effect: the outcome is unknown, so
    // the same id is refused rather than answered as done, and nothing is said.
    h.app.k.db.claim_command(&run, "c-3", &json!({ "type": "message" }), now_ms()).unwrap();
    h.app.k.db.interrupt_commands().unwrap();
    let cut_off = json!({ "type": "message", "member": "lead", "text": "第三次", "commandId": "c-3" });
    assert!(matches!(h.app.request_action(&run, &req(cut_off)).await, Err(Refused::Conflict(_))));
    assert_eq!(said("第三次"), 0);

    assert!(matches!(h.app.request_action("no-such-run", &req(body)).await, Err(Refused::NotFound)));
    // An action Janus does not have is refused before anything is claimed.
    assert!(serde_json::from_value::<ActionRequest>(json!({ "type": "nonsense", "commandId": "c-4" })).is_err());
    h.app.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// An answer to a request somebody already answered (the Mac, then a phone) is told so, not
/// refused, and changes nothing; so is one to a request that was withdrawn. A key nobody ever asked
/// for is still refused.
#[tokio::test(flavor = "multi_thread")]
async fn answering_again_says_the_request_was_settled() {
    let h = harness("actions-settled", &[("lead", false), ("m1", false)], json!({ "T1": ["permission"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "permission request", |e| has(e, "approval.requested")).await;
    let asked = events(&h.app, &run).into_iter().find(|e| e.kind.as_str() == "approval.requested").unwrap();
    let d = asked.data.as_ref().unwrap();
    // The request names the call it asks about, and keeps what the agent says of it; Janus's own
    // words are not written into it.
    assert_eq!(d["toolCallId"], "t1");
    assert_eq!(d["meta"]["jetbrains"]["air"]["permission"]["title"], "删除构建目录");
    assert!(d["policy"].is_null() && d["impact"].is_null());
    let key = d["key"].as_str().unwrap().to_string();
    let approve =
        |option: &str| json!({ "type": "approve", "key": key, "subtask": "T1", "allow": true, "option": option });
    // Two answers at the same moment (the Mac and a phone): one is taken, and only it is recorded.
    let (first, second) = (req(approve("a1")), req(approve("a2")));
    let (a, b) = tokio::join!(h.app.request_action(&run, &first), h.app.request_action(&run, &second));
    let done = [&a, &b].iter().filter(|r| matches!(r, Ok(ActionReply::Done))).count();
    let told = [&a, &b].iter().filter(|r| matches!(r, Ok(ActionReply::Settled(Settled::Answered)))).count();
    assert_eq!((done, told), (1, 1), "one is taken, the other told it was answered");
    wait_until(&h.app, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    // The second answer, a different one from another place: settled, and nothing more is recorded.
    let again = h.app.request_action(&run, &req(approve("a2"))).await;
    assert!(matches!(again, Ok(ActionReply::Settled(Settled::Answered))));
    let granted = events(&h.app, &run).iter().filter(|e| e.kind.as_str() == "approval.granted").count();
    assert_eq!(granted, 1);
    assert_eq!(Settled::Answered.text(Lang::En), "This request was already answered elsewhere");

    // Withdrawn requests read as such.
    h.app.sessions.emit(
        &h.app.runs.run(&run).unwrap(),
        ev(EventKind::DecisionWithdrawn, Actor::Janus, "撤回").data(json!({ "key": "q-gone" })),
    );
    let late = json!({ "type": "answer", "key": "q-gone", "answer": "好" });
    assert!(matches!(h.app.request_action(&run, &req(late)).await, Ok(ActionReply::Settled(Settled::Withdrawn))));
    // Nobody asked: refused as before.
    let unknown = json!({ "type": "approve", "key": "nobody-asked", "allow": true });
    assert!(matches!(h.app.request_action(&run, &req(unknown)).await, Err(Refused::Invalid(_))));
    h.app.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Runs created at the same moment get distinct ids: the second used to fail on the runs table's
/// unique id when both landed in the same millisecond.
#[tokio::test(flavor = "multi_thread")]
async fn runs_created_together_get_distinct_ids() {
    let h = harness("actions-ids", &[("lead", false), ("m1", false)], json!({}));
    let made: Vec<_> = (0..8)
        .map(|i| {
            let app = h.app.clone();
            tokio::spawn(async move {
                app.runs.create_run(NewRun { goal: format!("目标 {i}"), team: "ws".into(), ..Default::default() }).await
            })
        })
        .collect();
    let mut ids = std::collections::HashSet::new();
    for m in made {
        ids.insert(m.await.unwrap().unwrap());
    }
    assert_eq!(ids.len(), 8);
    for id in &ids {
        // With free slots every request's own run is set up before it is answered.
        let row = serde_json::to_value(h.app.k.db.record(id).unwrap().unwrap()).unwrap();
        assert!(row["snapshot"]["members"].is_array(), "{id} has its team when its request returns");
        h.app.runs.action(&h.app.runs.run(id).unwrap(), &action_of(json!({ "type": "cancel" }))).unwrap();
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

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
            app.request_action(&run, &req(json!({ "type": "message", "member": "lead", "text": text }))).await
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

    h.app.delete_record(&run).await.unwrap();
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(h.app.k.db.events(&run, 0).unwrap().is_empty(), "nothing written after the delete");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Every status a run moves through (from the queue to acceptance) reaches the global stream's subscribers once, in order, so the
/// app's lists follow without polling; a status set again without changing is not announced.
#[tokio::test(flavor = "multi_thread")]
async fn status_changes_reach_the_global_stream() {
    let h = harness("actions-changes", &[("lead", false), ("m1", false)], json!({ "T1": ["ok"] }));
    let mut rx = h.app.k.changes.subscribe();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    act(&h, &run, json!({ "type": "accept" }));
    let mut seen = vec![];
    while let Ok(c) = rx.try_recv() {
        let Change::Run { run: changed, owner, status, loop_id } = c else { continue };
        assert_eq!((changed.as_str(), owner, loop_id), (run.as_str(), LogOwner::Run, None));
        seen.push(status.as_str());
    }
    assert_eq!(seen, ["queued", "starting", "running", "delivered", "accepted"]);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The lists hear of a chat when it is made and when its first message titles it, though its
/// status stays: the global stream sends `run` for both, so the clients read the lists again on
/// it instead of guessing from the chat's events.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_chat_and_its_title_reach_the_global_stream() {
    let h = harness("actions-relisted", &[("lead", false), ("m1", true)], json!({}));
    let mut rx = h.app.k.changes.subscribe();
    let id = h.app.create_chat(NewChat { employee: "m1".into(), ..NewChat::default() }).await.unwrap();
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

/// An agent a running run uses cannot be deleted; once that run is stopped and its
/// sessions are gone, it can, without a restart (FL-13).
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_run_lets_its_agent_go() {
    let h = harness("actions-agent", &[("lead", false), ("m1", false)], json!({ "T1": ["slow"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 running", |e| subtask_event(e, "attempt.started", "T1")).await;
    let refused = h.app.delete_agent("fake").unwrap_err();
    assert!(format!("{refused:#}").contains("正在运行"), "{refused:#}");
    act(&h, &run, json!({ "type": "cancel" }));
    for _ in 0..100 {
        if !h.app.runs.run(&run).unwrap().holds_agents() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    h.app.delete_agent("fake").unwrap();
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

/// A cancel that comes after the driver stopped the run itself (failed) is refused by the rule
/// read under the same lock the status changes in: the run stays failed and no cancel is recorded.
#[tokio::test(flavor = "multi_thread")]
async fn a_cancel_after_the_driver_stopped_the_run_is_refused() {
    let h = harness("actions-cancel-after", &[("lead", false), ("m1", false)], json!({ "T1": ["slow"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 running", |e| subtask_event(e, "attempt.started", "T1")).await;
    let r = h.app.runs.run(&run).unwrap();
    h.app.sessions.set_status(&r, RecordStatus::Failed).unwrap();
    let refused = h.app.runs.action(&r, &action_of(json!({ "type": "cancel" }))).unwrap_err();
    assert!(format!("{refused:#}").contains("不能停止"), "{refused:#}");
    assert_eq!(h.app.k.db.record(&run).unwrap().unwrap().status, RecordStatus::Failed);
    let events = h.app.k.db.events(&run, 0).unwrap();
    assert!(!events.iter().any(|e| e.kind == "run.cancelled"), "no cancel on record");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// When the orchestration cannot be written to the event log, the lead is told it did not take
/// effect and nothing starts; the same orchestration sent again runs each subtask once (FL-08).
#[tokio::test(flavor = "multi_thread")]
async fn an_orchestration_that_could_not_be_stored_does_not_start() {
    let h = harness("actions-unstored", &[("lead", false), ("m1", false)], json!({ "T1": ["ok"] }));
    let run =
        h.app.runs.create_run(NewRun { goal: "测试".into(), team: "ws".into(), ..Default::default() }).await.unwrap();
    h.app
        .k
        .db
        .conn()
        .execute_batch(
            "CREATE TRIGGER fail_orchestration BEFORE INSERT ON events WHEN NEW.type = 'orchestration.accepted'
             BEGIN SELECT RAISE(ABORT, 'disk full'); END;",
        )
        .unwrap();
    let subtasks = json!([subtask("T1", "m1", json!({}))]);
    let (text, err) = tool(&h.app, &run, "lead", "orchestrate", json!({ "subtasks": subtasks.clone() })).await;
    assert!(err && text.contains("没有生效"), "{text}");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!subtask_event(&events(&h.app, &run), "attempt.started", "T1"), "nothing started");

    h.app.k.db.conn().execute_batch("DROP TRIGGER fail_orchestration;").unwrap();
    let (text, err) = tool(&h.app, &run, "lead", "orchestrate", json!({ "subtasks": subtasks })).await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let started = events(&h.app, &run)
        .iter()
        .filter(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T1"))
        .count();
    assert_eq!(started, 1, "the subtask runs once");
    let r = h.app.runs.run(&run).unwrap();
    h.app.runs.action(&r, &action_of(json!({ "type": "cancel" }))).unwrap();
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// `/goal …` typed into the lead's composer is the same new goal: it stops the lead's running
/// turn instead of waiting in the queue for the old goal to end.
#[tokio::test(flavor = "multi_thread")]
async fn a_goal_typed_to_the_lead_stops_its_turn() {
    let h = harness("actions-goal-typed", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "/goal 只加除法" }));
    wait_until(&h.app, &run, "the new goal went in", |e| {
        e.iter().any(|x| x.kind.as_str() == "message.delivered" && x.text.contains("新目标"))
    })
    .await;
    let evs = events(&h.app, &run);
    let routed = evs.iter().find(|e| e.kind.as_str() == "message.routed" && e.to.as_deref() == Some("lead")).unwrap();
    assert_eq!(routed.data.as_ref().unwrap()["delivery"], "interrupt", "it did not wait for the turn to end");
    h.app.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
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
    assert!(matches!(h.app.request_action(&run, &req(goal)).await, Ok(ActionReply::Done)));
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
    let view =
        h.app.record_view(&run, None, janus_base::lang::Lang::Zh, janus_view::Layout::default()).unwrap().unwrap();
    assert_eq!(view.state.run.goal_now.as_deref(), Some("只加除法， 先不做乘方"));
    assert_ne!(view.state.run.goal, "只加除法， 先不做乘方", "the run's first goal stays as it was");

    let empty = json!({ "type": "goal", "text": "  " });
    assert!(matches!(h.app.request_action(&run, &req(empty)).await, Err(Refused::Invalid(_))));
    let chat = h.app.create_chat(NewChat { employee: "m1".into(), ..NewChat::default() }).await.unwrap();
    let to_chat = json!({ "type": "goal", "text": "换个目标" });
    assert!(matches!(h.app.request_action(&chat, &req(to_chat)).await, Err(Refused::Invalid(_))));
    h.app.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}
