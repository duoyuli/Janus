//! Flow tests of a chat in its agent's plan mode where the plan meets what the person does to their messages: one sent
//! now while the plan waits, and the one it was for taken back. The mode by itself is tested with the Solos.

use super::retract::{retract, sent};
use super::*;
use janus_session::action::ActionReply;

/// A chat with an agent of `kind` that has a plan mode and forgets what is taken back, switched to it by `control`.
async fn planning(name: &str, kind: &str, control: &str, via: &str) -> (Harness, String) {
    let h = harness(&format!("{name}-{kind}"), &[("lead", false), ("m1", true)], json!({}));
    let mut agent = h.app.k.db.get_config(ConfigKind::Agent, "fake").unwrap().unwrap();
    agent["kind"] = json!(kind);
    h.app.k.db.put_config(ConfigKind::Agent, "fake", &agent, now_ms()).unwrap();
    std::fs::write(h.dir.join("fake/plan-mode"), "").unwrap();
    std::fs::write(h.dir.join("fake/rewind"), "{}").unwrap();
    let id = h.app.solos.create_chat(janus_model::chat::NewChat {
        who: janus_model::who::One::Employee("m1".into()),
        ..Default::default()
    });
    let id = id.await.unwrap();
    wait_until(&h.app, &id, "it is open", |e| has(e, "session.controls")).await;
    act(&h, &id, json!({ "type": "control", "member": "lead", "id": control, "value": "plan", "via": via }));
    wait_until(&h.app, &id, "the switch", |e| has(e, "session.control")).await;
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "写一句问候 [change:hello.txt]" }));
    wait_until(&h.app, &id, "the plan", |e| !plans(e).is_empty()).await;
    (h, id)
}

fn plans(evs: &[Event]) -> Vec<Value> {
    let asked = evs.iter().filter(|e| e.kind == "approval.requested").filter_map(|e| e.data.clone());
    asked.filter(|d| d["plan"].is_object()).collect()
}

/// Sent now while a plan waits, a queued message takes its place: the agent hears that its plan is withdrawn the way it
/// takes an answer, and the message is the next turn.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_sent_now_takes_the_place_of_a_waiting_plan() {
    for (kind, control, via, withdrawn) in
        [("claude", "mode", "config", "plan answer None"), ("grok", "plan-mode", "mode", "plan answer cancelled")]
    {
        let (h, id) = planning("plan-now", kind, control, via).await;
        act(&h, &id, json!({ "type": "message", "member": "lead", "text": "先回答我" }));
        let m = sent(&events(&h.app, &id), "先回答我");
        let queued = |e: &[Event]| {
            e.iter().filter_map(|e| e.data.as_ref()).any(|d| d["id"] == m.as_str() && d["delivery"] == "queued")
        };
        wait_until(&h.app, &id, "queued", queued).await;
        let now = json!({ "type": "sendNow", "member": "lead", "id": m });
        assert!(matches!(h.app.holding.request_action(&id, &req(now)).await, Ok(ActionReply::Done)), "{kind}");
        let log = || std::fs::read_to_string(h.dir.join("fake/calls.log")).unwrap();
        let told = || log().contains("plan answer ");
        assert!(settle(&h.app, Duration::from_secs(10), told).await, "{kind}: {}", log());
        assert!(log().lines().any(|l| l == withdrawn), "{kind}: {}", log());
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}

/// The agent forgets the chat's first message in a session of its own, which goes on in the mode the chat is in by then:
/// the plan approved, it does not plan again because the person once switched to that.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_that_forgot_a_planned_message_does_not_plan_again() {
    for (kind, control, yes) in [("claude", "mode", "approve_auto"), ("codex", "collaboration_mode", "approve")] {
        let (h, id) = planning("plan-forgot", kind, control, "config").await;
        let plan = plans(&events(&h.app, &id)).remove(0);
        let o = plan["options"].as_array().unwrap().iter().find(|o| o["plan"] == yes).unwrap();
        act(
            &h,
            &id,
            json!({ "type": "approve", "key": plan["key"], "member": "lead", "allow": true, "option": o["optionId"], "label": o["name"] }),
        );
        let over = |e: &[Event]| replied_with(e, "改好了 hello.txt") && e.last().unwrap().kind == "member.status";
        wait_until(&h.app, &id, "the change", over).await;

        let first = sent(&events(&h.app, &id), "写一句问候 [change:hello.txt]");
        let taken = retract(&h, &id, json!({ "member": "lead" }), &first).await;
        assert!(matches!(taken, Ok(ActionReply::Done)), "{kind}: {:?}", taken.err());
        wait_until(&h.app, &id, "forgotten", |e| has(e, "session.rewind")).await;
        let evs = events(&h.app, &id);
        let how = evs.iter().find(|e| e.kind == "session.rewind").unwrap().data.clone().unwrap();
        assert!(how["done"] == true && how["from"].is_string(), "{kind}: {how}");

        act(&h, &id, json!({ "type": "message", "member": "lead", "text": "再写一份 [change:again.txt]" }));
        let came = |e: &[Event]| replied_with(e, "改好了 again.txt") || plans(e).len() > 1;
        wait_until(&h.app, &id, "what came of it", came).await;
        assert_eq!(plans(&events(&h.app, &id)).len(), 1, "{kind}: it planned again");
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}

fn replied_with(evs: &[Event], text: &str) -> bool {
    evs.iter().any(|e| e.kind == "member.message" && e.text.contains(text))
}
