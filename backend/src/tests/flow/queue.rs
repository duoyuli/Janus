//! The dispatch queue: goal runs wait for a free slot, in the order they were made; a queued run
//! only starts or is cancelled; a paused run gives its slot away; the queue survives a restart.

use super::*;
use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;
use janus_runs::store::RunsDb;
use janus_view::Layout;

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
        "no project snapshot while queued"
    );
    assert_eq!(app.k.db.queued_runs().unwrap(), [second.clone(), third.clone()], "oldest first");

    // A queued run can only start now, get another team or be cancelled, and the clients read the same rule from
    // its view; the run at work is paused or stopped, not deleted.
    let ok = |run: &str| -> Vec<&'static str> {
        let view = app.pages.record_view(run, None, Lang::En, Layout::default()).unwrap().unwrap();
        view.actions.iter().filter(|(_, a)| a.ok).map(|(op, _)| *op).collect()
    };
    assert_eq!(ok(&second), ["cancel", "crew", "delete", "start"]);
    assert_eq!(ok(&first), ["cancel", "crew", "pause"], "it is not paused, so it does not resume");
    let view = app.pages.record_view(&first, None, Lang::En, Layout::default()).unwrap().unwrap();
    assert_eq!(view.actions["delete"].why.as_deref(), Some("This run is still at work; stop it before deleting it"));
    let listed = app.holding.listed(vec![app.k.db.record(&first).unwrap().unwrap()], Lang::Zh).unwrap();
    assert!(!listed[0].delete.ok, "the run list says the same");
    // A row shows the snapshot's project and who does the work, not each member's setup.
    let full = app.k.db.record(&first).unwrap().unwrap().snapshot;
    let shown = &listed[0].row.snapshot;
    assert_eq!(shown["project"]["id"], full["project"]["id"]);
    let named = app.library.projects().unwrap().into_iter().find(|w| Some(&w.id) == listed[0].project.as_ref());
    assert_eq!(listed[0].project_name, named.map(|w| w.name));
    assert!(listed[0].project_name.as_deref().is_some_and(|n| !n.is_empty()));
    assert!(shown["members"].is_null(), "{shown}");
    let lead = full["members"].as_array().unwrap().iter().find(|m| m["lead"] == true).unwrap();
    assert_eq!(listed[0].people.len(), full["members"].as_array().unwrap().len());
    assert_eq!(json!(listed[0].people[0].name), lead["name"], "the lead comes first");
    let queued = app.holding.listed(vec![app.k.db.record(&second).unwrap().unwrap()], Lang::En).unwrap();
    assert_eq!((queued[0].title.as_str(), queued[0].label.text.as_str()), ("第二个", "Queued · #1"));
    assert_eq!(
        app.holding.listed(vec![app.k.db.record(&first).unwrap().unwrap()], Lang::Zh).unwrap()[0].label.text,
        "干活中"
    );
    // At work is the running one, not the one still waiting for a slot: lists and views agree.
    assert!(listed[0].at_work && !queued[0].at_work);
    assert!(
        view.at_work && !app.pages.record_view(&second, None, Lang::En, Layout::default()).unwrap().unwrap().at_work
    );
    let talk = app.holding.request_action(&second, &req(json!({ "type": "message", "text": "你好" }))).await;
    assert!(matches!(talk, Err(Refused::Conflict(_))), "a queued run has no one to talk to");
    app.holding.request_action(&third, &req(json!({ "type": "cancel" }))).await.map_err(|e| format!("{e:?}")).unwrap();
    assert_eq!(status(&app, &third), "cancelled");
    assert!(has(&events(&app, &third), "run.cancelled"));
    let again = app.holding.request_action(&third, &req(json!({ "type": "start" }))).await;
    assert!(matches!(again, Err(Refused::Conflict(_))), "a cancelled run does not start: the state moved on");

    // Pausing the working run frees its slot: the second one starts, with its members taken now.
    act_on(&app, &first, json!({ "type": "pause" }));
    wait_live(&app, &second).await;
    let started = serde_json::to_value(app.k.db.record(&second).unwrap().unwrap()).unwrap();
    assert!(started["snapshot"]["members"].is_array(), "the project is taken when the run starts");
    let log: Vec<String> = events(&app, &second).into_iter().map(|e| e.kind).collect();
    assert_eq!(log[..2], ["run.queued", "run.starting"], "leaving the queue is on record before the setup");
    assert!(log.contains(&"run.created".to_string()));

    // Resuming does not stop anyone: both work, and new runs wait until a slot is free again.
    act_on(&app, &first, json!({ "type": "resume" }));
    let fourth = new_run(&app, "第四个").await;
    assert_eq!(status(&app, &fourth), "queued");
    // The person may start one past the slots.
    app.holding.request_action(&fourth, &req(json!({ "type": "start" }))).await.map_err(|e| format!("{e:?}")).unwrap();
    wait_live(&app, &fourth).await;

    // A queued run can be deleted; it leaves nothing behind.
    let fifth = new_run(&app, "第五个").await;
    assert_eq!(status(&app, &fifth), "queued");
    app.holding.delete_record(&fifth).await.map_err(|e| format!("{e:?}")).unwrap();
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
    restarted.recover().unwrap();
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
    app.holding.request_action(&paused, &req(json!({ "type": "start" }))).await.map_err(|e| format!("{e:?}")).unwrap();
    wait_live(&app, &paused).await;
    act_on(&app, &paused, json!({ "type": "pause" }));
    let queued = new_run(&app, "排着").await;
    assert_eq!(status(&app, &queued), "queued");

    // The process goes away (its runs stop writing before the restarted service writes).
    stop(&app).await;
    let restarted = served_app(&h.dir, |c| c.runs.max_running_runs = 1);
    restarted.recover().unwrap();
    assert_eq!(status(&restarted, &working), "interrupted");
    assert_eq!(left_to(&restarted, &working), "goes_on");
    assert_eq!(left_to(&restarted, &paused), "paused");
    // The pause is the person's own: nothing asks for it, and the lists still say it is paused.
    let inbox = restarted.holding.inbox(Lang::Zh, now_ms()).unwrap();
    let asking: Vec<_> = inbox.pending.iter().map(|e| (e.run.as_str(), e.kind.as_str())).collect();
    assert!(asking.iter().all(|(run, _)| *run != paused), "{asking:?}");
    let label = |id: &str| {
        let row = restarted.k.db.record(id).unwrap().unwrap();
        restarted.holding.row_label(&row, Lang::Zh).text
    };
    assert_eq!((label(&paused).as_str(), label(&working).as_str()), ("已暂停", "已中断"));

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
    again.recover().unwrap();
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
    use janus_steward::store::projects::TeamMessageKind;
    let h = harness_with("queue-wait", &[("lead", false)], json!({}), |c| {
        c.runs.max_running_runs = 1;
        c.sessions.wait_notice_after = Duration::from_millis(800);
    });
    super::steward::with_steward(&h);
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

    let inbox = h.app.holding.inbox(Lang::Zh, now_ms()).unwrap();
    let entry = inbox.pending.iter().find(|e| e.run == second).expect("the queued run is in the inbox");
    assert_eq!(entry.kind.as_str(), "queue_wait");
    assert!(entry.title.starts_with("排队 ") && entry.title.ends_with("还没开始"), "{}", entry.title);
    assert_eq!(entry.text, "在做的任务 1 个，最多同时做 1 个；排在它前面的 0 个");
    assert!(entry.can_wait && entry.label == "还在排队");
    let en = h.app.holding.inbox(Lang::En, now_ms()).unwrap();
    let entry_en = en.pending.iter().find(|e| e.run == second).unwrap();
    assert!(entry_en.title.starts_with("Queued for ") && entry_en.title.ends_with(", not started yet"));
    let note = super::steward::wait_note(&h.app, TeamMessageKind::Queued).await;
    assert!(note.text.starts_with("「ws」项目 · 还在排队 · 排队的\n排队 "), "{}", note.text);
    assert!(note.text.contains(&entry.text), "{}", note.text);

    // Started: its entry goes, and it is not told again.
    assert!(h.app.holding.request_action(&second, &req(json!({ "type": "start" }))).await.is_ok());
    wait_live(&h.app, &second).await;
    assert!(!h.app.holding.inbox(Lang::Zh, now_ms()).unwrap().pending.iter().any(|e| e.kind.as_str() == "queue_wait"));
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
    let origin =
        janus_runs::store::OriginRow { origin: RunOrigin::User, loop_id: None, key: None, source: None, chat_id: None };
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
