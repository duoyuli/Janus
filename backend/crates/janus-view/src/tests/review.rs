//! Reviewing a delivery: where the run stands after one, and what the review shows first.

use super::*;
use crate::review::{ReviewStage, SignalKind};

const IDLE: &str = r#"{ "status": "waiting_for_input" }"#;

fn idle() -> Value {
    serde_json::from_str(IDLE).unwrap()
}

fn start() -> Log {
    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(json!({ "mode": "goal", "goal": "上线支付页" })));
    log
}

fn done() -> Value {
    json!({ "headline": "做完了", "summary": "改了 a.rs" })
}

fn stage(log: &Log, live: bool) -> Option<ReviewStage> {
    log.view_in(Lang::Zh, live, &json!({})).review.map(|r| r.stage)
}

#[test]
fn a_delivery_is_reviewed_only_while_it_waits_for_the_person() {
    let mut log = start();
    assert_eq!(stage(&log, true), None, "nothing to review before a delivery");
    delivered(&mut log, done());
    assert_eq!(stage(&log, true), Some(ReviewStage::Awaiting));
    // The person asks for more: the lead works on it, and the delivery waits.
    ask(&mut log, "顺便改一下文案");
    assert_eq!(stage(&log, true), Some(ReviewStage::LeadWorking));
    assert_eq!(stage(&log, false), Some(ReviewStage::Awaiting), "no lead session is there after a restart");
    // It answered without changing anything: the same delivery waits again.
    let mut answered = log.clone();
    answered.add(ev("member.status").actor("lead").data(idle()));
    assert_eq!(stage(&answered, true), Some(ReviewStage::Awaiting));
    // It changed something: a second delivery, of this round.
    delivered(&mut log, done());
    let v = log.view();
    let r = v.state.result().unwrap();
    assert!(r.n == 2 && r.since == 2 && v.state.deliveries.len() == 2);
    let review = v.review.unwrap();
    assert_eq!(review.stage, ReviewStage::Awaiting);
    assert!(review.full && review.tone == Tone::Green && !review.merge_waits, "reviewed in full, in green");
    assert_eq!(review.requests.iter().map(|a| a.text.as_str()).collect::<Vec<_>>(), ["顺便改一下文案"]);
    assert!(v.state.round_requests(&v.state.deliveries[0]).is_empty(), "the first delivery answers the goal");
    log.add(ev("run.accepted").actor("user"));
    assert_eq!(stage(&log, true), Some(ReviewStage::Accepted));
}

#[test]
fn after_a_delivery_the_page_says_who_it_waits_on() {
    let mut first = start();
    delivered(&mut first, done());
    ask(&mut first, "再查一遍");
    // The person interrupts the lead and holds it, until they hand it back.
    let mut held = first.clone();
    held.add(ev("session.interrupted").actor("user").to("lead"));
    held.add(ev("member.status").actor("lead").data(idle()));
    assert_eq!(stage(&held, true), Some(ReviewStage::Held));
    let review = held.view().review.unwrap();
    assert!(!review.full && review.tone == Tone::Amber, "held folds to an amber line");
    held.add(ev("session.handed_back").actor("user").to("lead"));
    assert_eq!(stage(&held, true), Some(ReviewStage::LeadWorking));
    // The lead hands out subtasks: the collaborators work, the run is running again.
    let mut project = first.clone();
    project.add(ev("orchestration.accepted").actor("lead").data(json!({ "subtasks": [
        { "id": "T2", "title": "改", "member": "m1", "deps": [], "accept": ["好"] },
    ]})));
    assert_eq!(stage(&project, true), Some(ReviewStage::ProjectWorking));
    project.add(ev("attempt.started").subtask("T2"));
    project.add(ev("approval.requested").actor("m1").subtask("T2").data(json!({ "key": "a-1", "command": "rm" })));
    assert_eq!(stage(&project, true), Some(ReviewStage::Asking));
    // The merge: the lead resolves a conflict; then it is the person's call.
    let merge = |state: &str| {
        let mut log = start();
        delivered(&mut log, json!({ "merge": { "state": state, "note": "冲突" } }));
        log.view().review.map(|r| (r.stage, r.conflict, r.full, r.merge_waits))
    };
    assert_eq!(merge("resolving"), Some((ReviewStage::Resolving, false, false, false)));
    assert_eq!(merge("conflict"), Some((ReviewStage::Blocked, true, true, true)));
    assert_eq!(merge("blocked"), Some((ReviewStage::Blocked, false, true, true)));
    assert_eq!(merge("held"), Some((ReviewStage::Awaiting, false, true, true)), "held: accepting brings it");
    // A question the lead left with its delivery is one of its decisions: the delivery still
    // waits to be accepted. A collaborator's question handed to the person holds it up.
    let mut left = start();
    left.add(
        ev("question.escalated")
            .actor("lead")
            .to("user")
            .data(json!({ "key": "q-lead-1", "question": "发布吗？", "from": "lead" })),
    );
    delivered(&mut left, json!({ "headline": "做完了", "decisions": ["发布吗？"] }));
    assert_eq!(stage(&left, true), Some(ReviewStage::Awaiting));
    left.add(ev("question.escalated").to("user").subtask("T1").data(json!({ "key": "q-1", "question": "用哪个？" })));
    assert_eq!(stage(&left, true), Some(ReviewStage::Asking));
    // Stopped after its delivery.
    let mut stopped = start();
    delivered(&mut stopped, done());
    stopped.add(ev("run.interrupted"));
    assert_eq!(stage(&stopped, true), Some(ReviewStage::Stopped));
}

/// A delivery whose result is on no branch offers a new one; put there by the person, it waits
/// for acceptance like any other, its note says where it is, and a replay to before still shows
/// it waiting. A merge-back of Janus's before the next delivery says nothing about this one.
#[test]
fn a_result_on_no_branch_is_offered_a_new_one() {
    for state in ["held", "conflict", "blocked"] {
        let mut log = Log::default();
        log.add(ev("run.created").actor("user").data(json!({
            "mode": "goal", "goal": "g", "git": true, "worktree": { "repo": "/code/app", "branch": "main" },
        })));
        delivered(&mut log, json!({ "headline": "h", "merge": { "state": state, "note": "没进分支" } }));
        let waits = log.view().review.unwrap();
        let offered = waits.new_branch.as_ref().unwrap();
        assert!(waits.merge_waits && offered.label == "先放到新分支", "{state}");
        assert!(offered.help.contains(&offered.branch) && offered.body["now"] == true, "{offered:?}");
        let mut by_janus = log.clone();
        by_janus.add(ev("run.merged").data(json!({ "branch": "main", "commit": "aa", "result": "aa" })));
        assert!(by_janus.view().review.unwrap().merge_waits, "{state}: the next delivery says it");
        log.add(
            ev("run.merged")
                .actor("user")
                .data(json!({ "branch": offered.branch, "commit": "aa", "result": "aa", "note": "在新分支上" })),
        );
        let v = log.view();
        let r = v.review.unwrap();
        assert!(r.stage == ReviewStage::Awaiting && !r.merge_waits && !r.held && r.new_branch.is_none(), "{state}");
        assert_eq!(v.state.result().unwrap().d["merge"], json!({ "state": "merged", "note": "在新分支上" }));
    }
    let mut merged = start();
    delivered(&mut merged, done());
    assert!(merged.view().review.unwrap().new_branch.is_none(), "nothing waits");
}

/// A result held off the branch for work left unfinished is reviewed like any delivery, in amber
/// even when the delivery's own round left nothing unfinished, and its accept button says that
/// accepting puts the result on the branch; the page's Git line says it is not there yet.
#[test]
fn a_result_held_off_the_branch_says_accepting_brings_it() {
    let mut log = start();
    delivered(&mut log, json!({ "headline": "回答了问题", "merge": { "state": "held", "note": "还在任务的副本里" } }));
    let v = log.view();
    let review = v.review.as_ref().unwrap();
    assert!(review.held && review.merge_waits && review.tone == Tone::Amber && !review.unfinished.any());
    assert_eq!(review.accept.label, "放进分支并验收");
    assert!(review.accept.help.contains("验收时放进你的分支"), "{}", review.accept.help);
    assert_eq!((v.capsule.text.as_str(), v.capsule.tone), ("已交付 · 有没完成的", Tone::Amber));
    let en = log.view_in(Lang::En, true, &json!({})).review.unwrap();
    assert_eq!(en.accept.label, "Put on Branch and Accept");
    // Accepted, it is on the branch: nothing about it waits, and its card is no warning.
    let mut accepted = log.clone();
    accepted.add(
        ev("run.accepted").actor("user").data(json!({ "branch": "main", "commit": "e3ec3842", "result": "e3ec3842" })),
    );
    let review = accepted.view().review.unwrap();
    assert_eq!(review.stage, ReviewStage::Accepted);
    assert!(!review.held && !review.merge_waits, "{review:?}");
    // Without a hold the button is the plain one, and after a look at the findings it says so.
    let mut plain = start();
    delivered(&mut plain, done());
    assert_eq!(plain.view().review.unwrap().accept.label, "验收");
    let mut conflict = start();
    delivered(&mut conflict, json!({ "merge": { "state": "conflict", "note": "冲突" } }));
    assert_eq!(conflict.view().review.unwrap().accept.label, "让负责人再解决");
}

/// A chat has no review.
#[test]
fn a_chat_has_no_review() {
    let mut log = super::chat_opened();
    delivered(&mut log, done());
    assert!(log.view().review.is_none());
}

/// The lead's questions come first, then what Janus found; the executors' own risks stay with
/// their subtasks.
#[test]
fn what_needs_looking_at_is_the_leads_questions_then_januss_findings() {
    let mut log = start();
    delivered(
        &mut log,
        json!({
            "decisions": ["被忽略的文件要带回吗？"],
            "risks": [{ "subtask": "T3", "text": "T3：失败，没有交付结果" }],
            "leadEdits": ["a.rs", "b.rs"],
            "acceptance": [
                { "subtask": "T1", "title": "改", "status": "succeeded", "criteria": 2, "passed": 1,
                  "checks": [{ "criterion": "一", "passed": true }, { "criterion": "二", "passed": false }], "risks": ["没跑全量"] },
                { "subtask": "T2", "title": "写", "status": "succeeded", "criteria": 1, "passed": 1,
                  "traceGaps": ["改了 c.rs"], "risks": ["推断"] },
                { "subtask": "T4", "title": "测", "status": "succeeded", "criteria": 1, "passed": 1 },
            ],
        }),
    );
    let s = log.view().review.unwrap().signals;
    assert!(s[0].source == "lead" && s[0].kind == SignalKind::Decision && s[0].text == "被忽略的文件要带回吗？");
    assert!(
        s.iter()
            .any(|x| x.source == "janus" && x.text == "T3：失败，没有交付结果" && x.subtask.as_deref() == Some("T3"))
    );
    assert!(
        s.iter().any(|x| x.text == "T1 有 1 条验收标准没通过" && x.subtask.as_deref() == Some("T1")),
        "a criterion that did not pass"
    );
    assert!(s.iter().any(|x| x.text.contains("T2") && x.detail == "改了 c.rs"), "the trace gap");
    assert!(s.iter().any(|x| x.detail == "a.rs、b.rs"), "the lead's own edits");
    assert!(
        !s.iter().any(|x| x.text.contains("没跑全量") || x.text.contains("推断")),
        "the executors' own risks are not here"
    );
    let en = log.view_in(Lang::En, true, &json!({})).review.unwrap().signals;
    assert!(en.iter().any(|x| x.detail == "a.rs, b.rs"));
    assert!(en.iter().any(|x| x.text == "T1: 1 criteria not met"));
}

#[test]
fn the_goal_now_is_the_newest_one_the_person_gave_the_lead() {
    let mut log = start();
    assert_eq!(log.view().state.run.goal_now, None, "the first goal stands");
    ask(&mut log, "顺便看看日志");
    assert_eq!(log.view().state.run.goal_now, None, "a message that is not a goal changes nothing");
    ask(&mut log, "/goal 上线支付页，只支持银行卡");
    ask(&mut log, "/goal 上线支付页和退款页");
    let v = log.view();
    assert_eq!(v.state.run.goal_now.as_deref(), Some("上线支付页和退款页"));
    assert_eq!(v.state.run.goal, "上线支付页");
}

/// Reminders come in two weights (issue #37): what the delivery left unfinished (a subtask that
/// failed or never ran, an issue still open) turns the run card amber, says so, is
/// counted in the inbox and comes first; the rest (the lead's own edits, a critique
/// that is missing, files outside the working directory) are listed and colour nothing.
#[test]
fn what_a_delivery_left_unfinished_weighs_more_than_the_rest() {
    let unfinished = json!({
        "risks": [
            { "text": "负责人改了工作目录之外的文件：/tmp/n.md（不会随交付合并）" },
            { "subtask": "T1", "text": "T1：失败，没有交付结果" },
            { "subtask": "T3", "text": "T3：被负责人取消，没有交付结果" },
        ],
        "leadEdits": ["a.rs"],
        "issues": [
            { "id": "I1", "what": "空输入崩溃", "basis": "cargo test 复现", "by": "qa", "subtask": "T2", "critique": "C1" },
            { "id": "I2", "what": "没有文档", "basis": "README 里没有", "by": "qa", "critique": "C1", "declined": "另一个任务里做" },
        ],
        "critique": { "rounds": 2, "sameKind": true, "missing": "changed_since" },
        "acceptance": [
            { "subtask": "T1", "title": "改", "status": "failed", "criteria": 1, "passed": 0 },
            { "subtask": "T2", "title": "写", "status": "succeeded", "criteria": 1, "passed": 1 },
            // Cancelled: no work left (ADR 20261217, item 2).
            { "subtask": "T3", "title": "删", "status": "skipped_by_decision", "criteria": 1, "passed": 0 },
            { "subtask": "T4", "title": "测", "status": "succeeded", "criteria": 1, "passed": 1,
              "traceGaps": [], "traceNotes": ["改了工作目录之外的文件：/tmp/x.py（不会随交付合并）"] },
        ],
    });
    let mut log = start();
    delivered(&mut log, unfinished.clone());
    let v = log.view();
    assert_eq!((v.capsule.text.as_str(), v.capsule.tone), ("已交付 · 有没完成的", Tone::Amber));
    let review = v.review.unwrap();
    assert_eq!(review.tone, Tone::Amber);
    assert_eq!(review.unfinished.text, "1 个子任务失败、2 个问题没解决");
    let s = &review.signals;
    let serious: Vec<(SignalKind, &str)> =
        s.iter().filter(|x| x.serious).map(|x| (x.kind, x.subtask.as_deref().unwrap_or_default())).collect();
    assert_eq!(
        serious,
        [
            (SignalKind::Issue, "T2"),
            (SignalKind::Issue, ""),
            (SignalKind::Risk, "T1"),
            (SignalKind::FailedChecks, "T1")
        ],
        "first"
    );
    assert_eq!((s[0].text.as_str(), s[0].detail.as_str()), ("空输入崩溃", "依据：cargo test 复现 · qa 发现"));
    assert!(s[1].detail.ends_with("负责人不改：另一个任务里做"), "{}", s[1].detail);
    let says = |kind: SignalKind| s.iter().find(|x| x.kind == kind).map(|x| (x.text.as_str(), x.serious));
    assert_eq!(says(SignalKind::NotCritiqued), Some(("最后一次改动之后没有再挑错", false)));
    assert_eq!(says(SignalKind::SameKind), Some(("挑错的和做的是同一种 Agent", false)));
    assert!(s[..4].iter().all(|x| x.serious), "{s:?}");
    let cancelled = s.iter().find(|x| x.kind == SignalKind::FailedChecks && x.subtask.as_deref() == Some("T3"));
    assert!(cancelled.is_some_and(|x| !x.serious), "a cancelled subtask's checks are no unfinished work: {s:?}");
    let note = s.iter().find(|x| x.kind == SignalKind::TraceNotes).unwrap();
    assert!(!note.serious && note.text == "T4：改了工作目录之外的文件：/tmp/x.py（不会随交付合并）");
    assert!(!s.iter().any(|x| x.kind == SignalKind::TraceGaps), "a note is no mismatch");
    let en = log.view_in(Lang::En, true, &json!({})).review.unwrap();
    assert_eq!(en.unfinished.text, "Subtasks failed: 1 · Issues still open: 2");

    // Only the light ones: listed, the card stays green.
    let mut light = start();
    delivered(
        &mut light,
        json!({
            "risks": [{ "text": "负责人改了工作目录之外的文件：/tmp/n.md（不会随交付合并）" }],
            "leadEdits": ["a.rs"],
            "acceptance": [{ "subtask": "T4", "title": "测", "status": "succeeded", "criteria": 1, "passed": 1,
              "traceNotes": ["改了工作目录之外的文件：/tmp/x.py（不会随交付合并）"] }],
        }),
    );
    let v = light.view();
    assert_eq!((v.capsule.text.as_str(), v.capsule.tone), ("已交付 · 等你验收", Tone::Green));
    let review = v.review.unwrap();
    assert!(!review.unfinished.any() && review.unfinished.text.is_empty() && review.tone == Tone::Green);
    assert!(review.signals.len() == 3 && review.signals.iter().all(|x| !x.serious), "{:?}", review.signals);
    // A subtask that never ran is unfinished too.
    let mut blocked = start();
    delivered(
        &mut blocked,
        json!({ "acceptance": [{ "subtask": "D1", "title": "下游", "status": "blocked", "criteria": 1, "passed": 0 }] }),
    );
    assert_eq!(blocked.view().review.unwrap().unfinished.text, "1 个子任务没执行");
}
