//! Unit tests of the orchestrator's helpers.

use super::*;
use crate::team::run::board::lead::wait_limit;
use crate::team::run::board::tools::LeadTool;
use janus_agents::kinds::{AgentKind, BoardWait, InstructionChannel};
use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;
use janus_kernel::testkit::TestRecords;
use janus_model::record::{RecordKind, SoloKind};
use janus_session::Control;
use janus_session::hub::Driving;
use janus_session::requests::cancelled_reply;
use janus_session::requests::is_user_request;
use janus_session::state::MainSession;
use janus_session::turn::edited_paths;
use tokio::sync::mpsc;

fn member_with(kind: AgentKind, provider: &str, employee: &str) -> Member {
    let mut m = test_run(1).hub.members.remove(0);
    m.name = "Reviewer".into();
    m.kind = kind;
    m.agent_name = "Codex".into();
    m.prompt = provider.into();
    m.employee_prompt = employee.into();
    m
}

/// Each runtime gets its member's skills its own way and the MCP servers through the run's router,
/// never with their values; a reload gets the same opening.
#[tokio::test]
async fn sessions_open_with_the_members_resources() {
    let dir = janus_base::testkit::scratch::dir("opening");
    let app = test_app(&dir);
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
        pin: None,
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
        member: run.hub.members[1].id.clone(),
        max_attempts: 2,
        owns: vec![],
        verifies: None,
        continues: None,
    };
    assert!(!subtask_prompt(&run, &def, "", &[], &[], None).contains("团队共享资料"));
    run.shared_context = "目标用户是独立开发者".into();
    let p = subtask_prompt(&run, &def, "", &[], &[], None);
    assert!(p.starts_with("你的子任务 T1：t\n描述：d\n\n验收标准：\n- a"), "the subtask comes first: {p}");
    assert!(p.ends_with("团队共享资料（用户维护；和子任务描述冲突时以描述为准）：\n目标用户是独立开发者"), "{p}");
    run.hub.lang = Lang::En;
    let p = subtask_prompt(&run, &def, "", &[], &[], None);
    assert!(
        p.starts_with("Your subtask T1: t")
            && p.ends_with("Shared team context (kept by the user; your subtask's description wins where they conflict):\n目标用户是独立开发者"),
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
        pin: None,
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
        pin: None,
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

/// Janus's rules for a collaborator lead its system layer, the person's standing rules follow,
/// and Codex gets both as developer instructions. The subtask prompt carries only the subtask.
#[test]
fn the_system_layer_holds_janus_rules_then_the_persons() {
    // The board names its tools itself (its instructions): the rules hold no tool list and no
    // skills sentence.
    let rules = collaborator_rules(Lang::En);
    assert!(
        !rules.contains("```json")
            && !rules.contains("Collaboration tools")
            && !rules.contains("janus.board_post")
            && !rules.contains("janus-skills"),
        "{rules}"
    );
    let say = crate::engine::holding::janus::tool_instructions(
        tools_of(RecordKind::Goal, &SessionKey::Subtask("T1".into()), false),
        Lang::En,
    );
    assert!(say.contains("- submit: ") && say.contains("- board_post: ") && say.is_ascii(), "{say}");
    assert!(rules.is_ascii(), "{rules}");
    let zh = collaborator_rules(Lang::Zh);
    assert!(zh.starts_with("你是 Janus 团队的协作者，") && !zh.contains("协作工具") && !zh.contains("```json"), "{zh}");
    // Committing, pushing and deploying follow the subtask's description, not a ban of Janus's own.
    assert!(rules.contains("Commit, push, or deploy only when your subtask's description asks for it"), "{rules}");
    assert!(!rules.contains("Do not commit"), "{rules}");
    let standing = standing_instructions(&member_with(AgentKind::Codex, "", "先运行现有测试"), Lang::En);
    let text = system_layer(&[&rules, "", &standing]);
    assert!(text.starts_with("You are a collaborator on the Janus team:"));
    assert!(text.ends_with("Employee instructions (Reviewer):\n先运行现有测试"));
    assert_eq!(system_layer(&[" ", ""]), "");
    let spec = || janus_session::acp::client::AgentSpec {
        id: "c".into(),
        kind: AgentKind::Codex,
        name: "Codex".into(),
        program: "node".into(),
        args: vec![],
        env: vec![],
        pin: None,
    };
    let codex = member_spec(spec(), &member_with(AgentKind::Codex, "", ""), &text, false);
    let cfg: Value = serde_json::from_str(&codex.env[0].1).unwrap();
    assert_eq!(cfg["developer_instructions"], text);
    assert!(
        member_spec(spec(), &member_with(AgentKind::Claude, "", ""), &text, false).env.is_empty(),
        "Claude Code takes it in session/new"
    );

    let run = test_run(2);
    let def = SubtaskDef {
        id: "T1".into(),
        title: "t".into(),
        description: "d".into(),
        deps: vec![],
        accept: vec!["a".into()],
        member: run.hub.members[1].id.clone(),
        max_attempts: 2,
        owns: vec![],
        verifies: None,
        continues: None,
    };
    let subtask = subtask_prompt(&run, &def, "", &[], &[], None);
    assert!(
        subtask.contains("你的子任务 T1") && !subtask.contains("```json") && !subtask.contains("janus.board_post"),
        "{subtask}"
    );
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
    let app = test_app(&dir);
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
    let app = test_app(&dir);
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
    let app = test_app(&dir);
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
fn long_results_are_clipped_on_the_board() {
    let items: Vec<String> = (0..5).map(|i| format!("证据{i}")).collect();
    let (text, clipped) = inline_list(&items, janus_base::lang::Lang::Zh);
    assert!(clipped && text.contains("证据2") && !text.contains("证据3") && text.ends_with("等共 5 条"), "{text}");
    let (text, clipped) = inline_list(&items[..2], janus_base::lang::Lang::Zh);
    assert!(!clipped && text == "证据0；证据1");
    let (text, _) = inline_list(&items, janus_base::lang::Lang::En);
    assert!(text.ends_with("; 5 in all"), "{text}");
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
    let app = test_app(&dir);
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
        verifies: None,
        continues: None,
    };
    run.hub.st.lock().unwrap().subtasks.push(Subtask::new(def, "m1".into(), 0));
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
    app.runs.check_aborted(&run, "T1", &mut ctl).unwrap();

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
    let stopped = app.runs.check_aborted(&run, "T1", &mut ctl).unwrap_err();
    assert!(stopped.downcast_ref::<Cancelled>().is_some(), "{stopped:#}");
    let _ = std::fs::remove_dir_all(&dir);
}

fn test_run(team_size: usize) -> Run {
    Run::new(RunRecord {
        id: "r-test".into(),
        goal: "测试目标".into(),
        workdir: PathBuf::from("/tmp"),
        worktree: None,
        members: (0..team_size)
            .map(|i| Member {
                id: format!("m{i}"),
                name: format!("成员{i}"),
                duty: String::new(),
                agent: String::new(),
                agent_name: String::new(),
                lead: i == 0,
                color: String::new(),
                initials: String::new(),
                model: String::new(),
                effort: String::new(),
                session: json!({}),
                permission: String::new(),
                kind: AgentKind::Claude,
                prompt: String::new(),
                employee_prompt: String::new(),
                resources: vec![],
                employee: String::new(),
                employee_version: None,
                propose_employees: false,
            })
            .collect(),
        git: false,
        base_ref: String::new(),
        shared_context: String::new(),
        goal_images: vec![],
        lang: janus_base::lang::Lang::Zh,
        last_seq: 0,
        status: RecordStatus::Starting,
        asker: Asker::Person,
        runs: std::sync::Weak::new(),
    })
}

#[test]
fn the_lead_is_told_each_collaborator() {
    let mut run = test_run(2);
    run.hub.members[1].duty = "独立检查变更，寻找风险与反例".into();
    run.hub.members[1].agent_name = "Codex".into();
    run.hub.members[1].permission = "Full access".into();
    let lines = crate::team::run::lead::member_lines(&run);
    assert_eq!(lines, "- m1：成员1 · 职责：独立检查变更，寻找风险与反例", "only who and what for");
    assert!(!lines.contains("m0"), "the lead is not its own collaborator: {lines}");
    run.hub.lang = Lang::En;
    assert_eq!(crate::team::run::lead::member_lines(&run), "- m1: 成员1 · Duty: 独立检查变更，寻找风险与反例");
}

/// Events written at the same time from several threads reach the stream in seq order;
/// the app treats a gap as missed events.
#[test]
fn concurrent_events_are_broadcast_in_seq_order() {
    let dir = janus_base::testkit::scratch::dir("unit-emit-order");
    let app = test_app(&dir);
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
    let app = test_app(&dir);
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
    let app = test_app(&dir);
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
        verifies: None,
        continues: None,
    };
    let mut t = Subtask::new(def, "m1".into(), 0);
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

/// A verification checking reworked work again concludes after the lead planned more work on it:
/// until its new conclusion is stored, that work is held back as planned before the verdict, not
/// let through by the seq of its earlier conclusion.
#[test]
fn a_new_verdict_holds_back_work_planned_before_it_is_stored() {
    let def = |id: &str, deps: &[&str], verifies: Option<&str>| SubtaskDef {
        id: id.into(),
        title: "t".into(),
        description: "d".into(),
        deps: deps.iter().map(|d| d.to_string()).collect(),
        accept: vec!["a".into()],
        member: "m1".into(),
        max_attempts: 2,
        owns: vec![],
        verifies: verifies.map(str::to_owned),
        continues: None,
    };
    let mut v1 = Subtask::new(def("V1", &[], Some("T1")), "m2".into(), 1);
    // Its first conclusion was stored at 5; it checks the reworked T1 again.
    v1.set_phase(SubtaskPhase::Running { attempt: "a1".into() });
    v1.set_phase(SubtaskPhase::Succeeded { seq: None });
    v1.success_recorded(5);
    v1.set_phase(SubtaskPhase::Pending);
    v1.set_phase(SubtaskPhase::Running { attempt: "a2".into() });
    // Planned at 10, after the first conclusion and before the second.
    let d1 = Subtask::new(def("D1", &["V1"], None), "m1".into(), 10);
    // The second conclusion rejects the work; its event is not stored yet.
    v1.set_phase(SubtaskPhase::Succeeded { seq: None });
    v1.result =
        Some(SubtaskResult { verdict: Some(SaidVerdict::Known(Verdict::Rejected)), ..SubtaskResult::default() });
    let subtasks = vec![v1, d1];
    assert_eq!(DepGate::of(&subtasks).holds(&subtasks[1]), Some(("V1".into(), Some(Verdict::Rejected))));
}

/// A goal with a field this build does not know is refused rather than quietly done without it:
/// a cost ceiling from an older client is not kept any more.
#[test]
fn a_goal_with_an_unknown_field_is_refused() {
    assert!(serde_json::from_value::<NewRun>(json!({ "goal": "g", "team": "w" })).is_ok());
    assert!(serde_json::from_value::<NewRun>(json!({ "goal": "g", "team": "w", "maxCostUsd": 1 })).is_err());
}

/// Each caller of the `janus` server lists its own tools, the memory tools it may use and the
/// artifacts, every name once; a chat has only the artifacts, and a consolidation no artifacts.
/// The tools a run or a Solo of `kind` gives `seat` (`Holding::tools`), a Solo's one member
/// proposing digital employees or not.
fn tools_of(kind: RecordKind, seat: &SessionKey, proposes: bool) -> Tools {
    match kind.solo() {
        Some(solo) => solo.tools(proposes),
        None => crate::team::run::tools(seat),
    }
}

/// What `initialize` tells a session names every tool it lists, in both languages: the list and
/// the instructions come from the same `Tools`, so a session learns of each tool it has.
#[test]
fn the_instructions_name_every_listed_tool() {
    let seats = [
        (RecordKind::Goal, SessionKey::Lead, false),
        (RecordKind::Goal, SessionKey::Subtask("T1".into()), false),
        (RecordKind::Solo(SoloKind::Loop), SessionKey::Lead, false),
        (RecordKind::Solo(SoloKind::Consolidation), SessionKey::Lead, false),
        (RecordKind::Solo(SoloKind::Chat), SessionKey::Lead, false),
        (RecordKind::Solo(SoloKind::Chat), SessionKey::Lead, true),
    ];
    for (kind, seat, proposes) in seats {
        let tools = tools_of(kind, &seat, proposes);
        for lang in [Lang::Zh, Lang::En] {
            let say = crate::engine::holding::janus::tool_instructions(tools, lang);
            for tool in crate::engine::holding::janus::tool_list(
                tools,
                lang,
                janus_base::config::DEFAULT_MAX_CONCURRENT_ATTEMPTS,
                &BoardWait::SHORT,
            ) {
                let name = tool["name"].as_str().unwrap();
                assert!(say.contains(name), "{kind:?} {seat:?} {lang:?}: {name} is not in\n{say}");
            }
        }
    }
}

#[test]
fn each_caller_lists_its_own_tools_once() {
    let names = |c: Tools| -> Vec<String> {
        crate::engine::holding::janus::tool_list(
            c,
            janus_base::lang::Lang::Zh,
            janus_base::config::DEFAULT_MAX_CONCURRENT_ATTEMPTS,
            &BoardWait::SHORT,
        )
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect::<Vec<_>>()
    };
    let (lead, t1) = (SessionKey::Lead, SessionKey::Subtask("T1".into()));
    for (kind, seat) in [
        (RecordKind::Goal, &lead),
        (RecordKind::Goal, &t1),
        (RecordKind::Solo(SoloKind::Loop), &lead),
        (RecordKind::Solo(SoloKind::Consolidation), &lead),
    ] {
        let c = tools_of(kind, seat, false);
        let listed = names(c);
        let unique: HashSet<&String> = listed.iter().collect();
        assert_eq!(unique.len(), listed.len(), "{c:?} lists a tool twice: {listed:?}");
        assert!(listed.iter().all(|n| !n.is_empty()), "{c:?}");
        let consolidation = kind == RecordKind::Solo(SoloKind::Consolidation);
        assert_eq!(listed.contains(&"forget".to_string()), consolidation, "{c:?}");
        assert!(listed.contains(&"recall".to_string()), "{c:?}");
        assert_eq!(listed.contains(&"publish_artifact".to_string()), !consolidation, "{c:?}");
    }
    assert_eq!(
        names(tools_of(RecordKind::Solo(SoloKind::Consolidation), &lead, false)),
        ["recall", "remember", "forget"]
    );
    assert!(names(tools_of(RecordKind::Goal, &lead, false)).contains(&"orchestrate".to_string()));
    let member = names(tools_of(RecordKind::Goal, &t1, false));
    assert!(["board_post", "submit", "ask"].iter().all(|t| member.contains(&t.to_string())), "{member:?}");
    // A subtask whose id is `lead` is still a subtask: its seat says so, not its id.
    let named_lead = names(tools_of(RecordKind::Goal, &SessionKey::Subtask("lead".into()), false));
    assert!(named_lead.contains(&"submit".to_string()) && !named_lead.contains(&"orchestrate".to_string()));
    assert!(names(tools_of(RecordKind::Solo(SoloKind::Loop), &lead, false)).contains(&"dispatch".to_string()));
    let artifacts = ["publish_artifact", "edit_artifact", "list_artifacts", "read_artifact"];
    assert_eq!(
        names(tools_of(RecordKind::Solo(SoloKind::Chat), &lead, false)),
        artifacts,
        "a chat has no tools of its own"
    );
    assert_eq!(
        names(tools_of(RecordKind::Solo(SoloKind::Chat), &lead, true)),
        [&["list_employees", "propose_employees"][..], &artifacts].concat(),
        "nor team memory"
    );
}

/// `wait` never holds longer than the lead's agent lets an MCP call last, whatever it is asked,
/// and says so: a longer one only ever came back as an error (L-44). Claude Code's lead is
/// started with its MCP timeouts lifted (`BoardWait::env`); Codex gives a call 300 seconds,
/// OpenCode 12 hours; Grok is not measured yet and keeps under the common 60 seconds.
#[test]
fn wait_returns_before_the_agent_gives_up_on_it() {
    use janus_base::lang::Lang;
    let limit = |kind: AgentKind| kind.profile().goal.as_ref().unwrap().board_wait.limit_secs;
    assert_eq!(limit(AgentKind::Claude), 30 * 60);
    assert!(limit(AgentKind::Codex) < 300);
    assert_eq!(limit(AgentKind::Opencode), 60 * 60);
    assert!(limit(AgentKind::Grok) < 60);
    for kind in [AgentKind::Claude, AgentKind::Codex, AgentKind::Opencode, AgentKind::Grok] {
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
/// languages.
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

/// The board speaks the run's language: every tool description and parameter description, and
/// the board entries the lead reads, come in Chinese or English.
#[test]
fn the_board_speaks_the_runs_language() {
    use janus_base::lang::Lang;
    fn texts(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::Object(m) => {
                for (k, x) in m {
                    match x {
                        Value::String(s) if k == "description" => out.push(s.clone()),
                        _ => texts(x, out),
                    }
                }
            }
            Value::Array(a) => a.iter().for_each(|x| texts(x, out)),
            _ => {}
        }
    }
    let cjk = |s: &str| s.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c));
    let seats = [
        (RecordKind::Goal, SessionKey::Lead, false),
        (RecordKind::Goal, SessionKey::Subtask("T1".into()), false),
        (RecordKind::Solo(SoloKind::Chat), SessionKey::Lead, true),
    ];
    for (kind, seat, proposes) in seats {
        let caller = tools_of(kind, &seat, proposes);
        for (lang, chinese) in [(Lang::Zh, true), (Lang::En, false)] {
            let mut all = vec![];
            texts(
                &json!(crate::engine::holding::janus::tool_list(
                    caller,
                    lang,
                    janus_base::config::DEFAULT_MAX_CONCURRENT_ATTEMPTS,
                    &BoardWait::SHORT
                )),
                &mut all,
            );
            assert!(!all.is_empty());
            for d in all.iter().filter(|d| !d.is_empty()) {
                assert_eq!(cjk(d), chinese, "{caller:?} {lang:?}: {d}");
            }
        }
    }
    let wait =
        LeadTool::Wait.definition(Lang::En, janus_base::config::DEFAULT_MAX_CONCURRENT_ATTEMPTS, &BoardWait::SHORT);
    let about = wait["description"].as_str().unwrap();
    assert!(about.contains("which is also the most") && about.contains("pushed into your session"), "{about}");
    let amend =
        LeadTool::Amend.definition(Lang::Zh, janus_base::config::DEFAULT_MAX_CONCURRENT_ATTEMPTS, &BoardWait::SHORT);
    assert!(amend["description"].as_str().unwrap().contains("独立验证子任务的判定和结论不能用它改"), "{amend}");

    let mut run = test_run(2);
    run.hub.lang = Lang::En;
    let def = SubtaskDef {
        id: "T1".into(),
        title: "Parser".into(),
        description: "d".into(),
        deps: vec![],
        accept: vec!["a".into()],
        member: "m1".into(),
        max_attempts: 2,
        owns: vec![],
        verifies: None,
        continues: None,
    };
    run.hub.st.lock().unwrap().subtasks.push(Subtask::new(def, "m1".into(), 0));
    let asked = janus_model::record::log::Event {
        owner: janus_model::record::LogOwner::Run,
        record_id: run.hub.id.clone(),
        seq: 5,
        ts: 0,
        kind: EventKind::QuestionAsked.as_str().into(),
        actor: "m1".into(),
        to: Some("lead".into()),
        subtask: Some("T1".into()),
        attempt: Some(1),
        text: String::new(),
        data: Some(json!({ "question": "Which name?", "options": ["a", "b"] })),
    };
    let entry = board_entry(&run, &asked).unwrap();
    assert_eq!(entry, "- [Question] T1 \"Parser\" · 成员1 waits for your answer: Which name? (options: a / b)");
    run.hub.lang = Lang::Zh;
    assert!(
        board_entry(&run, &asked)
            .unwrap()
            .starts_with("- [提问] T1「Parser」· 成员1 等你回答：Which name?（选项：a / b）")
    );
    // The person's answer on the card reaches the lead with the note they added to the option.
    let answered = janus_model::record::log::Event {
        seq: 6,
        kind: EventKind::QuestionAnswered.as_str().into(),
        actor: "user".into(),
        to: Some("m1".into()),
        data: Some(json!({ "answer": "a", "note": "keep it short", "via": "app" })),
        ..asked
    };
    assert_eq!(
        board_entry(&run, &answered).unwrap(),
        "- [用户已回答] T1「Parser」· 成员1 的提问由用户直接回答了：a（补充：keep it short）。你不用再回答。"
    );
}

/// The seat, not the id, says whose session a URL is: a subtask whose id is `lead` gets its own
/// token, which does not open the lead's seat, and the lead's does not open the subtask's.
#[test]
fn a_subtask_named_lead_has_its_own_seat() {
    let (lead, subtask) = (SessionKey::Lead, SessionKey::Subtask("lead".into()));
    let (a, b) = (session_token("secret", &lead), session_token("secret", &subtask));
    assert_ne!(a, b);
    assert_eq!(subtask.who(), "lead", "inside the run it is still the subtask called lead");
    assert_eq!(tools_of(RecordKind::Goal, &subtask, false).own, Some(Toolset::Member));
    assert_eq!(tools_of(RecordKind::Goal, &lead, false).own, Some(Toolset::Lead));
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
        verifies: None,
        continues: None,
    };
    let retry = Reopen::Retry { session: SessionChoice::Continue, from: None, note: None, revised: false };
    let reverify = Reopen::Reverify { target: "T0".into() };
    let findings = Review::Findings("V1 rejected it".into());
    for lang in [Lang::Zh, Lang::En] {
        for (reopen, review) in [(&retry, None), (&retry, Some(&findings)), (&reverify, None)] {
            let p = continued_prompt(&def, 2, reopen, review, None, "", lang);
            assert!(p.contains("- 页面能打开") && !p.contains("```") && !p.contains("json"), "{lang:?}: {p}");
            assert!(!p.contains("submit") && !p.contains("逐条"), "{lang:?}: {p}");
        }
    }
}

/// The end-to-end tests run on shortened waits, so what they no longer sit through is held here:
/// the built-in waits, and that settings shorten only the ones they name.
#[test]
fn settings_shorten_only_the_waits_they_name() {
    assert_eq!(RETRY_AFTER, Duration::from_secs(30));
    assert_eq!(janus_agents::runtimes::FIRST_CHECK_AFTER, Duration::from_secs(45));
    assert_eq!(crate::steward::agent::work::TICK, Duration::from_secs(60));
    assert_eq!(janus_session::config::STALL_AFTER, Duration::from_secs(600));

    let short = Duration::from_millis(250);
    let timers =
        janus_base::config::Timers { retry_after: Some(short), steward_tick: Some(short), ..Default::default() };
    let dir = janus_base::testkit::scratch::dir("shortened-waits");
    let app = test_app_with(&dir, |c| c.shorten(&timers));
    assert_eq!((app.runs.cfg.retry_after, app.steward_cfg.tick), (short, short));
    assert_eq!(app.agents.cfg.runtime_check_after, janus_agents::runtimes::FIRST_CHECK_AFTER);
    assert_eq!(app.sessions.cfg.stall_after, janus_session::config::STALL_AFTER);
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
    assert!(crate::team::run::lead::goal_was_active(std::slice::from_ref(&active)));
    assert!(!crate::team::run::lead::goal_was_active(&[active.clone(), cleared]), "the agent ended it");
    assert!(!crate::team::run::lead::goal_was_active(&[active, delivered]), "delivered since");
    assert!(!crate::team::run::lead::goal_was_active(&[]), "never said");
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
