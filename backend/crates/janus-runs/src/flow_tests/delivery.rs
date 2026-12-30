//! Flow tests of what follows a delivery:
//! work after a delivery is delivered again, a delivered run is not stopped, and a lead session
//! that ended is reopened by the next message.

use super::*;
use janus_base::lang::Lang;
use janus_session::converse::Conversant;

fn deliveries(h: &Harness, run: &str) -> usize {
    events(&h.runs, run).iter().filter(|e| e.kind.as_str() == "run.delivered").count()
}

/// The lead's agent exits by itself.
async fn kill_lead(h: &Harness, run: &str) {
    let r = h.runs.run(run).unwrap();
    let conn = r.hub.st.lock().unwrap().sessions.get(&SessionKey::Lead).map(|s| s.conn.clone()).unwrap();
    conn.kill().await;
}

/// `run` left memory: nothing listens in it any more.
async fn wait_gone(h: &Harness, run: &str) {
    assert!(settle(&h.runs, Duration::from_secs(10), || h.runs.run(run).is_none()).await, "{run} is still there");
}

/// What the person hears of the lead's turns that came to nothing, as each would be told.
fn broken(h: &Harness, run: &str) -> Vec<(String, Value)> {
    let failed = events(&h.runs, run).into_iter().filter(|e| e.kind.as_str() == "lead.failed");
    failed.map(|e| (janus_model::record::said::said(&e, Lang::Zh), e.data.unwrap()["next"].clone())).collect()
}

/// The person tells the lead `text`, whether the run is in memory or not.
async fn tell_lead(h: &Harness, run: &str, text: &str) {
    let body = json!({ "type": "message", "member": "lead", "text": text });
    assert!(matches!(request_action(&h.runs, run, &req(body)).await, Ok(janus_session::action::ActionReply::Done)));
}

/// After a delivery the person asks the lead for more: the files it writes are delivered again,
/// which brings them back to the person's branch instead of leaving them in the worktree (FL-03).
/// A question that changes nothing leaves the delivery as it was.
#[tokio::test(flavor = "multi_thread")]
async fn work_after_a_delivery_is_delivered_again() {
    let h = harness("deliver-again", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let run = delivered_run(&h).await;
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "结果是什么？" }));
    // The turn says it ended, so the runs knows the delivery stands and the lead waits again.
    wait_until(&h.runs, &run, "the turn's end", |e| {
        e.iter().any(|x| x.kind.as_str() == "member.status" && x.text == "这一轮已结束，等待你的消息")
    })
    .await;
    assert_eq!((status(&h.runs, &run).as_str(), deliveries(&h, &run)), ("delivered", 1), "a question changes nothing");
    // A note about the delivered T1 (a late stall reminder) does not bring it into the next round.
    let r = h.runs.run(&run).unwrap();
    h.runs.sessions.emit(
        &r,
        ev(EventKind::SubtaskStalled, Actor::Janus, "T1 可能卡住了").subtask("T1").data(json!({ "idleMs": 61_000 })),
    );

    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "补一份说明 [write extra.md]" }));
    wait_until(&h.runs, &run, "a second delivery", |e| {
        e.iter().filter(|x| x.kind.as_str() == "run.delivered").count() == 2
    })
    .await;
    wait_status(&h.runs, &run, "delivered").await;
    // The second delivery is this round alone: no subtask worked in it, the lead wrote one file.
    // T1 only had a note since the first, so it is not in it.
    let second =
        events(&h.runs, &run).into_iter().filter(|e| e.kind.as_str() == "run.delivered").nth(1).unwrap().data.unwrap();
    assert_eq!(second["notDone"], json!([]), "{second}");
    assert_eq!(second["changed"], json!(["extra.md"]), "{second}");
    assert!(h.repo.join("extra.md").exists(), "the second delivery brings the follow-up's file back");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A delivered run whose result is on the branch is not stopped while the lead works on more.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_merged_already_is_not_stopped() {
    let h = harness(
        "deliver-busy",
        &[("lead", false), ("m1", true)],
        json!({ "T1": ["write:t1.md"], "unknown": ["slow"] }),
    );
    let run = delivered_run(&h).await;
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "再检查一遍" }));
    wait_until(&h.runs, &run, "the follow-up prompt", |e| {
        e.iter()
            .any(|x| x.kind.as_str() == "session.prompt" && x.data.as_ref().is_some_and(|d| d["channel"] == "followup"))
    })
    .await;
    let r = h.runs.run(&run).unwrap();
    // The result is on the branch already: stopping would only end the conversation, so it is refused.
    let refused = h.runs.action(&r, &action_of(json!({ "type": "cancel" }))).unwrap_err();
    assert!(format!("{refused:#}").contains("已经放进你的分支"), "{refused:#}");
    assert_eq!(status(&h.runs, &run), "delivered");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A new session's history leaves out the message still waiting for the agent: that message is
/// the session's first prompt, and history plus prompt would hand it over twice.
#[test]
fn history_leaves_out_the_message_still_waiting() {
    let e = |seq: i64, kind: &str, text: &str, data: Value| Event {
        owner: janus_model::record::LogOwner::Run,
        record_id: "r".into(),
        seq,
        ts: seq,
        kind: kind.into(),
        actor: "user".into(),
        to: Some("lead".into()),
        subtask: None,
        attempt: None,
        text: text.into(),
        data: Some(data),
    };
    let events = vec![
        e(1, "user.message", "先做这个", json!({ "id": "a" })),
        e(2, "message.routed", "", json!({ "id": "a", "delivery": "prompt" })),
        e(3, "member.message", "做好了", json!({})),
        e(4, "user.message", "还在吗？", json!({ "id": "b" })),
        e(5, "message.routed", "", json!({ "id": "b", "delivery": "next" })),
    ];
    use janus_session::history::{Speakers, recent_exchanges};
    assert_eq!(recent_exchanges(&events, Speakers::Lead, Lang::En), "User: 先做这个\nLead: 做好了");
    assert_eq!(recent_exchanges(&events, Speakers::Lead, Lang::Zh), "用户：先做这个\n负责人：做好了");
}

/// Outside Git there is no branch to compare with: the lead's own edits after a delivery are what
/// makes the run delivered again.
#[tokio::test(flavor = "multi_thread")]
async fn work_after_delivery_outside_git_is_delivered_again() {
    let h = harness("deliver-plain", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    std::fs::remove_dir_all(h.repo.join(".git")).unwrap();
    let run = delivered_run(&h).await;
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "补一份说明 [write extra.md]" }));
    wait_until(&h.runs, &run, "a second delivery", |e| {
        e.iter().filter(|x| x.kind.as_str() == "run.delivered").count() == 2
    })
    .await;
    let second =
        events(&h.runs, &run).into_iter().filter(|e| e.kind.as_str() == "run.delivered").nth(1).unwrap().data.unwrap();
    assert_eq!(second["changed"], json!(["extra.md"]), "{second}");
    assert_eq!(second["merge"]["state"], "in_place", "{second}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A turn after the delivery breaks off: the person hears why and that their next message goes on, what was
/// delivered stands, and that message does go on, in the session there was. Said once, however often it breaks
/// off for each; an agent that exits with nobody waiting on it says nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_that_breaks_off_after_a_delivery_tells_the_person() {
    let h = harness("deliver-broken", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let run = delivered_run(&h).await;
    let session = |e: &[Event]| janus_session::converse::last_lead_session(e);
    let before = session(&events(&h.runs, &run));
    for n in 1..=2 {
        tell_lead(&h, &run, "合并吧 [fail] [write half.md]").await;
        wait_until(&h.runs, &run, "why it broke off", |e| count(e, "lead.failed") == n).await;
        wait_gone(&h, &run).await;
        let (said, next) = broken(&h, &run).pop().unwrap();
        assert!(said.contains("Model is unavailable") && said.contains("再发一条消息会重新打开会话"), "{said}");
        assert_eq!(next, "person");
        assert_eq!((status(&h.runs, &run).as_str(), deliveries(&h, &run)), ("delivered", 1), "it stands");
        assert!(!h.repo.join("half.md").exists());
    }

    // The next message goes on: the same session, and what the turn cut off had written comes with it.
    tell_lead(&h, &run, "接着做 [write rest.md]").await;
    wait_until(&h.runs, &run, "a second delivery", |e| count(e, "run.delivered") == 2).await;
    assert_eq!(session(&events(&h.runs, &run)), before);
    assert!(h.repo.join("half.md").exists() && h.repo.join("rest.md").exists());
    lead_idle(&h.runs, &run).await;

    kill_lead(&h, &run).await;
    wait_gone(&h, &run).await;
    assert_eq!(broken(&h, &run).len(), 2, "nobody waited on it");

    // Nor with a note of Janus's own left for its next turn.
    let turns = |e: &[Event]| data_of(e, "member.status").iter().filter(|d| d["note"] == "turn_over").count();
    let before = turns(&events(&h.runs, &run));
    tell_lead(&h, &run, "好的").await;
    wait_until(&h.runs, &run, "that turn over", |e| turns(e) > before).await;
    let noted = count(&events(&h.runs, &run), "user.message");
    request_action(&h.runs, &run, &req(json!({ "type": "mergeTarget", "branch": "dev" }))).await.ok().unwrap();
    assert_eq!(count(&events(&h.runs, &run), "user.message"), noted + 1);
    kill_lead(&h, &run).await;
    wait_gone(&h, &run).await;
    assert_eq!(broken(&h, &run).len(), 2, "a note keeps nobody waiting");

    // The session does not open, neither the one there was nor a new one: the message went nowhere.
    std::fs::write(h.dir.join("fake/fail-load"), "").unwrap();
    std::fs::write(h.dir.join("fake/new-fail-lead"), "").unwrap();
    tell_lead(&h, &run, "还在吗").await;
    wait_until(&h.runs, &run, "why it did not open", |e| count(e, "lead.failed") == 3).await;
    wait_gone(&h, &run).await;
    // Opened anew by the next one, which brings both.
    tell_lead(&h, &run, "人呢").await;
    wait_until(&h.runs, &run, "the reply", |e| {
        let asked =
            e.iter().rfind(|x| x.kind.as_str() == "session.prompt").map(|x| x.data.as_ref().unwrap().to_string());
        asked.is_some_and(|p| p.contains("还在吗") && p.contains("人呢"))
    })
    .await;
    lead_idle(&h.runs, &run).await;
    assert_eq!((broken(&h, &run).len(), status(&h.runs, &run).as_str()), (3, "delivered"));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Janus restarts in the middle of a turn after the delivery: the person hears of it as of one that broke off,
/// once however often it restarts, and their next message goes on in the session there was. With nobody waiting
/// on the lead, its turn over or stopped by the person, a restart says nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_cut_off_by_a_restart_after_a_delivery_tells_the_person() {
    let mut h = harness("deliver-restart", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let run = delivered_run(&h).await;
    lead_idle(&h.runs, &run).await;
    restarted(&mut h).await;
    assert_eq!(broken(&h, &run), [], "it was idle");
    let session = |e: &[Event]| janus_session::converse::last_lead_session(e);
    let before = session(&events(&h.runs, &run));

    tell_lead(&h, &run, "合并吧 [write half.md] [stay]").await;
    wait_logged(&h, "stays").await;
    for _ in 0..2 {
        restarted(&mut h).await;
        let told = broken(&h, &run);
        assert!(matches!(told.as_slice(), [(said, next)] if said.contains("重启") && next == "person"), "{told:?}");
        assert_eq!((status(&h.runs, &run).as_str(), deliveries(&h, &run)), ("delivered", 1), "it stands");
    }

    tell_lead(&h, &run, "接着做 [write rest.md]").await;
    wait_until(&h.runs, &run, "a second delivery", |e| count(e, "run.delivered") == 2).await;
    assert_eq!(session(&events(&h.runs, &run)), before);
    assert!(h.repo.join("half.md").exists() && h.repo.join("rest.md").exists());
    lead_idle(&h.runs, &run).await;
    restarted(&mut h).await;
    assert_eq!(broken(&h, &run).len(), 1, "that turn got through");

    // Cut off before its session opened: what was said still waits for an answer.
    h.runs.sessions.record_message(&run, Actor::User, "lead", "还在吗").unwrap();
    restarted(&mut h).await;
    assert_eq!(broken(&h, &run).len(), 2);

    // The person stopped the turn themselves.
    tell_lead(&h, &run, "再看看 [stay]").await;
    let stays = || h.calls().lines().filter(|l| *l == "stays").count() == 2;
    assert!(settle(&h.runs, Duration::from_secs(60), stays).await);
    act(&h, &run, json!({ "type": "interrupt", "member": "lead" }));
    wait_until(&h.runs, &run, "the person holds the lead", |e| {
        e.iter().any(|x| x.kind.as_str() == "member.status" && x.text.contains("人工接管中"))
    })
    .await;
    restarted(&mut h).await;
    assert_eq!(broken(&h, &run).len(), 2);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Interrupting the lead after a delivery hands it to the person, in a reopened conversation as in
/// the first session: what the cut-off turn changed is not delivered (and merged) until the person
/// says the turn's work stands as it is.
#[tokio::test(flavor = "multi_thread")]
async fn an_interrupted_turn_after_delivery_waits_for_the_person() {
    let h = harness("deliver-held", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"], "unknown": ["slow"] }));
    let run = delivered_run(&h).await;
    // The lead's agent exits: the next message reopens the run as a conversation.
    kill_lead(&h, &run).await;
    wait_gone(&h, &run).await;
    let body = json!({ "type": "message", "member": "lead", "text": "再检查一遍" });
    assert!(matches!(request_action(&h.runs, &run, &req(body)).await, Ok(janus_session::action::ActionReply::Done)));
    wait_until(&h.runs, &run, "the slow turn", |e| {
        e.iter().any(|x| {
            x.kind.as_str() == "session.prompt" && x.data.as_ref().is_some_and(|d| d["prompt"] == "再检查一遍")
        })
    })
    .await;
    let cwd = h.runs.run(&run).unwrap().hub.workdir.clone();
    std::fs::write(cwd.join("half.md"), "half\n").unwrap();
    act(&h, &run, json!({ "type": "interrupt", "member": "lead" }));
    wait_until(&h.runs, &run, "the person holds the lead", |e| {
        e.iter().any(|x| x.kind.as_str() == "member.status" && x.text.contains("人工接管中"))
    })
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(deliveries(&h, &run), 1, "nothing half done is delivered while the person holds it");
    assert!(!h.repo.join("half.md").exists());
    act(&h, &run, json!({ "type": "finish", "member": "lead" }));
    wait_until(&h.runs, &run, "delivered as it is", |e| {
        e.iter().filter(|x| x.kind.as_str() == "run.delivered").count() == 2
    })
    .await;
    assert!(h.repo.join("half.md").exists(), "the person let the turn's work stand");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A round after delivery in which the lead hands out more work: the subtask finishing while the
/// lead is still in its turn delivers nothing (the last report is not this round's); the round is
/// delivered once, when the lead ends its turn (TA-01).
#[tokio::test(flavor = "multi_thread")]
async fn a_round_after_delivery_is_delivered_when_the_lead_ends_it() {
    let h = harness(
        "deliver-round",
        // A read-only collaborator: the round changes no file, its subtask's result is what is new.
        &[("lead", false), ("m1", false)],
        json!({ "T1": ["ok"], "T2": ["ok"], "unknown": ["hold:round-go"] }),
    );
    let run = delivered_run(&h).await;
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "再做一件事" }));
    wait_until(&h.runs, &run, "the follow-up prompt", |e| {
        e.iter().any(|x| {
            x.kind.as_str() == "session.prompt" && x.data.as_ref().is_some_and(|d| d["prompt"] == "再做一件事")
        })
    })
    .await;
    let (text, err) =
        tool(&h.runs, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("T2", "m1", json!({}))] })).await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "T2", |e| subtask_event(e, "subtask.succeeded", "T2")).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(deliveries(&h, &run), 1, "the lead's round is still going");
    std::fs::write(h.dir.join("fake/round-go"), "").unwrap();
    wait_until(&h.runs, &run, "the round delivered", |e| {
        e.iter().filter(|x| x.kind.as_str() == "run.delivered").count() == 2
    })
    .await;
    wait_status(&h.runs, &run, "delivered").await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(deliveries(&h, &run), 2, "delivered once");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A turn of the lead's that delivers again ends before its delivery shows: what the person asks of
/// it at once does not find the lead still at work. (The turn used to count as going until its
/// last steps ran, after the delivery.)
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_is_over_as_soon_as_its_delivery_shows() {
    let h = harness("deliver-turn-over", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let run = delivered_run(&h).await;
    let r = h.runs.run(&run).unwrap();
    r.hub.driving.idle().await;
    // A turn with a new goal ends: it delivers at once, no driver being left.
    r.hub.st.lock().unwrap().main.set_in_turn(true);
    h.runs.turn_after_delivery(&r, "新的目标完成了", true);
    assert_eq!((status(&h.runs, &run).as_str(), deliveries(&h, &run)), ("delivered", 2));
    assert!(!r.hub.st.lock().unwrap().main.in_turn());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The lead hands out work just as the scheduler is on its way out, past deciding it is done:
/// `ensure_driver` finds that driver still alive and leaves the work to it, so the one ending
/// starts another for it. Before, the work waited for a driver that never came.
#[tokio::test(flavor = "multi_thread")]
async fn work_handed_out_as_the_scheduler_ends_still_starts() {
    let h = harness("deliver-driver-ending", &[("lead", false), ("m1", false)], json!({ "T1": ["ok"], "T2": ["ok"] }));
    let run = delivered_run(&h).await;
    let r = h.runs.run(&run).unwrap();
    r.hub.driving.idle().await;
    // A driver still alive, about to return.
    assert!(r.hub.driving.claim());
    let (text, err) =
        tool(&h.runs, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("T2", "m1", json!({}))] })).await;
    assert!(!err, "{text}");
    assert!(!subtask_event(&events(&h.runs, &run), "attempt.launch_requested", "T2"), "left to the driver alive");
    h.runs.driver_ended(&r, Ok(()));
    wait_until(&h.runs, &run, "T2", |e| subtask_event(e, "subtask.succeeded", "T2")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A collaborator asks during a round after delivery and the lead's agent then exits: nobody is on
/// the board any more, so the question goes to the person instead of waiting forever (TA-02).
#[tokio::test(flavor = "multi_thread")]
async fn a_question_left_by_a_lead_that_exited_mid_round_goes_to_the_person() {
    let h = harness(
        "deliver-round-exit",
        &[("lead", false), ("m1", true)],
        json!({ "T1": ["ok"], "T2": ["ask"], "unknown": ["hold:round-go"] }),
    );
    let run = delivered_run(&h).await;
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "再做一件事" }));
    wait_until(&h.runs, &run, "the follow-up prompt", |e| {
        e.iter().any(|x| {
            x.kind.as_str() == "session.prompt" && x.data.as_ref().is_some_and(|d| d["prompt"] == "再做一件事")
        })
    })
    .await;
    let (text, err) =
        tool(&h.runs, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("T2", "m1", json!({}))] })).await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "T2's question", |e| subtask_event(e, "question.asked", "T2")).await;
    assert!(!subtask_event(&events(&h.runs, &run), "question.escalated", "T2"), "the lead is on the board");
    kill_lead(&h, &run).await;
    wait_until(&h.runs, &run, "the question handed to the person", |e| subtask_event(e, "question.escalated", "T2"))
        .await;
    std::fs::write(h.dir.join("fake/round-go"), "").unwrap();
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The person takes the lead over while the scheduler delivers: the takeover waits for the
/// delivery, and finds the run delivered instead of holding a lead whose run is handed over anyway.
#[tokio::test(flavor = "multi_thread")]
async fn a_delivery_going_on_is_not_overtaken_by_a_takeover() {
    let h = harness("deliver-takeover", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let run = delivered_run(&h).await;
    let r = h.runs.run(&run).unwrap();
    r.hub.driving.idle().await;
    // The scheduler has just decided to deliver.
    assert!(r.hub.driving.claim());
    r.hub.st.lock().unwrap().status = RecordStatus::Running;
    let held = {
        let deciding = r.delivering.lock().unwrap();
        let taking = std::thread::spawn({
            let r = r.clone();
            move || r.held_between_turns()
        });
        std::thread::sleep(Duration::from_millis(200));
        assert!(!taking.is_finished(), "waits for the delivery");
        r.hub.st.lock().unwrap().status = RecordStatus::Delivered;
        drop(deciding);
        taking.join().unwrap()
    };
    assert!(!held && !r.hub.st.lock().unwrap().main.in_turn());
    r.hub.driving.set(false);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Handed back in a later round, the lead hears what came to the board since the last delivery, not
/// what that delivery already brought together.
#[tokio::test(flavor = "multi_thread")]
async fn a_lead_handed_back_hears_nothing_from_before_the_last_delivery() {
    let script = json!({ "T1": ["hold:t1-go"], "T2": ["hold:t2-go"] });
    let h = harness("deliver-handed-back", &[("lead", false), ("m1", true)], script);
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 at work", |e| subtask_event(e, "attempt.started", "T1")).await;
    finish_lead(&h);
    lead_idle(&h.runs, &run).await;
    release(&h, "t1-go", "");
    wait_delivered(&h.runs, &run).await;
    let r = h.runs.run(&run).unwrap();
    r.hub.driving.idle().await;
    let (text, err) =
        tool(&h.runs, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("T2", "m1", json!({}))] })).await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "T2 at work", |e| subtask_event(e, "attempt.started", "T2")).await;
    act(&h, &run, json!({ "type": "takeOver", "member": "lead" }));
    wait_until(&h.runs, &run, "taken over", |e| has(e, "session.taken_over")).await;
    release(&h, "t2-go", "");
    wait_until(&h.runs, &run, "T2 done", |e| subtask_event(e, "subtask.succeeded", "T2")).await;
    act(&h, &run, json!({ "type": "handBack", "member": "lead" }));
    let back = |e: &[Event]| {
        let prompts = data_of(e, "session.prompt").into_iter();
        prompts.filter_map(|d| d["prompt"].as_str().map(str::to_owned)).find(|p| p.starts_with("人工介入结束"))
    };
    wait_until(&h.runs, &run, "the lead going on", |e| back(e).is_some()).await;
    let back = back(&events(&h.runs, &run)).unwrap();
    let board = back.split("[Janus 看板推送]").nth(1).unwrap_or_else(|| panic!("{back}"));
    assert!(board.contains("T2") && !board.contains("T1"), "{board}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The lead's conversation reopened with nothing left to tell it (the message that reopened it was
/// taken back) says it waits, so the run does not show it at work.
#[tokio::test(flavor = "multi_thread")]
async fn a_conversation_reopened_with_nothing_to_say_is_on_record_as_waiting() {
    let h = harness("deliver-reopened", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let run = delivered_run(&h).await;
    let r = h.runs.run(&run).unwrap();
    r.hub.driving.idle().await;
    let conn = r.hub.st.lock().unwrap().sessions[&SessionKey::Lead].conn.clone();
    conn.kill().await;
    assert!(settle(&h.runs, Duration::from_secs(10), || r.hub.st.lock().unwrap().main.sid().is_none()).await);
    h.runs.spawn_conversation(r.clone());
    wait_until(&h.runs, &run, "waiting", |e| data_of(e, "member.status").iter().any(|d| d["note"] == "session_open"))
        .await;
    assert!(!r.hub.st.lock().unwrap().main.in_turn());
    let _ = std::fs::remove_dir_all(&h.dir);
}
