//! Messages from the person and the lead: shown, routed and delivered, after delivery and
//! acceptance too, into a long turn without waiting for it, and with pasted images.

use super::*;
use janus_session::action::ActionReply;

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
    assert!(matches!(h.app.holding.request_action(&run, &req(taken)).await, Ok(ActionReply::Done)));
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
