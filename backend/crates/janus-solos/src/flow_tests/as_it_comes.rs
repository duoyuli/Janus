//! A turn as its agent does it: what it says and thinks goes on record in the order it came, its context is
//! on record once, and what it asks holds up nothing else.

use super::*;
use crate::testkit::chat;
use std::collections::HashSet;

fn go(h: &Harness) {
    std::fs::write(h.dir.join("fake/play-go"), "").unwrap();
}

/// A chat with `m1`, its first message `text`.
async fn chat_with(name: &str, text: &str) -> (Harness, String) {
    let h = harness(name, &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h.solos, "m1", text).await;
    (h, id)
}

/// What the session said, thought and ran, in the order it is on record.
fn told(evs: &[Event]) -> Vec<(&str, String)> {
    evs.iter()
        .filter_map(|e| {
            let text = || e.data.as_ref().unwrap()["text"].as_str().unwrap().to_string();
            match e.kind() {
                EventKind::MemberThought => Some(("想", text())),
                EventKind::MemberMessage => Some(("说", text())),
                EventKind::ToolCall => Some(("做", e.text.clone())),
                _ => None,
            }
        })
        .collect()
}

/// Thoughts and messages are on record as they came, each message of the agent's one of its own where the agent
/// tells them apart (`messageId`), and by their order alone where it does not. What previews them live never
/// holds a thought and a message at once, so a page has them in the same order.
#[tokio::test(flavor = "multi_thread")]
async fn thoughts_and_messages_are_on_record_as_they_came() {
    let named: &[(&str, &str)] = &[
        ("想", "先想一下。"),
        ("说", "先说一句。"),
        ("想", "再想。"),
        ("想", "另起一段想。"),
        ("说", "第二条。"),
        ("说", "\n\n第三条。"),
        ("做", "ls"),
        ("想", "看过了。"),
        ("说", "收尾。"),
    ];
    let bare: &[(&str, &str)] =
        &[("想", "先想。"), ("说", "先说。"), ("想", "再想。"), ("说", "再说。"), ("做", "ls"), ("说", "收尾。")];
    for (play, want) in [("pieces", named), ("pieces-bare", bare)] {
        let h = harness(play, &[("lead", false), ("m1", true)], json!({}));
        let mut frames = h.solos.k.live.subscribe();
        let id = chat(&h.solos, "m1", &format!("[play:{play}] 开始")).await;
        // Nothing comes for a while, so the last of it goes on record too.
        wait_until(&h.solos, &id, "the last words", |e| told(e).iter().any(|(_, t)| t == "收尾。")).await;
        let evs = events(&h.solos, &id);
        let got = told(&evs);
        assert_eq!(got.iter().map(|(k, t)| (*k, t.as_str())).collect::<Vec<_>>(), want, "{play}");
        while let Ok(f) = frames.try_recv() {
            if f.data["kind"] == "say" {
                assert!(f.data["text"] == "" || f.data["thought"] == "", "{}", f.data);
            }
        }
        go(&h);
        wait_until(&h.solos, &id, "the reply", |e| e.iter().any(|e| e.kind == "turn.ended" || e.text.contains("回复")))
            .await;
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}

/// The context readings of a turn are one record once it is over, with the fullest it was. Until then the
/// session itself knows the newest, and a page is told to read it.
#[tokio::test(flavor = "multi_thread")]
async fn a_turns_context_is_on_record_once() {
    let h = harness("readings", &[("lead", false), ("m1", true)], json!({}));
    let mut frames = h.solos.k.live.subscribe();
    let id = chat(&h.solos, "m1", "[play:readings] 开始").await;
    let now = || h.solos.solo(&id).and_then(|s| s.hub.now().into_iter().find_map(|n| n.context)).and_then(|c| c.used);
    eventually("the newest reading", || now() == Some(120_000)).await;
    assert!(!has(&events(&h.solos, &id), "session.usage"), "none on record yet");
    let mut said = 0;
    while let Ok(f) = frames.try_recv() {
        said += usize::from(f.data["kind"] == "now");
    }
    assert!(said > 0, "a page is told");
    go(&h);
    wait_until(&h.solos, &id, "the reading on record", |e| has(e, "session.usage")).await;
    wait_until(&h.solos, &id, "the reply", |e| e.iter().any(|e| e.text.contains("回复"))).await;
    let readings = data_of(&events(&h.solos, &id), "session.usage");
    let context: Vec<&Value> = readings.iter().filter(|d| d["used"].is_i64()).collect();
    assert_eq!(context.len(), 1, "{readings:?}");
    assert_eq!((&context[0]["used"], &context[0]["peak"]), (&json!(40_000), &json!(120_000)));
    assert_eq!(context[0]["cost"]["amount"], 0.02);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// An open session says whether its agent takes a message into the running turn, as the agent declared it.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_says_whether_its_agent_steers() {
    for steers in [true, false] {
        let h = harness(&format!("steers-{steers}"), &[("lead", false), ("m1", true)], json!({}));
        if steers {
            std::fs::write(h.dir.join("fake/steer"), "").unwrap();
        }
        let id = chat(&h.solos, "m1", "你好").await;
        let now = || h.solos.solo(&id).and_then(|s| s.hub.now().first().map(|n| n.steers));
        eventually("its session open", || now().is_some()).await;
        assert_eq!(now(), Some(steers));
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}

/// What its session says of its context between turns (Codex does once it is back in a session) is shown, and
/// what another session of the same agent's says is not taken for it.
#[tokio::test(flavor = "multi_thread")]
async fn a_context_told_between_turns_is_the_sessions_own() {
    let h = harness("between", &[("lead", false), ("m1", true)], json!({}));
    std::fs::write(h.dir.join("fake/context-after"), "").unwrap();
    let mut frames = h.solos.k.live.subscribe();
    let id = chat(&h.solos, "m1", "你好").await;
    let now = || h.solos.solo(&id).and_then(|s| s.hub.now().into_iter().find_map(|n| n.context)).and_then(|c| c.used);
    eventually("the context told after the turn", || now() == Some(77_000)).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(now(), Some(77_000), "the session beside it has a context of its own");
    assert!(std::iter::from_fn(|| frames.try_recv().ok()).any(|f| f.data["kind"] == "now"), "a page is told");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The keys of what is asked and not settled.
fn open(evs: &[Event]) -> Vec<String> {
    let keys = |kind: &str| data_of(evs, kind).iter().map(|d| d["key"].as_str().unwrap().to_string()).collect();
    let mut asked: Vec<String> = keys("approval.requested");
    let gone: HashSet<String> = ["approval.granted", "approval.denied", "decision.withdrawn"]
        .iter()
        .flat_map(|k| -> Vec<String> { keys(k) })
        .collect();
    asked.retain(|k| !gone.contains(k));
    asked
}

/// An interrupt while two requests are out withdraws both, and ends the turn; the next message starts another.
/// A message sent while they wait goes in after the turn, not before.
#[tokio::test(flavor = "multi_thread")]
async fn an_interrupt_withdraws_all_that_is_asked() {
    let (h, id) = chat_with("ask-two-interrupt", "[ask-two] 发布").await;
    wait_until(&h.solos, &id, "what it says meanwhile", |e| told(e).iter().any(|(_, t)| t.contains("文档看完了")))
        .await;
    assert_eq!(open(&events(&h.solos, &id)).len(), 2);
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "先别发" }));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!replied(&events(&h.solos, &id), "先别发") && open(&events(&h.solos, &id)).len() == 2);
    act(&h, &id, json!({ "type": "interrupt", "member": "lead" }));
    wait_until(&h.solos, &id, "both withdrawn", |e| count(e, "decision.withdrawn") == 2).await;
    assert!(open(&events(&h.solos, &id)).is_empty());
    let next = json!({ "type": "message", "member": "lead", "text": "还在吗" });
    assert!(matches!(request(&h, &id, &req(next)).await, Ok(janus_session::action::ActionReply::Done)));
    wait_until(&h.solos, &id, "the next turn", |e| {
        e.iter().any(|e| e.kind == "member.message" && e.text.contains("还在吗"))
    })
    .await;
    assert!(!has(&events(&h.solos, &id), "approval.granted"));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Codex ends its turn when a command is refused, to hear what to do instead: the chat waits for that, and its
/// session goes on. A turn that ends so with nothing refused is a failure as before.
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_that_ends_on_a_refusal_waits_for_the_person() {
    let (h, id) = chat_with("ask-once", "[ask-once] 推送").await;
    wait_until(&h.solos, &id, "the request", |e| has(e, "approval.requested")).await;
    let key = open(&events(&h.solos, &id)).pop().unwrap();
    act(&h, &id, json!({ "type": "approve", "key": key, "allow": false, "option": "r1" }));
    let waits = |e: &[Event]| data_of(e, "member.status").iter().any(|d| d["status"] == "waiting_for_input");
    wait_until(&h.solos, &id, "the chat waits or fails", |e| waits(e) || has(e, "run.failed")).await;
    assert!(!has(&events(&h.solos, &id), "run.failed"));
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "先别推，改好再说" }));
    wait_until(&h.solos, &id, "the next turn", |e| replied(e, "先别推，改好再说")).await;
    assert_eq!(h.calls().lines().filter(|l| l.starts_with("chat session")).count(), 1, "the same session");

    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "[stop:cancelled] 再来" }));
    wait_until(&h.solos, &id, "a failure", |e| has(e, "run.failed")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}
