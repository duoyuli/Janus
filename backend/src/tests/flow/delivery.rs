//! Flow tests of what follows a delivery:
//! a lead session that ended is reopened by the next message, and what was asked before stays asked.

use super::*;
use janus_base::lang::Lang;
use janus_session::action::{ActionReply, By, RecordAction, SessionTarget};

/// The lead's agent exits after delivery: the run leaves memory, and the next message reopens the
/// conversation and reaches the lead once (FL-21).
#[tokio::test(flavor = "multi_thread")]
async fn a_lead_that_exited_after_delivery_is_reopened_by_the_next_message() {
    let h = harness("deliver-exit", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let run = delivered_run(&h).await;
    let conn = h
        .app
        .runs
        .run(&run)
        .unwrap()
        .hub
        .st
        .lock()
        .unwrap()
        .sessions
        .get(&SessionKey::Lead)
        .map(|s| s.conn.clone())
        .unwrap();
    conn.kill().await;
    for _ in 0..100 {
        if h.app.runs.run(&run).is_none() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(h.app.runs.run(&run).is_none(), "nothing listens in the run any more");
    let body = json!({ "type": "message", "member": "lead", "text": "还在吗？" });
    assert!(matches!(h.app.holding.request_action(&run, &req(body)).await, Ok(ActionReply::Done)));
    wait_until(&h.app, &run, "the message in a reopened session", |e| {
        e.iter().any(|x| {
            x.kind.as_str() == "session.prompt"
                && x.data.as_ref().is_some_and(|d| d["prompt"].as_str().is_some_and(|t| t.contains("还在吗")))
        })
    })
    .await;
    let prompts = events(&h.app, &run)
        .iter()
        .filter(|x| {
            x.kind.as_str() == "session.prompt"
                && x.data.as_ref().is_some_and(|d| d["prompt"].as_str().is_some_and(|t| t.contains("还在吗")))
        })
        .count();
    assert_eq!(prompts, 1, "delivered once");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A question the lead handed the person and went on without stays open after delivery: the
/// delivery lists it, and the answer reaches the lead as a message that opens a turn. It waits
/// across a restart too, while a collaborator's question a restart left open is withdrawn.
#[tokio::test(flavor = "multi_thread")]
async fn questions_left_at_delivery_wait_for_the_person() {
    let h = harness("deliver-questions", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    let (text, err) = tool(&h.app, &run, "lead", "ask", json!({ "question": "「1」指什么？" })).await;
    assert!(!err, "{text}");
    let key = |e: &Event| e.data.as_ref().and_then(|d| d["key"].as_str().map(str::to_owned));
    let asked = events(&h.app, &run).iter().find(|e| e.kind.as_str() == "question.escalated").and_then(key).unwrap();
    wait_until(&h.app, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let settled = |e: &[Event], k: &str| {
        e.iter().any(|x| {
            matches!(x.kind.as_str(), "decision.withdrawn" | "question.answered") && key(x).as_deref() == Some(k)
        })
    };
    let evs = events(&h.app, &run);
    assert!(!settled(&evs, &asked), "it waits for the person");
    let delivered = evs.iter().find(|e| e.kind.as_str() == "run.delivered").unwrap();
    assert_eq!(delivered.data.as_ref().unwrap()["decisions"], json!(["「1」指什么？"]));

    act(&h, &run, json!({ "type": "answer", "key": asked, "subtask": "", "answer": "第一版" }));
    let told = |e: &[Event]| {
        e.iter().any(|x| {
            x.kind.as_str() == "user.message"
                && x.actor == "janus"
                && x.text.contains("「1」指什么？")
                && x.text.contains("第一版")
        })
    };
    wait_until(&h.app, &run, "the answer sent to the lead", told).await;
    let answered = events(&h.app, &run).into_iter().find(|e| e.kind.as_str() == "question.answered").unwrap();
    assert_eq!(answered.data.as_ref().unwrap()["asMessage"], true, "the board leaves it out");
    wait_until(&h.app, &run, "the lead's turn on it", |e| {
        e.iter().any(|x| x.kind.as_str() == "member.status" && x.text == "这一轮已结束，等待你的消息")
    })
    .await;

    // Cards the log still has open when the service stops: the lead's question waits on, a
    // collaborator's has nobody waiting for it any more.
    let (text, err) = tool(&h.app, &run, "lead", "ask", json!({ "question": "发布吗？" })).await;
    assert!(!err, "{text}");
    let left =
        events(&h.app, &run).iter().rev().find(|e| e.kind.as_str() == "question.escalated").and_then(key).unwrap();
    h.app
        .sessions
        .record(
            &run,
            ev(EventKind::QuestionEscalated, Actor::Janus, "负责人已经结束，协作者的提问转交给你")
                .subtask("T1")
                .data(json!({ "key": "q-member" })),
        )
        .unwrap();
    stop(&h.app).await;
    let restarted = served_app(&h.dir, |_| {});
    restarted.recover().unwrap();
    let evs = events(&restarted, &run);
    assert!(settled(&evs, "q-member") && !settled(&evs, &left));
    let body = json!({ "type": "answer", "key": "q-member", "subtask": "T1", "answer": "测试" });
    // The person is told it was withdrawn, and nothing is answered.
    assert!(matches!(
        restarted.holding.request_action(&run, &req(body)).await,
        Ok(ActionReply::Settled(janus_session::action::Settled::Withdrawn))
    ));
    // The service no longer holds the run, and the lead's question can still be answered there.
    let view = restarted.pages.record_view(&run, None, Lang::Zh, janus_view::Layout::default()).unwrap().unwrap();
    assert!(!view.live);
    let card = view.cards.iter().find(|c| c.key == left).expect("the lead's question's card");
    assert!(card.answerable, "answering it reopens the run");
    let body = json!({ "type": "answer", "key": left, "subtask": "", "answer": "发" });
    assert!(matches!(restarted.holding.request_action(&run, &req(body)).await, Ok(ActionReply::Done)));
    wait_until(&restarted, &run, "the reopened lead's turn on the answer", |e| {
        let told = e
            .iter()
            .position(|x| x.kind.as_str() == "user.message" && x.actor == "janus" && x.text.contains("发布吗？"));
        told.is_some_and(|i| {
            e[i..].iter().any(|x| x.kind.as_str() == "member.status" && x.text == "这一轮已结束，等待你的消息")
        })
    })
    .await;

    stop(&restarted).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A round after delivery whose lead's agent exits, its turn over, while T2 runs until `t2-go`: the run
/// stays in memory. With what the global stream has told of it since.
async fn round_without_its_lead(h: &Harness) -> (String, Notices) {
    let run = delivered_run(h).await;
    act(h, &run, json!({ "type": "message", "member": "lead", "text": "再做一件事" }));
    wait_until(&h.app, &run, "the follow-up prompt", |e| {
        e.iter().any(|x| {
            x.kind.as_str() == "session.prompt" && x.data.as_ref().is_some_and(|d| d["prompt"] == "再做一件事")
        })
    })
    .await;
    let (text, err) =
        tool(&h.app, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("T2", "m1", json!({}))] })).await;
    assert!(!err, "{text}");
    wait_logged(h, "T2 hold:t2-go").await;
    std::fs::write(h.dir.join("fake/round-go"), "").unwrap();
    let r = h.app.runs.run(&run).unwrap();
    assert!(settle(&h.app, Duration::from_secs(20), || !r.hub.st.lock().unwrap().main.in_turn()).await);
    let mut notices = Notices::new(&h.app);
    let conn = r.hub.st.lock().unwrap().sessions.get(&SessionKey::Lead).map(|s| s.conn.clone()).unwrap();
    conn.kill().await;
    let over = || !r.hub.st.lock().unwrap().sessions.contains_key(&SessionKey::Lead);
    assert!(settle(&h.app, Duration::from_secs(20), over).await, "the lead's session is over");
    assert!(h.app.runs.run(&run).is_some() && r.hub.driving.active(), "it stays while T2 runs");
    assert_eq!(notices.of(&run), 0);
    (run, notices)
}

/// The lead's agent exits after delivery, its turn over, while a round's subtask still runs: the run
/// stays in memory until the scheduler is done with it, then leaves, and the global stream tells of it then,
/// so the clients read it as no longer live. The lead is a Codex one, whose reply was its report: a
/// Claude Code one is opened again for the result first (`reported_too_early`).
#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_leaves_once_its_scheduler_is_done_is_told_again() {
    let script = json!({ "T1": ["ok"], "T2": ["hold:t2-go"], "unknown": ["hold:round-go"] });
    let h = harness("deliver-left", &[("lead", false), ("m1", true)], script);
    account(&h, "cx", "codex");
    on_agent(&h, "lead", "cx");
    let (run, mut notices) = round_without_its_lead(&h).await;
    std::fs::write(h.dir.join("fake/t2-go"), "").unwrap();
    // The round is delivered as T2 ends, while the run is still in memory; it leaves once the
    // scheduler is done, and is told of again then.
    told(&h.app, &mut notices, &run, 2, "the run out of memory").await;
    assert_eq!(status(&h.app, &run), "delivered");
    assert!(h.app.runs.run(&run).is_none(), "told once it left");
    let view = h.app.pages.record_view(&run, None, janus_base::lang::Lang::Zh, Default::default()).unwrap().unwrap();
    assert!(!serde_json::to_value(view).unwrap()["live"].as_bool().unwrap_or(true), "read as no longer live");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The same with a Claude Code lead: it comes back for T2's result, so the run is delivered with its
/// session open and stays. The global stream tells of the run again once that session is over too.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_whose_lead_came_back_for_a_result_is_told_again_as_it_leaves() {
    let script = json!({ "T1": ["ok"], "T2": ["hold:t2-go"], "unknown": ["hold:round-go"] });
    let h = harness("deliver-came-back", &[("lead", false), ("m1", true)], script);
    let (run, mut notices) = round_without_its_lead(&h).await;
    std::fs::write(h.dir.join("fake/t2-go"), "").unwrap();
    told(&h.app, &mut notices, &run, 1, "the round delivered").await;
    wait_status(&h.app, &run, "delivered").await;
    lead_idle(&h.app, &run).await;
    let r = h.app.runs.run(&run).expect("its lead's session is open");
    let before = notices.of(&run);
    let conn = r.hub.st.lock().unwrap().sessions.get(&SessionKey::Lead).map(|s| s.conn.clone()).unwrap();
    conn.kill().await;
    told(&h.app, &mut notices, &run, before + 1, "the run out of memory").await;
    assert!(settle(&h.app, Duration::from_secs(10), || h.app.runs.run(&run).is_none()).await);
    assert_eq!(status(&h.app, &run), "delivered");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Four decisions the lead hands the person one after another, each going on without the answer
/// (issue #31): the inbox, the run's count and the project's count drop with each answer, the last two
/// answered after delivery.
#[tokio::test(flavor = "multi_thread")]
async fn each_answered_decision_leaves_the_inbox() {
    let h = harness("deliver-four-questions", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    for i in 1..=4 {
        let q = json!({ "question": format!("Q{i}/5：选哪个？"), "options": ["A", "B"], "recommend": "A" });
        let (text, err) = tool(&h.app, &run, "lead", "ask", q).await;
        assert!(!err, "{text}");
    }
    let keys: Vec<String> = events(&h.app, &run)
        .iter()
        .filter(|e| e.kind.as_str() == "question.escalated")
        .map(|e| e.data.as_ref().unwrap()["key"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(keys.len(), 4);
    let counts = |h: &Harness| {
        let inbox = serde_json::to_value(h.app.holding.inbox(Lang::Zh, now_ms()).unwrap()).unwrap();
        let mine: Vec<&Value> =
            inbox["pending"].as_array().unwrap().iter().filter(|e| e["run"] == run.as_str()).collect();
        let asks = mine.iter().filter(|e| e["kind"] == "question").count();
        let others = (mine.len() - asks) as u64;
        let less = |n: u64| n - others;
        (
            asks,
            less(inbox["byRun"][&run]["count"].as_u64().unwrap_or(0)),
            less(inbox["projectCounts"]["ws"].as_u64().unwrap_or(0)),
        )
    };
    assert_eq!(counts(&h), (4, 4, 4));
    for (i, key) in keys[..2].iter().enumerate() {
        act(&h, &run, json!({ "type": "answer", "key": key, "subtask": "", "answer": "A" }));
        let left = 3 - i as u64;
        assert_eq!(counts(&h), (left as usize, left, left), "after answering {}", i + 1);
    }
    wait_until(&h.app, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    assert_eq!(counts(&h).0, 2, "two left at delivery");
    for (i, key) in keys[2..].iter().enumerate() {
        act(&h, &run, json!({ "type": "answer", "key": key, "subtask": "", "answer": "A" }));
        let left = 1 - i as u64;
        assert_eq!(counts(&h), (left as usize, left, left), "after answering {} after delivery", i + 3);
    }
    // Asked again in the conversation after delivery, and answered there.
    for i in 1..=2 {
        let q = json!({ "question": format!("再问 {i}：选哪个？"), "options": ["A", "B"], "recommend": "A" });
        let (text, err) = tool(&h.app, &run, "lead", "ask", q).await;
        assert!(!err, "{text}");
    }
    let later: Vec<String> = events(&h.app, &run)
        .iter()
        .filter(|e| e.kind.as_str() == "question.escalated")
        .map(|e| e.data.as_ref().unwrap()["key"].as_str().unwrap().to_string())
        .skip(4)
        .collect();
    assert_eq!(counts(&h), (2, 2, 2));
    for key in &later {
        act(&h, &run, json!({ "type": "answer", "key": key, "subtask": "", "answer": "B" }));
    }
    assert_eq!(counts(&h), (0, 0, 0), "asked after delivery, answered");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The lead's decisions wait across a restart: answered the way the app answers them, each leaves
/// the inbox, before and after delivery.
#[tokio::test(flavor = "multi_thread")]
async fn decisions_answered_after_a_restart_leave_the_inbox() {
    let h = harness("deliver-questions-restart", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    for i in 1..=4 {
        let q = json!({ "question": format!("Q{i}/5：选哪个？"), "options": ["A", "B"], "recommend": "A" });
        let (text, err) = tool(&h.app, &run, "lead", "ask", q).await;
        assert!(!err, "{text}");
    }
    let keys: Vec<String> = events(&h.app, &run)
        .iter()
        .filter(|e| e.kind.as_str() == "question.escalated")
        .map(|e| e.data.as_ref().unwrap()["key"].as_str().unwrap().to_string())
        .collect();
    wait_until(&h.app, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let asks = |app: &App| {
        let inbox = serde_json::to_value(app.holding.inbox(Lang::Zh, now_ms()).unwrap()).unwrap();
        inbox["pending"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["run"] == run.as_str() && e["kind"] == "question")
            .count()
    };
    assert_eq!(asks(&h.app), 4);
    stop(&h.app).await;
    let app = served_app(&h.dir, |_| {});
    app.recover().unwrap();
    assert_eq!(asks(&app), 4, "they wait across the restart");
    for (i, key) in keys.iter().enumerate() {
        let body = json!({ "type": "answer", "key": key, "subtask": "", "answer": "A", "commandId": format!("c{i}") });
        let reply = app.holding.request_action(&run, &req(body)).await;
        assert!(reply.is_ok(), "answer {}: {:?}", i + 1, reply.err());
        assert_eq!(asks(&app), 3 - i, "after answering {}", i + 1);
    }
    stop(&app).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The lead's questions on the person's inbox, and in the run's and the project's counts, less
/// everything else waiting there.
fn lead_asks(app: &App, run: &str) -> (usize, u64, u64) {
    let inbox = serde_json::to_value(app.holding.inbox(Lang::Zh, now_ms()).unwrap()).unwrap();
    let mine: Vec<&Value> = inbox["pending"].as_array().unwrap().iter().filter(|e| e["run"] == run).collect();
    let asks = mine.iter().filter(|e| e["kind"] == "question").count();
    let others = (mine.len() - asks) as u64;
    let less = |n: u64| n - others;
    (
        asks,
        less(inbox["byRun"][run]["count"].as_u64().unwrap_or(0)),
        less(inbox["projectCounts"]["ws"].as_u64().unwrap_or(0)),
    )
}

/// The lead hands the person questions with `ask`.
async fn hand_questions(app: &Arc<App>, run: &str, n: usize) {
    for i in 1..=n {
        let q = json!({ "question": format!("Q{i}/5：选哪个？"), "options": ["A", "B"], "recommend": "A" });
        let (text, err) = tool(app, run, "lead", "ask", q).await;
        assert!(!err, "{text}");
    }
}

/// The lead's next turn after the person's message `said`: its prompt.
async fn followup_prompt(app: &App, run: &str, said: &str) -> String {
    let is = |e: &Event| {
        e.kind.as_str() == "session.prompt"
            && e.data
                .as_ref()
                .is_some_and(|d| d["channel"] == "followup" && d["prompt"].as_str().is_some_and(|t| t.contains(said)))
    };
    wait_until(app, run, "the lead's turn on the message", |evs| evs.iter().any(is)).await;
    let evs = events(app, run);
    let e = evs.iter().find(|e| is(e)).unwrap();
    e.data.as_ref().unwrap()["prompt"].as_str().unwrap().to_string()
}

fn withdrawn(app: &App, run: &str) -> Vec<Event> {
    events(app, run).into_iter().filter(|e| e.kind.as_str() == "decision.withdrawn").collect()
}

/// The keys of the questions the lead handed the person, oldest first.
fn lead_question_keys(app: &App, run: &str) -> Vec<String> {
    events(app, run)
        .iter()
        .filter(|e| e.kind.as_str() == "question.escalated")
        .map(|e| e.data.as_ref().unwrap()["key"].as_str().unwrap().to_string())
        .collect()
}

/// Issue #31: the person answers some of the lead's questions in its conversation ("Q1 和 Q2 都按
/// A") instead of on the cards. The message withdraws nothing itself: the lead reads it with the
/// questions still open and their numbers, and withdraws those it answers with `settle_questions`,
/// after the message; the rest stay on the inbox, not asked again. The conversation says why in
/// the reader's language.
#[tokio::test(flavor = "multi_thread")]
async fn the_lead_settles_the_questions_a_reply_answers() {
    let h = harness("deliver-questions-replied", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    hand_questions(&h.app, &run, 4).await;
    let keys = lead_question_keys(&h.app, &run);
    let named: Vec<String> = keys.iter().map(|k| h.app.sessions.named(&run, k)).collect();
    wait_until(&h.app, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    assert_eq!(lead_asks(&h.app, &run), (4, 4, 4));

    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "Q1 和 Q2 都按 A" }));
    assert_eq!(lead_asks(&h.app, &run), (4, 4, 4), "a message withdraws nothing by itself");
    assert!(withdrawn(&h.app, &run).is_empty());
    let prompt = followup_prompt(&h.app, &run, "Q1 和 Q2 都按 A").await;
    for (i, named) in named.iter().enumerate() {
        assert!(
            prompt.contains(&format!("{named}：Q{}/5：选哪个？", i + 1)),
            "the lead reads each open question: {prompt}"
        );
    }
    assert!(prompt.contains("settle_questions"), "{prompt}");
    assert!(prompt.find("都按 A") < prompt.find(named[0].as_str()), "after the person's words: {prompt}");
    let shown = events(&h.app, &run).into_iter().find(|e| e.kind.as_str() == "user.message").unwrap();
    let d = shown.data.as_ref().unwrap();
    assert_eq!(d["text"], "Q1 和 Q2 都按 A", "the conversation shows the message as written");
    assert_eq!(d["questions"], json!(keys), "the message keeps which questions it carried");

    let (text, err) = tool(&h.app, &run, "lead", "settle_questions", json!({ "keys": [named[0], named[1]] })).await;
    assert!(!err, "{text}");
    assert_eq!(lead_asks(&h.app, &run), (2, 2, 2), "the two it answered leave; the others stay");
    let gone = withdrawn(&h.app, &run);
    let gone_keys: Vec<&str> = gone.iter().map(|e| e.data.as_ref().unwrap()["key"].as_str().unwrap()).collect();
    assert_eq!(gone_keys, [keys[0].as_str(), keys[1].as_str()]);
    assert!(gone.iter().all(|e| e.data.as_ref().unwrap()["reason"] == "replied" && e.actor == "lead"));
    assert!(gone.iter().all(|e| e.seq > shown.seq), "withdrawn after the message, never before it");
    assert_eq!(
        janus_model::record::said::said(&gone[0], Lang::En),
        "You replied in the conversation, so this question no longer waits for you"
    );
    // One that is no longer open withdraws nothing; with one that is, only that one goes.
    let (text, err) = tool(&h.app, &run, "lead", "settle_questions", json!({ "keys": [named[0], "#99"] })).await;
    assert!(err && text.contains(named[0].as_str()) && text.contains("#99"), "{text}");
    let (text, err) = tool(&h.app, &run, "lead", "settle_questions", json!({ "keys": [named[2], named[0]] })).await;
    assert!(!err && text.contains(named[0].as_str()), "{text}");
    assert_eq!(lead_asks(&h.app, &run), (1, 1, 1));
    assert_eq!(withdrawn(&h.app, &run).len(), 3);
    // The last one is still answered on its card.
    act(&h, &run, json!({ "type": "answer", "key": keys[3], "subtask": "", "answer": "B" }));
    assert_eq!(lead_asks(&h.app, &run), (0, 0, 0));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The lead takes back a question before the person said anything to it: the card says the one that asked did, not
/// that the person replied. A comment on a page is no reply either. Once a message carried the question, it was replied to.
#[tokio::test(flavor = "multi_thread")]
async fn a_question_the_lead_drops_itself_was_not_replied_to() {
    let h = harness("deliver-questions-dropped", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    hand_questions(&h.app, &run, 2).await;
    let page = RecordAction::Message {
        text: "页面上的评论".into(),
        images: vec![],
        to: SessionTarget { member: "lead".into(), subtask: String::new() },
        by: By::Page,
        passed: None,
        comments: None,
    };
    h.app.runs.action(&h.app.runs.run(&run).unwrap(), &page).unwrap();
    for key in lead_question_keys(&h.app, &run) {
        let named = h.app.sessions.named(&run, &key);
        let (text, err) = tool(&h.app, &run, "lead", "settle_questions", json!({ "keys": [named] })).await;
        assert!(!err, "{text}");
        act(&h, &run, json!({ "type": "message", "member": "lead", "text": "先按你说的" }));
    }
    let gone = withdrawn(&h.app, &run);
    let said = |l: Lang| gone.iter().map(|e| janus_model::record::said::said(e, l)).collect::<Vec<_>>();
    assert_eq!(said(Lang::Zh), ["提问的 Agent 自己收回了，不用再回答", "你在对话里回复了，这个问题不再等你回答"]);
    assert_eq!(said(Lang::En)[0], "The agent that asked took it back; it needs no answer");
    stop(&h.app).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// After a restart the lead's questions wait again; a message to the lead reopens the run and
/// carries them, and the lead settles them as it does in a live one.
#[tokio::test(flavor = "multi_thread")]
async fn questions_replied_to_after_a_restart_are_settled_by_the_lead() {
    let h = harness("deliver-questions-replied-restart", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    hand_questions(&h.app, &run, 2).await;
    let keys = lead_question_keys(&h.app, &run);
    wait_until(&h.app, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    stop(&h.app).await;
    let app = served_app(&h.dir, |_| {});
    app.recover().unwrap();
    assert_eq!(lead_asks(&app, &run).0, 2, "they wait across the restart");
    let body = json!({ "type": "message", "member": "lead", "text": "两个都选 B", "commandId": "c1" });
    let reply = app.holding.request_action(&run, &req(body)).await;
    assert!(reply.is_ok(), "{:?}", reply.err());
    assert_eq!(lead_asks(&app, &run).0, 2);
    let prompt = followup_prompt(&app, &run, "两个都选 B").await;
    let named: Vec<String> = keys.iter().map(|k| app.sessions.named(&run, k)).collect();
    assert_eq!(named, ["#1", "#2"], "numbered as before the restart");
    assert!(named.iter().all(|n| prompt.contains(&format!("{n}：Q"))), "{prompt}");
    let (text, err) = tool(&app, &run, "lead", "settle_questions", json!({ "keys": named })).await;
    assert!(!err, "{text}");
    assert_eq!(lead_asks(&app, &run), (0, 0, 0));
    stop(&app).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What carries the lead's questions and who may withdraw them: only the person's own words to the
/// lead carry them. A message with none open carries nothing; a message to a collaborator's
/// session, a slash command or the comments on a page the lead published carry none; chatting
/// withdraws nothing. A collaborator has no `settle_questions`, and the lead's withdraws only its
/// own questions, not a collaborator's request.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_lead_settles_its_own_questions() {
    let h =
        harness("deliver-questions-not-replied", &[("lead", false), ("m1", false)], json!({ "T1": ["permission"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "permission request", |e| has(e, "approval.requested")).await;
    let approval = events(&h.app, &run)
        .iter()
        .find(|e| e.kind.as_str() == "approval.requested")
        .and_then(|e| e.data.as_ref()?["key"].as_str().map(str::to_owned))
        .unwrap();
    // The lead has it first; it waits all the same.
    let approvals = |app: &App| {
        let live = app.runs.run(&run).unwrap();
        let st = live.hub.st.lock().unwrap();
        st.pending.contains_key(&approval)
    };
    assert!(approvals(&h.app));
    let carried = |app: &App| -> Vec<Value> {
        events(app, &run)
            .into_iter()
            .filter(|e| e.kind.as_str() == "user.message")
            .map(|e| e.data.unwrap()["questions"].clone())
            .collect()
    };
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "先看看" }));
    assert_eq!(carried(&h.app), [Value::Null], "nothing of the lead's was open");

    hand_questions(&h.app, &run, 1).await;
    act(&h, &run, json!({ "type": "message", "subtask": "T1", "text": "等一下" }));
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "/status" }));
    let page = RecordAction::Message {
        text: "页面上的评论".into(),
        images: vec![],
        to: SessionTarget { member: "lead".into(), subtask: String::new() },
        by: By::Page,
        passed: None,
        comments: None,
    };
    h.app.runs.action(&h.app.runs.run(&run).unwrap(), &page).unwrap();
    assert!(carried(&h.app).iter().all(Value::is_null), "none of these is the person's reply to the lead");
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "进度怎样？" }));
    assert_eq!(carried(&h.app).last().unwrap().as_array().map(Vec::len), Some(1), "a chat carries the open one");
    assert_eq!(lead_asks(&h.app, &run).0, 1, "and withdraws nothing");
    assert!(withdrawn(&h.app, &run).is_empty());

    let question = lead_question_keys(&h.app, &run).pop().unwrap();
    let (text, err) = tool(&h.app, &run, "T1", "settle_questions", json!({ "keys": [question] })).await;
    assert!(err && text.contains("settle_questions"), "a collaborator has no such tool: {text}");
    let (text, err) = tool(&h.app, &run, "lead", "settle_questions", json!({ "keys": [approval] })).await;
    assert!(err && text.contains(approval.as_str()), "{text}");
    assert_eq!((lead_asks(&h.app, &run).0, approvals(&h.app)), (1, true), "neither is withdrawn");
    assert!(withdrawn(&h.app, &run).is_empty());
    h.app.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}
