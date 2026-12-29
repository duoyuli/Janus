//! The run page as a group: which posts the group shows and where, each subtask's topic, what waits
//! on the person, and who is at work.

use super::*;
use crate::feed::{Post, PostKind};
use crate::sessions::member_key;
use crate::turns::{Row, post_id};

/// The lead's conversation as the group shows it: each row by kind, posts by theirs.
fn group(v: &RecordView) -> Vec<String> {
    v.sessions[&member_key("lead")]
        .rows
        .iter()
        .map(|r| match r {
            Row::Post { post, .. } => format!("post:{}", post.kind.as_str()),
            Row::Section { seq, .. } | Row::Item { seq, .. } => format!("event:{seq}"),
            Row::Head { .. } => "head".into(),
            Row::Activity { .. } => "activity".into(),
            Row::Text { .. } => "text".into(),
            Row::Edits { .. } => "edits".into(),
        })
        .collect()
}

fn posts(v: &RecordView) -> Vec<&Post> {
    v.sessions[&member_key("lead")]
        .rows
        .iter()
        .filter_map(|r| match r {
            Row::Post { post, .. } => Some(post.as_ref()),
            _ => None,
        })
        .collect()
}

/// The view as a client drawing the group asks for it.
fn view(log: &Log) -> RecordView {
    view_in(log, Lang::Zh)
}

fn view_in(log: &Log, lang: Lang) -> RecordView {
    fold(&log.events).view(
        true,
        false,
        &Words::of(lang, &json!({}), jiff::tz::TimeZone::system()),
        Layout { detail: false, session: None, events: false, open: vec![] },
    )
}

fn topic(v: &RecordView, subtask: &str) -> Vec<String> {
    v.feed.topics.get(subtask).into_iter().flatten().map(|p| p.kind.as_str().to_string()).collect()
}

#[test]
fn the_group_is_the_leads_conversation_with_the_posts_in_their_place() {
    let mut log = goal_run();
    // The lead says why before its turn ends; a board push repeats what the posts say.
    log.add(ev("member.message").actor("lead").data(json!({ "text": "先派两件。" })));
    log.add(
        ev("board.posted")
            .actor("researcher")
            .subtask("T1")
            .data(json!({ "kind": "progress", "text": "读完了调用方" })),
    );
    log.add(ev("session.prompt").to("lead").data(json!({ "channel": "board", "prompt": "[Janus 看板推送] …" })));
    let v = view(&log);
    // run.created, then the dispatch and the start at their seqs, then the lead's words.
    assert_eq!(group(&v), ["event:1", "post:dispatch", "post:start", "head", "text"]);
    let p = posts(&v);
    assert_eq!(p[0].title, "派了 2 件事");
    assert_eq!(
        p[0].subtasks.iter().map(|t| (t.id.as_str(), t.scope.as_str())).collect::<Vec<_>>(),
        [("T1", ""), ("T2", "依赖 T1")]
    );
    assert_eq!(p[1].text, "researcher 开始 T1");
    // Progress stays in the subtask's topic; the push is left out of the group.
    assert_eq!(topic(&v, "T1"), ["start", "note"]);
    assert!(!group(&v).contains(&"event:7".to_string()), "the board push is not in the group");
}

#[test]
fn a_question_stays_in_its_topic_until_the_lead_passes_it_on() {
    let mut log = goal_run();
    log.add(
        ev("question.asked")
            .actor("researcher")
            .subtask("T1")
            .data(json!({ "key": "q1", "question": "上限多少？", "options": ["1 万", "不限"] })),
    );
    let v = view(&log);
    assert_eq!(topic(&v, "T1"), ["start", "question"]);
    assert!(posts(&v).iter().all(|p| p.kind != PostKind::Question), "the lead answers it: not in the group");
    assert!(v.feed.mentions.is_empty());

    log.add(ev("question.escalated").actor("lead").subtask("T1").data(json!({ "key": "q1", "reason": "改接口行为" })));
    let v = view(&log);
    let ask = posts(&v).into_iter().find(|p| p.kind == PostKind::Ask).unwrap();
    assert_eq!((ask.text.as_str(), ask.key.as_str(), ask.you), ("上限多少？", "q1", true));
    assert_eq!(v.feed.mentions, [post_id(ask.seq)], "「@你」 jumps to it");
    assert_eq!(topic(&v, "T1"), ["start", "question", "ask"]);

    log.add(
        ev("question.answered")
            .actor("user")
            .to("researcher")
            .subtask("T1")
            .data(json!({ "key": "q1", "answer": "1 万" })),
    );
    let v = view(&log);
    let ask = posts(&v).into_iter().find(|p| p.kind == PostKind::Ask).unwrap();
    assert!(!ask.you);
    assert_eq!(ask.settled, "回答：1 万");
    assert!(v.feed.mentions.is_empty());
    assert_eq!(topic(&v, "T1"), ["start", "question", "ask", "message"], "the answer is said in the topic");
}

#[test]
fn the_leads_own_decision_waits_in_the_group() {
    let mut log = goal_run();
    log.add(
        ev("question.escalated")
            .actor("lead")
            .data(json!({ "key": "d1", "question": "要不要发布？", "options": ["发布", "再等等"] })),
    );
    let v = view(&log);
    let ask = posts(&v).into_iter().find(|p| p.kind == PostKind::Ask).unwrap();
    assert_eq!((ask.text.as_str(), ask.subtask.as_deref(), ask.you), ("要不要发布？", None, true));
    assert_eq!(v.feed.mentions, [post_id(ask.seq)]);

    // The person replied to the lead in its conversation instead (issue #31): the post says so, in
    // the reader's language; a withdrawal without a reason reads as before.
    withdraw(&mut log, "d1", "replied");
    let settled = |v: &RecordView| posts(v).into_iter().find(|p| p.kind == PostKind::Ask).unwrap().settled.clone();
    let v = view(&log);
    assert!(v.feed.mentions.is_empty());
    assert_eq!(settled(&v), "已撤回：你在对话里回复了负责人");
    let en = log.view_in(Lang::En, true, &json!({}));
    assert_eq!(settled(&en), "Withdrawn: you replied to the lead in the conversation");
    let mut plain = goal_run();
    plain.add(ev("question.escalated").actor("lead").data(json!({ "key": "d2", "question": "要不要发布？" })));
    plain.add(ev("decision.withdrawn").data(json!({ "key": "d2" })));
    assert_eq!(settled(&view(&plain)), "已撤回");
}

/// A question the chat that dispatched the run has first asks nobody in the group: the post says whose
/// it is, then who answered.
#[test]
fn a_question_another_chat_has_first_says_whose_it_is() {
    let mut log = goal_run();
    log.add(ev("question.escalated").actor("lead").data(json!({
        "key": "d1", "question": "要不要发布？", "firstAsked": { "chat": "c1", "name": "小林" },
    })));
    let ask = |v: &RecordView| posts(v).into_iter().find(|p| p.kind == PostKind::Ask).unwrap().clone();
    let v = view(&log);
    assert!(!ask(&v).you && v.feed.mentions.is_empty());
    assert_eq!(ask(&v).settled, "先交给 小林 回答了，你也可以直接答");
    log.add(ev("question.answered").actor("janus").data(json!({ "key": "d1", "answer": "发布", "by": "chat" })));
    assert_eq!(ask(&view(&log)).settled, "小林 答了：发布");
}

/// `decision.withdrawn` for the lead's question `key`, `reason` as Janus writes it.
fn withdraw(log: &mut Log, key: &str, reason: &str) {
    log.add(ev("decision.withdrawn").data(json!({ "key": key, "reason": reason })));
}

#[test]
fn a_collaborators_approval_waits_in_the_group_and_says_how_it_ended() {
    let mut log = goal_run();
    log.add(
        ev("approval.requested")
            .actor("researcher")
            .subtask("T1")
            .attempt(1)
            .text("请求批准：pip install x")
            .data(json!({ "key": "a1", "title": "pip install x" })),
    );
    let ask = |v: &RecordView| posts(v).into_iter().find(|p| p.kind == PostKind::Ask).cloned().unwrap();
    let v = view(&log);
    assert_eq!((ask(&v).title.as_str(), ask(&v).text.as_str(), ask(&v).you), ("等你审批", "pip install x", true));
    log.add(ev("approval.granted").actor("user").to("researcher").subtask("T1").data(json!({ "key": "a1" })));
    assert_eq!(ask(&view(&log)).settled, "已批准");
    // The lead's own approval is in its conversation already.
    log.add(ev("approval.requested").actor("lead").text("rm -rf build").data(json!({ "key": "a2" })));
    assert_eq!(posts(&view(&log)).iter().filter(|p| p.kind == PostKind::Ask).count(), 1);
}

#[test]
fn results_handoffs_rework_and_conflicts_are_posts_everyone_sees() {
    let mut log = goal_run();
    log.add(
        ev("subtask.conflict")
            .actor("janus")
            .to("lead")
            .subtask("T1")
            .data(json!({ "other": "T2", "paths": ["a.py"], "owned": true })),
    );
    log.add(ev("subtask.succeeded").subtask("T1").attempt(1).data(json!({
        "summary": "列好了", "traceGaps": ["没有看到改动"],
    })));
    log.add(ev("context.handoff").subtask("T2").data(json!({ "from": "T1" })));
    log.add(ev("attempt.started").to("implementer").subtask("T2").attempt(1).data(json!({ "session": "s2" })));
    log.add(
        ev("subtask.reopened").actor("lead").subtask("T2").data(json!({ "reason": "lead.retry", "note": "补测试" })),
    );
    let v = view(&log);
    let p = posts(&v);
    let kinds: Vec<&str> = p.iter().map(|p| p.kind.as_str()).collect();
    assert_eq!(kinds, ["dispatch", "start", "conflict", "result", "start", "rework"]);
    assert_eq!(p[2].text, "T1 改了 T2 负责的 a.py，已提醒它别再改");
    assert_eq!((p[3].title.as_str(), p[3].text.as_str()), ("交了结果", "列好了"));
    assert_eq!(p[3].lines, ["对不上：没有看到改动"]);
    assert_eq!(p[4].text, "T1 的结果交给了 T2 · implementer 开始 T2");
    assert_eq!((p[5].title.as_str(), p[5].text.as_str(), p[5].by.as_str()), ("返工 T2", "补测试", "lead"));
    // A conflict is in both subtasks' topics.
    assert_eq!(topic(&v, "T2"), ["conflict", "start", "rework"]);

    let en = view_in(&log, Lang::En);
    let p = posts(&en);
    assert_eq!(p[4].text, "T1 handed over to T2 · implementer starts T2");
}

#[test]
fn the_persons_message_to_a_collaborator_is_in_the_group_and_the_leads_only_in_the_topic() {
    let mut log = goal_run();
    log.add(
        ev("user.message")
            .actor("user")
            .to("researcher")
            .subtask("T1")
            .data(json!({ "id": "m1", "text": "顺便看下 b.py" })),
    );
    log.add(
        ev("user.message")
            .actor("lead")
            .to("researcher")
            .subtask("T1")
            .data(json!({ "id": "m2", "text": "先别改文档" })),
    );
    let v = view(&log);
    let msgs: Vec<(&str, &str)> =
        posts(&v).iter().filter(|p| p.kind == PostKind::Message).map(|p| (p.by.as_str(), p.text.as_str())).collect();
    assert_eq!(msgs, [("user", "顺便看下 b.py")]);
    assert_eq!(topic(&v, "T1"), ["start", "message", "message"]);
}

#[test]
fn each_delivery_is_a_post_and_one_off_the_branch_mentions_the_person() {
    let mut log = goal_run();
    log.add(ev("subtask.succeeded").subtask("T1").attempt(1).data(json!({ "summary": "好了" })));
    log.add(ev("run.delivered").actor("lead").data(json!({ "summary": "交付" })));
    let v = view(&log);
    let d = posts(&v).into_iter().find(|p| p.kind == PostKind::Delivery).unwrap();
    assert_eq!((d.n, d.you, d.text.as_str()), (1, false, "交付"));
    assert!(v.feed.mentions.is_empty(), "nothing to answer");
    let held = json!({ "summary": "再交付", "merge": { "state": "held", "note": "n" } });
    log.add(ev("run.delivered").actor("lead").data(held));
    let v = view(&log);
    let d = posts(&v).into_iter().rfind(|p| p.kind == PostKind::Delivery).unwrap();
    assert!(d.n == 2 && d.you);
    assert_eq!(v.feed.mentions, [post_id(d.seq)]);
}

#[test]
fn a_run_without_subtasks_keeps_its_conversation_as_it_was() {
    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(json!({ "kind": "chat", "goal": "" })));
    log.add(ev("member.message").actor("lead").data(json!({ "text": "你好" })));
    let v = view(&log);
    assert!(posts(&v).is_empty());
    assert!(v.feed.topics.is_empty() && v.feed.mentions.is_empty());
}

/// A client that shows one session asks for it alone: only it is laid out, with its events' lines
/// and (a subtask's) trace; the others keep their state. Asked for nothing in particular, the view is
/// whole.
#[test]
fn a_view_of_one_session_lays_out_only_that_one() {
    let mut log = goal_run();
    log.add(ev("member.message").actor("lead").data(json!({ "text": "先派两件。" })));
    log.add(
        ev("tool.started")
            .actor("researcher")
            .subtask("T1")
            .attempt(1)
            .text("rg divide")
            .data(json!({ "callId": "c1", "tool": "execute" })),
    );
    log.add(
        ev("member.message").actor("researcher").subtask("T1").attempt(1).data(json!({ "text": "找到三处调用。" })),
    );
    let words = Words::of(Lang::Zh, &json!({}), jiff::tz::TimeZone::system());
    let f = fold(&log.events);
    let at = |session: Option<&str>| {
        let layout = Layout { detail: true, session: session.map(str::to_string), events: false, open: vec![] };
        let v = f.view(true, false, &words, layout.clone());
        let page = f.page(&v, &words, layout.session.as_deref());
        (v, page)
    };
    let (whole, whole_page) = at(None);
    let lead_seqs: Vec<i64> = whole.sessions[&member_key("lead")].events.clone();
    let t1_seqs: Vec<i64> = whole.sessions["subtask:T1"].events.clone();
    assert!(!whole.sessions["subtask:T1"].rows.is_empty() && !whole_page.subtasks["T1"].trace.is_empty());
    assert!(whole.lines.keys().any(|s| t1_seqs.contains(s)));

    let (group, page) = at(Some("member:lead"));
    assert_eq!(group.sessions[&member_key("lead")].rows.len(), whole.sessions[&member_key("lead")].rows.len());
    let t1 = &group.sessions["subtask:T1"];
    assert!(t1.rows.is_empty() && t1.events.is_empty(), "another session keeps no rows");
    assert_eq!(t1.open, whole.sessions["subtask:T1"].open, "but keeps its state");
    assert!(group.lines.keys().all(|s| lead_seqs.contains(s)), "only the lead's events get a line");
    assert!(page.subtasks["T1"].trace.is_empty(), "no trace off the subtask page");

    let (subtask, page) = at(Some("subtask:T1"));
    assert_eq!(subtask.sessions["subtask:T1"].rows.len(), whole.sessions["subtask:T1"].rows.len());
    assert!(subtask.sessions[&member_key("lead")].rows.is_empty());
    assert!(subtask.lines.keys().all(|s| t1_seqs.contains(s)) && !subtask.lines.is_empty());
    assert!(!page.subtasks["T1"].trace.is_empty(), "its own trace for the subtask page");
}

/// A result's one line is how it opens, without its Markdown marks. In the summary, one in the
/// group with more to it shows only that until it is opened; at the detail level every result
/// shows whole.
#[test]
fn a_result_in_the_group_is_one_line_in_the_summary() {
    let mut log = goal_run();
    let long = format!(
        "# 结果\n\n- **调用方**都列好了，共 `12` 处，见 [清单](a.md)。\n- 分布在三个模块。\n\n{}",
        "每一处的细节。".repeat(60)
    );
    log.add(ev("subtask.succeeded").subtask("T1").attempt(1).data(json!({
        "summary": long,
    })));
    log.add(ev("subtask.succeeded").subtask("T2").attempt(1).data(json!({ "summary": "没过" })));
    let folds = |v: &RecordView| -> Vec<(String, Option<bool>)> {
        v.sessions[&member_key("lead")]
            .rows
            .iter()
            .filter_map(|r| match r {
                Row::Post { post, open, .. } if post.kind == PostKind::Result => Some((post.brief.clone(), *open)),
                _ => None,
            })
            .collect()
    };
    let line = "调用方都列好了，共 12 处，见 清单。";
    assert_eq!(folds(&view(&log)), [(line.into(), Some(false)), ("没过".into(), None)]);
    let detail = fold(&log.events).view(
        true,
        false,
        &Words::of(Lang::Zh, &json!({}), jiff::tz::TimeZone::system()),
        Layout { detail: true, session: None, events: false, open: vec![] },
    );
    assert_eq!(folds(&detail), [(line.into(), None), ("没过".into(), None)]);
}
