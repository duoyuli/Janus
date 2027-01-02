//! What 接口人 was in the middle of when version 173 made it 项目主控 goes on after the upgrade: its chat, the
//! work it handed out, its Loop and a draft of the steward's waiting for it. The data is made as today and
//! written back the way version 172 kept it.

use super::steward::say;
use super::steward_named::{last, notes};
use super::steward_shown::page as steward_page;
use super::*;
use janus_kernel::records::RecordsDb;
use janus_model::loops::WakeReason;
use janus_solos::testkit::{cron, new_loop};
use janus_steward::store::projects::StewardProjectsDb;
use rusqlite::Connection;

/// Every text cell of the database of `dir`, as `f` has it.
fn each_cell(conn: &Connection, mut f: impl FnMut(&str, &str, &str)) {
    let tables: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND sql NOT LIKE '%VIRTUAL%' AND name NOT LIKE 'sqlite_%'")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    for table in tables {
        let columns: Vec<String> = conn
            .prepare("SELECT name FROM pragma_table_info(?1)")
            .unwrap()
            .query_map([&table], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        for column in columns {
            let sql = format!("SELECT \"{column}\" FROM \"{table}\" WHERE typeof(\"{column}\") = 'text'");
            let cells: Vec<String> =
                conn.prepare(&sql).unwrap().query_map([], |r| r.get(0)).unwrap().flatten().collect();
            for cell in cells {
                f(&table, &column, &cell);
            }
        }
    }
}

/// The data of `dir` as version 172 kept it: 接口人 (`liaison`) wherever 项目主控 is.
fn as_172(dir: &Path) {
    let layout = janus_base::layout::Layout::new(dir);
    let conn = Connection::open(layout.db()).unwrap();
    let mut old: Vec<(String, String, String)> = vec![];
    each_cell(&conn, |table, column, cell| {
        if cell.contains("project-hub") || cell.contains("project_hub") || cell.contains("项目主控") {
            old.push((table.into(), column.into(), cell.into()));
        }
    });
    for of in ["configs", "solos", "events", "steward_dispatches", "steward_activity"] {
        assert!(old.iter().any(|(table, ..)| table == of), "{of} names it: {old:?}");
    }
    for (table, column, cell) in old {
        let then = cell
            .replace("\"to\":\"project_hub\"", "\"to\":\"liaison\"")
            .replace("project-hub", "liaison")
            .replace("项目主控", "接口人");
        let sql = format!("UPDATE \"{table}\" SET \"{column}\" = ?1 WHERE \"{column}\" = ?2");
        conn.execute(&sql, [&then, &cell]).unwrap();
    }
    janus_migrations::testkit::before_files(&conn);
    conn.pragma_update(None, "user_version", 172).unwrap();
    std::fs::rename(layout.employee("project-hub"), layout.employee("liaison")).unwrap();
}

/// Whether `v` has `word` as a whole value somewhere: an id or a name, not words someone said.
fn names(v: &Value, word: &str) -> bool {
    match v {
        Value::String(s) => s == word,
        Value::Array(list) => list.iter().any(|v| names(v, word)),
        Value::Object(fields) => fields.values().any(|v| names(v, word)),
        _ => false,
    }
}

async fn call(h: &Harness, solo: &str, name: &str, args: Value) -> String {
    let (text, err) = tool(&h.app, solo, "lead", name, args).await;
    assert!(!err, "{text}");
    text
}

/// `solo` hands `goal` to the Agent: the id of the chat it is done in, once that has said something.
async fn hand_out(h: &Harness, solo: &str, goal: &str) -> String {
    let told = call(h, solo, "dispatch", json!({ "goal": goal, "to": "fake" })).await;
    let id = told.strip_prefix("派出去了：").and_then(|t| t.split_once('，')).unwrap_or_else(|| panic!("{told}")).0;
    wait_until(&h.app, id, "the work is done", |e| has(e, "member.message")).await;
    id.to_string()
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_liaison_was_doing_goes_on_as_the_project_hubs() {
    // No path says `project-hub`: it would be written back too.
    for (file, called) in [("upgrade-173", None), ("upgrade-173-named", Some("小王"))] {
        let mut h = notes(file);
        h.app.solos.follow_dispatched();
        let mut hub = h.app.k.db.get_config(ConfigKind::Employee, "project-hub").unwrap().unwrap();
        match called {
            None => hub["defaultName"] = json!(true),
            Some(name) => hub["name"] = json!(name),
        }
        h.app.k.db.put_config(ConfigKind::Employee, "project-hub", &hub, now_ms()).unwrap();
        let picture = h.app.k.cfg.layout.employee_avatar("project-hub");
        std::fs::create_dir_all(picture.parent().unwrap()).unwrap();
        std::fs::write(&picture, b"png").unwrap();

        // A chat of its, which the steward passed something to and which handed work out; a Loop; a draft.
        let ask = |project: &str, goal: &str| {
            format!("{goal}\ncall dispatch {}", json!({ "project": project, "goal": goal }))
        };
        say(&h.app, &ask("笔记", "理一理")).await;
        let desk = last(&h);
        wait_until(&h.app, &desk, "it answers", |e| replied(e, "理一理")).await;
        let work = hand_out(&h, &desk, "写说明").await;
        let (watch, session) = new_loop(&h.app.solos, "看看 CI", cron("0 9 * * *"), true).await;
        wait_until(&h.app, &session, "the first wake", |e| has(e, "loop.slept")).await;
        let drafted = say(&h.app, &ask("ws", "整理发布说明")).await;
        assert!(drafted.contains("草稿 1"), "{drafted}");
        let resting = || h.app.solos.solo(&desk).is_some_and(|s| s.hub.st.lock().unwrap().main.idle_since().is_some());
        assert!(settle(&h.app, Duration::from_secs(60), resting).await);

        stop(&h.app).await;
        as_172(&h.dir);
        let layout = janus_base::layout::Layout::new(&h.dir);
        let (db, report) = janus_migrations::open(&layout, janus_model::testkit::default_employees()).unwrap();
        assert_eq!(report.from, 172);
        drop(db);
        let conn = Connection::open(layout.db()).unwrap();
        assert_eq!(crate::app::data_shape::problems(&conn).unwrap(), Vec::<String>::new());
        each_cell(&conn, |table, column, cell| {
            let v = serde_json::from_str(cell).unwrap_or_else(|_| json!(cell));
            assert!(!names(&v, "liaison") && !names(&v, "接口人"), "{table}.{column}: {cell}");
        });
        drop(conn);
        h.app = served_app(&h.dir, |c| c.runs.max_running_runs = 1);
        h.app.recover().unwrap();
        janus_steward::testkit::stand_in_sidecar(&h.app.steward);
        h.app.steward.watch_team_messages();
        h.app.solos.follow_dispatched();

        let name = called.unwrap_or("项目主控");
        let hub = h.app.k.db.get_config(ConfigKind::Employee, "project-hub").unwrap().unwrap();
        assert_eq!((&hub["name"], &hub["seed"]["id"]), (&json!(name), &json!("project-hub")));
        assert!(h.app.k.db.get_config(ConfigKind::Employee, "liaison").unwrap().is_none());
        assert!(picture.exists() && !layout.employee("liaison").exists());

        // The chat answers, knows what it handed out, and hands out more.
        let shown = page(&h, &desk).await;
        assert_eq!(shown["members"][0]["name"], name, "{}", shown["members"]);
        say(&h.app, &format!("接着做\ncall send {}", json!({ "to": desk, "text": "再理一遍" }))).await;
        wait_until(&h.app, &desk, "it goes on", |e| replied(e, "来自用户的管家，转述用户的话：再理一遍")).await;
        let status = call(&h, &desk, "status", json!({})).await;
        assert!(status.contains(&work), "{status}");
        let more = hand_out(&h, &desk, "补一段例子").await;
        assert_eq!(h.app.k.db.record(&more).unwrap().unwrap().origin.chat_id(), Some(desk.as_str()));

        // The Loop wakes, in the session it had.
        assert_eq!(h.app.solos.loop_of(&session).map(|d| d.id).as_deref(), Some(watch.as_str()));
        h.app.solos.wake_loop(&watch, WakeReason::Manual).await.unwrap();
        wait_until(&h.app, &session, "it wakes again", |e| count(e, "loop.slept") == 2).await;
        hand_out(&h, &session, "修 CI").await;

        // The draft goes to it.
        let page = steward_page(&h).await;
        assert!(page["projects"]["projectHub"]["problem"].is_null(), "{}", page["projects"]["projectHub"]);
        let sent = say(&h.app, "派1").await;
        assert!(sent.starts_with("已派出草稿 1") && sent.contains("ws 项目的主控"), "{sent}");
        let run = h.app.k.db.dispatches(0).unwrap().into_iter().find(|d| d.goal.contains("整理发布说明")).unwrap();
        let chat = h.app.k.db.record(&run.run.unwrap()).unwrap().unwrap();
        assert_eq!(chat.snapshot["members"][0]["employee"], "project-hub");
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}
