//! A chat going back into its session: the way its agent does that, and what becomes of the session when it
//! does not work.

use super::*;
use crate::testkit::{chat, restart};
use janus_model::chat::NewChat;
use janus_model::who::One;

/// A scene whose one member runs on an agent of `kind`.
fn scene_on(name: &str, kind: &str) -> Harness {
    scene_within(name, kind, Duration::from_secs(60))
}

/// `scene_on`, its sessions given `startup` to open.
fn scene_within(name: &str, kind: &str, startup: Duration) -> Harness {
    let h = harness_with(name, &[("m1", true)], json!({}), |c| c.sessions.startup_timeout = startup);
    match kind {
        "pi" => on_pi(&h, "m1"),
        _ => {
            account(&h, "one", kind);
            on_agent(&h, "m1", "one");
        }
    }
    h
}

/// A chat that had its first turn and is not open any more.
async fn closed_chat(h: &Harness) -> String {
    let id = chat(&h.solos, "m1", "你好").await;
    wait_until(&h.solos, &id, "the first reply", |e| replied(e, "你好")).await;
    wait_until(&h.solos, &id, "its turn over", |e| has_note(e, "turn_over")).await;
    restart(&h.solos, &id).await;
    id
}

fn has_note(evs: &[Event], note: &str) -> bool {
    data_of(evs, "member.status").iter().any(|d| d["note"] == note)
}

/// The sessions the chat was in, in order.
fn sessions(evs: &[Event]) -> Vec<String> {
    data_of(evs, "member.status").iter().filter_map(|d| d["session"].as_str().map(str::to_owned)).collect()
}

async fn say(h: &Harness, id: &str, text: &str) {
    let body = json!({ "type": "message", "member": "lead", "text": text });
    assert!(request(h, id, &req(body)).await.is_ok());
}

/// What `fake/fail-load` asks the agent to answer.
fn fail_load(h: &Harness, how: &str) {
    std::fs::write(h.dir.join("fake/fail-load"), how).unwrap();
}

/// An agent goes back with `session/resume` where it declares it, with `session/load` where that is all it
/// has. Either way it is the same session, nothing it replays shows, and the person is told nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_is_gone_back_into_the_agents_own_way() {
    for (kind, resumes) in
        [("claude", true), ("claude", false), ("pi", false), ("opencode", true), ("grok", true), ("antigravity", true)]
    {
        let case = format!("{kind} {resumes}");
        let h = scene_on(&format!("reopen-{kind}-{resumes}"), kind);
        if !resumes {
            std::fs::write(h.dir.join("fake/no-resume"), "").unwrap();
        }
        std::fs::write(h.dir.join("fake/commands"), "").unwrap();
        // It asks something before it answers, and waits for that.
        std::fs::write(h.dir.join("fake/load-asks"), "").unwrap();
        let id = closed_chat(&h).await;
        say(&h, &id, "还在吗").await;
        wait_until(&h.solos, &id, &format!("{case}: the reply"), |e| replied(e, "还在吗")).await;
        let evs = events(&h.solos, &id);
        let all = sessions(&evs);
        assert!(all.len() == 2 && all[0] == all[1], "{case}: {all:?}");
        let way = if resumes { "asked session/resume" } else { "asked session/load" };
        let calls = h.calls();
        assert!(calls.contains(way) && calls.matches("asked session/").count() == 1, "{case}: {calls}");
        assert!(calls.contains("asked while loading"), "{case}: {calls}");
        assert!(!evs.iter().any(|e| e.text.contains("回放的旧回复")), "{case}: history came in as news");
        assert!(!has(&evs, "session.replaced") && !has(&evs, "approval.requested"), "{case}");
        // The list it sent right after its answer is the one on record.
        let listed = data_of(&evs, "session.commands");
        assert!(listed.iter().any(|d| d["commands"].to_string().contains("after-load")), "{case}: {listed:?}");
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}

/// Only an agent that says it has no such session costs the chat its session: a new one goes on with what was
/// said, and the person reads why. Codex and Pi go back into one whose record is gone as if it were there.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_that_is_gone_is_replaced_and_says_so() {
    for (kind, how) in [
        ("claude", ""),
        ("codex", ""),
        ("codex", "forgets"),
        ("pi", ""),
        ("pi", "forgets"),
        ("opencode", ""),
        ("grok", ""),
        ("antigravity", ""),
    ] {
        let case = format!("{kind} {how:?}");
        let h = scene_on(&format!("gone-{kind}-{how}"), kind);
        let id = closed_chat(&h).await;
        fail_load(&h, how);
        say(&h, &id, "还在吗").await;
        wait_until(&h.solos, &id, &format!("{case}: the reply"), |e| replied(e, "还在吗")).await;
        let evs = events(&h.solos, &id);
        let all = sessions(&evs);
        assert!(all.len() == 2 && all[0] != all[1], "{case}: {all:?}");
        let told = data_of(&evs, "session.replaced");
        assert_eq!(told.len(), 1, "{case}");
        assert_eq!(
            (&told[0]["why"], &told[0]["earlier"], &told[0]["history"]),
            (&json!("gone"), &json!(all[0]), &json!(true)),
            "{case}"
        );
        let said = evs.iter().find(|e| e.kind == "session.replaced").unwrap();
        assert!(said.text.starts_with("换了新会话：") && said.text.contains("找不到原来的会话了"), "{}", said.text);
        let history = data_of(&evs, "session.prompt").into_iter().find(|d| d["channel"] == "history");
        assert!(history.unwrap()["prompt"].as_str().unwrap().contains("你好"), "{case}");
        // The next time it goes back into the new one.
        std::fs::remove_file(h.dir.join("fake/fail-load")).unwrap();
        restart(&h.solos, &id).await;
        say(&h, &id, "继续").await;
        wait_until(&h.solos, &id, &format!("{case}: back again"), |e| replied(e, "继续")).await;
        assert_eq!(sessions(&events(&h.solos, &id)).last(), all.last(), "{case}");
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}

/// Codex's record being where it keeps them, its word that it is back is enough: nothing is replayed then.
#[tokio::test(flavor = "multi_thread")]
async fn a_codex_session_with_its_record_is_resumed() {
    let h = scene_on("reopen-codex", "codex");
    std::fs::write(h.dir.join("fake/own-sessions"), "").unwrap();
    let id = closed_chat(&h).await;
    say(&h, &id, "还在吗").await;
    wait_until(&h.solos, &id, "the reply", |e| replied(e, "还在吗")).await;
    let all = sessions(&events(&h.solos, &id));
    assert!(all.len() == 2 && all[0] == all[1], "{all:?}");
    assert!(h.calls().contains("asked session/resume"), "{}", h.calls());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Anything else that goes wrong leaves the session: the person reads what it was, no new one is opened, and
/// the next message goes back into it, with the one that found it closed.
#[tokio::test(flavor = "multi_thread")]
async fn a_failure_to_go_back_keeps_the_session() {
    let in_use = json!({ "code": -32600, "message": "Invalid request",
        "data": { "reason": "thread_active_writer", "details": "thread s-1 already has an active writer" } });
    let cases = [
        ("signed-out", "claude", json!({ "code": -32000, "message": "Authentication required" }).to_string()),
        ("its-fault", "opencode", json!({ "code": -32603, "message": "Internal error" }).to_string()),
        ("hangs", "claude", "hang".to_string()),
        ("in-use", "codex", in_use.to_string()),
    ];
    let mut tried = tokio::task::JoinSet::new();
    for (name, kind, how) in cases {
        tried.spawn(async move {
            let startup = if how == "hang" { 2 } else { 60 };
            let h = scene_within(&format!("kept-{name}"), kind, Duration::from_secs(startup));
            let id = closed_chat(&h).await;
            let before = sessions(&events(&h.solos, &id));
            fail_load(&h, &how);
            say(&h, &id, "还在吗").await;
            wait_until(&h.solos, &id, &format!("{name}: why"), |e| {
                data_of(e, "run.failed").iter().any(|d| d["reason"] == "not_reopened")
            })
            .await;
            let evs = events(&h.solos, &id);
            let text = &evs.iter().rfind(|e| e.kind == "run.failed").unwrap().text;
            assert!(text.contains("会话还在"), "{name}: {text}");
            assert_eq!(h.calls().matches("layer new").count(), 1, "{name}: no new session: {}", h.calls());
            assert_eq!(sessions(&evs), before, "{name}");
            assert!(!has(&evs, "session.replaced"), "{name}");

            std::fs::remove_file(h.dir.join("fake/fail-load")).unwrap();
            say(&h, &id, "现在呢").await;
            let asked = |e: &[Event]| {
                data_of(e, "session.prompt").iter().any(|d| {
                    let said = d["prompt"].as_str().unwrap_or_default();
                    d["via"].is_null() && said.contains("还在吗") && said.contains("现在呢")
                })
            };
            wait_until(&h.solos, &id, &format!("{name}: both messages"), asked).await;
            let all = sessions(&events(&h.solos, &id));
            assert!(all.len() == 2 && all[0] == all[1], "{name}: {all:?}");
            let _ = std::fs::remove_dir_all(&h.dir);
        });
    }
    while let Some(one) = tried.join_next().await {
        one.unwrap();
    }
}

/// A session its last process has not let go of yet is asked for again until it has.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_still_in_use_is_waited_for() {
    let h = scene_on("reopen-in-use", "codex");
    std::fs::write(h.dir.join("fake/own-sessions"), "").unwrap();
    let id = closed_chat(&h).await;
    let held = json!({ "code": -32600, "message": "held", "data": { "reason": "thread_active_writer" }, "times": 3 });
    fail_load(&h, &held.to_string());
    say(&h, &id, "还在吗").await;
    wait_until(&h.solos, &id, "the reply", |e| replied(e, "还在吗")).await;
    let all = sessions(&events(&h.solos, &id));
    assert!(all.len() == 2 && all[0] == all[1], "{all:?}");
    assert_eq!(h.calls().matches("refused session/resume").count(), 3, "{}", h.calls());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A chat opened and never written in has nothing to lose: an agent that kept no record of it costs the
/// person no explanation.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_nobody_wrote_in_is_replaced_without_a_word() {
    let h = scene_on("gone-unused", "claude");
    let id = h.solos.create_chat(NewChat { who: One::Employee("m1".into()), ..NewChat::default() }).await.unwrap();
    wait_until(&h.solos, &id, "open", |e| !sessions(e).is_empty()).await;
    restart(&h.solos, &id).await;
    fail_load(&h, "");
    say(&h, &id, "你好").await;
    wait_until(&h.solos, &id, "the reply", |e| replied(e, "你好")).await;
    assert!(!has(&events(&h.solos, &id), "session.replaced"));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A chat's session broke off and left, and the chat is open again before what follows that is seen to: the new
/// session is the one Janus has, and nothing of the old one's end reaches it. The stand-in moves only a chat
/// nobody opened again.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_that_broke_off_leaves_the_chat_opened_again_alone() {
    for case in ["out-of-quota", "stand-in", "agent-exits"] {
        let h = scene_on(&format!("reopened-{case}"), "claude");
        if case == "stand-in" {
            account(&h, "other", "claude");
            h.solos.agents.stand_in("one", "other").unwrap();
        }
        let id = chat(&h.solos, "m1", "你好").await;
        wait_until(&h.solos, &id, "its turn over", |e| has_note(e, "turn_over")).await;
        let old = h.solos.solo(&id).unwrap();

        // Whoever opens it again has its turn first, as a message that came at that moment does.
        let turn = h.solos.registry.revival(&id).await;
        if case == "agent-exits" {
            let conn = old.hub.st.lock().unwrap().sessions.values().next().unwrap().conn.clone();
            conn.kill().await;
        } else {
            quota_out(&h, "one", true);
            act(&h, &id, json!({ "type": "message", "member": "lead", "text": "还有别的吗" }));
        }
        let left = tokio::time::timeout(Duration::from_secs(20), h.solos.registry.gone(&id)).await;
        assert!(left.is_ok(), "{case}: the old session leaves");
        let new = h.solos.reopen(&id, janus_model::seats::Asker::Person).unwrap();
        drop(turn);
        let old = Arc::downgrade(&{ old });
        let over = settle(&h.solos, Duration::from_secs(20), || old.strong_count() == 0).await;
        assert!(over, "{case}: the old session is seen to");

        assert!(h.solos.solo(&id).is_some_and(|now| Arc::ptr_eq(&now, &new)), "{case}: the new session is there");
        wait_until(&h.solos, &id, &format!("{case}: it opened"), |e| sessions(e).len() == 2).await;
        if case != "agent-exits" {
            quota_out(&h, "one", false);
        }
        say(&h, &id, "还在吗").await;
        wait_until(&h.solos, &id, &format!("{case}: the reply"), |e| replied(e, "还在吗")).await;
        let evs = events(&h.solos, &id);
        for kind in ["run.failed", "quota.ran_out", "session.moved"] {
            assert!(!has(&evs, kind), "{case}: {kind}");
        }
        assert_eq!((status(&h.solos, &id).as_str(), sessions(&evs).len()), ("running", 2), "{case}");
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}
