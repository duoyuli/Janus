//! Flow tests of an agent that forgets what the person took back (`janus_session`'s `rewind`): the
//! scripted agent remembers a session's prompts and forgets them as its kind does (`fake_rewind.py`).

use super::retract::{prompts, retract, retraction, sent};
use super::*;
use janus_base::lang::Lang;
use janus_session::action::ActionReply;
use janus_session::history::{Speakers, recent_exchanges};
use janus_solos::testkit::{chat, restart};

/// A service whose chats are with an agent of `kind`, which forgets as the file `rewind` says.
fn forgets(name: &str, kind: &str, rewind: Value) -> Harness {
    let h = harness(name, &[("lead", false), ("m1", true)], json!({}));
    let mut agent = h.app.k.db.get_config(ConfigKind::Agent, "fake").unwrap().unwrap();
    agent["kind"] = json!(kind);
    h.app.k.db.put_config(ConfigKind::Agent, "fake", &agent, now_ms()).unwrap();
    std::fs::write(h.dir.join("fake/rewind"), rewind.to_string()).unwrap();
    h
}

/// The prompts the agent's model got the last time it was asked: what its session holds.
fn remembers(h: &Harness) -> Vec<String> {
    let calls = std::fs::read_to_string(h.dir.join("fake/calls.log")).unwrap();
    let last = calls.lines().rfind(|l| l.starts_with("remembers ")).unwrap();
    serde_json::from_str(last.splitn(3, ' ').nth(2).unwrap()).unwrap()
}

fn rewinds(evs: &[Event]) -> Vec<Value> {
    evs.iter().filter(|e| e.kind == "session.rewind").filter_map(|e| e.data.clone()).collect()
}

/// The chat `id` is told `text`, opened again for it when it is closed, and its agent answers.
async fn say(h: &Harness, id: &str, text: &str) {
    let body = json!({ "type": "message", "member": "lead", "text": text });
    assert!(matches!(h.app.holding.request_action(id, &req(body)).await, Ok(ActionReply::Done)));
    let answered = |e: &[Event]| {
        let of_it = |e: &Event| {
            e.kind == "session.prompt" && e.data.as_ref().unwrap()["prompt"].as_str().unwrap().ends_with(text)
        };
        e.iter().rposition(of_it).is_some_and(|at| has(&e[at..], "member.message") && has(&e[at..], "member.status"))
    };
    wait_until(&h.app, id, text, answered).await;
}

/// The person takes `text` back, and it is on record how the agent forgot it.
async fn take_back(h: &Harness, id: &str, text: &str) -> Value {
    let (m, n) = (sent(&events(&h.app, id), text), rewinds(&events(&h.app, id)).len());
    assert!(matches!(retract(h, id, json!({ "member": "lead" }), &m).await, Ok(ActionReply::Done)));
    wait_until(&h.app, id, "the agent asked to forget", |e| rewinds(e).len() > n).await;
    let evs = events(&h.app, id);
    assert_eq!(retraction(&evs, &m).unwrap()["read"], true, "on record at once, whatever becomes of it");
    let how = rewinds(&evs).pop().unwrap();
    assert_eq!(how["id"], m.as_str());
    how
}

/// Taken back after its turn, the agent forgets a message: the next one goes in as written, in the same
/// conversation, with what came before the one taken back still known, and after the session is opened again too.
async fn forgets_the_last_message(kind: &str) {
    let h = forgets(&format!("rewind-{kind}"), kind, json!({}));
    let id = chat(&h.app.solos, "m1", "记住甲").await;
    wait_until(&h.app, &id, "the first reply", |e| replied(e, "记住甲")).await;
    say(&h, &id, "记住乙").await;
    let how = take_back(&h, &id, "记住乙").await;
    assert_eq!(how["done"], true, "{how}");
    assert_eq!(how["from"].is_string(), kind == "antigravity", "only a fork goes on under another id: {how}");

    say(&h, &id, "记住了什么？").await;
    assert_eq!(remembers(&h), ["记住甲", "记住了什么？"]);
    let evs = events(&h.app, &id);
    assert_eq!(prompts(&evs).pop().unwrap(), "记住了什么？", "nothing is said of a message it does not know");
    let history = recent_exchanges(&evs, Speakers::You, Lang::Zh);
    assert!(history.contains("记住甲") && !history.contains("记住乙"), "nor to another agent: {history}");

    restart(&h.app.solos, &id).await;
    say(&h, &id, "重开以后呢？").await;
    assert_eq!(remembers(&h), ["记住甲", "记住了什么？", "重开以后呢？"]);
    let _ = std::fs::remove_dir_all(&h.dir);
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_code_forgets_the_last_message() {
    forgets_the_last_message("claude").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn codex_forgets_the_last_message() {
    forgets_the_last_message("codex").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn grok_forgets_the_last_message() {
    forgets_the_last_message("grok").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn antigravity_forgets_the_last_message() {
    forgets_the_last_message("antigravity").await;
}

/// Taken back while the agent works on it, with the next message sent at once: the turn stops, the agent forgets
/// it, and only then reads the next one. An agent still putting the stopped turn away is asked again.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_sent_at_once_waits_until_the_agent_forgot() {
    for kind in ["claude", "grok", "antigravity"] {
        let h = forgets(&format!("rewind-at-once-{kind}"), kind, json!({ "late": 3 }));
        std::fs::write(h.dir.join("fake/steer"), "").unwrap();
        let id = chat(&h.app.solos, "m1", "记住甲").await;
        wait_until(&h.app, &id, "the first reply", |e| replied(e, "记住甲")).await;
        act(&h, &id, json!({ "type": "message", "member": "lead", "text": "[slow] 记住乙" }));
        wait_until(&h.app, &id, "the turn at work", |e| prompts(e).len() == 2).await;
        let wrong = sent(&events(&h.app, &id), "[slow] 记住乙");
        assert!(matches!(retract(&h, &id, json!({ "member": "lead" }), &wrong).await, Ok(ActionReply::Done)));
        say(&h, &id, "记住丙").await;
        assert_eq!(remembers(&h), ["记住甲", "记住丙"], "{kind}");
        let evs = events(&h.app, &id);
        assert_eq!(retraction(&evs, &wrong).unwrap()["stopped"], true);
        assert_eq!(rewinds(&evs).len(), 1);
        assert_eq!(rewinds(&evs)[0]["done"], true, "{kind}: {:?}", rewinds(&evs));
        assert_eq!(prompts(&evs).pop().unwrap(), "记住丙", "{kind}");
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}

/// While the agent runs something in the background nothing is forgotten: in a session without that turn nobody
/// would hear of the command. The next message says what was taken back.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_forgotten_while_something_runs_in_the_background() {
    for kind in ["claude", "codex", "grok"] {
        let h = forgets(&format!("rewind-background-{kind}"), kind, json!({}));
        let id = chat(&h.app.solos, "m1", "记住甲").await;
        wait_until(&h.app, &id, "the first reply", |e| replied(e, "记住甲")).await;
        say(&h, &id, "[bg:one] 记住乙").await;
        wait_until(&h.app, &id, "the command", |e| has(e, "background.started")).await;
        let how = take_back(&h, &id, "[bg:one] 记住乙").await;
        assert_eq!(how["done"], false, "{kind}: {how}");
        say(&h, &id, "记住丙").await;
        assert_ne!(prompts(&events(&h.app, &id)).pop().unwrap(), "记住丙", "{kind}: told of what was taken back");
        std::fs::write(h.dir.join("fake/bg-one"), "").unwrap();
        wait_until(&h.app, &id, "the command over", |e| has(e, "background.ended")).await;
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}

/// The first message of a session has nothing before it to go back to: the same agent process goes on in a new
/// session, opened and set as the old one was, which closes. Opened again, the chat goes on in the new one.
#[tokio::test(flavor = "multi_thread")]
async fn taking_back_the_first_message_starts_the_session_over() {
    for kind in ["claude", "antigravity"] {
        let h = forgets(&format!("rewind-first-{kind}"), kind, json!({}));
        let id = chat(&h.app.solos, "m1", "记住甲").await;
        wait_until(&h.app, &id, "the first reply", |e| replied(e, "记住甲")).await;
        act(&h, &id, json!({ "type": "control", "member": "lead", "id": "model", "value": "big", "via": "config" }));
        wait_until(&h.app, &id, "the switch", |e| has(e, "session.control")).await;
        let how = take_back(&h, &id, "记住甲").await;
        assert_eq!(how["done"], true, "{how}");
        let calls = std::fs::read_to_string(h.dir.join("fake/calls.log")).unwrap();
        assert!(calls.contains(&format!("close {}", how["from"].as_str().unwrap())), "{calls}");
        assert_eq!(calls.matches("set model \"big\"").count(), 2, "what the person switched holds: {calls}");

        say(&h, &id, "记住乙").await;
        assert_eq!(remembers(&h), ["记住乙"], "{kind}");
        restart(&h.app.solos, &id).await;
        say(&h, &id, "还记得什么？").await;
        assert_eq!(remembers(&h), ["记住乙", "还记得什么？"], "{kind}");
        let calls = std::fs::read_to_string(h.dir.join("fake/calls.log")).unwrap();
        assert!(calls.contains(&format!("load {}", how["session"].as_str().unwrap())), "{calls}");
        assert!(!calls.contains(&format!("load {}", how["from"].as_str().unwrap())), "{calls}");
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}

/// Taken back just as the agent begins a turn by itself, the first message takes that turn along: the session it is
/// in closes, which is all there is to hear of it, and the chat waits for the person.
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_that_began_in_the_session_left_is_not_waited_for() {
    let h = forgets("rewind-began", "claude", json!({ "begins": true }));
    let id = chat(&h.app.solos, "m1", "记住甲").await;
    wait_until(&h.app, &id, "the first reply", |e| replied(e, "记住甲")).await;
    assert_eq!(take_back(&h, &id, "记住甲").await["done"], true);
    say(&h, &id, "记住乙").await;
    assert_eq!(remembers(&h), ["记住乙"]);
    assert!(!has(&events(&h.app, &id), "turn.began"));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// An agent that turns it down still has the message: the next one says to go by it instead, as for an agent that
/// cannot forget. Of two taken back one after the other, only the one it still has is spoken of.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_that_keeps_a_message_is_told_it_was_taken_back() {
    let h = forgets("rewind-refused", "claude", json!({ "refuse": "backgroundWork" }));
    let id = chat(&h.app.solos, "m1", "记住甲").await;
    wait_until(&h.app, &id, "the first reply", |e| replied(e, "记住甲")).await;
    say(&h, &id, "记住乙").await;
    let how = take_back(&h, &id, "记住乙").await;
    assert_eq!(how["done"], false);
    assert!(how["reason"].as_str().unwrap().contains("backgroundWork"), "{how}");
    say(&h, &id, "记住丙").await;
    let told = prompts(&events(&h.app, &id)).pop().unwrap();
    assert!(told.contains("我撤回了上一条消息") && told.contains("记住乙") && told.ends_with("记住丙"), "{told}");

    std::fs::write(h.dir.join("fake/rewind"), "{}").unwrap();
    assert_eq!(take_back(&h, &id, "记住丙").await["done"], true);
    say(&h, &id, "记住丁").await;
    let told = prompts(&events(&h.app, &id)).pop().unwrap();
    assert!(told.contains("记住乙") && !told.contains("记住丙") && told.ends_with("记住丁"), "{told}");
    assert_eq!(remembers(&h), ["记住甲", "记住乙", told.as_str()]);

    assert_eq!(take_back(&h, &id, "记住丁").await["done"], true);
    say(&h, &id, "记住戊").await;
    assert_eq!(remembers(&h).len(), 3, "taken back twice in a row, each is forgotten: {:?}", remembers(&h));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Taken back with the session closed, or with its agent gone as it was asked: the session forgets it when it opens
/// again, before it reads anything.
#[tokio::test(flavor = "multi_thread")]
async fn a_closed_session_forgets_when_it_opens_again() {
    for kind in ["claude", "grok", "antigravity"] {
        let h = forgets(&format!("rewind-closed-{kind}"), kind, json!({}));
        let id = chat(&h.app.solos, "m1", "记住甲").await;
        wait_until(&h.app, &id, "the first reply", |e| replied(e, "记住甲")).await;
        say(&h, &id, "记住乙").await;
        restart(&h.app.solos, &id).await;
        let m = sent(&events(&h.app, &id), "记住乙");
        assert!(matches!(retract(&h, &id, json!({ "member": "lead" }), &m).await, Ok(ActionReply::Done)));
        assert!(rewinds(&events(&h.app, &id)).is_empty(), "nothing opened for it");
        say(&h, &id, "记住丙").await;
        assert_eq!(remembers(&h), ["记住甲", "记住丙"], "{kind}");
        // Going back in with `session/resume` repeats no prompts: it is loaded for where they are.
        let calls = std::fs::read_to_string(h.dir.join("fake/calls.log")).unwrap();
        let asked: Vec<&str> = calls.lines().filter(|l| l.starts_with("asked session/")).collect();
        let once_more: &[&str] = if kind == "grok" { &[] } else { &["asked session/load"] };
        assert_eq!(asked, [&["asked session/resume"], once_more].concat(), "{kind}");

        std::fs::write(h.dir.join("fake/rewind"), r#"{"exit": true}"#).unwrap();
        assert_eq!(take_back(&h, &id, "记住丙").await["done"], false, "its agent is gone");
        wait_until_gone(&h, &id).await;
        std::fs::write(h.dir.join("fake/rewind"), "{}").unwrap();
        say(&h, &id, "记住丁").await;
        assert_eq!(remembers(&h), ["记住甲", "记住丁"], "{kind}");
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}

async fn wait_until_gone(h: &Harness, id: &str) {
    for _ in 0..200 {
        if !h.app.holding.live(id) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{id} is still live");
}

/// What else went in with the message stays: one put into a turn that ran for another is not taken out with that
/// turn, so the agent is told.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_put_into_anothers_turn_is_not_forgotten() {
    let h = forgets("rewind-steered", "claude", json!({}));
    std::fs::write(h.dir.join("fake/steer"), "").unwrap();
    let id = chat(&h.app.solos, "m1", "记住甲").await;
    wait_until(&h.app, &id, "the first reply", |e| replied(e, "记住甲")).await;
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "[slow] 记住乙" }));
    wait_until(&h.app, &id, "the turn at work", |e| prompts(e).len() == 2).await;
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "还有丙" }));
    let put_in = sent(&events(&h.app, &id), "还有丙");
    let has_it = |e: &Event| e.kind == "message.delivered" && e.data.as_ref().unwrap()["ids"][0] == put_in.as_str();
    wait_until(&h.app, &id, "put into the turn", |e| e.iter().any(has_it)).await;
    assert!(matches!(retract(&h, &id, json!({ "member": "lead" }), &put_in).await, Ok(ActionReply::Done)));
    say(&h, &id, "记住丁").await;
    let evs = events(&h.app, &id);
    assert!(rewinds(&evs).is_empty());
    let told = prompts(&evs).pop().unwrap();
    assert!(told.contains("还有丙") && told.ends_with("记住丁"), "{told}");
    assert_eq!(remembers(&h)[..2], ["记住甲", "[slow] 记住乙"]);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What the next message is to say of one the agent still has goes with the next words, past a slash command, and
/// only once.
#[tokio::test(flavor = "multi_thread")]
async fn what_was_taken_back_is_said_once_past_a_command() {
    let h = forgets("rewind-owed", "claude", json!({ "refuse": "backgroundWork" }));
    let id = chat(&h.app.solos, "m1", "记住甲").await;
    wait_until(&h.app, &id, "the first reply", |e| replied(e, "记住甲")).await;
    say(&h, &id, "记住乙").await;
    take_back(&h, &id, "记住乙").await;
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "/compact" }));
    wait_until(&h.app, &id, "the command ran", |e| replied(e, "/compact")).await;
    say(&h, &id, "记住丙").await;
    let told = prompts(&events(&h.app, &id)).pop().unwrap();
    assert!(told.contains("记住乙") && told.ends_with("记住丙"), "a command does not carry it: {told}");
    say(&h, &id, "记住丁").await;
    assert_eq!(prompts(&events(&h.app, &id)).pop().unwrap(), "记住丁", "said once");
    let _ = std::fs::remove_dir_all(&h.dir);
}
