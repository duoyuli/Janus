//! Library skills reach a session only through `janus-skills`
//! (docs/domains/20261116-resource_library.md#skill_router): the agent loads the router from the
//! bundle `session/new` hands it (no system-layer pointer), finds a skill in its catalog and reads
//! that skill's SKILL.md, and Janus records the read (`skill.used`). The library counts it, and the next run's catalog puts
//! the skill first.

use super::*;
use janus_kernel::records::RecordsDb;
use janus_model::record::RecordKind;

#[tokio::test(flavor = "multi_thread")]
async fn a_skill_found_in_the_catalog_is_read_recorded_and_counted() {
    let h = harness("skill-router", &[("lead", false), ("m1", false)], json!({ "T1": ["skill:notes"] }));
    let notes = h
        .runs
        .library.create_skill(&json!({ "name": "notes", "description": "把会议记录整理成决定和待办。在用户要整理会议记录时使用", "content": "写下来。" }))
        .await
        .unwrap();
    let alpha = h
        .runs
        .library
        .create_skill(&json!({ "name": "alpha", "description": "写周报", "content": "照模板写。" }))
        .await
        .unwrap();

    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1", |e| has(e, "subtask.succeeded")).await;
    let evs = events(&h.runs, &run);
    // No system layer points at the catalog: the agent loads it natively from its bundle.
    assert!(
        !evs.iter().any(|e| e.kind.as_str() == "session.prompt" && e.data.as_ref().unwrap()["channel"] == "skills"),
        "no skills pointer"
    );
    let router = RecordKind::Goal.dirs(&h.runs.k.cfg.layout, &run).bundle("m1").join("skills/janus-skills/SKILL.md");
    let md = std::fs::read_to_string(&router).unwrap();
    assert!(
        md.contains("description: 每项任务开始时，先读这份目录"),
        "the run's language, when to read it first: {md}"
    );
    let calls = h.calls();
    assert!(calls.contains("skill notes read"), "the agent found notes in the catalog: {calls}");

    // Reading the router is not using a skill; reading notes' SKILL.md is, once.
    let used: Vec<&Event> = evs.iter().filter(|e| e.kind.as_str() == "skill.used").collect();
    assert_eq!(used.len(), 1, "{used:?}");
    assert_eq!((used[0].actor.as_str(), used[0].subtask.as_deref()), ("m1", Some("T1")));
    assert_eq!(used[0].data.as_ref().unwrap()["item"], json!(notes.id));

    // The library counts the session, and points at what keeps a skill from being found.
    let lib = h.runs.library.library_view().unwrap();
    let item = |id: &str| lib["resources"].as_array().unwrap().iter().find(|i| i["id"] == id).unwrap().clone();
    assert_eq!(item(&notes.id)["uses"]["sessions"], 1);
    assert!(item(&notes.id)["uses"]["lastAt"].is_i64());
    assert_eq!(item(&notes.id)["hints"], json!([]));
    assert_eq!(item(&alpha.id)["uses"], json!({ "sessions": 0, "lastAt": null }));
    assert_eq!(item(&alpha.id)["hints"], json!([{ "kind": "short" }]));
    assert_eq!(lib["skillRouter"]["catalog"], "list");
    assert_eq!(lib["skillRouter"]["order"], json!([notes.id, alpha.id]), "the used one first, as the catalog lists it");

    // The next run's catalog lists the used skill first, though alpha comes first by name.
    let members: Vec<_> = h.runs.run(&run).unwrap().hub.members().iter().map(|m| (**m).clone()).collect();
    let next = RecordKind::Goal.dirs(&h.runs.k.cfg.layout, "next");
    h.runs.sessions.bundle_members(&next, &members, janus_base::lang::Lang::Zh).unwrap();
    let md = std::fs::read_to_string(next.bundle("m1").join("skills/janus-skills/SKILL.md")).unwrap();
    assert!(md.find("- notes：").unwrap() < md.find("- alpha：").unwrap(), "{md}");
    // A run in English gets its catalog in English.
    let english = RecordKind::Goal.dirs(&h.runs.k.cfg.layout, "english");
    h.runs.sessions.bundle_members(&english, &members, janus_base::lang::Lang::En).unwrap();
    let md = std::fs::read_to_string(english.bundle("m1").join("skills/janus-skills/SKILL.md")).unwrap();
    assert!(md.contains("description: At the start of each task, read this catalog"), "{md}");
    assert!(md.find("- notes: ").unwrap() < md.find("- alpha: ").unwrap(), "{md}");

    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A skill changed while a run's worktree is being made, which takes a while in a large repository:
/// the run starts, with the skill as it was when the run took the library.
#[tokio::test(flavor = "multi_thread")]
async fn a_skill_changed_while_the_worktree_is_made_does_not_stop_the_run() {
    let h = harness("skill-mid-start", &[("lead", false), ("m1", true)], json!({}));
    let skill = |text: &str| json!({ "name": "notes", "description": "整理会议记录", "content": text });
    let notes = h.runs.library.create_skill(&skill("写短些")).await.unwrap();
    let runs = h.runs.clone();
    let (held, holding) = std::sync::mpsc::channel();
    let (go, wait) = std::sync::mpsc::channel::<()>();
    // Another run's worktree is being written: this one waits its turn.
    let other = std::thread::spawn(move || {
        let _writing = runs.worktree_writes.take();
        held.send(()).unwrap();
        wait.recv().unwrap();
    });
    holding.recv().unwrap();
    let new = janus_model::run::origin::NewGoal { goal: "测试".into(), project: "ws".into(), ..Default::default() };
    // It answers once the run left the queue, which waits for its worktree.
    let runs = h.runs.clone();
    // Off the runtime's workers: one that waits for a lock may hold up its timers.
    let here = tokio::runtime::Handle::current();
    let enqueued = tokio::task::spawn_blocking(move || here.block_on(runs.enqueue(new)).unwrap());
    let copy = |run: &str| {
        let bundle = RecordKind::Goal.dirs(&h.runs.k.cfg.layout, run).bundle("m1");
        bundle.join("skills/janus-skills/.skills/notes/SKILL.md")
    };
    let copied = || {
        let all = h.runs.k.db.records(RecordKind::Goal).unwrap();
        all.iter().any(|r| copy(&r.id).exists())
    };
    settle(&h.runs, Duration::from_secs(3), copied).await;
    h.runs.library.edit_skill(&notes.id, &skill("写长些")).await.unwrap();
    go.send(()).unwrap();
    other.join().unwrap();
    let run = enqueued.await.unwrap();
    let opened = settle(&h.runs, Duration::from_secs(60), || {
        h.runs.run(&run).is_some_and(|r| r.hub.st.lock().unwrap().sessions.contains_key(&SessionKey::Lead))
    })
    .await;
    assert!(opened, "it starts: {:?}", events(&h.runs, &run).last().map(|e| e.text.clone()));
    assert!(std::fs::read_to_string(copy(&run)).unwrap().contains("写短些"));
    let _ = std::fs::remove_dir_all(&h.dir);
}
