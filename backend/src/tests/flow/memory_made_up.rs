//! A consolidation that came to nothing: the next is told the same again, what Janus started is made
//! up for once when it is next opened, and what the person started or stopped is not.

use super::*;
use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;
use janus_kernel::records::solos::SolosDb;
use janus_kernel::testkit::TestRecords;
use janus_model::record::log::ev;
use janus_model::record::{Actor, RecordKind, SoloKind};
use janus_solos::memory::store::MemoryDb;
use janus_solos::testkit::write_memory;

const HOUR: i64 = 3600 * 1000;

/// `n` goal runs of project `ws` delivered: their ids.
fn delivered(h: &Harness, n: usize) -> Vec<String> {
    let config = json!({ "project": { "id": "ws", "name": "ws" } });
    (0..n)
        .map(|i| {
            let id = format!("r-done-{i}");
            h.app.k.db.insert_record(&id, RecordKind::Goal, "目标", "/tmp", &config, now_ms() - 1000).unwrap();
            h.app.sessions.record(&id, ev(EventKind::RunDelivered, Actor::Janus, "交付")).unwrap();
            h.app.k.db.set_run_status(&id, RecordStatus::Delivered).unwrap();
            id
        })
        .collect()
}

/// A consolidation of `ws` begun `ago` that ended as `status`: started by Janus, `made_up` or not, or
/// by the person (none).
fn ended(h: &Harness, id: &str, ago: i64, made_up: Option<bool>, status: RecordStatus) {
    let config = json!({ "project": { "id": "ws", "name": "ws" } });
    let kind = RecordKind::Solo(SoloKind::Consolidation);
    h.app.k.db.insert_record(id, kind, "整理", "/tmp", &config, now_ms() - ago).unwrap();
    let mut data = json!({ "runs": 0, "commits": 0 });
    if let Some(made_up) = made_up {
        data["madeUp"] = json!(made_up);
    }
    h.app.sessions.record(id, ev(EventKind::RunCreated, Actor::Janus, "开始整理项目记忆").data(data)).unwrap();
    h.app.k.db.set_solo_status(id, status).unwrap();
}

/// The consolidations of `ws`, newest first: each its id and status.
fn consolidations(app: &App) -> Vec<(String, String)> {
    app.solos.memories.consolidations("ws").unwrap().into_iter().map(|r| (r.id, r.status.to_string())).collect()
}

/// What consolidation `id` was told when it started.
async fn prompt_of(app: &App, id: &str) -> String {
    wait_until(app, id, "its prompt", |e| has(e, "user.message")).await;
    let sent = events(app, id).into_iter().find(|e| e.kind.as_str() == "user.message").unwrap();
    sent.data.unwrap()["text"].as_str().unwrap().to_string()
}

/// Whether consolidation `id` says it makes up for one before it.
fn made_up(app: &App, id: &str) -> Value {
    let created = events(app, id).into_iter().find(|e| e.kind.as_str() == "run.created").unwrap();
    created.data.unwrap()["madeUp"].clone()
}

/// The consolidations of `ws` once there are `n`.
async fn grown_to(app: &App, n: usize) -> Vec<(String, String)> {
    let there = settle(app, Duration::from_secs(20), || consolidations(app).len() >= n).await;
    assert!(there, "{n} consolidations: {:?}", consolidations(app));
    consolidations(app)
}

/// No consolidation of `ws` starts beside the `n` there are, though Janus is opened and looks.
async fn stays_at(app: &App, n: usize) {
    app.k.opened();
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(consolidations(app).len(), n, "{:?}", consolidations(app));
}

/// The app over `h`'s data after Janus was killed and opened again.
async fn restarted(h: &Harness, app: &App) -> Arc<App> {
    stop(app).await;
    let app = served_app(&h.dir, |_| {});
    app.recover().unwrap();
    app.solos.consolidations_due();
    app
}

#[tokio::test(flavor = "multi_thread")]
async fn a_consolidation_cut_off_is_made_up_for_once_with_the_same_runs() {
    let h = harness("memory-cut-off", &[("lead", false), ("m1", true)], json!({}));
    write_memory(&h.app.k.db, "ws", "m-d", "旧的部署方式");
    h.app.solos.memories.delete_memory("m-d").unwrap();
    let runs = delivered(&h, 5);
    h.app.solos.run_delivered("r-done-4", RecordStatus::Delivered);
    let first = grown_to(&h.app, 1).await[0].0.clone();
    prompt_of(&h.app, &first).await;
    assert_eq!(made_up(&h.app, &first), false);

    // Killed halfway: opened again, it is done once more, told the same runs and the same title.
    let app = restarted(&h, &h.app).await;
    let all = grown_to(&app, 2).await;
    assert_eq!(all[1], (first, "interrupted".into()));
    let second = all[0].0.clone();
    let prompt = prompt_of(&app, &second).await;
    assert!(runs.iter().all(|r| prompt.contains(r.as_str())), "all five again: {prompt}");
    assert!(prompt.contains("旧的部署方式"), "what the person deleted too: {prompt}");
    assert_eq!(made_up(&app, &second), true);

    let last = |app: &App| app.solos.memories("ws", Lang::Zh).unwrap()["consolidation"]["last"]["label"].clone();
    assert_eq!(last(&app), "上次整理没做成，下次打开 Janus 时再整理一遍");

    // Killed again: it is not made up for a second time, however often Janus is opened.
    let app = restarted(&h, &app).await;
    stays_at(&app, 2).await;
    assert_eq!(last(&app), "上次整理没做成，没整理的留给下一次");
    let app = restarted(&h, &app).await;
    stays_at(&app, 2).await;

    // The person can still have one, which is told the same; once it went well the next is not.
    let third = app.solos.consolidate("ws").await.unwrap();
    let prompt = prompt_of(&app, &third).await;
    assert!(runs.iter().all(|r| prompt.contains(r.as_str())) && prompt.contains("旧的部署方式"), "{prompt}");
    assert!(made_up(&app, &third).is_null());
    assert_eq!(app.k.db.user_deleted_memories("ws").unwrap(), ["旧的部署方式"], "not before it went well");
    release(&h, "consolidation-go", "没有要改的");
    wait_until(&app, &third, "it ends", |_| status(&app, &third) == "delivered").await;
    let gone = settle(&app, Duration::from_secs(5), || app.k.db.user_deleted_memories("ws").unwrap().is_empty()).await;
    assert!(gone, "told, and let go");
    assert_eq!(last(&app), "上次整理");
    assert!(app.solos.consolidate("ws").await.is_err(), "nothing is left to tell");
    let app = restarted(&h, &app).await;
    stays_at(&app, 3).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A memory the person deletes while a consolidation is being set up is among those it is told of:
/// the title goes once it went well.
#[tokio::test(flavor = "multi_thread")]
async fn a_memory_deleted_as_a_consolidation_starts_is_told_of() {
    let h = harness("memory-deleted-at-start", &[("lead", false), ("m1", true)], json!({}));
    delivered(&h, 2);
    write_memory(&h.app.k.db, "ws", "m-d", "旧的部署方式");
    // Deleted right before the consolidation is on record.
    h.app
        .k
        .db
        .conn()
        .execute_batch(
            "CREATE TRIGGER deleted_meanwhile BEFORE INSERT ON solos BEGIN
               INSERT INTO memory_revisions (memory_id, project, kind, title, hook, body, refs, external, who, author,
                                             created_at, written_at, change, changed_at, reason)
               SELECT id, project, kind, title, hook, body, refs, external, who, author,
                      created_at, created_at, 'user_deleted', NEW.created_at - 1, '' FROM memories WHERE id = 'm-d';
               DELETE FROM memories WHERE id = 'm-d';
             END;",
        )
        .unwrap();
    let id = h.app.solos.consolidate("ws").await.unwrap();
    let prompt = prompt_of(&h.app, &id).await;
    assert_eq!(h.app.k.db.user_deleted_memories("ws").unwrap(), ["旧的部署方式"]);
    assert!(prompt.contains("旧的部署方式"), "{prompt}");
    release(&h, "consolidation-go", "没有要改的");
    wait_until(&h.app, &id, "it ends", |_| status(&h.app, &id) == "delivered").await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The person stops a consolidation's turn: that one is stopped, not done, and the next is told the
/// same runs and titles.
#[tokio::test(flavor = "multi_thread")]
async fn a_consolidation_whose_turn_is_stopped_is_not_done() {
    let h = harness("memory-turn-stopped", &[("lead", false), ("m1", true)], json!({}));
    write_memory(&h.app.k.db, "ws", "m-d", "旧的部署方式");
    h.app.solos.memories.delete_memory("m-d").unwrap();
    let runs = delivered(&h, 2);
    let first = h.app.solos.consolidate("ws").await.unwrap();
    wait_until(&h.app, &first, "its turn", |e| has(e, "session.prompt")).await;
    let stop = req(json!({ "type": "interrupt", "member": "lead" }));
    assert!(h.app.holding.request_action(&first, &stop).await.is_ok());
    let over = || h.app.solos.solo(&first).is_none();
    assert!(settle(&h.app, Duration::from_secs(20), over).await, "its session closes");
    assert_eq!(status(&h.app, &first), "cancelled");
    let evs = events(&h.app, &first);
    assert!(has(&evs, "run.cancelled") && !has(&evs, "memory.consolidated"), "{evs:?}");
    let last = h.app.solos.memories("ws", Lang::Zh).unwrap()["consolidation"]["last"]["label"].clone();
    assert_eq!(last, "上次整理中途停下了，没整理的留给下一次");

    let second = h.app.solos.consolidate("ws").await.unwrap();
    let prompt = prompt_of(&h.app, &second).await;
    assert!(runs.iter().all(|r| prompt.contains(r.as_str())) && prompt.contains("旧的部署方式"), "{prompt}");
    release(&h, "consolidation-go", "没有要改的");
    wait_until(&h.app, &second, "it ends", |_| status(&h.app, &second) == "delivered").await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// One Janus started and failed is made up for when the Mac wakes; until Janus is opened it is not
/// tried again, and one the person started or stopped is left at that.
#[tokio::test(flavor = "multi_thread")]
async fn only_what_janus_started_and_failed_is_made_up_for() {
    let h = harness("memory-failed", &[("lead", false), ("m1", true)], json!({}));
    delivered(&h, 5);
    ended(&h, "c-person", 3 * HOUR, None, RecordStatus::Failed);
    stays_at(&h.app, 1).await;
    ended(&h, "c-stopped", 2 * HOUR, Some(false), RecordStatus::Cancelled);
    stays_at(&h.app, 2).await;

    janus_kernel::testkit::time_passes(&h.app.k, 2 * HOUR);
    ended(&h, "c-failed", HOUR, Some(false), RecordStatus::Failed);
    h.app.solos.run_delivered("r-done-4", RecordStatus::Delivered);
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(consolidations(&h.app).len(), 3, "less than a day ago, and Janus was open all along");
    h.app.k.opened();
    let made = grown_to(&h.app, 4).await[0].0.clone();
    let prompt = prompt_of(&h.app, &made).await;
    assert_eq!(made_up(&h.app, &made), true);
    assert!(prompt.contains("r-done-0"), "told what the failed ones were: {prompt}");
    release(&h, "consolidation-go", "没有要改的");
    wait_until(&h.app, &made, "it ends", |_| status(&h.app, &made) == "delivered").await;
    stays_at(&h.app, 4).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What quitting is asked about first, once `id` is among what is at work: an app update waits for
/// it all the same.
async fn asked_about(app: &App, id: &str) -> Value {
    let end = std::time::Instant::now() + Duration::from_secs(20);
    loop {
        let (status, body) = get(app, "/api/meta").await;
        assert_eq!(status, 200, "{body}");
        let meta: Value = serde_json::from_str(&body).unwrap();
        if meta["atWork"].as_array().unwrap().iter().any(|at| at == id) {
            return meta["quitCutsOff"].clone();
        }
        assert!(std::time::Instant::now() < end, "{id} is at work: {body}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Quitting cuts off a consolidation Janus started, the first time or to make up for one, without
/// asking; one the person started, or work beside it, is asked about.
#[tokio::test(flavor = "multi_thread")]
async fn quitting_asks_only_about_the_consolidation_the_person_started() {
    let h = harness("memory-quit", &[("lead", false), ("m1", true)], json!({}));
    delivered(&h, 5);
    h.app.solos.run_delivered("r-done-4", RecordStatus::Delivered);
    let first = grown_to(&h.app, 1).await[0].0.clone();
    assert_eq!(asked_about(&h.app, &first).await, Value::Null);

    // A goal at work beside it.
    let goal = NewGoal { goal: "测试".into(), project: "ws".into(), ..Default::default() };
    let run = h.app.runs.enqueue(goal).await.unwrap();
    assert_eq!(asked_about(&h.app, &run).await, "work");
    release(&h, "lead-go", "做完了");
    wait_delivered(&h.app, &run).await;
    let rested = settle(&h.app, Duration::from_secs(10), || h.app.holding.at_work() == [first.clone()]).await;
    assert!(rested, "{:?}", h.app.holding.at_work());
    assert_eq!(asked_about(&h.app, &first).await, Value::Null);

    let app = restarted(&h, &h.app).await;
    let second = grown_to(&app, 2).await[0].0.clone();
    assert_eq!(asked_about(&app, &second).await, Value::Null);
    assert_eq!(made_up(&app, &second), true);

    let app = restarted(&h, &app).await;
    stays_at(&app, 2).await;
    let third = app.solos.consolidate("ws").await.unwrap();
    assert_eq!(asked_about(&app, &third).await, "consolidation");
    let chat = janus_solos::testkit::chat(&app.solos, "m1", "慢慢来 [slow]").await;
    assert_eq!(asked_about(&app, &chat).await, "work");
    let _ = std::fs::remove_dir_all(&h.dir);
}
