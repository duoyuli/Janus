//! The history of a digital employee: what keeps a version, what the history shows, putting a
//! version back.

use super::*;
use crate::employee::employee_files::{Binding, Saving};
use crate::testkit::assets;
use crate::testkit::library as test_app;
use janus_base::testkit::input;
use std::path::PathBuf;
use std::sync::Arc;

fn app(name: &str) -> (Arc<Library>, PathBuf) {
    let dir = janus_base::testkit::scratch::dir(&format!("employee-history-{name}"));
    let app = test_app(&dir);
    for (id, kind) in [("cc", "claude"), ("cx", "codex")] {
        app.k.db.put_config(ConfigKind::Agent, id, &janus_agents::testkit::test_agent(id, kind, json!({})), 1).unwrap();
    }
    (app, dir)
}

/// Each version of `id`: its number and who saved it.
fn versions(app: &Library, id: &str) -> Vec<(i64, Editor)> {
    app.k.db.employee_revisions(id).unwrap().into_iter().map(|r| (r.version, r.by)).collect()
}

/// Every way an employee is saved keeps a version when something changed, and says who: the
/// editor, the `janus` command, a group's menu, its picture, the deleting of its Agent. A save that
/// changes nothing keeps none. A run's member records the version it was made from; the history
/// goes with the employee.
#[test]
fn every_save_that_changes_an_employee_keeps_a_version() {
    let (app, dir) = app("writes");
    let first = json!({ "id": "a", "name": "A", "duty": "审合同", "group": "律所", "prompt": "一\n二\n三" });
    app.save_employee(&input(first.clone())).unwrap();
    app.save_employee(&input(first.clone())).unwrap();
    assert_eq!(versions(&app, "a"), [(1, Editor::User)], "the same save again keeps no version");

    app.bind_employee("a", &Binding { agent: Some("cc".into()), ..Default::default() }).unwrap();
    app.bind_employee("a", &Binding { agent: Some("cc".into()), ..Default::default() }).unwrap();
    app.rename_employee_group("律所", "律所项目").unwrap();
    app.bind_employee_group("律所项目", "cx").unwrap();
    let png = {
        let img = image::RgbImage::from_pixel(8, 8, image::Rgb([1, 2, 3]));
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(img).write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    };
    use base64::Engine;
    app.set_employee_avatar("a", &base64::engine::general_purpose::STANDARD.encode(&png)).unwrap();
    assert_eq!(app.k.db.employee_version("a").unwrap(), Some(5));
    // Deleting the agent unbinds its employees (`Happened::AgentGone`), a version of its own.
    app.agents.remove_agent("cx").unwrap();
    assert_eq!(
        versions(&app, "a"),
        [
            (1, Editor::User),
            (2, Editor::Cli),
            (3, Editor::User),
            (4, Editor::User),
            (5, Editor::User),
            (6, Editor::User)
        ]
    );
    assert_eq!(app.k.db.employee_version("a").unwrap(), Some(6));

    app.delete_employee("a").unwrap();
    assert!(versions(&app, "a").is_empty(), "the history goes with the employee");
    app.save_employee(&input(json!({ "id": "a", "name": "新人" }))).unwrap();
    assert_eq!(versions(&app, "a"), [(1, Editor::User)], "someone new under the id starts their own");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Default employees: made on a first start by Janus; the person's edit is theirs; adopting the
/// newer default text is Janus's default again; keeping their own changes nothing.
#[test]
fn default_employees_keep_versions_by_janus() {
    let (app, dir) = app("defaults");
    app.sync_seeds().unwrap();
    for default in assets().employees.iter() {
        assert_eq!(versions(&app, &default.file.id), [(1, Editor::Default)], "{}", default.file.id);
    }
    app.sync_seeds().unwrap();
    assert_eq!(versions(&app, "lei-jun"), [(1, Editor::Default)], "a start with nothing new keeps none");
    let mine =
        EmployeeInput { prompt: "我改过的指令".into(), ..EmployeeInput::from(&app.employee("lei-jun").unwrap()) };
    app.save_employee(&mine).unwrap();
    app.seed_choice("lei-jun", "prompt", false).unwrap();
    assert_eq!(versions(&app, "lei-jun"), [(1, Editor::Default), (2, Editor::User)], "keeping theirs changes nothing");
    app.seed_choice("lei-jun", "prompt", true).unwrap();
    assert_eq!(versions(&app, "lei-jun"), [(1, Editor::Default), (2, Editor::User), (3, Editor::Default)]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The history lists the versions newest first with who and what changed; one version shows each
/// other field before and after and its instructions line by line. Putting an early one back
/// saves it as a new version, by the person, keeping today's picture.
#[test]
fn an_earlier_version_is_put_back_as_a_new_one() {
    let (app, dir) = app("restore");
    let first =
        json!({ "id": "a", "name": "A", "initials": "甲", "group": "律所", "prompt": "一\n二\n三", "agent": "cc" });
    app.save_employee(&input(first)).unwrap();
    app.save_employee(&input(json!({ "id": "a", "name": "B", "initials": "甲", "group": "律所", "prompt": "一\n2\n三", "agent": "cc", "model": "m" })))
        .unwrap();
    let history = app.employee_history("a", Lang::Zh).unwrap();
    let listed: Vec<(i64, &str, &str, bool)> = history["versions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            (
                v["version"].as_i64().unwrap(),
                v["by"].as_str().unwrap(),
                v["changed"].as_str().unwrap(),
                v["current"] == true,
            )
        })
        .collect();
    assert_eq!(listed, [(2, "你", "改了：名称、指令、模型", true), (1, "你", "最早的一版", false)]);

    let second = app.employee_revision("a", 2, Lang::Zh).unwrap().unwrap();
    assert_eq!(second["title"], "第 2 版");
    assert_eq!(
        second["fields"],
        json!([
            { "field": "name", "label": "名称", "before": "A", "after": "B" },
            { "field": "model", "label": "模型", "before": "默认", "after": "m" },
        ])
    );
    let lines: Vec<(&str, &str)> = second["prompt"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| (l["change"].as_str().unwrap(), l["text"].as_str().unwrap()))
        .collect();
    assert_eq!(lines, [("same", "一"), ("removed", "二"), ("added", "2"), ("same", "三")]);
    let first = app.employee_revision("a", 1, Lang::En).unwrap().unwrap();
    assert_eq!(
        (first["changed"].as_str(), first["fields"][0]["before"].as_str()),
        (Some("The first version"), Some("(none)"))
    );
    assert!(app.employee_revision("a", 9, Lang::Zh).unwrap().is_none());

    use base64::Engine;
    let png = {
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image::RgbImage::new(4, 4)).write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    };
    let pictured = app.set_employee_avatar("a", &base64::engine::general_purpose::STANDARD.encode(&png)).unwrap();
    let back = app.restore_employee("a", 1).unwrap().unwrap();
    assert_eq!((back.name.as_str(), back.prompt.as_str(), back.model.as_str()), ("A", "一\n二\n三", ""));
    assert_eq!(back.avatar, pictured.avatar, "the picture stays as it is now");
    assert_eq!(app.employee("a").unwrap().prompt, "一\n二\n三");
    assert_eq!(
        versions(&app, "a"),
        [(1, Editor::User), (2, Editor::User), (3, Editor::User), (4, Editor::Restore { version: 1 })],
        "putting it back is a new version"
    );
    let latest = &app.employee_history("a", Lang::Zh).unwrap()["versions"][0];
    assert_eq!(latest["by"], "你恢复了第 1 版");
    assert!(app.restore_employee("a", 4).unwrap().is_some_and(|e| e.prompt == "一\n二\n三"));
    assert_eq!(versions(&app, "a").len(), 4, "putting back what it is keeps no version");
    assert!(app.restore_employee("a", 9).unwrap().is_none());
    assert!(app.restore_employee("nobody", 1).is_err());

    // An Agent deleted since: the version comes back unbound, as deleting the Agent left it.
    app.save_employee(&input(json!({ "id": "a", "name": "A", "agent": "cx" }))).unwrap();
    app.save_employee(&input(json!({ "id": "a", "name": "A" }))).unwrap();
    app.k.db.delete_config(ConfigKind::Agent, "cx").unwrap();
    let unbound = app.restore_employee("a", 5).unwrap().unwrap();
    assert_eq!((unbound.agent.as_str(), unbound.name.as_str()), ("", "A"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// What it was at a version tells whether it works another way since: its Agent, model, effort,
/// session controls and instructions do; what it is called, looks like or is listed under does not.
#[test]
fn a_version_tells_whether_it_works_another_way_since() {
    let (app, dir) = app("works-as");
    let first = app.save_employee(&input(json!({ "id": "a", "name": "A", "agent": "cc", "prompt": "一" }))).unwrap();
    let looks = Employee {
        name: "B".into(),
        duty: "审合同".into(),
        group: "律所".into(),
        color: "#123456".into(),
        initials: "乙".into(),
        archived_at: Some(1),
        ..first.clone()
    };
    app.k.db.put_employee(&looks, &Edit::user(), 2).unwrap();
    let then = app.k.db.employee_at("a", 1).unwrap().unwrap();
    assert_eq!((then.name.as_str(), then.works_as(&app.employee("a").unwrap())), ("A", true));
    for other in [
        Employee { agent: "cx".into(), ..first.clone() },
        Employee { model: "m".into(), ..first.clone() },
        Employee { effort: "high".into(), ..first.clone() },
        Employee { session: [("mode".to_string(), json!("ask"))].into_iter().collect(), ..first.clone() },
        Employee { prompt: "二".into(), ..first.clone() },
    ] {
        assert!(!then.works_as(&other) && !other.works_as(&then));
    }
    assert!(app.k.db.employee_at("a", 9).unwrap().is_none() && app.k.db.employee_at("n", 1).unwrap().is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Saving several together and taking them back: the new ones go with their history, the changed
/// ones are as they were without the versions the change made.
#[test]
fn a_save_taken_back_leaves_no_version() {
    let (app, dir) = app("take-back");
    let before = app.save_employee(&input(json!({ "id": "a", "name": "A" }))).unwrap();
    let changed = Employee { duty: "新职责".into(), ..before.clone() };
    let new = app.employee_of(&input(json!({ "id": "n", "name": "N" })), Lang::Zh).unwrap();
    let chat = Editor::Proposal { chat: "c1".into() };
    let saving = [
        Saving { employee: new, before: None, edit: Edit::by(chat.clone()) },
        Saving {
            employee: changed, before: Some(before), edit: Edit { by: chat.clone(), reason: "补上职责".into() }
        },
    ];
    let saved = app.put_employees(&saving).unwrap();
    assert_eq!(versions(&app, "a"), [(1, Editor::User), (2, chat.clone())]);
    assert_eq!(app.k.db.employee_revisions("a").unwrap()[1].reason, "补上职责");
    assert_eq!(versions(&app, "n"), [(1, chat)]);
    app.take_back_employees(&saved);
    assert_eq!(versions(&app, "a"), [(1, Editor::User)]);
    assert_eq!(app.employee("a").unwrap().duty, "");
    assert!(versions(&app, "n").is_empty() && app.employee("n").is_err());

    // Saved again before the take-back (the terminal bound it): that save stands, with its version.
    let before = app.employee("a").unwrap();
    let changed = Employee { duty: "新职责".into(), ..before.clone() };
    let saving =
        [Saving { employee: changed, before: Some(before), edit: Edit::by(Editor::Proposal { chat: "c2".into() }) }];
    let saved = app.put_employees(&saving).unwrap();
    app.save_employee_as(
        &input(json!({ "id": "a", "name": "A", "duty": "终端改的" })),
        &Edit::by(Editor::Cli),
        Lang::Zh,
    )
    .unwrap();
    app.take_back_employees(&saved);
    assert_eq!(app.employee("a").unwrap().duty, "终端改的");
    assert_eq!(versions(&app, "a").last(), Some(&(3, Editor::Cli)));
    assert_eq!(app.k.db.employee_version("a").unwrap(), Some(3));
    let _ = std::fs::remove_dir_all(&dir);
}
