use super::*;
use crate::Library;
use crate::employee::EmployeeInput;
use crate::employee::history::store::EmployeeHistoryDb;
use crate::testkit::{library, people};
use janus_base::testkit::input;
use janus_base::util::now_ms;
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
    of.sort_by_key(|id| FIXED.iter().position(|f| f == id));
    assert_eq!(of, FIXED);
    assert!(!app.employee("zhang-yiming").unwrap().fixed() && !app.employee("dev").unwrap().fixed());
}

/// Everything about them can be changed but where they are listed, and none of the ways to be rid of
/// one works, whatever it is called by then.
#[test]
fn they_change_but_do_not_go() {
    let app = started("stay");
    for id in FIXED {
        let called = format!("改名 {id}");
        let change = json!({ "name": called, "prompt": "我的写法", "agent": "codex-1", "canDispatch": true });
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

    app.k.db.delete_employee("liaison").unwrap();
    app.sync_seeds().unwrap();
    assert!(app.employee("liaison").is_err());
    app.save_employee(&input(json!({ "id": "liaison", "name": "接口人", "group": "对话" }))).unwrap();
    assert!(liaison(&app.employees(Lang::Zh).unwrap(), Lang::Zh).is_none());
    app.archive_employee("liaison").unwrap();
    app.delete_employee("liaison").unwrap();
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
        assert_eq!(first.employees, ["friend", "liaison", "recruiter", "dev"]);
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

/// The way in to 接口人 is by what it is called now, whether or not it has an Agent yet, and is not
/// there once it is archived.
#[test]
fn the_liaison_is_offered_while_it_is_there() {
    let app = started("entry");
    let entry = |lang| liaison(&app.employees(lang).unwrap(), lang);
    let zh = entry(Lang::Zh).unwrap();
    assert_eq!((zh.employee.as_str(), zh.talk.as_str()), ("liaison", "和接口人聊"));
    assert!(zh.line.contains("派人做"), "{}", zh.line);
    assert_eq!(entry(Lang::En).unwrap().talk, "Chat with Liaison");
    edit(&app, "liaison", json!({ "name": "小周", "canDispatch": false })).unwrap();
    let own = entry(Lang::Zh).unwrap();
    assert!(own.talk == "和小周聊" && !own.line.contains("派人做"), "{}", own.line);
    older(&app, "liaison", json!({ "archivedAt": 7 }));
    assert!(entry(Lang::Zh).is_none());
}
