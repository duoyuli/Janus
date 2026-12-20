//! Messages from the person and the lead: shown, routed and delivered, after delivery and
//! acceptance too, into a long turn without waiting for it, and with pasted images.

use super::*;
use janus_kernel::records::RecordsDb;
use janus_session::SendTo;
use janus_session::action::ActionReply;

/// A message shows the moment it is sent (`pending`), then says how it went in: queued while
/// the agent waits on a request, delivered by id when the turn ends; a note for an agent with
/// no session goes in with its next one.
#[tokio::test(flavor = "multi_thread")]
async fn messages_are_shown_then_routed_and_delivered() {
    let h = harness("messages", &[("lead", false), ("m1", false)], json!({ "T1": ["permission", "ok"], "T2": ["ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "permission request", |e| has(e, "approval.requested")).await;
    act(&h, &run, json!({ "type": "message", "member": "m1", "text": "顺便看看 README" }));
    let evs = events(&h.app, &run);
    let sent = evs.iter().find(|e| e.kind.as_str() == "user.message").expect("recorded at once");
    let d = sent.data.as_ref().unwrap();
    assert_eq!(
        (d["delivery"].as_str(), sent.to.as_deref(), sent.subtask.as_deref()),
        (Some("pending"), Some("m1"), None)
    );
    let id = d["id"].as_str().unwrap().to_string();
    let routed = |evs: &[Event], how: &str| {
        evs.iter().any(|e| {
            e.kind.as_str() == "message.routed"
                && e.data.as_ref().is_some_and(|d| d["id"] == id.as_str() && d["delivery"] == how)
        })
    };
    wait_until(&h.app, &run, "queued", |e| routed(e, "queued")).await;
    let req = events(&h.app, &run).into_iter().find(|e| e.kind.as_str() == "approval.requested").unwrap();
    act(
        &h,
        &run,
        json!({ "type": "approve", "key": req.data.as_ref().unwrap()["key"], "subtask": "T1", "allow": true, "option": "a1" }),
    );
    wait_until(&h.app, &run, "delivered", |e| {
        e.iter().any(|e| {
            e.kind.as_str() == "message.delivered"
                && e.data
                    .as_ref()
                    .is_some_and(|d| d["ids"].as_array().is_some_and(|ids| ids.iter().any(|v| v == id.as_str())))
        })
    })
    .await;
    wait_until(&h.app, &run, "T1", |e| has(e, "subtask.succeeded")).await;

    // No session now: a note, carried into m1's next session.
    act(&h, &run, json!({ "type": "message", "member": "m1", "text": "下一个子任务注意测试" }));
    let note = events(&h.app, &run).into_iter().rev().find(|e| e.kind.as_str() == "user.message").unwrap();
    let note_id = note.data.as_ref().unwrap()["id"].as_str().unwrap().to_string();
    assert!(events(&h.app, &run).iter().any(|e| e.kind.as_str() == "message.routed"
        && e.data.as_ref().is_some_and(|d| d["id"] == note_id.as_str() && d["delivery"] == "next")));
    let (text, err) =
        tool(&h.app, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("T2", "m1", json!({}))] })).await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "note delivered", |e| {
        e.iter().any(|e| {
            e.kind.as_str() == "message.delivered"
                && e.data
                    .as_ref()
                    .is_some_and(|d| d["ids"].as_array().is_some_and(|ids| ids.iter().any(|v| v == note_id.as_str())))
        })
    })
    .await;
    // The note is taken (and reported delivered) while T2's prompt is written, a moment before
    // the attempt is recorded as started.
    let started = |e: &Event| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T2");
    wait_until(&h.app, &run, "T2 started", |e| e.iter().any(started)).await;
    let t2 = events(&h.app, &run).into_iter().find(started).unwrap();
    assert!(
        t2.data.as_ref().unwrap()["prompt"].as_str().unwrap().contains("下一个子任务注意测试"),
        "the note is in T2's prompt"
    );
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// After delivery the lead session stays open: the person's next instruction runs as an
/// ordinary turn in the same session, without creating another run.
#[tokio::test(flavor = "multi_thread")]
async fn a_delivered_goal_stays_open_for_the_next_instruction() {
    let h = harness("converse", &[("lead", false), ("m1", false)], json!({ "T1": ["ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;

    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "再看看 README" }));
    wait_until(&h.app, &run, "follow-up prompt", |evs| {
        evs.iter().any(|e| {
            e.kind.as_str() == "session.prompt"
                && e.data.as_ref().is_some_and(|d| {
                    d["channel"] == "followup" && d["prompt"].as_str().is_some_and(|t| t.contains("再看看 README"))
                })
        })
    })
    .await;
    let evs = events(&h.app, &run);
    assert!(
        evs.iter().any(|e| e.kind.as_str() == "user.message"
            && e.data.as_ref().is_some_and(|d| d["text"].as_str().is_some_and(|t| t.contains("再看看 README")))),
        "the message is shown in the same session"
    );
    assert_eq!(evs.iter().filter(|e| e.kind.as_str() == "run.created").count(), 1, "no new run");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Acceptance does not close the conversation: the person may still give it another subtask.
#[tokio::test(flavor = "multi_thread")]
async fn an_accepted_goal_still_takes_instructions() {
    let h = harness("converse-accepted", &[("lead", false), ("m1", false)], json!({ "T1": ["ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    act(&h, &run, json!({ "type": "accept" }));
    wait_until(&h.app, &run, "accepted", |e| has(e, "run.accepted")).await;

    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "再补一份说明" }));
    wait_until(&h.app, &run, "follow-up prompt", |evs| {
        evs.iter().any(|e| {
            e.kind.as_str() == "session.prompt"
                && e.data.as_ref().is_some_and(|d| {
                    d["channel"] == "followup" && d["prompt"].as_str().is_some_and(|t| t.contains("再补一份说明"))
                })
        })
    })
    .await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A delivered run whose live session is gone (after a restart) reopens when
/// the person writes to it.
#[tokio::test(flavor = "multi_thread")]
async fn a_historical_delivered_run_reopens_for_chat() {
    let h = harness("converse-history", &[("lead", false), ("m1", false)], json!({ "T1": ["ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;

    // Only the event log survives: the live Run is gone.
    h.app.runs.registry.remove(&run);
    let reopened = h.app.runs.resume_run(&run).await.expect("a delivered run reopens");
    h.app
        .runs
        .action(&reopened, &action_of(json!({ "type": "message", "member": "lead", "text": "历史子任务继续" })))
        .unwrap();
    wait_until(&h.app, &run, "reopened prompt", |evs| {
        evs.iter().any(|e| {
            e.kind.as_str() == "session.prompt"
                && e.data.as_ref().is_some_and(|d| {
                    d["channel"] == "followup" && d["prompt"].as_str().is_some_and(|t| t.contains("历史子任务继续"))
                })
        })
    })
    .await;
    assert!(
        events(&h.app, &run).iter().filter(|e| e.kind.as_str() == "session.controls").count() >= 2,
        "the reopened session offers its model and controls"
    );
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Messages that waited for a delivered run's lead to open again go in as they would have in a
/// turn: a new goal among them is a prompt of its own, not words inside the others.
#[tokio::test(flavor = "multi_thread")]
async fn a_goal_left_for_a_reopened_conversation_goes_alone() {
    let h = harness("converse-history-goal", &[("lead", false), ("m1", false)], json!({ "T1": ["ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;

    h.app.runs.registry.remove(&run);
    let reopened = h.app.runs.resume_run(&run).await.expect("a delivered run reopens");
    for text in ["先看一下现状", "/goal 补上除法"] {
        h.app.runs.action(&reopened, &action_of(json!({ "type": "message", "member": "lead", "text": text }))).unwrap();
    }
    let prompt = |channel: &str, text: &str| {
        let (channel, text) = (channel.to_string(), text.to_string());
        move |evs: &[Event]| {
            evs.iter().any(|e| {
                e.kind.as_str() == "session.prompt"
                    && e.data.as_ref().is_some_and(|d| d["channel"] == channel.as_str() && d["prompt"] == text.as_str())
            })
        }
    };
    wait_until(&h.app, &run, "the words alone", prompt("followup", "先看一下现状")).await;
    wait_until(&h.app, &run, "the goal alone", prompt("goal", "/goal 补上除法")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A slash command after delivery sets the next goal in the same session.
#[tokio::test(flavor = "multi_thread")]
async fn a_delivered_goal_takes_a_new_slash_command() {
    let h = harness("converse-goal", &[("lead", false), ("m1", false)], json!({ "T1": ["ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;

    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "/goal 新目标" }));
    wait_until(&h.app, &run, "new goal prompt", |evs| {
        evs.iter().any(|e| {
            e.kind.as_str() == "session.prompt"
                && e.data.as_ref().is_some_and(|d| {
                    d["channel"] == "goal" && d["prompt"].as_str().is_some_and(|t| t.contains("新目标"))
                })
        })
    })
    .await;
    assert_eq!(events(&h.app, &run).iter().filter(|e| e.kind.as_str() == "run.created").count(), 1, "no new run");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// After delivery the lead is on the board again while it works on a follow-up goal: a question
/// from a subtask it orchestrated there is pushed to it, not escalated. Once its turn ends and it
/// waits for the person, the question still open goes to the person.
#[tokio::test(flavor = "multi_thread")]
async fn a_follow_up_goal_keeps_questions_with_the_lead_while_it_works() {
    let h = harness("converse-duty", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"], "T2": ["ask", "ok"] }));
    std::fs::write(h.dir.join("fake/steer"), "").unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;

    // The fake lead works on a goal until `lead-go` appears again.
    std::fs::remove_file(h.dir.join("fake/lead-go")).unwrap();
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "/goal 第二个目标" }));
    let logged = |text: &str| h.calls().contains(text);
    for _ in 0..100 {
        if logged("goal 第二个目标") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let (text, err) =
        tool(&h.app, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("T2", "m1", json!({}))] })).await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "T2 asks", |e| subtask_event(e, "question.asked", "T2")).await;
    for _ in 0..100 {
        if logged("[提问] T2") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(logged("steer [Janus 看板推送]") && logged("[提问] T2"), "the working lead hears of the question");
    assert!(logged("建议：alpha"), "with the option the collaborator recommends");
    assert!(!has(&events(&h.app, &run), "question.escalated"), "the lead answers while it works");

    // The lead's turn ends: it waits for the person, and so does the question.
    finish_lead(&h);
    wait_until(&h.app, &run, "escalation", |e| has(e, "question.escalated")).await;
    let escalated = events(&h.app, &run).into_iter().find(|e| e.kind.as_str() == "question.escalated").unwrap();
    assert_eq!(escalated.data.unwrap()["recommend"], "alpha", "the person sees the recommendation too");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The lead's word reaches a collaborator in a long turn right away (the turn is stopped when
/// the agent cannot take it mid-turn), but waits while the person holds the session.
#[tokio::test(flavor = "multi_thread")]
async fn lead_reply_does_not_wait_for_a_long_turn() {
    let h = harness(
        "redirect",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["slow", "ok"], "T2": ["slow", "ok"] }),
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m2", json!({}))])).await;
    wait_until(&h.app, &run, "both running", |e| {
        subtask_event(e, "attempt.started", "T1") && subtask_event(e, "attempt.started", "T2")
    })
    .await;
    tokio::time::sleep(Duration::from_millis(500)).await;

    let (text, err) = tool(&h.app, &run, "lead", "reply", json!({ "subtask": "T1", "text": "改用方案 B" })).await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "T1 after the reply", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let evs = events(&h.app, &run);
    assert!(evs.iter().any(|e| e.kind.as_str() == "message.routed"
        && e.subtask.as_deref() == Some("T1")
        && e.data.as_ref().is_some_and(|d| d["delivery"] == "interrupt")));
    assert!(subtask_event(&evs, "message.delivered", "T1"));

    // The person takes T2 over: the lead's message waits until the session is handed back.
    act(&h, &run, json!({ "type": "interrupt", "subtask": "T2" }));
    wait_until(&h.app, &run, "T2 waiting for the person", |e| {
        e.iter().any(|e| {
            e.kind.as_str() == "member.status" && e.subtask.as_deref() == Some("T2") && e.text.contains("人工接管")
        })
    })
    .await;
    let (_, err) = tool(&h.app, &run, "lead", "reply", json!({ "subtask": "T2", "text": "先停一下" })).await;
    assert!(!err);
    tokio::time::sleep(Duration::from_millis(800)).await;
    let evs = events(&h.app, &run);
    assert!(evs.iter().any(|e| e.kind.as_str() == "message.routed"
        && e.subtask.as_deref() == Some("T2")
        && e.data.as_ref().is_some_and(|d| d["delivery"] == "queued")));
    assert!(!subtask_event(&evs, "message.delivered", "T2"), "nothing goes in while the person holds the session");
    act(&h, &run, json!({ "type": "handBack", "subtask": "T2" }));
    wait_until(&h.app, &run, "T2 after release", |e| {
        subtask_event(e, "message.delivered", "T2") && subtask_event(e, "subtask.succeeded", "T2")
    })
    .await;

    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A session the person took over stays theirs across a restart: it goes back into the session
/// and waits for them instead of the agent carrying on, until they hand it back.
#[tokio::test(flavor = "multi_thread")]
async fn a_takeover_outlives_a_restart() {
    let h = harness("held-restart", &[("lead", false), ("m1", true)], json!({ "T1": ["slow", "ok", "ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 running", |e| subtask_event(e, "attempt.started", "T1")).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    act(&h, &run, json!({ "type": "interrupt", "subtask": "T1" }));
    wait_until(&h.app, &run, "T1 taken over", |e| subtask_event(e, "session.interrupted", "T1")).await;

    stop(&h.app).await;
    let app2 = served_app(&h.dir, |_| {});
    app2.runs.recover().unwrap();
    app2.runs.resume_run(&run).await.unwrap();
    wait_until(&app2, &run, "T1 held again", |e| {
        e.iter().any(|e| {
            e.kind.as_str() == "session.taken_over" && e.actor == "janus" && e.subtask.as_deref() == Some("T1")
        })
    })
    .await;
    tokio::time::sleep(Duration::from_millis(800)).await;
    let evs = events(&app2, &run);
    let started = evs.iter().rfind(|e| subtask_event(std::slice::from_ref(e), "attempt.started", "T1")).unwrap();
    assert!(started.data.as_ref().unwrap()["prompt"].is_null(), "nothing goes in until the person writes");
    assert!(!subtask_event(&evs, "subtask.succeeded", "T1"), "the agent does not carry on alone");
    assert!(watched_as_held(&app2, &run, "T1"), "the watchdog knows it waits for the person");

    app2.runs
        .action(&app2.runs.run(&run).unwrap(), &action_of(json!({ "type": "handBack", "subtask": "T1" })))
        .unwrap();
    wait_until(&app2, &run, "T1 after release", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    app2.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Whether the watchdog counts `subtask`'s session as waiting for the person (`Watch::human`).
fn watched_as_held(app: &App, run: &str, subtask: &str) -> bool {
    let run = app.runs.run(run).unwrap();
    let watch = run.hub.watch.lock().unwrap();
    watch.get(&SessionKey::Subtask(subtask.into())).is_some_and(|w| w.human)
}

/// A session the person holds whose turn breaks off stays theirs: the next attempt goes back into
/// it and waits for them, as after a restart, instead of the agent carrying on alone.
#[tokio::test(flavor = "multi_thread")]
async fn a_takeover_outlives_a_failed_turn() {
    let h = harness_with("held-fail", &[("lead", false), ("m1", true)], json!({ "T1": ["slow", "fail", "ok"] }), |c| {
        c.runs.retry_after = Duration::from_millis(300)
    });
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 running", |e| subtask_event(e, "attempt.started", "T1")).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    act(&h, &run, json!({ "type": "interrupt", "subtask": "T1" }));
    wait_until(&h.app, &run, "T1 taken over", |e| subtask_event(e, "session.interrupted", "T1")).await;
    // The person's own turn breaks off.
    act(&h, &run, json!({ "type": "message", "subtask": "T1", "text": "先改这一处" }));
    let held =
        |e: &Event| e.kind.as_str() == "session.taken_over" && e.actor == "janus" && e.subtask.as_deref() == Some("T1");
    wait_until(&h.app, &run, "T1 held again", |e| e.iter().any(held)).await;
    let evs = events(&h.app, &run);
    assert!(subtask_event(&evs, "attempt.failed", "T1"));
    let said = evs.iter().find(|e| held(e)).unwrap().text.clone();
    assert!(said.contains("会话断开前你接管着它"), "{said}");
    tokio::time::sleep(Duration::from_millis(800)).await;
    let evs = events(&h.app, &run);
    let started = evs.iter().rfind(|e| subtask_event(std::slice::from_ref(e), "attempt.started", "T1")).unwrap();
    assert_eq!(started.attempt, Some(2));
    assert!(started.data.as_ref().unwrap()["prompt"].is_null(), "nothing goes in until the person writes");
    assert!(!subtask_event(&evs, "subtask.succeeded", "T1"), "the agent does not carry on alone");
    assert!(watched_as_held(&h.app, &run, "T1"));

    act(&h, &run, json!({ "type": "handBack", "subtask": "T1" }));
    wait_until(&h.app, &run, "T1 after release", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What the person writes in a turn they took over is their word for the next turn: once the
/// turn ends it goes in, as it would had they written after. It waited in the queue for the
/// hand-back instead, with the session waiting for a message the person had already sent: a test
/// that sent its message right after `session.interrupted` (recorded before the stopped turn ends)
/// hung there once.
#[tokio::test(flavor = "multi_thread")]
async fn the_person_s_message_in_a_turn_they_took_over_goes_in_when_it_ends() {
    let h = harness("held-mid-turn", &[("lead", false), ("m1", true)], json!({ "T1": ["busy-tool", "ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_logged(&h, "T1 busy-tool").await;
    act(&h, &run, json!({ "type": "takeOver", "subtask": "T1" }));
    act(&h, &run, json!({ "type": "message", "subtask": "T1", "text": "先改这一处" }));
    let evs = events(&h.app, &run);
    let id = evs.iter().rfind(|e| e.kind.as_str() == "user.message").unwrap().data.as_ref().unwrap()["id"].clone();
    wait_until(&h.app, &run, "the person's message goes in after the turn", |e| {
        e.iter().any(|x| {
            x.kind.as_str() == "message.delivered"
                && x.data.as_ref().is_some_and(|d| d["ids"].as_array().is_some_and(|ids| ids.contains(&id)))
        })
    })
    .await;
    act(&h, &run, json!({ "type": "handBack", "subtask": "T1" }));
    wait_until(&h.app, &run, "T1 after release", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Their word for the next turn can still be taken back while the turn runs: it leaves the
/// queue, unread, and the session waits for the person as before.
#[tokio::test(flavor = "multi_thread")]
async fn the_person_s_word_in_a_held_turn_can_be_taken_back() {
    let h = harness("held-mid-turn-retract", &[("lead", false), ("m1", true)], json!({ "T1": ["busy-tool", "ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_logged(&h, "T1 busy-tool").await;
    act(&h, &run, json!({ "type": "takeOver", "subtask": "T1" }));
    act(&h, &run, json!({ "type": "message", "subtask": "T1", "text": "先改这一处" }));
    let evs = events(&h.app, &run);
    let id = evs.iter().rfind(|e| e.kind.as_str() == "user.message").unwrap().data.as_ref().unwrap()["id"].clone();
    let taken = json!({ "type": "retract", "subtask": "T1", "id": id });
    assert!(matches!(h.app.request_action(&run, &req(taken)).await, Ok(ActionReply::Done)));
    let unread = |e: &Event| {
        e.kind.as_str() == "message.retracted" && e.data.as_ref().is_some_and(|d| d["id"] == id && d["read"] == false)
    };
    wait_until(&h.app, &run, "taken back unread", |e| e.iter().any(unread)).await;
    wait_until(&h.app, &run, "T1 waiting for the person", |e| {
        e.iter().any(|x| x.kind.as_str() == "member.status" && x.actor == "m1" && x.text.contains("人工接管"))
    })
    .await;
    let delivered = |e: &Event| {
        e.kind.as_str() == "message.delivered"
            && e.data.as_ref().is_some_and(|d| d["ids"].as_array().is_some_and(|ids| ids.contains(&id)))
    };
    assert!(!events(&h.app, &run).iter().any(delivered), "the message taken back never goes in");
    act(&h, &run, json!({ "type": "handBack", "subtask": "T1" }));
    wait_until(&h.app, &run, "T1 after release", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    assert!(!events(&h.app, &run).iter().any(delivered), "nor with the hand-back");
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A message the person leaves while a session they hold waits out its retry is not lost: back in
/// that session it waits with the person, and goes in once they hand the session back.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_left_for_a_held_retry_goes_in_on_hand_back() {
    let h = harness_with(
        "held-fail-note",
        &[("lead", false), ("m1", true)],
        json!({ "T1": ["slow", "fail", "ok"] }),
        |c| c.runs.retry_after = Duration::from_secs(2),
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 running", |e| subtask_event(e, "attempt.started", "T1")).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    act(&h, &run, json!({ "type": "interrupt", "subtask": "T1" }));
    wait_until(&h.app, &run, "T1 taken over", |e| subtask_event(e, "session.interrupted", "T1")).await;
    act(&h, &run, json!({ "type": "message", "subtask": "T1", "text": "先改这一处" }));
    wait_until(&h.app, &run, "T1 broke off", |e| subtask_event(e, "attempt.failed", "T1")).await;
    // No session while the retry waits: the message is left for the next one.
    act(&h, &run, json!({ "type": "message", "member": "m1", "subtask": "T1", "text": "改用方案B" }));
    let held =
        |e: &Event| e.kind.as_str() == "session.taken_over" && e.actor == "janus" && e.subtask.as_deref() == Some("T1");
    wait_until(&h.app, &run, "T1 held again", |e| e.iter().any(held)).await;
    let id = |evs: &[Event]| {
        evs.iter()
            .find(|e| e.kind.as_str() == "user.message" && e.text.contains("改用方案B"))
            .and_then(|e| e.data.as_ref().map(|d| d["id"].clone()))
            .unwrap()
    };
    let delivered = |evs: &[Event], id: &serde_json::Value| {
        evs.iter().position(|e| {
            e.kind.as_str() == "message.delivered"
                && e.data.as_ref().is_some_and(|d| d["ids"].as_array().is_some_and(|ids| ids.contains(id)))
        })
    };
    tokio::time::sleep(Duration::from_millis(500)).await;
    let evs = events(&h.app, &run);
    assert_eq!(delivered(&evs, &id(&evs)), None, "it waits with the person");

    act(&h, &run, json!({ "type": "handBack", "subtask": "T1" }));
    wait_until(&h.app, &run, "T1 after release", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let evs = events(&h.app, &run);
    let back = evs.iter().rposition(|e| e.kind.as_str() == "session.handed_back").unwrap();
    assert!(delivered(&evs, &id(&evs)).is_some_and(|at| at > back), "it goes in with the hand-back");
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A message the person sends the lead while its agent is still starting, after Janus looked for
/// the messages left for it, goes in all the same once the session is open: as a message sent
/// to its running turn, here queued until the turn ends (the scripted lead takes no steering).
#[tokio::test(flavor = "multi_thread")]
async fn a_message_while_the_lead_starts_goes_in() {
    let h = harness("lead-starting-note", &[("lead", false)], json!({}));
    std::fs::write(h.dir.join("fake/start-hold"), "").unwrap();
    let run =
        h.app.runs.create_run(NewRun { goal: "测试".into(), team: "ws".into(), ..Default::default() }).await.unwrap();
    wait_logged(&h, "start held").await;
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "启动时发的话" }));
    let evs = events(&h.app, &run);
    let id = evs.iter().find(|e| e.kind.as_str() == "user.message").unwrap().data.as_ref().unwrap()["id"].clone();
    std::fs::remove_file(h.dir.join("fake/start-hold")).unwrap();
    let routed = |evs: &[Event], how: &str| {
        evs.iter().any(|x| {
            x.kind.as_str() == "message.routed"
                && x.data.as_ref().is_some_and(|d| d["id"] == id && d["delivery"] == how)
        })
    };
    wait_until(&h.app, &run, "the message queued for the lead's turn", |e| routed(e, "queued")).await;
    finish_lead(&h);
    wait_until(&h.app, &run, "the message delivered", |e| {
        e.iter().any(|x| {
            x.kind.as_str() == "message.delivered"
                && x.data.as_ref().is_some_and(|d| d["ids"].as_array().is_some_and(|ids| ids.contains(&id)))
        })
    })
    .await;
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The lead's session the person took over, back after a restart with a message to the lead that
/// had not reached it when Janus stopped: held for the person again, with nothing gone in yet.
async fn lead_held_after_restart(name: &str) -> (Harness, Arc<App>, String) {
    let h = harness(name, &[("lead", false), ("m1", true)], json!({ "T1": ["hold:t1"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 running", |e| subtask_event(e, "attempt.started", "T1")).await;
    // Only an open session can be taken over. The board is up before the lead's agent has
    // started, so T1 may start first: the lead's session is open once its goal went in.
    wait_until(&h.app, &run, "the lead's goal", |e| {
        e.iter().any(|x| x.kind.as_str() == "session.prompt" && x.to.as_deref() == Some("lead"))
    })
    .await;
    act(&h, &run, json!({ "type": "interrupt", "member": "lead" }));
    wait_until(&h.app, &run, "the lead waiting for the person", |e| {
        e.iter().any(|x| x.kind.as_str() == "member.status" && x.actor == "lead" && x.text.contains("人工接管"))
    })
    .await;

    stop(&h.app).await;
    let app2 = served_app(&h.dir, |_| {});
    // On record before the restart, so it is left for the lead before its session opens again.
    let left = ev(EventKind::UserMessage, Actor::User, "重启期间的留言")
        .to(Actor::Lead)
        .data(json!({ "id": "left-1", "text": "重启期间的留言" }));
    app2.k.db.insert_event(&left.into_event(&run, LogOwner::Run)).unwrap();
    app2.runs.recover().unwrap();
    app2.runs.resume_run(&run).await.unwrap();
    wait_until(&app2, &run, "the lead held again", |e| e.iter().any(held_by_janus)).await;
    let said = events(&app2, &run).into_iter().find(held_by_janus).unwrap().text;
    assert!(said.starts_with("服务重启前你接管了负责人的会话"), "{said}");
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert!(prompts_after_hold(&events(&app2, &run)).is_empty(), "nothing goes in until the person writes");
    (h, app2, run)
}

fn held_by_janus(e: &Event) -> bool {
    e.kind.as_str() == "session.taken_over" && e.actor == "janus" && e.to.as_deref() == Some("lead")
}

/// The prompts that went into the lead's session since Janus held it for the person again.
fn prompts_after_hold(evs: &[Event]) -> Vec<String> {
    let at = evs.iter().position(held_by_janus).unwrap();
    evs[at..]
        .iter()
        .filter(|e| e.kind.as_str() == "session.prompt" && e.to.as_deref() == Some("lead"))
        .map(|e| e.data.as_ref().unwrap()["prompt"].as_str().unwrap_or_default().to_string())
        .collect()
}

/// What tells the lead where the board stood when Janus stopped.
const BOARD_WHEN_STOPPED: &str = "Janus 停下时看板上的子任务";

/// The lead's session the person took over stays theirs across a restart too: back in it, nothing
/// goes in until they write or hand it back, and handing it back tells the lead where things stand
/// and what was left for it meanwhile.
#[tokio::test(flavor = "multi_thread")]
async fn a_leads_takeover_outlives_a_restart() {
    let (h, app2, run) = lead_held_after_restart("lead-held-restart").await;
    app2.runs
        .action(&app2.runs.run(&run).unwrap(), &action_of(json!({ "type": "handBack", "member": "lead" })))
        .unwrap();
    wait_until(&app2, &run, "the lead told after the hand-back", |e| !prompts_after_hold(e).is_empty()).await;
    let first = &prompts_after_hold(&events(&app2, &run))[0];
    assert!(first.contains(BOARD_WHEN_STOPPED) && first.contains("重启期间的留言"), "{first}");
    app2.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The person writing first to the lead held across a restart: their words go in with what the
/// lead was not told yet, where the board stood and the message left for it meanwhile.
#[tokio::test(flavor = "multi_thread")]
async fn the_persons_first_word_after_a_restart_brings_what_the_lead_missed() {
    let (h, app2, run) = lead_held_after_restart("lead-held-restart-word").await;
    let word = json!({ "type": "message", "member": "lead", "text": "先看看这个" });
    app2.runs.action(&app2.runs.run(&run).unwrap(), &action_of(word)).unwrap();
    wait_until(&app2, &run, "the person's word in", |e| !prompts_after_hold(e).is_empty()).await;
    let first = &prompts_after_hold(&events(&app2, &run))[0];
    assert!(first.contains(BOARD_WHEN_STOPPED) && first.contains("重启期间的留言"), "{first}");
    assert!(first.ends_with("先看看这个"), "the person's words last: {first}");
    app2.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A slash command first to the lead held across a restart goes in on its own, so the agent runs
/// it; the message left for the lead meanwhile waits for the hand-back, as the person still holds
/// the session.
#[tokio::test(flavor = "multi_thread")]
async fn a_slash_command_first_after_a_restart_goes_alone() {
    let (h, app2, run) = lead_held_after_restart("lead-held-restart-command").await;
    let word = json!({ "type": "message", "member": "lead", "text": "/compact" });
    app2.runs.action(&app2.runs.run(&run).unwrap(), &action_of(word)).unwrap();
    wait_until(&app2, &run, "the command in", |e| !prompts_after_hold(e).is_empty()).await;
    assert_eq!(prompts_after_hold(&events(&app2, &run))[0], "/compact", "the command alone");
    finish_lead(&h);
    wait_until(&app2, &run, "the lead waiting for the person again", |e| {
        let at = e.iter().position(|x| {
            x.kind.as_str() == "session.prompt"
                && x.to.as_deref() == Some("lead")
                && x.data.as_ref().is_some_and(|d| d["prompt"] == "/compact")
        });
        at.is_some_and(|i| {
            e[i..]
                .iter()
                .any(|x| x.kind.as_str() == "member.status" && x.actor == "lead" && x.text.contains("人工接管"))
        })
    })
    .await;
    assert_eq!(prompts_after_hold(&events(&app2, &run)).len(), 1, "nothing more until the hand-back");
    app2.runs
        .action(&app2.runs.run(&run).unwrap(), &action_of(json!({ "type": "handBack", "member": "lead" })))
        .unwrap();
    wait_until(&app2, &run, "the hand-back in", |e| prompts_after_hold(e).len() >= 2).await;
    let next = &prompts_after_hold(&events(&app2, &run))[1];
    assert!(next.contains("重启期间的留言"), "{next}");
    app2.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Janus's word to the lead while the person holds it between turns waits for the hand-back, as it
/// does in a turn they hold: it starts no turn of the lead's.
#[tokio::test(flavor = "multi_thread")]
async fn janus_s_word_waits_while_the_person_holds_the_lead() {
    let (h, app2, run) = lead_held_after_restart("lead-held-restart-janus").await;
    let live = app2.runs.run(&run).unwrap();
    let m = app2.sessions.post_message(&*live, Sender::Janus, "lead", "", "Janus 的提醒", &[]);
    app2.sessions.send_steer(&*live, SendTo::LEAD, Steer::Message(m)).unwrap();
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert!(prompts_after_hold(&events(&app2, &run)).is_empty(), "no turn while the person holds it");
    app2.runs.action(&live, &action_of(json!({ "type": "handBack", "member": "lead" }))).unwrap();
    wait_until(&app2, &run, "the hand-back in", |e| !prompts_after_hold(e).is_empty()).await;
    let first = &prompts_after_hold(&events(&app2, &run))[0];
    assert!(first.contains("Janus 的提醒") && first.contains("重启期间的留言"), "{first}");
    live.hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A new goal first to the lead held across a restart goes in on its own, as a slash command; the
/// message left for the lead meanwhile follows it as a message into a running turn does (here,
/// with no steering, once the turn ends), without the board as it stood then.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_goal_after_a_restart_leaves_the_lead_its_messages() {
    let (h, app2, run) = lead_held_after_restart("lead-held-restart-new-goal").await;
    let goal = json!({ "type": "goal", "text": "补上除法" });
    assert!(matches!(app2.request_action(&run, &req(goal)).await, Ok(ActionReply::Done)));
    wait_until(&app2, &run, "the goal in", |e| !prompts_after_hold(e).is_empty()).await;
    finish_lead(&h);
    wait_until(&app2, &run, "the messages left after the goal", |e| prompts_after_hold(e).len() >= 2).await;
    let prompts = prompts_after_hold(&events(&app2, &run));
    assert_eq!(prompts[0], "/goal 补上除法", "the goal alone first");
    assert!(prompts[1].contains("重启期间的留言"), "{}", prompts[1]);
    assert!(!prompts[1].contains(BOARD_WHEN_STOPPED), "not the board as it stood: {}", prompts[1]);
    app2.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A new goal sent to a run Janus stopped while the person held the lead hands the lead back as
/// it opens again: no wait for the person, and the goal goes in as the agent's own `/goal`.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_goal_after_a_restart_hands_a_held_lead_back() {
    new_goal_after_a_restart("lead-held-restart-goal", json!({ "type": "goal", "text": "补上除法" })).await;
}

/// The same with the goal typed to the lead as `/goal …` in a message.
#[tokio::test(flavor = "multi_thread")]
async fn a_typed_goal_after_a_restart_hands_a_held_lead_back() {
    let typed = json!({ "type": "message", "member": "lead", "text": "/goal 补上除法" });
    new_goal_after_a_restart("lead-held-restart-typed-goal", typed).await;
}

async fn new_goal_after_a_restart(name: &str, goal: Value) {
    let h = harness(name, &[("lead", false), ("m1", true)], json!({ "T1": ["hold:t1"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "the lead's goal", |e| {
        e.iter().any(|x| x.kind.as_str() == "session.prompt" && x.to.as_deref() == Some("lead"))
    })
    .await;
    act(&h, &run, json!({ "type": "interrupt", "member": "lead" }));
    wait_until(&h.app, &run, "the lead waiting for the person", |e| {
        e.iter().any(|x| x.kind.as_str() == "member.status" && x.actor == "lead" && x.text.contains("人工接管"))
    })
    .await;

    stop(&h.app).await;
    let app2 = served_app(&h.dir, |_| {});
    app2.runs.recover().unwrap();
    assert!(matches!(app2.request_action(&run, &req(goal)).await, Ok(ActionReply::Done)));
    let new_goal = |e: &Event| {
        e.kind.as_str() == "session.prompt"
            && e.to.as_deref() == Some("lead")
            && e.data.as_ref().is_some_and(|d| d["prompt"] == "/goal 补上除法")
    };
    wait_until(&app2, &run, "the new goal in", |e| e.iter().any(new_goal)).await;
    let evs = events(&app2, &run);
    let at = evs.iter().position(new_goal).unwrap();
    let handed = evs.iter().rposition(|e| e.kind.as_str() == "session.handed_back" && e.to.as_deref() == Some("lead"));
    assert!(handed.is_some_and(|i| i < at), "handed back before the goal goes in");
    let held = |e: &Event| e.kind.as_str() == "session.taken_over" && e.actor == "janus";
    assert!(!evs.iter().any(held), "not held for the person");
    app2.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A new goal sent while the person holds the lead hands the session back: the lead carries the
/// goal on by itself, and when its session breaks off and is opened again, or Janus restarts, it
/// goes on with it instead of waiting for the person.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_goal_hands_a_held_lead_back() {
    let h = harness_with("lead-held-goal", &[("lead", false), ("m1", true)], json!({ "T1": ["hold:t1"] }), |c| {
        c.runs.retry_after = Duration::from_millis(300)
    });
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "the lead's goal", |e| {
        e.iter().any(|x| x.kind.as_str() == "session.prompt" && x.to.as_deref() == Some("lead"))
    })
    .await;
    act(&h, &run, json!({ "type": "interrupt", "member": "lead" }));
    wait_until(&h.app, &run, "the lead waiting for the person", |e| {
        e.iter().any(|x| x.kind.as_str() == "member.status" && x.actor == "lead" && x.text.contains("人工接管"))
    })
    .await;
    // The lead's agent dies on the new goal, and Janus opens its session again.
    std::fs::write(h.dir.join("fake/lead-exit"), "").unwrap();
    let goal = json!({ "type": "goal", "text": "补上除法" });
    assert!(matches!(h.app.request_action(&run, &req(goal)).await, Ok(ActionReply::Done)));
    let resumed = |evs: &[Event]| {
        evs.iter()
            .filter(|x| {
                x.kind.as_str() == "session.prompt"
                    && x.to.as_deref() == Some("lead")
                    && x.data.as_ref().is_some_and(|d| d["channel"] == "resume")
            })
            .count()
    };
    wait_until(&h.app, &run, "the lead goes on after its session broke off", |e| resumed(e) == 1).await;
    let evs = events(&h.app, &run);
    let new_goal = |e: &Event| {
        e.kind.as_str() == "session.prompt"
            && e.to.as_deref() == Some("lead")
            && e.data.as_ref().is_some_and(|d| d["prompt"] == "/goal 补上除法")
    };
    let handed = evs.iter().position(|e| e.kind.as_str() == "session.handed_back" && e.to.as_deref() == Some("lead"));
    assert!(
        handed.is_some_and(|i| i < evs.iter().position(new_goal).unwrap()),
        "the new goal hands the session back before it goes in"
    );
    let held = |e: &Event| e.kind.as_str() == "session.taken_over" && e.actor == "janus";
    assert!(!evs.iter().any(held), "not held for the person when the session is opened again");

    stop(&h.app).await;
    let app2 = served_app(&h.dir, |_| {});
    app2.runs.recover().unwrap();
    app2.runs.resume_run(&run).await.unwrap();
    wait_until(&app2, &run, "the lead goes on after the restart", |e| resumed(e) == 2).await;
    assert!(!events(&app2, &run).iter().any(held), "not held for the person after a restart");
    app2.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Taken over in the middle of its turn, the lead hands back the same way on a new goal: the turn
/// on the old goal stops at once instead of running on until the person hands it back.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_goal_hands_back_a_lead_taken_over_in_its_turn() {
    let h = harness("lead-taken-goal", &[("lead", false), ("m1", true)], json!({ "T1": ["hold:t1"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "the lead's goal", |e| {
        e.iter().any(|x| x.kind.as_str() == "session.prompt" && x.to.as_deref() == Some("lead"))
    })
    .await;
    act(&h, &run, json!({ "type": "takeOver", "member": "lead" }));
    wait_until(&h.app, &run, "taken over", |e| has(e, "session.taken_over")).await;
    let goal = json!({ "type": "goal", "text": "补上除法" });
    assert!(matches!(h.app.request_action(&run, &req(goal)).await, Ok(ActionReply::Done)));
    wait_until(&h.app, &run, "the new goal went in", |e| {
        e.iter().any(|x| x.kind.as_str() == "message.delivered" && x.text.contains("新目标"))
    })
    .await;
    let evs = events(&h.app, &run);
    assert!(evs.iter().any(|e| e.kind.as_str() == "session.handed_back" && e.to.as_deref() == Some("lead")));
    let routed = evs.iter().rfind(|e| e.kind.as_str() == "message.routed" && e.to.as_deref() == Some("lead")).unwrap();
    assert_eq!(routed.data.as_ref().unwrap()["delivery"], "interrupt", "the turn on the old goal stops");
    h.app.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Pasted images reach the agent: the goal's are named in the lead's collaboration text, for it to read, and a
/// message's go into the turn it joins as image blocks, with their paths named in the text. They are stored
/// with the run, and the events carry the paths, not the bytes.
#[tokio::test(flavor = "multi_thread")]
async fn pasted_images_reach_the_agent() {
    use base64::Engine;
    let h = harness("images", &[("lead", false)], json!({}));
    let png = base64::engine::general_purpose::STANDARD.encode(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR-goal");
    let shot = base64::engine::general_purpose::STANDARD.encode(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR-message");
    let run = h
        .app
        .runs
        .create_run(NewRun {
            goal: "照着图改".into(),
            team: "ws".into(),
            images: vec![json!({ "data": png, "name": "设计稿.png" })],
            ..Default::default()
        })
        .await
        .unwrap();
    let calls = h.dir.join("fake/calls.log");
    let logged = |what: &'static str, n: usize| {
        let calls = calls.clone();
        async move {
            for _ in 0..100 {
                if std::fs::read_to_string(&calls).unwrap_or_default().matches(what).count() >= n {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            panic!("{what} ×{n} not in {}", std::fs::read_to_string(&calls).unwrap_or_default());
        }
    };
    logged("goal 照着图改", 1).await;
    let evs = events(&h.app, &run);
    let created = evs.iter().find(|e| e.kind.as_str() == "run.created").unwrap().data.clone().unwrap();
    let goal_image = created["images"][0]["path"].as_str().unwrap().to_string();
    assert!(goal_image.contains(&format!("/goals/{run}/attachments/")), "{goal_image}");
    assert_eq!(std::fs::read(&goal_image).unwrap(), b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR-goal");
    let brief = evs
        .iter()
        .find(|e| {
            e.kind.as_str() == "session.prompt" && e.data.as_ref().is_some_and(|d| d["channel"] == "collaboration")
        })
        .unwrap();
    assert!(
        brief.data.as_ref().unwrap()["prompt"].as_str().unwrap().contains(&format!("[Image 1] {goal_image}")),
        "the collaboration text in the system layer names the goal's image for the lead to read"
    );

    // A message with an image and no words: queued while the goal turn runs, then its own turn.
    act(
        &h,
        &run,
        json!({ "type": "message", "member": "lead", "text": "", "images": [{ "data": shot, "name": "报错.png" }] }),
    );
    let evs = events(&h.app, &run);
    let sent = evs.iter().find(|e| e.kind.as_str() == "user.message").unwrap();
    let d = sent.data.as_ref().unwrap();
    let path = d["images"][0]["path"].as_str().unwrap();
    assert!(d["text"].as_str().unwrap().contains(&format!("[Image 1] {path}")), "{d}");
    assert_eq!(d["images"][0]["name"], "报错.png");
    assert!(!serde_json::to_string(&evs).unwrap().contains(&shot), "events hold paths, not bytes");
    release(&h, "lead-go", "看过了");
    logged("images image/png", 1).await;
    assert!(h.calls().contains(&format!("images image/png:{}", shot.len())));

    // Not an image: refused, nothing recorded.
    let bad = h.app.runs.action(
        &h.app.runs.run(&run).unwrap(),
        &action_of(json!({ "type": "message", "member": "lead", "text": "x", "images": [{ "data": "aGVsbG8=" }] })),
    );
    assert!(bad.is_err());
    h.app.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A slash command sent while the agent works is not cut into its turn, where it would be read
/// as words: it waits for the turn to end and goes as a prompt of its own. Plain text still
/// joins the running turn.
#[tokio::test(flavor = "multi_thread")]
async fn a_slash_command_waits_for_the_turn() {
    let h = harness("slash-queued", &[("lead", false), ("m1", true)], json!({ "T1": ["hold:go", "ok"] }));
    std::fs::write(h.dir.join("fake/steer"), "").unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;
    wait_steerable(&h, &run, "T1").await;
    act(&h, &run, json!({ "type": "message", "subtask": "T1", "text": "先看 README" }));
    act(&h, &run, json!({ "type": "message", "subtask": "T1", "text": "/compact" }));
    wait_until(&h.app, &run, "both routed", |e| routed(e, "steer") + routed(e, "queued") == 2).await;
    let evs = events(&h.app, &run);
    assert_eq!((routed(&evs, "steer"), routed(&evs, "queued")), (1, 1), "text steers, the command waits");
    let calls = h.calls();
    assert!(calls.contains("steer 先看 README") && !calls.contains("steer /compact"), "{calls}");
    std::fs::write(h.dir.join("fake/go"), "").unwrap();
    wait_until(&h.app, &run, "command delivered", |e| {
        has(e, "message.delivered") && subtask_event(e, "subtask.succeeded", "T1")
    })
    .await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A message the person sends while the agent's session is still opening joins the first turn:
/// the prompt reaches the agent before the steer, which then has a turn to join, not an idle
/// session that turns it down.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_sent_while_the_session_opens_joins_the_first_turn() {
    let h = harness("steer-opening", &[("lead", false), ("m1", true)], json!({ "T1": ["hold:go", "ok"] }));
    std::fs::write(h.dir.join("fake/steer"), "").unwrap();
    let hold = h.dir.join("fake/open-hold");
    std::fs::write(&hold, "").unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    // The agent is up and its session not open yet: the message waits for the turn to start.
    wait_steerable(&h, &run, "T1").await;
    act(&h, &run, json!({ "type": "message", "subtask": "T1", "text": "先看 README" }));
    assert!(!subtask_event(&events(&h.app, &run), "attempt.started", "T1"), "still opening");
    std::fs::remove_file(&hold).unwrap();
    wait_until(&h.app, &run, "routed", |e| routed(e, "steer") + routed(e, "queued") == 1).await;
    assert_eq!(routed(&events(&h.app, &run), "steer"), 1, "it joined the turn");
    let calls = h.calls();
    assert!(calls.contains("steer 先看 README"), "{calls}");
    std::fs::write(h.dir.join("fake/go"), "").unwrap();
    wait_until(&h.app, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Wait until `subtask`'s agent is up and takes steering (its session may still be opening).
async fn wait_steerable(h: &Harness, run: &str, subtask: &str) {
    let r = h.app.runs.run(run).unwrap();
    for _ in 0..600 {
        if r.hub.st.lock().unwrap().sessions.get(&SessionKey::subtask(subtask)).is_some_and(|s| s.steerable()) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{subtask} never took steering");
}

/// How many messages went in as `delivery` (`message.routed`).
fn routed(evs: &[Event], delivery: &str) -> usize {
    evs.iter()
        .filter(|e| e.kind.as_str() == "message.routed" && e.data.as_ref().unwrap()["delivery"] == delivery)
        .count()
}

/// Handing a session back after a slash command queued behind its turn: the command runs as a
/// turn of its own first, and the words handing it back go in after it, not joined to it.
#[tokio::test(flavor = "multi_thread")]
async fn a_queued_command_runs_before_the_session_is_handed_back() {
    let h = harness("release-command", &[("lead", false), ("m1", false)], json!({ "T1": ["ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "/compact" }));
    wait_until(&h.app, &run, "queued", |e| {
        e.iter().any(|x| x.kind.as_str() == "message.routed" && x.data.as_ref().unwrap()["delivery"] == "queued")
    })
    .await;
    act(&h, &run, json!({ "type": "interrupt", "member": "lead" }));
    wait_until(&h.app, &run, "the lead waiting for the person", |e| {
        e.iter().any(|x| x.kind.as_str() == "member.status" && x.actor == "lead" && x.text.contains("人工接管"))
    })
    .await;
    act(&h, &run, json!({ "type": "handBack", "member": "lead" }));
    let prompts = |evs: &[Event]| -> Vec<String> {
        evs.iter()
            .filter(|e| e.kind.as_str() == "session.prompt" && e.to.as_deref() == Some("lead"))
            .filter(|e| {
                e.data.as_ref().is_some_and(|d| d["channel"] != "collaboration" && d["channel"] != "instructions")
            })
            .filter_map(|e| e.data.as_ref()?["prompt"].as_str().map(str::to_owned))
            .filter(|p| !p.starts_with("/goal "))
            .collect()
    };
    wait_until(&h.app, &run, "both turns", |e| prompts(e).len() >= 2).await;
    let sent = prompts(&events(&h.app, &run));
    assert_eq!(sent[0], "/compact", "the command alone: {sent:?}");
    assert!(sent[1].starts_with("人工介入结束"), "then the words handing it back: {sent:?}");
    // The lead holds the goal: handing back does not send it again (TA-24).
    assert!(sent[1].contains("继续推进目标") && !sent[1].contains("测试"), "{sent:?}");
    h.app.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}
