//! Upgrades of the steward's data from version 62 on, read with today's code.

use super::*;
use janus_steward::store::StewardDb;
use janus_steward::store::channels::ChannelKind;
use janus_steward::store::projects::StewardProjectsDb;
use janus_steward::store::wiki::WikiDb;

/// Version 64: times of day become minutes; the empty brief time none, a text that names no
/// minute the default. Run again, it changes nothing; what comes out reads as today's settings.
#[test]
fn times_of_day_become_minutes() {
    let path = temp_path("times-of-day");
    drop(janus_migrations::testkit::open_db(&path).unwrap());
    let mut conn = Connection::open(&path).unwrap();
    conn.execute("DELETE FROM configs WHERE kind = 'steward'", []).unwrap();
    for (id, brief, from, to) in [("a", "07:05", "23:30", "06:00"), ("b", "", "25:00", "x")] {
        let mut s = serde_json::to_value(janus_steward::Settings::default()).unwrap();
        s["briefAt"] = json!(brief);
        s["quietFrom"] = json!(from);
        s["quietTo"] = json!(to);
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('steward', ?1, ?2, 0)",
            params![id, s.to_string()],
        )
        .unwrap();
    }
    let tx = conn.transaction().unwrap();
    let step = Step::Custom(janus_migrations::steps::steward::times_of_day_in_minutes);
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 2);
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 0, "run again, nothing to change");
    tx.commit().unwrap();
    let times = |id: &str| {
        let v = janus_migrations::testkit::config(&conn, "steward", id);
        (v["briefAt"].clone(), v["quietFrom"].clone(), v["quietTo"].clone())
    };
    assert_eq!(times("a"), (json!(7 * 60 + 5), json!(23 * 60 + 30), json!(6 * 60)));
    assert_eq!(times("b"), (json!(null), json!(22 * 60), json!(8 * 60)));
    // Version 174 takes one without a brief to one turned off, its time the usual.
    let tx = conn.transaction().unwrap();
    let step = Step::Custom(janus_migrations::steps::steward_briefs::all_on_the_briefs_page);
    tx.execute("UPDATE configs SET data = json_remove(data, '$.briefOn')", []).unwrap();
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 2);
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 0, "run again, nothing to change");
    tx.commit().unwrap();
    let brief = |id: &str| {
        let s: janus_steward::Settings =
            serde_json::from_value(janus_migrations::testkit::config(&conn, "steward", id)).unwrap();
        (s.brief_on, s.brief_at.text())
    };
    assert_eq!((brief("a"), brief("b")), ((true, "07:05".into()), (false, "08:30".into())));
}

/// Version 65: a key saved before versions gets one, in its file and the settings; the file keeps
/// the key and stays private. Run again, it changes nothing; a key with its version is left alone.
#[test]
fn a_key_saved_before_versions_gets_one() {
    let path = temp_path("key-versions");
    let home = janus_migrations::testkit::home_of(&path).to_path_buf();
    drop(janus_migrations::testkit::open_db(&path).unwrap());
    let file = home.join("data/secrets/steward/key.json");
    janus_base::util::write_private(&file, br#"{"key":"sk-old"}"#).unwrap();
    let mut conn = Connection::open(&path).unwrap();
    let s = serde_json::to_value(janus_steward::Settings::default()).unwrap();
    conn.execute(
        "INSERT OR REPLACE INTO configs (kind, id, data, updated_at) VALUES ('steward', 'steward', ?1, 0)",
        params![s.to_string()],
    )
    .unwrap();
    let tx = conn.transaction().unwrap();
    let step = Step::Home(janus_migrations::steps::steward::keys_saved_before_versions_get_one);
    assert_eq!(apply(&tx, &step, &given(Some(&home))).unwrap(), 1);
    assert_eq!(apply(&tx, &step, &given(Some(&home))).unwrap(), 0, "run again, nothing to change");
    tx.commit().unwrap();
    let key: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let version = key["version"].as_str().unwrap();
    assert_eq!(key["key"], "sk-old");
    assert!(!version.is_empty());
    assert_eq!(janus_migrations::testkit::config(&conn, "steward", "steward")["keyVersion"], version);
    assert!(janus_base::testkit::system::is_owner_only(&file));

    // Stopped after the file was written: the settings take the file's version.
    conn.execute("UPDATE configs SET data = json_set(data, '$.keyVersion', '') WHERE kind = 'steward'", []).unwrap();
    let tx = conn.transaction().unwrap();
    assert_eq!(apply(&tx, &step, &given(Some(&home))).unwrap(), 1);
    tx.commit().unwrap();
    assert_eq!(janus_migrations::testkit::config(&conn, "steward", "steward")["keyVersion"], version);
}

/// Version 93: the steward's tables, the values it keeps and its settings take the names its
/// screens use, and the WeChat token's file follows; what reads them reads what was there. Run
/// again, it changes nothing.
#[test]
fn steward_names_follow_the_screens() {
    let path = temp_path("steward-names");
    let home = janus_migrations::testkit::home_of(&path).to_path_buf();
    drop(janus_migrations::testkit::open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    janus_migrations::testkit::rewind(&conn, 92);
    conn.execute_batch(
        r#"INSERT INTO steward_messages (id, kind, text, at, via, images, looked) VALUES ('u1', 'user', '帮我', 1, 'weixin', '[]', '[]');
           INSERT INTO steward_delegations (id, said, via, said_at, words, team, goal, context, state, code, run, created_at)
             VALUES ('d1', 'u1', 'weixin', 1, '帮我', 'w', 'g', '', 'dispatched', NULL, 'r1', 1);
           INSERT INTO steward_follow_ups (id, text, created_at, run) VALUES ('f1', '回复', 0, 'r1');
           INSERT INTO steward_team_notes (message, run, seq, kind, n, key) VALUES ('u1', 'r1', 1, 'asked', 1, NULL);
           INSERT INTO steward_log (id, kind, data, at) VALUES
             ('l1', 'delegated', '{"delegation":"d1","run":"r1","team":"T","goal":"g"}', 1),
             ('l2', 'drafted', '{"delegation":"d1","team":"T","goal":"g","code":1}', 2),
             ('l3', 'reviewed', '{"changed":2}', 3);
           INSERT INTO steward_suggestions (id, page, item, action, was, text, why, refs, state, created_at)
             VALUES ('g1', '我', NULL, 'edit', '', 't', 'w', '[]', 'accepted', 0);
           INSERT INTO steward_items (id, source, key, title, body, at, seen_at, link) VALUES
             ('i1', 's1', 'janus:teams:r1', 'Janus 团队 · 做', 'Janus 团队 · /w', 0, 0, ''),
             ('i2', 's1', 'janus:teams:r2', 'Janus teams · do', 'Janus teams · /w', 0, 0, ''),
             ('i3', 's1', 'janus:chats:c1', 'Janus 对话 · 你好', 'Janus 对话 · /w', 0, 0, '');"#,
    )
    .unwrap();
    let mut s = serde_json::to_value(janus_steward::Settings::default()).unwrap();
    let o = s.as_object_mut().unwrap();
    for since in ["briefPush", "pushTo"] {
        o.remove(since);
    }
    o.insert("briefWeixin".into(), json!(true));
    let source = json!({ "id": "s1", "kind": "sessions", "name": "", "enabled": true, "path": "", "records": [],
                         "janus": ["chats", "teams"], "apps": [], "tidy": "off", "createdAt": 0 });
    for (kind, id, data) in [("steward", "steward", s), ("steward_source", "s1", source)] {
        conn.execute(
            "INSERT OR REPLACE INTO configs (kind, id, data, updated_at) VALUES (?1, ?2, ?3, 0)",
            params![kind, id, data.to_string()],
        )
        .unwrap();
    }
    janus_base::util::write_private(&home.join("data/secrets/steward/weixin.json"), b"{}").unwrap();
    drop(conn);

    let (db, _) = janus_migrations::testkit::open_db(&path).unwrap();
    assert_eq!(db.messages(0).unwrap()[0].via, janus_steward::store::Via::Channel(ChannelKind::Wechat));
    let d = db.dispatch("d1").unwrap().unwrap();
    assert_eq!(
        (d.asked.via(), d.run.as_deref()),
        (janus_steward::store::Via::Channel(ChannelKind::Wechat), Some("r1"))
    );
    assert_eq!(db.follow_up("f1").unwrap().unwrap().sent.map(|t| t.run).as_deref(), Some("r1"));
    let kinds: Vec<(String, janus_steward::store::activity::ActivityKind)> = db
        .activity(10)
        .unwrap()
        .into_iter()
        .filter(|a| a.id.starts_with('l'))
        .map(|a| (a.id.clone(), a.kind()))
        .collect();
    use janus_steward::store::activity::ActivityKind::{Dispatched, Drafted, Revisited};
    assert_eq!(kinds, [("l3".into(), Revisited), ("l2".into(), Drafted), ("l1".into(), Dispatched)]);
    drop(db);
    assert!(home.join("data/secrets/steward/wechat.json").exists());
    assert!(!home.join("data/secrets/steward/weixin.json").exists());
    let mut conn = Connection::open(&path).unwrap();
    let state: String =
        conn.query_row("SELECT state FROM steward_suggestions WHERE id = 'g1'", [], |r| r.get(0)).unwrap();
    assert_eq!(state, "adopted");
    let items: Vec<(String, String, String)> = conn
        .prepare("SELECT key, title, body FROM steward_items ORDER BY id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let item = |k: &str, t: &str, b: &str| (k.to_string(), t.to_string(), b.to_string());
    assert_eq!(
        items,
        [
            item("janus:runs:r1", "Janus 任务 · 做", "Janus 任务 · /w"),
            item("janus:runs:r2", "Janus runs · do", "Janus runs · /w"),
            item("janus:chats:c1", "Janus 对话 · 你好", "Janus 对话 · /w"),
        ]
    );
    let s = janus_migrations::testkit::config(&conn, "steward", "app");
    assert_eq!((s.get("briefWeixin"), &s["briefPush"]), (None, &json!(true)), "briefPush since version 178");
    assert_eq!(janus_migrations::testkit::config(&conn, "steward_source", "s1")["janus"], json!(["chats", "runs"]));
    let old: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE name LIKE '%weixin%' OR name LIKE '%delegation%'
               OR name IN ('steward_log', 'steward_log_at', 'steward_team_notes', 'steward_context')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(old, 0, "no table or index keeps an old name");
    janus_migrations::testkit::before_channels(&conn);
    let tx = conn.transaction().unwrap();
    let step = Step::Custom(janus_migrations::steps::steward::names_follow_the_screens);
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 0, "run again, nothing to change");
    let step = Step::Home(janus_migrations::steps::steward::wechat_token_file);
    assert_eq!(apply(&tx, &step, &given(Some(&home))).unwrap(), 0, "run again, nothing to move");
}

#[test]
fn log_rows_fit_their_kind_or_go() {
    let path = temp_path("log-shapes");
    drop(janus_migrations::testkit::open_db(&path).unwrap());
    let mut conn = Connection::open(&path).unwrap();
    // As version 92 named them; opening the database again takes them to the latest names.
    janus_migrations::testkit::rewind(&conn, 92);
    let rows = [
        // As each release wrote them: they stay as they are.
        ("w1", "wiki", r#"{"page":"人/张三","commit":"c1","author":"steward@janus.local","line":"加了","by":"a1"}"#),
        ("f1", "follow_up", r#"{"followUp":"t1","text":"回复王总","by":null}"#),
        ("c1", "follow_up_changed", r#"{"followUp":"t1","text":"b","due":null,"was":{"text":"a","due":5},"why":"w"}"#),
        ("o1", "organized", r#"{"since":1,"until":2,"count":0}"#),
        ("b1", "brief", r#"{"brief":"m1","collected":[{"source":"s","name":"文件夹","count":3}]}"#),
        ("d1", "delegated", r#"{"delegation":"g1","run":"r","team":"T","goal":"做"}"#),
        ("d2", "delegated", r#"{"followUp":"t1","run":"r","team":"T","goal":"做"}"#),
        ("r1", "drafted", r#"{"delegation":"g1","team":"T","goal":"做","code":1}"#),
        ("q1", "answered", r#"{"run":"r","team":"T","n":3,"answer":"好"}"#),
        // Written by the assistant before it was the steward: the person's.
        ("w2", "wiki", r#"{"page":"人/李四","commit":"c2","author":"assistant@janus.local","line":"改了"}"#),
        // Not of any kind's shape: they go.
        ("x1", "memory", r#"{"text":"old"}"#),
        ("x2", "organized", "not json"),
        ("x3", "organized", r#"{"since":1,"until":2}"#),
        ("x4", "delegated", r#"{"run":"r","team":"T","goal":"做"}"#),
        ("x5", "wiki", r#"{"page":"p","commit":"c","author":"someone@else","line":"l"}"#),
        ("x6", "stopped", r#"{"run":"r","team":"T","by":7}"#),
    ];
    for (id, kind, data) in rows {
        conn.execute("INSERT INTO steward_log (id, kind, data, at) VALUES (?1, ?2, ?3, 0)", params![id, kind, data])
            .unwrap();
    }
    let tx = conn.transaction().unwrap();
    let step = Step::Custom(janus_migrations::steps::steward::log_rows_fit_their_kind);
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 7, "one repaired, six gone");
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 0, "run again, nothing to change");
    tx.commit().unwrap();
    let data = |id: &str| -> Option<String> {
        rusqlite::OptionalExtension::optional(
            conn.query_row("SELECT data FROM steward_log WHERE id = ?1", [id], |r| r.get(0)),
        )
        .unwrap()
    };
    for (id, _, stored) in &rows[..9] {
        assert_eq!(data(id).as_deref(), Some(*stored), "{id} stays as it was");
    }
    let w2: Value = serde_json::from_str(&data("w2").unwrap()).unwrap();
    assert_eq!(w2["author"], "person@janus.local");
    for id in ["x1", "x2", "x3", "x4", "x5", "x6"] {
        assert_eq!(data(id), None, "{id} goes");
    }
    drop(conn);
    // What is left reads as its kind.
    let (db, _) = janus_migrations::testkit::open_db(&path).unwrap();
    assert_eq!(db.activity(100).unwrap().len(), 9, "every row but the look over what came in");
}

/// Version 106: an answer keeps the wiki pages its run was given by name; the answers before
/// were given none. Run again, it changes nothing.
#[test]
fn answers_keep_the_pages_given() {
    let path = temp_path("steward-pages-given");
    drop(janus_migrations::testkit::open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    janus_migrations::testkit::rewind(&conn, 105);
    conn.execute_batch(
        "INSERT INTO steward_messages (id, kind, text, at, via, images, looked) VALUES ('a1', 'reply', '好', 1, 'app', '[]', '[]');",
    )
    .unwrap();
    drop(conn);
    let (db, report) = janus_migrations::testkit::open_db(&path).unwrap();
    assert_eq!(changed(&report), [(106, 1), (112, 2), (123, 4), (124, 2), (132, 2), (137, 1), (153, 1)]);
    assert!(db.message("a1").unwrap().unwrap().pages.is_empty());
    drop(db);
    let conn = Connection::open(&path).unwrap();
    janus_migrations::testkit::before_files(&conn);
    conn.pragma_update(None, "user_version", 105).unwrap();
    drop(conn);
    let (_, report) = janus_migrations::testkit::open_db(&path).unwrap();
    assert_eq!(changed(&report), []);
}
