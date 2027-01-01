//! Flow tests of the person's actions as the HTTP API receives them (`Runs::request_action`).

use super::*;
use janus_base::lang::Lang;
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
    wait_until(&h.runs, &run, "T1", |e| has(e, "subtask.succeeded")).await;

    let body = json!({ "type": "message", "member": "lead", "text": "只说一次", "commandId": "c-1" });
    let spawn = |body: Value| {
        let (runs, run) = (h.runs.clone(), run.clone());
        tokio::spawn(async move { request_action(&runs, &run, &req(body)).await })
    };
    let (a, b) = (spawn(body.clone()), spawn(body.clone()));
    let replies = [a.await.unwrap(), b.await.unwrap()];
    let done = replies.iter().filter(|r| matches!(r, Ok(ActionReply::Done))).count();
    // The other one finds the action running (refused) or finished (a duplicate), and does nothing.
    let other = replies.iter().filter(|r| matches!(r, Ok(ActionReply::Duplicate) | Err(Refused::Conflict(_)))).count();
    assert_eq!((done, other), (1, 1), "the second request with the id does nothing");
    assert!(matches!(request_action(&h.runs, &run, &req(body.clone())).await, Ok(ActionReply::Duplicate)));
    let said = |text: &str| {
        events(&h.runs, &run)
            .iter()
            .filter(|e| e.kind.as_str() == "user.message" && e.data.as_ref().is_some_and(|d| d["text"] == text))
            .count()
    };
    assert_eq!(said("只说一次"), 1);

    // An action that fails releases its id: the same id then acts.
    let failing = json!({ "type": "answer", "key": "nobody-asked", "commandId": "c-2" });
    assert!(matches!(request_action(&h.runs, &run, &req(failing)).await, Err(Refused::Invalid(_))));
    let retry = json!({ "type": "message", "member": "lead", "text": "第二次", "commandId": "c-2" });
    assert!(matches!(request_action(&h.runs, &run, &req(retry)).await, Ok(ActionReply::Done)));
    assert_eq!(said("第二次"), 1);

    // A restart between claiming an id and the action taking effect: the outcome is unknown, so
    // the same id is refused rather than answered as done, and nothing is said.
    h.runs.k.db.claim_command(&run, "c-3", &json!({ "type": "message" }), now_ms()).unwrap();
    h.runs.k.db.interrupt_commands().unwrap();
    let cut_off = json!({ "type": "message", "member": "lead", "text": "第三次", "commandId": "c-3" });
    assert!(matches!(request_action(&h.runs, &run, &req(cut_off)).await, Err(Refused::Conflict(_))));
    assert_eq!(said("第三次"), 0);

    assert!(matches!(request_action(&h.runs, "no-such-run", &req(body)).await, Err(Refused::NotFound)));
    // An action Janus does not have is refused before anything is claimed.
    assert!(serde_json::from_value::<ActionRequest>(json!({ "type": "nonsense", "commandId": "c-4" })).is_err());
    h.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// An answer to a request somebody already answered (the person, then the steward) is told so, not
/// refused, and changes nothing; so is one to a request that was withdrawn. A key nobody ever asked
/// for is still refused.
#[tokio::test(flavor = "multi_thread")]
async fn answering_again_says_the_request_was_settled() {
    let h = harness("actions-settled", &[("lead", false), ("m1", false)], json!({ "T1": ["permission"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "permission request", |e| has(e, "approval.requested")).await;
    let asked = events(&h.runs, &run).into_iter().find(|e| e.kind.as_str() == "approval.requested").unwrap();
    let d = asked.data.as_ref().unwrap();
    // The request names the call it asks about, and keeps what the agent says of it; Janus's own
    // words are not written into it.
    assert_eq!(d["toolCallId"], "t1");
    assert_eq!(d["meta"]["jetbrains"]["air"]["permission"]["title"], "删除构建目录");
    assert!(d["policy"].is_null() && d["impact"].is_null());
    let key = d["key"].as_str().unwrap().to_string();
    let approve =
        |option: &str| json!({ "type": "approve", "key": key, "subtask": "T1", "allow": true, "option": option });
    // Two answers at the same moment (the person and the steward): one is taken, and only it is recorded.
    let (first, second) = (req(approve("a1")), req(approve("a2")));
    let (a, b) = tokio::join!(request_action(&h.runs, &run, &first), request_action(&h.runs, &run, &second));
    let done = [&a, &b].iter().filter(|r| matches!(r, Ok(ActionReply::Done))).count();
    let told = [&a, &b].iter().filter(|r| matches!(r, Ok(ActionReply::Settled(Settled::Answered)))).count();
    assert_eq!((done, told), (1, 1), "one is taken, the other told it was answered");
    wait_until(&h.runs, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    // The second answer, a different one from another place: settled, and nothing more is recorded.
    let again = request_action(&h.runs, &run, &req(approve("a2"))).await;
    assert!(matches!(again, Ok(ActionReply::Settled(Settled::Answered))));
    let granted = events(&h.runs, &run).iter().filter(|e| e.kind.as_str() == "approval.granted").count();
    assert_eq!(granted, 1);
    assert_eq!(Settled::Answered.text(Lang::En), "This request was already answered elsewhere");

    // Withdrawn requests read as such.
    h.runs.sessions.emit(
        &h.runs.run(&run).unwrap(),
        ev(EventKind::DecisionWithdrawn, Actor::Janus, "撤回").data(json!({ "key": "q-gone" })),
    );
    let late = json!({ "type": "answer", "key": "q-gone", "answer": "好" });
    assert!(matches!(request_action(&h.runs, &run, &req(late)).await, Ok(ActionReply::Settled(Settled::Withdrawn))));
    // Nobody asked: refused as before.
    let unknown = json!({ "type": "approve", "key": "nobody-asked", "allow": true });
    assert!(matches!(request_action(&h.runs, &run, &req(unknown)).await, Err(Refused::Invalid(_))));
    h.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// An agent at work writes event after event. What the person does meanwhile is done the first time,
/// as the applications send it: without `expectedSequence`. A request that names the event it goes by
/// is still refused once the log has moved on, and does nothing; its `commandId` is free again.
#[tokio::test(flavor = "multi_thread")]
async fn an_action_is_held_to_an_event_only_when_it_names_one() {
    let h = harness("actions-moving", &[("lead", false), ("m1", false)], json!({ "T1": ["ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    let moves = || {
        let wrote = ev(EventKind::ToolCall, Actor::Janus, "又一条命令");
        h.runs.sessions.emit(&h.runs.run(&run).unwrap(), wrote);
        events(&h.runs, &run).last().unwrap().seq
    };
    let titled = |title: &str| {
        events(&h.runs, &run).iter().filter(|e| e.data.as_ref().is_some_and(|d| d["title"] == title)).count()
    };
    for n in 1..=5 {
        moves();
        let rename = json!({ "type": "rename", "title": format!("第 {n} 个名字"), "commandId": format!("c-{n}") });
        assert!(matches!(request_action(&h.runs, &run, &req(rename)).await, Ok(ActionReply::Done)));
        assert_eq!(titled(&format!("第 {n} 个名字")), 1);
    }
    let seen = moves();
    moves();
    let rename = |expected: i64| {
        req(json!({ "type": "rename", "title": "按旧画面改", "commandId": "c-old", "expectedSequence": expected }))
    };
    assert!(matches!(request_action(&h.runs, &run, &rename(seen)).await, Err(Refused::Conflict(_))));
    assert_eq!(titled("按旧画面改"), 0);
    let now = moves();
    assert!(matches!(request_action(&h.runs, &run, &rename(now)).await, Ok(ActionReply::Done)));
    h.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// An agent that dies while the person is asked takes its request with it: withdrawn, so no card is
/// left that answers nobody, and the attempt ends as one whose agent died.
#[tokio::test(flavor = "multi_thread")]
async fn a_request_goes_with_the_agent_that_asked() {
    let h = harness("actions-asker-dies", &[("lead", false), ("m1", false)], json!({ "T1": ["elicit", "ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "the form", |e| has(e, "input.requested")).await;
    release(&h, "ask-dies", "");
    wait_until(&h.runs, &run, "the form withdrawn", |e| has(e, "decision.withdrawn")).await;
    wait_until(&h.runs, &run, "the attempt over", |e| has(e, "attempt.failed")).await;
    let evs = events(&h.runs, &run);
    let of = |kind: &str| evs.iter().find(|e| e.kind.as_str() == kind).and_then(|e| e.data.clone()).unwrap();
    assert_eq!(of("decision.withdrawn")["key"], of("input.requested")["key"]);
    let late = json!({ "type": "input", "key": of("input.requested")["key"], "subtask": "T1", "action": "decline" });
    assert!(matches!(request_action(&h.runs, &run, &req(late)).await, Ok(ActionReply::Settled(Settled::Withdrawn))));
    h.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Runs created at the same moment get distinct ids: the second used to fail on the runs table's
/// unique id when both landed in the same millisecond.
#[tokio::test(flavor = "multi_thread")]
async fn runs_created_together_get_distinct_ids() {
    let h = harness("actions-ids", &[("lead", false), ("m1", false)], json!({}));
    let made: Vec<_> = (0..8)
        .map(|i| {
            let runs = h.runs.clone();
            tokio::spawn(async move { runs.enqueue(ws_goal(&format!("目标 {i}"))).await })
        })
        .collect();
    let mut ids = std::collections::HashSet::new();
    for m in made {
        ids.insert(m.await.unwrap().unwrap());
    }
    assert_eq!(ids.len(), 8);
    for id in &ids {
        // With free slots every request's own run is set up before it is answered.
        let row = serde_json::to_value(h.runs.k.db.record(id).unwrap().unwrap()).unwrap();
        assert!(row["snapshot"]["members"].is_array(), "{id} has its project when its request returns");
        h.runs.action(&h.runs.run(id).unwrap(), &action_of(json!({ "type": "cancel" }))).unwrap();
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A cancel that comes after the driver stopped the run itself (failed) is refused by the rule
/// read under the same lock the status changes in: the run stays failed and no cancel is recorded.
#[tokio::test(flavor = "multi_thread")]
async fn a_cancel_after_the_driver_stopped_the_run_is_refused() {
    let h = harness("actions-cancel-after", &[("lead", false), ("m1", false)], json!({ "T1": ["slow"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 running", |e| subtask_event(e, "attempt.started", "T1")).await;
    let r = h.runs.run(&run).unwrap();
    h.runs.sessions.set_status(&r, RecordStatus::Failed).unwrap();
    let refused = h.runs.action(&r, &action_of(json!({ "type": "cancel" }))).unwrap_err();
    assert!(format!("{refused:#}").contains("不能停止"), "{refused:#}");
    assert_eq!(h.runs.k.db.record(&run).unwrap().unwrap().status, RecordStatus::Failed);
    let events = h.runs.k.db.events(&run, 0).unwrap();
    assert!(!events.iter().any(|e| e.kind == "run.cancelled"), "no cancel on record");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// When the orchestration cannot be written to the event log, the lead is told it did not take
/// effect and nothing starts; the same orchestration sent again runs each subtask once (FL-08).
#[tokio::test(flavor = "multi_thread")]
async fn an_orchestration_that_could_not_be_stored_does_not_start() {
    let h = harness("actions-unstored", &[("lead", false), ("m1", false)], json!({ "T1": ["ok"] }));
    let run = h.runs.enqueue(ws_goal("测试")).await.unwrap();
    let trigger = "CREATE TRIGGER fail_orchestration BEFORE INSERT ON events WHEN NEW.type = 'orchestration.accepted'
        BEGIN SELECT RAISE(ABORT, 'disk full'); END;";
    h.runs.k.db.conn().execute_batch(trigger).unwrap();
    let subtasks = json!([subtask("T1", "m1", json!({}))]);
    let (text, err) = tool(&h.runs, &run, "lead", "orchestrate", json!({ "subtasks": subtasks.clone() })).await;
    assert!(err && text.contains("没有生效"), "{text}");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!subtask_event(&events(&h.runs, &run), "attempt.started", "T1"), "nothing started");

    h.runs.k.db.conn().execute_batch("DROP TRIGGER fail_orchestration;").unwrap();
    let (text, err) = tool(&h.runs, &run, "lead", "orchestrate", json!({ "subtasks": subtasks })).await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let started = events(&h.runs, &run)
        .iter()
        .filter(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T1"))
        .count();
    assert_eq!(started, 1, "the subtask runs once");

    // Beside one that is done again, which is on record by then, only the new ones are said not to have started.
    h.runs.k.db.conn().execute_batch(trigger).unwrap();
    let redo = json!([{ "id": "T1", "session": "new", "note": "重做" }]);
    let both = json!({ "redo": redo, "subtasks": [subtask("T2", "m1", json!({ "deps": ["T1"] }))] });
    let (text, err) = tool(&h.runs, &run, "lead", "orchestrate", both).await;
    assert!(!err && text.contains("T1 重新开工") && text.contains("新的子任务") && text.contains("没有生效"), "{text}");
    let r = h.runs.run(&run).unwrap();
    h.runs.action(&r, &action_of(json!({ "type": "cancel" }))).unwrap();
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// `/goal …` typed into the lead's composer is the same new goal: it stops the lead's running
/// turn instead of waiting in the queue for the old goal to end.
#[tokio::test(flavor = "multi_thread")]
async fn a_goal_typed_to_the_lead_stops_its_turn() {
    let h = harness("actions-goal-typed", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "/goal 只加除法" }));
    wait_until(&h.runs, &run, "the new goal went in", |e| {
        e.iter().any(|x| x.kind.as_str() == "message.delivered" && x.text.contains("新目标"))
    })
    .await;
    let evs = events(&h.runs, &run);
    let routed = evs.iter().find(|e| e.kind.as_str() == "message.routed" && e.to.as_deref() == Some("lead")).unwrap();
    assert_eq!(routed.data.as_ref().unwrap()["delivery"], "interrupt", "it did not wait for the turn to end");
    h.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}
