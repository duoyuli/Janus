//! Which runs a consolidation is told: those delivered since the last one that went well began, by
//! when they were delivered, whenever they were made.

use super::*;
use janus_kernel::records::RecordsDb;
use janus_kernel::records::solos::SolosDb;
use janus_kernel::testkit::TestRecords;
use janus_model::record::log::Event;
use janus_model::record::{LogOwner, RecordKind, SoloKind};

const HOUR: i64 = 3600 * 1000;
const DAY: i64 = 24 * HOUR;

/// A goal run of project `ws` made `made` ago, now in `status`, that was delivered each of
/// `delivered` ago.
fn run(h: &Harness, id: &str, made: i64, delivered: &[i64], status: RecordStatus) {
    let config = json!({ "project": { "id": "ws", "name": "ws" } });
    h.app.k.db.insert_record(id, RecordKind::Goal, "目标", "/tmp", &config, now_ms() - made).unwrap();
    for ago in delivered {
        deliver(h, id, *ago);
    }
    h.app.k.db.force_run_status(id, status).unwrap();
}

fn deliver(h: &Harness, id: &str, ago: i64) {
    let delivery = Event {
        owner: LogOwner::Run,
        record_id: id.into(),
        seq: 0,
        ts: now_ms() - ago,
        kind: "run.delivered".into(),
        actor: "janus".into(),
        to: None,
        subtask: None,
        attempt: None,
        text: "交付".into(),
        data: None,
    };
    h.app.k.db.insert_event(&delivery).unwrap();
}

/// A consolidation of `ws` begun `ago` that went well.
fn consolidated(h: &Harness, id: &str, ago: i64) {
    let config = json!({ "project": { "id": "ws", "name": "ws" } });
    let kind = RecordKind::Solo(SoloKind::Consolidation);
    h.app.k.db.insert_record(id, kind, "整理", "/tmp", &config, now_ms() - ago).unwrap();
    h.app.k.db.set_solo_status(id, RecordStatus::Delivered).unwrap();
}

/// Those of `runs` consolidation `id` was told of when it started.
async fn told<'a>(h: &Harness, id: &str, runs: &[&'a str]) -> Vec<&'a str> {
    wait_until(&h.app, id, "its prompt", |e| has(e, "user.message")).await;
    let sent = events(&h.app, id).into_iter().find(|e| e.kind.as_str() == "user.message").unwrap();
    let prompt = sent.data.unwrap()["text"].as_str().unwrap().to_string();
    runs.iter().copied().filter(|r| prompt.contains(&format!("- {r}（"))).collect()
}

/// Runs made before the last consolidation and delivered after it began count and are told, one
/// delivered while a consolidation runs is told to the next; those told before are not again.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_made_before_a_consolidation_and_delivered_after_is_told_to_the_next() {
    let h = harness("memory-delivered-since", &[("lead", false), ("m1", true)], json!({}));
    // What was told long ago, as an upgrade finds it.
    run(&h, "r-old-1", 9 * DAY, &[8 * DAY], RecordStatus::Delivered);
    run(&h, "r-old-2", 9 * DAY, &[8 * DAY], RecordStatus::Delivered);
    consolidated(&h, "c-last", 2 * DAY);
    run(&h, "r-while", 3 * DAY, &[2 * DAY - HOUR], RecordStatus::Delivered);
    run(&h, "r-after", 3 * DAY, &[DAY], RecordStatus::Delivered);
    run(&h, "r-again", 9 * DAY, &[8 * DAY, DAY], RecordStatus::Delivered);
    run(&h, "r-at-work", 3 * DAY, &[HOUR], RecordStatus::Running);
    run(&h, "r-cancelled", 3 * DAY, &[HOUR], RecordStatus::Cancelled);
    run(&h, "r-late", 3 * DAY, &[], RecordStatus::Running);
    let all = ["r-old-1", "r-old-2", "r-while", "r-after", "r-again", "r-at-work", "r-cancelled", "r-late", "r-new"];

    h.app.solos.run_delivered("r-after", RecordStatus::Delivered);
    tokio::time::sleep(Duration::from_millis(500)).await;
    let consolidations = || h.app.solos.memories.consolidations("ws").unwrap();
    assert_eq!(consolidations().len(), 1, "four are not enough");
    run(&h, "r-new", HOUR, &[HOUR / 2], RecordStatus::Delivered);
    h.app.solos.run_delivered("r-new", RecordStatus::Delivered);
    assert!(settle(&h.app, Duration::from_secs(20), || consolidations().len() == 2).await, "the fifth starts one");
    let first = consolidations()[0].id.clone();
    assert_eq!(told(&h, &first, &all).await, ["r-while", "r-after", "r-again", "r-at-work", "r-new"]);

    // Delivered while it runs.
    deliver(&h, "r-late", 0);
    h.app.k.db.force_run_status("r-late", RecordStatus::Delivered).unwrap();
    release(&h, "consolidation-go", "没有要改的");
    wait_until(&h.app, &first, "it ends", |_| status(&h.app, &first) == "delivered").await;
    let second = h.app.solos.consolidate("ws").await.unwrap();
    assert_eq!(told(&h, &second, &all).await, ["r-late"], "and nothing told before");
    let _ = std::fs::remove_dir_all(&h.dir);
}
