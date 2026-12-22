use super::*;
use crate::employee::EmployeeInput;
use crate::employee::history::store::EmployeeHistoryDb;
use crate::testkit::{library, people};
use janus_base::testkit::input;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;

/// `pm` leads and `boss` may; `dev`, `web` and `qa` may not; the recruiter makes the suggestions.
fn app(name: &str) -> (Arc<Library>, PathBuf) {
    let dir = janus_base::testkit::scratch::dir(&format!("tidy-{name}"));
    let app = library(&dir);
    people(&app, &[("pm", true), ("boss", true), ("dev", false), ("web", false), ("qa", false), ("recruiter", true)]);
    (app, dir)
}

fn suggest(app: &Library, v: Value) -> std::result::Result<Vec<String>, String> {
    app.suggest_tidy("c1", "recruiter", serde_json::from_value(v).unwrap(), Lang::Zh)
}

fn preset(app: &Library, name: &str, lead: &str, seats: Value) -> Preset {
    app.save_preset(&input(json!({ "name": name, "lead": { "employee": lead }, "seats": seats }))).unwrap()
}

/// What the whole library holds that a suggestion could change.
fn everything(app: &Library) -> Value {
    json!([
        app.k.db.list_config(janus_store::ConfigKind::Employee).unwrap(),
        app.k.db.list_config(janus_store::ConfigKind::Preset).unwrap(),
        app.k.db.list_config(janus_store::ConfigKind::Project).unwrap(),
        app.k.db.list_config(janus_store::ConfigKind::Loop).unwrap(),
        app.tidy(Lang::Zh).unwrap(),
    ])
}

/// Accepting a merge puts one person in place of the other wherever they were: presets, a project's
/// default, its team put together and who keeps its memory, a Loop's watcher and who gets what it
/// finds; two places in one team become one with
/// their clones together. The one merged away is archived with their history, the other's new duty
/// is a version of theirs.
#[test]
fn an_accepted_merge_takes_over_every_place() {
    let (app, dir) = app("merge");
    let folder = |name: &str| {
        let path = dir.join(name);
        std::fs::create_dir_all(&path).unwrap();
        path.to_string_lossy().into_owned()
    };
    let seats = json!([{ "employee": "pm" }, { "employee": "web", "clones": 5 }, { "employee": "qa" }, { "employee": "dev", "clones": 6, "job": "后端" }]);
    let both = preset(&app, "研发", "pm", seats);
    let other = preset(&app, "评审", "pm", json!([{ "employee": "pm" }, { "employee": "qa" }]));
    let save = |v: Value| app.save_project(&input(v)).unwrap();
    let one = save(json!({ "name": "官网", "path": folder("a"), "who": { "employee": "web" } }));
    let team =
        json!({ "team": { "lead": { "employee": "pm" }, "seats": [{ "employee": "pm" }, { "employee": "web" }] } });
    let ad_hoc =
        save(json!({ "name": "后台", "path": folder("b"), "who": team.clone(), "keeper": { "employee": "web" } }));

    let def: LoopDef = serde_json::from_value(json!({
        "id": "l", "project": one.id, "name": "看 CI", "by": { "employee": "web" }, "prompt": "看 CI", "schedule": null,
        "to": team, "state": "active", "solo": "r",
    }))
    .unwrap();
    app.k.db.put(&def, now_ms()).unwrap();

    let made = suggest(
        &app,
        json!([{ "merge": { "from": ["web"], "into": "dev", "duty": " 写前后端代码 " }, "why": "都在写代码" }]),
    );
    assert_eq!(made.unwrap(), ["把web并进dev"]);
    let view = serde_json::to_value(app.tidy(Lang::Zh).unwrap()).unwrap();
    let s = &view["suggestions"][0];
    assert_eq!((&s["title"], &s["action"], &s["why"]), (&json!("把web并进dev"), &json!("合并"), &json!("都在写代码")));
    assert_eq!((&s["merge"]["from"][0]["id"], &s["merge"]["into"]["name"]), (&json!("web"), &json!("dev")));
    assert_eq!(s["merge"]["duty"], "写前后端代码");
    assert!(view["line"].as_str().unwrap().contains("1 条建议"), "{view}");
    assert!(!app.employee("web").unwrap().archived(), "nothing changes until it is accepted");

    let said = app.decide_tidy(s["n"].as_i64().unwrap(), true, Lang::Zh).unwrap();
    assert_eq!(said.as_deref(), Some("已并进dev，web归档了，随时能恢复"));
    let seats = app.preset(&both.id).unwrap().seats;
    assert_eq!(
        serde_json::to_value(&seats).unwrap(),
        json!([{ "employee": "pm" }, { "employee": "dev", "clones": 8, "job": "后端" }, { "employee": "qa" }]),
        "one seat, 5 + 6 clones cut to the most there can be"
    );
    assert_eq!(app.preset(&other.id).unwrap().seats, other.seats, "a preset without them is as it was");
    assert_eq!(app.project(&one.id).unwrap().who, Who::Employee("dev".into()));
    let ad_hoc = app.project(&ad_hoc.id).unwrap();
    assert_eq!(ad_hoc.keeper, Some(One::Employee("dev".into())));
    assert!(matches!(&ad_hoc.who, Who::Team(t) if t.has(&One::Employee("dev".into())) && t.seats.len() == 2));
    let l = app.loop_defs().unwrap().remove(0);
    assert_eq!(l.by, One::Employee("dev".into()));
    assert!(matches!(&l.to, Some(Who::Team(t)) if t.has(&One::Employee("dev".into())) && t.seats.len() == 2));
    assert!(app.employee("web").unwrap().archived());
    assert_eq!(app.employee("dev").unwrap().duty, "写前后端代码");
    // Someone who had the Loop open from before does not put web back.
    let stale = LoopDef { name: "改名".into(), ..def.clone() };
    assert!(app.save_loop(Some(&def), &stale, || panic!("nothing is done first")).is_err());
    assert_eq!(app.loop_defs().unwrap(), std::slice::from_ref(&l));
    let back = LoopDef { by: One::Employee("web".into()), ..l.clone() };
    assert!(app.save_loop(Some(&l), &back, || Ok(())).is_err(), "nor name one who is archived");
    app.save_loop(Some(&l), &LoopDef { name: "改名".into(), ..l.clone() }, || Ok(())).unwrap();
    let kept = app.k.db.employee_revisions("dev").unwrap().pop().unwrap();
    assert_eq!((kept.by, kept.reason.as_str()), (Editor::Proposal { chat: "c1".into() }, "都在写代码"));
    assert!(app.tidy(Lang::Zh).unwrap().suggestions.is_empty(), "decided");
}

/// A project still being cloned keeps whom it is given to from being archived, and a merge puts the
/// other there: what comes of the clone is given to them.
#[test]
fn a_merge_reaches_a_project_being_cloned() {
    let (app, dir) = app("cloning");
    let project = Project {
        id: "w1".into(),
        name: "官网".into(),
        path: dir.join("site").to_string_lossy().into_owned(),
        who: Who::Employee("web".into()),
        ..Default::default()
    };
    let clone = ProjectClone { project, url: "https://h/site".into(), started_at: 1, failure: None };
    app.k.db.put(&clone, 1).unwrap();
    let kept = app.archive_employee("web").unwrap_err().to_string();
    assert!(kept.contains("项目「官网」还在用它"), "{kept}");
    suggest(&app, json!([{ "merge": { "from": ["web"], "into": "dev" }, "why": "x" }])).unwrap();
    app.decide_tidy(app.tidy(Lang::Zh).unwrap().suggestions[0].n, true, Lang::Zh).unwrap();
    assert!(app.employee("web").unwrap().archived() && app.projects().unwrap().is_empty());
    // The clone ends with what it began with in hand.
    crate::clone::tests::ended_well(&app, clone);
    assert_eq!(app.project("w1").unwrap().who, Who::Employee("dev".into()));
}

/// A lead merged into someone who may lead hands the team over, as one seat with one clone; into
/// someone who may not, the merge is refused with why, where it is suggested.
#[test]
fn a_team_keeps_a_lead_who_can_lead() {
    let (app, _dir) = app("lead");
    let p = preset(
        &app,
        "研发",
        "pm",
        json!([{ "employee": "boss", "clones": 3 }, { "employee": "pm" }, { "employee": "dev" }]),
    );
    let err = suggest(&app, json!([{ "merge": { "from": ["pm"], "into": "qa" }, "why": "x" }])).unwrap_err();
    assert!(err.contains("第 1 条") && err.contains("团队预设「研发」") && err.contains("没有开启"), "{err}");
    suggest(&app, json!([{ "merge": { "from": ["pm"], "into": "boss" }, "why": "都带队" }])).unwrap();
    app.decide_tidy(app.tidy(Lang::Zh).unwrap().suggestions[0].n, true, Lang::Zh).unwrap();
    let p = app.preset(&p.id).unwrap();
    assert_eq!(p.lead, One::Employee("boss".into()));
    assert_eq!(serde_json::to_value(&p.seats).unwrap(), json!([{ "employee": "boss" }, { "employee": "dev" }]));
}

/// A set that says something wrong is refused whole, naming which and why; what was suggested before
/// it stays.
#[test]
fn a_wrong_suggestion_is_refused_with_why() {
    let (app, _dir) = app("wrong");
    preset(&app, "二人组", "pm", json!([{ "employee": "pm" }, { "employee": "dev" }]));
    let unbound = EmployeeInput { id: "new".into(), name: "new".into(), ..Default::default() };
    app.save_employee(&unbound).unwrap();
    app.save_employee(&EmployeeInput { id: "gone".into(), name: "gone".into(), ..Default::default() }).unwrap();
    app.archive_employee("gone").unwrap();
    suggest(&app, json!([{ "archive": { "who": "web" }, "why": "没用过" }])).unwrap();
    let merge = |from: Value, into: &str| json!({ "merge": { "from": from, "into": into }, "why": "x" });
    let archive = |who: &str| json!({ "archive": { "who": who }, "why": "x" });
    for (bad, why) in [
        (json!([]), "至少要有一条"),
        (json!([{ "archive": { "who": "web" }, "why": " " }]), "为什么"),
        (json!([{ "why": "x" }]), "写一个"),
        (json!([{ "archive": { "who": "web" }, "merge": { "from": ["web"], "into": "dev" }, "why": "x" }]), "写一个"),
        (json!([archive("web"), archive("nobody")]), "第 2 条：没有 id 为 nobody"),
        (json!([archive("gone")]), "已经归档"),
        (json!([merge(json!(["gone"]), "dev")]), "已经归档"),
        (json!([merge(json!(["web"]), "gone")]), "已经归档"),
        (json!([merge(json!([]), "dev")]), "至少要有一个人"),
        (json!([merge(json!(["web", "dev"]), "dev")]), "并进它自己"),
        (json!([archive("recruiter")]), "你自己"),
        (json!([merge(json!(["recruiter"]), "dev")]), "你自己"),
        (json!([archive("web"), merge(json!(["web"]), "dev")]), "第 2 条：「web」在这一批里被归档或合并了两次"),
        (json!([merge(json!(["web", "web"]), "dev")]), "两次"),
        (json!([merge(json!(["web"]), "qa"), archive("qa")]), "不能同时让它走"),
        (json!([archive("dev")]), "团队预设「二人组」里还有它"),
        (json!([merge(json!(["dev"]), "pm")]), "只剩「pm」一个人"),
        (json!([merge(json!(["dev"]), "new")]), "还没有绑定 Agent"),
    ] {
        let err = suggest(&app, bad.clone()).unwrap_err();
        assert!(err.contains(why), "{bad}: {err}");
    }
    assert!(serde_json::from_value::<Vec<Suggested>>(json!([{ "delete": { "who": "web" }, "why": "x" }])).is_err());
    let left = app.tidy(Lang::Zh).unwrap();
    assert_eq!(left.suggestions.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(), ["归档web"]);
}

/// Each is decided once, and a number of a set since replaced decides nothing; one turned down
/// changes nobody.
#[test]
fn a_suggestion_is_decided_once() {
    let (app, _dir) = app("once");
    suggest(&app, json!([{ "archive": { "who": "web" }, "why": "没用过" }])).unwrap();
    let old = app.tidy(Lang::Zh).unwrap().suggestions[0].n;
    suggest(
        &app,
        json!([{ "archive": { "who": "qa" }, "why": "没用过" }, { "archive": { "who": "web" }, "why": "没用过" }]),
    )
    .unwrap();
    assert!(app.decide_tidy(old, true, Lang::Zh).unwrap_err().to_string().contains("被新的一批替换"));
    assert!(!app.employee("web").unwrap().archived() && !app.employee("qa").unwrap().archived());
    let open: Vec<i64> = app.tidy(Lang::Zh).unwrap().suggestions.iter().map(|s| s.n).collect();
    assert_eq!(app.decide_tidy(open[0], false, Lang::Zh).unwrap(), None);
    assert!(!app.employee("qa").unwrap().archived(), "turned down");
    assert_eq!(app.decide_tidy(open[1], true, Lang::Zh).unwrap().as_deref(), Some("web归档了，随时能恢复"));
    assert!(app.decide_tidy(open[1], true, Lang::Zh).is_err(), "once");
}

/// What changed since a suggestion was made is checked again when it is accepted: one that no
/// longer works changes nothing at all and stays open; one about someone archived since is gone.
#[test]
fn an_accept_that_fails_changes_nothing() {
    let (app, _dir) = app("late");
    let p = preset(&app, "研发", "pm", json!([{ "employee": "pm" }, { "employee": "web" }, { "employee": "qa" }]));
    suggest(&app, json!([{ "merge": { "from": ["web", "boss"], "into": "dev", "duty": "写代码" }, "why": "x" }]))
        .unwrap();
    // `boss` leads another team since, which `dev` cannot.
    let later = preset(&app, "后来的", "boss", json!([{ "employee": "boss" }, { "employee": "qa" }]));
    let before = everything(&app);
    let n = app.tidy(Lang::Zh).unwrap().suggestions[0].n;
    let err = app.decide_tidy(n, true, Lang::Zh).unwrap_err().to_string();
    assert!(err.contains("团队预设「后来的」由「boss」带队"), "{err}");
    assert_eq!(everything(&app), before, "the presets, the people and the suggestion are as they were");
    app.delete_preset(&later.id).unwrap();
    app.archive_employee("boss").unwrap();
    assert!(app.tidy(Lang::Zh).unwrap().suggestions.is_empty(), "boss is archived already");
    assert_eq!(app.preset(&p.id).unwrap().seats, p.seats);
}
