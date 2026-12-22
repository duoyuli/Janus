//! Finding fault with the work as the person follows it: the posts of a round, the issues beside the
//! work they are about, and what waits for a critique to end.

use super::*;
use crate::feed::{Post, PostKind};
use crate::sessions::member_key;
use crate::turns::Row;
use janus_model::record::Actor;

fn posts(v: &RecordView) -> Vec<&Post> {
    let rows = &v.sessions[&member_key("lead")].rows;
    rows.iter().filter_map(|r| if let Row::Post { post, .. } = r { Some(post.as_ref()) } else { None }).collect()
}

/// What the audit page says of the last event of `kind`.
fn said(log: &Log, kind: &str) -> String {
    janus_model::record::said::said(log.events.iter().rfind(|e| e.kind == kind).unwrap(), Lang::Zh)
}

/// A round of `T1`'s critique, `C1`, that found two issues: one about `T1`, one about nothing in
/// particular.
fn critiqued() -> Log {
    let mut log = goal_run();
    log.add(ev("orchestration.accepted").actor("lead").data(json!({ "subtasks": [
        { "id": "T1", "title": "调研", "member": "researcher", "deps": [], "accept": ["列出调用方"], "critiqued": true },
    ]})));
    log.add(ev("subtask.succeeded").subtask("T1").attempt(1).data(json!({ "summary": "列好了" })));
    log.add(ev("critique.opened").data(json!({ "outcome": "x", "sameKind": false, "subtasks": [
        { "id": "C1", "title": "T1 第 1 轮挑错", "member": "implementer", "critique": { "round": 1, "target": "T1" } },
    ]})));
    log.add(ev("attempt.started").to("implementer").subtask("C1").attempt(1).data(json!({ "session": "s2" })));
    log
}

fn found(log: &mut Log) {
    for (id, what, subtask) in [("I1", "漏了一处", Some("T1")), ("I2", "目标没写全", None)] {
        let mut d = json!({ "id": id, "what": what, "basis": "grep", "critique": "C1" });
        if let Some(s) = subtask {
            d["subtask"] = s.into();
        }
        log.add(ev("issue.raised").actor("implementer").data(d));
    }
    log.add(ev("subtask.succeeded").subtask("C1").attempt(1).data(json!({
        "critique": { "round": 1, "target": "T1" }, "skipped": false, "summary": "发现 2 个问题",
    })));
}

#[test]
fn a_round_reads_as_who_looks_what_they_found_and_where_it_went() {
    let mut log = critiqued();
    let v = log.view();
    let p = posts(&v);
    let opened = p.iter().rfind(|p| p.kind == PostKind::Dispatch).unwrap();
    assert_eq!((opened.title.as_str(), opened.subtasks[0].scope.as_str()), ("安排挑错", "挑 T1 的错 · 第 1 轮"));
    assert_eq!(opened.by, Actor::Janus);
    let pill = v.state.subtask("C1").unwrap().pill.as_ref().map(|p| (p.text.as_str(), p.tone));
    assert_eq!(pill, Some(("挑错中", Tone::Violet)));

    found(&mut log);
    log.add(
        ev("subtask.reopened").subtask("T1").data(json!({ "reason": "issues", "issues": ["I1"], "critique": "C1" })),
    );
    log.add(ev("issue.sent_back").to("lead").data(json!({
        "critique": "C1", "lead": ["I2"], "subtasks": [{ "subtask": "T1", "issues": ["I1"] }], "asMessage": false,
    })));
    let v = log.view();
    let p = posts(&v);
    let last: Vec<(&str, &str)> = p[p.len() - 3..].iter().map(|p| (p.title.as_str(), p.text.as_str())).collect();
    assert_eq!(
        last,
        [
            ("挑出 2 个问题", "- I1：漏了一处\n  依据：grep\n- I2：目标没写全\n  依据：grep"),
            ("把问题发回 T1 去改", "- I1：漏了一处\n  依据：grep"),
            ("交给负责人处理的问题", "- I2：目标没写全\n  依据：grep"),
        ],
        "each issue in the words of whoever found it"
    );
    assert_eq!(v.state.subtask("T1").unwrap().status, SubtaskShown::Pending);
    let en = log.view_in(Lang::En, true, &json!({}));
    assert_eq!(posts(&en).last().unwrap().title, "Issues for the lead to deal with");
}

#[test]
fn an_issue_shows_beside_the_work_and_the_critique_with_where_it_stands() {
    let mut log = critiqued();
    found(&mut log);
    log.add(ev("issue.declined").actor("lead").data(json!({ "id": "I2", "reason": "用户说过不用" })));
    log.add(ev("issue.resolved").actor("implementer").data(json!({ "id": "I1", "critique": "C2" })));
    let v = log.view();
    let words = Words::of(Lang::Zh, &json!({}), jiff::tz::TimeZone::UTC);
    let page = fold(&log.events).page(&v, &words, None);
    let of = |id: &str| -> Vec<(String, String, String)> {
        page.subtasks[id].issues.iter().map(|i| (i.id.clone(), i.pill.text.clone(), i.detail.clone())).collect()
    };
    let (first, second) = (of("T1"), of("C1"));
    assert_eq!(first.len(), 1);
    assert!(first[0].1 == "已解决" && first[0].2.ends_with(" · implementer 发现"), "{first:?}");
    assert_eq!(second.iter().map(|i| i.1.as_str()).collect::<Vec<_>>(), ["已解决", "负责人不改"]);
    assert!(second[1].0 == "I2" && second[1].2.ends_with("负责人不改：用户说过不用"), "{second:?}");
    assert_eq!(posts(&v).last().map(|p| (p.title.as_str(), p.text.as_str())), Some(("I2 不改", "用户说过不用")));
    let handed_in = v.audit.iter().find(|r| r.text.starts_with("标记完成前")).unwrap();
    assert_eq!(handed_in.note, "1 次完成", "a critique hands in issues, not a result");
}

/// What was changed after the last round reads apart from what nobody touched, beside the work, in the
/// audit and on the delivery.
#[test]
fn an_issue_changed_after_the_last_round_reads_as_not_confirmed() {
    let mut log = critiqued();
    found(&mut log);
    log.add(ev("issue.reworked").actor("janus").data(json!({ "issues": ["I1"] })));
    log.add(ev("run.delivered").data(json!({
        "goalSeq": 1, "headline": "做好了",
        "critique": { "rounds": 2, "sameKind": false },
        "issues": [
            { "id": "I1", "what": "漏了一处", "basis": "grep", "by": "implementer", "subtask": "T1", "reworked": true },
            { "id": "I2", "what": "目标没写全", "basis": "grep", "by": "implementer" },
        ],
        "merge": { "state": "held", "note": "还没放进分支" },
    })));
    let read = |lang: Lang| {
        let v = log.view_in(lang, false, &json!({}));
        let page = fold(&log.events).page(&v, &Words::of(lang, &json!({}), jiff::tz::TimeZone::UTC), None);
        let issues: Vec<(String, String)> =
            page.subtasks["C1"].issues.iter().map(|i| (i.pill.text.clone(), i.detail.clone())).collect();
        (issues, v)
    };
    let (issues, v) = read(Lang::Zh);
    assert_eq!(issues.iter().map(|i| i.0.as_str()).collect::<Vec<_>>(), ["改过，没确认", "没解决"]);
    assert!(issues[0].1.ends_with("已经改过，还没有人再确认") && !issues[1].1.contains("改过"), "{issues:?}");
    assert_eq!(said(&log, "issue.reworked"), "I1 已经改过，还没有人再确认");
    let review = v.review.unwrap();
    assert_eq!(review.unresolved, "1 个问题没解决、1 个问题改过但还没有人确认");
    assert_eq!((review.unfinished.issues, review.unfinished.unconfirmed, review.held), (1, 1, true));
    let (issues, v) = read(Lang::En);
    assert!(issues[0].1.ends_with("Changed since, and not confirmed by anyone yet"), "{issues:?}");
    assert_eq!(v.review.unwrap().unresolved, "Issues still open: 1 · Issues changed but not confirmed: 1");
}

/// A record kept when the critiques could go on for five rounds: what it says of having got nowhere
/// is the text it was written with.
#[test]
fn a_record_from_before_two_rounds_still_reads() {
    let mut log = critiqued();
    found(&mut log);
    let stalled = json!({ "critique": "C4", "issues": ["I1"], "asMessage": true });
    log.add(ev("critique.stalled").to("lead").text("连续两轮没有减少").data(stalled));
    let v = log.view();
    assert_eq!(said(&log, "critique.stalled"), "连续两轮没有减少");
    assert_eq!(posts(&v).last().unwrap().title, "挑出 2 个问题");
}

/// What builds on a subtask waits for its critique too, and does not read as queued meanwhile.
#[test]
fn what_waits_for_a_critique_is_not_queued() {
    let mut log = critiqued();
    let pill = |log: &Log| log.view().state.subtask("T2").unwrap().pill.as_ref().unwrap().text.clone();
    assert_eq!(pill(&log), "等上游", "T1 is done, and somebody is finding fault with it");
    log.add(ev("subtask.succeeded").subtask("C1").attempt(1).data(json!({
        "critique": { "round": 1, "target": "T1" }, "skipped": false, "summary": "没有发现新问题",
    })));
    assert_eq!(pill(&log), "排队中");
}
