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
        let mut d = json!({ "id": id, "kind": "fault", "what": what, "basis": "grep", "critique": "C1" });
        if let Some(s) = subtask {
            d["subtask"] = s.into();
        }
        log.add(ev("issue.raised").actor("implementer").data(d));
    }
    log.add(ev("subtask.succeeded").subtask("C1").attempt(1).data(json!({
        "critique": { "round": 1, "target": "T1" }, "skipped": false, "summary": "发现 2 个问题",
    })));
}

/// The lead critiques when nobody else can: what it found is one card in the group, the post's, once the
/// round is over, and stays a card in the critique's own conversation. Until then its own is the one there is.
#[test]
fn what_the_lead_found_is_one_card_in_the_group() {
    let mut log = goal_run();
    log.add(ev("subtask.succeeded").subtask("T1").attempt(1).data(json!({ "summary": "列好了" })));
    log.add(ev("critique.opened").data(json!({ "subtasks": [
        { "id": "C1", "title": "T1 第 1 轮挑错", "member": "lead", "critique": { "round": 1, "target": "T1" } },
    ]})));
    log.add(ev("attempt.started").to("lead").subtask("C1").attempt(1).data(json!({ "session": "s2" })));
    let args = json!({ "earlier": [], "found": [{ "what": "漏了一处", "basis": "grep" }] });
    log.add(
        ev("tool.completed")
            .actor("lead")
            .subtask("C1")
            .data(json!({ "tool": "janus.report_issues", "callId": "c1", "args": args, "status": "completed" })),
    );
    let call = log.events.last().unwrap().seq;
    let cards = |v: &RecordView, key: &str| {
        let own = |r: &Row| match r {
            Row::Item { seq, .. } => *seq == call,
            Row::Post { post, .. } => post.found.is_some(),
            _ => false,
        };
        v.sessions[key].rows.iter().filter(|r| own(r)).count()
    };
    let (group, critique) = (member_key("lead"), crate::sessions::subtask_key("C1"));
    assert_eq!(cards(&log.view(), &group), 1, "handed in, the round not over");
    let d =
        json!({ "id": "I1", "kind": "fault", "what": "漏了一处", "basis": "grep", "critique": "C1", "subtask": "T1" });
    log.add(ev("issue.raised").actor("lead").data(d));
    let d = json!({ "critique": { "round": 1, "target": "T1" }, "skipped": false, "summary": "发现 1 个问题" });
    log.add(ev("subtask.succeeded").subtask("C1").attempt(1).data(d));
    let v = log.view();
    assert_eq!((cards(&v, &group), cards(&v, &critique)), (1, 1));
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
    let found = p[p.len() - 3].found.as_ref().unwrap();
    assert_eq!((found.title.as_str(), found.tone), ("挑出 2 个问题", Tone::Amber));
    let issues: Vec<_> = found.issues.iter().map(|i| (i.id.as_str(), i.text.as_str(), i.pill.text.as_str())).collect();
    assert_eq!(issues, [("I1", "漏了一处", "没解决"), ("I2", "目标没写全", "没解决")], "with where each stands");
    assert!(found.issues[0].detail.starts_with("依据：grep"), "{}", found.issues[0].detail);
    let last: Vec<(&str, &str)> = p[p.len() - 2..].iter().map(|p| (p.title.as_str(), p.text.as_str())).collect();
    assert_eq!(
        last,
        [
            ("把 C1 要求改的发回 T1", "- I1：漏了一处（依据：grep）"),
            ("交给负责人处理的问题", "- I2：目标没写全（依据：grep）"),
        ],
        "each issue in the words of whoever found it"
    );
    assert_eq!(v.state.subtask("T1").unwrap().status, SubtaskShown::Pending);
    let en = log.view_in(Lang::En, true, &json!({}));
    let last = *posts(&en).last().unwrap();
    assert_eq!(last.title, "Issues for the lead to deal with");
    assert_eq!(last.text, "- I2: 目标没写全 (basis: grep)");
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
    assert_eq!(posts(&v).last().map(|p| act_of(p)).as_deref(), Some("I2 不改：用户说过不用"));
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
            { "id": "I1", "kind": "fault", "what": "漏了一处", "basis": "grep", "by": "implementer", "subtask": "T1", "reworked": true },
            { "id": "I2", "kind": "fault", "what": "目标没写全", "basis": "grep", "by": "implementer" },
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

/// Who said it, and why it goes back, on the board and in the audit: a gap an assignee states is marked as something
/// to know, and the critique that wants it closed says when it is.
#[test]
fn a_gap_reads_as_who_stated_it_and_why_it_is_to_be_closed() {
    let mut log = critiqued();
    let gap = |id: &str| json!({ "id": id, "kind": "gap", "what": "没查到披露日期", "basis": "年报", "subtask": "T1" });
    log.add(ev("issue.raised").actor("researcher").data(gap("I1")));
    log.add(ev("issue.raised").actor("researcher").data(gap("I2")));
    assert_eq!(said(&log, "issue.raised"), "写明缺口 I2：没查到披露日期（依据：年报）");
    log.add(ev("issue.required").actor("implementer").data(json!({ "id": "I1", "critique": "C1", "how": "写上日期" })));
    assert_eq!(said(&log, "issue.required"), "I1 要补上，怎样算改好：写上日期");
    log.add(
        ev("subtask.succeeded").subtask("C1").attempt(1).data(json!({ "critique": { "round": 1, "target": "T1" } })),
    );
    log.add(ev("issue.sent_back").to("lead").data(json!({ "critique": "C1", "lead": [], "subtasks": [
        { "subtask": "T1", "issues": ["I1"] }, { "subtask": "T2", "issues": [], "follows": ["I1"] },
    ] })));
    assert_eq!(said(&log, "issue.sent_back"), "C1 要求改的发回去：I1 发回 T1；T2 等 I1 改完再跟着改");
    log.add(
        ev("subtask.reopened").subtask("T1").data(json!({ "reason": "issues", "issues": ["I1"], "critique": "C1" })),
    );
    let kept = json!({ "summary": "列好了", "issues": [], "unchanged": ["I1"], "kept": true });
    log.add(ev("subtask.succeeded").subtask("T1").data(kept));
    let v = log.view();
    let titles: Vec<(String, Option<Tone>)> = posts(&v).iter().map(|p| (heading(p), p.tone)).collect();
    assert_eq!(
        titles[titles.len() - 5..],
        [
            ("写明一个缺口 I1：没查到披露日期", None),
            ("写明一个缺口 I2：没查到披露日期", None),
            ("1 个已知缺口要补上", Some(Tone::Amber)),
            ("把 C1 要求改的发回 T1", Some(Tone::Amber)),
            ("没有要改的了，保留原来的结果", Some(Tone::Green)),
        ]
        .map(|(title, tone)| (title.to_string(), tone))
    );
    assert_eq!(v.state.subtask("T1").unwrap().status, SubtaskShown::Succeeded);
    let page = fold(&log.events).page(&v, &Words::of(Lang::Zh, &json!({}), jiff::tz::TimeZone::UTC), None);
    let pills: Vec<_> = page.subtasks["T1"].issues.iter().map(|i| (i.pill.text.as_str(), i.pill.tone)).collect();
    assert_eq!(pills, [("没解决", Tone::Amber), ("已知缺口", Tone::Gray)]);
}

/// A result kept as it was says nothing of whoever has it: at work on another subtask, they still are, and the
/// audit misses no result of theirs.
#[test]
fn a_kept_result_leaves_its_member_at_work() {
    let mut log = critiqued();
    log.add(ev("orchestration.accepted").actor("lead").data(json!({ "subtasks": [
        { "id": "T2", "title": "另一件", "member": "researcher", "deps": [], "accept": [] },
    ]})));
    log.add(ev("attempt.started").to("researcher").subtask("T2").attempt(1).data(json!({ "session": "s3" })));
    let before = log.view();
    let phase = |v: &RecordView| v.state.members["researcher"].phase;
    let rules = |v: &RecordView| v.audit.iter().map(|r| (r.ok, r.note.clone())).collect::<Vec<_>>();
    log.add(ev("subtask.succeeded").subtask("T1").data(json!({ "summary": "列好了", "issues": [], "kept": true })));
    assert_ne!(phase(&before), MemberStatus::Idle);
    let after = log.view();
    assert_eq!((phase(&after), rules(&after)), (phase(&before), rules(&before)));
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
    assert_eq!(heading(posts(&v).last().unwrap()), "挑出 2 个问题");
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

/// A critique that finds an earlier issue still there says which, and is not all well for finding nothing new:
/// as it hands in, and once the round is over; what it handed in last is what counts.
#[test]
fn a_critique_says_which_earlier_issues_are_still_there() {
    let mut log = critiqued();
    let hand_in = |log: &mut Log, call: &str, still: [bool; 2]| {
        let earlier = json!([{ "issue": "I1", "still": still[0] }, { "issue": "I2", "still": still[1] }]);
        let d = json!({
            "tool": "janus.report_issues", "callId": call, "args": { "earlier": earlier, "found": [] },
            "status": "completed",
        });
        log.add(ev("tool.completed").actor("implementer").subtask("C1").data(d));
    };
    hand_in(&mut log, "c1", [true, true]);
    hand_in(&mut log, "c2", [true, false]);
    let call = log.events.last().unwrap().seq;
    let card = |v: &RecordView| match &v.lines[&call] {
        crate::lines::Line::Found(f) => (f.title.clone(), f.tone, f.still.clone(), f.resolved.clone()),
        other => panic!("{other:?}"),
    };
    let own = ("没有发现新问题".to_string(), Tone::Amber, "之前的还在：I1".to_string(), "确认已经解决：I2".to_string());
    assert_eq!(card(&log.view()), own);
    let d = json!({ "critique": { "round": 2, "target": "T1" }, "skipped": false, "summary": "没有发现新问题" });
    log.add(ev("subtask.succeeded").subtask("C1").attempt(1).data(d));
    let v = log.view_in(Lang::En, true, &json!({}));
    let p = posts(&v);
    let found = p.last().unwrap().found.as_ref().unwrap();
    assert_eq!((found.tone, found.still.as_str()), (Tone::Amber, "Still there from before: I1"));
}
