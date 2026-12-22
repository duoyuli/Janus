//! The fold over a run's events, as the app's derivation tests had it: subtasks, agents, requests,
//! messages, deliveries; the board and the review are in the submodules. The event-log builders are
//! the view's test kit (`testkit`), which the inbox's tests use too.

use janus_kernel::testkit::TestRecords;
mod aside;
mod audit;
mod board;
mod card;
mod evidence;
mod feed;
mod inbox;
mod lines;
mod page;
mod resources;
mod review;
mod sessions;
mod timeline;
mod turns;

use super::*;
use janus_base::lang::Lang;
use janus_base::pill::Tone;
use janus_model::record::{RecordKind, SoloKind};
use janus_model::session::message::MsgView;
use serde_json::json;

use crate::testkit::*;
use janus_kernel::records::RecordsDb;
use janus_model::testkit::{E, Log, ev};

fn status(s: &RunState, subtask: &str) -> SubtaskShown {
    s.subtask(subtask).unwrap().status
}

fn msg<'a>(s: &'a RunState, id: &str) -> &'a MsgView {
    s.msgs.iter().find(|m| m.id == id).unwrap()
}

fn phase(s: &RunState, member: &str) -> MemberStatus {
    s.members[member].phase
}

#[test]
fn a_goal_run_tracks_its_subtasks_and_agents() {
    let mut log = goal_run();
    let s1 = log.state();
    assert_eq!(s1.run.status, Some(RecordStatus::Running));
    assert_eq!(s1.subtasks.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["T1", "T2"]);
    assert_eq!(status(&s1, "T1"), SubtaskShown::Running);
    assert!(s1.subtask("T1").unwrap().session.is_some());
    assert_eq!(status(&s1, "T2"), SubtaskShown::Pending);
    assert_eq!(phase(&s1, "researcher"), MemberStatus::Thinking);

    let checks = json!([{ "criterion": "列出调用方", "passed": true, "evidence": "calc.py:3" }]);
    log.add(
        ev("result.submitted")
            .actor("researcher")
            .subtask("T1")
            .attempt(1)
            .data(json!({ "summary": "三处调用", "evidence": ["calc.py:3"], "checks": checks })),
    );
    log.add(
        ev("subtask.succeeded")
            .subtask("T1")
            .attempt(1)
            .data(json!({ "summary": "三处调用", "evidence": ["calc.py:3"], "risks": [], "checks": checks })),
    );
    let s2 = log.state();
    let t1 = s2.subtask("T1").unwrap();
    assert_eq!(t1.status, SubtaskShown::Succeeded);
    assert_eq!(t1.checks[0]["passed"], true);
    assert!(t1.session.is_none());
    assert_eq!(t1.attempts.last().unwrap().status, AttemptShown::Succeeded);
    assert_eq!(phase(&s2, "researcher"), MemberStatus::Idle);
}

#[test]
fn requests_enter_and_leave_the_inbox() {
    let mut log = goal_run();
    log.add(ev("approval.requested").actor("researcher").subtask("T1").attempt(1).text("运行命令").data(json!({
        "key": "a-1", "command": "rm -rf build", "options": [{ "optionId": "ok", "name": "允许", "kind": "allow_once" }],
    })));
    log.add(ev("question.escalated").actor("lead").data(json!({
        "key": "q-lead-1", "question": "用哪个框架？", "options": ["A", "B"], "recommend": "A", "reason": "影响整体",
    })));
    let s = log.state();
    assert_eq!(s.inbox.iter().map(|r| r.key.as_str()).collect::<Vec<_>>(), ["a-1", "q-lead-1"]);
    assert_eq!(status(&s, "T1"), SubtaskShown::WaitingForApproval);
    assert!(s.inbox[1].subtask.is_none());
    assert_eq!(s.inbox[1].d["options"], json!(["A", "B"]));
    assert_eq!(phase(&s, "researcher"), MemberStatus::WaitingForApproval);

    log.add(ev("approval.granted").actor("user").to("researcher").subtask("T1").data(json!({ "key": "a-1" })));
    log.add(ev("question.answered").actor("user").to("lead").data(json!({ "key": "q-lead-1", "answer": "A" })));
    let s2 = log.state();
    assert!(s2.inbox.is_empty());
    assert_eq!(status(&s2, "T1"), SubtaskShown::Running);
    assert_eq!(s2.answers["a-1"], "granted");
}

#[test]
fn failures_stay_with_the_lead() {
    let mut log = goal_run();
    log.add(ev("verification.failed").subtask("T1").data(json!({ "failures": ["漏了验收标准"] })));
    log.add(ev("subtask.failed").subtask("T1").data(json!({ "error": "用完重试次数" })));
    let v = log.view();
    assert_eq!(status(&v.state, "T1"), SubtaskShown::Failed);
    // The lead deals with failures: the person is not asked.
    assert!(v.state.inbox.is_empty());
    let failed = v.board.pending.iter().find(|o| o.key == "failed:T1").unwrap();
    assert!(!failed.you);
    assert_eq!(failed.title, "T1 失败，等负责人决定");
    assert_eq!(failed.text, "用完重试次数");
}

#[test]
fn messages_are_tracked_until_delivered() {
    let mut log = goal_run();
    log.add(
        ev("user.message")
            .actor("user")
            .to("researcher")
            .subtask("T1")
            .data(json!({ "id": "m1", "text": "顺便看看测试" })),
    );
    assert_eq!(msg(&log.state(), "m1").delivery, Delivery::Pending);
    log.add(ev("message.routed").to("researcher").subtask("T1").data(json!({ "id": "m1", "delivery": "queued" })));
    let s = log.state();
    assert_eq!(msg(&s, "m1").delivery, Delivery::Queued);
    assert!(msg(&s, "m1").delivered_seq.is_none());
    log.add(ev("message.delivered").to("researcher").subtask("T1").data(json!({ "ids": ["m1"] })));
    assert_eq!(msg(&log.state(), "m1").delivered_seq, Some(log.events.len() as i64));
}

#[test]
fn a_delivery_is_accepted() {
    let mut log = goal_run();
    log.add(ev("run.delivered").data(json!({
        "summary": "完成", "sharedContextSuggestions": ["定价页在 docs/pricing.md"], "risks": [], "evidence": [], "deliverables": [],
    })));
    let s = log.state();
    assert_eq!(s.run.status, Some(RecordStatus::Delivered));
    assert_eq!(s.result().unwrap().d["sharedContextSuggestions"], json!(["定价页在 docs/pricing.md"]));
    log.add(ev("run.accepted").actor("user"));
    let s = log.state();
    assert_eq!(s.run.status, Some(RecordStatus::Accepted));
    assert!(s.result().unwrap().accepted.is_some());
}

/// A driver that had decided before the person cancelled may still write its run's end; the run
/// stays cancelled, as its stored status does.
#[test]
fn an_end_written_after_a_cancel_leaves_the_run_cancelled() {
    for late in ["run.failed", "run.delivered", "run.interrupted"] {
        let mut log = goal_run();
        log.add(ev("run.cancelled").actor("user"));
        log.add(ev(late).data(json!({ "error": "晚到" })));
        assert_eq!(log.state().run.status, Some(RecordStatus::Cancelled), "{late}");
    }
}

#[test]
fn a_reopened_subtask_drops_its_amendments() {
    let mut log = goal_run();
    log.add(ev("subtask.succeeded").subtask("T1").attempt(1).data(json!({ "summary": "x" })));
    log.add(ev("result.amended").actor("lead").subtask("T1").data(json!({ "text": "以修订为准" })));
    assert_eq!(log.state().subtask("T1").unwrap().amendments, ["以修订为准"]);
    log.add(ev("subtask.reopened").actor("lead").subtask("T1").data(json!({ "description": "再查一遍" })));
    let s = log.state();
    let t1 = s.subtask("T1").unwrap();
    assert!(t1.amendments.is_empty());
    assert_eq!(t1.description, "再查一遍");
    assert_eq!(t1.status, SubtaskShown::Pending);
}

/// A subtask shows what the scheduler decided: an attempt whose failure ends the subtask is not shown as
/// waiting to start again, a dependency no longer failing frees its dependant, and a cancel leaves
/// a subtask that already failed as it ended.
#[test]
fn a_subtask_shows_what_the_scheduler_decided() {
    let mut log = goal_run();
    log.add(ev("attempt.failed").subtask("T1").attempt(1).data(json!({ "error": "超时", "next": "retry" })));
    assert_eq!(status(&log.state(), "T1"), SubtaskShown::Ready);
    log.add(ev("attempt.started").to("researcher").subtask("T1").attempt(2).data(json!({ "session": "s2" })));
    log.add(ev("attempt.failed").subtask("T1").attempt(2).data(json!({ "error": "超时", "next": "failed" })));
    assert_eq!(status(&log.state(), "T1"), SubtaskShown::Running, "not shown as about to start again");
    log.add(ev("subtask.failed").subtask("T1").data(json!({ "error": "用完重试次数" })));
    log.add(ev("subtask.blocked").subtask("T2").data(json!({ "dependency": "T1", "kind": "hard" })));
    assert_eq!(status(&log.state(), "T2"), SubtaskShown::Blocked);

    log.add(ev("subtask.unblocked").subtask("T2"));
    assert_eq!(status(&log.state(), "T2"), SubtaskShown::Pending);

    log.add(ev("run.cancelled").actor("user"));
    let s = log.state();
    assert_eq!(status(&s, "T1"), SubtaskShown::Failed, "a failed subtask stays failed");
    assert_eq!(status(&s, "T2"), SubtaskShown::Cancelled);
}

/// An attempt records when it ends: when it fails, or when the run stops under it.
#[test]
fn attempts_record_when_they_end() {
    let mut log = goal_run();
    assert!(log.state().subtask("T1").unwrap().attempts.last().unwrap().end.is_none());
    log.add(ev("attempt.failed").subtask("T1").attempt(1).data(json!({ "error": "超时" })));
    assert_eq!(log.state().subtask("T1").unwrap().attempts.last().unwrap().end, Some(log.last_ts()));
    log.add(ev("attempt.started").to("researcher").subtask("T1").attempt(2).data(json!({ "session": "s2" })));
    log.add(ev("run.interrupted"));
    let s = log.state();
    let t1 = s.subtask("T1").unwrap();
    assert_eq!(t1.attempts.len(), 2);
    assert_eq!(t1.attempts.last().unwrap().end, Some(log.last_ts()));
}

/// The subtask page reads the checks, evidence and risks from the conclusion event too, so a replayed
/// or resumed run shows the same evidence; the independent verifier is kept apart.
#[test]
fn a_conclusion_keeps_methods_evidence_risks_and_its_verifier() {
    let mut log = goal_run();
    log.add(ev("orchestration.accepted").actor("lead").data(json!({ "subtasks": [
        { "id": "T1", "title": "调研", "member": "researcher", "deps": [], "accept": ["列出调用方"] },
        { "id": "T2", "title": "实现", "member": "implementer", "deps": ["T1"], "accept": ["测试通过", "有除零保护"] },
        { "id": "V1", "title": "验证", "member": "reviewer", "deps": ["T2"], "accept": ["复现行为"], "verifies": "T2" },
    ]})));
    log.add(ev("result.submitted").actor("implementer").subtask("T2").attempt(1).data(json!({
        "summary": "加了保护", "evidence": ["calc.py:12", "docs/calc.md"], "risks": ["没有覆盖负数"],
        "checks": [
            { "criterion": "测试通过", "passed": true, "method": "test", "evidence": "cargo test 通过" },
            { "criterion": "有除零保护", "passed": true, "method": "reasoning", "evidence": "调用方只有这一处" },
        ],
    })));
    log.add(ev("subtask.succeeded").subtask("T2").attempt(1).data(json!({
        "summary": "加了保护", "evidence": ["calc.py:12", "docs/calc.md"], "risks": ["没有覆盖负数"], "traceGaps": [],
        "checks": [{ "criterion": "测试通过", "passed": true, "method": "test", "evidence": "cargo test 通过" }],
    })));
    log.add(ev("subtask.succeeded").subtask("V1").attempt(1).data(json!({
        "summary": "复现了", "evidence": ["python3 calc.py"], "risks": [],
        "checks": [{ "criterion": "复现行为", "passed": true, "method": "command", "evidence": "python3 calc.py → 除零提示" }],
    })));
    let s = log.state();
    let t2 = s.subtask("T2").unwrap();
    assert_eq!(t2.checks.len(), 1, "the conclusion's checks are kept");
    assert_eq!(t2.checks[0]["method"], "test");
    assert_eq!(t2.risks, ["没有覆盖负数"], "the executor's risks stay with the subtask");
    assert_eq!(t2.evidence.len(), 2);
    let verifiers: Vec<&SubtaskView> = s.subtasks.iter().filter(|t| t.verifies == "T2").collect();
    assert_eq!(verifiers.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["V1"]);
    assert_eq!(verifiers[0].checks[0]["method"], "command");
    assert!(!s.subtasks.iter().any(|t| t.verifies == "T1"));
}

/// The lead sending a subtask back on a verification's findings puts it back to wait for the
/// scheduler; the verification it brings back loses its verdict.
#[test]
fn a_rework_clears_the_old_verdict() {
    let mut log = goal_run();
    log.add(ev("subtask.succeeded").subtask("T1").attempt(1).data(json!({ "summary": "初版" })));
    log.add(
        ev("subtask.succeeded")
            .subtask("T2")
            .attempt(1)
            .data(json!({ "summary": "空输入崩溃", "verdict": "rejected" })),
    );
    assert_eq!(log.state().subtask("T2").unwrap().verdict, Some(Verdict::Rejected));
    log.add(ev("subtask.reopened").actor("lead").subtask("T1").data(json!({
        "reason": "lead.retry", "session": "continue", "from": "T2", "note": "空输入按错误处理",
    })));
    log.add(ev("subtask.reopened").subtask("T2").data(json!({ "reason": "target.reworked", "target": "T1" })));
    let v = log.view();
    assert_eq!(status(&v.state, "T1"), SubtaskShown::Pending);
    assert!(v.state.subtask("T2").unwrap().verdict.is_none());
}

/// A run in its own worktree knows its repository and branch, and whether a delivery (or the
/// acceptance) merged its result.
#[test]
fn a_worktree_run_says_where_its_result_is() {
    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(json!({
        "goal": "g", "workdir": "/h/work/goals/r1", "git": true,
        "worktree": { "repo": "/code/app", "included": [".env"], "branch": "main" },
    })));
    let s = log.state();
    assert!(s.run.repo == "/code/app" && s.run.branch == "main" && !s.run.merged);
    log.add(ev("run.accepted").actor("user").data(json!({ "branch": "main", "commit": "abc", "repo": "/code/app" })));
    let s = log.state();
    assert!(s.run.merged && s.run.last_merge.is_none(), "an old acceptance names no result");
    // A delivery merged before the person accepted: the result is on the branch.
    let mut delivered = Log::default();
    delivered.add(ev("run.created").actor("user").data(json!({
        "goal": "g", "workdir": "/h/work/goals/r3", "git": true, "worktree": { "repo": "/code/app", "branch": "main" },
    })));
    delivered
        .add(ev("run.merged").data(json!({ "branch": "main", "commit": "def", "result": "def", "repo": "/code/app" })));
    let merged = delivered.view();
    assert!(merged.state.run.merged && merged.state.run.status != Some(RecordStatus::Accepted));
    let last = LastMerge { branch: "main".into(), result: "def".into() };
    assert_eq!(merged.state.run.last_merge, Some(last.clone()));
    // Accepting with nothing new keeps that commits were brought, and where the result is.
    delivered.add(ev("run.accepted").actor("user").data(json!({ "branch": "main", "commit": null, "result": "def" })));
    let s = delivered.state();
    assert!(s.run.merged && s.run.last_merge == Some(last));
    // Started on a detached HEAD; an acceptance with nothing new merges nothing.
    let mut detached = Log::default();
    detached.add(ev("run.created").actor("user").data(json!({
        "goal": "g", "workdir": "/h/work/goals/r2", "git": true, "worktree": { "repo": "/code/app", "branch": null },
    })));
    detached.add(ev("run.accepted").actor("user").data(json!({ "branch": null, "commit": null, "repo": "/code/app" })));
    let s = detached.state();
    assert!(s.run.branch.is_empty() && !s.run.merged);
}

/// One turn rule for every session: who holds it and whether its turn ended move together.
#[test]
fn a_sessions_turn_follows_its_events() {
    let after = |turn: SessionTurn, kind: &str, d: Value| {
        let e = ev(kind).actor("m1").data(d.clone()).0;
        turn.after(&e, &d)
    };
    let mut turn = SessionTurn::OPENED;
    turn = after(turn, "member.status", json!({ "status": "waiting_for_input" }));
    assert_eq!(turn, SessionTurn { person: false, idle: true });
    turn = after(turn, "session.taken_over", json!({}));
    assert!(turn.person && turn.idle, "taking over keeps the turn's state");
    turn = after(turn, "user.message", json!({ "delivery": "prompt" }));
    assert_eq!(turn, SessionTurn { person: true, idle: false });
    assert_eq!(after(turn, "session.interrupted", json!({ "finish": true })), turn, "finishing is not taking over");
    assert_eq!(after(turn, "session.handed_back", json!({})), SessionTurn::OPENED);
}

/// A queued run is only its goal until it starts.
#[test]
fn a_queued_run_shows_its_goal_until_it_starts() {
    let mut log = Log::default();
    log.add(
        ev("run.queued")
            .actor("user")
            .data(json!({ "goal": "修复导出乱码", "project": { "id": "w1", "name": "W" }, "images": [] })),
    );
    let q = log.state();
    assert_eq!(q.run.status, Some(RecordStatus::Queued));
    assert_eq!(q.run.goal, "修复导出乱码");
    log.add(ev("run.starting").text("有了名额，开始准备"));
    assert_eq!(log.state().run.status, Some(RecordStatus::Starting));
    log.add(ev("run.created").actor("user").data(json!({ "goal": "修复导出乱码", "workdir": "/tmp/x", "git": true })));
    assert_eq!(log.state().run.status, Some(RecordStatus::Running));
    let mut again = Log::default();
    again.add(ev("run.queued").actor("user").data(json!({ "goal": "g", "images": [] })));
    again.add(ev("run.starting"));
    again.add(ev("run.requeued"));
    assert_eq!(again.state().run.status, Some(RecordStatus::Queued));
}

/// A subtask may be called `lead`: its turn ending and the lead's are two inbox entries, and the lead
/// taking its session back leaves the subtask's entry in place (rule 10: owner as a field).
#[test]
fn a_subtask_named_lead_keeps_its_own_inbox_entry() {
    let mut log = Log::default();
    log.add(
        ev("run.created").actor("user").data(json!({ "mode": "goal", "goal": "g", "workdir": "/tmp/x", "git": true })),
    );
    log.add(ev("orchestration.accepted").actor("lead").data(json!({ "subtasks": [
        { "id": "lead", "title": "叫 lead 的子任务", "member": "m1", "deps": [], "accept": [] },
    ]})));
    log.add(ev("attempt.started").to("m1").subtask("lead").attempt(1).data(json!({ "session": "s1" })));
    log.add(ev("member.status").actor("m1").subtask("lead").data(json!({ "status": "waiting_for_input" })));
    log.add(ev("member.status").actor("lead").data(json!({ "status": "waiting_for_input" })));
    let refs = |s: &RunState| s.inbox.iter().map(|r| (r.subtask.clone(), r.member.clone())).collect::<Vec<_>>();
    assert_eq!(refs(&log.state()), [(Some("lead".to_string()), None), (None, Some("lead".to_string()))]);
    log.add(ev("session.handed_back").actor("user").to("lead"));
    assert_eq!(refs(&log.state()), [(Some("lead".to_string()), None)]);
}

/// A chat is known from its creation; its session's idle turn is its normal state, so it waits
/// on nobody.
pub(super) fn chat_opened() -> Log {
    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(json!({
        "kind": "chat", "workdir": "/Users/me/.janus/chats/r1", "git": false, "employee": { "id": "m1", "name": "研究员" },
    })));
    log.add(
        ev("user.message")
            .actor("user")
            .to("lead")
            .text("你好")
            .data(json!({ "id": "m1", "text": "你好", "delivery": "pending" })),
    );
    log.add(
        ev("member.status")
            .actor("lead")
            .text("开始对话")
            .data(json!({ "status": "thinking", "session": "s1", "mode": "chat" })),
    );
    log.add(ev("member.message").actor("lead").text("回复：你好").data(json!({ "text": "回复：你好" })));
    log.add(
        ev("member.status")
            .actor("lead")
            .text("这一轮已结束，等待你的消息")
            .data(json!({ "status": "waiting_for_input" })),
    );
    log
}

#[test]
fn a_chat_waiting_for_the_next_message_asks_nothing() {
    let v = chat_opened().view();
    assert_eq!(v.state.run.kind, RecordKind::Solo(SoloKind::Chat));
    assert_eq!(v.state.run.status, Some(RecordStatus::Running));
    assert!(v.state.inbox.is_empty());
    assert!(v.board.pending.is_empty());
}

/// A chat's session closing reads as interrupted; it opening again means it is going; a failure
/// keeps its error.
#[test]
fn a_chat_reopens_and_keeps_its_failure() {
    let mut log = chat_opened();
    log.add(ev("run.interrupted").text("编排器重启"));
    assert_eq!(log.state().run.status, Some(RecordStatus::Interrupted));
    log.add(
        ev("member.status")
            .actor("lead")
            .text("恢复了之前的会话")
            .data(json!({ "status": "thinking", "session": "s1", "mode": "chat" })),
    );
    assert_eq!(log.state().run.status, Some(RecordStatus::Running));
    log.add(ev("run.failed").text("对话的会话结束了").data(json!({ "error": "Agent 进程已退出" })));
    let s = log.state();
    assert_eq!(s.run.status, Some(RecordStatus::Failed));
    assert_eq!(s.run.error, "Agent 进程已退出");
    let mut new = Log::default();
    new.add(ev("run.created").actor("user").data(json!({ "kind": "chat", "workdir": "/c", "git": false })));
    assert_eq!(new.state().run.status, Some(RecordStatus::Running), "run.created starts it, like any run");
}

/// Work written to the board after a delivery makes the run running again; the next delivery makes
/// it delivered again.
#[test]
fn new_work_after_a_delivery_runs_again() {
    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(json!({ "goal": "目标", "workdir": "/tmp/x" })));
    log.add(ev("run.delivered").data(json!({ "summary": "第一次" })));
    assert_eq!(log.state().run.status, Some(RecordStatus::Delivered));
    log.add(ev("orchestration.accepted").actor("lead").data(json!({ "subtasks": [
        { "id": "T9", "title": "追加", "member": "m1", "deps": [], "accept": ["做完"] },
    ]})));
    assert_eq!(log.state().run.status, Some(RecordStatus::Running));
    log.add(ev("run.delivered").data(json!({ "summary": "第二次" })));
    assert_eq!(log.state().run.status, Some(RecordStatus::Delivered));
}

/// Each piece of a delivery's evidence comes with its subtask apart from its text; a piece that names
/// no subtask stays whole.
/// Rework that revises the criteria shows the new ones, and a run resumed after a restart is no
/// longer paused; replaying to before the rework still shows the old criteria.
#[test]
fn rework_and_resume_show_what_the_server_does() {
    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(json!({ "goal": "目标", "workdir": "/tmp/x" })));
    log.add(ev("orchestration.accepted").actor("lead").data(json!({ "subtasks": [
        { "id": "T1", "title": "t", "member": "m1", "deps": [], "accept": ["A"] },
    ]})));
    log.add(ev("run.paused").actor("user"));
    let before = log.state();
    assert!(before.subtask("T1").unwrap().accept == ["A"] && before.run.paused);
    log.add(
        ev("subtask.reopened")
            .actor("lead")
            .subtask("T1")
            .data(json!({ "reason": "lead.retry", "session": "new", "accept": ["B", "C"] })),
    );
    log.add(ev("run.interrupted"));
    log.add(ev("run.recovered").actor("user").data(json!({ "status": "running", "subtasks": [] })));
    let after = log.state();
    assert_eq!(after.subtask("T1").unwrap().accept, ["B", "C"]);
    assert!(!after.run.paused);
    assert_eq!(fold(&log.events[..3]).state.subtask("T1").unwrap().accept, ["A"]);
}

/// A Loop sleeping between wakes asks nothing of the person; its question outlives its session,
/// a restart included, and its session opening again means it is going.
#[test]
fn a_sleeping_loop_asks_nothing_and_its_question_outlives_its_session() {
    let mut log = Log::default();
    log.add(
        ev("run.created")
            .actor("user")
            .data(json!({ "kind": "loop", "workdir": "/repo", "git": false, "loop": { "id": "l1", "name": "巡检" } })),
    );
    log.add(ev("loop.woke").data(json!({ "reason": "manual", "n": 1 })));
    log.add(
        ev("member.status")
            .actor("lead")
            .text("开始对话")
            .data(json!({ "status": "thinking", "session": "s1", "mode": "chat" })),
    );
    log.add(ev("question.escalated").actor("lead").to("user").text("负责人请你决定：先修哪个？").data(json!({
        "key": "q1", "question": "先修哪个？", "options": ["导出"], "from": "lead",
    })));
    log.add(
        ev("member.status")
            .actor("lead")
            .text("这一轮已结束，等待你的消息")
            .data(json!({ "status": "waiting_for_input" })),
    );
    let s = log.state();
    assert!(s.run.kind == RecordKind::Solo(SoloKind::Loop) && s.run.kind.solo().is_some());
    assert_eq!(s.inbox.iter().map(|r| r.key.as_str()).collect::<Vec<_>>(), ["q1"], "only its question waits");
    log.add(ev("run.interrupted").text("编排器重启"));
    let s = log.state();
    assert_eq!(s.run.status, Some(RecordStatus::Interrupted));
    assert_eq!(
        s.inbox.iter().map(|r| r.key.as_str()).collect::<Vec<_>>(),
        ["q1"],
        "a restart does not take its question away"
    );
    log.add(
        ev("member.status")
            .actor("lead")
            .text("恢复了之前的会话")
            .data(json!({ "status": "thinking", "session": "s1", "mode": "chat" })),
    );
    assert_eq!(log.state().run.status, Some(RecordStatus::Running));
}

#[test]
fn messages_keep_their_images() {
    let path = "/h/runs/r/attachments/1.png";
    let mut log = Log::default();
    log.add(
        ev("run.created")
            .actor("user")
            .data(json!({ "goal": "照着图改", "images": [{ "path": "/h/runs/r/attachments/0.png" }] })),
    );
    log.add(ev("user.message").actor("user").to("lead").data(json!({
        "id": "m1", "text": format!("看这里\n\nAttached images:\n[Image 1] {path}"), "delivery": "pending", "images": [{ "path": path }],
    })));
    let s = log.state();
    assert_eq!(s.run.images, ["/h/runs/r/attachments/0.png"]);
    assert_eq!(msg(&s, "m1").images, [path]);
}

#[test]
fn the_lines_naming_images_are_hidden() {
    assert_eq!(
        visible_text(
            "看看这个报错\n\nAttached images:\n[Image 1] /h/runs/r/attachments/1.png\n[Image 2] /h/runs/r/attachments/2.png"
        ),
        "看看这个报错"
    );
    assert_eq!(visible_text("Review the user's attached images:\n[Image 1] /h/runs/r/attachments/1.png"), "");
    assert_eq!(visible_text("普通消息\n附图在后面"), "普通消息\n附图在后面", "text without image lines is unchanged");
    assert_eq!(image_paths(&json!({ "images": [{ "path": "/a.png" }, { "path": "" }] })), ["/a.png"]);
}

/// A replay is the same fold over the first events, and folding events one by one into a kept fold
/// (`Views`) gives what a fresh fold over all of them gives.
#[test]
fn a_kept_fold_brought_up_to_date_equals_a_fresh_one() {
    let log = goal_run();
    let views = Folds::default();
    let first = views.current("r1", |after| Ok(log.events[after as usize..2].to_vec()), Fold::clone).unwrap();
    assert_eq!(first.seq(), 2);
    let all = views.current("r1", |after| Ok(log.events[after as usize..].to_vec()), Fold::clone).unwrap();
    assert_eq!(all.seq(), log.events.len() as i64);
    // Both stand at the last event: a live view also says where now is on the timeline.
    let fresh = serde_json::to_value(fold(&log.events).view(
        true,
        true,
        &Words::of(Lang::Zh, &json!({}), jiff::tz::TimeZone::system()),
        Layout::default(),
    ))
    .unwrap();
    assert_eq!(
        serde_json::to_value(all.view(
            true,
            true,
            &Words::of(Lang::Zh, &json!({}), jiff::tz::TimeZone::system()),
            Layout::default()
        ))
        .unwrap(),
        fresh
    );
}

/// Asked whether run `id`'s fold is kept: the read it makes starts after the events it has seen.
fn kept(views: &Folds, id: &str) -> bool {
    let mut from = -1;
    views
        .current(
            id,
            |after| {
                from = after;
                Ok(vec![])
            },
            |_| (),
        )
        .unwrap();
    views.forget(id);
    from > 0
}

/// Pruning to the runs the inbox reads keeps the `RECENT` last asked about besides: a finished
/// run whose page is open is not folded from its first event at every read of the inbox.
#[test]
fn pruning_the_folds_keeps_the_runs_last_asked_about() {
    let log = goal_run();
    let views = Folds::default();
    let ids: Vec<String> = (0..=Folds::RECENT).map(|i| format!("r{i}")).collect();
    for id in ids.iter().chain(["inbox".to_string()].iter()) {
        views.current(id, |after| Ok(log.events[after as usize..].to_vec()), |_| ()).unwrap();
    }
    views.keep_only(&std::collections::HashSet::from(["inbox".to_string()]));
    assert!(kept(&views, "inbox"), "a run the inbox reads stays");
    assert!(!kept(&views, "r0"), "the one asked about longest ago goes");
    assert!(ids[1..].iter().all(|id| kept(&views, id)), "the {} last asked about stay", Folds::RECENT);
}

/// The usage ledger at the newest event, the live page's ask, is the kept fold's running ledger,
/// and the same as the one counted over the log; at an earlier position, and once events came
/// after the position asked for, it is still the ledger at exactly that position.
#[test]
fn the_ledger_at_a_position_counts_exactly_the_events_up_to_it() {
    let k = janus_kernel::testkit::kernel("ledger");
    let views = Views::new(k.clone());
    k.db.insert_record("r1", RecordKind::Goal, "上线支付页", "/tmp/x", &json!({}), 1_000_000).unwrap();
    let mut log = goal_run();
    let usage = |n: i64| ev("session.usage").actor("lead").data(json!({ "used": n, "size": 1000, "inputTokens": n }));
    log.add(usage(100));
    log.add(usage(300));
    for e in &log.events {
        k.db.insert_event(e).unwrap();
    }
    let at = |until: Option<i64>| serde_json::to_value(views.usage_ledger("r1", until).unwrap().unwrap()).unwrap();
    let counted = |log: &Log, n: usize| serde_json::to_value(janus_agents::usage::ledger(&log.events[..n])).unwrap();
    let newest = log.events.len();
    assert_eq!(at(Some(newest as i64)), counted(&log, newest));
    assert_eq!(at(None), counted(&log, newest));
    assert_eq!(at(Some(newest as i64 - 1)), counted(&log, newest - 1));
    log.add(usage(900));
    k.db.insert_event(log.events.last().unwrap()).unwrap();
    assert_eq!(at(Some(newest as i64)), counted(&log, newest), "an event written since does not count");
    assert_eq!(at(Some(newest as i64 + 1)), counted(&log, newest + 1));
    // A session's first record leaves the running ledger to be made again: the live page's next
    // ask (with its position) makes it again from the log and keeps it, so the one after reads the
    // kept ledger; both are exact.
    log.add(
        ev("session.usage").actor("lead").data(json!({ "source": "records", "session": "s-9", "inputTokens": 50 })),
    );
    k.db.insert_event(log.events.last().unwrap()).unwrap();
    let kept =
        || views.folds.current_mut("r1", |after| k.db.events("r1", after), |f| f.usage.ledger().is_some()).unwrap();
    let last = log.events.len();
    assert!(!kept(), "the record made it stale");
    assert_eq!(at(Some(last as i64)), counted(&log, last));
    assert!(kept(), "made again and kept");
    assert_eq!(at(Some(last as i64)), counted(&log, last));
}

/// The other parts read a record off its kept fold through `RecordViews`: a goal run at a glance
/// as its page shows it, and who has it paused as its log replays it (nobody, the person, or
/// Janus with the sessions it paused for).
#[test]
fn the_port_reads_a_glance_and_a_pause_off_the_fold() {
    use janus_model::pending::{LoggedPause, PauseCause};
    use janus_ports::RecordViews;
    let k = janus_kernel::testkit::kernel("record-views");
    let views = Views::new(k.clone());
    let store = |id: &str, log: &Log| {
        k.db.insert_record(id, RecordKind::Goal, "给 divide 增加除零保护", "/tmp/x", &json!({}), 1_000_000).unwrap();
        for e in &log.events {
            k.db.insert_event(&Event { record_id: id.into(), ..e.clone() }).unwrap();
        }
    };
    let log = goal_run();
    store("r1", &log);
    let glance = views.goal_glance("r1", Lang::Zh).unwrap().unwrap();
    let page = log.view().state;
    let pills: Vec<(String, String)> =
        page.subtasks.iter().map(|t| (t.title.clone(), t.pill.clone().unwrap().text)).collect();
    assert_eq!(glance.subtasks.into_iter().map(|t| (t.title, t.state)).collect::<Vec<_>>(), pills);
    assert_eq!(glance.goal, page.run.goal);
    assert_eq!(glance.lead_said, None);
    assert!(views.goal_glance("r9", Lang::Zh).unwrap().is_none(), "no such run");
    assert_eq!(views.pause("r1").unwrap(), None);

    let mut by_person = goal_run();
    by_person.add(ev("run.paused").actor("user"));
    store("r2", &by_person);
    assert_eq!(views.pause("r2").unwrap(), Some(LoggedPause::Person));

    let mut by_janus = goal_run();
    by_janus.add(ev("run.paused").actor("janus").to("user").data(json!({
        "reason": "no_progress", "subtask": "T1", "member": "researcher", "error": "429"
    })));
    store("r3", &by_janus);
    let cause = PauseCause { member: "researcher".into(), subtask: "T1".into(), error: "429".into() };
    assert_eq!(views.pause("r3").unwrap(), Some(LoggedPause::Janus(vec![cause])));
}

/// A record that is gone (`Happened::Gone`) takes its kept fold with it; the others stay.
#[test]
fn a_record_gone_takes_its_fold_with_it() {
    use janus_kernel::told::{Happened, Listener};
    let k = janus_kernel::testkit::kernel("views-gone");
    let views = Views::new(k.clone());
    for id in ["r1", "r2"] {
        k.db.insert_record(id, RecordKind::Goal, "上线支付页", "/tmp/x", &json!({}), 1_000_000).unwrap();
        for e in &goal_run().events {
            k.db.insert_event(&Event { record_id: id.into(), ..e.clone() }).unwrap();
        }
        views.current(id, |_| ()).unwrap();
    }
    let row = k.db.record("r1").unwrap().unwrap();
    views.heard(Happened::Gone(&row));
    assert!(!kept(&views.folds, "r1"), "the gone record's fold is forgotten");
    assert!(kept(&views.folds, "r2"), "another record's stays");
}

/// A consolidation's page says what it changed, as its last `memory.consolidated` says, in the
/// person's language; before it finishes there is nothing to say.
#[test]
fn a_consolidation_says_what_it_changed() {
    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(json!({ "goal": "整理项目记忆" })));
    assert!(log.view().consolidated.is_none());
    log.add(ev("memory.consolidated").data(json!({ "saved": 2, "forgotten": 1, "summary": "合并了重复的记忆。" })));
    let done = log.view().consolidated.unwrap();
    assert_eq!((done.saved, done.forgotten), (2, 1));
    assert_eq!(done.text, "整理完了：改了 2 条，删了 1 条。合并了重复的记忆。");
    let en = log.view_in(Lang::En, true, &json!({})).consolidated.unwrap();
    assert_eq!(en.text, "Consolidated: 2 changed, 1 removed. 合并了重复的记忆。");
}

/// The lead's newest reply in its own conversation is the view's `leadReply`; a collaborator's
/// reply in a subtask is not the lead's. Each member's row carries its name from the members snapshot.
#[test]
fn the_view_has_the_leads_last_reply_and_each_members_name() {
    let mut log = goal_run();
    assert!(log.view().state.lead_reply.is_none());
    log.add(ev("member.message").actor("lead").data(json!({ "text": "先派两件。" })));
    log.add(ev("member.message").actor("lead").data(json!({ "text": "T1 在调研。" })));
    log.add(
        ev("member.message").actor("researcher").subtask("T1").attempt(1).data(json!({ "text": "找到三处调用。" })),
    );
    let snapshot =
        json!({ "members": [{ "id": "lead", "name": "林黛", "lead": true }, { "id": "researcher", "name": "王研" }] });
    let v = log.view_in(Lang::Zh, true, &snapshot);
    let reply = v.state.lead_reply.as_ref().unwrap();
    assert_eq!((reply.text.as_str(), reply.seq), ("T1 在调研。", log.events[log.events.len() - 2].seq));
    let names: Vec<(&str, &str)> = v.members.iter().map(|m| (m.id.as_str(), m.name.as_str())).collect();
    assert_eq!(names, [("lead", "林黛"), ("researcher", "王研")]);
}

/// Each member's row says what its tile shows and how it runs: a member without initials shows
/// the first two letters of its name, one without a model runs the Agent's default, one whose
/// Agent has no permission modes says so.
#[test]
fn each_member_has_its_initials_and_how_it_runs() {
    let log = goal_run();
    let snapshot = json!({ "members": [
        { "id": "lead", "name": "dev ops", "lead": true, "agentName": "Codex", "model": "gpt-5", "initials": "" },
        { "id": "researcher", "name": "何嘉言", "initials": "财", "agentName": "Claude", "effort": "high",
          "permission": "Bypass permissions" },
    ] });
    let zh = log.view_in(Lang::Zh, true, &snapshot);
    let rows: Vec<(&str, &str)> = zh.members.iter().map(|m| (m.display_initials.as_str(), m.setup.as_str())).collect();
    assert_eq!(
        rows,
        [("DE", "Codex · gpt-5 · Agent 没有权限模式"), ("财", "Claude · 默认模型 · high · Bypass permissions")]
    );
    let en = log.view_in(Lang::En, true, &snapshot);
    assert_eq!(en.members[1].setup, "Claude · Default Model · high · Bypass permissions");
}

/// Asked with a session and `events`, the view brings the events that session's rows are drawn
/// from and its newest one, in seq order, and nothing of the other sessions; without, none.
#[test]
fn the_view_brings_the_events_its_conversation_is_drawn_from() {
    let mut log = goal_run();
    log.add(ev("member.thought").actor("lead").data(json!({ "text": "先想想" })));
    log.add(ev("member.message").actor("lead").data(json!({ "text": "先派两件。" })));
    log.add(
        ev("member.message").actor("researcher").subtask("T1").attempt(1).data(json!({ "text": "找到三处调用。" })),
    );
    let words = Words::of(Lang::Zh, &json!({}), jiff::tz::TimeZone::system());
    let layout = |events| Layout { detail: false, session: Some("member:lead".into()), events, open: vec![] };
    let v = fold(&log.events).view(true, false, &words, layout(true));
    let lead = &v.sessions["member:lead"];
    let mut drawn: std::collections::BTreeSet<i64> = super::turns::in_view(&lead.rows, &[]).into_iter().collect();
    drawn.extend(lead.events.last());
    let brought: Vec<i64> = v.events.as_ref().unwrap().iter().map(|e| e.seq).collect();
    assert_eq!(brought, drawn.into_iter().collect::<Vec<_>>());
    assert!(!brought.is_empty() && brought.windows(2).all(|w| w[0] < w[1]));
    assert!(v.events.as_ref().unwrap().iter().all(|e| e.subtask.is_none()), "nothing of a subtask's session");
    assert!(fold(&log.events).view(true, false, &words, layout(false)).events.is_none());
}

/// A chat's proposal is a card where it was made, and says what became of it: open while it is the
/// newest one nobody acted on, then created, declined or replaced.
#[test]
fn a_proposal_is_a_card_in_the_conversation() {
    let mut log = goal_run();
    let employee = json!({ "name": "律师", "duty": "看合同", "group": "律所", "lead": false, "prompt": "你是律师。" });
    let card = |log: &Log, seq: i64| {
        let v = log.view();
        let rows = &v.sessions["member:lead"].rows;
        assert!(
            rows.iter().any(|r| matches!(r, super::turns::Row::Item { seq: s, fold: false, .. } if *s == seq)),
            "a row of its own"
        );
        json!(v.lines[&seq])
    };
    log.add(ev("employees.proposed").actor("lead").data(json!({ "employees": [employee] })));
    let first = log.events.last().unwrap().seq;
    let open = card(&log, first);
    assert_eq!((open["kind"].as_str(), open["state"].as_str()), (Some("proposal"), Some("open")));
    assert_eq!(open["employees"][0]["n"], "1");
    log.add(ev("employees.proposed").actor("lead").data(json!({ "employees": [employee, employee] })));
    let second = log.events.last().unwrap().seq;
    assert_eq!(card(&log, first)["state"], "replaced");
    log.add(
        ev("employees.created")
            .actor("user")
            .data(json!({ "proposal": second, "employees": [{ "id": "lawyer", "name": "律师" }] })),
    );
    let made = card(&log, second);
    assert_eq!((made["state"].as_str(), made["status"].as_str()), (Some("created"), Some("已创建 1 位：律师")));
    assert_eq!(made["created"], json!([{ "id": "lawyer", "name": "律师" }]));
}

/// A published version is a card where it was published, in the session that published it, with
/// its files and size; once a newer version comes, it says so and its viewer opens on the newest.
#[test]
fn an_artifact_is_a_card_where_it_was_published() {
    let mut log = goal_run();
    let published = |version: u64| {
        ev("artifact.published").actor("lead").data(json!({
            "artifact": "a0123456789abcdef", "version": version, "title": "报告", "description": "第一版", "files": 2, "size": 2048,
        }))
    };
    log.add(
        ev("tool.completed")
            .actor("lead")
            .data(json!({ "callId": "p1", "tool": "janus.publish_artifact", "status": "completed" })),
    );
    log.add(published(1));
    let first = log.events.last().unwrap().seq;
    let v = log.view();
    assert!(
        v.sessions["member:lead"]
            .rows
            .iter()
            .any(|r| matches!(r, super::turns::Row::Item { seq, .. } if *seq == first))
    );
    let card = json!(v.lines[&first]);
    assert_eq!(card["kind"], "artifact");
    assert_eq!((card["meta"].as_str(), card["newest"].as_u64()), (Some("v1 · 2 个文件 · 2 KB"), Some(1)));
    assert!(card.get("status").is_none(), "the newest says nothing more: {card}");
    log.add(published(2));
    let card = json!(log.view().lines[&first]);
    assert_eq!((card["status"].as_str(), card["newest"].as_u64()), (Some("已有新版本 v2"), Some(2)));
}

/// Opening rows brings what they draw beyond what was drawn: with what the view brought at first,
/// it is what a view read with those rows open brings.
#[test]
fn opening_rows_brings_only_what_they_draw() {
    let mut log = goal_run();
    log.add(ev("session.prompt").to("lead").data(json!({ "channel": "goal", "prompt": "做" })));
    log.add(ev("member.thought").actor("lead").data(json!({ "text": "想想" })));
    for c in ["c1", "c2"] {
        log.add(
            ev("tool.call")
                .actor("lead")
                .data(json!({ "callId": c, "tool": "execute", "input": "ls", "status": "completed" })),
        );
    }
    log.add(ev("member.message").actor("lead").data(json!({ "text": "好了。" })));
    log.add(ev("session.prompt").to("lead").data(json!({ "channel": "goal", "prompt": "再做" })));
    log.add(ev("member.message").actor("lead").data(json!({ "text": "又好了。" })));
    let words = Words::of(Lang::Zh, &json!({}), jiff::tz::TimeZone::system());
    let f = fold(&log.events);
    let view = |open: Vec<i64>| {
        f.view(false, false, &words, Layout { detail: false, session: Some("member:lead".into()), events: true, open })
    };
    let seqs =
        |v: &RecordView| v.events.as_ref().unwrap().iter().map(|e| e.seq).collect::<std::collections::BTreeSet<_>>();
    let first = view(vec![]);
    let rows = &first.sessions["member:lead"].rows;
    let head = rows
        .iter()
        .find_map(|r| if let super::turns::Row::Head { id, open: Some(false), .. } = r { Some(*id) } else { None })
        .unwrap();
    let group = rows
        .iter()
        .find_map(|r| if let super::turns::Row::Activity { id, .. } = r { Some(*id) } else { None })
        .unwrap();
    let opened = view(vec![head, group]);
    let drawn = Drawn::of(view(vec![head, group]), "member:lead", &[]);
    let brought: std::collections::BTreeSet<i64> = drawn.events.iter().map(|e| e.seq).collect();
    let calls: Vec<i64> = log.events.iter().filter(|e| e.kind == "tool.call").map(|e| e.seq).collect();
    assert!(calls.iter().all(|c| brought.contains(c) && !seqs(&first).contains(c)), "{brought:?}");
    let together: std::collections::BTreeSet<i64> = seqs(&first).union(&brought).copied().collect();
    assert_eq!(together, seqs(&opened));
    assert!(
        brought
            .iter()
            .filter(|s| !seqs(&first).contains(s))
            .all(|s| drawn.lines.contains_key(s) || !opened.lines.contains_key(s))
    );
}
