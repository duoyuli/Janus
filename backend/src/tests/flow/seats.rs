//! Flow tests of agent seats and parking (`seats`, `parking.rs`).

use super::*;
use janus_base::lang::Lang;
use janus_base::testkit::system::ASKED_TO_END;
use janus_model::chat::NewChat;
use janus_model::who::One;
use janus_session::action::ActionReply;
use janus_view::Layout;

fn parked(evs: &[Event], why: &str) -> bool {
    evs.iter().any(|e| e.kind.as_str() == "session.parked" && e.data.as_ref().is_some_and(|d| d["reason"] == why))
}

async fn chat(h: &Harness, text: &str) -> String {
    let id = h.app.solos.create_chat(NewChat { who: One::Employee("m1".into()), ..NewChat::default() }).await.unwrap();
    act(h, &id, json!({ "type": "message", "member": "lead", "text": text }));
    wait_until(&h.app, &id, "the reply", |e| replied(e, text)).await;
    id
}

async fn gone(h: &Harness, id: &str) {
    for _ in 0..200 {
        if !h.app.holding.live(id) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{id} stayed in memory after it was parked");
}

/// A chat stays open however long it is idle, so its controls stay while the person looks at it
/// (issue #12); chats are limited by `max_open_chats` instead.
#[tokio::test(flavor = "multi_thread")]
async fn an_idle_chat_stays_open() {
    let h = harness_with("seats-idle", &[("lead", false), ("m1", true)], json!({}), |c| {
        c.sessions.idle_after = Duration::from_millis(300);
    });
    let id = chat(&h, "你好").await;
    tokio::time::sleep(Duration::from_millis(1200)).await;
    assert!(!has(&events(&h.app, &id), "session.parked"), "past the idle time, the chat is still open");
    assert_eq!(status(&h.app, &id), "running");
    assert_eq!(janus_model::testkit::seats_taken(&h.app.sessions.seats), 1);
}

async fn open(h: &Harness, id: &str) -> Result<ActionReply, Refused> {
    h.app.holding.request_action(id, &req(json!({ "type": "open" }))).await
}

fn parks(h: &Harness, id: &str, why: &str) -> usize {
    events(&h.app, id)
        .iter()
        .filter(|e| e.kind.as_str() == "session.parked" && e.data.as_ref().is_some_and(|d| d["reason"] == why))
        .count()
}

/// Beyond `max_open_chats`, the chat used longest ago closes; opening a closed chat opens its
/// session again without a message, and opening an open one counts as using it.
#[tokio::test(flavor = "multi_thread")]
async fn chats_beyond_the_limit_close_the_one_used_longest_ago() {
    let h = harness_with("seats-chats", &[("lead", false), ("m1", true)], json!({}), |c| {
        c.sessions.max_open_chats = 2;
    });
    let a = chat(&h, "一").await;
    let b = chat(&h, "二").await;
    let c = chat(&h, "三").await;
    wait_until(&h.app, &a, "the chat used longest ago closed", |e| parked(e, "chats")).await;
    gone(&h, &a).await;
    assert_eq!(status(&h.app, &a), "interrupted", "a closed chat reads as closed");
    assert_eq!((parks(&h, &b, "chats"), parks(&h, &c, "chats")), (0, 0), "only as many as needed");

    // Opened in the app: its session opens again with nothing sent, and now b is the oldest.
    assert!(open(&h, &a).await.is_ok());
    wait_until(&h.app, &b, "b closed for a", |e| parked(e, "chats")).await;
    wait_until(&h.app, &a, "a open again", |e| {
        e.iter()
            .rev()
            .find(|x| x.kind.as_str() == "member.status")
            .is_some_and(|x| x.data.as_ref().is_some_and(|d| d["status"] == "waiting_for_input"))
    })
    .await;
    assert_eq!(status(&h.app, &a), "running");
    let said = events(&h.app, &a).iter().filter(|e| e.kind.as_str() == "user.message").count();
    assert_eq!(said, 1, "opening it sent nothing: the one message is the first");
    gone(&h, &b).await;

    // Looking at c makes it the one used last: when b opens again, a is the one to close.
    tokio::time::sleep(Duration::from_millis(30)).await;
    assert!(open(&h, &c).await.is_ok());
    let message = json!({ "type": "message", "member": "lead", "text": "还在吗" });
    assert!(h.app.holding.request_action(&b, &req(message)).await.is_ok(), "a message opens a closed chat too");
    wait_until(&h.app, &b, "the reply after reopening", |e| replied(e, "还在吗")).await;
    wait_until(&h.app, &a, "a closed again", |e| e.iter().filter(|x| x.kind.as_str() == "session.parked").count() == 2)
        .await;
    assert_eq!(parks(&h, &c, "chats"), 0, "the chat just looked at stays open");
}

/// A chat at work is not closed for the limit: the one just opened goes over it, and the oldest
/// idle one closes once the busy one ends its turn.
#[tokio::test(flavor = "multi_thread")]
async fn a_busy_chat_stays_open_over_the_limit() {
    let h = harness_with("seats-busy", &[("lead", false), ("m1", true)], json!({}), |c| {
        c.sessions.max_open_chats = 1;
    });
    let busy =
        h.app.solos.create_chat(NewChat { who: One::Employee("m1".into()), ..NewChat::default() }).await.unwrap();
    act(&h, &busy, json!({ "type": "message", "member": "lead", "text": "[slow] 想一想" }));
    // Under way once its prompt went in: the message is routed before, while the session opens.
    wait_until(&h.app, &busy, "the slow turn under way", |e| {
        e.iter()
            .any(|x| x.kind.as_str() == "session.prompt" && x.data.as_ref().is_some_and(|d| d["channel"] == "followup"))
    })
    .await;
    let other = chat(&h, "二").await;
    assert_eq!(parks(&h, &busy, "chats"), 0, "a chat at work is never closed for the limit");
    assert_eq!(parks(&h, &other, "chats"), 0, "nor the one just opened: both stay, over the limit");
    assert_eq!(janus_model::testkit::seats_taken(&h.app.sessions.seats), 2);

    act(&h, &busy, json!({ "type": "interrupt", "member": "lead" }));
    wait_until(&h.app, &other, "the idle one closed once the busy one was done", |e| parked(e, "chats")).await;
    assert_eq!(parks(&h, &busy, "chats"), 0);
}

/// Only a chat opens this way: a goal run is refused, a missing run is not found, and a stopped
/// chat stays stopped.
#[tokio::test(flavor = "multi_thread")]
async fn only_a_chat_that_can_go_on_opens() {
    let h = harness_with("seats-open", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }), |_| {});
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    assert!(matches!(open(&h, &run).await, Err(Refused::Invalid(_))), "a goal run does not open this way");
    assert!(matches!(open(&h, "r-missing").await, Err(Refused::NotFound)));

    let id = chat(&h, "你好").await;
    act(&h, &id, json!({ "type": "cancel" }));
    gone(&h, &id).await;
    assert_eq!(status(&h.app, &id), "cancelled");
    let before = events(&h.app, &id).len();
    assert!(open(&h, &id).await.is_ok(), "opening a stopped chat is not an error");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!h.app.holding.live(&id) && status(&h.app, &id) == "cancelled", "a stopped chat stays stopped");
    assert_eq!(events(&h.app, &id).len(), before, "nothing happened to it");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What chat `id`'s page reads: whether its conversation takes a message, and whether it can be
/// continued.
fn page(h: &Harness, id: &str) -> (bool, bool) {
    let view = h.app.pages.record_view(id, None, Lang::Zh, Layout::default()).unwrap().unwrap();
    let view = serde_json::to_value(view).unwrap();
    (view["sessions"]["member:lead"]["mode"]["enabled"] == true, view["actions"]["resumeRun"]["ok"] == true)
}

/// A chat that stopped, closed for a seat or cancelled, stays in memory from its last event and
/// status until its agent has exited; the global stream tells of it again once it left, so the
/// clients read it as it is then: a closed chat can be continued only from then on. A cancelled
/// one takes no message from the moment it is cancelled. Where agents are ended at once there is no
/// while to look at in between, only what is told before and after it.
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_chat_is_told_again_once_it_leaves_memory() {
    let h = harness_with("seats-relisted", &[("lead", false), ("m1", true)], json!({}), |c| {
        c.sessions.max_open_chats = 1;
    });
    let a = chat(&h, "一").await;
    let mut notices = Notices::new(&h.app);
    hold_exit(&h, true);
    let b = chat(&h, "二").await;
    told(&h.app, &mut notices, &a, 1, "a closed for b").await;
    assert!(parked(&events(&h.app, &a), "chats") && status(&h.app, &a) == "interrupted");
    if ASKED_TO_END {
        assert!(h.app.holding.live(&a) && !page(&h, &a).1, "its agent still exiting, a cannot be continued yet");
    }
    hold_exit(&h, false);
    told(&h.app, &mut notices, &a, 2, "a out of memory").await;
    assert!(!h.app.holding.live(&a) && page(&h, &a).1, "told once it left: a can be continued");

    let before = notices.of(&b);
    hold_exit(&h, true);
    act(&h, &b, json!({ "type": "cancel" }));
    told(&h.app, &mut notices, &b, before + 1, "b cancelled").await;
    assert_eq!(status(&h.app, &b), "cancelled");
    assert!(h.app.holding.live(&b) || !ASKED_TO_END, "its agent still exiting");
    assert_eq!(page(&h, &b), (false, false), "b is stopped, its agent exiting or gone");
    hold_exit(&h, false);
    told(&h.app, &mut notices, &b, before + 2, "b out of memory").await;
    assert!(!h.app.holding.live(&b) && page(&h, &b) == (false, false), "told once it left: b stays stopped");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// With every seat taken, a new session waits and says so; the idlest session is parked for it,
/// and a busy one is not.
#[tokio::test(flavor = "multi_thread")]
async fn a_full_house_parks_the_idlest_session() {
    let h = harness_with("seats-full", &[("lead", false), ("m1", true)], json!({}), |c| {
        c.runs.max_running_runs = 1;
        c.sessions.max_agent_sessions = 2;
        c.sessions.idle_after = Duration::from_secs(3600);
    });
    assert_eq!(h.app.sessions.seats.cap(), 2);
    let first = chat(&h, "一").await;
    let second = chat(&h, "二").await;
    assert_eq!(janus_model::testkit::seats_taken(&h.app.sessions.seats), 2);
    let third = chat(&h, "三").await;
    assert!(parked(&events(&h.app, &first), "full"), "the idlest gave its seat up");
    assert!(!has(&events(&h.app, &second), "session.parked"), "only as many as needed");
    assert!(
        events(&h.app, &third).iter().any(|e| e.kind.as_str() == "member.status"
            && e.data.as_ref().is_some_and(|d| d["status"] == "waiting_for_seat")),
        "the waiting session says it waits for a seat"
    );
    gone(&h, &first).await;
    assert_eq!(janus_model::testkit::seats_taken(&h.app.sessions.seats), 2);
}

/// Never fewer seats than working goal runs plus one, so working leads cannot hold every seat
/// their collaborators wait for.
#[test]
fn working_leads_never_take_every_seat() {
    let dir = janus_base::testkit::scratch::dir("working_leads_never_take_every_seat");
    let app = test_app_with(&dir, |c| {
        c.runs.max_running_runs = 8;
        c.sessions.max_agent_sessions = 3;
    });
    assert_eq!(app.sessions.seats.cap(), 9);
}

/// A goal's lead is not parked while the goal is worked on, however long it waits for its collaborators;
/// once delivered and idle it is, keeps the run's status, and a message opens it again.
#[tokio::test(flavor = "multi_thread")]
async fn a_goal_lead_is_parked_only_after_delivery() {
    let h = harness_with("seats-goal", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }), |c| {
        c.sessions.idle_after = Duration::from_millis(300);
    });
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    tokio::time::sleep(Duration::from_millis(900)).await;
    assert!(!has(&events(&h.app, &run), "session.parked"), "the lead works on its goal, past the idle time");
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    wait_until(&h.app, &run, "the delivered lead parked", |e| parked(e, "idle")).await;
    gone(&h, &run).await;
    assert_eq!(status(&h.app, &run), "delivered", "parking keeps a goal's status");

    let message = json!({ "type": "message", "member": "lead", "text": "结果是什么？" });
    assert!(h.app.holding.request_action(&run, &req(message)).await.is_ok());
    wait_until(&h.app, &run, "the lead answers again", |e| {
        e.iter().filter(|x| x.kind.as_str() == "member.message").count() >= 2
    })
    .await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A message to a chat closing to free its seat waits for it to leave memory, then opens it
/// anew: it is never handed the closing one, and it goes on as soon as that one is gone.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_to_a_closing_chat_waits_for_it_to_go() {
    let h = harness("seats-closing", &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h, "你好").await;
    let closing = h.app.solos.solo(&id).unwrap();
    closing.hub.st.lock().unwrap().main.park();
    let app = h.app.clone();
    let reopen = {
        let id = id.clone();
        tokio::spawn(async move { app.solos.resume_solo(&id).await })
    };
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!reopen.is_finished(), "it waits while the chat closes");
    let conns: Vec<_> = closing.hub.st.lock().unwrap().sessions.drain().map(|(_, s)| s.conn).collect();
    for c in conns {
        c.kill().await;
    }
    h.app.solos.registry.remove(&id);
    let reopened = tokio::time::timeout(Duration::from_secs(5), reopen).await.expect("woken once it left").unwrap();
    assert!(!Arc::ptr_eq(&reopened.unwrap(), &closing), "a new Solo, not the closing one");
}

/// A goal run's session that waits for a seat past the notice time is told to the person once,
/// as an entry of the inbox naming the subtask and its member, which goes with the run.
#[tokio::test(flavor = "multi_thread")]
async fn a_long_wait_for_a_seat_is_told_once() {
    let h = harness_with(
        "seats-wait",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["slow"], "T2": ["slow"] }),
        |c| {
            c.runs.max_running_runs = 1;
            c.sessions.max_agent_sessions = 2;
            c.sessions.wait_notice_after = Duration::from_millis(500);
        },
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m2", json!({}))])).await;
    let waited = |e: &[Event]| e.iter().filter(|e| e.kind.as_str() == "member.seat_waited").count();
    wait_until(&h.app, &run, "a subtask told it waits for a seat", |e| waited(e) > 0).await;
    tokio::time::sleep(Duration::from_millis(1200)).await;
    let evs = events(&h.app, &run);
    assert_eq!(waited(&evs), 1, "once a wait");
    let told = evs.iter().find(|e| e.kind.as_str() == "member.seat_waited").unwrap();
    let subtask = told.subtask.clone().unwrap();
    assert_eq!(told.to.as_deref(), Some("user"));
    assert_eq!(told.data.as_ref().unwrap()["seats"], 2);
    let inbox = h.app.holding.inbox(janus_base::lang::Lang::Zh, now_ms()).unwrap();
    let entry = inbox.pending.iter().find(|e| e.kind.as_str() == "seat_wait").expect("the wait is in the inbox");
    let member = if subtask == "T1" { "m1" } else { "m2" };
    assert!(entry.title.starts_with(&format!("{member}（{subtask}）等 Agent 空位 ")), "{}", entry.title);
    assert_eq!(entry.text, "同时开着的 Agent 进程最多 2 个，都占着");
    assert!(entry.can_wait && entry.run == run);
    act(&h, &run, json!({ "type": "cancel" }));
    wait_status(&h.app, &run, "cancelled").await;
    assert!(!h.app.holding.inbox(janus_base::lang::Lang::Zh, now_ms()).unwrap().pending.iter().any(|e| e.run == run));
    let _ = std::fs::remove_dir_all(&h.dir);
}
