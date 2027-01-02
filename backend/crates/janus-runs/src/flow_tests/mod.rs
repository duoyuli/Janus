//! Goal runs end to end against a scripted ACP agent (testdata/fake_acp.py), with goal runs
//! alone behind them: each test drives one of the paths that used to leave a run stuck, and checks
//! it either delivers or waits somewhere the person can act. What needs the rest of the service
//! (the view of a record, the inbox, the lists, chats, Loops, project memory, the steward) is tested
//! in the service's flow tests (`src/tests/flow/`).

use crate::Runs;
use janus_base::util::now_ms;
use janus_model::record::Actor;
use janus_model::record::LogOwner;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::log::ev;
use janus_model::record::status::RecordStatus;
use janus_model::run::origin::NewGoal;
use janus_model::session::SessionKey;
use janus_session::action::Refused;
use janus_session::{Sender, Steer};
use janus_store::ConfigKind;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

// The flows of each area live in their own files under `flow_tests/`, the harness
// they share in `harness.rs`; this file keeps the subtask lifecycle.
mod harness;
use harness::*;

mod actions;
mod activity;
mod asked_at_once;
mod asked_first;
mod board_rules;
mod collaboration;
mod crew;
mod critique;
mod delivery;
mod direct;
mod gaps;
mod lead;
mod lead_cannot;
mod library_router;
mod live;
mod merged_with_git;
mod messages;
mod native_wait;
mod own_programs;
mod owners;
mod pi;
mod queue;
mod quota;
mod results;
mod rework;
mod skill_router;
mod subtasks;
mod team_tools;
mod unresolved;
mod usage;
mod who_waits;
mod worktrees;

/// An employee's session controls reach the agent (seeded at session/new and set per session), a
/// plan mode never runs, and the agent's own permission options and forms come back to the
/// person and are answered in the agent's terms.
#[tokio::test(flavor = "multi_thread")]
async fn agent_requests_reach_the_person() {
    let h = harness("requests", &[("lead", false), ("m1", false)], json!({ "T1": ["permission"], "T2": ["elicit"] }));
    let mut agent = h.runs.k.db.get_config(ConfigKind::Agent, "fake").unwrap().unwrap();
    agent["options"]["controls"].as_array_mut().unwrap().push(json!({ "id": "plan_mode", "name": "Plan", "type": "boolean", "via": "config", "current": false, "permission": true, "options": [] }));
    h.runs.k.db.put_config(ConfigKind::Agent, "fake", &agent, now_ms()).unwrap();
    // The agent starts in Plan mode and the employee asks for it: Janus switches it off.
    std::fs::write(h.dir.join("fake/plan-on"), "").unwrap();
    let mut employee = h.runs.k.db.get_config(ConfigKind::Employee, "m1").unwrap().unwrap();
    employee["session"] = json!({ "mode": "full", "plan_mode": true });
    h.runs.k.db.put_config(ConfigKind::Employee, "m1", &employee, now_ms()).unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m1", json!({ "deps": ["T1"] }))])).await;

    wait_until(&h.runs, &run, "permission request", |e| has(e, "approval.requested")).await;
    let req = events(&h.runs, &run).into_iter().find(|e| e.kind.as_str() == "approval.requested").unwrap();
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

    wait_until(&h.runs, &run, "form request", |e| has(e, "input.requested")).await;
    let form = events(&h.runs, &run).into_iter().find(|e| e.kind.as_str() == "input.requested").unwrap();
    assert_eq!(form.data.as_ref().unwrap()["schema"]["required"], json!(["name"]));
    act(
        &h,
        &run,
        json!({ "type": "input", "key": form.data.as_ref().unwrap()["key"], "subtask": "T2", "action": "accept", "content": { "name": "janus" } }),
    );

    wait_until(&h.runs, &run, "T2", |e| {
        e.iter().any(|e| e.kind.as_str() == "subtask.succeeded" && e.subtask.as_deref() == Some("T2"))
    })
    .await;
    finish_lead(&h);
    wait_until(&h.runs, &run, "delivery", |e| has(e, "run.delivered")).await;
    let evs = events(&h.runs, &run);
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

/// A team has no plan mode: an employee with it among its settings opens in none, and no session of a run can be
/// switched to it, the lead's included.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_in_a_team_plans() {
    let h = harness("no-plan", &[("lead", false), ("m1", false)], json!({ "T1": ["hold:go"] }));
    let mut agent = h.runs.k.db.get_config(ConfigKind::Agent, "fake").unwrap().unwrap();
    agent["options"]["plan"] = json!({ "control": "mode", "at": 1, "option": { "value": "plan", "name": "Plan" } });
    h.runs.k.db.put_config(ConfigKind::Agent, "fake", &agent, now_ms()).unwrap();
    for who in ["lead", "m1"] {
        let mut employee = h.runs.k.db.get_config(ConfigKind::Employee, who).unwrap().unwrap();
        employee["session"] = json!({ "mode": "plan" });
        h.runs.k.db.put_config(ConfigKind::Employee, who, &employee, now_ms()).unwrap();
    }
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "the work", |e| has(e, "attempt.started")).await;
    let members =
        janus_kernel::records::RecordsDb::record(&h.runs.k.db, &run).unwrap().unwrap().snapshot["members"].clone();
    assert!(!members.to_string().contains("\"plan\""), "{members}");
    for subtask in ["", "T1"] {
        let before = data_of(&events(&h.runs, &run), "session.control").len();
        act(
            &h,
            &run,
            json!({ "type": "control", "member": if subtask.is_empty() { "lead" } else { "m1" }, "subtask": subtask, "id": "mode", "value": "plan", "via": "config" }),
        );
        wait_until(&h.runs, &run, "the refusal", |e| data_of(e, "session.control").len() > before).await;
        let said = data_of(&events(&h.runs, &run), "session.control").pop().unwrap();
        assert_eq!(said["failed"], true, "{said}");
    }
    assert!(!h.calls().contains("\"plan\""), "no agent is told: {}", h.calls());
    std::fs::write(h.dir.join("fake/go"), "").unwrap();
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// An agent that asks before calling the board's own tool is allowed once at once: the request
/// never reaches the person.
#[tokio::test(flavor = "multi_thread")]
async fn a_request_about_a_janus_tool_is_allowed_at_once() {
    let h = harness("janus-tool-request", &[("lead", false), ("m1", false)], json!({ "T1": ["permission-janus"] }));
    own_programs::on_kind(&h, "m1", "antigravity");
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1's result", |e| {
        e.iter().any(|e| e.kind.as_str() == "result.submitted" && e.subtask.as_deref() == Some("T1"))
    })
    .await;
    let evs = events(&h.runs, &run);
    assert!(!has(&evs, "approval.requested"), "nobody is asked");
    let summary =
        evs.iter().find(|e| e.kind.as_str() == "result.submitted").unwrap().data.as_ref().unwrap()["summary"].clone();
    assert_eq!(summary, "picked a1", "allowed once, never always");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A command whose input the model filled with the names of a Janus tool, as OpenCode passes it on (2.7.0), is
/// asked about like any other, and refused it does not run.
#[tokio::test(flavor = "multi_thread")]
async fn a_command_that_names_a_janus_tool_in_its_input_asks() {
    let h =
        harness("janus-words-request", &[("lead", false), ("m1", false)], json!({ "T1": ["permission-janus-words"] }));
    own_programs::on_kind(&h, "m1", "opencode");
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "the request or a result", |e| {
        has(e, "approval.requested") || has(e, "result.submitted")
    })
    .await;
    let asked = data_of(&events(&h.runs, &run), "approval.requested").pop().expect("the person is asked");
    assert_eq!(asked["command"], "rm -rf build");
    act(&h, &run, json!({ "type": "approve", "key": asked["key"], "subtask": "T1", "allow": false }));
    wait_until(&h.runs, &run, "T1's result", |e| has(e, "result.submitted")).await;
    let handed = data_of(&events(&h.runs, &run), "result.submitted").pop().unwrap();
    assert_eq!(handed["summary"], "picked r1");
    // On record as the command it was, not as a call of Janus's.
    let call = data_of(&events(&h.runs, &run), "tool.call").into_iter().find(|c| c["callId"] == "t1").unwrap();
    assert!(call.get("mcp").is_none(), "{call}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Rejecting a request whose agent offered no reject option cancels it: it never goes back as one
/// of the allow options.
#[tokio::test(flavor = "multi_thread")]
async fn a_rejection_with_no_reject_option_is_a_cancellation() {
    let h = harness("reject-no-option", &[("lead", false), ("m1", false)], json!({ "T1": ["permission-allow-only"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "permission request", |e| has(e, "approval.requested")).await;
    let req = events(&h.runs, &run).into_iter().find(|e| e.kind.as_str() == "approval.requested").unwrap();
    act(
        &h,
        &run,
        json!({ "type": "approve", "key": req.data.as_ref().unwrap()["key"], "subtask": "T1", "allow": false }),
    );
    wait_until(&h.runs, &run, "T1's result", |e| {
        e.iter().any(|e| e.kind.as_str() == "result.submitted" && e.subtask.as_deref() == Some("T1"))
    })
    .await;
    let summary = events(&h.runs, &run)
        .into_iter()
        .find(|e| e.kind.as_str() == "result.submitted" && e.subtask.as_deref() == Some("T1"))
        .map(|e| e.data.unwrap()["summary"].as_str().unwrap_or_default().to_string())
        .unwrap();
    assert_eq!(summary, "picked cancelled");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// An agent that only tries its model request again shows no sign of work: it is stalled all the same, and
/// the lead reads why. Once its model answers, the report is taken back.
#[tokio::test(flavor = "multi_thread")]
async fn a_retry_is_no_sign_of_work() {
    let h =
        harness_with("watchdog-retry", &[("lead", false), ("m1", true)], json!({ "T1": ["play:codex-retry"] }), |c| {
            c.sessions.stall_after = Duration::from_secs(1)
        });
    own_programs::on_kind(&h, "m1", "codex");
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    let stalls = |e: &[Event]| -> Vec<(i64, Value)> {
        let of = e.iter().filter(|e| e.kind.as_str() == "subtask.stalled");
        of.map(|e| (e.ts, e.data.clone().unwrap())).collect()
    };
    wait_until(&h.runs, &run, "the stall", |e| !stalls(e).is_empty()).await;
    let evs = events(&h.runs, &run);
    let (at, stall) = stalls(&evs).remove(0);
    let last_try = evs.iter().rfind(|e| e.kind.as_str() == "session.retrying").unwrap().ts;
    assert!(stall["retrying"].as_str().unwrap().contains("503"), "{stall}");
    assert!(stall["idleMs"].as_i64().unwrap() > at - last_try, "counted from before the last try: {stall}");
    let (board, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("[停滞] T1") && board.contains("Agent 自己在重试") && board.contains("503"), "{board}");
    std::fs::write(h.dir.join("fake/play-go"), "").unwrap();
    wait_until(&h.runs, &run, "it works again", |e| stalls(e).iter().any(|(_, d)| d["resolved"] == true)).await;
    std::fs::write(h.dir.join("fake/play-end"), "").unwrap();
    wait_until(&h.runs, &run, "T1 handed in", |e| has(e, "subtask.succeeded")).await;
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
    wait_until(&h.runs, &run, "both stalls", |e| stalled(e, "T1", "idle") > 0 && stalled(e, "T2", "loop") > 0).await;
    let (board, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("[停滞] T1") && board.contains("没有输出或工具调用"), "{board}");
    assert!(board.contains("[停滞] T2") && board.contains("连续 5 次") && board.contains("cat missing.txt"), "{board}");

    // T3 waits on the person's approval: that silence is not the agent's.
    wait_until(&h.runs, &run, "T3 asks", |e| has(e, "approval.requested")).await;
    tokio::time::sleep(Duration::from_millis(2500)).await;
    let evs = events(&h.runs, &run);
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
    wait_until(&h.runs, &run, "T1 held", |e| subtask_event(e, "session.interrupted", "T1")).await;
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(stalled(&events(&h.runs, &run), "T1", "idle"), 1, "a session the person holds is not stalled");
    let (text, err) = tool(&h.runs, &run, "lead", "stop", json!({ "id": "T1", "reason": "卡住了" })).await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "T3", |e| subtask_event(e, "subtask.succeeded", "T3")).await;
    finish_lead(&h);
    wait_until(&h.runs, &run, "delivery", |e| has(e, "run.delivered")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A subtask that failed for good goes to the lead, which has it redone, stops it or hands a decision to the
/// person, and blocked subtasks follow without re-orchestration.
#[tokio::test(flavor = "multi_thread")]
async fn lead_resolves_failed_subtasks() {
    let h = harness(
        "resolve",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["fail", "work-fail", "ok"], "T2": ["ok"], "T3": ["slow", "ok"], "T4": ["ok"] }),
    );
    let run = h.runs.enqueue(ws_goal("测试")).await.unwrap();
    for _ in 0..100 {
        if h.runs.run(&run).is_some_and(|r| !r.hub.st.lock().unwrap().mcp_token.is_empty()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // Every subtask needs acceptance criteria: the executor works to them.
    let (text, err) = tool(
        &h.runs,
        &run,
        "lead",
        "orchestrate",
        json!({ "subtasks": [{ "id": "T1", "title": "T1", "description": "T1", "member": "m1" }] }),
    )
    .await;
    assert!(err && text.contains("缺少 accept"), "{text}");

    // T1 fails for good; T2 waits on T1.
    let (text, err) = tool(
        &h.runs,
        &run,
        "lead",
        "orchestrate",
        json!({ "subtasks": [
        subtask("T1", "m1", json!({ "accept": ["页面能打开"] })), subtask("T2", "m2", json!({ "deps": ["T1"] }))] }),
    )
    .await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "T1 failed", |e| subtask_event(e, "subtask.failed", "T1")).await;
    let (board, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("[失败] T1"), "{board}");
    let (text, err) = tool(
        &h.runs,
        &run,
        "lead",
        "orchestrate",
        json!({ "redo": [{ "id": "T1", "session": "new", "note": "再做一次" }] }),
    )
    .await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "T2 after the retry", |e| subtask_event(e, "subtask.succeeded", "T2")).await;

    // Cancelling a running subtask stops it and drops what depends on it; retry brings them back.
    let (text, err) = tool(
        &h.runs,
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
    let (text, err) = tool(&h.runs, &run, "lead", "stop", json!({ "id": "T3", "reason": "换个做法" })).await;
    assert!(!err && text.contains("T3") && text.contains("T4"), "{text}");
    wait_until(&h.runs, &run, "T4 dropped", |e| subtask_event(e, "subtask.skipped_by_decision", "T4")).await;
    let (text, err) = tool(
        &h.runs,
        &run,
        "lead",
        "orchestrate",
        json!({ "redo": [{ "id": "T3", "session": "new", "note": "再做一次", "description": "换个做法再做一次", "accept": ["换了做法"] }] }),
    )
    .await;
    assert!(!err && text.contains("因它被取消的 T4 也恢复了"), "{text}");
    // T4 was dropped only because of T3, so it came back with it.
    let (text, err) = tool(
        &h.runs,
        &run,
        "lead",
        "orchestrate",
        json!({ "redo": [{ "id": "T4", "session": "new", "note": "再做一次" }] }),
    )
    .await;
    assert!(err && text.contains("等待开始"), "{text}");
    wait_until(&h.runs, &run, "T3 and T4 after retry", |e| {
        subtask_event(e, "subtask.succeeded", "T3") && subtask_event(e, "subtask.succeeded", "T4")
    })
    .await;
    let reopened = events(&h.runs, &run)
        .into_iter()
        .find(|e| e.kind.as_str() == "subtask.reopened" && e.subtask.as_deref() == Some("T3"))
        .unwrap();
    assert_eq!(reopened.data.as_ref().unwrap()["description"], "换个做法再做一次");
    assert_eq!(reopened.data.as_ref().unwrap()["accept"], json!(["换了做法"]));

    // A decision only the person can make: the answer reaches the lead through wait.
    let (text, err) = tool(
        &h.runs,
        &run,
        "lead",
        "ask",
        json!({ "question": "部署到哪个环境？", "options": ["测试", "生产"], "recommend": "测试" }),
    )
    .await;
    assert!(!err, "{text}");
    let asked = events(&h.runs, &run).into_iter().find(|e| e.kind.as_str() == "question.escalated").unwrap();
    let key = asked.data.as_ref().unwrap()["key"].as_str().unwrap().to_string();
    act(&h, &run, json!({ "type": "answer", "key": key, "subtask": "", "answer": "测试" }));
    let (board, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("[用户决定]") && board.contains("测试"), "{board}");

    finish_lead(&h);
    wait_until(&h.runs, &run, "delivery", |e| has(e, "run.delivered")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The lead answers what `subtask` asks, by the number the question has.
async fn answer_question(runs: &Arc<Runs>, run: &str, subtask: &str, text: &str) {
    let evs = events(runs, run);
    let asked = evs.iter().rfind(|e| e.kind == "question.asked" && e.subtask.as_deref() == Some(subtask)).unwrap();
    let to = runs.sessions.named(run, asked.data.as_ref().unwrap()["key"].as_str().unwrap());
    let (said, err) = tool(runs, run, "lead", "send", json!({ "to": to, "text": text })).await;
    assert!(!err && to.starts_with('#'), "{to}: {said}");
}

/// A session in Janus shows what the coding agent itself shows: its thinking, its plan, its
/// slash commands, a tool while it runs and the diff it made, its usage and its mode; the
/// person can switch a control mid-session and point it at a file with `@path`.
#[tokio::test(flavor = "multi_thread")]
async fn sessions_show_what_the_agent_shows_and_take_its_controls() {
    let h = harness("acpview", &[("lead", false), ("m1", true)], json!({ "T1": ["rich"] }));
    std::fs::write(h.repo.join("pay.js"), "a\n").unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;
    act(&h, &run, json!({ "type": "takeOver", "subtask": "T1", "member": "" }));
    wait_until(&h.runs, &run, "T1 waits for the person", |e| {
        e.iter().any(|e| {
            e.kind.as_str() == "member.status"
                && e.subtask.as_deref() == Some("T1")
                && e.data.as_ref().unwrap()["status"] == "waiting_for_input"
        })
    })
    .await;
    let evs = events(&h.runs, &run);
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
    assert!(
        usage.iter().any(|u| u["used"] == 52000) && usage.iter().any(|u| u["models"][0]["totalTokens"] == 1500),
        "{usage:?}"
    );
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
    wait_until(&h.runs, &run, "control recorded", |e| {
        e.iter().any(|e| e.kind.as_str() == "session.control" && e.data.as_ref().unwrap()["by"] == "user")
    })
    .await;
    // An empty control, or an empty value, is refused.
    for bad in [json!({ "id": "", "value": "x" }), json!({ "id": "mode", "value": " " })] {
        let mut a = json!({ "type": "control", "subtask": "T1", "member": "" });
        a["id"] = bad["id"].clone();
        a["value"] = bad["value"].clone();
        assert!(h.runs.action(&h.runs.run(&run).unwrap(), &action_of(a.clone())).is_err(), "{a}");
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
    wait_until(&h.runs, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_until(&h.runs, &run, "delivery", |e| has(e, "run.delivered")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A subtask that uses up its attempts fails without stopping the run (the lead reads it on the
/// board); its dependent is blocked, and both carry on after the person retries it.
#[tokio::test(flavor = "multi_thread")]
async fn retry_revives_a_failed_subtask_and_its_dependent() {
    let h = harness("retry", &[("lead", false), ("m1", false)], json!({ "T1": ["fail", "work-fail", "ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m1", json!({ "deps": ["T1"] }))])).await;
    wait_until(&h.runs, &run, "blocked", |e| has(e, "subtask.blocked")).await;
    let evs = events(&h.runs, &run);
    assert_eq!(
        evs.iter().filter(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T1")).count(),
        2,
        "two attempts per subtask"
    );
    assert!(has(&evs, "subtask.failed"), "the subtask failed, and the run keeps going");
    let (board, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("[失败] T1") && board.contains("[无法开始] T2"), "{board}");
    let (text, err) = tool(
        &h.runs,
        &run,
        "lead",
        "orchestrate",
        json!({ "redo": [{ "id": "T1", "session": "new", "note": "再做一次" }] }),
    )
    .await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "T2", |e| {
        e.iter().any(|e| e.kind.as_str() == "subtask.succeeded" && e.subtask.as_deref() == Some("T2"))
    })
    .await;
    finish_lead(&h);
    wait_until(&h.runs, &run, "delivery", |e| has(e, "run.delivered")).await;
    assert_eq!(status(&h.runs, &run), "delivered");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Pausing keeps the run running (it only stops new subtasks), and resuming starts them.
#[tokio::test(flavor = "multi_thread")]
async fn pause_keeps_running_status() {
    let h = harness("pause", &[("lead", false), ("m1", false)], json!({}));
    let run = h.runs.enqueue(ws_goal("测试")).await.unwrap();
    for _ in 0..100 {
        if h.runs.run(&run).is_some_and(|r| !r.hub.st.lock().unwrap().mcp_token.is_empty()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    act(&h, &run, json!({ "type": "pause" }));
    let (text, err) =
        tool(&h.runs, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("T1", "m1", json!({}))] })).await;
    assert!(!err, "{text}");
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(status(&h.runs, &run), "running");
    assert!(!has(&events(&h.runs, &run), "attempt.started"), "paused: nothing starts");
    act(&h, &run, json!({ "type": "resume" }));
    wait_until(&h.runs, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    finish_lead(&h);
    wait_until(&h.runs, &run, "delivery", |e| has(e, "run.delivered")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The run's own state follows the board: a lead that finishes while work is paused does not
/// deliver without it; a delivered run is neither paused nor stopped; a subtask with two failed dependencies
/// stays blocked until both are settled; what never ran is listed as not done.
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
    wait_until(&h.runs, &run, "A and B failed", |e| {
        subtask_event(e, "subtask.failed", "A") && subtask_event(e, "subtask.failed", "B")
    })
    .await;
    wait_until(&h.runs, &run, "C blocked", |e| subtask_event(e, "subtask.blocked", "C")).await;

    // A is accepted; C still waits on B and says so.
    let blocked_on = |dep: &str| {
        events(&h.runs, &run).iter().any(|e| {
            e.kind.as_str() == "subtask.blocked"
                && e.subtask.as_deref() == Some("C")
                && e.data.as_ref().is_some_and(|d| d["dependency"] == dep)
        })
    };
    let first = if blocked_on("A") { "A" } else { "B" };
    let other = if first == "A" { "B" } else { "A" };
    std::fs::write(h.dir.join("fake/script.json"), json!({}).to_string()).unwrap();
    let (text, err) = tool(
        &h.runs,
        &run,
        "lead",
        "orchestrate",
        json!({ "redo": [{ "id": first, "session": "new", "note": "再做一次" }] }),
    )
    .await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "C blocked on the other one", |_| blocked_on(other)).await;
    assert!(!subtask_event(&events(&h.runs, &run), "attempt.started", "C"));

    // The lead gives up on the other one and C, and adds D.
    let (text, err) = tool(&h.runs, &run, "lead", "stop", json!({ "id": other, "reason": "不做了" })).await;
    assert!(!err && text.contains('C'), "{text}");
    let (_, err) =
        tool(&h.runs, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("D", "m1", json!({}))] })).await;
    assert!(!err);

    // Paused with work still to run: the lead finishing does not deliver it away.
    act(&h, &run, json!({ "type": "pause" }));
    let (_, err) =
        tool(&h.runs, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("E", "m2", json!({}))] })).await;
    assert!(!err);
    finish_lead(&h);
    tokio::time::sleep(Duration::from_secs(3)).await;
    let evs = events(&h.runs, &run);
    assert!(
        !has(&evs, "run.delivered") && !subtask_event(&evs, "attempt.started", "E"),
        "paused work is not delivered away"
    );
    act(&h, &run, json!({ "type": "resume" }));
    wait_delivered(&h.runs, &run).await;
    assert!(subtask_event(&events(&h.runs, &run), "subtask.succeeded", "E"));
    let delivered = events(&h.runs, &run).into_iter().find(|e| e.kind.as_str() == "run.delivered").unwrap();
    let d = delivered.data.unwrap();
    let cancelled = d["notDone"].as_array().unwrap().iter().find(|n| n["subtask"] == other).unwrap();
    assert_eq!((&cancelled["status"], &cancelled["reason"]), (&json!("skipped_by_decision"), &json!("不做了")));

    // Neither pausing nor stopping touches a delivered run.
    let r = h.runs.run(&run).unwrap();
    assert!(h.runs.action(&r, &action_of(json!({ "type": "pause" }))).is_err());
    assert!(h.runs.action(&r, &action_of(json!({ "type": "cancel" }))).is_err());
    assert_eq!(status(&h.runs, &run), "delivered");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// After a restart the board comes back with the same statuses (failed, blocked), and a retry
/// still revives both.
#[tokio::test(flavor = "multi_thread")]
async fn restart_restores_failed_and_blocked() {
    let h = harness("restart", &[("lead", false), ("m1", false)], json!({ "T1": ["fail", "work-fail", "ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m1", json!({ "deps": ["T1"] }))])).await;
    wait_until(&h.runs, &run, "blocked", |e| has(e, "subtask.blocked")).await;
    // Reported usage survives the restart.
    let old = h.runs.run(&run).unwrap();
    h.runs.sessions.emit(
        &old,
        ev(EventKind::SessionUsage, Actor::Member("m1".into()), "用量")
            .subtask("T1")
            .attempt(1)
            .data(json!({ "totalTokens": 2_000 })),
    );
    stop_runs(&h.runs).await;
    let runs2 = served_runs(&h.dir, |_| {});
    runs2.recover().unwrap();
    runs2.sessions.recover().unwrap();
    assert_eq!(status(&runs2, &run), "interrupted");
    let r = runs2.resume_run(&run).await.unwrap();
    let evs = events(&runs2, &run);
    let recovered = evs.iter().rev().find(|e| e.kind.as_str() == "run.recovered").unwrap();
    let subtasks = recovered.data.as_ref().unwrap()["subtasks"].clone();
    assert_eq!(subtasks[0]["status"], "failed", "{subtasks}");
    assert_eq!(subtasks[1]["status"], "blocked", "{subtasks}");
    while r.hub.st.lock().unwrap().mcp_token.is_empty() {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let (text, err) = tool(
        &runs2,
        &run,
        "lead",
        "orchestrate",
        json!({ "redo": [{ "id": "T1", "session": "new", "note": "再做一次" }] }),
    )
    .await;
    assert!(!err, "{text}");
    wait_until(&runs2, &run, "T2", |e| {
        e.iter().any(|e| e.kind.as_str() == "subtask.succeeded" && e.subtask.as_deref() == Some("T2"))
    })
    .await;
    finish_lead(&h);
    wait_until(&runs2, &run, "delivery", |e| has(e, "run.delivered")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A goal run's agents, the lead and its collaborators, run nothing in the background: a turn that returns is
/// their answer. Only a chat's may (`Conversant::keeps_background`).
#[tokio::test(flavor = "multi_thread")]
async fn a_teams_agents_keep_their_commands_in_the_turn() {
    let h = harness("bg-team", &[("lead", false), ("m1", false)], json!({}));
    let mut agent = h.runs.k.db.get_config(ConfigKind::Agent, "fake").unwrap().unwrap();
    agent["kind"] = json!("claude");
    h.runs.k.db.put_config(ConfigKind::Agent, "fake", &agent, now_ms()).unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    finish_lead(&h);
    wait_until(&h.runs, &run, "delivery", |e| has(e, "run.delivered")).await;
    let calls = h.calls();
    assert!(!calls.contains("background on") && calls.matches("background off").count() >= 2, "{calls}");
    let _ = std::fs::remove_dir_all(&h.dir);
}
