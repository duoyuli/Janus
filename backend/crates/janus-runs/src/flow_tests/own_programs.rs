//! OpenCode, Antigravity and Grok, whose own programs serve ACP
//! (docs/decisions/20261211-opencode_and_antigravity.md, docs/decisions/20261211-grok.md):
//! OpenCode takes a session's skills and system layer with its launch
//! (docs/interfaces/20261031-acp_integration.md#opencode_launch), Antigravity takes them in
//! `_meta.antigravity` and its config folder as `--gemini-dir`, Grok in `_meta.rules` and
//! `_meta.pluginDirs`, running without asking. The
//! scripted agent behind their stand-in runtimes reads them as each does (`as_kind` in
//! testdata/fake_acp.py).

use super::*;
use janus_agents::kinds::AgentKind;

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

/// Where the project has OpenCode ask before every tool, Janus's own are called without a word: the
/// person is asked about everything else, and about it in a script that also calls Janus's (a command, an
/// edit, their own MCP server, one whose name put together with its tool's reads like Janus's).
#[tokio::test(flavor = "multi_thread")]
async fn an_opencode_that_asks_does_not_ask_about_janus_own_tools() {
    let h = harness("kind-opencode-asks", &[("lead", false), ("m1", true)], json!({ "T1": ["opencode-asks"] }));
    on_kind(&h, "m1", "opencode");
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    let asked = |e: &[Event]| -> Vec<(String, String)> {
        let of = e.iter().filter(|e| e.kind.as_str() == "approval.requested");
        of.map(|e| {
            let d = e.data.as_ref().unwrap();
            (d["key"].as_str().unwrap().to_string(), d["rawInput"]["code"].as_str().unwrap().to_string())
        })
        .collect()
    };
    for n in 1..=5 {
        wait_until(&h.runs, &run, "the next request", |e| asked(e).len() >= n || has(e, "subtask.succeeded")).await;
        let Some((key, _)) = asked(&events(&h.runs, &run)).get(n - 1).cloned() else { break };
        act(&h, &run, json!({ "type": "approve", "key": key, "subtask": "T1", "allow": true }));
    }
    wait_until(&h.runs, &run, "T1 handed in", |e| has(e, "subtask.succeeded")).await;
    let evs = events(&h.runs, &run);
    let own = format!("janus_{run}");
    let codes: Vec<String> = asked(&evs).into_iter().map(|(_, code)| code.replace(&own, "OWN")).collect();
    assert_eq!(
        codes,
        [
            "await tools.janus_ask.user({})",
            "await tools.mine.submit({})",
            "await tools.OWN.submit({}); await tools.mine.delete_all({})",
            "await tools.OWN.submit({}); await tools.shell({})",
            "await tools.edit({})",
        ]
    );
    // Its instructions say `janus.<tool>`, so it is told which server that is.
    let calls = h.calls();
    assert!(layers(&calls).iter().any(|l| l.contains(&format!("`{own}.<工具>`"))), "{calls}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_antigravity_collaborator_gets_its_opening_and_its_folder() {
    // Its Agent offers no modes, so none says that it may skip permissions.
    collaborator_on("antigravity", "antigravity dir ok asks").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_grok_collaborator_gets_its_rules_and_its_plugin() {
    collaborator_on("grok", "grok rules ok plugins 1 yolo no-ask").await;
}

/// A Grok employee's permission mode is what its sessions open in, a loaded one's included, and what the
/// session's options say; left open it is the one that does not ask.
#[tokio::test(flavor = "multi_thread")]
async fn a_grok_session_opens_in_its_employees_permission_mode() {
    for (mode, opened, shown) in
        [(None, "yolo", "always-approve"), (Some("auto-review"), "auto", "auto-review"), (Some("ask"), "asks", "ask")]
    {
        let h =
            harness(&format!("grok-mode-{opened}"), &[("lead", false), ("m1", true)], json!({ "T1": ["ask", "ok"] }));
        on_kind(&h, "m1", "grok");
        let mut agent = h.runs.k.db.get_config(ConfigKind::Agent, "grok").unwrap().unwrap();
        janus_agents::session_options::add_opening_mode(&mut agent["options"], AgentKind::Grok, &Value::Null);
        h.runs.k.db.put_config(ConfigKind::Agent, "grok", &agent, now_ms()).unwrap();
        if let Some(mode) = mode {
            let mut m1 = h.runs.k.db.get_config(ConfigKind::Employee, "m1").unwrap().unwrap();
            m1["session"] = json!({ "mode": mode });
            h.runs.k.db.put_config(ConfigKind::Employee, "m1", &m1, now_ms()).unwrap();
        }
        let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
        let options = |e: &[Event]| -> Option<Value> {
            let of = e.iter().find(|e| e.kind.as_str() == "session.controls" && e.actor == "m1")?;
            of.data.clone()
        };
        wait_until(&h.runs, &run, "the session's options", |e| options(e).is_some()).await;
        let options = options(&events(&h.runs, &run)).unwrap();
        let control = options["controls"].as_array().unwrap().iter().find(|c| c["id"] == "mode").unwrap();
        assert_eq!((&control["current"], &control["via"]), (&json!(shown), &json!("opening")));
        let calls = h.calls();
        assert!(calls.contains(&format!("grok rules ok plugins 0 {opened} no-ask")), "{mode:?}: {calls}");
        assert!(!calls.contains("set_mode") && !calls.contains("control mode"), "nothing to switch: {calls}");
        let started = events(&h.runs, &run).into_iter().find(|e| e.kind.as_str() == "attempt.started").unwrap();
        assert_eq!(started.data.unwrap()["config"]["mode"], shown);
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}

/// Antigravity `ag` as a check reads it: its own modes, and the one that does not ask.
fn checked_antigravity(h: &Harness) {
    let mut agent = h.runs.k.db.get_config(ConfigKind::Agent, "antigravity").unwrap().unwrap();
    let modes: Vec<Value> =
        ["default", "accept-edits", "auto"].iter().map(|v| json!({ "value": v, "name": v })).collect();
    agent["options"] = json!({
        "mode": { "id": "mode", "current": "default", "options": modes },
        "controls": [{ "id": "mode", "name": "Mode", "category": "mode", "type": "select", "via": "config",
            "current": "default", "permission": true, "options": modes }],
    });
    janus_agents::session_options::offer_opening_modes(&mut agent["options"], AgentKind::Antigravity);
    h.runs.k.db.put_config(ConfigKind::Agent, "antigravity", &agent, now_ms()).unwrap();
}

/// An Antigravity collaborator whose employee chose no mode is started to skip permissions, and its request never
/// comes to the person; in each mode of its own, Auto too, it is not, and the request does.
#[tokio::test(flavor = "multi_thread")]
async fn an_antigravity_collaborator_asks_exactly_when_its_employee_chose_a_mode() {
    for (mode, shown, via) in [
        (None, "skip-permissions", "opening"),
        (Some("default"), "default", "config"),
        (Some("accept-edits"), "accept-edits", "config"),
        (Some("auto"), "auto", "config"),
    ] {
        let name = format!("agy-mode-{shown}");
        let h = harness(&name, &[("lead", false), ("m1", true)], json!({ "T1": ["permission"] }));
        on_kind(&h, "m1", "antigravity");
        checked_antigravity(&h);
        if let Some(mode) = mode {
            // As the editor saves it.
            let m1 = h.runs.k.db.get_config(ConfigKind::Employee, "m1").unwrap().unwrap();
            let mut input = m1.clone();
            input["session"] = json!({ "mode": mode });
            let saved = h.runs.library.save_employee(&janus_base::testkit::input(input)).unwrap();
            assert_eq!(saved.session, json!({ "mode": mode }), "a choice is kept, Auto too");
        }
        let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
        let done = |e: &[Event]| has(e, "approval.requested") || has(e, "subtask.succeeded");
        wait_until(&h.runs, &run, "a request or the result", done).await;
        let evs = events(&h.runs, &run);
        assert_eq!(has(&evs, "approval.requested"), mode.is_some(), "{mode:?}");
        let calls = h.calls();
        assert!(
            calls.contains(&format!("antigravity dir ok {}", if mode.is_some() { "asks" } else { "skips" })),
            "{calls}"
        );
        let of_m1 = calls.split_once("antigravity dir").unwrap().1;
        assert_eq!(of_m1.contains("set mode"), !matches!(mode, None | Some("default")), "{mode:?}: {calls}");
        let options = evs.iter().find(|e| e.kind.as_str() == "session.controls" && e.actor == "m1").unwrap();
        let controls = options.data.as_ref().unwrap()["controls"].as_array().unwrap();
        let control = controls.iter().find(|c| c["id"] == "mode").unwrap();
        assert_eq!((&control["current"], &control["via"]), (&json!(shown), &json!(via)));
        let offered = control["options"].as_array().unwrap().iter().any(|o| o["value"] == "skip-permissions");
        assert_eq!(offered, mode.is_none(), "an open session that asks is not offered not to");
        let started = evs.iter().find(|e| e.kind.as_str() == "attempt.started").unwrap();
        assert_eq!(started.data.as_ref().unwrap()["config"]["mode"], shown);
        if mode.is_some() {
            let asked = evs.iter().find(|e| e.kind.as_str() == "approval.requested").unwrap();
            let key = &asked.data.as_ref().unwrap()["key"];
            act(&h, &run, json!({ "type": "approve", "key": key, "subtask": "T1", "allow": true, "option": "a1" }));
            wait_until(&h.runs, &run, "T1 handed in", |e| has(e, "subtask.succeeded")).await;
        }
        let _ = std::fs::remove_dir_all(&h.dir);
    }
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

/// A Grok lead's wait holds up to 30 minutes, and what the person writes ends it at once: Grok takes no
/// message into a turn, so this one waits for the turn to end, which the call would otherwise hold open.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_ends_a_grok_leads_long_wait() {
    let h = harness("grok-wait", &[("lead", false), ("m1", true)], json!({ "T1": ["hold:t1-go"] }));
    on_kind(&h, "lead", "grok");
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    assert_eq!(h.runs.run(&run).unwrap().board_wait().limit_secs, 30 * 60);
    wait_until(&h.runs, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;
    let (runs, id) = (h.runs.clone(), run.clone());
    let began = tokio::time::Instant::now();
    let waiting = tokio::spawn(async move { tool(&runs, &id, "lead", "wait", json!({})).await });
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!waiting.is_finished(), "nothing needs the lead yet");
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "顺便把 README 也改了" }));
    let (woke, _) = tokio::time::timeout(Duration::from_secs(30), waiting).await.expect("the wait ended").unwrap();
    assert!(began.elapsed() < Duration::from_secs(10), "took {:?}", began.elapsed());
    assert!(woke.contains("有发给你的消息"), "{woke}");
    let routed = events(&h.runs, &run).into_iter().find(|e| e.kind.as_str() == "message.routed").unwrap();
    assert_ne!(routed.data.unwrap()["delivery"], "steer", "not steered in");
    act(&h, &run, json!({ "type": "cancel" }));
    let _ = std::fs::remove_dir_all(&h.dir);
}
