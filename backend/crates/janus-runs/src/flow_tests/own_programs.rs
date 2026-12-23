//! OpenCode, Antigravity and Grok, whose own programs serve ACP
//! (docs/decisions/20261211-opencode_and_antigravity.md, docs/decisions/20261211-grok.md):
//! OpenCode takes a session's skills and system layer with its launch
//! (docs/interfaces/20261031-acp_integration.md#opencode_launch), Antigravity takes them in
//! `_meta.antigravity` and its config folder as `--gemini-dir`, Grok in `_meta.rules` and
//! `_meta.pluginDirs`, running without asking. The
//! scripted agent behind their stand-in runtimes reads them as each does (`as_kind` in
//! testdata/fake_acp.py).

use super::*;

/// `employee` runs on an agent of `kind` with the scripted agent behind it.
pub(super) fn on_kind(h: &Harness, employee: &str, kind: &str) {
    let agent = janus_agents::testkit::test_agent(
        kind,
        kind,
        json!({ "name": kind, "env": { "FAKE_DIR": h.dir.join("fake").to_string_lossy() }, "options": { "controls": [] } }),
    );
    h.runs.k.db.put_config(ConfigKind::Agent, kind, &agent, now_ms()).unwrap();
    let mut r = h.runs.k.db.get_config(ConfigKind::Employee, employee).unwrap().unwrap();
    r["agent"] = json!(kind);
    h.runs.k.db.put_config(ConfigKind::Employee, employee, &r, now_ms()).unwrap();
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
    h.runs
        .library
        .create_skill(&json!({ "name": "notes", "description": "整理会议记录", "content": "写下来。" }))
        .await
        .unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 handed in", |e| has(e, "subtask.succeeded")).await;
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

#[tokio::test(flavor = "multi_thread")]
async fn a_grok_collaborator_gets_its_rules_and_its_plugin() {
    collaborator_on("grok", "grok rules ok plugins 1 yolo no-ask").await;
}

/// A Grok lead works on its goal in the `/goal` turn and reports it in its own notification,
/// which the run shows as the goal's state.
#[tokio::test(flavor = "multi_thread")]
async fn a_grok_lead_reports_its_goal_in_its_own_notification() {
    let h = harness("grok-lead", &[("lead", false), ("m1", true)], json!({}));
    on_kind(&h, "lead", "grok");
    let run =
        h.runs.enqueue(NewGoal { goal: "测试".into(), project: "ws".into(), ..Default::default() }).await.unwrap();
    let active = |e: &[Event]| e.iter().any(|e| e.kind.as_str() == "goal.status" && e.text == "目标进行中");
    wait_until(&h.runs, &run, "goal active", active).await;
    release(&h, "lead-go", "目标已完成：Grok 交付");
    wait_delivered(&h.runs, &run).await;
    let calls = h.calls();
    assert!(calls.contains("grok rules ok") && calls.contains("goal 测试"), "{calls}");
    // A turn's usage counts once, though Grok says it twice: the turn's sum, with what it cost.
    let turns: Vec<Value> = events(&h.runs, &run)
        .into_iter()
        .filter(|e| e.kind.as_str() == "session.usage")
        .map(|e| e.data.unwrap())
        .collect();
    assert_eq!(turns.len(), 1, "{turns:?}");
    assert_eq!((&turns[0]["totalTokens"], &turns[0]["cachedReadTokens"]), (&json!(28698), &json!(16384)));
    assert_eq!(turns[0]["models"][0]["model"], "grok-4.7");
    assert_eq!(turns[0]["turnCost"], json!({ "amount": 0.01128664, "currency": "USD" }));
    let _ = std::fs::remove_dir_all(&h.dir);
}
