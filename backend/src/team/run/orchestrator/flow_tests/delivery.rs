//! Flow tests of what follows a delivery (docs/domains/20261031-run_lifecycle.md#delivery_conditions):
//! work after acceptance is delivered again, acceptance waits for the lead, and a lead session
//! that ended is reopened by the next message.

use super::*;
use janus_base::lang::Lang;
use janus_session::action::{ActionReply, By, RecordAction, SessionTarget};

async fn delivered(h: &Harness) -> String {
    let run = start(h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    finish_lead(h);
    wait_delivered(&h.app, &run).await;
    run
}

fn deliveries(h: &Harness, run: &str) -> usize {
    events(&h.app, run).iter().filter(|e| e.kind.as_str() == "run.delivered").count()
}

/// After acceptance the person asks the lead for more: the files it writes are delivered again, so
/// a second acceptance brings them back to the person's branch instead of leaving them in the
/// worktree (FL-03). A question that changes nothing leaves the acceptance as it was.
#[tokio::test(flavor = "multi_thread")]
async fn work_after_acceptance_is_delivered_again() {
    let h = harness("deliver-again", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let run = delivered(&h).await;
    act(&h, &run, json!({ "type": "accept" }));
    assert_eq!(status(&h.app, &run), "accepted");

    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "结果是什么？" }));
    // The turn says it ended, so the app knows the delivery stands and the lead waits again.
    wait_until(&h.app, &run, "the turn's end", |e| {
        e.iter().any(|x| x.kind.as_str() == "member.status" && x.text == "这一轮已结束，等待你的消息")
    })
    .await;
    assert_eq!((status(&h.app, &run).as_str(), deliveries(&h, &run)), ("accepted", 1), "a question changes nothing");
    // A note about the delivered T1 (a late stall reminder) does not bring it into the next round.
    let r = h.app.runs.run(&run).unwrap();
    h.app.sessions.emit(
        &r,
        ev(EventKind::SubtaskStalled, Actor::Janus, "T1 可能卡住了").subtask("T1").data(json!({ "idleMs": 61_000 })),
    );

    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "补一份说明 [write extra.md]" }));
    wait_until(&h.app, &run, "a second delivery", |e| {
        e.iter().filter(|x| x.kind.as_str() == "run.delivered").count() == 2
    })
    .await;
    // The new work waits for acceptance.
    wait_status(&h.app, &run, "delivered").await;
    // The second delivery is this round alone: no subtask worked in it, the lead wrote one file.
    // T1 only had a note since the first, so it is not in it.
    let second =
        events(&h.app, &run).into_iter().filter(|e| e.kind.as_str() == "run.delivered").nth(1).unwrap().data.unwrap();
    assert_eq!(second["acceptance"], json!([]), "{second}");
    assert_eq!(second["evidence"], json!([]), "{second}");
    assert_eq!(second["changed"], json!(["extra.md"]), "{second}");
    assert_eq!(second["leadEdits"], json!(["extra.md"]), "{second}");
    act(&h, &run, json!({ "type": "accept" }));
    assert!(h.repo.join("extra.md").exists(), "accepting brings the follow-up's file back");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Acceptance waits while the lead still works on what the person asked after delivery.
#[tokio::test(flavor = "multi_thread")]
async fn acceptance_waits_for_the_lead() {
    let h = harness(
        "deliver-busy",
        &[("lead", false), ("m1", true)],
        json!({ "T1": ["write:t1.md"], "unknown": ["slow"] }),
    );
    let run = delivered(&h).await;
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "再检查一遍" }));
    wait_until(&h.app, &run, "the follow-up prompt", |e| {
        e.iter()
            .any(|x| x.kind.as_str() == "session.prompt" && x.data.as_ref().is_some_and(|d| d["channel"] == "followup"))
    })
    .await;
    let r = h.app.runs.run(&run).unwrap();
    let refused = h.app.runs.action(&r, &action_of(json!({ "type": "accept" }))).unwrap_err();
    assert!(format!("{refused:#}").contains("负责人还在处理"), "{refused:#}");
    assert_eq!(status(&h.app, &run), "delivered");
    // The result is on the branch already: stopping would only end the conversation, so it is refused.
    let refused = h.app.runs.action(&r, &action_of(json!({ "type": "cancel" }))).unwrap_err();
    assert!(format!("{refused:#}").contains("已经放进你的分支"), "{refused:#}");
    assert_eq!(status(&h.app, &run), "delivered");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The lead's agent exits after delivery: the run leaves memory, and the next message reopens the
/// conversation and reaches the lead once (FL-21).
#[tokio::test(flavor = "multi_thread")]
async fn a_lead_that_exited_after_delivery_is_reopened_by_the_next_message() {
    let h = harness("deliver-exit", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let run = delivered(&h).await;
    let conn = h
        .app
        .runs
        .run(&run)
        .unwrap()
        .hub
        .st
        .lock()
        .unwrap()
        .sessions
        .get(&SessionKey::Lead)
        .map(|s| s.conn.clone())
        .unwrap();
    conn.kill().await;
    for _ in 0..100 {
        if h.app.runs.run(&run).is_none() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(h.app.runs.run(&run).is_none(), "nothing listens in the run any more");
    let body = json!({ "type": "message", "member": "lead", "text": "还在吗？" });
    assert!(matches!(h.app.request_action(&run, &req(body)).await, Ok(ActionReply::Done)));
    wait_until(&h.app, &run, "the message in a reopened session", |e| {
        e.iter().any(|x| {
            x.kind.as_str() == "session.prompt"
                && x.data.as_ref().is_some_and(|d| d["prompt"].as_str().is_some_and(|t| t.contains("还在吗")))
        })
    })
    .await;
    let prompts = events(&h.app, &run)
        .iter()
        .filter(|x| {
            x.kind.as_str() == "session.prompt"
                && x.data.as_ref().is_some_and(|d| d["prompt"].as_str().is_some_and(|t| t.contains("还在吗")))
        })
        .count();
    assert_eq!(prompts, 1, "delivered once");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A run delivered before the service restarted is accepted from its stored record: acceptance
/// needs no agent, so no session is reopened, and the app offers it as it does for a live run.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_delivered_before_a_restart_is_accepted() {
    let h = harness("deliver-restart", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let run = delivered(&h).await;
    // Only the stored run is left, as after a restart.
    let old = h.app.runs.registry.remove(&run).unwrap();
    let conns: Vec<Arc<AcpConn>> = old.hub.st.lock().unwrap().sessions.drain().map(|(_, s)| s.conn).collect();
    for c in conns {
        c.kill().await;
    }
    let loads = || {
        std::fs::read_to_string(h.dir.join("fake/calls.log"))
            .unwrap()
            .lines()
            .filter(|l| l.starts_with("load "))
            .count()
    };
    let before = loads();
    assert!(matches!(h.app.request_action(&run, &req(json!({ "type": "accept" }))).await, Ok(ActionReply::Done)));
    assert_eq!(status(&h.app, &run), "accepted");
    assert!(has(&events(&h.app, &run), "run.accepted"));
    assert!(h.app.runs.run(&run).is_none() && loads() == before, "accepting opened no session");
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
    let run = delivered(&h).await;
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "补一份说明 [write extra.md]" }));
    wait_until(&h.app, &run, "a second delivery", |e| {
        e.iter().filter(|x| x.kind.as_str() == "run.delivered").count() == 2
    })
    .await;
    let second =
        events(&h.app, &run).into_iter().filter(|e| e.kind.as_str() == "run.delivered").nth(1).unwrap().data.unwrap();
    assert_eq!(second["leadEdits"], json!(["extra.md"]), "{second}");
    assert_eq!(second["changed"], json!(["extra.md"]), "{second}");
    assert_eq!(second["merge"]["state"], "in_place", "{second}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Interrupting the lead after a delivery hands it to the person, in a reopened conversation as in
/// the first session: what the cut-off turn changed is not delivered (and merged) until the person
/// says the turn's work stands as it is.
#[tokio::test(flavor = "multi_thread")]
async fn an_interrupted_turn_after_delivery_waits_for_the_person() {
    let h = harness("deliver-held", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"], "unknown": ["slow"] }));
    let run = delivered(&h).await;
    // The lead's agent exits: the next message reopens the run as a conversation.
    let conn = h
        .app
        .runs
        .run(&run)
        .unwrap()
        .hub
        .st
        .lock()
        .unwrap()
        .sessions
        .get(&SessionKey::Lead)
        .map(|s| s.conn.clone())
        .unwrap();
    conn.kill().await;
    for _ in 0..100 {
        if h.app.runs.run(&run).is_none() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let body = json!({ "type": "message", "member": "lead", "text": "再检查一遍" });
    assert!(matches!(h.app.request_action(&run, &req(body)).await, Ok(ActionReply::Done)));
    wait_until(&h.app, &run, "the slow turn", |e| {
        e.iter().any(|x| {
            x.kind.as_str() == "session.prompt" && x.data.as_ref().is_some_and(|d| d["prompt"] == "再检查一遍")
        })
    })
    .await;
    let cwd = h.app.runs.run(&run).unwrap().hub.workdir.clone();
    std::fs::write(cwd.join("half.md"), "half\n").unwrap();
    act(&h, &run, json!({ "type": "interrupt", "member": "lead" }));
    wait_until(&h.app, &run, "the person holds the lead", |e| {
        e.iter().any(|x| x.kind.as_str() == "member.status" && x.text.contains("人工接管中"))
    })
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(deliveries(&h, &run), 1, "nothing half done is delivered while the person holds it");
    assert!(!h.repo.join("half.md").exists());
    act(&h, &run, json!({ "type": "finish", "member": "lead" }));
    wait_until(&h.app, &run, "delivered as it is", |e| {
        e.iter().filter(|x| x.kind.as_str() == "run.delivered").count() == 2
    })
    .await;
    assert!(h.repo.join("half.md").exists(), "the person let the turn's work stand");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A question the lead handed the person and went on without stays open after delivery: the
/// delivery lists it, and the answer reaches the lead as a message that opens a turn. It waits
/// across a restart too, while a collaborator's question a restart left open is withdrawn.
#[tokio::test(flavor = "multi_thread")]
async fn questions_left_at_delivery_wait_for_the_person() {
    let h = harness("deliver-questions", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    let (text, err) =
        tool(&h.app, &run, "lead", "ask_user", json!({ "question": "「1」指什么？", "why": "只有你知道" })).await;
    assert!(!err, "{text}");
    let key = |e: &Event| e.data.as_ref().and_then(|d| d["key"].as_str().map(str::to_owned));
    let asked = events(&h.app, &run).iter().find(|e| e.kind.as_str() == "question.escalated").and_then(key).unwrap();
    wait_until(&h.app, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let settled = |e: &[Event], k: &str| {
        e.iter().any(|x| {
            matches!(x.kind.as_str(), "decision.withdrawn" | "question.answered") && key(x).as_deref() == Some(k)
        })
    };
    let evs = events(&h.app, &run);
    assert!(!settled(&evs, &asked), "it waits for the person");
    let delivered = evs.iter().find(|e| e.kind.as_str() == "run.delivered").unwrap();
    assert_eq!(delivered.data.as_ref().unwrap()["decisions"], json!(["「1」指什么？"]));

    act(&h, &run, json!({ "type": "answer", "key": asked, "subtask": "", "answer": "第一版" }));
    let told = |e: &[Event]| {
        e.iter().any(|x| {
            x.kind.as_str() == "user.message"
                && x.actor == "janus"
                && x.text.contains("「1」指什么？")
                && x.text.contains("第一版")
        })
    };
    wait_until(&h.app, &run, "the answer sent to the lead", told).await;
    let answered = events(&h.app, &run).into_iter().find(|e| e.kind.as_str() == "question.answered").unwrap();
    assert_eq!(answered.data.as_ref().unwrap()["asMessage"], true, "the board leaves it out");
    wait_until(&h.app, &run, "the lead's turn on it", |e| {
        e.iter().any(|x| x.kind.as_str() == "member.status" && x.text == "这一轮已结束，等待你的消息")
    })
    .await;

    // Cards the log still has open when the service stops: the lead's question waits on, a
    // collaborator's has nobody waiting for it any more.
    let (text, err) = tool(&h.app, &run, "lead", "ask_user", json!({ "question": "发布吗？", "why": "不可逆" })).await;
    assert!(!err, "{text}");
    let left =
        events(&h.app, &run).iter().rev().find(|e| e.kind.as_str() == "question.escalated").and_then(key).unwrap();
    h.app
        .sessions
        .record(
            &run,
            ev(EventKind::QuestionEscalated, Actor::Janus, "负责人已经结束，协作者的提问转交给你")
                .subtask("T1")
                .data(json!({ "key": "q-member" })),
        )
        .unwrap();
    stop(&h.app).await;
    let restarted = served_app(&h.dir, |_| {});
    restarted.runs.recover().unwrap();
    let evs = events(&restarted, &run);
    assert!(settled(&evs, "q-member") && !settled(&evs, &left));
    let body = json!({ "type": "answer", "key": "q-member", "subtask": "T1", "answer": "测试" });
    // The person is told it was withdrawn, and nothing is answered.
    assert!(matches!(
        restarted.request_action(&run, &req(body)).await,
        Ok(ActionReply::Settled(janus_session::action::Settled::Withdrawn))
    ));
    // The service no longer holds the run, and the lead's question can still be answered there.
    let view = restarted.record_view(&run, None, Lang::Zh, janus_view::Layout::default()).unwrap().unwrap();
    assert!(!view.live);
    let card = view.cards.iter().find(|c| c.key == left).expect("the lead's question's card");
    assert!(card.answerable, "answering it reopens the run");
    let body = json!({ "type": "answer", "key": left, "subtask": "", "answer": "发" });
    assert!(matches!(restarted.request_action(&run, &req(body)).await, Ok(ActionReply::Done)));
    wait_until(&restarted, &run, "the reopened lead's turn on the answer", |e| {
        let told = e
            .iter()
            .position(|x| x.kind.as_str() == "user.message" && x.actor == "janus" && x.text.contains("发布吗？"));
        told.is_some_and(|i| {
            e[i..].iter().any(|x| x.kind.as_str() == "member.status" && x.text == "这一轮已结束，等待你的消息")
        })
    })
    .await;

    // Accepting takes the result as it is: a question still left is withdrawn, not in the way.
    let (text, err) =
        tool(&restarted, &run, "lead", "ask_user", json!({ "question": "改名吗？", "why": "只有你知道" })).await;
    assert!(!err, "{text}");
    let third =
        events(&restarted, &run).iter().rev().find(|e| e.kind.as_str() == "question.escalated").and_then(key).unwrap();
    assert!(matches!(restarted.request_action(&run, &req(json!({ "type": "accept" }))).await, Ok(ActionReply::Done)));
    assert!(settled(&events(&restarted, &run), &third));
    let live = restarted.runs.run(&run).expect("accepted while live");
    assert!(!live.hub.st.lock().unwrap().pending.contains_key(&third), "its card is gone");
    stop(&restarted).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Accepting a delivery the service no longer holds settles the lead's questions left with it too.
#[tokio::test(flavor = "multi_thread")]
async fn accepting_a_stored_delivery_withdraws_its_questions() {
    let h = harness("accept-questions", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    let (text, err) = tool(&h.app, &run, "lead", "ask_user", json!({ "question": "发布吗？", "why": "不可逆" })).await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    stop(&h.app).await;
    let restarted = served_app(&h.dir, |_| {});
    restarted.runs.recover().unwrap();
    assert!(restarted.runs.run(&run).is_none(), "a delivered run comes back only when something needs it");
    assert!(matches!(restarted.request_action(&run, &req(json!({ "type": "accept" }))).await, Ok(ActionReply::Done)));
    let evs = events(&restarted, &run);
    let asked = evs.iter().find(|e| e.kind.as_str() == "question.escalated").unwrap();
    let withdrawn = evs.iter().find(|e| e.kind.as_str() == "decision.withdrawn").unwrap();
    assert_eq!(withdrawn.data.as_ref().unwrap()["key"], asked.data.as_ref().unwrap()["key"]);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The round's last subtask was cancelled by the lead and left no reply: the delivery still carries
/// the newest reply of the round instead of no deliverable at all.
#[tokio::test(flavor = "multi_thread")]
async fn a_cancelled_last_subtask_leaves_the_newest_reply_delivered() {
    let h = harness(
        "deliver-cancelled",
        &[("lead", false), ("m1", false), ("m2", false)],
        json!({ "T1": ["ok"], "T2": ["hold:go"] }),
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m2", json!({ "deps": ["T1"] }))])).await;
    wait_until(&h.app, &run, "T2 started", |e| subtask_event(e, "attempt.started", "T2")).await;
    let (cancelled, err) =
        tool(&h.app, &run, "lead", "cancel", json!({ "subtasks": ["T2"], "reason": "换个做法" })).await;
    assert!(!err, "{cancelled}");
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let evs = events(&h.app, &run);
    let d = evs.iter().find(|e| e.kind.as_str() == "run.delivered").unwrap().data.clone().unwrap();
    let names: Vec<&str> = d["deliverables"].as_array().unwrap().iter().filter_map(|a| a["name"].as_str()).collect();
    assert!(names.iter().any(|n| n.starts_with("T1-") && n.ends_with("-report.md")), "{names:?}");
    std::fs::write(h.dir.join("fake/go"), "").unwrap();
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
    let run = delivered(&h).await;
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "再做一件事" }));
    wait_until(&h.app, &run, "the follow-up prompt", |e| {
        e.iter().any(|x| {
            x.kind.as_str() == "session.prompt" && x.data.as_ref().is_some_and(|d| d["prompt"] == "再做一件事")
        })
    })
    .await;
    let (text, err) =
        tool(&h.app, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("T2", "m1", json!({}))] })).await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "T2", |e| subtask_event(e, "subtask.succeeded", "T2")).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(deliveries(&h, &run), 1, "the lead's round is still going");
    std::fs::write(h.dir.join("fake/round-go"), "").unwrap();
    wait_until(&h.app, &run, "the round delivered", |e| {
        e.iter().filter(|x| x.kind.as_str() == "run.delivered").count() == 2
    })
    .await;
    wait_status(&h.app, &run, "delivered").await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(deliveries(&h, &run), 2, "delivered once");
    let second =
        events(&h.app, &run).into_iter().filter(|e| e.kind.as_str() == "run.delivered").nth(1).unwrap().data.unwrap();
    let subtasks: Vec<&str> =
        second["acceptance"].as_array().unwrap().iter().filter_map(|a| a["subtask"].as_str()).collect();
    assert_eq!(subtasks, ["T2"], "{second}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A turn of the lead's that delivers again ends before its delivery shows: the person accepting it
/// at once is not told the lead is still at work. (The turn used to count as going until its last
/// steps ran, after the delivery.)
#[tokio::test(flavor = "multi_thread")]
async fn a_delivery_from_a_turn_is_accepted_as_soon_as_it_shows() {
    let h = harness("deliver-turn-over", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let run = delivered(&h).await;
    let r = h.app.runs.run(&run).unwrap();
    r.hub.driving.idle().await;
    // A turn with a new goal ends: it delivers at once, no driver being left.
    r.hub.st.lock().unwrap().main.set_in_turn(true);
    h.app.runs.turn_after_delivery(&r, "新的目标完成了", true);
    assert_eq!((status(&h.app, &run).as_str(), deliveries(&h, &run)), ("delivered", 2));
    act(&h, &run, json!({ "type": "accept" }));
    assert_eq!(status(&h.app, &run), "accepted");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The lead hands out work just as the scheduler is on its way out, past deciding it is done:
/// `ensure_driver` finds that driver still alive and leaves the work to it, so the one ending
/// starts another for it. Before, the work waited for a driver that never came.
#[tokio::test(flavor = "multi_thread")]
async fn work_handed_out_as_the_scheduler_ends_still_starts() {
    let h = harness("deliver-driver-ending", &[("lead", false), ("m1", false)], json!({ "T1": ["ok"], "T2": ["ok"] }));
    let run = delivered(&h).await;
    let r = h.app.runs.run(&run).unwrap();
    r.hub.driving.idle().await;
    // A driver still alive, about to return.
    assert!(r.hub.driving.claim());
    let (text, err) =
        tool(&h.app, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("T2", "m1", json!({}))] })).await;
    assert!(!err, "{text}");
    assert!(!subtask_event(&events(&h.app, &run), "attempt.launch_requested", "T2"), "left to the driver alive");
    h.app.runs.driver_ended(&r, Ok(()));
    wait_until(&h.app, &run, "T2", |e| subtask_event(e, "subtask.succeeded", "T2")).await;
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
    let run = delivered(&h).await;
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "再做一件事" }));
    wait_until(&h.app, &run, "the follow-up prompt", |e| {
        e.iter().any(|x| {
            x.kind.as_str() == "session.prompt" && x.data.as_ref().is_some_and(|d| d["prompt"] == "再做一件事")
        })
    })
    .await;
    let (text, err) =
        tool(&h.app, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("T2", "m1", json!({}))] })).await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "T2's question", |e| subtask_event(e, "question.asked", "T2")).await;
    assert!(!subtask_event(&events(&h.app, &run), "question.escalated", "T2"), "the lead is on the board");
    let conn = h
        .app
        .runs
        .run(&run)
        .unwrap()
        .hub
        .st
        .lock()
        .unwrap()
        .sessions
        .get(&SessionKey::Lead)
        .map(|s| s.conn.clone())
        .unwrap();
    conn.kill().await;
    wait_until(&h.app, &run, "the question handed to the person", |e| subtask_event(e, "question.escalated", "T2"))
        .await;
    std::fs::write(h.dir.join("fake/round-go"), "").unwrap();
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The lead's agent exits after delivery while a round's subtask still runs: the run stays in
/// memory until the scheduler is done with it, then leaves, and the global stream tells of it then,
/// so the clients read it as no longer live.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_leaves_once_its_scheduler_is_done_is_told_again() {
    let h = harness(
        "deliver-left",
        &[("lead", false), ("m1", true)],
        json!({ "T1": ["ok"], "T2": ["hold:t2-go"], "unknown": ["hold:round-go"] }),
    );
    let run = delivered(&h).await;
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "再做一件事" }));
    wait_until(&h.app, &run, "the follow-up prompt", |e| {
        e.iter().any(|x| {
            x.kind.as_str() == "session.prompt" && x.data.as_ref().is_some_and(|d| d["prompt"] == "再做一件事")
        })
    })
    .await;
    let (text, err) =
        tool(&h.app, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("T2", "m1", json!({}))] })).await;
    assert!(!err, "{text}");
    wait_logged(&h, "T2 hold:t2-go").await;
    let mut notices = Notices::new(&h.app);
    let r = h.app.runs.run(&run).unwrap();
    let conn = r.hub.st.lock().unwrap().sessions.get(&SessionKey::Lead).map(|s| s.conn.clone()).unwrap();
    conn.kill().await;
    wait_until(&h.app, &run, "the lead's session over", |e| has(e, "lead.failed")).await;
    assert!(h.app.runs.run(&run).is_some() && r.hub.driving.active(), "it stays while T2 runs");
    assert_eq!(notices.of(&run), 0);
    std::fs::write(h.dir.join("fake/t2-go"), "").unwrap();
    // The round is delivered as T2 ends, while the run is still in memory; it leaves once the
    // scheduler is done, and is told of again then.
    told(&h.app, &mut notices, &run, 2, "the run out of memory").await;
    assert_eq!(status(&h.app, &run), "delivered");
    assert!(h.app.runs.run(&run).is_none(), "told once it left");
    let view = h.app.record_view(&run, None, janus_base::lang::Lang::Zh, Default::default()).unwrap().unwrap();
    assert!(!serde_json::to_value(view).unwrap()["live"].as_bool().unwrap_or(true), "read as no longer live");
    std::fs::write(h.dir.join("fake/round-go"), "").unwrap();
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Four decisions the lead hands the person one after another, each going on without the answer
/// (issue #31): the inbox, the run's count and the team's count drop with each answer, the last two
/// answered after delivery.
#[tokio::test(flavor = "multi_thread")]
async fn each_answered_decision_leaves_the_inbox() {
    let h = harness("deliver-four-questions", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    for i in 1..=4 {
        let q = json!({ "question": format!("Q{i}/5：选哪个？"), "why": "只有你能定", "options": ["A", "B"], "recommend": "A" });
        let (text, err) = tool(&h.app, &run, "lead", "ask_user", q).await;
        assert!(!err, "{text}");
    }
    let keys: Vec<String> = events(&h.app, &run)
        .iter()
        .filter(|e| e.kind.as_str() == "question.escalated")
        .map(|e| e.data.as_ref().unwrap()["key"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(keys.len(), 4);
    let counts = |h: &Harness| {
        let inbox = serde_json::to_value(h.app.inbox(Lang::Zh, now_ms()).unwrap()).unwrap();
        let mine: Vec<&Value> =
            inbox["pending"].as_array().unwrap().iter().filter(|e| e["run"] == run.as_str()).collect();
        let asks = mine.iter().filter(|e| e["kind"] == "question").count();
        let others = (mine.len() - asks) as u64;
        let less = |n: u64| n - others;
        (
            asks,
            less(inbox["byRun"][&run]["count"].as_u64().unwrap_or(0)),
            less(inbox["teamCounts"]["ws"].as_u64().unwrap_or(0)),
        )
    };
    assert_eq!(counts(&h), (4, 4, 4));
    for (i, key) in keys[..2].iter().enumerate() {
        act(&h, &run, json!({ "type": "answer", "key": key, "subtask": "", "answer": "A" }));
        let left = 3 - i as u64;
        assert_eq!(counts(&h), (left as usize, left, left), "after answering {}", i + 1);
    }
    wait_until(&h.app, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    assert_eq!(counts(&h).0, 2, "two left at delivery");
    for (i, key) in keys[2..].iter().enumerate() {
        act(&h, &run, json!({ "type": "answer", "key": key, "subtask": "", "answer": "A" }));
        let left = 1 - i as u64;
        assert_eq!(counts(&h), (left as usize, left, left), "after answering {} after delivery", i + 3);
    }
    // Asked again in the conversation after delivery, and answered there.
    for i in 1..=2 {
        let q = json!({ "question": format!("再问 {i}：选哪个？"), "why": "只有你能定", "options": ["A", "B"], "recommend": "A" });
        let (text, err) = tool(&h.app, &run, "lead", "ask_user", q).await;
        assert!(!err, "{text}");
    }
    let later: Vec<String> = events(&h.app, &run)
        .iter()
        .filter(|e| e.kind.as_str() == "question.escalated")
        .map(|e| e.data.as_ref().unwrap()["key"].as_str().unwrap().to_string())
        .skip(4)
        .collect();
    assert_eq!(counts(&h), (2, 2, 2));
    for key in &later {
        act(&h, &run, json!({ "type": "answer", "key": key, "subtask": "", "answer": "B" }));
    }
    assert_eq!(counts(&h), (0, 0, 0), "asked after delivery, answered");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The lead's decisions wait across a restart: answered the way the app answers them, each leaves
/// the inbox, before and after delivery.
#[tokio::test(flavor = "multi_thread")]
async fn decisions_answered_after_a_restart_leave_the_inbox() {
    let h = harness("deliver-questions-restart", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    for i in 1..=4 {
        let q = json!({ "question": format!("Q{i}/5：选哪个？"), "why": "只有你能定", "options": ["A", "B"], "recommend": "A" });
        let (text, err) = tool(&h.app, &run, "lead", "ask_user", q).await;
        assert!(!err, "{text}");
    }
    let keys: Vec<String> = events(&h.app, &run)
        .iter()
        .filter(|e| e.kind.as_str() == "question.escalated")
        .map(|e| e.data.as_ref().unwrap()["key"].as_str().unwrap().to_string())
        .collect();
    wait_until(&h.app, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let asks = |app: &App| {
        let inbox = serde_json::to_value(app.inbox(Lang::Zh, now_ms()).unwrap()).unwrap();
        inbox["pending"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["run"] == run.as_str() && e["kind"] == "question")
            .count()
    };
    assert_eq!(asks(&h.app), 4);
    stop(&h.app).await;
    let app = served_app(&h.dir, |_| {});
    app.runs.recover().unwrap();
    assert_eq!(asks(&app), 4, "they wait across the restart");
    for (i, key) in keys.iter().enumerate() {
        let body = json!({ "type": "answer", "key": key, "subtask": "", "answer": "A", "commandId": format!("c{i}") });
        let reply = app.request_action(&run, &req(body)).await;
        assert!(reply.is_ok(), "answer {}: {:?}", i + 1, reply.err());
        assert_eq!(asks(&app), 3 - i, "after answering {}", i + 1);
    }
    stop(&app).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The lead's questions on the person's inbox, and in the run's and the team's counts, less
/// everything else waiting there.
fn lead_asks(app: &App, run: &str) -> (usize, u64, u64) {
    let inbox = serde_json::to_value(app.inbox(Lang::Zh, now_ms()).unwrap()).unwrap();
    let mine: Vec<&Value> = inbox["pending"].as_array().unwrap().iter().filter(|e| e["run"] == run).collect();
    let asks = mine.iter().filter(|e| e["kind"] == "question").count();
    let others = (mine.len() - asks) as u64;
    let less = |n: u64| n - others;
    (
        asks,
        less(inbox["byRun"][run]["count"].as_u64().unwrap_or(0)),
        less(inbox["teamCounts"]["ws"].as_u64().unwrap_or(0)),
    )
}

/// The lead hands the person questions with `ask_user`.
async fn hand_questions(app: &Arc<App>, run: &str, n: usize) {
    for i in 1..=n {
        let q = json!({ "question": format!("Q{i}/5：选哪个？"), "why": "只有你能定", "options": ["A", "B"], "recommend": "A" });
        let (text, err) = tool(app, run, "lead", "ask_user", q).await;
        assert!(!err, "{text}");
    }
}

/// The lead's next turn after the person's message `said`: its prompt.
async fn followup_prompt(app: &App, run: &str, said: &str) -> String {
    let is = |e: &Event| {
        e.kind.as_str() == "session.prompt"
            && e.data
                .as_ref()
                .is_some_and(|d| d["channel"] == "followup" && d["prompt"].as_str().is_some_and(|t| t.contains(said)))
    };
    wait_until(app, run, "the lead's turn on the message", |evs| evs.iter().any(is)).await;
    let evs = events(app, run);
    let e = evs.iter().find(|e| is(e)).unwrap();
    e.data.as_ref().unwrap()["prompt"].as_str().unwrap().to_string()
}

fn withdrawn(app: &App, run: &str) -> Vec<Event> {
    events(app, run).into_iter().filter(|e| e.kind.as_str() == "decision.withdrawn").collect()
}

/// The keys of the questions the lead handed the person, oldest first.
fn lead_question_keys(app: &App, run: &str) -> Vec<String> {
    events(app, run)
        .iter()
        .filter(|e| e.kind.as_str() == "question.escalated")
        .map(|e| e.data.as_ref().unwrap()["key"].as_str().unwrap().to_string())
        .collect()
}

/// Issue #31: the person answers some of the lead's questions in its conversation ("Q1 和 Q2 都按
/// A") instead of on the cards. The message withdraws nothing itself: the lead reads it with the
/// questions still open and their keys, and withdraws those it answers with `settle_questions`,
/// after the message; the rest stay on the inbox, not asked again. The conversation says why in
/// the reader's language.
#[tokio::test(flavor = "multi_thread")]
async fn the_lead_settles_the_questions_a_reply_answers() {
    let h = harness("deliver-questions-replied", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    hand_questions(&h.app, &run, 4).await;
    let keys = lead_question_keys(&h.app, &run);
    wait_until(&h.app, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    assert_eq!(lead_asks(&h.app, &run), (4, 4, 4));

    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "Q1 和 Q2 都按 A" }));
    assert_eq!(lead_asks(&h.app, &run), (4, 4, 4), "a message withdraws nothing by itself");
    assert!(withdrawn(&h.app, &run).is_empty());
    let prompt = followup_prompt(&h.app, &run, "Q1 和 Q2 都按 A").await;
    for (i, key) in keys.iter().enumerate() {
        assert!(
            prompt.contains(&format!("{key}：Q{}/5：选哪个？", i + 1)),
            "the lead reads each open question: {prompt}"
        );
    }
    assert!(prompt.contains("settle_questions"), "{prompt}");
    assert!(prompt.find("都按 A") < prompt.find(keys[0].as_str()), "after the person's words: {prompt}");
    let shown = events(&h.app, &run).into_iter().find(|e| e.kind.as_str() == "user.message").unwrap();
    let d = shown.data.as_ref().unwrap();
    assert_eq!(d["text"], "Q1 和 Q2 都按 A", "the conversation shows the message as written");
    assert_eq!(d["questions"], json!(keys), "the message keeps which questions it carried");

    let (text, err) = tool(&h.app, &run, "lead", "settle_questions", json!({ "keys": [keys[0], keys[1]] })).await;
    assert!(!err, "{text}");
    assert_eq!(lead_asks(&h.app, &run), (2, 2, 2), "the two it answered leave; the others stay");
    let gone = withdrawn(&h.app, &run);
    let gone_keys: Vec<&str> = gone.iter().map(|e| e.data.as_ref().unwrap()["key"].as_str().unwrap()).collect();
    assert_eq!(gone_keys, [keys[0].as_str(), keys[1].as_str()]);
    assert!(gone.iter().all(|e| e.data.as_ref().unwrap()["reason"] == "replied" && e.actor == "lead"));
    assert!(gone.iter().all(|e| e.seq > shown.seq), "withdrawn after the message, never before it");
    assert_eq!(
        janus_model::record::said::said(&gone[0], Lang::En),
        "You replied to the lead in the conversation, so this question no longer waits for you"
    );
    // A key that is no longer open withdraws nothing; with one that is, only that one goes.
    let (text, err) = tool(&h.app, &run, "lead", "settle_questions", json!({ "keys": [keys[0], "q-nope"] })).await;
    assert!(err && text.contains(keys[0].as_str()) && text.contains("q-nope"), "{text}");
    let (text, err) = tool(&h.app, &run, "lead", "settle_questions", json!({ "keys": [keys[2], keys[0]] })).await;
    assert!(!err && text.contains(keys[0].as_str()), "{text}");
    assert_eq!(lead_asks(&h.app, &run), (1, 1, 1));
    assert_eq!(withdrawn(&h.app, &run).len(), 3);
    // The last one is still answered on its card.
    act(&h, &run, json!({ "type": "answer", "key": keys[3], "subtask": "", "answer": "B" }));
    assert_eq!(lead_asks(&h.app, &run), (0, 0, 0));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// After a restart the lead's questions wait again; a message to the lead reopens the run and
/// carries them, and the lead settles them as it does in a live one.
#[tokio::test(flavor = "multi_thread")]
async fn questions_replied_to_after_a_restart_are_settled_by_the_lead() {
    let h = harness("deliver-questions-replied-restart", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    hand_questions(&h.app, &run, 2).await;
    let keys = lead_question_keys(&h.app, &run);
    wait_until(&h.app, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    stop(&h.app).await;
    let app = served_app(&h.dir, |_| {});
    app.runs.recover().unwrap();
    assert_eq!(lead_asks(&app, &run).0, 2, "they wait across the restart");
    let body = json!({ "type": "message", "member": "lead", "text": "两个都选 B", "commandId": "c1" });
    let reply = app.request_action(&run, &req(body)).await;
    assert!(reply.is_ok(), "{:?}", reply.err());
    assert_eq!(lead_asks(&app, &run).0, 2);
    let prompt = followup_prompt(&app, &run, "两个都选 B").await;
    assert!(keys.iter().all(|k| prompt.contains(k.as_str())), "{prompt}");
    let (text, err) = tool(&app, &run, "lead", "settle_questions", json!({ "keys": keys })).await;
    assert!(!err, "{text}");
    assert_eq!(lead_asks(&app, &run), (0, 0, 0));
    stop(&app).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What carries the lead's questions and who may withdraw them: only the person's own words to the
/// lead carry them. A message with none open carries nothing; a message to a collaborator's
/// session, a slash command or the comments on a page the lead published carry none; chatting
/// withdraws nothing. A collaborator has no `settle_questions`, and the lead's withdraws only its
/// own questions, not a collaborator's request.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_lead_settles_its_own_questions() {
    let h =
        harness("deliver-questions-not-replied", &[("lead", false), ("m1", false)], json!({ "T1": ["permission"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "permission request", |e| has(e, "approval.requested")).await;
    let approval = events(&h.app, &run)
        .iter()
        .find(|e| e.kind.as_str() == "approval.requested")
        .and_then(|e| e.data.as_ref()?["key"].as_str().map(str::to_owned))
        .unwrap();
    let approvals = |app: &App| {
        let inbox = serde_json::to_value(app.inbox(Lang::Zh, now_ms()).unwrap()).unwrap();
        inbox["pending"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["run"] == run.as_str() && e["kind"] == "approval")
            .count()
    };
    assert_eq!(approvals(&h.app), 1);
    let carried = |app: &App| -> Vec<Value> {
        events(app, &run)
            .into_iter()
            .filter(|e| e.kind.as_str() == "user.message")
            .map(|e| e.data.unwrap()["questions"].clone())
            .collect()
    };
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "先看看" }));
    assert_eq!(carried(&h.app), [Value::Null], "nothing of the lead's was open");

    hand_questions(&h.app, &run, 1).await;
    act(&h, &run, json!({ "type": "message", "subtask": "T1", "text": "等一下" }));
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "/status" }));
    let page = RecordAction::Message {
        text: "页面上的评论".into(),
        images: vec![],
        to: SessionTarget { member: "lead".into(), subtask: String::new() },
        by: By::Page,
    };
    h.app.runs.action(&h.app.runs.run(&run).unwrap(), &page).unwrap();
    assert!(carried(&h.app).iter().all(Value::is_null), "none of these is the person's reply to the lead");
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "进度怎样？" }));
    assert_eq!(carried(&h.app).last().unwrap().as_array().map(Vec::len), Some(1), "a chat carries the open one");
    assert_eq!(lead_asks(&h.app, &run).0, 1, "and withdraws nothing");
    assert!(withdrawn(&h.app, &run).is_empty());

    let question = lead_question_keys(&h.app, &run).pop().unwrap();
    let (text, err) = tool(&h.app, &run, "T1", "settle_questions", json!({ "keys": [question] })).await;
    assert!(err && text.contains("settle_questions"), "a collaborator has no such tool: {text}");
    let (text, err) = tool(&h.app, &run, "lead", "settle_questions", json!({ "keys": [approval] })).await;
    assert!(err && text.contains(approval.as_str()), "{text}");
    assert_eq!((lead_asks(&h.app, &run).0, approvals(&h.app)), (1, 1), "neither is withdrawn");
    assert!(withdrawn(&h.app, &run).is_empty());
    h.app.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}
