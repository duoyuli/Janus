//! What the steward's conversation hears of when it was not listening: the runs' events written
//! while Janus was down (or before it began listening) are found again on starting, from where
//! they were read to, and written in one message; and a Loop's session waiting long for an agent
//! seat is told as a goal run's is, a consolidation's is not. The steward is the stand-in sidecar
//! (testdata/fake_pi.py).

use super::steward::{lead_ready, wait_note, with_steward};
use super::*;
use janus_base::lang::Lang;
use janus_steward::store::MessageKind;
use janus_steward::store::StewardDb;
use janus_steward::store::projects::StewardProjectsDb;
use janus_steward::store::projects::TeamMessageKind;
use janus_steward::testkit::TestStewardDb;
use janus_steward::testkit::typed;

fn team_messages(app: &App) -> Vec<janus_steward::store::Message> {
    app.k.db.messages(0).unwrap().into_iter().filter(|m| m.kind == MessageKind::Team).collect()
}

/// Wait until the conversation has `n` project messages.
async fn wait_team_messages(app: &App, n: usize) -> Vec<janus_steward::store::Message> {
    for _ in 0..300 {
        let got = team_messages(app);
        if got.len() >= n {
            return got;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("project messages: {:?}", app.k.db.messages(0).unwrap());
}

/// Two asks of the person's own run, written while nothing listened, come as one message once
/// Janus starts again, each with its number to answer by; with the switch off, they do not come;
/// starting again twice writes neither again.
#[tokio::test(flavor = "multi_thread")]
async fn what_went_by_while_janus_was_down_comes_as_one_message() {
    let h = harness("steward-down", &[("lead", false)], json!({}));
    // Set up as `steward` does, without the listener: Janus is "down" for the conversation.
    janus_steward::testkit::stand_in_sidecar(&h.app.steward);
    janus_steward::testkit::set_up(&h.app.steward, json!({ "projects": { "ws": true }, "otherRuns": false }));
    let before = now_ms();
    h.app.k.db.set_team_events_read_to(before).unwrap();
    let run =
        h.app.runs.enqueue(NewGoal { goal: "人自己提的".into(), project: "ws".into(), ..Default::default() }).await;
    let run = run.unwrap();
    lead_ready(&h.app, &run).await;
    for q in ["用 A 还是 B？", "要不要发版？"] {
        let (text, err) = tool(&h.app, &run, "lead", "ask_user", json!({ "question": q, "why": "只有你能定" })).await;
        assert!(!err, "{text}");
    }
    wait_until(&h.app, &run, "asked twice", |e| {
        e.iter().filter(|e| e.kind.as_str() == "question.escalated").count() == 2
    })
    .await;

    // Started with the switch off: another run's asks are not caught up.
    h.app.steward.watch_team_messages();
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(team_messages(&h.app).is_empty(), "the switch was off: {:?}", team_messages(&h.app));

    // Started again, the switch on, from where it read before: one message for both.
    h.app.steward.save_steward_settings(typed(json!({ "otherRuns": true }))).unwrap();
    h.app.k.db.set_team_events_read_to(before).unwrap();
    stop(&h.app).await;
    let app2 = served_app(&h.dir, |_| {});
    janus_steward::testkit::stand_in_sidecar(&app2.steward);
    app2.steward.watch_team_messages();
    let got = wait_team_messages(&app2, 1).await;
    assert_eq!(got.len(), 1, "{got:?}");
    let text = &got[0].text;
    let (head, rest) = text.split_once('\n').unwrap();
    assert_eq!(head, "期间有 2 件事：", "{text}");
    assert!(rest.starts_with("「ws」项目 · 提问 #1 · 人自己提的\n用 A 还是 B？"), "{text}");
    assert!(rest.contains("\n\n「ws」项目 · 提问 #2 · 人自己提的\n要不要发版？"), "{text}");
    let numbered: Vec<i64> = app2.k.db.team_messages_of(&[got[0].id.as_str()]).unwrap().iter().map(|t| t.n).collect();
    assert_eq!(numbered, [1, 2]);
    // The conversation shows it as one card naming the project, with no one run to open.
    let view = app2.steward.steward_view(Lang::Zh, None).unwrap();
    let card = view["messages"].as_array().unwrap().iter().find(|m| m["id"] == got[0].id.as_str()).unwrap();
    assert_eq!(card["parts"]["head"], "◆ 「ws」项目", "{card}");
    assert_eq!(card["parts"]["src"], "期间有 2 件事", "{card}");
    assert!(card["parts"]["open"].is_null() && card["parts"]["run"].is_null(), "{card}");
    // Each keeps its own number to answer by, in that one message.
    let (second, _, _) = app2.k.db.team_message_numbered(2).unwrap().unwrap();
    assert_eq!((second.run.as_str(), second.message.as_str()), (run.as_str(), got[0].id.as_str()));

    // Started twice more from before: what was written is not written again.
    let mut app = app2;
    for _ in 0..2 {
        app.k.db.set_team_events_read_to(before).unwrap();
        stop(&app).await;
        app = served_app(&h.dir, |_| {});
        janus_steward::testkit::stand_in_sidecar(&app.steward);
        app.steward.watch_team_messages();
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(team_messages(&app).len(), 1, "{:?}", team_messages(&app));
        assert!(app.k.db.team_events_read_to().unwrap().unwrap() > before, "it read to where it started");
    }
    stop(&app).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The listener falls behind just after it noted where it had read to, with an ask stamped a
/// moment before that it never heard (still on its way when it noted): the catch-up looks back a
/// little before that place too, so the ask is written.
#[tokio::test(flavor = "multi_thread")]
async fn falling_behind_catches_up_what_was_stamped_just_before_the_place() {
    let h = harness("steward-lagged", &[("lead", false)], json!({}));
    janus_steward::testkit::stand_in_sidecar(&h.app.steward);
    janus_steward::testkit::set_up(&h.app.steward, json!({ "projects": { "ws": true }, "otherRuns": true }));
    let run =
        h.app.runs.enqueue(NewGoal { goal: "落后时补上".into(), project: "ws".into(), ..Default::default() }).await;
    let run = run.unwrap();
    lead_ready(&h.app, &run).await;
    let (text, err) =
        tool(&h.app, &run, "lead", "ask_user", json!({ "question": "用 A 还是 B？", "why": "只有你能定" })).await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "asked", |e| e.iter().any(|e| e.kind.as_str() == "question.escalated")).await;
    let asked = events(&h.app, &run).into_iter().find(|e| e.kind.as_str() == "question.escalated").unwrap().ts;

    // Started with its place past the ask (as if read to just after it): starting finds nothing,
    // and its first tick notes it has read to now, a moment after the ask was stamped.
    h.app.k.db.set_team_events_read_to(asked + 10_000).unwrap();
    h.app.steward.watch_team_messages();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(team_messages(&h.app).is_empty(), "nothing on starting: {:?}", team_messages(&h.app));
    // Within the 5 seconds it looks back (`READ_TO_MARGIN`), or the test proves nothing.
    assert!(now_ms() - asked < 5_000, "the test ran within the margin");

    // More news than the listener keeps: it falls behind and catches up from its place.
    let filler = events(&h.app, &run).into_iter().find(|e| e.kind.as_str() == "run.created").unwrap();
    for _ in 0..50_000 {
        let _ = h.app.k.events.send(filler.clone());
    }
    let got = wait_team_messages(&h.app, 1).await;
    assert!(got[0].text.contains("用 A 还是 B？"), "{:?}", got[0].text);
    stop(&h.app).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A Loop's session waiting for an agent seat past the notice time is told in the conversation
/// once, in words of fact, and its end is not told; a consolidation waiting is not told at all.
#[tokio::test(flavor = "multi_thread")]
async fn a_loop_waiting_for_a_seat_is_told_and_a_consolidation_is_not() {
    let h = harness_with("steward-loop-seat", &[("lead", false), ("m1", true)], json!({ "T1": ["slow"] }), |c| {
        // Two seats, the lead's and T1's, which holds it at work.
        c.runs.max_running_runs = 1;
        c.sessions.max_agent_sessions = 2;
        c.sessions.wait_notice_after = Duration::from_millis(500);
    });
    with_steward(&h, true);
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 works", |e| {
        e.iter().any(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T1"))
    })
    .await;

    // A consolidation of the project waits for a seat: nothing is told of it.
    janus_solos::testkit::write_memory(&h.app.k.db, "ws", "m-a", "测试命令");
    let tidy = h.app.solos.consolidate("ws").await.unwrap();
    let view = h
        .app
        .solos
        .create_loop(
            "ws",
            janus_solos::testkit::loop_input(
                &h.app.solos,
                json!({ "prompt": "看看有什么新 issue", "schedule": { "cron": "0 3 * * *" }, "wakeNow": true }),
            ),
        )
        .await;
    let solo = view.unwrap()["solo"].as_str().unwrap().to_string();
    let told = wait_note(&h.app, TeamMessageKind::SeatWait).await;
    let t = h.app.k.db.team_message(&told.id).unwrap().unwrap();
    assert_eq!(t.run, solo, "the Loop's wait, not another: {}", told.text);
    let (head, body) = told.text.split_once('\n').unwrap();
    assert!(head.starts_with("「ws」项目 · 等空位 · "), "{}", told.text);
    assert!(body.contains("等 Agent 空位") && body.ends_with("详情在 Mac 上的值班页。"), "{body}");
    assert!(!told.text.contains("卡住"), "facts only: {}", told.text);
    let card = h.app.steward.steward_view(Lang::Zh, None).unwrap()["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == told.id.as_str())
        .unwrap()["parts"]
        .clone();
    assert_eq!((card["solo"].as_str(), card["open"].as_str()), (Some(solo.as_str()), Some("打开值班")), "{card}");
    // The inbox has it as a run's wait.
    let inbox = h.app.holding.inbox(Lang::Zh, now_ms()).unwrap();
    let entry = inbox.pending.iter().find(|e| e.run == solo).expect("the Loop's wait is in the inbox");
    assert_eq!(entry.kind.as_str(), "seat_wait");
    assert!(body.starts_with(&entry.title), "{body}");
    assert!(!inbox.pending.iter().any(|e| e.run == tidy), "a consolidation's wait is not in the inbox");
    assert!(
        !events(&h.app, &tidy).iter().any(|e| e.kind.as_str() == "member.seat_waited"),
        "a consolidation's wait is not watched"
    );

    // The seats free up: the wait ends, and its end is not told.
    act(&h, &run, json!({ "type": "cancel" }));
    wait_until(&h.app, &solo, "the Loop has its seat", |e| {
        e.iter().any(|e| e.kind.as_str() == "member.seat_waited" && e.data.as_ref().unwrap()["resolved"] == true)
    })
    .await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let waits: Vec<_> = team_messages(&h.app)
        .into_iter()
        .filter(|m| h.app.k.db.team_message(&m.id).unwrap().is_some_and(|t| t.run == solo))
        .collect();
    assert_eq!(waits.len(), 1, "once a wait: {waits:?}");
    let _ = std::fs::remove_dir_all(&h.dir);
}
