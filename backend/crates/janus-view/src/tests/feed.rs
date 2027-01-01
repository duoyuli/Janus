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
            Row::Older { .. } => "older".into(),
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
        Layout { detail: false, session: None, events: false, open: vec![], from: vec![] },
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
            .to("lead")
            .data(json!({ "kind": "progress", "text": "读完了调用方" })),
    );
    log.add(ev("session.prompt").to("lead").data(json!({ "channel": "board", "prompt": "[Janus 看板推送] …" })));
    let v = view(&log);
    // run.created, then the dispatch and the start at their seqs, then the lead's words.
    assert_eq!(group(&v), ["event:1", "post:dispatch", "post:start", "head", "text", "post:note"]);
    let p = posts(&v);
    assert_eq!(p[0].title, "派了 2 件事");
    assert_eq!(
        p[0].subtasks.iter().map(|t| (t.id.as_str(), t.scope.as_str())).collect::<Vec<_>>(),
        [("T1", ""), ("T2", "依赖 T1")]
    );
    assert_eq!(p[1].text, "researcher 开始 T1");
    // Progress is a line of whoever wrote it, no part of the lead's turn; the push is left out of the group.
    assert_eq!((p[2].by.as_str(), p[2].subtask.as_deref()), ("researcher", Some("T1")));
    assert_eq!(act_of(p[2]), "写了进展：读完了调用方");
    assert_eq!(topic(&v, "T1"), ["start", "note"]);
    assert!(!group(&v).contains(&"event:7".to_string()), "the board push is not in the group");
}

#[test]
fn a_question_says_who_has_it_and_moves_to_whom_the_lead_passes_it_on() {
    let mut log = goal_run();
    log.add(
        ev("question.asked")
            .actor("researcher")
            .subtask("T1")
            .to("lead")
            .data(json!({ "key": "q1", "question": "上限多少？", "options": ["1 万", "不限"] })),
    );
    let v = view(&log);
    assert_eq!(topic(&v, "T1"), ["start", "question"]);
    assert_eq!(
        group(&v),
        ["event:1", "post:dispatch", "post:start", "post:question"],
        "one card, no row of the lead's"
    );
    let asked = posts(&v).into_iter().find(|p| p.kind == PostKind::Question).unwrap().asked.clone().unwrap();
    assert_eq!(
        (asked.line.as_str(), asked.state.text.as_str(), asked.you),
        ("researcher 问负责人", "等负责人回答", false)
    );
    assert_eq!(asked.options, ["1 万", "不限"]);
    assert!(v.feed.mentions.is_empty());

    log.add(ev("question.escalated").actor("lead").subtask("T1").data(json!({ "key": "q1", "reason": "改接口行为" })));
    let v = view(&log);
    let ask = posts(&v).into_iter().find(|p| p.kind == PostKind::Ask).unwrap();
    assert_eq!((asked_of(ask).text.as_str(), ask.key.as_str(), ask.you), ("上限多少？", "q1", true));
    assert_eq!(asked_of(ask).line, "researcher 问你");
    assert_eq!(asked_of(ask).came, "先问了负责人，它转出来：改接口行为");
    assert_eq!(v.feed.mentions, [post_id(ask.seq)], "「@你」 jumps to it");
    assert_eq!(topic(&v, "T1"), ["start", "ask"], "one card for one question");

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
    assert_eq!((asked_of(ask).answer.as_str(), asked_of(ask).state.text.as_str()), ("你回答：1 万", "已回答"));
    assert!(v.feed.mentions.is_empty());
    assert_eq!(topic(&v, "T1"), ["start", "ask"], "its card says the answer");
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
    assert_eq!((asked_of(ask).text.as_str(), ask.subtask.as_deref(), ask.you), ("要不要发布？", None, true));
    assert_eq!(v.feed.mentions, [post_id(ask.seq)]);

    // The person replied to the lead in its conversation instead (issue #31): the post says so, in
    // the reader's language; a withdrawal without a reason reads as before.
    withdraw(&mut log, "d1", "replied");
    let settled = |v: &RecordView| {
        let asked = asked_of(posts(v).into_iter().find(|p| p.kind == PostKind::Ask).unwrap());
        (asked.state.text.clone(), asked.answer.clone())
    };
    let v = view(&log);
    assert!(v.feed.mentions.is_empty());
    assert_eq!(settled(&v), ("已撤回".into(), "你在对话里回复了，这个问题不再等你回答".into()));
    let en = log.view_in(Lang::En, true, &json!({}));
    assert_eq!(settled(&en).1, "You replied in the conversation, so this question no longer waits for you");
    let mut plain = goal_run();
    plain.add(ev("question.escalated").actor("lead").data(json!({ "key": "d2", "question": "要不要发布？" })));
    plain.add(ev("decision.withdrawn").data(json!({ "key": "d2" })));
    assert_eq!(settled(&view(&plain)), ("已撤回".into(), String::new()));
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
    assert_eq!(
        (asked_of(&ask(&v)).line.as_str(), asked_of(&ask(&v)).state.text.as_str()),
        ("lead 问小林", "等小林回答")
    );
    log.add(ev("question.answered").actor("janus").data(json!({ "key": "d1", "answer": "发布", "by": "chat" })));
    assert_eq!(asked_of(&ask(&view(&log))).answer, "小林回答：发布");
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
    let asked = asked_of(&ask(&v)).clone();
    assert_eq!((asked.line.as_str(), asked.text.as_str(), asked.you), ("researcher 请你审批", "pip install x", true));
    assert!(!asked.markdown, "what it calls the step is no Markdown");
    log.add(ev("approval.granted").actor("user").to("researcher").subtask("T1").data(json!({ "key": "a1" })));
    assert_eq!(asked_of(&ask(&view(&log))).answer, "你批准了");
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
            .data(json!({ "other": "T2", "paths": ["__init__.py"], "owned": true })),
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
    assert_eq!(p[2].text, "T1 改了 T2 负责的 __init__.py，已提醒它别再改");
    assert!(!p[2].markdown, "a path is written as it is");
    let handed_in = p[3].submitted.as_ref().unwrap();
    assert_eq!((handed_in.title.as_str(), handed_in.text.as_str()), ("交了 T1 的结果", "列好了"));
    assert_eq!(p[3].lines, ["对不上：没有看到改动"]);
    assert_eq!(p[4].text, "T1 的结果交给了 T2 · implementer 开始 T2");
    assert_eq!((act_of(p[5]).as_str(), p[5].by.as_str()), ("返工 T2：补测试", "lead"));
    // A conflict is in both subtasks' topics.
    assert_eq!(topic(&v, "T2"), ["conflict", "start", "rework"]);

    let en = view_in(&log, Lang::En);
    let p = posts(&en);
    assert_eq!(p[4].text, "T1 handed over to T2 · implementer starts T2");
}

#[test]
fn a_message_to_a_collaborator_is_the_persons_words_or_a_line_of_the_leads() {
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
    let all = posts(&v);
    let msgs: Vec<&&Post> = all.iter().filter(|p| p.kind == PostKind::Message).collect();
    assert_eq!((msgs[0].by.as_str(), msgs[0].text.as_str(), msgs[0].markdown), ("user", "顺便看下 b.py", false));
    assert_eq!((msgs[1].by.as_str(), act_of(msgs[1]).as_str()), ("lead", "告诉 T1：先别改文档"));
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
        let layout =
            Layout { detail: true, session: session.map(str::to_string), events: false, open: vec![], from: vec![] };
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
        Layout { detail: true, session: None, events: false, open: vec![], from: vec![] },
    );
    assert_eq!(folds(&detail), [(line.into(), None), ("没过".into(), None)]);
}

/// What one `orchestrate` gives out is one card: new subtasks and those done again, how each is, and how far
/// all of them are. Each one done again is said in its topic too.
#[test]
fn one_call_that_gives_out_work_is_one_card() {
    let mut log = goal_run();
    let again = |id: &str, more: Value| {
        let mut data = json!({ "reason": "lead.retry", "session": "continue", "note": "旧模板也要", "call": "k1" });
        data.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        ev("subtask.reopened").actor("lead").subtask(id).data(data)
    };
    log.add(again("T1", json!({})));
    log.add(again("T2", json!({ "reason": "lead.reassign", "session": "new", "member": "tester" })));
    log.add(ev("orchestration.accepted").actor("lead").data(json!({ "call": "k1", "subtasks": [
        { "id": "T3", "title": "写文档", "member": "tester", "deps": [], "accept": [] },
    ] })));
    let v = view(&log);
    let p = posts(&v);
    let card = p.iter().rfind(|p| p.kind == PostKind::Dispatch).unwrap();
    assert_eq!((card.title.as_str(), card.progress.as_str()), ("派了 1 件事，重做 2 件", "做完 0/3"));
    let again: Vec<(&str, &str)> = card.subtasks.iter().map(|t| (t.id.as_str(), t.again.as_str())).collect();
    assert_eq!(again, [("T1", "接着原来的会话"), ("T2", "新开会话 · 换给 tester"), ("T3", "")]);
    assert_eq!(p.iter().filter(|p| p.kind == PostKind::Rework).count(), 0, "said once in the group");
    let topic = |id: &str| v.feed.topics[id].iter().rfind(|p| p.kind == PostKind::Rework).map(act_of);
    assert_eq!(topic("T1").as_deref(), Some("返工 T1：旧模板也要"));
    assert_eq!(topic("T2").as_deref(), Some("把 T2 交给 tester：旧模板也要"));
}

/// Of more than eight subtasks the first six show, and any later one that failed.
#[test]
fn a_long_card_keeps_what_failed_in_view() {
    let mut log = goal_run();
    let subtasks: Vec<Value> = (3..13)
        .map(|n| json!({ "id": format!("T{n}"), "title": "x", "member": "tester", "deps": [], "accept": [] }))
        .collect();
    log.add(ev("orchestration.accepted").actor("lead").data(json!({ "subtasks": subtasks })));
    log.add(ev("subtask.failed").subtask("T12").data(json!({ "error": "崩了" })));
    let v = view(&log);
    let all = posts(&v);
    let card = all.iter().rfind(|p| p.kind == PostKind::Dispatch).unwrap();
    let kept: Vec<&str> = card.subtasks.iter().filter(|t| !t.folded).map(|t| t.id.as_str()).collect();
    assert_eq!(kept, ["T3", "T4", "T5", "T6", "T7", "T8", "T12"]);
}

/// Subtasks cancelled for one reason are one line, each its own in its topic; one cancelled without a
/// reason says so.
#[test]
fn what_is_cancelled_together_is_one_line() {
    let mut log = goal_run();
    for id in ["T1", "T2"] {
        log.add(ev("subtask.skipped_by_decision").actor("lead").subtask(id).data(json!({ "reason": "目标改了" })));
    }
    let v = view(&log);
    let lines: Vec<String> = posts(&v).iter().filter(|p| p.kind == PostKind::Lead).map(|p| act_of(p)).collect();
    assert_eq!(lines, ["取消 T1、T2：目标改了"]);
    assert_eq!(act_of(v.feed.topics["T2"].last().unwrap()), "取消 T2：目标改了");
    let mut log = goal_run();
    log.add(ev("subtask.skipped_by_decision").actor("lead").subtask("T1").data(json!({})));
    assert_eq!(act_of(posts(&view(&log)).last().unwrap()), "取消 T1：没有写原因");
}

/// A conclusion the lead changed opens to what it was and what it is.
#[test]
fn a_changed_conclusion_opens_to_both() {
    let mut log = goal_run();
    log.add(ev("subtask.succeeded").subtask("T1").attempt(1).data(json!({ "summary": "共 12 处" })));
    log.add(ev("result.amended").actor("lead").subtask("T1").data(json!({ "text": "共 13 处" })));
    let v = view(&log);
    let all = posts(&v);
    let p = all.last().unwrap();
    assert_eq!(act_of(p), "改了 T1 的结论：共 13 处");
    let Some(janus_model::shown::Body::Change { parts }) = &p.act.as_ref().unwrap().body else { panic!() };
    let parts: Vec<(&str, &str)> = parts.iter().map(|p| (p.label.as_str(), p.text.as_str())).collect();
    assert_eq!(parts, [("原来", "共 12 处"), ("改成", "共 13 处")]);
}

/// The lead's answer is a line; what it takes back, the person having answered it, is one for all.
#[test]
fn what_the_lead_answers_and_takes_back_is_a_line() {
    let mut log = goal_run();
    log.add(ev("question.asked").actor("researcher").subtask("T1").data(json!({ "key": "q1", "question": "几次？" })));
    log.add(
        ev("question.answered")
            .actor("lead")
            .subtask("T1")
            .data(json!({ "key": "q1", "answer": "三次", "note": "再多没用" })),
    );
    for key in ["d1", "d2"] {
        log.add(ev("question.escalated").actor("lead").data(json!({ "key": key, "question": "发布吗？" })));
    }
    withdraw(&mut log, "d1", "replied");
    withdraw(&mut log, "d2", "replied");
    let v = view(&log);
    let lines: Vec<String> = posts(&v).iter().filter(|p| p.act.is_some()).map(|p| act_of(p)).collect();
    assert_eq!(lines, ["回答 T1：三次", "收回了 2 个提问 · 你刚才在对话里答过了"]);

    // One it drops by itself is a line of its own, and nobody answered it.
    log.add(ev("question.escalated").actor("lead").data(json!({ "key": "d3", "question": "改名吗？" })));
    log.add(ev("question.escalated").actor("lead").data(json!({ "key": "d4", "question": "发公告吗？" })));
    withdraw(&mut log, "d3", "replied");
    withdraw(&mut log, "d4", "taken_back");
    let v = view(&log);
    let lines: Vec<String> = posts(&v).iter().filter(|p| p.act.is_some()).map(|p| act_of(p)).collect();
    assert_eq!(lines[2..], ["收回了 1 个提问 · 你刚才在对话里答过了", "收回了 1 个提问"]);
    let asked = asked_of(posts(&v).into_iter().rfind(|p| p.kind == PostKind::Ask).unwrap());
    assert_eq!((asked.state.text.as_str(), asked.answer.as_str()), ("已撤回", "提问的 Agent 自己收回了，不用再回答"));
}

/// A result is handed in with what it lacks and leaves, and says which time it is.
#[test]
fn a_result_says_what_it_lacks_and_leaves() {
    let mut log = goal_run();
    log.add(ev("result.submitted").actor("researcher").subtask("T1").attempt(2).data(json!({
        "summary": "列好了", "unresolved": [{ "what": "没查日期", "basis": "年报" }], "unchanged": ["I4"],
    })));
    log.add(ev("subtask.succeeded").subtask("T1").attempt(2).data(json!({ "summary": "列好了" })));
    let v = view(&log);
    let all = posts(&v);
    let s = all.last().unwrap().submitted.as_ref().unwrap();
    assert_eq!((s.title.as_str(), s.again.as_str(), s.unchanged.as_str()), ("交了 T1 的结果", "尝试 2", "没有改：I4"));
    assert_eq!(s.gaps, ["缺口：没查日期（依据：年报）"]);
}

/// A result brought to a branch is a card, whoever did it; a record from before it said who reads by its actor.
#[test]
fn a_merge_is_a_card_in_the_group() {
    let mut log = goal_run();
    log.add(ev("run.merged").actor("janus").data(json!({
        "branch": "main", "result": "a1b2c3d4", "files": 2, "commits": 1, "onto": "ffff", "by": "janus",
    })));
    log.add(ev("run.merged").actor("lead").data(json!({ "branch": "dev", "result": "bbbbbbbb" })));
    let v = view(&log);
    let cards: Vec<(String, String)> =
        posts(&v).iter().filter_map(|p| p.brought.as_ref()).map(|b| (b.title.clone(), b.undo_line.clone())).collect();
    assert_eq!(
        cards,
        [
            ("Janus 合并到了 main".into(), "想撤回，运行".into()),
            ("负责人合并到了 dev".into(), "想撤回，对负责人说一声，或者自己运行".into()),
        ]
    );
}

/// Work done in the folder itself was committed there: nothing was merged.
#[test]
fn work_in_the_folder_is_said_to_be_committed() {
    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(json!({
        "mode": "goal", "goal": "g", "git": true, "direct": { "repo": "/code/app", "branch": "main" },
    })));
    log.add(ev("run.merged").actor("janus").data(json!({ "branch": "main", "result": "a1b2c3d4", "by": "janus" })));
    let v = view(&log);
    let cards: Vec<&str> = posts(&v).iter().filter_map(|p| p.brought.as_ref()).map(|b| b.title.as_str()).collect();
    assert_eq!(cards, ["Janus 提交到了 main"]);
}

/// What a Loop or a chat asks the person is one card in its conversation, and taking it back one line.
#[test]
fn what_a_loop_asks_stands_once() {
    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(json!({ "kind": "loop", "workdir": "/tmp/ws", "git": false })));
    log.add(ev("loop.woke").data(json!({ "reason": "timer", "n": 1 })));
    for (n, key) in ["d1", "d2"].into_iter().enumerate() {
        let asked = json!({ "key": key, "question": format!("第 {n} 个，改不改？"), "options": [] });
        log.add(ev("question.escalated").actor("lead").to("user").data(asked));
    }
    let v = view(&log);
    let said = |v: &RecordView| -> (usize, Vec<String>) {
        let (mut cards, mut lines) = (0, vec![]);
        for r in &v.sessions[&member_key("lead")].rows {
            match r {
                Row::Item { seq, .. } => match v.lines.get(seq) {
                    Some(crate::lines::Line::Asked(_)) => cards += 1,
                    Some(crate::lines::Line::Act(act)) => lines.push(line_of(act)),
                    _ => {}
                },
                Row::Post { post, .. } if post.asked.is_some() => cards += 1,
                Row::Post { post, .. } => lines.extend(post.act.as_ref().map(line_of)),
                _ => {}
            }
        }
        (cards, lines)
    };
    assert_eq!(said(&v), (2, vec![]));
    assert_eq!(v.feed.mentions.len(), 2, "「@你」 jumps to each");
    let args = json!({ "keys": ["#1", "#2"] });
    let call = |kind: &str, end: Value| {
        let mut d = json!({ "tool": "janus.settle_questions", "callId": "c1", "args": args });
        d.as_object_mut().unwrap().extend(end.as_object().unwrap().clone());
        ev(kind).actor("lead").data(d)
    };
    log.add(call("tool.started", json!({})));
    for key in ["d1", "d2"] {
        log.add(ev("decision.withdrawn").actor("lead").data(json!({ "key": key, "reason": "replied" })));
    }
    log.add(call("tool.completed", json!({ "status": "completed" })));
    assert_eq!(said(&view(&log)), (2, vec!["收回了 2 个提问 · 你刚才在对话里答过了".to_string()]));
}

/// Which time it is counts what whoever does it did themselves: one who takes a subtask over did not do it before,
/// and one who gets it back did. A result names the attempt it is of, as the line over that attempt does.
#[test]
fn which_time_it_is_counts_only_their_own() {
    let mut log = goal_run();
    let result = |n: i64| ev("result.submitted").subtask("T1").attempt(n).data(json!({ "summary": "列好了" }));
    log.add(result(1).actor("researcher"));
    log.add(ev("subtask.succeeded").subtask("T1").attempt(1).data(json!({ "summary": "列好了" })));
    for (n, who) in [(2, "implementer"), (3, "implementer"), (4, "researcher"), (5, "researcher")] {
        let given = json!({ "reason": "lead.reassign", "session": "new", "member": who });
        log.add(ev("subtask.reopened").subtask("T1").data(given));
        log.add(ev("attempt.started").to(who).subtask("T1").attempt(n).data(json!({ "session": format!("s{n}") })));
        log.add(result(n).actor(who));
        log.add(ev("subtask.succeeded").subtask("T1").attempt(n).data(json!({ "summary": "列好了" })));
    }
    let said = |v: &RecordView| {
        let p = posts(v);
        let starts: Vec<_> = p.iter().filter(|p| p.kind == PostKind::Start).map(|p| p.text.clone()).collect();
        let again: Vec<_> = p.iter().filter_map(|p| p.submitted.as_ref()).map(|s| s.again.clone()).collect();
        (starts, again)
    };
    let (starts, again) = said(&view(&log));
    assert_eq!(
        starts,
        [
            "researcher 开始 T1",
            "implementer 接手 T1",
            "implementer 第 2 次做 T1",
            "researcher 第 2 次做 T1",
            "researcher 第 3 次做 T1"
        ]
    );
    assert_eq!(again, ["", "尝试 2", "尝试 3", "尝试 4", "尝试 5"]);
    let (starts, again) = said(&view_in(&log, Lang::En));
    assert_eq!(
        starts[1..],
        [
            "implementer takes over T1",
            "implementer starts T1 again",
            "researcher starts T1 again",
            "researcher starts T1 again, 3 times now"
        ]
    );
    assert_eq!(again[1..], ["Attempt 2", "Attempt 3", "Attempt 4", "Attempt 5"]);
}

/// Given to another, a subtask's earlier start and result keep the name of whoever did them.
#[test]
fn what_was_done_keeps_the_name_of_who_did_it() {
    let mut log = goal_run();
    log.add(ev("subtask.succeeded").subtask("T1").attempt(1).data(json!({ "summary": "列好了" })));
    let given = json!({ "reason": "lead.reassign", "session": "new", "member": "implementer" });
    log.add(ev("subtask.reopened").subtask("T1").data(given));
    log.add(ev("attempt.started").to("implementer").subtask("T1").attempt(2).data(json!({ "session": "s2" })));
    log.add(ev("subtask.succeeded").subtask("T1").attempt(2).data(json!({ "summary": "重新列了" })));
    let v = view(&log);
    let p = posts(&v);
    let starts: Vec<_> = p.iter().filter(|p| p.kind == PostKind::Start).map(|p| p.text.as_str()).collect();
    assert_eq!(starts, ["researcher 开始 T1", "implementer 接手 T1"]);
    let results: Vec<_> = p.iter().filter(|p| p.kind == PostKind::Result).map(|p| p.by.as_str()).collect();
    assert_eq!(results, ["researcher", "implementer"]);
}

/// The marker a lead confirms its goal with is Janus's own: the conversation shows what it said besides, and has no
/// line of one that said nothing else, nor what stands for its last words.
#[test]
fn the_marker_of_a_done_goal_is_not_shown() {
    let says = |log: &mut Log, text: &str| {
        log.add(ev("member.message").actor("lead").data(json!({ "text": text })));
    };
    let mut log = goal_run();
    says(&mut log, "两件都验收了。");
    let before = group(&view(&log));
    says(&mut log, "GOAL_DONE");
    let v = view(&log);
    assert_eq!(group(&v), before, "nothing was said");
    assert_eq!(v.state.lead_reply.as_ref().unwrap().text, "两件都验收了。");
    says(&mut log, "GOAL_DONE\n\n## 结论\n\n登录页能用了。");
    let v = view(&log);
    let words = Words::of(Lang::Zh, &json!({}), jiff::tz::TimeZone::system());
    let layout = Layout { detail: true, session: Some(member_key("lead")), events: true, open: vec![], from: vec![] };
    let all = serde_json::to_string(&fold(&log.events).view(true, false, &words, layout).events).unwrap();
    assert!(all.contains("登录页能用了。") && !all.contains("GOAL_DONE"), "{all}");
    assert_eq!(v.state.lead_reply.as_ref().unwrap().text, "## 结论\n\n登录页能用了。");
}

/// In the group a line of what a collaborator did goes on after its name; in its subtask's topic it stands alone.
#[test]
fn what_a_collaborator_did_goes_on_after_its_name() {
    let mut log = goal_run();
    log.add(
        ev("board.posted")
            .actor("researcher")
            .subtask("T1")
            .data(json!({ "kind": "progress", "text": "read the callers" })),
    );
    log.add(
        ev("issue.raised")
            .actor("researcher")
            .data(json!({ "id": "I1", "subtask": "T1", "kind": "fault", "what": "It overflows", "basis": "ran it" })),
    );
    log.add(ev("result.amended").actor("lead").subtask("T1").data(json!({ "text": "Three callers." })));
    let v = view_in(&log, Lang::En);
    let acts = |posts: Vec<&Post>| -> Vec<String> {
        posts
            .into_iter()
            .filter(|p| p.act.is_some())
            .map(|p| act_of(p).split(':').next().unwrap().to_string())
            .collect()
    };
    assert_eq!(acts(posts(&v)), ["posted progress", "reported issue I1", "Revised the conclusion of T1"]);
    let alone = acts(v.feed.topics["T1"].iter().collect());
    assert_eq!(alone, ["Posted progress", "Reported issue I1", "Revised the conclusion of T1"]);
}
