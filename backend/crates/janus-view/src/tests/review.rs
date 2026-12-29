//! Reviewing a delivery: where the run stands after one, and what the review shows first.

use super::page::page_of;
use super::*;
use crate::review::ReviewStage;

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
fn a_delivery_is_reviewed_while_nothing_goes_on_after_it() {
    let mut log = start();
    assert_eq!(stage(&log, true), None, "nothing to review before a delivery");
    delivered(&mut log, done());
    assert_eq!(stage(&log, true), Some(ReviewStage::Delivered));
    // The person asks for more: the lead works on it.
    ask(&mut log, "顺便改一下文案");
    assert_eq!(stage(&log, true), Some(ReviewStage::LeadWorking));
    assert_eq!(stage(&log, false), Some(ReviewStage::Delivered), "no lead session is there after a restart");
    // It answered without changing anything: the same delivery is shown again.
    let mut answered = log.clone();
    answered.add(ev("member.status").actor("lead").data(idle()));
    assert_eq!(stage(&answered, true), Some(ReviewStage::Delivered));
    // It changed something: a second delivery, of this round.
    delivered(&mut log, done());
    let v = log.view();
    let r = v.state.result().unwrap();
    assert!(r.n == 2 && r.since == 2 && v.state.deliveries.len() == 2);
    let review = v.review.unwrap();
    assert_eq!(review.stage, ReviewStage::Delivered);
    assert!(review.full && review.tone == Tone::Green && !review.merge_waits, "reviewed in full, in green");
}

/// What the lead changed after a delivery is critiqued before the next one: the run is running again
/// meanwhile, not at its delivery with the lead on the person's message, and a critic that stops
/// shows as anyone else does.
#[test]
fn a_critique_after_a_delivery_has_the_run_running() {
    let mut log = start();
    delivered(&mut log, done());
    ask(&mut log, "再改一下");
    log.add(ev("member.status").actor("lead").data(idle()));
    log.add(ev("critique.opened").data(json!({ "outcome": "x", "subtasks": [
        { "id": "C1", "title": "第 1 轮挑错", "member": "m1", "critique": { "round": 1 } },
    ]})));
    log.add(ev("attempt.started").to("m1").subtask("C1").attempt(1).data(json!({ "session": "s2" })));
    let members =
        json!({ "members": [{ "id": "lead", "name": "负责人", "lead": true }, { "id": "m1", "name": "甲" }] });
    let view = |log: &Log| log.view_in(Lang::Zh, true, &members);
    let v = view(&log);
    assert_eq!(v.review.unwrap().stage, ReviewStage::ProjectWorking);
    assert_eq!(v.capsule.text, "团队干活中");
    let line = |log: &Log| page_of(log, Lang::Zh).review_line.unwrap();
    assert_eq!(line(&log), "这一轮的成果正在挑错和修改，之后再次交付。");
    log.add(ev("quota.ran_out").actor("janus").to("user").data(json!({
        "key": "q-1", "agent": "cx", "agentName": "Codex", "members": ["m1"], "names": ["甲"], "error": "limit", "at": 1
    })));
    log.add(ev("attempt.failed").subtask("C1").attempt(1).data(json!({ "error": "limit", "next": "quota" })));
    let v = view(&log);
    assert_eq!((v.capsule.text.as_str(), v.members[1].pill.text.as_str()), ("1 件待处理", "额度用完了"));
    log.add(ev("orchestration.accepted").actor("lead").data(json!({ "subtasks": [
        { "id": "T2", "title": "改", "member": "m2", "deps": [], "accept": ["好"] },
    ]})));
    assert_eq!(line(&log), "负责人派了新的子任务，做完后再次交付。");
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
    assert_eq!(merge("held"), Some((ReviewStage::Delivered, false, true, true)), "held: asking for it brings it");
    // A question the lead left with its delivery is one of its decisions: the delivery is
    // still shown. A collaborator's question handed to the person holds it up.
    let mut left = start();
    left.add(
        ev("question.escalated")
            .actor("lead")
            .to("user")
            .data(json!({ "key": "q-lead-1", "question": "发布吗？", "from": "lead" })),
    );
    delivered(&mut left, json!({ "headline": "做完了", "decisions": ["发布吗？"] }));
    assert_eq!(stage(&left, true), Some(ReviewStage::Delivered));
    left.add(ev("question.escalated").to("user").subtask("T1").data(json!({ "key": "q-1", "question": "用哪个？" })));
    assert_eq!(stage(&left, true), Some(ReviewStage::Asking));
    // Stopped after its delivery.
    let mut stopped = start();
    delivered(&mut stopped, done());
    stopped.add(ev("run.interrupted"));
    assert_eq!(stage(&stopped, true), Some(ReviewStage::Stopped));
}

/// A delivery whose result is on no branch waits; merged since at the person's word, it is shown
/// like any other, its note says where the result is, their words are beside it and what it left
/// unfinished no longer counts. A merge-back of Janus's before the next delivery says nothing
/// about this one.
#[test]
fn a_result_on_no_branch_waits_until_the_person_asks() {
    for state in ["held", "conflict", "blocked"] {
        let mut log = Log::default();
        log.add(ev("run.created").actor("user").data(json!({
            "mode": "goal", "goal": "g", "git": true, "worktree": { "repo": "/code/app", "branch": "main" },
        })));
        delivered(
            &mut log,
            json!({
                "headline": "h", "merge": { "state": state, "note": "没进分支" },
                "issues": [{ "id": "I1", "kind": "fault", "what": "漏了单位", "basis": "第 1 行", "by": "qa" }],
            }),
        );
        let waits = log.view().review.unwrap();
        assert!(waits.merge_waits && waits.asked.is_empty() && waits.left_unfinished(), "{state}");
        let mut by_janus = log.clone();
        by_janus.add(ev("run.merged").data(json!({ "branch": "main", "commit": "aa", "result": "aa" })));
        assert!(by_janus.view().review.unwrap().merge_waits, "{state}: the next delivery says it");
        log.add(ev("run.merged").actor("lead").data(json!({
            "branch": "main", "commit": "aa", "result": "aa", "note": "结果已合并到 main",
            "asked": { "message": "m-1", "text": "合并吧\n顺便推上去" }, "acceptedIssues": ["I1"],
        })));
        let v = log.view();
        let r = v.review.unwrap();
        assert!(r.stage == ReviewStage::Delivered && !r.merge_waits && !r.held && r.tone == Tone::Green, "{state}");
        assert!(r.asked.starts_with("依据你说的：「合并吧"), "{}", r.asked);
        assert!(!r.left_unfinished() && r.unresolved.contains("你要求合并，不再算没完成"), "{}", r.unresolved);
        assert_eq!((v.capsule.text.as_str(), v.capsule.tone), ("已交付", Tone::Green), "{state}");
        assert_eq!(v.state.result().unwrap().d["merge"]["note"], "结果已合并到 main");
    }
}

/// A result merged once another run is over asks nothing of the person: shown like any delivery.
#[test]
fn a_result_that_waits_for_another_run_does_not_wait_for_the_person() {
    let mut log = start();
    let note = "结果还没合并进分支 main：任务「甲」正在直接改这个文件夹。";
    delivered(&mut log, json!({ "headline": "h", "merge": { "state": "waiting", "note": note } }));
    let v = log.view();
    let review = v.review.as_ref().unwrap();
    assert!(!review.merge_waits && review.tone == Tone::Green && review.merge_note == [note]);
    assert_eq!((v.capsule.text.as_str(), v.capsule.tone), ("已交付", Tone::Green));
}

/// A result held off the branch for work left unfinished is shown like any delivery, in amber
/// even when the delivery's own round left nothing unfinished.
#[test]
fn a_result_held_off_the_branch_is_amber() {
    let mut log = start();
    delivered(&mut log, json!({ "headline": "回答了问题", "merge": { "state": "held", "note": "还在任务的副本里" } }));
    let v = log.view();
    let review = v.review.as_ref().unwrap();
    assert!(review.held && review.merge_waits && review.tone == Tone::Amber && !review.unfinished.any());
    assert_eq!((v.capsule.text.as_str(), v.capsule.tone), ("已交付 · 有没完成的", Tone::Amber));
}

/// A chat has no review.
#[test]
fn a_chat_has_no_review() {
    let mut log = super::chat_opened();
    delivered(&mut log, done());
    assert!(log.view().review.is_none());
}

/// What the lead leaves to the person is apart from what is not resolved: the open issues in the
/// words of whoever found them, then the subtasks nobody finished.
#[test]
fn what_the_person_decides_is_apart_from_what_is_not_resolved() {
    let mut log = start();
    delivered(
        &mut log,
        json!({
            "decisions": ["被忽略的文件要带回吗？"],
            "issues": [{ "id": "I1", "kind": "fault", "what": "空输入崩溃", "basis": "cargo test 复现", "by": "qa", "subtask": "T2" }],
            "notDone": [{ "subtask": "T3", "title": "文档", "status": "failed" }],
        }),
    );
    let r = log.view().review.unwrap();
    assert_eq!(r.decisions, ["被忽略的文件要带回吗？"]);
    assert_eq!(r.unresolved, "1 个子任务失败、1 个问题没解决", "one line: which ones is on the page Janus publishes");
    let copy = page_of(&log, Lang::Zh).summary.unwrap();
    let listed = "没解决的问题：\n- I1 空输入崩溃（依据：cargo test 复现 · qa 发现）\n- T3「文档」：没有做成\n";
    assert!(copy.contains(listed), "the text to copy has them all: {copy}");
    assert_eq!(r.to_look_at(), 3);
    let en = log.view_in(Lang::En, true, &json!({})).review.unwrap();
    assert_eq!(en.unresolved, "Subtasks failed: 1 · Issues still open: 1");
}

/// Known gaps are told beside what is not resolved and count as nothing wrong: the delivery stays green, and the inbox
/// asks nothing for them. One a critique asked to have closed is a problem like any other.
#[test]
fn known_gaps_are_told_and_are_no_problem() {
    let gap = |id: &str| json!({ "id": id, "kind": "gap", "what": "2025 年分产品毛利没有披露", "basis": "查过年报", "by": "qa", "subtask": "T2" });
    let mut log = start();
    delivered(&mut log, json!({ "issues": [gap("I1"), gap("I2")], "merge": { "state": "merged", "note": "已合并" } }));
    let v = log.view();
    assert_eq!((v.capsule.text.as_str(), v.capsule.tone), ("已交付", Tone::Green));
    let r = v.review.unwrap();
    assert!(r.unresolved == "2 个已知缺口" && !r.left_unfinished() && r.to_look_at() == 0, "{}", r.unresolved);
    let copy = page_of(&log, Lang::Zh).summary.unwrap();
    assert!(copy.contains("已知缺口：\n- I1 2025 年分产品毛利没有披露（依据：查过年报 · qa 自己写明）\n"), "{copy}");
    assert!(!copy.contains("没解决"), "{copy}");
    assert_eq!(log.view_in(Lang::En, true, &json!({})).review.unwrap().unresolved, "Known gaps: 2");

    let mut required = gap("I2");
    required["required"] = json!({ "critique": "C1", "how": "补上公告日期" });
    let mut log = start();
    delivered(&mut log, json!({ "issues": [gap("I1"), required] }));
    let v = log.view();
    let r = v.review.unwrap();
    assert_eq!((r.unresolved.as_str(), r.tone, r.to_look_at()), ("1 个问题没解决、1 个已知缺口", Tone::Amber, 1));
    let copy = page_of(&log, Lang::Zh).summary.unwrap();
    assert!(copy.contains("qa 自己写明 · C1 认为要补上，怎样算改好：补上公告日期"), "{copy}");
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

/// What is not resolved comes in two weights (issue #37): a subtask that failed or never ran and
/// an issue still open turn the run card amber, say so and are counted in the inbox; a subtask the
/// lead cancelled and a critique that is missing are said and colour nothing.
#[test]
fn what_a_delivery_left_unfinished_weighs_more_than_the_rest() {
    let mut log = start();
    delivered(
        &mut log,
        json!({
            "issues": [
                { "id": "I1", "kind": "fault", "what": "空输入崩溃", "basis": "复现", "by": "qa", "subtask": "T2", "critique": "C1" },
                { "id": "I2", "kind": "fault", "what": "没有文档", "basis": "README 里没有", "by": "qa", "declined": "另一个任务里做" },
            ],
            "critique": { "rounds": 2, "sameKind": true, "missing": "changed_since" },
            "notDone": [
                { "subtask": "T1", "title": "改", "status": "failed" },
                { "subtask": "T3", "title": "删", "status": "skipped_by_decision", "reason": "用户说不要了" },
            ],
        }),
    );
    let v = log.view();
    assert_eq!((v.capsule.text.as_str(), v.capsule.tone), ("已交付 · 有没完成的", Tone::Amber));
    let review = v.review.unwrap();
    assert_eq!(review.tone, Tone::Amber);
    assert_eq!(review.unfinished.text, "1 个子任务失败、2 个问题没解决");
    assert_eq!(review.unresolved, "1 个子任务失败、2 个问题没解决、1 个子任务负责人取消了");
    assert_eq!(review.critique_note, "最后一次改动之后没有再挑错；挑错的和做的是同一种 Agent");
    let copy = page_of(&log, Lang::Zh).summary.unwrap();
    assert!(copy.contains("I2 没有文档（依据：README 里没有 · qa 发现 · 负责人不改：另一个任务里做）"), "{copy}");
    assert!(copy.contains("T3「删」：取消了，没有做（负责人的理由：用户说不要了）"), "{copy}");
    let en = log.view_in(Lang::En, true, &json!({})).review.unwrap();
    assert_eq!(en.unfinished.text, "Subtasks failed: 1 · Issues still open: 2");

    // Only the light ones: listed, the card stays green.
    let mut light = start();
    delivered(&mut light, json!({ "critique": { "rounds": 0, "sameKind": false, "missing": "failed" } }));
    let v = light.view();
    assert_eq!((v.capsule.text.as_str(), v.capsule.tone), ("已交付", Tone::Green));
    let review = v.review.unwrap();
    assert!(!review.unfinished.any() && review.unfinished.text.is_empty() && review.tone == Tone::Green);
    assert!(review.unresolved.is_empty() && review.to_look_at() == 0, "{}", review.unresolved);
    assert_eq!(review.critique_note, "挑错没有做成，这次交付没有人挑错");
    // A subtask that never ran is unfinished too.
    let mut blocked = start();
    delivered(&mut blocked, json!({ "notDone": [{ "subtask": "D1", "title": "下游", "status": "blocked" }] }));
    assert_eq!(blocked.view().review.unwrap().unfinished.text, "1 个子任务没执行");
}
