//! Chats with one digital employee (`Solos::create_chat`, docs/domains/20261120-chats.md): the
//! turns of a conversation, what the person sends while one runs, reopening after a restart.

use super::*;
use crate::testkit::{chat, new_loop, restart};
use janus_model::chat::NewChat;
use janus_model::who::One;
use janus_session::action::{ActionReply, Refused};

/// Give `employee` standing instructions, so its sessions have a system layer of the person's own.
fn with_instructions(h: &Harness, employee: &str) {
    let r = janus_library::testkit::test_employee(employee, json!({ "agent": "fake", "prompt": "像朋友一样聊" }));
    h.solos.k.db.put_config(ConfigKind::Employee, employee, &r, now_ms()).unwrap();
}

/// The system layers the stand-in agent saw, in order: (`new` or `load`, session, layer).
fn layers(h: &Harness) -> Vec<(String, String, String)> {
    h.calls()
        .lines()
        .filter_map(|l| l.strip_prefix("layer "))
        .map(|l| {
            let mut p = l.splitn(3, ' ');
            let (m, s, t) = (p.next().unwrap(), p.next().unwrap(), p.next().unwrap());
            (m.to_string(), s.to_string(), serde_json::from_str::<String>(t).unwrap())
        })
        .collect()
}

/// What Janus recorded as going into the system layer (`session.prompt` with a `via`), by channel.
fn recorded_layer(evs: &[Event]) -> Vec<String> {
    evs.iter()
        .filter(|e| e.kind.as_str() == "session.prompt")
        .filter_map(|e| e.data.as_ref().filter(|d| d["via"].is_string()))
        .map(|d| d["channel"].as_str().unwrap_or_default().to_string())
        .collect()
}

/// After a restart the chat is not live; the next message reopens it, back in the session it had.
/// The session is loaded with exactly the system layer it opened with, so the agent is told
/// nothing again: no history, no second copy of the instructions, and nothing new recorded.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_reopens_with_the_next_message() {
    let h = harness("chat-reopen", &[("lead", false), ("m1", true)], json!({}));
    with_instructions(&h, "m1");
    let id = chat(&h.solos, "m1", "你好").await;
    wait_until(&h.solos, &id, "the first reply", |e| replied(e, "你好")).await;
    let sid = events(&h.solos, &id)
        .iter()
        .find_map(|e| {
            e.data.as_ref()?["session"].as_str().filter(|_| e.kind.as_str() == "member.status").map(str::to_owned)
        })
        .unwrap();
    let before = recorded_layer(&events(&h.solos, &id));
    assert_eq!(before, vec!["instructions".to_string()], "a new chat records only the employee's instructions");

    restart(&h.solos, &id).await;
    let body = json!({ "type": "message", "member": "lead", "text": "还在吗" });
    assert!(matches!(request(&h, &id, &req(body)).await, Ok(ActionReply::Done)));
    wait_until(&h.solos, &id, "the reply after reopening", |e| replied(e, "还在吗")).await;
    assert!(h.calls().contains(&format!("load {sid}")), "the old session is loaded");
    assert_eq!(status(&h.solos, &id), "running");
    let seen = layers(&h);
    assert_eq!(seen.len(), 2, "{seen:?}");
    assert_eq!((seen[1].0.as_str(), seen[1].1.as_str()), ("load", sid.as_str()));
    assert_eq!(seen[1].2, seen[0].2, "the loaded session gets the system layer it opened with");
    assert!(seen[1].2.contains("像朋友一样聊") && !seen[1].2.contains("最近的对话"), "{}", seen[1].2);
    assert_eq!(recorded_layer(&events(&h.solos, &id)), before, "nothing new went into the loaded session");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A chat whose old session cannot be loaded goes on in a new one that gets the conversation so
/// far, recorded as history and never as Janus's collaboration instructions. Codex reads its
/// system layer from its environment, so it gets a new runtime started with the history in it.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_that_cannot_load_its_session_starts_one_with_its_history() {
    for kind in ["claude", "codex"] {
        let h = harness(&format!("chat-fresh-{kind}"), &[("lead", false), ("m1", true)], json!({}));
        let mut c = h.solos.k.db.get_config(ConfigKind::Agent, "fake").unwrap().unwrap();
        c["kind"] = json!(kind);
        h.solos.k.db.put_config(ConfigKind::Agent, "fake", &c, now_ms()).unwrap();
        with_instructions(&h, "m1");
        let id = chat(&h.solos, "m1", "你好").await;
        wait_until(&h.solos, &id, "the first reply", |e| replied(e, "你好")).await;

        restart(&h.solos, &id).await;
        std::fs::write(h.dir.join("fake").join("fail-load"), "").unwrap();
        let body = json!({ "type": "message", "member": "lead", "text": "还在吗" });
        assert!(matches!(request(&h, &id, &req(body)).await, Ok(ActionReply::Done)));
        wait_until(&h.solos, &id, "the reply in a new session", |e| replied(e, "还在吗")).await;
        let seen = layers(&h);
        let (method, _, layer) = seen.last().unwrap();
        assert_eq!(method, "new", "{kind}: {seen:?}");
        assert!(layer.contains("最近的对话") && layer.contains("你好"), "{kind}: {layer}");
        assert!(layer.contains("像朋友一样聊") && !layer.contains("还在吗"), "{kind}: {layer}");
        let channels = recorded_layer(&events(&h.solos, &id));
        assert_eq!(channels, vec!["instructions", "history", "instructions"], "{kind}");
        // A chat in English gets its history in English.
        let english = crate::solo::conversation::said_so_far(&events(&h.solos, &id), janus_base::lang::Lang::En);
        assert!(
            english.starts_with("This conversation with the user continues")
                && english.contains("Recent conversation:\n"),
            "{english}"
        );
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}

/// A first message the service refuses (an image that is not one) does not title the chat; the
/// first one it takes does (FL-15).
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_message_does_not_title_a_chat() {
    let h = harness("chat-title", &[("lead", false), ("m1", true)], json!({}));
    let id = h.solos.create_chat(NewChat { who: One::Employee("m1".into()), ..NewChat::default() }).await.unwrap();
    let r = h.solos.solo(&id).unwrap();
    let bad = json!({ "type": "message", "member": "lead", "text": "草稿", "images": [{ "data": "not base64!", "name": "x.png" }] });
    assert!(h.solos.solo_action(&r, &action_of(bad)).is_err());
    assert_eq!(serde_json::to_value(h.solos.k.db.record(&id).unwrap().unwrap()).unwrap()["goal"], "");
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "正式的问题" }));
    assert_eq!(serde_json::to_value(h.solos.k.db.record(&id).unwrap().unwrap()).unwrap()["goal"], "正式的问题");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Switching the model (or any control) of an open chat keeps the chat working: the next message
/// is answered in the same session.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_takes_messages_after_a_control_switch() {
    let h = harness("chat-control", &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h.solos, "m1", "你好").await;
    wait_until(&h.solos, &id, "the first reply", |e| replied(e, "你好")).await;
    act(&h, &id, json!({ "type": "control", "member": "lead", "id": "mode", "value": "full", "via": "config" }));
    wait_until(&h.solos, &id, "the switch", |e| has(e, "session.control")).await;
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "换了之后" }));
    wait_until(&h.solos, &id, "the reply after the switch", |e| replied(e, "换了之后")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Stopping a chat's turn leaves the chat waiting for the next message: no takeover, and the next
/// message is answered in the same session.
#[tokio::test(flavor = "multi_thread")]
async fn stopping_a_chat_turn_waits_for_the_next_message() {
    let h = harness("chat-stop", &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h.solos, "m1", "[slow] 想一想").await;
    wait_until(&h.solos, &id, "the turn at work", |e| {
        e.iter()
            .any(|x| x.kind.as_str() == "session.prompt" && x.data.as_ref().is_some_and(|d| d["channel"] == "followup"))
    })
    .await;
    act(&h, &id, json!({ "type": "interrupt", "member": "lead" }));
    wait_until(&h.solos, &id, "the stop", |e| has(e, "session.interrupted")).await;
    let stop = events(&h.solos, &id).into_iter().find(|e| e.kind.as_str() == "session.interrupted").unwrap();
    assert!(stop.text.contains("停止") && !stop.text.contains("接管"), "{}", stop.text);
    assert!(!has(&events(&h.solos, &id), "session.taken_over"));
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "下一条" }));
    wait_until(&h.solos, &id, "the next reply", |e| replied(e, "下一条")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Messages queued behind a running turn go in as the person sent them: a slash command as a turn
/// of its own (joined to other words, the agent reads it as words), the plain messages before it
/// together. A sentence and `/compact` queued together make two turns, the second `/compact` alone.
#[tokio::test(flavor = "multi_thread")]
async fn a_queued_slash_command_goes_in_as_a_turn_of_its_own() {
    let h = harness("chat-queued-command", &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h.solos, "m1", "[hold] 先等等").await;
    wait_until(&h.solos, &id, "the turn at work", |e| {
        e.iter()
            .any(|x| x.kind.as_str() == "session.prompt" && x.data.as_ref().is_some_and(|d| d["channel"] == "followup"))
    })
    .await;
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "先看 README" }));
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "/compact" }));
    wait_until(&h.solos, &id, "both queued", |e| {
        e.iter()
            .filter(|x| x.kind.as_str() == "message.routed" && x.data.as_ref().unwrap()["delivery"] == "queued")
            .count()
            == 2
    })
    .await;
    std::fs::write(h.dir.join("fake/chat-go"), "").unwrap();
    wait_until(&h.solos, &id, "the command's own turn", |e| replied(e, "/compact")).await;
    let evs = events(&h.solos, &id);
    let replies: Vec<&str> = evs
        .iter()
        .filter(|e| e.kind.as_str() == "member.message")
        .map(|e| e.data.as_ref().unwrap()["text"].as_str().unwrap())
        .collect();
    assert_eq!(replies, ["回复：[hold] 先等等", "回复：先看 README", "回复：/compact"], "two turns, the command alone");
    let delivered: Vec<usize> = evs
        .iter()
        .filter(|e| e.kind.as_str() == "message.delivered")
        .map(|e| e.data.as_ref().unwrap()["ids"].as_array().unwrap().len())
        .collect();
    assert_eq!(delivered, [1, 1], "each turn delivers its own");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A steered message the agent never confirms may still have reached it: it is on record as cut
/// into the turn, unconfirmed, and not sent again when the turn ends. One the agent turns down
/// with an error waits for the turn to end and goes in then.
#[tokio::test(flavor = "multi_thread")]
async fn a_steer_without_an_answer_is_not_sent_again() {
    let h = harness_with("chat-steer-unsure", &[("lead", false), ("m1", true)], json!({}), |c| {
        c.sessions.steer_timeout = Duration::from_millis(300)
    });
    std::fs::write(h.dir.join("fake/steer"), "").unwrap();
    std::fs::write(h.dir.join("fake/steer-mute"), "").unwrap();
    let at_work = |e: &[Event]| {
        e.iter()
            .filter(|x| {
                x.kind.as_str() == "session.prompt" && x.data.as_ref().is_some_and(|d| d["channel"] == "followup")
            })
            .count()
    };
    let id = chat(&h.solos, "m1", "[hold] 先等等").await;
    wait_until(&h.solos, &id, "the turn at work", |e| at_work(e) == 1).await;
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "补一句" }));
    let routed = |e: &[Event], how: &str| {
        e.iter().any(|x| x.kind.as_str() == "message.routed" && x.data.as_ref().is_some_and(|d| d["delivery"] == how))
    };
    wait_until(&h.solos, &id, "routed", |e| routed(e, "steer")).await;
    let evs = events(&h.solos, &id);
    let steer = evs
        .iter()
        .find(|e| e.kind.as_str() == "message.routed" && e.data.as_ref().unwrap()["delivery"] == "steer")
        .unwrap();
    assert_eq!(steer.data.as_ref().unwrap()["unconfirmed"], true, "no answer: it may have gone in");
    assert!(!has(&evs, "message.delivered"), "not on record as read");
    std::fs::write(h.dir.join("fake/chat-go"), "").unwrap();
    wait_until(&h.solos, &id, "the turn's reply", |e| replied(e, "[hold] 先等等")).await;
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "下一条" }));
    wait_until(&h.solos, &id, "the next turn", |e| replied(e, "下一条")).await;
    let evs = events(&h.solos, &id);
    assert!(!replied(&evs, "补一句"), "the steered message did not go in again as a turn");
    assert_eq!(h.calls().matches("steer 补一句").count(), 1, "steered once");

    // Turned down: it waits for the turn and goes in then.
    std::fs::remove_file(h.dir.join("fake/steer-mute")).unwrap();
    std::fs::write(h.dir.join("fake/steer-refuse"), "").unwrap();
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "[hold] 再等等" }));
    wait_until(&h.solos, &id, "the third turn at work", |e| at_work(e) == 3).await;
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "再补一句" }));
    wait_until(&h.solos, &id, "queued", |e| routed(e, "queued")).await;
    std::fs::write(h.dir.join("fake/chat-go"), "").unwrap();
    wait_until(&h.solos, &id, "the refused message as a turn", |e| replied(e, "再补一句")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A long reply is recorded whole, its end included: only the event's one-line text is cut.
#[tokio::test(flavor = "multi_thread")]
async fn a_long_reply_is_kept_whole() {
    let h = harness("chat-long-reply", &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h.solos, "m1", "[long] 写长一点").await;
    wait_until(&h.solos, &id, "the reply", |e| {
        e.iter().any(|x| {
            x.kind.as_str() == "member.message" && x.data.as_ref().unwrap()["text"].as_str().unwrap().contains("回复：")
        })
    })
    .await;
    let said: String = events(&h.solos, &id)
        .iter()
        .filter(|e| e.kind.as_str() == "member.message")
        .map(|e| e.data.as_ref().unwrap()["text"].as_str().unwrap().to_string())
        .collect();
    assert!(said.chars().count() > 12_000, "{}", said.chars().count());
    assert!(said.contains("第 500 行：") && said.ends_with("回复：[long] 写长一点"), "the end is kept");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A turn the agent ends short of done (its reply at the length limit, its steps at their limit,
/// a refusal) is on record with the reason, for the conversation to say what happened; the chat
/// goes on as usual.
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_stopped_short_is_on_record_with_its_reason() {
    let h = harness("chat-stopped", &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h.solos, "m1", "[stop:max_tokens] 写长一点").await;
    wait_until(&h.solos, &id, "the stop", |e| has(e, "turn.stopped")).await;
    let evs = events(&h.solos, &id);
    let stop = evs.iter().find(|e| e.kind.as_str() == "turn.stopped").unwrap();
    assert_eq!(stop.data.as_ref().unwrap()["reason"], "max_tokens");
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "接着写" }));
    wait_until(&h.solos, &id, "the next turn", |e| replied(e, "接着写")).await;
    assert_eq!(
        events(&h.solos, &id).iter().filter(|e| e.kind.as_str() == "turn.stopped").count(),
        1,
        "end_turn says nothing"
    );
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A notice the agent sends (Janus offers `session.notices`) is on record for the session to
/// show; it does not go back to the agent.
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_notice_is_on_record() {
    let h = harness("chat-notice", &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h.solos, "m1", "[notice] 你好").await;
    wait_until(&h.solos, &id, "the reply", |e| replied(e, "[notice] 你好")).await;
    let evs = events(&h.solos, &id);
    let notice = evs.iter().find(|e| e.kind.as_str() == "session.notice").expect("the notice");
    let d = notice.data.as_ref().unwrap();
    assert_eq!((d["severity"].as_str(), d["title"].as_str()), (Some("warning"), Some("MCP server unavailable")));
    assert_eq!(d["description"], "Continuing without it.");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A first message that cannot be sent (a picture that is not one) leaves the chat started: its
/// id comes back, so the page opens on it, and the chat says why the message did not go and what
/// it said, so the person can send it again.
#[tokio::test(flavor = "multi_thread")]
async fn a_first_message_that_cannot_go_leaves_the_chat_and_says_so() {
    let h = harness("chat-unsent", &[("lead", false), ("m1", true)], json!({}));
    let req = NewChat {
        who: One::Employee("m1".into()),
        text: "看看这张图".into(),
        images: vec![json!({ "data": "not base64!", "name": "a.png" })],
        ..NewChat::default()
    };
    let id = h.solos.create_chat(req).await.expect("the chat is there all the same");
    assert!(h.solos.k.db.record(&id).unwrap().is_some());
    let evs = events(&h.solos, &id);
    let notice = evs.iter().find(|e| e.kind.as_str() == "session.notice").expect("the chat says it");
    let d = notice.data.as_ref().unwrap();
    assert_eq!((d["severity"].as_str(), notice.actor.as_str()), (Some("warning"), "janus"));
    let said = d["description"].as_str().unwrap();
    assert!(said.contains("base64") && said.contains("看看这张图"), "{said}");
    assert!(!has(&evs, "user.message"), "nothing was sent");
}

/// The title chat `id` has on record.
fn title(h: &Harness, id: &str) -> String {
    h.solos.k.db.record(id).unwrap().unwrap().goal
}

/// The person's renaming of record `id` to `title`, as the service takes it.
async fn rename(h: &Harness, id: &str, title: &str) -> Result<ActionReply, Refused> {
    request(h, id, &req(json!({ "type": "rename", "title": title }))).await
}

/// The words a refusal gives the person.
fn refused_with(r: Result<ActionReply, Refused>) -> String {
    match r {
        Err(Refused::Invalid(err)) => err.to_string(),
        Err(other) => panic!("refused otherwise: {other:?}"),
        Ok(_) => panic!("not refused"),
    }
}

/// The person renames a chat before its first message: the title is kept trimmed and on record,
/// the first message does not replace it, the same title again records nothing, and an empty one
/// is refused with why. A chat whose session is closed is renamed without opening it, and a title
/// the log names but the row lost to a concurrent rename is stored again.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_keeps_the_title_the_person_gives_it() {
    let h = harness("chat-rename", &[("lead", false), ("m1", true)], json!({}));
    let id = h.solos.create_chat(NewChat { who: One::Employee("m1".into()), ..NewChat::default() }).await.unwrap();
    assert!(matches!(rename(&h, &id, "  周报草稿 \n").await, Ok(ActionReply::Done)));
    assert_eq!(title(&h, &id), "周报草稿");
    let renamed = |h: &Harness| -> Vec<Value> {
        events(&h.solos, &id).into_iter().filter(|e| e.kind() == EventKind::RunRenamed).filter_map(|e| e.data).collect()
    };
    assert_eq!(renamed(&h), vec![json!({ "title": "周报草稿" })]);

    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "帮我写周报" }));
    wait_until(&h.solos, &id, "the first reply", |e| replied(e, "帮我写周报")).await;
    assert_eq!(title(&h, &id), "周报草稿", "the first message does not replace the person's title");

    assert!(matches!(rename(&h, &id, "周报草稿").await, Ok(ActionReply::Done)));
    assert_eq!(renamed(&h).len(), 1, "the same title again records nothing");
    assert_eq!(refused_with(rename(&h, &id, " \n ").await), "标题不能为空");
    assert_eq!(title(&h, &id), "周报草稿");

    restart(&h.solos, &id).await;
    assert!(matches!(rename(&h, &id, "周报定稿").await, Ok(ActionReply::Done)));
    assert_eq!(title(&h, &id), "周报定稿");
    assert!(h.solos.solo(&id).is_none(), "renaming does not reopen the chat");
    assert_eq!(renamed(&h).len(), 2);

    // Two renames at once left the other title stored: the newest one again puts it right.
    h.solos.k.db.set_title(&id, janus_model::record::LogOwner::Solo, "周报草稿").unwrap();
    assert!(matches!(rename(&h, &id, "周报定稿").await, Ok(ActionReply::Done)));
    assert_eq!(title(&h, &id), "周报定稿");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A Loop's session is called by its Loop: renaming it is refused.
#[tokio::test(flavor = "multi_thread")]
async fn a_loops_session_is_not_renamed() {
    let h = harness("chat-rename-loop", &[("lead", false), ("m1", false)], json!({}));
    let (_, run) = new_loop(&h.solos, "看看仓库", Value::Null, false).await;
    let before = title(&h, &run);
    assert_eq!(refused_with(rename(&h, &run, "新名字").await), "只有任务和对话可以改名");
    assert_eq!(title(&h, &run), before);
    let _ = std::fs::remove_dir_all(&h.dir);
}
