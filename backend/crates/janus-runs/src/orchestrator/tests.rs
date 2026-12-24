//! Unit tests of the orchestrator's helpers.

use super::*;
use crate::board::lead::wait_limit;
use crate::board::tools::LeadTool;
use crate::testkit::{member_with, test_run};
use janus_agents::kinds::{AgentKind, BoardWait, InstructionChannel};
use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;
use janus_kernel::testkit::TestRecords;
use janus_model::record::RecordKind;
use janus_session::hub::Driving;
use janus_session::requests::cancelled_reply;
use janus_session::requests::is_user_request;
use janus_session::state::MainSession;
use janus_session::turn::edited_paths;
use janus_session::{Ask, Control, Owner};
use tokio::sync::mpsc;

/// Each runtime gets its member's skills its own way and the MCP servers through the run's router,
/// never with their values; a reload gets the same opening.
#[tokio::test]
async fn sessions_open_with_the_members_resources() {
    let dir = janus_base::testkit::scratch::dir("opening");
    let app = crate::testkit::runs(&dir);
    let docs = json!({ "name": "docs", "transport": "http", "url": "https://d.example/mcp", "vars": [{ "name": "Authorization", "value": "Bearer t" }] });
    let server = app.library.save_mcp(None, &docs).await.unwrap();
    let skill =
        app.library.create_skill(&json!({ "name": "notes", "description": "d", "content": "x" })).await.unwrap();
    let run = test_run(1);
    let mut m = member_with(AgentKind::Claude, "", "");
    m.resources = vec![skill, server];
    let board = json!({ "type": "http", "name": "janus", "url": "http://board" });
    let o = app.sessions.opening(&run, &SessionKey::Lead, &m, true, vec![board.clone()], Some("规则"));
    let bundle = app.sessions.dirs(&run).bundle(&m.id);
    assert_eq!(o.meta["claudeCode"]["options"]["plugins"], json!([{ "type": "local", "path": bundle }]));
    assert_eq!(o.meta["claudeCode"]["options"]["settings"]["permissions"]["allow"], json!(["mcp__janus"]));
    assert_eq!(o.meta["systemPrompt"]["append"], "规则");
    assert_eq!(o.mcp_servers, vec![app.sessions.tools_server(&run, &SessionKey::Lead), board.clone()]);
    let load = o.load_params("s1", Path::new("/w"));
    assert_eq!(
        (load["sessionId"].as_str(), &load["_meta"], &load["mcpServers"]),
        (Some("s1"), &o.meta, &json!(o.mcp_servers))
    );
    let opened = serde_json::to_string(&o.resources).unwrap() + &serde_json::to_string(&o.mcp_servers).unwrap();
    assert!(!opened.contains("Bearer t"), "values reach neither the session nor the record");

    m.kind = AgentKind::Codex;
    let o = app.sessions.opening(&run, &SessionKey::Lead, &m, true, vec![], Some("规则"));
    assert_eq!(o.meta, json!({ "additionalRoots": [bundle] }), "Codex has its system layer in its environment");

    // Pi takes all of it when its process starts: Janus's launcher reads it from the environment.
    m.kind = AgentKind::Pi;
    let o = app.sessions.opening(&run, &SessionKey::Lead, &m, true, vec![board.clone()], Some("规则"));
    let spec = janus_session::acp::client::AgentSpec {
        id: "pi".into(),
        kind: AgentKind::Pi,
        name: "Pi".into(),
        program: "node".into(),
        args: vec![],
        env: vec![("JANUS_PI_LAUNCH".into(), "stale".into())],
        pins: vec![],
        quota: None,
    };
    let spec = o.at_launch(AgentKind::Pi, spec).unwrap();
    let launch: Vec<&String> = spec.env.iter().filter(|(k, _)| k == "JANUS_PI_LAUNCH").map(|(_, v)| v).collect();
    assert_eq!(launch.len(), 1, "one opening, the session's own");
    let launch: Value = serde_json::from_str(launch[0]).unwrap();
    assert_eq!(launch["system"], "规则");
    assert_eq!(launch["skills"], json!([format!("{}/skills", bundle.display())]));
    assert_eq!(launch["mcpServers"], json!([app.sessions.tools_server(&run, &SessionKey::Lead), board]));
    assert!(!launch.to_string().contains("Bearer t"), "values stay behind the router");
    let codex = o.at_launch(AgentKind::Codex, janus_session::acp::client::AgentSpec { env: vec![], ..spec }).unwrap();
    assert!(codex.env.is_empty(), "other agents take their opening in session/new");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn subtask_prompts_carry_the_shared_context() {
    let mut run = test_run(2);
    let def = SubtaskDef {
        id: "T1".into(),
        title: "t".into(),
        description: "d".into(),
        deps: vec![],
        accept: vec!["a".into()],
        member: run.hub.members()[1].id.clone(),
        max_attempts: 2,
        owns: vec![],
        continues: None,
        critiqued: false,
        critique: None,
    };
    assert!(!subtask_prompt(&run, &def, "", &[], &[], None).contains("项目共享资料"));
    run.shared_context = "目标用户是独立开发者".into();
    let p = subtask_prompt(&run, &def, "", &[], &[], None);
    assert!(p.starts_with("你的子任务 T1：t\n描述：d\n\n验收标准：\n- a"), "the subtask comes first: {p}");
    assert!(p.ends_with("项目共享资料（用户维护；和子任务描述冲突时以描述为准）：\n目标用户是独立开发者"), "{p}");
    run.hub.lang = Lang::En;
    let p = subtask_prompt(&run, &def, "", &[], &[], None);
    assert!(
        p.starts_with("Your subtask T1: t")
            && p.ends_with("Shared project context (kept by the user; your subtask's description wins where they conflict):\n目标用户是独立开发者"),
        "{p}"
    );
}

#[test]
fn a_report_without_a_conclusion_is_all_summary() {
    let r = LeadReport::of("完成了，没有新的事实。");
    assert!(r.headline.is_empty());
    assert_eq!(r.summary, "完成了，没有新的事实。");
}

/// The conclusion is its own section; the report keeps the rest whole, however long.
#[test]
fn the_leads_report_splits_its_conclusion_off() {
    let long = "细节。".repeat(1500);
    for headline in ["## Conclusion", "## **结论**"] {
        let r = LeadReport::of(&format!("{headline}\n审计完成，确认 1 个高风险。\n\n## 改了什么\n{long}"));
        assert_eq!(r.headline, "审计完成，确认 1 个高风险。");
        assert_eq!(r.summary, format!("## 改了什么\n{long}"));
    }
}

/// What an agent reads of a delivery later: the conclusion, the report and where the result is.
#[test]
fn a_delivery_reads_as_its_conclusion_report_and_merge() {
    let d = json!({ "headline": "做完了。", "summary": "改了 a.rs。", "merge": { "state": "merged", "note": "结果已合并到 main。" } });
    assert_eq!(delivery_text(&d), "做完了。\n\n改了 a.rs。\n\n结果已合并到 main。");
    assert_eq!(delivery_text(&json!({ "headline": "重启后交付。", "summary": "重启后交付。" })), "重启后交付。");
}

#[test]
fn standing_instructions_go_in_the_system_layer() {
    assert_eq!(AgentKind::Claude.profile().instructions, InstructionChannel::System);
    assert_eq!(AgentKind::Codex.profile().instructions, InstructionChannel::Developer);
    assert_eq!(AgentKind::Pi.profile().instructions, InstructionChannel::System);
    assert!(
        AgentKind::Pi.profile().system_at_launch()
            && AgentKind::Codex.profile().system_at_launch()
            && !AgentKind::Claude.profile().system_at_launch()
    );
    let m = member_with(AgentKind::Codex, "用中文回答", "只报有依据的问题");
    assert_eq!(
        standing_instructions(&m, Lang::En),
        "The following standing instructions from the user apply throughout the session.\n\n\
         Agent settings (Codex):\n用中文回答\n\nEmployee instructions (Reviewer):\n只报有依据的问题"
    );
    assert_eq!(
        standing_instructions(&m, Lang::Zh),
        "以下是用户的长期要求，整个会话都有效。\n\nAgent 设置（Codex）：\n用中文回答\n\n数字员工的指令（Reviewer）：\n只报有依据的问题"
    );
    assert!(standing_instructions(&member_with(AgentKind::Codex, " ", ""), Lang::Zh).is_empty());
}

/// Codex starts with its system layer and its permission mode's thread settings in the runtime's
/// config, next to the gateway's; Claude Code takes neither from there. A goal runs under the
/// thread's settings, so Full access starts as never asking and no sandbox.
#[test]
fn a_codex_session_starts_with_its_instructions_and_its_modes_settings() {
    let spec = |kind: AgentKind, env: Vec<(String, String)>| janus_session::acp::client::AgentSpec {
        id: "c".into(),
        kind,
        name: "Codex".into(),
        program: "node".into(),
        args: vec![],
        env,
        pins: vec![],
        quota: None,
    };
    let with_mode = |kind: AgentKind, mode: &str| {
        let mut m = member_with(kind, "", "");
        m.session = json!({ "mode": mode });
        m
    };
    let gw = r#"{"model_provider":"janus"}"#.to_string();
    let codex = with_mode(AgentKind::Codex, "agent-full-access");
    let out = member_spec(spec(AgentKind::Codex, vec![("CODEX_CONFIG".into(), gw)]), &codex, "规则", false);
    let cfg: Value = serde_json::from_str(&out.env[0].1).unwrap();
    assert_eq!(cfg["model_provider"], "janus", "the gateway config stays");
    assert_eq!(cfg["developer_instructions"], "规则");
    assert_eq!(
        (cfg["approval_policy"].as_str(), cfg["sandbox_mode"].as_str()),
        (Some("never"), Some("danger-full-access"))
    );
    let cfg: Value = serde_json::from_str(
        &member_spec(spec(AgentKind::Codex, vec![]), &with_mode(AgentKind::Codex, "read-only"), "", false).env[0].1,
    )
    .unwrap();
    assert_eq!(
        cfg,
        json!({ "approval_policy": "on-request", "sandbox_mode": "read-only" }),
        "no instructions, still the mode"
    );
    let cfg: Value = serde_json::from_str(
        &member_spec(spec(AgentKind::Codex, vec![]), &with_mode(AgentKind::Codex, "agent"), "", false).env[0].1,
    )
    .unwrap();
    assert_eq!(cfg["approvals_reviewer"], "auto_review");
    // A mode Janus does not know (a permission profile), or none: the agent's own config decides.
    assert!(
        member_spec(spec(AgentKind::Codex, vec![]), &with_mode(AgentKind::Codex, "permission-profile:x"), "", false)
            .env
            .is_empty()
    );
    assert!(
        member_spec(spec(AgentKind::Codex, vec![]), &member_with(AgentKind::Codex, "", ""), "", false).env.is_empty()
    );
    // Claude Code applies its mode to the whole session and takes its system layer in session/new.
    let claude = with_mode(AgentKind::Claude, "bypassPermissions");
    assert!(member_spec(spec(AgentKind::Claude, vec![]), &claude, "规则", false).env.is_empty());
}

/// Only an Antigravity member whose mode is not to ask starts with the argument that skips permissions, after its
/// other arguments: not in a mode it was given, nor in none. No other kind's process starts otherwise, whatever
/// its mode is called.
#[test]
fn only_an_antigravity_session_that_does_not_ask_starts_skipping_permissions() {
    let args = |kind: AgentKind, session: Value| {
        let spec = janus_session::acp::client::AgentSpec {
            id: "c".into(),
            kind,
            name: "Agent".into(),
            program: "agent".into(),
            args: vec!["acp".into(), "--own".into()],
            env: vec![],
            pins: vec![],
            quota: None,
        };
        let mut m = member_with(kind, "", "");
        m.session = session;
        member_spec(spec, &m, "", false).args
    };
    let modes = ["skip-permissions", "default", "accept-edits", "auto", "ask", "always-approve", "bypassPermissions"];
    for kind in AgentKind::ALL {
        assert_eq!(args(*kind, json!({})), ["acp", "--own"], "{kind:?}: nothing says it may skip");
        for mode in modes {
            let skips = *kind == AgentKind::Antigravity && mode == "skip-permissions";
            let wanted: &[&str] =
                if skips { &["acp", "--own", "--dangerously-skip-permissions"] } else { &["acp", "--own"] };
            assert_eq!(args(*kind, json!({ "mode": mode })), wanted, "{kind:?} in {mode}");
        }
    }
}

/// Only a goal's lead starts with what lets it wait for its board: Claude Code's MCP timeouts
/// lifted past the longest `wait`, replacing the agent's own. A collaborator's process, and a chat's,
/// keep the agent's settings.
#[test]
fn only_a_lead_process_gets_what_its_wait_needs() {
    let spec = |kind: AgentKind, env: Vec<(String, String)>| janus_session::acp::client::AgentSpec {
        id: "a".into(),
        kind,
        name: "A".into(),
        program: "node".into(),
        args: vec![],
        env,
        pins: vec![],
        quota: None,
    };
    let claude = member_with(AgentKind::Claude, "", "");
    let own = vec![("MCP_TOOL_TIMEOUT".to_string(), "1000".to_string())];
    let lead = member_spec(spec(AgentKind::Claude, own.clone()), &claude, "", true).env;
    let var = |env: &[(String, String)], k: &str| {
        env.iter().filter(|(key, _)| key == k).map(|(_, v)| v.clone()).collect::<Vec<_>>()
    };
    assert_eq!(var(&lead, "MCP_TOOL_TIMEOUT"), ["2400000"], "the lead's replaces the agent's own: {lead:?}");
    assert_eq!(var(&lead, "CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT"), ["0"]);
    assert_eq!(var(&lead, "BUN_CONFIG_HTTP_IDLE_TIMEOUT"), ["2400"]);
    let member = member_spec(spec(AgentKind::Claude, own.clone()), &claude, "", false).env;
    assert_eq!(member, own, "a collaborator keeps the agent's own");

    // Codex's lead gets its `sleep` tool on, in the config it starts with, next to the rest.
    let codex = member_with(AgentKind::Codex, "", "");
    let config = |lead: bool| -> Value {
        let env = member_spec(spec(AgentKind::Codex, vec![]), &codex, "规则", lead).env;
        serde_json::from_str(&var(&env, "CODEX_CONFIG")[0]).unwrap()
    };
    let lead = config(true);
    assert_eq!(lead["features"]["sleep_tool"]["mode"], "always_on", "{lead}");
    assert_eq!(lead["developer_instructions"], "规则");
    let member = config(false);
    assert!(member.get("features").is_none(), "a collaborator's has no sleep tool: {member}");
    assert!(var(&member_spec(spec(AgentKind::Codex, vec![]), &codex, "", false).env, "MCP_TOOL_TIMEOUT").is_empty());
}

/// A reply that streamed in pieces is the whole reply again, and only the last one.
#[test]
fn the_lead_summary_joins_the_last_reply_back_together() {
    let e = |seq: i64, kind: &str, text: &str| Event {
        owner: janus_model::record::LogOwner::Run,
        record_id: "r".into(),
        seq,
        ts: 0,
        kind: kind.into(),
        actor: "lead".into(),
        to: None,
        subtask: None,
        attempt: None,
        text: text.into(),
        data: Some(json!({ "text": text })),
    };
    let evs = vec![
        e(1, "member.message", "先看看代码。"),
        e(2, "tool.call", "Read"),
        e(3, "member.message", "已完成：\n```console\n$ python3"),
        e(4, "member.thought", "想一想"),
        e(5, "member.message", " -m unittest\nOK\n```\n"),
    ];
    // A prompt from Janus in between starts a new reply.
    let mut asked = evs.clone();
    asked.push(Event { actor: "janus".into(), to: Some("lead".into()), ..e(6, "session.prompt", "[Janus] …") });
    asked.push(e(7, "member.message", "GOAL_DONE\n好了"));
    assert_eq!(replies_from_last(&asked).first().map(String::as_str), Some("GOAL_DONE\n好了"));
    assert_eq!(
        replies_from_last(&evs).first().map(String::as_str),
        Some("已完成：\n```console\n$ python3 -m unittest\nOK\n```")
    );
    assert!(replies_from_last(&evs[..2]).first().is_some_and(|t| t == "先看看代码。"));
    assert!(replies_from_last(&[]).is_empty());
    // Newest first: a bare confirmation points back at the report before Janus's ask (TA-05).
    let all = replies_from_last(&asked);
    assert_eq!(all.len(), 3);
    assert_eq!((all[0].as_str(), all[2].as_str()), ("GOAL_DONE\n好了", "先看看代码。"));
}

/// Both official runtimes report /goal under `_meta.jetbrains.air`.
#[test]
fn goal_status_comes_from_the_air_metadata() {
    let dir = janus_base::testkit::scratch::dir("goal-meta");
    let app = crate::testkit::runs(&dir);
    let run = test_run(1);
    let ctx = Ctx { member: "lead", subtask: None, attempt: None, goal: AgentKind::Codex.profile().goal.as_ref() };
    let (mut out, mut flushed, mut turn) = (String::new(), 0, janus_session::acp::updates::Turn::default());
    run.hub.st.lock().unwrap().main.opened("s1");
    for status in ["active", "complete"] {
        let u = json!({ "sessionUpdate": "session_info_update", "_meta": { "jetbrains": { "air": { "goal": { "objective": "x", "status": status } } } } });
        app.sessions.on_update(&run, &u, &mut out, &mut flushed, &mut turn, &ctx);
        assert_eq!(run.hub.st.lock().unwrap().main.goal_active(), status == "active");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A command's output through its terminal (Codex for AIR clients sends nothing else) is what the
/// call's record and its preview show.
#[test]
fn a_commands_terminal_output_is_its_output() {
    let dir = janus_base::testkit::scratch::dir("terminal-output");
    let app = crate::testkit::runs(&dir);
    let run = test_run(1);
    app.k.db.insert_record(&run.hub.id, RecordKind::Goal, &run.goal, "/tmp", &json!({}), 1).unwrap();
    let mut rx = app.k.events.subscribe();
    let ctx = Ctx { member: "lead", subtask: None, attempt: None, goal: None };
    let (mut out, mut flushed, mut turn) = (String::new(), 0, janus_session::acp::updates::Turn::default());
    let mut update = |u: Value, turn: &mut janus_session::acp::updates::Turn| {
        app.sessions.on_update(&run, &u, &mut out, &mut flushed, turn, &ctx)
    };
    update(
        json!({ "sessionUpdate": "tool_call", "toolCallId": "c1", "title": "cargo test", "kind": "execute", "status": "in_progress",
        "rawInput": { "command": "cargo test" }, "content": [{ "type": "terminal", "terminalId": "c1" }] }),
        &mut turn,
    );
    for piece in ["running 2 tests\n", "test result: FAILED\n"] {
        update(
            json!({ "sessionUpdate": "tool_call_update", "toolCallId": "c1", "_meta": { "terminal_output_delta": { "terminal_id": "c1", "data": piece } } }),
            &mut turn,
        );
    }
    assert!(janus_session::live::tool_tail(&turn.tools["c1"]).ends_with("test result: FAILED"), "the preview shows it");
    update(
        json!({ "sessionUpdate": "tool_call_update", "toolCallId": "c1", "status": "failed", "_meta": { "terminal_exit": { "terminal_id": "c1", "exit_code": 101 } } }),
        &mut turn,
    );
    let call = std::iter::from_fn(|| rx.try_recv().ok()).find(|e| e.kind.as_str() == "tool.call").unwrap();
    let d = call.data.unwrap();
    assert_eq!(d["output"], "running 2 tests\ntest result: FAILED");
    assert_eq!(d["exit"], 101, "its exit code apart from its text");
    assert!(d["ms"].is_i64(), "how long it ran");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A call still out when its turn ends is recorded cancelled; one the agent stopped because the
/// turn was interrupted is cancelled too, not failed.
#[test]
fn calls_out_when_a_turn_ends_are_cancelled() {
    let dir = janus_base::testkit::scratch::dir("calls-cancelled");
    let app = crate::testkit::runs(&dir);
    let run = test_run(1);
    app.k.db.insert_record(&run.hub.id, RecordKind::Goal, &run.goal, "/tmp", &json!({}), 1).unwrap();
    let mut rx = app.k.events.subscribe();
    let ctx = Ctx { member: "lead", subtask: None, attempt: None, goal: None };
    let (mut out, mut flushed, mut turn) = (String::new(), 0, janus_session::acp::updates::Turn::default());
    for id in ["c1", "c2"] {
        let u = json!({ "sessionUpdate": "tool_call", "toolCallId": id, "title": "make", "kind": "execute", "status": "in_progress" });
        app.sessions.on_update(&run, &u, &mut out, &mut flushed, &mut turn, &ctx);
    }
    let u = json!({ "sessionUpdate": "tool_call_update", "toolCallId": "c1", "status": "failed",
        "_meta": { "claudeCode": { "toolName": "Bash", "nonExecutionKind": "interrupted" } } });
    app.sessions.on_update(&run, &u, &mut out, &mut flushed, &mut turn, &ctx);
    app.sessions.end_calls(&run, &mut turn, &ctx);
    let calls: Vec<(String, String)> = std::iter::from_fn(|| rx.try_recv().ok())
        .filter(|e| e.kind.as_str() == "tool.call")
        .map(|e| {
            let d = e.data.unwrap();
            (d["callId"].as_str().unwrap().to_string(), d["status"].as_str().unwrap().to_string())
        })
        .collect();
    assert_eq!(calls, [("c1".to_string(), "cancelled".to_string()), ("c2".to_string(), "cancelled".to_string())]);
    assert!(turn.tools.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_edit_names_its_files_in_the_working_directory() {
    let edit = json!({ "kind": "edit", "locations": [{ "path": "/w/src/a.rs" }, { "path": "/w/src/a.rs" }] });
    assert_eq!(edited_paths(&edit, Path::new("/w")), ["src/a.rs"]);
    assert!(edited_paths(&json!({ "kind": "read", "locations": [{ "path": "/w/a" }] }), Path::new("/w")).is_empty());
    assert_eq!(
        edited_paths(&json!({ "kind": "edit", "rawInput": { "file_path": "/w/b.md" } }), Path::new("/w")),
        ["b.md"]
    );
}

/// A path in the working directory spelled another way (through a symlink, as `/tmp` is for
/// `/private/tmp` on macOS) is still the working directory's; a deleted file is placed by its parent,
/// and a path really outside stays as given.
#[test]
fn edited_paths_resolve_the_working_directory() {
    let dir = janus_base::testkit::scratch::dir("edited-paths");
    let (work, link, other) = (dir.join("work"), dir.join("link"), dir.join("other"));
    std::fs::create_dir_all(work.join("src")).unwrap();
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(work.join("src/a.rs"), "").unwrap();
    std::os::unix::fs::symlink(&work, &link).unwrap();
    let edited = |p: &Path| {
        let call = json!({ "kind": "edit", "locations": [{ "path": p.to_string_lossy() }] });
        edited_paths(&call, &work.canonicalize().unwrap())
    };
    assert_eq!(edited(&link.join("src/a.rs")), ["src/a.rs"]);
    assert_eq!(edited(&link.join("src/gone.rs")), ["src/gone.rs"], "deleted: placed by its parent");
    let outside = other.join("recheck.py");
    assert_eq!(edited(&outside), [outside.to_string_lossy().to_string()]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// An agent request nobody can put in front of the person is cancelled in the request's own
/// terms; only permission requests and elicitations are the person's to answer.
#[test]
fn a_request_nobody_answers_is_cancelled_in_its_own_terms() {
    assert_eq!(cancelled_reply("elicitation/create"), json!({ "action": "cancel" }));
    assert_eq!(cancelled_reply("session/request_permission"), json!({ "outcome": { "outcome": "cancelled" } }));
    assert!(is_user_request("session/request_permission") && is_user_request("elicitation/create"));
    assert!(!is_user_request("fs/read_text_file"));
}

/// Between turns nothing reaches the session. What the person sent after its last turn waits for
/// the agent's next session (a redirect only for this subtask), a message taken back before it went
/// anywhere goes nowhere, and a cancelled run stops the attempt.
#[test]
fn what_arrives_after_the_last_turn_waits_for_the_next_session() {
    let dir = janus_base::testkit::scratch::dir("after-last-turn");
    let app = crate::testkit::runs(&dir);
    let run = test_run(2);
    app.k.db.insert_record(&run.hub.id, RecordKind::Goal, &run.goal, "/tmp", &json!({}), 1).unwrap();
    let def = SubtaskDef {
        id: "T1".into(),
        title: "t".into(),
        description: "d".into(),
        deps: vec![],
        accept: vec!["a".into()],
        member: "m1".into(),
        max_attempts: 2,
        owns: vec![],
        continues: None,
        critiqued: false,
        critique: None,
    };
    run.hub.st.lock().unwrap().subtasks.push(Subtask::new(def, "m1".into()));
    let (tx, rx) = mpsc::unbounded_channel();
    let mut ctl = Control::new(rx, false, Owner { session: SessionKey::subtask("T1"), attempt: 1 });
    let msg = |id: &str| Msg { id: id.into(), text: format!("消息 {id}"), from: Sender::User };
    for steer in [
        Steer::Message(msg("a")),
        Steer::Redirect(msg("b")),
        Steer::Message(msg("c")),
        Steer::Retract("c".into()),
        Steer::Retract("read-before".into()),
    ] {
        tx.send(steer).unwrap();
    }
    app.check_aborted(&run, "T1", &mut ctl).unwrap();

    let notes = run.hub.st.lock().unwrap().notes.remove("m1").unwrap();
    let kept: Vec<(&str, bool)> = notes.iter().map(|n| (n.msg.id.as_str(), n.goes_with(Some("T2")))).collect();
    assert_eq!(kept, [("a", true), ("b", false)], "the redirect is about T1 only");
    let evs = app.k.db.events(&run.hub.id, 0).unwrap();
    let routed: Vec<_> = evs
        .iter()
        .filter(|e| e.kind() == EventKind::MessageRouted)
        .map(|e| e.data.as_ref().map(|d| (d["id"].clone(), d["delivery"].clone())).unwrap())
        .collect();
    assert_eq!(routed, [(json!("a"), json!("next")), (json!("b"), json!("next"))]);
    let retracted: Vec<_> = evs
        .iter()
        .filter(|e| e.kind() == EventKind::MessageRetracted)
        .map(|e| e.data.as_ref().map(|d| (d["id"].clone(), d["read"].clone())).unwrap())
        .collect();
    assert_eq!(retracted, [(json!("c"), json!(false)), (json!("read-before"), json!(true))]);

    run.hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let stopped = app.check_aborted(&run, "T1", &mut ctl).unwrap_err();
    assert!(stopped.downcast_ref::<Cancelled>().is_some(), "{stopped:#}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_lead_is_told_each_collaborator() {
    let mut run = test_run(2);
    let mut members = run.hub.members();
    let told = Arc::make_mut(&mut members[1]);
    told.duty = "独立检查变更，寻找风险与反例".into();
    told.agent_name = "Codex".into();
    told.permission = "Full access".into();
    run.hub.set_members(members);
    let lines = crate::lead::member_lines(&run);
    assert_eq!(lines, "- m1：成员1 · 职责：独立检查变更，寻找风险与反例", "only who and what for");
    assert!(!lines.contains("m0"), "the lead is not its own collaborator: {lines}");
    run.hub.lang = Lang::En;
    assert_eq!(crate::lead::member_lines(&run), "- m1: 成员1 · Duty: 独立检查变更，寻找风险与反例");
}

/// An Agent itself with nothing said of what it is there for can be given anything, and the lead is told
/// so; what was said of it, or an employee with no duty yet, reads as it is.
#[test]
fn an_agent_with_no_duty_can_be_given_anything() {
    let mut run = test_run(2);
    let mut line = |employee: &str, duty: &str, lang: Lang| {
        let mut members = run.hub.members();
        let m = Arc::make_mut(&mut members[1]);
        (m.employee, m.duty) = (employee.into(), duty.into());
        run.hub.set_members(members);
        run.hub.lang = lang;
        crate::lead::member_lines(&run)
    };
    assert_eq!(line("", "", Lang::Zh), "- m1：成员1 · 职责：通用，各类工作都能承担");
    assert_eq!(line("", " ", Lang::En), "- m1: 成员1 · Duty: general-purpose, can take on any kind of work");
    assert_eq!(line("", "写测试", Lang::Zh), "- m1：成员1 · 职责：写测试");
    assert_eq!(line("", "Writes tests", Lang::En), "- m1: 成员1 · Duty: Writes tests");
    assert_eq!(line("dev", "", Lang::Zh), "- m1：成员1 · 职责：未填写");
    assert_eq!(line("dev", "", Lang::En), "- m1: 成员1 · Duty: Unspecified");
    assert!(run.hub.members()[1].duty.is_empty(), "it is said when told, not written into the snapshot");
}

/// Events written at the same time from several threads reach the stream in seq order;
/// the app treats a gap as missed events.
#[test]
fn concurrent_events_are_broadcast_in_seq_order() {
    let dir = janus_base::testkit::scratch::dir("unit-emit-order");
    let app = crate::testkit::runs(&dir);
    let run = Arc::new(test_run(2));
    app.k.db.insert_record(&run.hub.id, RecordKind::Goal, &run.goal, "/tmp", &json!({}), 1).unwrap();
    let mut rx = app.k.events.subscribe();
    let threads: Vec<_> = (0..8)
        .map(|_| {
            let (app, run) = (app.clone(), run.clone());
            std::thread::spawn(move || {
                for _ in 0..50 {
                    app.sessions.emit(&run, ev(EventKind::BoardPosted, Actor::Member("m1".into()), "进展"));
                }
            })
        })
        .collect();
    threads.into_iter().for_each(|t| t.join().unwrap());
    let seqs: Vec<i64> = std::iter::from_fn(|| rx.try_recv().ok()).map(|e| e.seq).collect();
    assert_eq!(seqs, (1..=400).collect::<Vec<_>>());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The database numbers each event as the next in its run's log, whoever writes it, and the
/// broadcast carries that number; an event the database refused is not broadcast: what the app
/// sees is always in the log.
#[test]
fn events_are_numbered_where_they_are_stored_and_a_refused_one_is_not_broadcast() {
    let dir = janus_base::testkit::scratch::dir("store");
    let app = crate::testkit::runs(&dir);
    app.k.db.insert_record("r1", RecordKind::Goal, "g", "/tmp", &json!({}), 1).unwrap();
    let mut rx = app.k.events.subscribe();
    let event = |text: &str| Event {
        owner: janus_model::record::LogOwner::Run,
        record_id: "r1".into(),
        seq: 0,
        ts: 1,
        kind: "run.created".into(),
        actor: "user".into(),
        to: None,
        subtask: None,
        attempt: None,
        text: text.into(),
        data: None,
    };
    assert_eq!(app.sessions.store(event("first")).map(|e| e.seq), Some(1));
    // Another writer of the same log (a queued run leaving the queue, say) takes the next seq...
    assert_eq!(app.k.db.insert_event(&event("elsewhere")).unwrap(), 2);
    // ...and the next event after it, not the same seq again.
    assert_eq!(app.sessions.store(event("third")).map(|e| e.seq), Some(3));
    let heard: Vec<(i64, String)> = std::iter::from_fn(|| rx.try_recv().ok()).map(|e| (e.seq, e.text)).collect();
    assert_eq!(heard, [(1, "first".to_string()), (3, "third".to_string())]);
    // The database is gone: nothing is written, and nobody hears of it.
    janus_store::testkit::detach(&app.k.db);
    assert!(app.sessions.store(event("refused")).is_none());
    assert!(rx.try_recv().is_err(), "a refused event is not broadcast");
    let _ = std::fs::remove_dir_all(&dir);
}

/// One driver per run: a second is refused while the first is alive, and its end can be awaited
/// instead of polled.
#[tokio::test]
async fn a_run_has_one_driver_and_its_end_can_be_awaited() {
    let driving = Arc::new(Driving::default());
    assert!(driving.claim());
    assert!(!driving.claim(), "a second driver is refused while one is alive");
    let waiter = {
        let driving = driving.clone();
        tokio::spawn(async move { driving.idle().await })
    };
    tokio::task::yield_now().await;
    assert!(!waiter.is_finished(), "still driving");
    driving.set(false);
    tokio::time::timeout(Duration::from_secs(1), waiter).await.unwrap().unwrap();
    assert!(driving.claim(), "the run can be driven again");
}

/// A cancelled run is cancelled by its status alone, and takes no new pending decisions.
#[test]
fn cancelling_is_the_status() {
    let dir = janus_base::testkit::scratch::dir("cancel-status");
    let app = crate::testkit::runs(&dir);
    let run = test_run(1);
    let owner = Owner { session: SessionKey::Lead, attempt: 0 };
    assert!(app.sessions.add_pending(&run, "k1", owner.clone(), Ask::Question).is_ok());
    run.hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    assert!(run.hub.st.lock().unwrap().cancelled());
    assert!(app.sessions.add_pending(&run, "k2", owner, Ask::Question).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Untracked new files are part of a subtask's diff, content included, so a review can show them;
/// the trailing list keeps marking them as new files.
#[test]
fn untracked_files_come_with_their_content() {
    let dir = janus_base::testkit::scratch::dir("untracked-diff");
    let git = |args: &[&str]| {
        janus_base::testkit::git(&dir, args);
    };
    git(&["init", "-q"]);
    std::fs::write(dir.join("a.txt"), "a\n").unwrap();
    git(&["add", "-A"]);
    git(&["commit", "-q", "-m", "init"]);
    std::fs::write(dir.join("研究.md"), "# 笔记\n内容\n").unwrap();

    let diff = working_diff(&dir, "HEAD", &[]);
    assert!(diff.contains("diff --git a/研究.md b/研究.md"), "{diff}");
    assert!(diff.contains("\n+# 笔记\n"), "{diff}");
    assert!(diff.contains("\n+内容\n"), "{diff}");
    assert!(diff.contains("# 未跟踪的新文件\n研究.md"), "{diff}");

    let scoped = working_diff(&dir, "HEAD", &["a.txt".into()]);
    assert!(!scoped.contains("研究.md"), "outside the scope: {scoped}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// What only one state has goes with it: a running subtask's attempt, a blocked one's dependency, a
/// skipped one's upstream; whether it is succeeded now is its state, not a leftover seq.
#[test]
fn a_subtasks_state_carries_its_own_data() {
    let def = SubtaskDef {
        id: "T1".into(),
        title: "t".into(),
        description: "d".into(),
        deps: vec![],
        accept: vec!["a".into()],
        member: "m1".into(),
        max_attempts: 2,
        owns: vec![],
        continues: None,
        critiqued: false,
        critique: None,
    };
    let mut t = Subtask::new(def, "m1".into());
    t.set_phase(SubtaskPhase::Running { attempt: "a1".into() });
    assert!(t.on_attempt("a1") && !t.on_attempt("a0"));
    t.set_phase(SubtaskPhase::Succeeded { seq: None });
    assert_eq!(t.success_seq(), None, "not on record until its event is stored");
    t.success_recorded(7);
    assert_eq!((t.attempt(), t.success_seq()), (None, Some(7)), "the attempt ends with the running state");
    t.set_phase(SubtaskPhase::Pending);
    assert_eq!(t.success_seq(), None, "reopened: not succeeded now");
    assert_eq!(t.last_success_seq, Some(7), "but where it last succeeded is kept");
    t.set_phase(SubtaskPhase::Blocked { by: "T0".into() });
    assert_eq!(t.blocked_by(), Some("T0"));
    t.set_phase(SubtaskPhase::Pending);
    assert_eq!(t.blocked_by(), None, "unblocked: nothing waits any more");
    t.set_phase(SubtaskPhase::SkippedByDecision { because: Some("T0".into()) });
    assert_eq!((t.status(), t.skipped_because()), (SubtaskStatus::SkippedByDecision, Some("T0")));
}

/// `wait` never holds longer than the lead's agent lets an MCP call last, whatever it is asked,
/// and says so: a longer one only ever came back as an error (L-44). Claude Code's lead is
/// started with its MCP timeouts lifted (`BoardWait::env`); Codex gives a call 300 seconds;
/// Grok returned a call of 1850 seconds, the longest tried.
#[test]
fn wait_returns_before_the_agent_gives_up_on_it() {
    use janus_base::lang::Lang;
    let limit = |kind: AgentKind| kind.profile().goal.as_ref().unwrap().board_wait.limit_secs;
    assert_eq!(limit(AgentKind::Claude), 30 * 60);
    assert!(limit(AgentKind::Codex) < 300);
    assert_eq!(limit(AgentKind::Grok), 30 * 60);
    for kind in [AgentKind::Claude, AgentKind::Codex, AgentKind::Grok] {
        let max = limit(kind);
        for asked in [json!({}), json!({ "timeout_sec": max + 1 }), json!({ "timeout_sec": 99_999 })] {
            assert_eq!(wait_limit(&asked, max), Duration::from_secs(max), "{kind:?} {asked}");
        }
        assert_eq!(wait_limit(&json!({ "timeout_sec": 10 }), max), Duration::from_secs(10), "a shorter wait as asked");
        assert_eq!(wait_limit(&json!({ "timeout_sec": 0 }), max), Duration::from_secs(1));
        let wait = &kind.profile().goal.as_ref().unwrap().board_wait;
        for lang in [Lang::Zh, Lang::En] {
            let d = LeadTool::Wait.definition(lang, janus_base::config::DEFAULT_MAX_CONCURRENT_ATTEMPTS, wait);
            assert_eq!(d["inputSchema"]["properties"]["timeout_sec"]["maximum"], max, "{kind:?}");
            assert!(d["description"].as_str().unwrap().contains(&max.to_string()), "{kind:?} {lang:?}");
        }
    }
}

/// A lead that packs every subtask's long description into one `orchestrate` call can run past
/// its model's output limit, and the call is lost whole before Janus sees it: the tool says to
/// split the submission and to point to material already in the working directory, in both
/// languages. It does not say to write the descriptions to a file: in a worktree that file would
/// be merged into the person's branch with the result.
#[test]
fn orchestrate_says_to_keep_one_call_within_one_reply() {
    use janus_base::lang::Lang;
    for (lang, split, point) in [
        (Lang::Zh, "分几次提交", "写路径，不要整段抄进来"),
        (Lang::En, "submit them over several calls", "by its path instead of copying it in"),
    ] {
        let d = LeadTool::Orchestrate.definition(
            lang,
            janus_base::config::DEFAULT_MAX_CONCURRENT_ATTEMPTS,
            &BoardWait::SHORT,
        );
        assert!(d["description"].as_str().unwrap().contains(split), "{lang:?}");
        let description =
            &d["inputSchema"]["properties"]["subtasks"]["items"]["properties"]["description"]["description"];
        assert!(description.as_str().unwrap().contains(point), "{lang:?}");
    }
}

/// The seat, not the id, says whose session a URL is: a subtask whose id is `lead` gets its own
/// token, which does not open the lead's seat, and the lead's does not open the subtask's.
#[test]
fn a_subtask_named_lead_has_its_own_seat() {
    let (lead, subtask) = (SessionKey::Lead, SessionKey::Subtask("lead".into()));
    let (a, b) = (session_token("secret", &lead), session_token("secret", &subtask));
    assert_ne!(a, b);
    assert_eq!(subtask.who(), "lead", "inside the run it is still the subtask called lead");
    let run = test_run(2);
    assert_eq!(crate::tools(&run, &subtask).own, Some(Toolset::Member));
    assert_eq!(crate::tools(&run, &lead).own, Some(Toolset::Lead));
}

/// A reopened attempt's prompt, in either language, lists the criteria to report against and never
/// asks for the result as text in its reply: how to hand in is only in the collaborator's rules.
#[test]
fn reopened_attempts_list_the_criteria_and_leave_handing_in_to_the_rules() {
    use janus_base::lang::Lang;
    let def = SubtaskDef {
        id: "T1".into(),
        title: "t".into(),
        description: "d".into(),
        deps: vec![],
        accept: vec!["页面能打开".into()],
        member: "m1".into(),
        max_attempts: 2,
        owns: vec![],
        continues: None,
        critiqued: false,
        critique: None,
    };
    let retry = Reopen::Retry { session: SessionChoice::Continue, note: None, revised: false };
    let issues = Reopen::Issues { ids: vec!["I1".into()] };
    for lang in [Lang::Zh, Lang::En] {
        for (reopen, found) in [(&retry, ""), (&issues, "- I1：空输入会崩溃")] {
            let p = continued_prompt(&def, 2, reopen, found, None, "", lang);
            assert!(p.contains("- 页面能打开") && !p.contains("```") && !p.contains("json"), "{lang:?}: {p}");
            assert!(!p.contains("submit") && !p.contains("逐条回报"), "{lang:?}: {p}");
        }
    }
}

/// A lead's goal is followed again after a restart only when the agent last said it was active
/// and no delivery ended it since.
#[test]
fn a_reloaded_goal_is_followed_as_it_last_stood() {
    let e = |seq: i64, kind: &str, data: Value| Event {
        owner: janus_model::record::LogOwner::Run,
        record_id: "r".into(),
        seq,
        ts: 0,
        kind: kind.into(),
        actor: "lead".into(),
        to: None,
        subtask: None,
        attempt: None,
        text: String::new(),
        data: Some(data),
    };
    let active = e(1, "goal.status", json!({ "status": "active" }));
    let cleared = e(2, "goal.status", json!({ "status": null }));
    let delivered = e(3, "run.delivered", json!({}));
    assert!(crate::lead::goal_was_active(std::slice::from_ref(&active)));
    assert!(!crate::lead::goal_was_active(&[active.clone(), cleared]), "the agent ended it");
    assert!(!crate::lead::goal_was_active(&[active, delivered]), "delivered since");
    assert!(!crate::lead::goal_was_active(&[]), "never said");
}

/// The lead's session is closed, open (in a turn or idle since it was last used) or parking, one
/// at a time: a parked session stays parked once it closes, and only an idle one may close.
#[test]
fn the_leads_session_is_in_one_state() {
    let mut lead = MainSession::default();
    assert!(lead.sid().is_none() && !lead.in_turn() && lead.idle_since().is_none());
    lead.set_in_turn(true);
    assert!(!lead.in_turn(), "no turn without a session");
    lead.opened("s1");
    assert_eq!(lead.sid(), Some("s1"));
    assert!(lead.idle_since().is_some(), "waits for its first prompt");
    lead.set_in_turn(true);
    assert!(lead.in_turn() && lead.idle_since().is_none(), "at work it is not idle");
    lead.set_in_turn(false);
    lead.park();
    assert!(lead.parking() && lead.sid().is_none() && lead.idle_since().is_none());
    lead.closed();
    assert!(lead.parking(), "parked until the run leaves memory");
    let mut ended = MainSession::default();
    ended.opened("s2");
    ended.closed();
    assert!(ended.sid().is_none() && !ended.parking());
}

/// Only the reply to a `/goal` prompt can turn the goal down: a later turn that quotes the words
/// does not end the run (TA-25).
#[test]
fn only_a_goal_prompt_can_be_refused() {
    let refusal = "/goal is only available in trusted workspaces";
    assert!(janus_model::session::goal_settle::goal_refused("/goal 加上 divide", refusal).is_some());
    assert!(janus_model::session::goal_settle::goal_refused("帮我看看这句报错", refusal).is_none());
    assert!(janus_model::session::goal_settle::goal_refused("/goal 加上 divide", "好的，开始做").is_none());
}
