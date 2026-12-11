//! OpenCode and Antigravity, whose own programs serve ACP
//! (docs/decisions/20261211-opencode_and_antigravity.md): OpenCode takes a session's skills and
//! system layer with its launch (docs/interfaces/20261031-acp_integration.md#opencode_launch),
//! Antigravity takes them in `_meta.antigravity` and its config folder as `--gemini-dir`. The
//! scripted agent behind their stand-in runtimes reads them as each does (`as_kind` in
//! testdata/fake_acp.py).

use super::*;

/// `employee` runs on an agent of `kind` with the scripted agent behind it.
fn on_kind(h: &Harness, employee: &str, kind: &str) {
    let agent = crate::agents::test_agent(
        kind,
        kind,
        json!({ "name": kind, "env": { "FAKE_DIR": h.dir.join("fake").to_string_lossy() }, "options": { "controls": [] } }),
    );
    h.app.db.put_config(ConfigKind::Agent, kind, &agent, now_ms()).unwrap();
    let mut r = h.app.db.get_config(ConfigKind::Employee, employee).unwrap().unwrap();
    r["agent"] = json!(kind);
    h.app.db.put_config(ConfigKind::Employee, employee, &r, now_ms()).unwrap();
}

/// The system layers sessions were opened with (`layer new <session> <json>`).
fn layers(calls: &str) -> Vec<String> {
    calls
        .lines()
        .filter(|l| l.starts_with("layer new"))
        .filter_map(|l| serde_json::from_str(l.splitn(4, ' ').nth(3)?).ok())
        .collect()
}

/// A collaborator on `kind` reads a library skill from the bundle it was given, has Janus's rules
/// in its system layer, and hands its result in on the board.
async fn collaborator_on(kind: &str, opened: &str) {
    let h = harness(&format!("kind-{kind}"), &[("lead", false), ("m1", true)], json!({ "T1": ["skill:notes"] }));
    on_kind(&h, "m1", kind);
    h.app
        .create_skill(&json!({ "name": "notes", "description": "整理会议记录", "content": "写下来。" }))
        .await
        .unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 handed in", |e| has(e, "subtask.succeeded")).await;
    let calls = h.calls();
    assert!(calls.contains(opened), "{kind} was opened as it takes an opening: {calls}");
    assert!(calls.contains("skill notes read"), "{kind} found the bundle: {calls}");
    assert!(
        layers(&calls).iter().any(|l| l.starts_with("你是 Janus 团队的协作者")),
        "{kind} has the collaborator rules in its system layer: {calls}"
    );
    assert!(calls.contains("submit T1 taken"), "{calls}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_opencode_collaborator_gets_its_opening_at_launch() {
    collaborator_on("opencode", "opencode launch 1 system ok").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_antigravity_collaborator_gets_its_opening_and_its_folder() {
    collaborator_on("antigravity", "antigravity dir ok").await;
}
