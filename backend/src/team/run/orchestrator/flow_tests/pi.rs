//! Pi takes a session's opening when its process starts (docs/interfaces/20261031-acp_integration.md#pi_launch):
//! `pi-acp` declares no HTTP MCP and ignores `session/new`'s servers and `_meta`, so Janus hands the
//! board, the library's skills and the system layer to its launcher instead. The scripted agent
//! behind the stand-in Pi runtime acts as `pi-acp` does (`as_pi` in testdata/fake_acp.py).

use super::*;

/// `employee` runs on a Pi agent with the scripted agent behind it.
fn on_pi(h: &Harness, employee: &str) {
    let pi = janus_agents::testkit::test_agent(
        "pi",
        "pi",
        json!({ "name": "Pi", "env": { "FAKE_DIR": h.dir.join("fake").to_string_lossy() }, "options": { "controls": [] } }),
    );
    h.app.k.db.put_config(ConfigKind::Agent, "pi", &pi, now_ms()).unwrap();
    let mut r = h.app.k.db.get_config(ConfigKind::Employee, employee).unwrap().unwrap();
    r["agent"] = json!("pi");
    h.app.k.db.put_config(ConfigKind::Employee, employee, &r, now_ms()).unwrap();
}

/// Nothing the person sees carries the runtime's startup banner.
fn no_banner(evs: &[Event]) -> bool {
    !evs.iter().any(|e| {
        e.text.contains("pi v0.0.0-fake") || e.data.as_ref().is_some_and(|d| d.to_string().contains("pi v0.0.0-fake"))
    })
}

/// A collaborator on Pi reads a library skill from the bundle its launcher was given, hands its
/// result in through the board server it was handed the same way, and has Janus's rules in its
/// system layer; the runtime's startup banner never shows as its words.
#[tokio::test(flavor = "multi_thread")]
async fn a_pi_collaborator_gets_its_opening_at_launch_and_hands_in_through_the_board() {
    let h = harness("pi", &[("lead", false), ("m1", true)], json!({ "T1": ["skill:notes"] }));
    on_pi(&h, "m1");
    h.app
        .library
        .create_skill(&json!({ "name": "notes", "description": "整理会议记录", "content": "写下来。" }))
        .await
        .unwrap();

    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 handed in", |e| has(e, "subtask.succeeded")).await;
    let calls = h.calls();
    assert!(calls.contains(r#"pi launch ["janus"]"#), "the board came with the launch: {calls}");
    assert!(calls.contains("skill notes read"), "the bundle came with the launch: {calls}");
    // The system layer each session was opened with (`layer new <session> <json>`). Sessions open
    // side by side, so the lead's line can come between m1's launch and its layer: m1, the one
    // session on Pi, is the one opened with the collaborator rules.
    let layers: Vec<String> = calls
        .lines()
        .filter(|l| l.starts_with("layer new"))
        .filter_map(|l| serde_json::from_str(l.splitn(4, ' ').nth(3)?).ok())
        .collect();
    assert!(
        layers.iter().any(|l| l.starts_with("你是 Janus 团队的协作者")),
        "the collaborator rules came with the launch: {layers:?}"
    );
    assert!(calls.contains("submit T1 taken"), "{calls}");
    assert!(no_banner(&events(&h.app, &run)), "the startup banner is not the agent's words");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A chat with an employee on Pi opens the same way, and its first reply is the agent's answer
/// alone.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_on_pi_answers_without_the_startup_banner() {
    let h = harness("pi-chat", &[("lead", false), ("m1", true)], json!({}));
    on_pi(&h, "m1");
    let id = super::chats::chat(&h, "m1", "你好").await;
    wait_until(&h.app, &id, "the reply", |e| super::chats::replied(e, "你好")).await;
    let evs = events(&h.app, &id);
    assert!(no_banner(&evs), "the startup banner is not the agent's words");
    let reply = evs.iter().find(|e| e.kind.as_str() == "member.message").unwrap();
    assert!(reply.text.starts_with("回复："), "{}", reply.text);
    assert!(h.calls().contains("pi launch"), "the chat's session took its opening at launch");
    let _ = std::fs::remove_dir_all(&h.dir);
}
