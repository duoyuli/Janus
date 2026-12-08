//! Tidying a folder: the steward only proposes, on folders the person lets it tidy; Janus makes
//! what still holds once the person runs the plan, and can undo it all.

use super::tests::{folder, ready, say, typed};
use super::tidy::ops;
use super::work::{Job, Wake};
use super::*;
use crate::db::{LogData, PlanState, TidyOp};
use crate::lang::Lang;
use std::path::Path;
use std::time::{Duration, SystemTime};

/// Make `path` look last changed `days` ago.
fn age(path: &Path, days: u64) {
    let at = SystemTime::now() - Duration::from_secs(days * 24 * 3600);
    // Read only: a folder cannot be opened to write, and its time is set all the same.
    std::fs::File::open(path).unwrap().set_modified(at).unwrap();
}

/// A folder of downloads: an installer from a month ago, a screenshot, a note.
fn downloads(d: &Path) -> std::path::PathBuf {
    let dl = d.join("Downloads");
    std::fs::create_dir_all(&dl).unwrap();
    for (name, text) in [("app.dmg", "installer"), ("shot.png", "png"), ("notes.txt", "notes")] {
        std::fs::write(dl.join(name), text).unwrap();
        age(&dl.join(name), 30);
    }
    dl
}

/// The source's tidying, as its card shows it.
fn card(app: &App, id: &str) -> Value {
    let v = app.steward_view(Lang::Zh, None).unwrap();
    v["sources"].as_array().unwrap().iter().find(|s| s["id"] == id).unwrap()["tidy"].clone()
}

/// Weekly, the steward looks at the folder and proposes a plan; nothing changes until the person
/// runs it. Running it moves to the Trash and into new folders; undoing puts it all back.
#[tokio::test]
async fn a_folder_changes_only_once_the_person_runs_the_plan_and_it_all_undoes() {
    let (app, d) = ready("tidy-run");
    let dl = downloads(&d);
    let id = folder(&app, &dl);
    assert_eq!(app.tidy_due().unwrap(), None, "off by default: the steward only reads it");
    assert_eq!(card(&app, &id)["line"], "管家只读这个文件夹，不整理");
    assert!(app.steward_tidy_now(&id).is_err(), "not allowed: no look");

    app.update_steward_source(&id, typed(json!({ "tidy": "weekly" }))).unwrap();
    assert_eq!(card(&app, &id)["line"], "很快会看一次");
    assert_eq!(app.tidy_due().unwrap().as_deref(), Some(id.as_str()), "just allowed: due at once");
    app.steward_tidy(&id).await.unwrap();
    assert_eq!(app.tidy_due().unwrap(), None, "looked at: not again this week");
    assert!(dl.join("app.dmg").exists() && dl.join("shot.png").exists(), "nothing changed yet");

    let view = app.steward_view(Lang::Zh, None).unwrap();
    let plan = &view["today"]["plans"][0];
    assert_eq!(plan["title"], "收拾下载");
    assert_eq!(plan["source"], "Downloads");
    let groups: Vec<&str> = plan["groups"].as_array().unwrap().iter().map(|g| g["name"].as_str().unwrap()).collect();
    assert_eq!(groups, ["装过的安装包", "截图"]);
    assert_eq!(plan["groups"][0]["line"], "1 项移到废纸篓（9 B）");
    assert_eq!(plan["groups"][1]["line"], "新建 1 个文件夹、移动 1 项");
    assert_eq!(card(&app, &id)["line"], "有一份整理方案等你看");
    let rows: Vec<String> =
        view["log"][0]["rows"].as_array().unwrap().iter().map(|r| r["line"].as_str().unwrap().into()).collect();
    assert!(rows.iter().any(|r| r == "看了「Downloads」：提了整理方案，3 项，等你确认"), "{rows:?}");

    let pid = plan["id"].as_str().unwrap().to_string();
    let done = app.run_tidy_plan(&pid, RunPlan::default()).unwrap();
    assert_eq!(done["line"], "整理好了：做了 3 项");
    let trash = std::path::PathBuf::from(&app.cfg.trash_dir);
    assert!(!dl.join("app.dmg").exists() && trash.join("app.dmg").exists(), "the installer went to the Trash");
    assert!(dl.join("截图/shot.png").exists() && dl.join("notes.txt").exists());
    assert!(app.run_tidy_plan(&pid, RunPlan::default()).is_err(), "a plan runs once");
    assert!(app.steward_view(Lang::Zh, None).unwrap()["today"]["plans"].as_array().unwrap().is_empty());

    let tidied = app.db.log(10).unwrap().into_iter().find(|e| matches!(e.data, LogData::Tidied(_))).unwrap();
    let undone = app.undo_steward(&tidied.id).await.unwrap();
    assert_eq!(undone["left"], json!([]));
    assert!(dl.join("app.dmg").exists() && dl.join("shot.png").exists(), "all back where it was");
    assert!(!dl.join("截图").exists(), "the folder it made goes, empty");
    assert!(!trash.join("app.dmg").exists());
    assert!(app.undo_steward(&tidied.id).await.is_err(), "undone once");
}

/// What the person leaves out is not made; what changed since the plan, is gone, or would
/// overwrite is left alone and said why; the rest is made.
#[tokio::test]
async fn running_a_plan_leaves_alone_what_changed_since_and_what_the_person_left_out() {
    let (app, d) = ready("tidy-changed");
    let dl = downloads(&d);
    std::fs::write(dl.join("old.dmg"), "old").unwrap();
    age(&dl.join("old.dmg"), 40);
    let id = folder(&app, &dl);
    app.update_steward_source(&id, typed(json!({ "tidy": "daily" }))).unwrap();
    app.steward_tidy(&id).await.unwrap();
    let plan = app.db.open_tidy_plans().unwrap().remove(0);
    let at = |op: &str, path: &str| {
        plan.changes
            .iter()
            .position(|c| format!("{:?}", c.op).contains(op) && format!("{:?}", c.op).contains(path))
            .unwrap()
    };
    // Since it was proposed: the screenshot changed, the old installer the person keeps.
    std::fs::write(dl.join("shot.png"), "changed").unwrap();
    let skip = vec![at("Trash", "old.dmg")];
    let done = app.run_tidy_plan(&plan.id, RunPlan { skip }).unwrap();
    assert_eq!(done["line"], "做了 2 项，跳过 1 项");
    assert_eq!(done["skipped"], json!(["「shot.png」在提方案之后改过"]));
    assert!(dl.join("old.dmg").exists(), "left out");
    assert!(dl.join("shot.png").exists() && dl.join("截图").is_dir());
    assert!(!dl.join("app.dmg").exists());
    let row = app.steward_view(Lang::Zh, None).unwrap()["log"][0]["rows"][0]["line"].clone();
    assert_eq!(row, "按你的确认整理了「收拾下载」：2 项，跳过 1 项");

    // Another plan, set aside: nothing changes.
    app.steward_tidy(&id).await.unwrap();
    let next = app.db.open_tidy_plans().unwrap().remove(0);
    app.dismiss_tidy_plan(&next.id).unwrap();
    assert_eq!(app.db.tidy_plan(&next.id).unwrap().unwrap().state, PlanState::Dismissed);
    assert!(dl.join("old.dmg").exists());
    assert!(app.run_tidy_plan(&next.id, RunPlan::default()).is_err());
}

/// A new plan for a folder takes the place of the one still waiting; a folder no longer allowed,
/// or another folder than the look's, gets none.
#[tokio::test]
async fn one_plan_waits_per_folder_and_a_look_reaches_only_its_own() {
    let (app, d) = ready("tidy-one");
    let dl = downloads(&d);
    let id = folder(&app, &dl);
    let other = d.join("Other");
    std::fs::create_dir_all(&other).unwrap();
    let other = folder(&app, &other);
    app.update_steward_source(&id, typed(json!({ "tidy": "weekly" }))).unwrap();
    app.update_steward_source(&other, typed(json!({ "tidy": "weekly" }))).unwrap();
    app.steward_tidy(&id).await.unwrap();
    let first = app.db.open_tidy_plans().unwrap().remove(0);
    app.steward_tidy(&id).await.unwrap();
    let open = app.db.open_tidy_plans().unwrap();
    assert_eq!(open.len(), 1);
    assert_ne!(open[0].id, first.id);
    assert_eq!(app.db.tidy_plan(&first.id).unwrap().unwrap().state, PlanState::Replaced);
    // The prompt said a plan was waiting.
    assert!(super::tests::started(&app)["prompt"].as_str().unwrap().contains("还有一份等用户处理的方案「收拾下载」"));

    // A look at one folder cannot reach the other.
    let mut w = Wake { tidy: Some(other.clone()), ..Wake::new(Job::Tidy, None, None) };
    let (text, error) = app.steward_tool(&mut w, "list_folder", &json!({ "source": id }), Lang::Zh).await;
    assert!(error && text.contains("另一个文件夹"), "{text}");
    // Nor a folder the person no longer lets it tidy; nor any other wake.
    app.update_steward_source(&id, typed(json!({ "tidy": "off" }))).unwrap();
    let mut w = Wake { tidy: Some(id.clone()), ..Wake::new(Job::Tidy, None, None) };
    let (text, error) = app.steward_tool(&mut w, "list_folder", &json!({ "source": id }), Lang::Zh).await;
    assert!(error && text.contains("没有允许整理"), "{text}");
    let mut w = Wake::new(Job::Organize, None, None);
    let (_, error) = app.steward_tool(&mut w, "list_folder", &json!({ "source": other }), Lang::Zh).await;
    assert!(error, "organizing has no folder tools");
}

/// A plan cannot leave the folder, overwrite, or send to the Trash what changed this week; the
/// steward is told which change and why.
#[tokio::test]
async fn a_plan_stays_in_its_folder_and_keeps_what_is_recent() {
    let (app, d) = ready("tidy-checks");
    let dl = downloads(&d);
    std::fs::write(dl.join("today.dmg"), "new").unwrap();
    let outside = d.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, dl.join("link")).unwrap();
    let id = folder(&app, &dl);
    app.update_steward_source(&id, typed(json!({ "tidy": "weekly" }))).unwrap();
    let propose = |changes: Value| {
        format!("call propose_tidy {}", json!({ "source": id, "title": "t", "why": "w", "changes": changes }))
    };
    for (changes, says) in [
        (json!([{ "op": "trash", "path": "today.dmg", "group": "g" }]), "最近 7 天改过"),
        (json!([{ "op": "move", "from": "notes.txt", "to": "../notes.txt", "group": "g" }]), "不能有 .."),
        (json!([{ "op": "move", "from": "notes.txt", "to": "link/notes.txt", "group": "g" }]), "文件夹外面"),
        (json!([{ "op": "move", "from": "notes.txt", "to": "shot.png", "group": "g" }]), "不会覆盖"),
        (json!([{ "op": "trash", "path": "missing", "group": "g" }]), "不存在"),
        (json!([{ "op": "delete", "path": "notes.txt", "group": "g" }]), "op 只能是"),
        (json!([{ "op": "trash", "path": "app.dmg" }]), "group"),
    ] {
        let answer = say(&app, &propose(changes)).await;
        assert!(answer.contains(says), "{says}: {answer}");
    }
    assert!(app.db.open_tidy_plans().unwrap().is_empty(), "none kept");
    // The same checks on the folder alone: a folder holding something new is recent too.
    std::fs::create_dir_all(dl.join("old")).unwrap();
    std::fs::write(dl.join("old/fresh.txt"), "x").unwrap();
    age(&dl.join("old"), 30);
    let err = ops::check(&dl, vec![(TidyOp::Trash { path: "old".into() }, "g".into())], crate::util::now_ms());
    assert!(format!("{:#}", err.unwrap_err()).contains("最近 7 天"));
}

/// Undoing puts back what it can and names the rest: a file whose place is taken stays in the
/// Trash, and the person is told.
#[tokio::test]
async fn undo_names_what_it_could_not_put_back() {
    let (app, d) = ready("tidy-undo-left");
    let dl = downloads(&d);
    let id = folder(&app, &dl);
    app.update_steward_source(&id, typed(json!({ "tidy": "weekly" }))).unwrap();
    app.steward_tidy(&id).await.unwrap();
    let plan = app.db.open_tidy_plans().unwrap().remove(0);
    app.run_tidy_plan(&plan.id, RunPlan::default()).unwrap();
    std::fs::write(dl.join("app.dmg"), "another").unwrap();
    let tidied = app.db.log(10).unwrap().into_iter().find(|e| matches!(e.data, LogData::Tidied(_))).unwrap();
    let undone = app.undo_steward(&tidied.id).await.unwrap();
    assert_eq!(undone["left"], json!(["「app.dmg」那里已经有了别的，它留在废纸篓里"]));
    assert!(dl.join("shot.png").exists(), "the rest came back");
    // A source moved to another folder cannot be undone at all.
    let (app, d) = ready("tidy-undo-moved");
    let dl = downloads(&d);
    let id = folder(&app, &dl);
    app.update_steward_source(&id, typed(json!({ "tidy": "weekly" }))).unwrap();
    app.steward_tidy(&id).await.unwrap();
    let plan = app.db.open_tidy_plans().unwrap().remove(0);
    app.run_tidy_plan(&plan.id, RunPlan::default()).unwrap();
    let elsewhere = d.join("Elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    app.update_steward_source(&id, typed(json!({ "path": elsewhere }))).unwrap();
    let tidied = app.db.log(10).unwrap().into_iter().find(|e| matches!(e.data, LogData::Tidied(_))).unwrap();
    assert!(app.undo_steward(&tidied.id).await.is_err());
}

/// An answer to the person has the folder's tools only while a folder may be tidied, and a file's
/// name is words from outside: a goal it writes after looking only waits as a draft.
#[tokio::test]
async fn an_answer_may_list_a_folder_it_may_tidy_and_then_counts_as_reading_outside() {
    let (app, d) = ready("tidy-reply");
    let dl = downloads(&d);
    let id = folder(&app, &dl);
    say(&app, "你好").await;
    let names = |app: &App| -> Vec<String> {
        super::tests::started(app)["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().into())
            .collect()
    };
    assert!(!names(&app).iter().any(|n| n == "list_folder"));
    app.update_steward_source(&id, typed(json!({ "tidy": "daily" }))).unwrap();
    let answer = say(&app, &format!("call list_folder {}", json!({ "source": id }))).await;
    assert!(names(&app).iter().any(|n| n == "propose_tidy"));
    assert!(answer.contains("app.dmg · 9 B"), "{answer}");
    let mut w = Wake::new(Job::Reply, None, None);
    app.steward_tool(&mut w, "list_folder", &json!({ "source": id }), Lang::Zh).await;
    assert!(w.outside);
}
