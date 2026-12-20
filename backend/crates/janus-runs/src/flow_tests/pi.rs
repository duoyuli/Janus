//! Pi takes a session's opening when its process starts (docs/interfaces/20261031-acp_integration.md#pi_launch):
//! `pi-acp` declares no HTTP MCP and ignores `session/new`'s servers and `_meta`, so Janus hands the
//! board, the library's skills and the system layer to its launcher instead. The scripted agent
//! behind the stand-in Pi runtime acts as `pi-acp` does (`as_pi` in testdata/fake_acp.py).

use super::*;

/// A collaborator on Pi reads a library skill from the bundle its launcher was given, hands its
/// result in through the board server it was handed the same way, and has Janus's rules in its
/// system layer; the runtime's startup banner never shows as its words.
#[tokio::test(flavor = "multi_thread")]
async fn a_pi_collaborator_gets_its_opening_at_launch_and_hands_in_through_the_board() {
    let h = harness("pi", &[("lead", false), ("m1", true)], json!({ "T1": ["skill:notes"] }));
    on_pi(&h, "m1");
    h.runs
        .library
        .create_skill(&json!({ "name": "notes", "description": "整理会议记录", "content": "写下来。" }))
        .await
        .unwrap();

    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 handed in", |e| has(e, "subtask.succeeded")).await;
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
    assert!(no_banner(&events(&h.runs, &run)), "the startup banner is not the agent's words");
    let _ = std::fs::remove_dir_all(&h.dir);
}
