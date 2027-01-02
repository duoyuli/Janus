//! Whether the steward is at something an app update waits for (`Steward::at_work`): while it
//! answers, wakes, collects, runs a plan or syncs its wiki, and no longer than that.

use crate::testkit::{idle, typed};
use crate::tests::{folder, ready};
use janus_base::testkit::until;
use serde_json::json;

#[tokio::test]
async fn answering_is_at_work_and_being_on_is_not() {
    let (app, d) = ready("at-work-answer");
    assert!(!app.at_work(), "set up and on, with nothing to do");
    let go = d.join("go");
    let asked = {
        let (app, text) = (app.clone(), format!("wait {}", go.display()));
        tokio::spawn(async move { crate::testkit::answered(&app, typed(json!({ "text": text }))).await.map(|_| ()) })
    };
    until("it answers", || app.at_work()).await;
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    assert!(app.at_work(), "until the answer is there");
    std::fs::write(&go, "").unwrap();
    asked.await.unwrap().unwrap();
    idle(&app).await;
    until("it is done", || !app.at_work()).await;
    // Its agent stays for the next message: that is no work.
    assert!(!app.at_work());
}

/// A look over what came in is at work until it ends; a project's consolidation in the same pool is
/// not the steward's.
#[tokio::test]
async fn a_look_is_at_work_until_it_ends() {
    let (app, d) = ready("at-work-look");
    let (go, inbox) = (d.join("go"), d.join("inbox"));
    std::fs::create_dir_all(&inbox).unwrap();
    std::fs::write(inbox.join("a.md"), format!("wait {}", go.display())).unwrap();
    folder(&app, &inbox);
    app.save_steward_settings(typed(json!({ "briefOn": false }))).unwrap();
    let project = app.k.queue_auto(janus_kernel::auto::Work::Consolidation { project: "p1".into() }).unwrap();
    let _place = project.turn().await.unwrap();
    assert!(!app.at_work());

    app.steward_tick().await.unwrap();
    until("the look runs", || app.at_work()).await;
    std::fs::write(&go, "").unwrap();
    app.back_done().await;
    assert!(!app.at_work());
}

/// What holds a lock while it changes files or reads an account, with no wake of its own.
#[tokio::test]
async fn collecting_tidying_and_syncing_are_at_work() {
    let (app, _d) = ready("at-work-rest");
    {
        let _source = app.state.sources.hold("s1");
        assert!(app.at_work(), "a source is read");
    }
    {
        let _all = app.state.collecting_now.raise().unwrap();
        assert!(app.at_work(), "the person's collection");
    }
    {
        let _plan = app.state.tidying.lock().unwrap();
        assert!(app.at_work(), "a plan is run");
    }
    {
        let _pages = app.state.wiki.lock().unwrap();
        assert!(app.at_work(), "a page is written");
    }
    {
        let _sync = app.state.wiki_sync.one.lock().await;
        assert!(app.at_work(), "the wiki is synced");
    }
    assert!(!app.at_work());
}
