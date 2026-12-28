//! The dispatch queue: goal runs wait for a free slot, in the order they were made; a queued run
//! only starts or is cancelled; a paused run gives its slot away; the queue survives a restart.

use super::*;
use janus_base::paths::Written;
use janus_base::sys::RealPath;
use janus_kernel::records::RecordsDb;

/// After a restart, a run whose recovery fails (its log takes no new event) does not keep the
/// service from starting: the other run is interrupted and goes on by itself, and the failed one
/// stays as it was, recovered at the next start.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_cannot_be_recovered_does_not_hold_up_the_others() {
    let h = harness("queue-recover-one", &[("lead", false), ("m1", false)], json!({}));
    let runs = served_runs(&h.dir, |c| c.runs.max_running_runs = 2);
    let first = new_run(&runs, "记不下来").await;
    let second = new_run(&runs, "照常继续").await;
    wait_live(&runs, &first).await;
    wait_live(&runs, &second).await;
    stop_runs(&runs).await;
    let restarted = served_runs(&h.dir, |c| c.runs.max_running_runs = 2);
    restarted
        .k
        .db
        .conn()
        .execute_batch(&format!(
            "CREATE TRIGGER no_events BEFORE INSERT ON events WHEN NEW.record_id = '{first}'
             BEGIN SELECT RAISE(ABORT, 'disk full'); END;"
        ))
        .unwrap();
    restarted.recover().unwrap();
    restarted.sessions.recover().unwrap();
    assert_eq!(status(&restarted, &first), "running", "left as it was");
    assert_eq!(status(&restarted, &second), "interrupted");
    restarted.continue_after_restart();
    restarted.pump();
    wait_live(&restarted, &second).await;
    assert!(restarted.run(&first).is_none(), "not continued without its record");

    // The next start recovers it.
    stop_runs(&restarted).await;
    let again = served_runs(&h.dir, |c| c.runs.max_running_runs = 2);
    again.k.db.conn().execute_batch("DROP TRIGGER no_events;").unwrap();
    again.recover().unwrap();
    again.sessions.recover().unwrap();
    assert_eq!(status(&again, &first), "interrupted");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A run taken off the queue whose setup never finished (the service stopped, its agent could not
/// run) has no snapshot to continue from: after a restart it is back in its place, and once it
/// failed to start, continuing it queues it again.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_never_got_set_up_queues_again() {
    let h = harness("queue-requeue", &[("lead", false), ("m1", false)], json!({}));
    let runs = served_runs(&h.dir, |c| c.runs.max_running_runs = 1);
    let first = new_run(&runs, "占着位置").await;
    let second = new_run(&runs, "被领走但没准备好").await;
    // As if a pump took it off the queue and the service stopped before its setup.
    runs.k.db.set_run_status(&second, RecordStatus::Starting).unwrap();
    stop_runs(&runs).await;
    // Two slots after the restart: the first run goes on in one, the second may take the other.
    let restarted = served_runs(&h.dir, |c| c.runs.max_running_runs = 2);
    restarted.recover().unwrap();
    restarted.sessions.recover().unwrap();
    assert_eq!(status(&restarted, &first), "interrupted");
    assert_eq!(status(&restarted, &second), "queued", "back on the queue, not interrupted");
    // Its project's agent cannot run now: it fails to start, and stays failed. Broken before
    // continuing, whose own pump may take the run off the queue at once: broken after, the run
    // sometimes started with the agent that still worked and never failed.
    let mut agent = restarted.k.db.get_config(ConfigKind::Agent, "fake").unwrap().unwrap();
    agent["commandPath"] = json!("/nonexistent/claude-acp");
    restarted.k.db.put_config(ConfigKind::Agent, "fake", &agent, now_ms()).unwrap();
    let mut ws = restarted.k.db.get_config(ConfigKind::Project, "ws").unwrap().unwrap();
    ws["path"] = json!(h.dir.join("gone").written());
    restarted.k.db.put_config(ConfigKind::Project, "ws", &ws, now_ms()).unwrap();
    restarted.continue_after_restart();
    assert!(has(&events(&restarted, &second), "run.requeued"));
    restarted.pump();
    wait_status(&restarted, &second, "failed").await;
    let talk =
        request_action(&restarted, &second, &req(json!({ "type": "message", "member": "lead", "text": "继续" }))).await;
    assert!(matches!(talk, Err(Refused::Conflict(_))), "nothing to talk to");
    // Continuing it puts it back on the queue.
    let mut ws = restarted.k.db.get_config(ConfigKind::Project, "ws").unwrap().unwrap();
    ws["path"] = json!(h.repo.real_path().unwrap().written());
    restarted.k.db.put_config(ConfigKind::Project, "ws", &ws, now_ms()).unwrap();
    request_action(&restarted, &second, &req(json!({ "type": "resumeRun" })))
        .await
        .map_err(|e| format!("{e:?}"))
        .unwrap();
    wait_live(&restarted, &second).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A pause ends when the run leaves running: one paused, then delivered and given new work, is
/// not paused when the service restarts, and goes on by itself.
#[tokio::test(flavor = "multi_thread")]
async fn a_pause_does_not_outlive_the_delivery_after_a_restart() {
    let h = harness("queue-pause-delivered", &[("lead", false), ("m1", false)], json!({}));
    let runs = served_runs(&h.dir, |_| {});
    let run = new_run(&runs, "交付后又干活").await;
    wait_live(&runs, &run).await;
    act_on(&runs, &run, json!({ "type": "pause" }));
    stop_runs(&runs).await;
    let restarted = served_runs(&h.dir, |_| {});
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
    restarted.recover().unwrap();
    restarted.sessions.recover().unwrap();
    assert_eq!(left_to(&restarted, &run), "goes_on");
    stop_runs(&restarted).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}
