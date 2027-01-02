//! What Janus does on its own, all due at once when it opens: the projects' consolidations, their
//! Loops' wakes and the steward's looks and brief share one pool (`janus_kernel::auto`), over the
//! real parts; what the person asks for does not wait for it.

use super::steward::{say, with_steward};
use super::*;
use janus_base::lang::Lang;
use janus_base::sys::RealPath;
use janus_kernel::auto::{AT_ONCE, Side, Work};
use janus_model::loops::WakeReason;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::ev;
use janus_solos::testkit::{cron, loop_input, new_loop};
use janus_steward::store::StewardDb;
use janus_steward::store::wiki::{FollowUp, NotedBy, Standing, WikiDb};
use janus_steward::testkit::typed;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};

/// Project `id`, a git repository of its own with a commit and no memories: due its first
/// consolidation.
fn git_project(h: &Harness, id: &str) {
    let repo = h.dir.join(id);
    std::fs::create_dir_all(&repo).unwrap();
    init_repo(&repo);
    std::fs::write(repo.join("README.md"), id).unwrap();
    sh(&repo, &["add", "-A"]);
    sh(&repo, &["commit", "-q", "-m", "init"]);
    let mut project = h.app.k.db.get_config(ConfigKind::Project, "ws").unwrap().unwrap();
    project["id"] = json!(id);
    project["name"] = json!(id);
    project["readCommits"] = json!(true);
    project["path"] = json!(repo.real_path().unwrap());
    h.app.k.db.put_config(ConfigKind::Project, id, &project, now_ms()).unwrap();
}

/// A Loop of project `project` whose time came a minute ago: its id and its session's.
async fn loop_due(h: &Harness, project: &str, prompt: &str) -> (String, String) {
    let input = loop_input(&h.app.solos, json!({ "prompt": prompt, "schedule": cron("0 0 1 1 *"), "wakeNow": false }));
    let view = h.app.solos.create_loop(project, input).await.unwrap();
    let (id, solo) = (view["id"].as_str().unwrap().to_string(), view["solo"].as_str().unwrap().to_string());
    let due = json!({ "until": now_ms() - 60_000, "reason": "timer" });
    h.app.sessions.record(&solo, ev(EventKind::LoopScheduled, Actor::Janus, "排好下次开工").data(due)).unwrap();
    (id, solo)
}

/// The app over `h`'s data after a restart, with its clocks started as `start` starts them.
async fn restarted(h: &Harness) -> Arc<App> {
    stop(&h.app).await;
    let app = served_app(&h.dir, |_| {});
    app.recover().unwrap();
    janus_steward::testkit::stand_in_sidecar(&app.steward);
    app
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_due_when_janus_opens_is_done_a_few_at_a_time() {
    let h = harness("auto-many", &[("lead", false), ("m1", false)], json!({}));
    with_steward(&h);
    h.app.steward.save_steward_settings(typed(json!({ "briefOn": true, "briefAt": "00:00" }))).unwrap();
    // Something for the brief to say, or it is left out.
    let follow_up = FollowUp {
        id: "f".into(),
        text: "回复老王".into(),
        due: Some(now_ms() + 3_600_000),
        standing: Standing::Open,
        created_at: now_ms(),
        by: NotedBy::Steward,
        project: None,
        page: None,
        sent: None,
    };
    h.app.k.db.add_follow_up(&follow_up).unwrap();
    let projects: Vec<String> = (1..=6).map(|n| format!("p{n}")).collect();
    for p in &projects {
        git_project(&h, p);
    }
    let mut loops = vec![];
    for p in &projects[..3] {
        loops.push(loop_due(&h, p, "巡检").await);
    }

    let app = restarted(&h).await;
    // Whatever is at work at any moment, as each part itself says.
    let (most, over) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicBool::new(false)));
    let watching = {
        let (app, most, over) = (app.clone(), most.clone(), over.clone());
        let (projects, loops) = (projects.clone(), loops.clone());
        tokio::spawn(async move {
            while !over.load(SeqCst) {
                let steward = app.k.auto.doing().iter().filter(|w| w.side() == Side::Steward).count();
                let consolidating = projects
                    .iter()
                    .flat_map(|p| app.solos.memories.consolidations(p).unwrap())
                    .filter(|r| r.status.is_active())
                    .count();
                let awake =
                    loops.iter().filter(|(id, _)| app.solos.loop_awake(&app.solos.loop_def(id).unwrap())).count();
                most.fetch_max(steward + consolidating + awake, SeqCst);
                tokio::time::sleep(Duration::from_millis(3)).await;
            }
        })
    };
    app.solos.start_loops().unwrap();
    app.solos.consolidations_due();
    app.steward.steward_tick().await.unwrap();
    // The minute's check goes on meanwhile, and each consolidation is let end as it comes.
    let done = settle(&app, Duration::from_secs(90), || {
        let go = h.dir.join("fake/consolidation-go");
        if !go.exists() {
            release(&h, "consolidation-go", "从提交记录记下 0 条");
        }
        let ticking = app.clone();
        tokio::spawn(async move { ticking.steward.steward_tick().await });
        projects.iter().all(|p| consolidated(&app, p).iter().any(|s| s == "delivered"))
            && loops.iter().all(|(_, solo)| has(&events(&app, solo), "loop.slept"))
            && app.k.db.brief_before(i64::MAX).unwrap().is_some()
            && app.k.db.last_look().unwrap().is_some()
    })
    .await;
    over.store(true, SeqCst);
    watching.await.unwrap();
    assert!(done, "all of it is done: {:?}", app.k.auto.doing());
    let most = most.load(SeqCst);
    assert!(most > 0 && most <= AT_ONCE, "{most} at once");
    for p in &projects {
        assert_eq!(consolidated(&app, p), ["delivered"], "{p} once");
    }
    for (_, solo) in &loops {
        assert_eq!(count(&events(&app, solo), "loop.woke"), 1, "each Loop woke once");
    }
    let briefs =
        app.k.db.messages(0).unwrap().iter().filter(|m| m.kind == janus_steward::store::MessageKind::Brief).count();
    assert_eq!(briefs, 1);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The statuses of project `p`'s consolidations.
fn consolidated(app: &App, p: &str) -> Vec<String> {
    app.solos.memories.consolidations(p).unwrap().iter().map(|r| r.status.to_string()).collect()
}

/// Every place is taken: what the person asks for starts at once all the same, a wake that waited
/// comes with theirs, and what waits says so.
#[tokio::test(flavor = "multi_thread")]
async fn what_the_person_asks_for_does_not_wait() {
    let h = harness("auto-person", &[("lead", false), ("m1", false)], json!({}));
    with_steward(&h);
    git_project(&h, "p1");
    let (id, solo) = new_loop(&h.app.solos, "巡检", cron("0 0 1 1 *"), false).await;
    let project = h.app.k.auto.queue(Work::Consolidation { project: "p9".into() }).unwrap().turn().await.unwrap();
    let steward = h.app.k.auto.queue(Work::Revisit).unwrap().turn().await.unwrap();

    let by_itself = {
        let (solos, id) = (h.app.solos.clone(), id.clone());
        tokio::spawn(async move { solos.wake_loop(&id, WakeReason::Timer).await })
    };
    let view = || h.app.solos.loop_shown(h.app.solos.loop_view(&h.app.solos.loop_def(&id).unwrap()).unwrap(), Lang::Zh);
    assert!(settle(&h.app, Duration::from_secs(10), || view()["status"]["waiting"] == true).await, "{}", view());
    assert_eq!(view()["wakes"], "排队中，轮到就开工");
    assert!(!has(&events(&h.app, &solo), "loop.woke"));

    h.app.solos.wake_loop_now(&id).unwrap();
    wait_until(&h.app, &solo, "the person's wake", |e| has(e, "loop.slept")).await;
    by_itself.await.unwrap().unwrap();
    let woke = events(&h.app, &solo).into_iter().find(|e| e.kind() == EventKind::LoopWoke).unwrap();
    assert_eq!(woke.data.unwrap()["reason"], "manual");

    let consolidation = h.app.solos.consolidate("p1").await.unwrap();
    wait_until(&h.app, &consolidation, "the person's consolidation", |e| has(e, "user.message")).await;
    h.app.steward.steward_organize_now().unwrap();
    assert!(settle(&h.app, Duration::from_secs(10), || h.app.k.db.last_look().unwrap().is_some()).await, "their look");
    assert!(!say(&h.app, "在吗").await.is_empty());

    drop((project, steward));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(count(&events(&h.app, &solo), "loop.woke"), 1, "the wake that waited came with the person's");
    release(&h, "consolidation-go", "整理完");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What waits leaves the line once nobody wants it: a Loop paused, a project deleted, the consent
/// withdrawn.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_called_off_leaves_the_line() {
    let h = harness("auto-off", &[("lead", false), ("m1", false)], json!({}));
    with_steward(&h);
    git_project(&h, "p1");
    let (id, solo) = new_loop(&h.app.solos, "巡检", cron("0 0 1 1 *"), false).await;
    let project = h.app.k.auto.queue(Work::Consolidation { project: "p9".into() }).unwrap().turn().await.unwrap();
    let steward = h.app.k.auto.queue(Work::Revisit).unwrap().turn().await.unwrap();
    h.app.solos.wake_loop_later(&id, WakeReason::Timer);
    h.app.solos.consolidate_when_due("p1");
    h.app.steward.steward_tick().await.unwrap();
    let def = h.app.solos.loop_def(&id).unwrap();
    let waits = || h.app.solos.loop_view(&def).unwrap()["status"]["waiting"] == true;
    assert!(settle(&h.app, Duration::from_secs(10), waits).await);

    h.app.solos.pause_loop(&id, true).await.unwrap();
    assert!(!waits());
    h.app.library.begin_deletion("p1").unwrap();
    h.app.steward.steward_consent(typed(json!({ "agree": false }))).unwrap();
    drop((project, steward));
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(h.app.k.auto.doing().is_empty());
    assert!(!has(&events(&h.app, &solo), "loop.woke"));
    assert!(consolidated(&h.app, "p1").is_empty());
    assert!(h.app.k.db.last_look().unwrap().is_none(), "no look without the consent");
    let _ = std::fs::remove_dir_all(&h.dir);
}
