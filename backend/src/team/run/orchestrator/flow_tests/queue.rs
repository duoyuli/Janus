//! The dispatch queue: goal runs wait for a free slot, in the order they were made; a queued run
//! only starts or is cancelled; a paused run gives its slot away; the queue survives a restart.

use super::*;
use crate::team::run::store::RunsDb;
use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;
use janus_view::Layout;

async fn new_run(app: &Arc<App>, goal: &str) -> String {
    app.runs.create_run(NewRun { goal: goal.into(), team: "ws".into(), ..Default::default() }).await.unwrap()
}

async fn wait_live(app: &App, run: &str) {
    for _ in 0..300 {
        if app.runs.run(run).is_some_and(|r| r.hub.st.lock().unwrap().status == RecordStatus::Running) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{run} did not start: {}", status(app, run));
}

#[tokio::test(flavor = "multi_thread")]
async fn goal_runs_wait_for_a_free_slot_in_order() {
    let h = harness("queue", &[("lead", false), ("m1", false)], json!({}));
    let app = served_app(&h.dir, |c| c.runs.max_running_runs = 1);

    // The first run takes the one slot and is set up before create_run returns.
    let first = new_run(&app, "第一个").await;
    assert!(app.runs.run(&first).is_some(), "a run with a free slot starts at once");
    wait_live(&app, &first).await;

    // The next ones wait, with nothing of them started: no worktree, no members, no session.
    let second = new_run(&app, "第二个").await;
    let third = new_run(&app, "第三个").await;
    assert_eq!(status(&app, &second), "queued");
    assert!(app.runs.run(&second).is_none());
    assert!(!app.runs.worktree_dir(&second).exists(), "a queued run has no worktree yet");
    let queued = events(&app, &second);
    assert_eq!(queued.iter().map(|e| e.kind.as_str()).collect::<Vec<_>>(), ["run.queued"]);
    assert_eq!(queued[0].data.as_ref().unwrap()["goal"], "第二个");
    assert!(
        serde_json::to_value(app.k.db.record(&second).unwrap().unwrap()).unwrap()["snapshot"]["members"].is_null(),
        "no team snapshot while queued"
    );
    assert_eq!(app.k.db.queued_runs().unwrap(), [second.clone(), third.clone()], "oldest first");

    // A queued run can only start now or be cancelled, and the clients read the same rule from
    // its view; the run at work is paused or stopped, not deleted.
    let ok = |run: &str| -> Vec<&'static str> {
        let view = app.record_view(run, None, Lang::En, Layout::default()).unwrap().unwrap();
        view.actions.iter().filter(|(_, a)| a.ok).map(|(op, _)| *op).collect()
    };
    assert_eq!(ok(&second), ["cancel", "delete", "start"]);
    assert_eq!(ok(&first), ["cancel", "pause"], "it is not paused, so it does not resume");
    let view = app.record_view(&first, None, Lang::En, Layout::default()).unwrap().unwrap();
    assert_eq!(view.actions["delete"].why.as_deref(), Some("This run is still at work; stop it before deleting it"));
    let listed = app.listed(vec![app.k.db.record(&first).unwrap().unwrap()], Lang::Zh).unwrap();
    assert!(!listed[0].delete.ok, "the run list says the same");
    // A list shows the snapshot's team and who its members are, not each member's setup.
    let full = app.k.db.record(&first).unwrap().unwrap().snapshot;
    let shown = &listed[0].row.snapshot;
    assert_eq!(shown["team"]["id"], full["team"]["id"]);
    let named = app.library.teams().unwrap().into_iter().find(|w| Some(&w.id) == listed[0].team.as_ref());
    assert_eq!(listed[0].team_name, named.map(|w| w.name), "the row names its team for the web client");
    assert!(listed[0].team_name.as_deref().is_some_and(|n| !n.is_empty()));
    assert_eq!(shown["members"].as_array().map(Vec::len), full["members"].as_array().map(Vec::len));
    let keys: Vec<&String> = shown["members"][0].as_object().unwrap().keys().collect();
    assert!(
        keys.iter().all(|k| ["id", "name", "employee", "color", "initials", "lead"].contains(&k.as_str())),
        "{keys:?}"
    );
    assert!(full["members"][0].as_object().unwrap().len() > keys.len(), "the record keeps the whole member");
    let queued = app.listed(vec![app.k.db.record(&second).unwrap().unwrap()], Lang::En).unwrap();
    assert_eq!((queued[0].title.as_str(), queued[0].label.text.as_str()), ("第二个", "Queued · #1"));
    assert_eq!(app.listed(vec![app.k.db.record(&first).unwrap().unwrap()], Lang::Zh).unwrap()[0].label.text, "干活中");
    // At work is the running one, not the one still waiting for a slot: lists and views agree.
    assert!(listed[0].at_work && !queued[0].at_work);
    assert!(view.at_work && !app.record_view(&second, None, Lang::En, Layout::default()).unwrap().unwrap().at_work);
    let talk = app.request_action(&second, &req(json!({ "type": "message", "text": "你好" }))).await;
    assert!(matches!(talk, Err(Refused::Conflict(_))), "a queued run has no one to talk to");
    app.request_action(&third, &req(json!({ "type": "cancel" }))).await.map_err(|e| format!("{e:?}")).unwrap();
    assert_eq!(status(&app, &third), "cancelled");
    assert!(has(&events(&app, &third), "run.cancelled"));
    let again = app.request_action(&third, &req(json!({ "type": "start" }))).await;
    assert!(matches!(again, Err(Refused::Conflict(_))), "a cancelled run does not start: the state moved on");

    // Pausing the working run frees its slot: the second one starts, with its members taken now.
    act_on(&app, &first, json!({ "type": "pause" }));
    wait_live(&app, &second).await;
    let started = serde_json::to_value(app.k.db.record(&second).unwrap().unwrap()).unwrap();
    assert!(started["snapshot"]["members"].is_array(), "the team is taken when the run starts");
    let log: Vec<String> = events(&app, &second).into_iter().map(|e| e.kind).collect();
    assert_eq!(log[..2], ["run.queued", "run.starting"], "leaving the queue is on record before the setup");
    assert!(log.contains(&"run.created".to_string()));

    // Resuming does not stop anyone: both work, and new runs wait until a slot is free again.
    act_on(&app, &first, json!({ "type": "resume" }));
    let fourth = new_run(&app, "第四个").await;
    assert_eq!(status(&app, &fourth), "queued");
    // The person may start one past the slots.
    app.request_action(&fourth, &req(json!({ "type": "start" }))).await.map_err(|e| format!("{e:?}")).unwrap();
    wait_live(&app, &fourth).await;

    // A queued run can be deleted; it leaves nothing behind.
    let fifth = new_run(&app, "第五个").await;
    assert_eq!(status(&app, &fifth), "queued");
    app.delete_record(&fifth).await.map_err(|e| format!("{e:?}")).unwrap();
    assert!(app.k.db.record(&fifth).unwrap().is_none());

    // The queue survives a restart: queued runs stay queued, working ones are interrupted.
    let sixth = new_run(&app, "第六个").await;
    for run in [&first, &second, &fourth] {
        act_on(&app, run, json!({ "type": "cancel" }));
    }
    // Cancelling frees the slots, so the sixth starts on its own; the seventh waits behind it.
    wait_live(&app, &sixth).await;
    let seventh = new_run(&app, "第七个").await;
    assert_eq!(status(&app, &seventh), "queued");
    // The process goes away, with the sixth's setup cut off.
    stop(&app).await;
    let restarted = served_app(&h.dir, |c| c.runs.max_running_runs = 1);
    restarted.runs.recover().unwrap();
    assert_eq!(status(&restarted, &sixth), "interrupted");
    assert_eq!(status(&restarted, &seventh), "queued");
    // The interrupted run goes on by itself and keeps its slot; the queued one waits behind it.
    restarted.runs.continue_after_restart();
    restarted.runs.pump();
    wait_live(&restarted, &sixth).await;
    assert_eq!(status(&restarted, &seventh), "queued");
    // Once it is stopped, the queued run gets the slot.
    act_on(&restarted, &sixth, json!({ "type": "cancel" }));
    wait_status(&restarted, &seventh, "running").await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// After a restart, a run whose recovery fails (its log takes no new event) does not keep the
/// service from starting: the other run is interrupted and goes on by itself, and the failed one
/// stays as it was, recovered at the next start.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_cannot_be_recovered_does_not_hold_up_the_others() {
    let h = harness("queue-recover-one", &[("lead", false), ("m1", false)], json!({}));
    let app = served_app(&h.dir, |c| c.runs.max_running_runs = 2);
    let first = new_run(&app, "记不下来").await;
    let second = new_run(&app, "照常继续").await;
    wait_live(&app, &first).await;
    wait_live(&app, &second).await;
    stop(&app).await;
    let restarted = served_app(&h.dir, |c| c.runs.max_running_runs = 2);
    restarted
        .k
        .db
        .conn()
        .execute_batch(&format!(
            "CREATE TRIGGER no_events BEFORE INSERT ON events WHEN NEW.record_id = '{first}'
             BEGIN SELECT RAISE(ABORT, 'disk full'); END;"
        ))
        .unwrap();
    restarted.runs.recover().unwrap();
    assert_eq!(status(&restarted, &first), "running", "left as it was");
    assert_eq!(status(&restarted, &second), "interrupted");
    restarted.runs.continue_after_restart();
    restarted.runs.pump();
    wait_live(&restarted, &second).await;
    assert!(restarted.runs.run(&first).is_none(), "not continued without its record");

    // The next start recovers it.
    stop(&restarted).await;
    let again = served_app(&h.dir, |c| c.runs.max_running_runs = 2);
    again.k.db.conn().execute_batch("DROP TRIGGER no_events;").unwrap();
    again.runs.recover().unwrap();
    assert_eq!(status(&again, &first), "interrupted");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A person's action on a live run of `app`.
fn act_on(app: &Arc<App>, run: &str, a: Value) {
    app.runs.action(&app.runs.run(run).unwrap(), &action_of(a)).unwrap();
}

/// A run taken off the queue whose setup never finished (the service stopped, its agent could not
/// run) has no snapshot to continue from: after a restart it is back in its place, and once it
/// failed to start, continuing it queues it again.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_never_got_set_up_queues_again() {
    let h = harness("queue-requeue", &[("lead", false), ("m1", false)], json!({}));
    let app = served_app(&h.dir, |c| c.runs.max_running_runs = 1);
    let first = new_run(&app, "占着位置").await;
    let second = new_run(&app, "被领走但没准备好").await;
    // As if a pump took it off the queue and the service stopped before its setup.
    app.k.db.set_run_status(&second, RecordStatus::Starting).unwrap();
    stop(&app).await;
    // Two slots after the restart: the first run goes on in one, the second may take the other.
    let restarted = served_app(&h.dir, |c| c.runs.max_running_runs = 2);
    restarted.runs.recover().unwrap();
    assert_eq!(status(&restarted, &first), "interrupted");
    assert_eq!(status(&restarted, &second), "queued", "back on the queue, not interrupted");
    // Its team's agent cannot run now: it fails to start, and stays failed. Broken before
    // continuing, whose own pump may take the run off the queue at once: broken after, the run
    // sometimes started with the agent that still worked and never failed.
    let mut agent = restarted.k.db.get_config(ConfigKind::Agent, "fake").unwrap().unwrap();
    agent["commandPath"] = json!("/nonexistent/claude-acp");
    restarted.k.db.put_config(ConfigKind::Agent, "fake", &agent, now_ms()).unwrap();
    let mut ws = restarted.k.db.get_config(ConfigKind::Team, "ws").unwrap().unwrap();
    ws["path"] = json!(h.dir.join("gone").to_string_lossy());
    restarted.k.db.put_config(ConfigKind::Team, "ws", &ws, now_ms()).unwrap();
    restarted.runs.continue_after_restart();
    assert!(has(&events(&restarted, &second), "run.requeued"));
    restarted.runs.pump();
    wait_status(&restarted, &second, "failed").await;
    let talk =
        restarted.request_action(&second, &req(json!({ "type": "message", "member": "lead", "text": "继续" }))).await;
    assert!(matches!(talk, Err(Refused::Conflict(_))), "nothing to talk to");
    // Continuing it puts it back on the queue.
    let mut ws = restarted.k.db.get_config(ConfigKind::Team, "ws").unwrap().unwrap();
    ws["path"] = json!(h.repo.canonicalize().unwrap().to_string_lossy());
    restarted.k.db.put_config(ConfigKind::Team, "ws", &ws, now_ms()).unwrap();
    restarted
        .request_action(&second, &req(json!({ "type": "resumeRun" })))
        .await
        .map_err(|e| format!("{e:?}"))
        .unwrap();
    wait_live(&restarted, &second).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What `run.interrupted` said a restart leaves the run to (`data.after`).
fn left_to(app: &App, run: &str) -> String {
    let log = events(app, run);
    let last = log.iter().rev().find(|e| e.kind == "run.interrupted").expect("interrupted");
    last.data.as_ref().unwrap()["after"].as_str().unwrap().to_string()
}

/// A pause ends when the run leaves running: one paused, then delivered and given new work, is
/// not paused when the service restarts, and goes on by itself.
#[tokio::test(flavor = "multi_thread")]
async fn a_pause_does_not_outlive_the_delivery_after_a_restart() {
    let h = harness("queue-pause-delivered", &[("lead", false), ("m1", false)], json!({}));
    let app = served_app(&h.dir, |_| {});
    let run = new_run(&app, "交付后又干活").await;
    wait_live(&app, &run).await;
    act_on(&app, &run, json!({ "type": "pause" }));
    stop(&app).await;
    let restarted = served_app(&h.dir, |_| {});
    for (kind, data) in [
        ("run.delivered", json!({ "summary": "交付" })),
        (
            "orchestration.accepted",
            json!({ "subtasks": [{ "id": "T9", "title": "追加", "member": "m1", "deps": [] }] }),
        ),
    ] {
        let e = json!({ "ts": now_ms(), "type": kind, "actor": "lead", "data": data });
        restarted.k.db.insert_event(&janus_agents::testkit::event_from_json(&run, &e)).unwrap();
    }
    restarted.runs.recover().unwrap();
    assert_eq!(left_to(&restarted, &run), "goes_on");
    stop(&restarted).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A restart does not leave goals waiting for someone to continue them: a working one goes on
/// by itself and takes its slot back before the queue hands it to a newer run; one the person
/// paused waits for them; and one that went on by itself and was cut off again before any agent
/// did anything waits too, so a run that brings the service down is not continued forever.
#[tokio::test(flavor = "multi_thread")]
async fn working_goals_go_on_by_themselves_after_a_restart() {
    let h = harness("queue-goes-on", &[("lead", false), ("m1", false)], json!({}));
    let app = served_app(&h.dir, |c| c.runs.max_running_runs = 1);
    let working = new_run(&app, "在做").await;
    wait_live(&app, &working).await;
    // Started by hand past the one slot, then paused by the person.
    let paused = new_run(&app, "暂停了").await;
    app.request_action(&paused, &req(json!({ "type": "start" }))).await.map_err(|e| format!("{e:?}")).unwrap();
    wait_live(&app, &paused).await;
    act_on(&app, &paused, json!({ "type": "pause" }));
    let queued = new_run(&app, "排着").await;
    assert_eq!(status(&app, &queued), "queued");

    // The process goes away (its runs stop writing before the restarted service writes).
    stop(&app).await;
    let restarted = served_app(&h.dir, |c| c.runs.max_running_runs = 1);
    restarted.runs.recover().unwrap();
    assert_eq!(status(&restarted, &working), "interrupted");
    assert_eq!(left_to(&restarted, &working), "goes_on");
    assert_eq!(left_to(&restarted, &paused), "paused");

    // The queue counts the continuing run as working while it is set up again.
    restarted.runs.continue_after_restart();
    restarted.runs.pump();
    wait_live(&restarted, &working).await;
    assert_eq!(status(&restarted, &queued), "queued", "the slot went back to the run that held it");
    assert_eq!(status(&restarted, &paused), "interrupted", "a paused run waits for the person");
    let log = events(&restarted, &working);
    let recovered = log.iter().rev().find(|e| e.kind == "run.recovered").unwrap();
    assert_eq!(recovered.actor, "janus");
    assert_eq!(recovered.data.as_ref().unwrap()["auto"], true);

    // Cut off again right after going on by itself, before any agent did anything.
    stop(&restarted).await;
    let again = served_app(&h.dir, |c| c.runs.max_running_runs = 1);
    again
        .k
        .db
        .insert_event(&janus_agents::testkit::event_from_json(
            &working,
            &json!({ "ts": now_ms(), "type": "run.recovered", "actor": "janus", "data": { "auto": true } }),
        ))
        .unwrap();
    again.runs.recover().unwrap();
    assert_eq!(left_to(&again, &working), "no_progress");
    again.runs.continue_after_restart();
    again.runs.pump();
    // With nothing continuing, the queued run gets the slot.
    wait_status(&again, &queued, "running").await;
    assert_eq!(status(&again, &working), "interrupted");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A goal run that waits on the queue past the notice time is told to the person once a spell, in
/// the inbox and the steward's conversation, by its events' times; one that has not waited that
/// long, or is at work, is not; once it starts, its entry goes.
#[tokio::test(flavor = "multi_thread")]
async fn a_long_wait_on_the_queue_is_told_once() {
    use crate::steward::store::teams::TeamMessageKind;
    let h = harness_with("queue-wait", &[("lead", false)], json!({}), |c| {
        c.runs.max_running_runs = 1;
        c.sessions.wait_notice_after = Duration::from_millis(800);
    });
    super::steward::steward(&h, "ask");
    let first = new_run(&h.app, "占着名额的").await;
    wait_live(&h.app, &first).await;
    let second = new_run(&h.app, "排队的").await;
    let told = |run: &str| events(&h.app, run).iter().filter(|e| e.kind.as_str() == "run.queue_waited").count();
    h.app.runs.watch_queue().unwrap();
    assert_eq!(told(&second), 0, "not waited long enough yet");
    tokio::time::sleep(Duration::from_millis(900)).await;
    h.app.runs.watch_queue().unwrap();
    h.app.runs.watch_queue().unwrap();
    assert_eq!((told(&second), told(&first)), (1, 0), "told once, and only of the queued run");
    let e = events(&h.app, &second).into_iter().find(|e| e.kind.as_str() == "run.queue_waited").unwrap();
    let d = e.data.unwrap();
    assert_eq!((d["ahead"].as_i64(), d["running"].as_i64(), d["maxRunning"].as_i64()), (Some(0), Some(1), Some(1)));

    let inbox = h.app.inbox(Lang::Zh, now_ms()).unwrap();
    let entry = inbox.pending.iter().find(|e| e.run == second).expect("the queued run is in the inbox");
    assert_eq!(entry.kind.as_str(), "queue_wait");
    assert!(entry.title.starts_with("排队 ") && entry.title.ends_with("还没开始"), "{}", entry.title);
    assert_eq!(entry.text, "在做的任务 1 个，最多同时做 1 个；排在它前面的 0 个");
    assert!(entry.can_wait && entry.label == "还在排队");
    let en = h.app.inbox(Lang::En, now_ms()).unwrap();
    let entry_en = en.pending.iter().find(|e| e.run == second).unwrap();
    assert!(entry_en.title.starts_with("Queued for ") && entry_en.title.ends_with(", not started yet"));
    let note = super::steward::wait_note(&h.app, TeamMessageKind::Queued).await;
    assert!(note.text.starts_with("「ws」团队 · 还在排队 · 排队的\n排队 "), "{}", note.text);
    assert!(note.text.contains(&entry.text), "{}", note.text);

    // Started: its entry goes, and it is not told again.
    assert!(h.app.request_action(&second, &req(json!({ "type": "start" }))).await.is_ok());
    wait_live(&h.app, &second).await;
    assert!(!h.app.inbox(Lang::Zh, now_ms()).unwrap().pending.iter().any(|e| e.kind.as_str() == "queue_wait"));
    tokio::time::sleep(Duration::from_millis(900)).await;
    h.app.runs.watch_queue().unwrap();
    assert_eq!(told(&second), 1);
    for run in [&first, &second] {
        act(&h, run, json!({ "type": "cancel" }));
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The wait on the queue is timed by the run's own events, so a restart neither starts the clock
/// again nor tells it twice: queued 29 minutes ago is not told, 31 minutes ago is, at once; a run
/// put back on the queue since is timed from then.
#[test]
fn a_wait_on_the_queue_is_timed_by_its_events() {
    use janus_model::record::status::RunOrigin;
    let dir = janus_base::testkit::scratch::dir("a_wait_on_the_queue_is_timed_by_its_events");
    let app = test_app_with(&dir, |_| {});
    assert_eq!(
        app.sessions.cfg.wait_notice_after,
        Duration::from_secs(30 * 60),
        "half an hour unless a test shortens it"
    );
    let origin = crate::team::run::store::OriginRow { origin: RunOrigin::User, loop_id: None, key: None, source: None };
    let queue = |id: &str, minutes_ago: i64| {
        let mut e =
            ev(EventKind::RunQueued, Actor::User, "排队").data(json!({ "goal": id })).into_event(id, LogOwner::Run);
        e.ts = now_ms() - minutes_ago * 60_000;
        app.k.db.insert_queued_run(id, "/tmp", &json!({}), &origin, &e).unwrap();
    };
    queue("r-29", 29);
    queue("r-31", 31);
    queue("r-back", 50);
    let mut back = ev(EventKind::RunRequeued, Actor::Janus, "重新排队").into_event("r-back", LogOwner::Run);
    back.ts = now_ms() - 5 * 60_000;
    app.k.db.insert_event(&back).unwrap();
    let told = |id: &str| app.k.db.events_of(id, EventKind::RunQueueWaited, 0).unwrap();
    app.runs.watch_queue().unwrap();
    app.runs.watch_queue().unwrap();
    assert!(told("r-29").is_empty(), "29 minutes is not long yet");
    assert!(told("r-back").is_empty(), "back on the queue 5 minutes ago: a new spell");
    let once = told("r-31");
    assert_eq!(once.len(), 1, "told once however often it looks");
    assert!(once[0].data.as_ref().unwrap()["waitedMs"].as_i64().unwrap() >= 31 * 60_000);
    assert_eq!(once[0].to.as_deref(), Some("user"));
    let _ = std::fs::remove_dir_all(&dir);
}
