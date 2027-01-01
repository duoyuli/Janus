//! Flow tests of taking back the person's newest message (`Sessions::retract`).

use super::*;
use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;
use janus_session::action::ActionReply;
use janus_session::history::Speakers;
use janus_session::history::recent_exchanges;
use janus_solos::testkit::{chat, restart};
use janus_view::Layout;

/// What the conversation `key` offers to take back, as the app reads it.
fn offered(h: &Harness, run: &str, key: &str) -> Value {
    let view = h.app.pages.record_view(run, None, Lang::Zh, Layout::default()).unwrap().unwrap();
    serde_json::to_value(&view).unwrap()["sessions"][key]["retract"].clone()
}

/// The id of the person's message that says `text`.
pub(super) fn sent(evs: &[Event], text: &str) -> String {
    let m = evs.iter().find(|e| e.kind == "user.message" && e.data.as_ref().is_some_and(|d| d["text"] == text));
    m.and_then(|e| e.data.as_ref()?["id"].as_str().map(str::to_owned)).expect("the message is on record")
}

pub(super) fn retraction(evs: &[Event], id: &str) -> Option<Value> {
    evs.iter()
        .find(|e| e.kind == "message.retracted" && e.data.as_ref().is_some_and(|d| d["id"] == id))
        .and_then(|e| e.data.clone())
}

fn delivered(evs: &[Event], id: &str) -> bool {
    evs.iter().any(|e| {
        e.kind == "message.delivered"
            && e.data.as_ref().is_some_and(|d| d["ids"].as_array().is_some_and(|ids| ids.iter().any(|v| v == id)))
    })
}

/// The prompts the chat's agent was sent, as recorded (`session.prompt`, `data.prompt`).
pub(super) fn prompts(evs: &[Event]) -> Vec<String> {
    evs.iter()
        .filter(|e| e.kind == "session.prompt" && e.data.as_ref().is_some_and(|d| d["channel"] == "followup"))
        .filter_map(|e| e.data.as_ref()?["prompt"].as_str().map(str::to_owned))
        .collect()
}

pub(super) async fn retract(h: &Harness, run: &str, to: Value, id: &str) -> Result<ActionReply, Refused> {
    let mut body = to;
    body["type"] = json!("retract");
    body["id"] = json!(id);
    h.app.holding.request_action(run, &req(body)).await
}

/// Taking back the message a chat's turn works on stops the turn, puts the words back for the
/// app and clears the title the message gave. The next message tells the agent to go by it
/// instead; the conversation shows only what the person wrote, and the old one as taken back.
#[tokio::test(flavor = "multi_thread")]
async fn taking_back_the_message_at_work_stops_the_turn() {
    let h = harness("retract-running", &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h.app.solos, "m1", "[slow] 写错了").await;
    wait_until(&h.app, &id, "the turn at work", |e| !prompts(e).is_empty()).await;
    let offer = offered(&h, &id, "member:lead");
    assert_eq!(offer["text"], "[slow] 写错了", "{offer}");
    let first = sent(&events(&h.app, &id), "[slow] 写错了");
    assert_eq!(offer["id"], first.as_str());
    assert_eq!(h.app.k.db.record(&id).unwrap().unwrap().goal, "[slow] 写错了");

    assert!(matches!(retract(&h, &id, json!({ "member": "lead" }), &first).await, Ok(ActionReply::Done)));
    wait_until(&h.app, &id, "the retraction", |e| retraction(e, &first).is_some()).await;
    let taken = retraction(&events(&h.app, &id), &first).unwrap();
    assert_eq!((taken["read"].as_bool(), taken["stopped"].as_bool()), (Some(true), Some(true)));
    assert!(has(&events(&h.app, &id), "session.interrupted"), "the turn stopped");
    assert!(offered(&h, &id, "member:lead").is_null(), "taken back once");
    assert_eq!(h.app.k.db.record(&id).unwrap().unwrap().goal, "", "the chat's title went with its first message");
    // The message's bubble in the conversation, wherever it falls: the session may have opened
    // before the message was sent, with a line of its own first.
    let view = serde_json::to_value(h.app.pages.record_view(&id, None, Lang::Zh, Layout::default()).unwrap().unwrap())
        .unwrap();
    let bubbles: Vec<&Value> = view["sessions"]["member:lead"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| &view["lines"][r["seq"].to_string()])
        .filter(|l| l["kind"] == "bubbles" && l["items"][0]["text"] == "[slow] 写错了")
        .collect();
    assert!(
        bubbles.len() == 1 && bubbles[0]["items"][0]["via"] == "已撤回",
        "the bubble says it was taken back: {}",
        view["lines"]
    );

    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "改好的" }));
    wait_until(&h.app, &id, "the second prompt", |e| prompts(e).len() == 2).await;
    let evs = events(&h.app, &id);
    let second = &prompts(&evs)[1];
    assert!(second.contains("我撤回了上一条消息") && second.contains("写错了"), "{second}");
    assert!(second.ends_with("改好的"), "{second}");
    let m = evs.iter().find(|e| e.kind == "user.message" && e.data.as_ref().unwrap()["text"] == "改好的").unwrap();
    assert_eq!(m.data.as_ref().unwrap()["replaces"], first.as_str(), "the conversation shows the words as written");
    assert_eq!(h.app.k.db.record(&id).unwrap().unwrap().goal, "改好的", "the new first message titles the chat");

    // Taken back in turn, the one that replaced it took the title with it too.
    let fixed = sent(&evs, "改好的");
    assert!(matches!(retract(&h, &id, json!({ "member": "lead" }), &fixed).await, Ok(ActionReply::Done)));
    wait_until(&h.app, &id, "the second retraction", |e| retraction(e, &fixed).is_some()).await;
    assert_eq!(h.app.k.db.record(&id).unwrap().unwrap().goal, "", "no message the person kept titles the chat");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A chat the person renamed keeps its title when they take its first message back.
#[tokio::test(flavor = "multi_thread")]
async fn taking_back_the_first_message_leaves_the_persons_title() {
    let h = harness("retract-renamed", &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h.app.solos, "m1", "写错了").await;
    wait_until(&h.app, &id, "the reply", |e| replied(e, "写错了")).await;
    let body = json!({ "type": "rename", "title": "我的标题" });
    assert!(matches!(h.app.holding.request_action(&id, &req(body)).await, Ok(ActionReply::Done)));
    let first = sent(&events(&h.app, &id), "写错了");
    assert!(matches!(retract(&h, &id, json!({ "member": "lead" }), &first).await, Ok(ActionReply::Done)));
    wait_until(&h.app, &id, "the retraction", |e| retraction(e, &first).is_some()).await;
    assert_eq!(h.app.k.db.record(&id).unwrap().unwrap().goal, "我的标题");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A message queued behind a running turn leaves the queue: the turn goes on, the message never
/// reaches the agent, and the next message carries no note about it.
#[tokio::test(flavor = "multi_thread")]
async fn taking_back_a_queued_message_leaves_the_turn_alone() {
    let h = harness("retract-queued", &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h.app.solos, "m1", "[slow] 先想想").await;
    wait_until(&h.app, &id, "the turn at work", |e| !prompts(e).is_empty()).await;
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "第二条" }));
    let second = sent(&events(&h.app, &id), "第二条");
    wait_until(&h.app, &id, "queued", |e| {
        e.iter().any(|e| e.kind == "message.routed" && e.data.as_ref().is_some_and(|d| d["id"] == second.as_str()))
    })
    .await;
    assert_eq!(offered(&h, &id, "member:lead")["id"], second.as_str(), "the newest message is the one offered");

    assert!(matches!(retract(&h, &id, json!({ "member": "lead" }), &second).await, Ok(ActionReply::Done)));
    wait_until(&h.app, &id, "the retraction", |e| retraction(e, &second).is_some()).await;
    let taken = retraction(&events(&h.app, &id), &second).unwrap();
    assert_eq!((taken["read"].as_bool(), taken["stopped"].as_bool()), (Some(false), Some(false)));
    assert!(!has(&events(&h.app, &id), "session.interrupted"), "the turn goes on");
    let view = h.app.pages.record_view(&id, None, Lang::Zh, Layout::default()).unwrap().unwrap();
    assert!(view.sessions["member:lead"].pending.is_empty(), "nothing waits any more");
    assert_eq!(
        h.app.k.db.record(&id).unwrap().unwrap().goal,
        "[slow] 先想想",
        "the first message still titles the chat"
    );

    act(&h, &id, json!({ "type": "interrupt", "member": "lead" }));
    wait_until(&h.app, &id, "the stop", |e| has(e, "session.interrupted")).await;
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "第三条" }));
    wait_until(&h.app, &id, "the next reply", |e| replied(e, "第三条")).await;
    let evs = events(&h.app, &id);
    assert!(!delivered(&evs, &second), "the queued message never went in");
    let last = prompts(&evs).pop().unwrap();
    assert_eq!(last, "第三条", "no note about a message the agent never read");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Only the person's newest message, in the conversation it went to, can be taken back, and only
/// once; a slash command cannot. Each refusal leaves the run as it was.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_newest_message_can_be_taken_back() {
    let h = harness("retract-refused", &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h.app.solos, "m1", "第一条").await;
    wait_until(&h.app, &id, "the first reply", |e| replied(e, "第一条")).await;
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "第二条" }));
    wait_until(&h.app, &id, "the second reply", |e| replied(e, "第二条")).await;
    let (first, second) = (sent(&events(&h.app, &id), "第一条"), sent(&events(&h.app, &id), "第二条"));

    let refused = |r: Result<ActionReply, Refused>| matches!(r, Err(Refused::Invalid(_)));
    assert!(refused(retract(&h, &id, json!({ "member": "lead" }), &first).await), "an older message");
    assert!(refused(retract(&h, &id, json!({ "member": "m1" }), &second).await), "another conversation");
    assert!(refused(retract(&h, &id, json!({ "member": "lead" }), "m-nothing").await), "no such message");
    assert!(!has(&events(&h.app, &id), "message.retracted"));

    assert!(matches!(retract(&h, &id, json!({ "member": "lead" }), &second).await, Ok(ActionReply::Done)));
    wait_until(&h.app, &id, "the retraction", |e| retraction(e, &second).is_some()).await;
    let taken = retraction(&events(&h.app, &id), &second).unwrap();
    assert_eq!(
        (taken["read"].as_bool(), taken["stopped"].as_bool()),
        (Some(true), Some(false)),
        "read, no turn to stop"
    );
    assert!(refused(retract(&h, &id, json!({ "member": "lead" }), &second).await), "taken back already");
    assert!(refused(retract(&h, &id, json!({ "member": "lead" }), &first).await), "still not the newest");
    assert_eq!(h.app.k.db.record(&id).unwrap().unwrap().goal, "第一条", "only the first message's retraction untitles");

    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "/compact" }));
    wait_until(&h.app, &id, "the command ran", |e| replied(e, "/compact")).await;
    assert!(offered(&h, &id, "member:lead").is_null(), "a slash command is not offered");
    let command = sent(&events(&h.app, &id), "/compact");
    assert!(refused(retract(&h, &id, json!({ "member": "lead" }), &command).await), "nor taken back");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A chat whose session is gone takes a message back on record alone; the message that reopens it
/// tells the agent to go by it, and the history a new session would get leaves the old one out.
#[tokio::test(flavor = "multi_thread")]
async fn a_closed_chat_takes_a_message_back_on_record() {
    let h = harness("retract-stored", &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h.app.solos, "m1", "旧的说法").await;
    wait_until(&h.app, &id, "the reply", |e| replied(e, "旧的说法")).await;
    restart(&h.app.solos, &id).await;
    let old = sent(&events(&h.app, &id), "旧的说法");
    assert_eq!(offered(&h, &id, "member:lead")["id"], old.as_str(), "offered while the session is closed");

    assert!(matches!(retract(&h, &id, json!({ "member": "lead" }), &old).await, Ok(ActionReply::Done)));
    assert!(!h.app.holding.live(&id), "nothing reopened to take it back");
    let taken = retraction(&events(&h.app, &id), &old).expect("on record at once");
    assert_eq!((taken["read"].as_bool(), taken["stopped"].as_bool()), (Some(true), Some(false)));
    let history = recent_exchanges(&events(&h.app, &id), Speakers::You, Lang::Zh);
    assert!(!history.contains("用户：旧的说法"), "{history}");

    let body = json!({ "type": "message", "member": "lead", "text": "新的说法" });
    assert!(matches!(h.app.holding.request_action(&id, &req(body)).await, Ok(ActionReply::Done)));
    wait_until(&h.app, &id, "the prompt after reopening", |e| prompts(e).len() == 2).await;
    let last = prompts(&events(&h.app, &id)).pop().unwrap();
    assert!(last.contains("我撤回了上一条消息") && last.contains("旧的说法") && last.ends_with("新的说法"), "{last}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// In a goal run, a message queued behind an approval leaves the queue without answering the
/// approval for the person, and a note left for an agent without a session never reaches its next
/// one. Neither stops anything.
#[tokio::test(flavor = "multi_thread")]
async fn a_goal_run_takes_back_queued_messages_and_notes() {
    let h =
        harness("retract-goal", &[("lead", false), ("m1", false)], json!({ "T1": ["permission", "ok"], "T2": ["ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "permission request", |e| has(e, "approval.requested")).await;
    act(&h, &run, json!({ "type": "message", "subtask": "T1", "text": "先别动 README" }));
    let queued = sent(&events(&h.app, &run), "先别动 README");
    wait_until(&h.app, &run, "queued", |e| {
        e.iter().any(|e| e.kind == "message.routed" && e.data.as_ref().is_some_and(|d| d["id"] == queued.as_str()))
    })
    .await;
    assert_eq!(offered(&h, &run, "subtask:T1")["id"], queued.as_str());
    assert!(matches!(retract(&h, &run, json!({ "subtask": "T1" }), &queued).await, Ok(ActionReply::Done)));
    wait_until(&h.app, &run, "the retraction", |e| retraction(e, &queued).is_some()).await;
    assert_eq!(retraction(&events(&h.app, &run), &queued).unwrap()["read"], false);
    assert!(!has(&events(&h.app, &run), "decision.withdrawn"), "the approval still waits for the person");
    let req = events(&h.app, &run).into_iter().find(|e| e.kind == "approval.requested").unwrap();
    act(
        &h,
        &run,
        json!({ "type": "approve", "key": req.data.as_ref().unwrap()["key"], "subtask": "T1", "allow": true, "option": "a1" }),
    );
    wait_until(&h.app, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    assert!(!delivered(&events(&h.app, &run), &queued), "the queued message never went in");

    act(&h, &run, json!({ "type": "message", "member": "m1", "text": "下一个子任务注意测试" }));
    let note = sent(&events(&h.app, &run), "下一个子任务注意测试");
    assert!(matches!(retract(&h, &run, json!({ "member": "m1" }), &note).await, Ok(ActionReply::Done)));
    assert_eq!(retraction(&events(&h.app, &run), &note).expect("on record at once")["read"], false);
    assert!(h.app.runs.run(&run).unwrap().hub.st.lock().unwrap().notes.get("m1").is_none_or(Vec::is_empty));
    let (text, err) =
        tool(&h.app, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("T2", "m1", json!({}))] })).await;
    assert!(!err, "{text}");
    let started = |e: &Event| e.kind == "attempt.started" && e.subtask.as_deref() == Some("T2");
    wait_until(&h.app, &run, "T2 started", |e| e.iter().any(started)).await;
    let t2 = events(&h.app, &run).into_iter().find(started).unwrap();
    assert!(!t2.data.as_ref().unwrap()["prompt"].as_str().unwrap().contains("下一个子任务注意测试"));
    assert!(!delivered(&events(&h.app, &run), &note));
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A message cut into a subtask's running turn has reached the agent: taking it back stops the
/// turn like 「打断并接管」, so the agent does not go on with it, and the session waits for the
/// person's corrected message.
#[tokio::test(flavor = "multi_thread")]
async fn taking_back_a_steered_message_stops_a_subtask_for_the_person() {
    let h = harness("retract-steered", &[("lead", false), ("m1", true)], json!({ "T1": ["hold:go", "ok"] }));
    std::fs::write(h.dir.join("fake/steer"), "").unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;
    let r = h.app.runs.run(&run).unwrap();
    for _ in 0..100 {
        if r.hub.st.lock().unwrap().sessions.get(&SessionKey::subtask("T1")).is_some_and(|s| s.steerable()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    act(&h, &run, json!({ "type": "message", "subtask": "T1", "text": "改成读 README" }));
    let steered = sent(&events(&h.app, &run), "改成读 README");
    wait_until(&h.app, &run, "steered", |e| delivered(e, &steered)).await;

    assert!(matches!(retract(&h, &run, json!({ "subtask": "T1" }), &steered).await, Ok(ActionReply::Done)));
    wait_until(&h.app, &run, "the retraction", |e| retraction(e, &steered).is_some()).await;
    let evs = events(&h.app, &run);
    let taken = retraction(&evs, &steered).unwrap();
    assert_eq!((taken["read"].as_bool(), taken["stopped"].as_bool()), (Some(true), Some(true)));
    let stop = evs.iter().find(|e| e.kind == "session.interrupted").expect("the turn stopped");
    assert_eq!(janus_model::record::said::said(stop, Lang::Zh), "打断这一轮，转为人工接管");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Janus restarts before a delivered run's lead reads what the person said and took back: nobody waits for an
/// answer. Something else they said and left standing still does.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_does_not_answer_for_a_message_taken_back() {
    let mut h = harness("retract-restart", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let run = delivered_run(&h).await;
    lead_idle(&h.app, &run).await;
    for (says, told) in [(&["合并吧"][..], 0), (&["改一下标题", "再补一段"][..], 1)] {
        stop(&h.app).await;
        h.app = served_app(&h.dir, |_| {});
        for text in says {
            h.app.sessions.record_message(&run, Actor::User, "lead", text).unwrap();
        }
        let last = sent(&events(&h.app, &run), says.last().unwrap());
        assert!(matches!(retract(&h, &run, json!({ "member": "lead" }), &last).await, Ok(ActionReply::Done)));
        h.app.recover().unwrap();
        assert_eq!(count(&events(&h.app, &run), "lead.failed"), told, "{says:?}");
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}
