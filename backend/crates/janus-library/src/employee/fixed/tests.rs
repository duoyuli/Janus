use super::*;
use crate::Library;
use crate::employee::EmployeeInput;
use crate::employee::history::store::EmployeeHistoryDb;
use crate::testkit::{library, people};
use janus_base::testkit::input;
use janus_base::util::now_ms;
use janus_model::employee::fixed::project_hub_name;
use janus_store::ConfigKind;
use serde_json::{Value, json};
use std::sync::Arc;

/// A Janus after its first start, with `dev` and `web` of the person's own.
fn started(name: &str) -> Arc<Library> {
    let app = library(&janus_base::testkit::scratch::dir(&format!("fixed-{name}")));
    app.sync_seeds().unwrap();
    people(&app, &[("dev", false), ("web", false)]);
    app
}

/// Save `id` as its editor would, with `change` typed in.
fn edit(app: &Library, id: &str, change: Value) -> anyhow::Result<Employee> {
    let mut draft = json!(app.employee(id).unwrap());
    for (k, v) in change.as_object().unwrap() {
        draft[k] = v.clone();
    }
    app.save_employee(&input(draft))
}

/// Write over fields of the record of `id`, as an older Janus left them.
fn older(app: &Library, id: &str, change: Value) {
    let mut record = app.k.db.get_config(ConfigKind::Employee, id).unwrap().unwrap();
    for (k, v) in change.as_object().unwrap() {
        record[k] = v.clone();
    }
    app.k.db.put_config(ConfigKind::Employee, id, &record, now_ms()).unwrap();
}

/// They are the defaults of the group they are listed under, as the files say.
#[test]
fn they_are_the_defaults_of_their_group() {
    let app = started("files");
    let mut of: Vec<&str> =
        app.k.assets.employees.iter().filter(|d| d.file.group == GROUP.0).map(|d| d.id.as_str()).collect();
    of.sort_by_key(|id| Fixed::ALL.iter().position(|f| f.as_str() == *id));
    assert_eq!(of, Fixed::ALL.iter().map(|f| f.as_str()).collect::<Vec<_>>());
    assert!(["zhang-yiming", "dev"].iter().all(|id| app.employee(id).unwrap().fixed().is_none()));
}

/// Everything about them can be changed but where they are listed, and none of the ways to be rid of
/// one works, whatever it is called by then.
#[test]
fn they_change_but_do_not_go() {
    let app = started("stay");
    for id in Fixed::ALL.iter().map(|f| f.as_str()) {
        let called = format!("改名 {id}");
        let change = json!({ "name": called, "prompt": "我的写法", "agent": "codex-1" });
        let saved = edit(&app, id, change).unwrap();
        assert_eq!((&saved.name, saved.prompt.as_str(), saved.agent.as_str()), (&called, "我的写法", "codex-1"));

        let refused = |r: anyhow::Result<()>| {
            let err = r.unwrap_err().to_string();
            assert!(err.contains(&called) && err.contains("Janus 自带的"), "{err}");
        };
        refused(app.delete_employee(id));
        refused(app.archive_employee(id).map(drop));
        refused(edit(&app, id, json!({ "group": "我的" })).map(drop));
        refused(edit(&app, id, json!({ "group": "" })).map(drop));
        for change in [
            json!({ "archive": { "who": id }, "why": "x" }),
            json!({ "merge": { "from": ["web", id], "into": "dev" }, "why": "x" }),
        ] {
            let suggested = serde_json::from_value(json!([change])).unwrap();
            refused(app.suggest_tidy("c1", "dev", suggested, Lang::Zh).map(drop).map_err(|e| anyhow::anyhow!(e)));
        }
        assert!(!app.employee(id).unwrap().archived());
    }
    // Someone may still be merged into one of them, and the person's own go as before.
    let into = serde_json::from_value(json!([{ "merge": { "from": ["web"], "into": "friend" }, "why": "x" }])).unwrap();
    app.suggest_tidy("c1", "dev", into, Lang::Zh).unwrap();
    app.archive_employee("dev").unwrap();
    app.delete_employee("dev").unwrap();
    app.delete_employee("zhang-yiming").unwrap();
}

/// A suggestion an older Janus kept to have one of them leave is not shown, and accepting it all the
/// same changes nobody.
#[test]
fn an_old_suggestion_takes_none_of_them() {
    let app = started("suggested");
    let changes =
        [json!({ "archive": { "who": "friend" } }), json!({ "merge": { "from": ["web", "friend"], "into": "dev" } })];
    for change in &changes {
        app.k
            .db
            .conn()
            .execute(
                "INSERT INTO employee_tidy (change, why, chat, created_at) VALUES (?1, 'x', 'c1', 1)",
                [change.to_string()],
            )
            .unwrap();
    }
    assert!(app.tidy(Lang::Zh).unwrap().suggestions.is_empty());
    for n in 1..=2 {
        assert!(app.decide_tidy(n, true, Lang::Zh).unwrap_err().to_string().contains("Janus 自带的"));
    }
    assert!(!app.employee("friend").unwrap().archived() && !app.employee("web").unwrap().archived());
}

/// Who proposes digital employees and who dispatches work is told by the default they came from, whatever
/// they are called; the person's own under the same name or id, and other defaults, do neither.
#[test]
fn what_only_they_do_goes_with_who_they_are() {
    let app = started("abilities");
    edit(&app, "project-hub", json!({ "name": "小周" })).unwrap();
    let of = |f: fn(Fixed) -> bool| -> Vec<String> {
        let all = app.everyone(Lang::Zh).unwrap().into_iter();
        all.filter(|e| e.fixed().is_some_and(f)).map(|e| e.id).collect()
    };
    assert_eq!((of(Fixed::proposes), of(Fixed::dispatches)), (vec!["recruiter".into()], vec!["project-hub".into()]));
    assert!(app.recruiter(Lang::Zh).unwrap().is_none(), "it has no Agent yet");
    edit(&app, "recruiter", json!({ "agent": "codex-1" })).unwrap();
    assert_eq!(app.recruiter(Lang::Zh).unwrap().unwrap().id, "recruiter");

    for id in ["project-hub", "recruiter"] {
        app.k.db.delete_employee(id).unwrap();
        // Neither what an older editor sent nor where it came from is the person's to say.
        let own = json!({ "id": id, "name": id, "agent": "codex-1", "proposeEmployees": true, "canDispatch": true,
            "seed": crate::testkit::seed(id), "fixed": id });
        app.save_employee(&input(own)).unwrap();
        assert_eq!(app.employee(id).unwrap().fixed(), None);
    }
    assert!(of(Fixed::proposes).is_empty() && of(Fixed::dispatches).is_empty());
    assert!(app.recruiter(Lang::Zh).unwrap().is_none());
}

/// One archived before stays archived until it is restored; one deleted before does not come back,
/// and whoever the person gives its id is theirs.
#[test]
fn those_gone_before_stay_gone() {
    let app = started("before");
    older(&app, "friend", json!({ "archivedAt": 7 }));
    assert_eq!(app.archive_employee("friend").unwrap().archived_at, Some(7));
    assert!(app.delete_employee("friend").is_err(), "it only comes back");
    assert!(!app.unarchive_employee("friend").unwrap().archived());
    assert!(app.archive_employee("friend").is_err());

    app.k.db.delete_employee("project-hub").unwrap();
    app.sync_seeds().unwrap();
    assert!(app.employee("project-hub").is_err());
    app.save_employee(&input(json!({ "id": "project-hub", "name": "项目主控", "group": "对话" }))).unwrap();
    assert!(project_hub(&app.employees(Lang::Zh).unwrap(), Lang::Zh).is_none());
    app.archive_employee("project-hub").unwrap();
    app.delete_employee("project-hub").unwrap();
}

/// They are in their group wherever an older record has them; the group has a name in each language,
/// takes in the person's own, and is neither renamed nor left by a rename of another.
#[test]
fn their_group_stays_as_it_is() {
    let app = started("group");
    older(&app, "friend", json!({ "group": "我的" }));
    edit(&app, "web", json!({ "group": "我的" })).unwrap();
    edit(&app, "dev", json!({ "group": "Chats" })).unwrap();
    assert_eq!(app.employee("dev").unwrap().group, "对话", "one group by either name");
    for (lang, name) in [(Lang::Zh, "对话"), (Lang::En, "Chats")] {
        let first = super::super::groups::employee_groups(&app.employees(lang).unwrap(), lang).remove(0);
        assert_eq!((first.group.as_str(), first.title.as_str(), first.fixed), (name, name, true));
        assert_eq!(first.employees, ["friend", "project-hub", "recruiter", "dev"]);
        assert!(app.rename_employee_group(name, "聊天").unwrap_err().to_string().contains("不能改名"));
    }
    assert_eq!(app.rename_employee_group("我的", "别的").unwrap(), 1, "only web was listed there");
    assert_eq!(app.employee("friend").unwrap().group, "对话");
    let on = app.bind_employee_group("Chats", "codex-1").unwrap();
    assert_eq!(on.len(), 4, "the whole group, by the name the app has it under");
    // A version from when it was listed elsewhere is put back in its group.
    let first = app.k.db.employee_revisions("friend").unwrap()[0].version;
    assert_eq!(app.restore_employee("friend", first).unwrap().unwrap().group, "对话");
    // The person's own leave it as they like.
    edit(&app, "dev", json!({ "group": "" })).unwrap();
    app.k.save_language(&json!({ "language": "en" })).unwrap();
    let as_shown = EmployeeInput::from(&app.employee("friend").unwrap());
    assert_eq!(as_shown.group, "Chats");
    app.save_employee(&as_shown).unwrap();
}

/// The way in to 项目主控 is by what it is called now, whether or not it has an Agent yet, and is not
/// there once it is archived.
#[test]
fn the_project_hub_is_offered_while_it_is_there() {
    let app = started("entry");
    let entry = |lang| project_hub(&app.employees(lang).unwrap(), lang);
    let zh = entry(Lang::Zh).unwrap();
    assert_eq!((zh.employee.as_str(), zh.talk.as_str()), ("project-hub", "和项目主控聊"));
    assert!(zh.line.contains("派人做"), "{}", zh.line);
    assert_eq!(entry(Lang::En).unwrap().talk, "Chat with Project Hub");
    // What sentences leave out as no name of the person's (`project_hub_called`) is what its file says.
    for lang in [Lang::Zh, Lang::En] {
        assert_eq!(app.project_hub(lang).unwrap().unwrap().name, project_hub_name(lang));
    }
    edit(&app, "project-hub", json!({ "name": "小周" })).unwrap();
    let own = entry(Lang::Zh).unwrap();
    assert!(own.talk == "和小周聊" && own.line == zh.line, "{}", own.line);
    older(&app, "project-hub", json!({ "archivedAt": 7 }));
    assert!(entry(Lang::Zh).is_none());
}
