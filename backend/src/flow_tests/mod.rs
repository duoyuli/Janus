//! End-to-end runs against a scripted ACP agent (testdata/fake_acp.py): each test drives one of
//! the paths that used to leave a run stuck, and checks it either delivers or waits somewhere
//! the person can act.

use crate::app::{App, test_app_with};
use anyhow::Result;
use janus_base::text::clip;
use janus_base::util::now_ms;
use janus_model::record::Actor;
use janus_model::record::LogOwner;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::log::ev;
use janus_model::record::status::RecordStatus;
use janus_model::run::status::SubtaskStatus;
use janus_model::session::SessionKey;
use janus_runs::board::entries::*;
use janus_runs::orchestrator::*;
use janus_session::Owner;
use janus_session::acp::client::AcpConn;
use janus_session::action::Refused;
use janus_session::mcp::session_token;
use janus_session::{Sender, Steer};
use janus_store::ConfigKind;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

// The flows of each area live in their own files under `flow_tests/`, the harness
// they share in `harness.rs`; this file keeps the subtask lifecycle.
mod harness;
use harness::*;

mod actions;
mod artifacts;
mod board_rules;
mod chats;
mod collaboration;
mod delivery;
mod evidence;
mod files;
pub(crate) mod lead;
mod library_router;
mod live;
mod loops;
mod memory;
mod memory_commits;
mod memory_follow_up;
mod memory_history;
mod messages;
mod native_wait;
mod own_programs;
mod owners;
mod pi;
mod project_chats;
mod queue;
mod retract;
mod rework;
mod seats;
mod skill_router;
mod steward;
mod steward_catch_up;
mod steward_chats;
mod steward_hub;
mod subtasks;
mod unresolved;
mod usage;
mod worktrees;

/// An employee's session controls reach the agent (seeded at session/new and set per session), a
/// plan mode never runs, and the agent's own permission options and forms come back to the
/// person and are answered in the agent's terms.
#[tokio::test(flavor = "multi_thread")]
async fn agent_requests_reach_the_person() {
    let h = harness("requests", &[("lead", false), ("m1", false)], json!({ "T1": ["permission"], "T2": ["elicit"] }));
    let mut agent = h.app.k.db.get_config(ConfigKind::Agent, "fake").unwrap().unwrap();
    agent["options"]["controls"].as_array_mut().unwrap().push(json!({ "id": "plan_mode", "name": "Plan", "type": "boolean", "via": "config", "current": false, "permission": true, "options": [] }));
    h.app.k.db.put_config(ConfigKind::Agent, "fake", &agent, now_ms()).unwrap();
    // The agent starts in Plan mode and the employee asks for it: Janus switches it off.
    std::fs::write(h.dir.join("fake/plan-on"), "").unwrap();
    let mut employee = h.app.k.db.get_config(ConfigKind::Employee, "m1").unwrap().unwrap();
    employee["session"] = json!({ "mode": "full", "plan_mode": true });
    h.app.k.db.put_config(ConfigKind::Employee, "m1", &employee, now_ms()).unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m1", json!({ "deps": ["T1"] }))])).await;

    wait_until(&h.app, &run, "permission request", |e| has(e, "approval.requested")).await;
    let req = events(&h.app, &run).into_iter().find(|e| e.kind.as_str() == "approval.requested").unwrap();
    assert_eq!(
        req.data.as_ref().unwrap()["options"].as_array().unwrap().len(),
        3,
        "every option the agent offered is shown"
    );
    act(
        &h,
        &run,
        json!({ "type": "approve", "key": req.data.as_ref().unwrap()["key"], "subtask": "T1", "allow": true, "option": "a2", "label": "Always allow" }),
    );

    wait_until(&h.app, &run, "form request", |e| has(e, "input.requested")).await;
    let form = events(&h.app, &run).into_iter().find(|e| e.kind.as_str() == "input.requested").unwrap();
    assert_eq!(form.data.as_ref().unwrap()["schema"]["required"], json!(["name"]));
    act(
        &h,
        &run,
        json!({ "type": "input", "key": form.data.as_ref().unwrap()["key"], "subtask": "T2", "action": "accept", "content": { "name": "janus" } }),
    );

    wait_until(&h.app, &run, "T2", |e| {
        e.iter().any(|e| e.kind.as_str() == "subtask.succeeded" && e.subtask.as_deref() == Some("T2"))
    })
    .await;
    finish_lead(&h);
    wait_until(&h.app, &run, "delivery", |e| has(e, "run.delivered")).await;
    let evs = events(&h.app, &run);
    let summary = |t: &str| {
        evs.iter()
            .find(|e| e.kind.as_str() == "result.submitted" && e.subtask.as_deref() == Some(t))
            .map(|e| e.data.as_ref().unwrap()["summary"].as_str().unwrap_or_default().to_string())
            .unwrap_or_default()
    };
    assert_eq!(summary("T1"), "picked a2", "the chosen option, not a generic allow");
    assert_eq!(summary("T2"), "accept janus");
    let started =
        evs.iter().find(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T1")).unwrap();
    assert_eq!(started.data.as_ref().unwrap()["config"]["controls"]["mode"], "full");
    assert!(
        started.data.as_ref().unwrap()["config"]["controls"].get("plan_mode").is_none(),
        "plan mode is not an employee choice"
    );
    let calls = h.calls();
    assert!(calls.contains("set mode \"full\"") && calls.contains("set plan_mode false"), "{calls}");
    assert!(!calls.contains("set plan_mode true"), "{calls}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// An agent that asks before calling the board's own tool is allowed once at once: the request
/// never reaches the person.
#[tokio::test(flavor = "multi_thread")]
async fn a_request_about_a_janus_tool_is_allowed_at_once() {
    let h = harness("janus-tool-request", &[("lead", false), ("m1", false)], json!({ "T1": ["permission-janus"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1's result", |e| {
        e.iter().any(|e| e.kind.as_str() == "result.submitted" && e.subtask.as_deref() == Some("T1"))
    })
    .await;
    let evs = events(&h.app, &run);
    assert!(!has(&evs, "approval.requested"), "nobody is asked");
    let summary =
        evs.iter().find(|e| e.kind.as_str() == "result.submitted").unwrap().data.as_ref().unwrap()["summary"].clone();
    assert_eq!(summary, "picked a1", "allowed once, never always");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Rejecting a request whose agent offered no reject option cancels it: it never goes back as one
/// of the allow options.
#[tokio::test(flavor = "multi_thread")]
async fn a_rejection_with_no_reject_option_is_a_cancellation() {
    let h = harness("reject-no-option", &[("lead", false), ("m1", false)], json!({ "T1": ["permission-allow-only"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "permission request", |e| has(e, "approval.requested")).await;
    let req = events(&h.app, &run).into_iter().find(|e| e.kind.as_str() == "approval.requested").unwrap();
    act(
        &h,
        &run,
        json!({ "type": "approve", "key": req.data.as_ref().unwrap()["key"], "subtask": "T1", "allow": false }),
    );
    wait_until(&h.app, &run, "T1's result", |e| {
        e.iter().any(|e| e.kind.as_str() == "result.submitted" && e.subtask.as_deref() == Some("T1"))
    })
    .await;
    let summary = events(&h.app, &run)
        .into_iter()
        .find(|e| e.kind.as_str() == "result.submitted" && e.subtask.as_deref() == Some("T1"))
        .map(|e| e.data.unwrap()["summary"].as_str().unwrap_or_default().to_string())
        .unwrap();
    assert_eq!(summary, "picked cancelled");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The watchdog tells the lead about a silent attempt (once per quiet spell) and one repeating
/// the same tool call, and leaves alone an attempt that waits on the person.
#[tokio::test(flavor = "multi_thread")]
async fn watchdog_reports_stalled_subtasks() {
    let h = harness_with(
        "watchdog",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["slow"], "T2": ["loop"], "T3": ["permission"] }),
        |c| c.sessions.stall_after = Duration::from_secs(1),
    );
    let run = start(
        &h,
        json!([
            subtask("T1", "m1", json!({})),
            subtask("T2", "m2", json!({})),
            subtask("T3", "m2", json!({ "deps": ["T2"] }))
        ]),
    )
    .await;
    let stalled = |e: &[Event], t: &str, reason: &str| {
        e.iter()
            .filter(|e| {
                e.kind.as_str() == "subtask.stalled"
                    && e.subtask.as_deref() == Some(t)
                    && e.data.as_ref().unwrap()["reason"] == reason
            })
            .count()
    };
    wait_until(&h.app, &run, "both stalls", |e| stalled(e, "T1", "idle") > 0 && stalled(e, "T2", "loop") > 0).await;
    let (board, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("[停滞] T1") && board.contains("没有输出或工具调用"), "{board}");
    assert!(board.contains("[停滞] T2") && board.contains("连续 5 次") && board.contains("cat missing.txt"), "{board}");

    // T3 waits on the person's approval: that silence is not the agent's.
    wait_until(&h.app, &run, "T3 asks", |e| has(e, "approval.requested")).await;
    tokio::time::sleep(Duration::from_millis(2500)).await;
    let evs = events(&h.app, &run);
    assert_eq!(stalled(&evs, "T1", "idle"), 1, "one report per quiet spell");
    assert_eq!(stalled(&evs, "T3", "idle"), 0, "waiting on the person is not a stall");
    let req = evs.iter().find(|e| e.kind.as_str() == "approval.requested").unwrap();
    act(
        &h,
        &run,
        json!({ "type": "approve", "key": req.data.as_ref().unwrap()["key"], "subtask": "T3", "allow": true }),
    );

    // The person interrupts T1 and holds its session (no `session.taken_over`): the silence is theirs.
    act(&h, &run, json!({ "type": "interrupt", "subtask": "T1" }));
    wait_until(&h.app, &run, "T1 held", |e| subtask_event(e, "session.interrupted", "T1")).await;
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(stalled(&events(&h.app, &run), "T1", "idle"), 1, "a session the person holds is not stalled");
    let (text, err) = tool(&h.app, &run, "lead", "cancel", json!({ "subtasks": ["T1"], "reason": "卡住了" })).await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "T3", |e| subtask_event(e, "subtask.succeeded", "T3")).await;
    finish_lead(&h);
    wait_until(&h.app, &run, "delivery", |e| has(e, "run.delivered")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A failed verification goes to the lead instead of a fresh retry; the lead accepts, retries,
/// cancels or hands a decision to the person, and blocked subtasks follow without re-orchestration.
#[tokio::test(flavor = "multi_thread")]
async fn lead_resolves_failed_subtasks() {
    let h = harness(
        "resolve",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["unmet"], "T2": ["ok"], "T3": ["slow", "ok"], "T4": ["ok"] }),
    );
    let run =
        h.app.runs.create_run(NewRun { goal: "测试".into(), team: "ws".into(), ..Default::default() }).await.unwrap();
    for _ in 0..100 {
        if h.app.runs.run(&run).is_some_and(|r| !r.hub.st.lock().unwrap().mcp_token.is_empty()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // Every subtask needs acceptance criteria: the executor verifies against them.
    let (text, err) = tool(
        &h.app,
        &run,
        "lead",
        "orchestrate",
        json!({ "subtasks": [{ "id": "T1", "title": "T1", "description": "T1", "member": "m1" }] }),
    )
    .await;
    assert!(err && text.contains("缺少 accept"), "{text}");

    // T1's executor cannot meet its criterion, even after the fix round; T2 waits on T1.
    let (text, err) = tool(
        &h.app,
        &run,
        "lead",
        "orchestrate",
        json!({ "subtasks": [
        subtask("T1", "m1", json!({ "accept": ["页面能打开"] })), subtask("T2", "m2", json!({ "deps": ["T1"] }))] }),
    )
    .await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "T1 failed", |e| subtask_event(e, "subtask.failed", "T1")).await;
    let evs = events(&h.app, &run);
    assert_eq!(
        evs.iter().filter(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T1")).count(),
        1,
        "no fresh retry for a failed verification"
    );
    assert!(!subtask_event(&evs, "subtask.retry_scheduled", "T1"));
    let (board, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("[没通过验收] T1") && board.contains("\n  - 自认没有达到「页面能打开」"), "{board}");
    // A finished subtask does not take messages: they would land in some later session.
    let (text, err) = tool(&h.app, &run, "lead", "reply", json!({ "subtask": "T1", "text": "继续" })).await;
    assert!(err && text.contains("已经结束"), "{text}");
    // Accepting is said, not read from the subtask's state: without accept nothing is revised.
    let (text, err) =
        tool(&h.app, &run, "lead", "amend", json!({ "subtask": "T1", "text": "我打开过页面，可以用" })).await;
    assert!(err && text.contains("accept: true"), "{text}");
    let (text, err) =
        tool(&h.app, &run, "lead", "amend", json!({ "subtask": "T1", "text": "我打开过页面，可以用", "accept": true }))
            .await;
    assert!(!err, "{text}");
    let (text, err) =
        tool(&h.app, &run, "lead", "amend", json!({ "subtask": "T1", "text": "再接受一次", "accept": true })).await;
    assert!(err && text.contains("已经完成"), "{text}");
    wait_until(&h.app, &run, "T2 after accept", |e| subtask_event(e, "subtask.succeeded", "T2")).await;

    // Cancelling a running subtask stops it and drops what depends on it; retry brings them back.
    let (text, err) = tool(
        &h.app,
        &run,
        "lead",
        "orchestrate",
        json!({ "subtasks": [subtask("T3", "m1", json!({})), subtask("T4", "m2", json!({ "deps": ["T3"] }))] }),
    )
    .await;
    assert!(!err, "{text}");
    // At work on its first step: cancelled before it read the prompt, its agent would leave that
    // step to the retry, which would then never end.
    wait_logged(&h, "T3 slow").await;
    let (text, err) = tool(&h.app, &run, "lead", "cancel", json!({ "subtasks": ["T3"], "reason": "换个做法" })).await;
    assert!(!err && text.contains("T3") && text.contains("T4"), "{text}");
    wait_until(&h.app, &run, "T4 dropped", |e| subtask_event(e, "subtask.skipped_by_decision", "T4")).await;
    let (text, err) = tool(
        &h.app,
        &run,
        "lead",
        "retry",
        json!({ "subtask": "T3", "session": "new", "description": "换个做法再做一次", "accept": ["换了做法"] }),
    )
    .await;
    assert!(!err && text.contains("因它被取消的 T4 也恢复了"), "{text}");
    // T4 was dropped only because of T3, so it came back with it.
    let (text, err) = tool(&h.app, &run, "lead", "retry", json!({ "subtask": "T4", "session": "new" })).await;
    assert!(err && text.contains("等待开始"), "{text}");
    wait_until(&h.app, &run, "T3 and T4 after retry", |e| {
        subtask_event(e, "subtask.succeeded", "T3") && subtask_event(e, "subtask.succeeded", "T4")
    })
    .await;
    let reopened = events(&h.app, &run)
        .into_iter()
        .find(|e| e.kind.as_str() == "subtask.reopened" && e.subtask.as_deref() == Some("T3"))
        .unwrap();
    assert_eq!(reopened.data.as_ref().unwrap()["description"], "换个做法再做一次");
    assert_eq!(reopened.data.as_ref().unwrap()["accept"], json!(["换了做法"]));

    // A decision only the person can make: the answer reaches the lead through wait.
    let (text, err) = tool(&h.app, &run, "lead", "ask_user", json!({ "question": "部署到哪个环境？", "why": "需要用户的账号", "options": ["测试", "生产"], "recommend": "测试" })).await;
    assert!(!err, "{text}");
    let asked = events(&h.app, &run).into_iter().find(|e| e.kind.as_str() == "question.escalated").unwrap();
    let key = asked.data.as_ref().unwrap()["key"].as_str().unwrap().to_string();
    act(&h, &run, json!({ "type": "answer", "key": key, "subtask": "", "answer": "测试" }));
    let (board, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("[用户决定]") && board.contains("测试"), "{board}");

    finish_lead(&h);
    wait_until(&h.app, &run, "delivery", |e| has(e, "run.delivered")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A result handed in with a criterion unmet is taken, and the agent hears once that it may fix it
/// and hand in again in the same turn. One that does gets through; one that does not goes to the
/// lead, still within one attempt and without another round.
#[tokio::test(flavor = "multi_thread")]
async fn an_unmet_criterion_may_be_handed_in_once_more() {
    let h = harness(
        "fix",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["unmet", "ok"], "T2": ["unmet"] }),
    );
    let run = start(
        &h,
        json!([
            subtask("T1", "m1", json!({ "accept": ["做好 done 功能", "写清用法"] })),
            subtask("T2", "m2", json!({}))
        ]),
    )
    .await;
    wait_until(&h.app, &run, "T1 done and T2 failed", |e| {
        subtask_event(e, "subtask.succeeded", "T1") && subtask_event(e, "subtask.failed", "T2")
    })
    .await;
    let evs = events(&h.app, &run);
    let count = |kind: &str, t: &str| evs.iter().filter(|e| e.kind == kind && e.subtask.as_deref() == Some(t)).count();
    let submits = |t: &str| -> Vec<String> {
        evs.iter()
            .filter(|e| e.kind.as_str() == "tool.completed" && e.subtask.as_deref() == Some(t))
            .filter_map(|e| e.data.as_ref())
            .filter(|d| d["tool"] == "janus.submit")
            .map(|d| d["output"].as_str().unwrap_or("").to_string())
            .collect()
    };
    assert_eq!(count("attempt.started", "T1"), 1, "fixed in the same session, no new attempt");
    let t1 = submits("T1");
    assert!(
        t1.len() == 2 && t1[0].contains("已收下，但这些标准你写了没达到") && t1[0].contains("- 做好 done 功能"),
        "{t1:?}"
    );
    assert!(t1[1].starts_with("已收下。"), "the second hand-in is simply taken: {t1:?}");
    assert_eq!(count("verification.failed", "T1"), 0, "the result that counts met every criterion");
    assert_eq!(count("attempt.started", "T2"), 1);
    assert_eq!(submits("T2").len(), 1, "it did not hand in again");
    assert_eq!(count("verification.failed", "T2"), 1, "then the lead decides");
    let failed =
        evs.iter().find(|e| e.kind.as_str() == "subtask.failed" && e.subtask.as_deref() == Some("T2")).unwrap();
    assert_eq!(failed.data.as_ref().unwrap()["reason"], "verification");

    // The numbers per employee: T1 succeeded but not on first pass, T2 failed.
    finish_lead(&h);
    wait_until(&h.app, &run, "delivery", |e| has(e, "run.delivered")).await;
    let stats = h.app.library.employee_stats().unwrap();
    assert_eq!(stats["employees"]["m1"]["succeeded"], 1);
    assert_eq!(stats["employees"]["m1"]["firstPass"], 1, "its result passed the first check");
    assert_eq!(stats["employees"]["m2"]["failed"], 1);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A session in Janus shows what the coding agent itself shows: its thinking, its plan, its
/// slash commands, a tool while it runs and the diff it made, its usage and its mode; the
/// person can switch a control mid-session and point it at a file with `@path`.
#[tokio::test(flavor = "multi_thread")]
async fn sessions_show_what_the_agent_shows_and_take_its_controls() {
    let h = harness("acpview", &[("lead", false), ("m1", true)], json!({ "T1": ["rich"] }));
    std::fs::write(h.repo.join("pay.js"), "a\n").unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;
    act(&h, &run, json!({ "type": "takeOver", "subtask": "T1", "member": "" }));
    wait_until(&h.app, &run, "T1 waits for the person", |e| {
        e.iter().any(|e| {
            e.kind.as_str() == "member.status"
                && e.subtask.as_deref() == Some("T1")
                && e.data.as_ref().unwrap()["status"] == "waiting_for_input"
        })
    })
    .await;
    let evs = events(&h.app, &run);
    let one = |kind: &str| {
        evs.iter()
            .find(|e| e.kind == kind && e.subtask.as_deref() == Some("T1"))
            .unwrap_or_else(|| panic!("no {kind}"))
            .data
            .clone()
            .unwrap()
    };
    assert_eq!(one("member.thought")["text"], "先看看 pay.js 再改。");
    assert!(one("member.thought")["ms"].is_i64(), "how long it thought");
    let call = |id: &str| {
        evs.iter()
            .find(|e| e.kind == "tool.call" && e.data.as_ref().is_some_and(|d| d["callId"] == id))
            .and_then(|e| e.data.clone())
            .unwrap_or_else(|| panic!("no call {id}"))
    };
    let cmd = call("rich-2");
    assert_eq!((cmd["status"].as_str(), cmd["exit"].as_i64()), (Some("failed"), Some(2)), "{cmd}");
    assert_eq!((cmd["output"].as_str(), cmd["about"].as_str()), (Some("1 failing"), Some("跑一遍测试")));
    assert_eq!(call("rich-3")["mcp"], json!({ "server": "github", "tool": "get_issue", "via": "router" }));
    assert_eq!(one("member.plan")["entries"].as_array().unwrap().len(), 2);
    assert_eq!(one("session.commands")["commands"][1]["name"], "review");
    assert!(
        one("session.controls")["controls"].as_array().unwrap().iter().any(|c| c["id"] == "mode"),
        "{}",
        one("session.controls")
    );
    let started = one("tool.started");
    assert_eq!((&started["callId"], &started["live"]), (&json!("rich-1"), &json!(true)));
    let call = evs
        .iter()
        .find(|e| e.kind.as_str() == "tool.call" && e.data.as_ref().unwrap()["callId"] == "rich-1")
        .expect("the finished call replaces the running one");
    assert_eq!(call.data.as_ref().unwrap()["diffs"][0]["new"], "a\nsdk()\n");
    let usage: Vec<Value> =
        evs.iter().filter(|e| e.kind.as_str() == "session.usage").map(|e| e.data.clone().unwrap()).collect();
    assert!(usage.iter().any(|u| u["used"] == 52000) && usage.iter().any(|u| u["totalTokens"] == 1500), "{usage:?}");
    // It reported the mode Janus set twice before switching: only the switch is recorded.
    let reported: Vec<&Value> = evs
        .iter()
        .filter(|e| e.kind == "session.control" && e.subtask.as_deref() == Some("T1"))
        .map(|e| &e.data.as_ref().unwrap()["value"])
        .collect();
    assert_eq!(reported, [&json!("agent")], "the agent switched its own mode, once");

    // The person switches the mode and points the agent at a file.
    act(
        &h,
        &run,
        json!({ "type": "control", "subtask": "T1", "member": "", "id": "mode", "value": "full", "via": "config" }),
    );
    for _ in 0..50 {
        if h.calls().contains("set mode \"full\"") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(h.calls().contains("set mode \"full\""));
    wait_until(&h.app, &run, "control recorded", |e| {
        e.iter().any(|e| e.kind.as_str() == "session.control" && e.data.as_ref().unwrap()["by"] == "user")
    })
    .await;
    // An empty control, or an empty value, is refused.
    for bad in [json!({ "id": "", "value": "x" }), json!({ "id": "mode", "value": " " })] {
        let mut a = json!({ "type": "control", "subtask": "T1", "member": "" });
        a["id"] = bad["id"].clone();
        a["value"] = bad["value"].clone();
        assert!(h.app.runs.action(&h.app.runs.run(&run).unwrap(), &action_of(a.clone())).is_err(), "{a}");
    }
    act(&h, &run, json!({ "type": "message", "subtask": "T1", "member": "", "text": "看看 @pay.js 还有 @nope.js" }));
    for _ in 0..50 {
        if h.calls().contains("links pay.js") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let log = h.calls();
    assert!(log.contains("links pay.js\n"), "only the file that exists is linked: {log}");
    act(&h, &run, json!({ "type": "finish", "subtask": "T1", "member": "" }));
    wait_until(&h.app, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_until(&h.app, &run, "delivery", |e| has(e, "run.delivered")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A subtask that uses up its attempts fails without stopping the run (the lead reads it on the
/// board); its dependent is blocked, and both carry on after the person retries it.
#[tokio::test(flavor = "multi_thread")]
async fn retry_revives_a_failed_subtask_and_its_dependent() {
    let h = harness("retry", &[("lead", false), ("m1", false)], json!({ "T1": ["fail", "work-fail", "ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m1", json!({ "deps": ["T1"] }))])).await;
    wait_until(&h.app, &run, "blocked", |e| has(e, "subtask.blocked")).await;
    let evs = events(&h.app, &run);
    assert_eq!(
        evs.iter().filter(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T1")).count(),
        2,
        "two attempts per subtask"
    );
    assert!(has(&evs, "subtask.failed"), "the subtask failed, and the run keeps going");
    let (board, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("[失败] T1") && board.contains("[无法开始] T2"), "{board}");
    let (text, err) = tool(&h.app, &run, "lead", "retry", json!({ "subtask": "T1", "session": "new" })).await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "T2", |e| {
        e.iter().any(|e| e.kind.as_str() == "subtask.succeeded" && e.subtask.as_deref() == Some("T2"))
    })
    .await;
    finish_lead(&h);
    wait_until(&h.app, &run, "delivery", |e| has(e, "run.delivered")).await;
    assert_eq!(status(&h.app, &run), "delivered");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Pausing keeps the run running (it only stops new subtasks), and resuming starts them.
#[tokio::test(flavor = "multi_thread")]
async fn pause_keeps_running_status() {
    let h = harness("pause", &[("lead", false), ("m1", false)], json!({}));
    let run =
        h.app.runs.create_run(NewRun { goal: "测试".into(), team: "ws".into(), ..Default::default() }).await.unwrap();
    for _ in 0..100 {
        if h.app.runs.run(&run).is_some_and(|r| !r.hub.st.lock().unwrap().mcp_token.is_empty()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    act(&h, &run, json!({ "type": "pause" }));
    let (text, err) =
        tool(&h.app, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("T1", "m1", json!({}))] })).await;
    assert!(!err, "{text}");
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(status(&h.app, &run), "running");
    assert!(!has(&events(&h.app, &run), "attempt.started"), "paused: nothing starts");
    act(&h, &run, json!({ "type": "resume" }));
    wait_until(&h.app, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    finish_lead(&h);
    wait_until(&h.app, &run, "delivery", |e| has(e, "run.delivered")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The run's own state follows the board: a lead that finishes while work is paused does not
/// deliver without it; acceptance only follows delivery; a subtask with two failed dependencies
/// stays blocked until both are settled; what never ran is listed as a risk.
#[tokio::test(flavor = "multi_thread")]
async fn run_state_follows_the_board() {
    let h = harness(
        "runstate",
        &[("lead", false), ("m1", false), ("m2", false), ("m3", false)],
        json!({ "A": ["fail", "work-fail"], "B": ["fail", "work-fail"] }),
    );
    let run = start(
        &h,
        json!([
            subtask("A", "m1", json!({})),
            subtask("B", "m2", json!({})),
            subtask("C", "m3", json!({ "deps": ["A", "B"] }))
        ]),
    )
    .await;
    wait_until(&h.app, &run, "A and B failed", |e| {
        subtask_event(e, "subtask.failed", "A") && subtask_event(e, "subtask.failed", "B")
    })
    .await;
    wait_until(&h.app, &run, "C blocked", |e| subtask_event(e, "subtask.blocked", "C")).await;
    let r = h.app.runs.run(&run).unwrap();
    assert!(h.app.runs.action(&r, &action_of(json!({ "type": "accept" }))).is_err(), "nothing delivered yet");

    // A is accepted; C still waits on B and says so.
    let blocked_on = |dep: &str| {
        events(&h.app, &run).iter().any(|e| {
            e.kind.as_str() == "subtask.blocked"
                && e.subtask.as_deref() == Some("C")
                && e.data.as_ref().is_some_and(|d| d["dependency"] == dep)
        })
    };
    let first = if blocked_on("A") { "A" } else { "B" };
    let other = if first == "A" { "B" } else { "A" };
    std::fs::write(h.dir.join("fake/script.json"), json!({}).to_string()).unwrap();
    let (text, err) = tool(&h.app, &run, "lead", "retry", json!({ "subtask": first, "session": "new" })).await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "C blocked on the other one", |_| blocked_on(other)).await;
    assert!(!subtask_event(&events(&h.app, &run), "attempt.started", "C"));

    // The lead gives up on the other one and C, and adds D.
    let (_, err) = tool(&h.app, &run, "lead", "cancel", json!({ "subtasks": [other, "C"] })).await;
    assert!(!err);
    let (_, err) =
        tool(&h.app, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("D", "m1", json!({}))] })).await;
    assert!(!err);

    // Paused with work still to run: the lead finishing does not deliver it away.
    act(&h, &run, json!({ "type": "pause" }));
    let (_, err) =
        tool(&h.app, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("E", "m2", json!({}))] })).await;
    assert!(!err);
    finish_lead(&h);
    tokio::time::sleep(Duration::from_secs(3)).await;
    let evs = events(&h.app, &run);
    assert!(
        !has(&evs, "run.delivered") && !subtask_event(&evs, "attempt.started", "E"),
        "paused work is not delivered away"
    );
    act(&h, &run, json!({ "type": "resume" }));
    wait_delivered(&h.app, &run).await;
    assert!(subtask_event(&events(&h.app, &run), "subtask.succeeded", "E"));
    let delivered = events(&h.app, &run).into_iter().find(|e| e.kind.as_str() == "run.delivered").unwrap();
    let risks = delivered.data.unwrap()["risks"].to_string();
    assert!(risks.contains(&format!("{other}：被负责人取消")), "{risks}");

    // After acceptance nothing reopens the run.
    act(&h, &run, json!({ "type": "accept" }));
    assert_eq!(status(&h.app, &run), "accepted");
    let r = h.app.runs.run(&run).unwrap();
    assert!(h.app.runs.action(&r, &action_of(json!({ "type": "pause" }))).is_err());
    assert!(h.app.runs.action(&r, &action_of(json!({ "type": "cancel" }))).is_err());
    assert_eq!(status(&h.app, &run), "accepted");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// After a restart the board comes back with the same statuses (failed, blocked), and a retry
/// still revives both.
#[tokio::test(flavor = "multi_thread")]
async fn restart_restores_failed_and_blocked() {
    let h = harness("restart", &[("lead", false), ("m1", false)], json!({ "T1": ["fail", "work-fail", "ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m1", json!({ "deps": ["T1"] }))])).await;
    wait_until(&h.app, &run, "blocked", |e| has(e, "subtask.blocked")).await;
    // Reported usage survives the restart.
    let old = h.app.runs.run(&run).unwrap();
    h.app.sessions.emit(
        &old,
        ev(EventKind::SessionUsage, Actor::Member("m1".into()), "用量")
            .subtask("T1")
            .attempt(1)
            .data(json!({ "totalTokens": 2_000 })),
    );
    stop(&h.app).await;
    let app2 = served_app(&h.dir, |_| {});
    app2.runs.recover().unwrap();
    assert_eq!(status(&app2, &run), "interrupted");
    let r = app2.runs.resume_run(&run).await.unwrap();
    let evs = events(&app2, &run);
    let recovered = evs.iter().rev().find(|e| e.kind.as_str() == "run.recovered").unwrap();
    let subtasks = recovered.data.as_ref().unwrap()["subtasks"].clone();
    assert_eq!(subtasks[0]["status"], "failed", "{subtasks}");
    assert_eq!(subtasks[1]["status"], "blocked", "{subtasks}");
    while r.hub.st.lock().unwrap().mcp_token.is_empty() {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let (text, err) = tool(&app2, &run, "lead", "retry", json!({ "subtask": "T1", "session": "new" })).await;
    assert!(!err, "{text}");
    wait_until(&app2, &run, "T2", |e| {
        e.iter().any(|e| e.kind.as_str() == "subtask.succeeded" && e.subtask.as_deref() == Some("T2"))
    })
    .await;
    finish_lead(&h);
    wait_until(&app2, &run, "delivery", |e| has(e, "run.delivered")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}
