//! Tidying a folder: the look over what came in takes a folder along when it is due and proposes
//! a plan, on folders the person lets it tidy only; Janus makes what still holds once the person
//! runs the plan, and can undo it all.

use crate::agent::work::{Task, Wake};
use crate::store::activity::ActivityData;
use crate::store::tidy::TidyDb;
use crate::store::tidy::{PlanState, TidyOp};
use crate::testkit::typed;
use crate::tests::{folder, ready, say};
use crate::tidy::ops;
use crate::*;
use janus_base::lang::Lang;
use janus_base::sys::words;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

/// Make `path` look last changed `days` ago.
fn age(path: &Path, days: u64) {
    let at = SystemTime::now() - Duration::from_secs(days * 24 * 3600);
    janus_base::testkit::system::set_modified(path, at);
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

/// The steward looks over what came in, folder source `id` along.
async fn look(app: &Arc<Steward>, id: &str) {
    app.steward_organize(janus_base::util::now_ms(), false, Some(id.to_string())).await.unwrap();
}

/// The source's tidying, as its card shows it.
fn card(app: &Steward, id: &str) -> Value {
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
    assert_eq!(card(&app, &id)["line"], "管家只读这个文件夹，不收拾");
    assert!(app.steward_tidy_now(&id).is_err(), "not allowed: not taken along");

    app.update_steward_source(&id, typed(json!({ "tidy": "weekly" }))).unwrap();
    assert_eq!(card(&app, &id)["line"], "很快会看一次");
    assert_eq!(app.tidy_due().unwrap().as_deref(), Some(id.as_str()), "just allowed: due at once");
    look(&app, &id).await;
    assert_eq!(app.tidy_due().unwrap(), None, "looked at: not again this week");
    assert!(dl.join("app.dmg").exists() && dl.join("shot.png").exists(), "nothing changed yet");

    let view = app.steward_view(Lang::Zh, None).unwrap();
    let plan = &view["today"]["tidyPlans"][0];
    assert_eq!(view["waiting"], 1, "the plan waits for the person");
    assert_eq!(plan["title"], "收拾下载");
    assert_eq!(plan["source"], "Downloads");
    let groups: Vec<&str> = plan["groups"].as_array().unwrap().iter().map(|g| g["name"].as_str().unwrap()).collect();
    assert_eq!(groups, ["装过的安装包", "截图"]);
    assert_eq!(plan["groups"][0]["line"], format!("1 项移到{}（9 B）", words(Lang::Zh).trash));
    assert_eq!(plan["groups"][1]["line"], "新建 1 个文件夹、移动 1 项");
    assert_eq!(card(&app, &id)["line"], "有一份收拾方案等你看");
    let rows: Vec<String> =
        view["activity"][0]["rows"].as_array().unwrap().iter().map(|r| r["line"].as_str().unwrap().into()).collect();
    assert!(rows.iter().any(|r| r == "看了「Downloads」：提了收拾方案，3 项，等你确认"), "{rows:?}");

    let pid = plan["id"].as_str().unwrap().to_string();
    let done = app.run_tidy_plan(&pid, RunTidyPlan::default()).unwrap();
    assert_eq!(done["line"], "收拾好了：做了 3 项");
    let trash = std::path::PathBuf::from(&app.cfg.trash_dir);
    assert!(!dl.join("app.dmg").exists() && trash.join("app.dmg").exists(), "the installer went to the Trash");
    assert!(dl.join("截图/shot.png").exists() && dl.join("notes.txt").exists());
    assert!(app.run_tidy_plan(&pid, RunTidyPlan::default()).is_err(), "a plan runs once");
    assert!(app.steward_view(Lang::Zh, None).unwrap()["today"]["tidyPlans"].as_array().unwrap().is_empty());

    let tidied =
        app.k.db.activity(10).unwrap().into_iter().find(|e| matches!(e.data, ActivityData::Tidied(_))).unwrap();
    let undone = app.undo_steward(&tidied.id).await.unwrap();
    assert_eq!(undone["left"], json!([]));
    assert!(dl.join("app.dmg").exists() && dl.join("shot.png").exists(), "all back where it was");
    assert!(!dl.join("截图").exists(), "the folder it made goes, empty");
    assert!(!trash.join("app.dmg").exists());
    assert!(app.undo_steward(&tidied.id).await.is_err(), "undone once");
}

/// Thirty files that cannot be moved are not thirty reasons in one message.
#[test]
fn only_a_few_reasons_are_said() {
    let whys = |n: usize| (1..=n).map(|i| format!("「{i}」移不过去")).collect::<Vec<_>>();
    assert_eq!(super::few(whys(3), Lang::Zh), whys(3));
    assert_eq!(super::few(whys(30), Lang::Zh), [&whys(3)[..], &["还有 27 项".to_string()]].concat());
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
    look(&app, &id).await;
    let plan = app.k.db.open_tidy_plans().unwrap().remove(0);
    let at = |op: &str, path: &str| {
        plan.changes
            .iter()
            .position(|c| format!("{:?}", c.op).contains(op) && format!("{:?}", c.op).contains(path))
            .unwrap()
    };
    // Since it was proposed: the screenshot changed, the old installer the person keeps.
    std::fs::write(dl.join("shot.png"), "changed").unwrap();
    let skip = vec![at("Trash", "old.dmg")];
    let done = app.run_tidy_plan(&plan.id, RunTidyPlan { skip }).unwrap();
    assert_eq!(done["line"], "做了 2 项，跳过 1 项");
    assert_eq!(done["skipped"], json!(["「shot.png」在提方案之后改过"]));
    assert!(dl.join("old.dmg").exists(), "left out");
    assert!(dl.join("shot.png").exists() && dl.join("截图").is_dir());
    assert!(!dl.join("app.dmg").exists());
    let row = app.steward_view(Lang::Zh, None).unwrap()["activity"][0]["rows"][0]["line"].clone();
    assert_eq!(row, "按你的确认收拾了「收拾下载」：2 项，跳过 1 项");

    // Another plan, set aside: nothing changes.
    look(&app, &id).await;
    let next = app.k.db.open_tidy_plans().unwrap().remove(0);
    app.dismiss_tidy_plan(&next.id).unwrap();
    assert_eq!(app.k.db.tidy_plan(&next.id).unwrap().unwrap().state, PlanState::Dismissed);
    assert!(dl.join("old.dmg").exists());
    assert!(app.run_tidy_plan(&next.id, RunTidyPlan::default()).is_err());
}

/// A new plan for a folder takes the place of the one still waiting; a folder no longer allowed
/// gets none.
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
    look(&app, &id).await;
    let first = app.k.db.open_tidy_plans().unwrap().remove(0);
    look(&app, &id).await;
    let open = app.k.db.open_tidy_plans().unwrap();
    assert_eq!(open.len(), 1);
    assert_ne!(open[0].id, first.id);
    assert_eq!(app.k.db.tidy_plan(&first.id).unwrap().unwrap().state, PlanState::Replaced);
    // The prompt said a plan was waiting.
    assert!(crate::tests::started(&app)["prompt"].as_str().unwrap().contains("还有一份等用户处理的方案「收拾下载」"));

    // Not a folder the person no longer lets it tidy; nor in the nightly revisit.
    app.update_steward_source(&id, typed(json!({ "tidy": "off" }))).unwrap();
    let mut w = Wake::new(Task::Organize { first_look: false }, None, None);
    let (text, error) = app.steward_tool(&mut w, "list_folder", &json!({ "source": id }), Lang::Zh).await;
    assert!(error && text.contains("没有允许收拾"), "{text}");
    let mut w = Wake::new(Task::Revisit, None, None);
    let (_, error) = app.steward_tool(&mut w, "list_folder", &json!({ "source": other }), Lang::Zh).await;
    assert!(error, "the revisit has no folder tools");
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
    janus_base::sys::link(&outside, dl.join("link")).unwrap();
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
    assert!(app.k.db.open_tidy_plans().unwrap().is_empty(), "none kept");
    // The same checks on the folder alone: a folder holding something new is recent too.
    std::fs::create_dir_all(dl.join("old")).unwrap();
    std::fs::write(dl.join("old/fresh.txt"), "x").unwrap();
    age(&dl.join("old"), 30);
    let err = ops::check(&dl, vec![(TidyOp::Trash { path: "old".into() }, "g".into())], janus_base::util::now_ms());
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
    look(&app, &id).await;
    let plan = app.k.db.open_tidy_plans().unwrap().remove(0);
    app.run_tidy_plan(&plan.id, RunTidyPlan::default()).unwrap();
    std::fs::write(dl.join("app.dmg"), "another").unwrap();
    let tidied =
        app.k.db.activity(10).unwrap().into_iter().find(|e| matches!(e.data, ActivityData::Tidied(_))).unwrap();
    let undone = app.undo_steward(&tidied.id).await.unwrap();
    assert_eq!(undone["left"], json!([format!("「app.dmg」那里已经有了别的，它留在{}里", words(Lang::Zh).trash)]));
    assert!(dl.join("shot.png").exists(), "the rest came back");
    // What is left stays on the row, to be tried again once its place is free.
    let row = app.k.db.activity_entry(&tidied.id).unwrap().unwrap();
    assert!(row.undone_at.is_none(), "not undone while something is left");
    let ActivityData::Tidied(t) = &row.data else { panic!("a tidied row") };
    assert_eq!(t.done.len(), 1, "only what is left: {t:?}");
    std::fs::remove_file(dl.join("app.dmg")).unwrap();
    assert_eq!(app.undo_steward(&tidied.id).await.unwrap()["left"], json!([]));
    assert!(dl.join("app.dmg").exists(), "back from the Trash");
    assert!(app.k.db.activity_entry(&tidied.id).unwrap().unwrap().undone_at.is_some());
    assert!(app.undo_steward(&tidied.id).await.is_err(), "undone once");
    // Two undos of a row at once: one claims it, the other finds it taken.
    assert!(!app.k.db.claim_undo(&tidied.id, 1).unwrap());
    // A source moved to another folder cannot be undone at all.
    let (app, d) = ready("tidy-undo-moved");
    let dl = downloads(&d);
    let id = folder(&app, &dl);
    app.update_steward_source(&id, typed(json!({ "tidy": "weekly" }))).unwrap();
    look(&app, &id).await;
    let plan = app.k.db.open_tidy_plans().unwrap().remove(0);
    app.run_tidy_plan(&plan.id, RunTidyPlan::default()).unwrap();
    let elsewhere = d.join("Elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    app.update_steward_source(&id, typed(json!({ "path": elsewhere }))).unwrap();
    let tidied =
        app.k.db.activity(10).unwrap().into_iter().find(|e| matches!(e.data, ActivityData::Tidied(_))).unwrap();
    assert!(app.undo_steward(&tidied.id).await.is_err());
}

/// An answer to the person has the folder's tools only while a folder may be tidied.
#[tokio::test]
async fn an_answer_may_list_a_folder_it_may_tidy() {
    let (app, d) = ready("tidy-reply");
    let dl = downloads(&d);
    let id = folder(&app, &dl);
    say(&app, "你好").await;
    let names = |app: &Steward| -> Vec<String> {
        crate::tests::started(app)["tools"]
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
}
