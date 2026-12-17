//! Data upgrade tests of the steward's data from version 62 on (`steps::steward`).

use super::tests::temp_path;
use super::*;
use serde_json::json;

/// The rows of `steward_items`, by id, with their keys.
fn keys(conn: &Connection) -> Vec<(String, String)> {
    conn.prepare("SELECT id, key FROM steward_items ORDER BY id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

#[test]
fn notifications_kept_by_row_take_their_key_once() {
    use std::os::unix::fs::MetadataExt;
    const SLACK: &str = "com.tinyspeck.slackmacgap";
    let path = temp_path("notices-by-row");
    drop(super::tests::open(&path).unwrap());
    // Notification Center's database: rows 1 (with an id) and 2 (without) of Slack, 3 of WeChat.
    let nc = path.parent().unwrap().join("usernoted-db");
    let n = Connection::open(&nc).unwrap();
    n.execute_batch(
        "CREATE TABLE app (app_id INTEGER PRIMARY KEY, identifier TEXT);
         CREATE TABLE record (rec_id INTEGER PRIMARY KEY, app_id INTEGER, uuid BLOB, data BLOB, delivered_date REAL);
         INSERT INTO app VALUES (1, 'com.tinyspeck.slackmacgap'), (2, 'com.tencent.xinWeChat');
         INSERT INTO record VALUES (1, 1, x'0c', x'', 100.0), (2, 1, NULL, x'', 200.0), (3, 2, x'0d', x'', 300.0),
           (4, 1, x'0e', x'', 400.0), (5, 1, x'0f', x'', 500.0);",
    )
    .unwrap();
    drop(n);
    let ino = std::fs::metadata(&nc).unwrap().ino();
    let ms = |s: f64| ((s + 978_307_200.0) * 1000.0) as i64;
    let mut conn = Connection::open(&path).unwrap();
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('steward_source', 'n', json_object('id', 'n',
           'kind', 'notifications', 'path', ?1), 0), ('steward_source', 'gone', json_object('id', 'gone',
           'kind', 'notifications', 'path', '/nowhere/db'), 0)",
        params![nc.to_string_lossy()],
    )
    .unwrap();
    let item = |id: &str, source: &str, key: &str, app: &str, at: i64| {
        conn.execute(
            "INSERT INTO steward_items (id, source, key, title, body, at, seen_at, link) VALUES (?1, ?2, ?3, ?4, '', ?5, 0, '')",
            params![id, source, key, format!("{app} · 消息"), at],
        )
        .unwrap();
    };
    item("i1", "n", "1", SLACK, ms(100.0));
    item("i2", "n", "2", SLACK, ms(200.0));
    // Row 3 is WeChat's, not Slack's: another notification, under a replaced database.
    item("i3", "n", "3", SLACK, ms(300.0));
    // Delivered at another time: another notification.
    item("i4", "n", "4", SLACK, ms(401.0));
    // Kept again since under the new key: the old one stays as it is.
    item("i5", "n", "5", SLACK, ms(500.0));
    item("i5-new", "n", "uuid:0f", SLACK, ms(500.0));
    // A database that cannot be opened leaves its items alone.
    item("i6", "gone", "1", SLACK, ms(100.0));
    // Keys from version 43 on are left alone.
    item("i7", "n", "uuid:0c0c", SLACK, ms(100.0));

    let tx = conn.transaction().unwrap();
    let step = Step::Custom(steps::steward::notices_kept_by_row_take_their_key);
    assert_eq!(apply(&tx, &step, None).unwrap(), 2);
    tx.commit().unwrap();
    let want: Vec<(String, String)> = [
        ("i1", "uuid:0c".to_string()),
        ("i2", format!("row:{ino}:2@{}", ms(200.0))),
        ("i3", "3".into()),
        ("i4", "4".into()),
        ("i5", "5".into()),
        ("i5-new", "uuid:0f".into()),
        ("i6", "1".into()),
        ("i7", "uuid:0c0c".into()),
    ]
    .into_iter()
    .map(|(a, b)| (a.to_string(), b))
    .collect();
    assert_eq!(keys(&conn), want);
    // Run again, nothing changes.
    let tx = conn.transaction().unwrap();
    assert_eq!(apply(&tx, &step, None).unwrap(), 0);
}

/// The names of `table`'s columns.
fn columns(conn: &Connection, table: &str) -> Vec<String> {
    conn.prepare(&format!("SELECT name FROM pragma_table_info('{table}')"))
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

#[test]
fn columns_only_ever_written_go_and_the_rows_stay() {
    let path = temp_path("write-only-columns");
    drop(super::tests::open(&path).unwrap());
    let mut conn = Connection::open(&path).unwrap();
    super::tests::tables_before_judging_went(&conn, "steward_");
    // As version 62 left them.
    conn.execute_batch(
        "ALTER TABLE steward_decisions ADD COLUMN why TEXT; ALTER TABLE steward_decisions ADD COLUMN note TEXT;
         ALTER TABLE steward_decisions ADD COLUMN grp INTEGER;
         ALTER TABLE steward_evidence ADD COLUMN observed_at INTEGER NOT NULL DEFAULT 0;
         INSERT INTO steward_decisions (event, batch, attempt, kind, why, note, grp, message, at)
           VALUES ('e1', 'b', 'a', 'skip', 'other', '广告', NULL, NULL, 1), ('e2', 'b', 'a', 'tell', NULL, NULL, 0, 'm', 1);
         INSERT INTO steward_evidence (id, source, app, record, record_by, digest, delivered_at, observed_at)
           VALUES ('v1', 'n', 'app', 'r', 'uuid', 'd', 1, 2);",
    )
    .unwrap();
    let tx = conn.transaction().unwrap();
    let step = Step::Custom(steps::steward::write_only_columns_go);
    assert_eq!(apply(&tx, &step, None).unwrap(), 4);
    assert_eq!(apply(&tx, &step, None).unwrap(), 0, "run again, nothing to drop");
    tx.commit().unwrap();
    let decisions = columns(&conn, "steward_decisions");
    assert!(!["why", "note", "grp"].iter().any(|c| decisions.contains(&c.to_string())), "{decisions:?}");
    assert!(!columns(&conn, "steward_evidence").contains(&"observed_at".to_string()));
    let kinds: Vec<(String, Option<String>)> = conn
        .prepare("SELECT kind, message FROM steward_decisions ORDER BY event")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(kinds, [("skip".into(), None), ("tell".into(), Some("m".into()))]);
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM steward_evidence", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1);
}

/// Version 64: times of day become minutes; the empty brief time none, a text that names no
/// minute the default. Run again, it changes nothing; what comes out reads as today's settings.
#[test]
fn times_of_day_become_minutes() {
    let path = temp_path("times-of-day");
    drop(super::tests::open(&path).unwrap());
    let mut conn = Connection::open(&path).unwrap();
    conn.execute("DELETE FROM configs WHERE kind = 'steward'", []).unwrap();
    for (id, brief, from, to) in [("a", "07:05", "23:30", "06:00"), ("b", "", "25:00", "x")] {
        let mut s = serde_json::to_value(crate::steward::Settings::default()).unwrap();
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
    let step = Step::Custom(steps::steward::times_of_day_in_minutes);
    assert_eq!(apply(&tx, &step, None).unwrap(), 2);
    assert_eq!(apply(&tx, &step, None).unwrap(), 0, "run again, nothing to change");
    tx.commit().unwrap();
    let times = |id: &str| {
        let v = super::tests::config(&conn, "steward", id);
        (v["briefAt"].clone(), v["quietFrom"].clone(), v["quietTo"].clone())
    };
    assert_eq!(times("a"), (json!(7 * 60 + 5), json!(23 * 60 + 30), json!(6 * 60)));
    assert_eq!(times("b"), (json!(null), json!(22 * 60), json!(8 * 60)));
    let b: crate::steward::Settings = serde_json::from_value(super::tests::config(&conn, "steward", "b")).unwrap();
    assert_eq!(b.brief_at, None);
}

/// Version 65: a key saved before versions gets one, in its file and the settings; the file keeps
/// the key and stays private. Run again, it changes nothing; a key with its version is left alone.
#[test]
fn a_key_saved_before_versions_gets_one() {
    use std::os::unix::fs::PermissionsExt;
    let path = temp_path("key-versions");
    let home = super::tests::home_of(&path).to_path_buf();
    drop(super::tests::open(&path).unwrap());
    let file = home.join("data/secrets/steward/key.json");
    crate::base::util::write_private(&file, br#"{"key":"sk-old"}"#).unwrap();
    let mut conn = Connection::open(&path).unwrap();
    let s = serde_json::to_value(crate::steward::Settings::default()).unwrap();
    conn.execute(
        "INSERT OR REPLACE INTO configs (kind, id, data, updated_at) VALUES ('steward', 'steward', ?1, 0)",
        params![s.to_string()],
    )
    .unwrap();
    let tx = conn.transaction().unwrap();
    let step = Step::Home(steps::steward::keys_saved_before_versions_get_one);
    assert_eq!(apply(&tx, &step, Some(&home)).unwrap(), 1);
    assert_eq!(apply(&tx, &step, Some(&home)).unwrap(), 0, "run again, nothing to change");
    tx.commit().unwrap();
    let key: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let version = key["version"].as_str().unwrap();
    assert_eq!(key["key"], "sk-old");
    assert!(!version.is_empty());
    assert_eq!(super::tests::config(&conn, "steward", "steward")["keyVersion"], version);
    assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);

    // Stopped after the file was written: the settings take the file's version.
    conn.execute("UPDATE configs SET data = json_set(data, '$.keyVersion', '') WHERE kind = 'steward'", []).unwrap();
    let tx = conn.transaction().unwrap();
    assert_eq!(apply(&tx, &step, Some(&home)).unwrap(), 1);
    tx.commit().unwrap();
    assert_eq!(super::tests::config(&conn, "steward", "steward")["keyVersion"], version);
}

/// Version 66: names stored as their kind's default are cleared, and the view writes them in the
/// language of the day; a name the person gave stays. Run again, it changes nothing.
#[test]
fn default_source_names_follow_the_language() {
    let path = temp_path("source-names");
    drop(super::tests::open(&path).unwrap());
    let mut conn = Connection::open(&path).unwrap();
    for (id, data) in [
        ("s1", json!({ "id": "s1", "kind": "sessions", "name": "Agent 会话" })),
        ("s2", json!({ "id": "s2", "kind": "notifications", "name": "系统通知" })),
        ("s3", json!({ "id": "s3", "kind": "folder", "name": "notes", "path": "/x/notes" })),
        ("s4", json!({ "id": "s4", "kind": "folder", "name": "我的笔记", "path": "/x/notes" })),
        ("s5", json!({ "id": "s5", "kind": "connector", "name": "日历", "connector": { "preset": "calendar" } })),
        ("s6", json!({ "id": "s6", "kind": "connector", "name": "Wiki", "connector": { "preset": "custom" } })),
    ] {
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('steward_source', ?1, ?2, 0)",
            params![id, data.to_string()],
        )
        .unwrap();
    }
    let tx = conn.transaction().unwrap();
    let step = Step::Custom(steps::steward::default_source_names_go);
    assert_eq!(apply(&tx, &step, None).unwrap(), 4);
    assert_eq!(apply(&tx, &step, None).unwrap(), 0, "run again, nothing to change");
    tx.commit().unwrap();
    let name = |id: &str| super::tests::config(&conn, "steward_source", id)["name"].clone();
    let names: Vec<serde_json::Value> = ["s1", "s2", "s3", "s4", "s5", "s6"].iter().map(|id| name(id)).collect();
    assert_eq!(names, [json!(""), json!(""), json!(""), json!("我的笔记"), json!(""), json!("Wiki")]);
}

/// Version 67: the answers', briefs' and teams' notes' WeChat outcomes move into one outbox, each
/// row of its kind, and the old tables and columns go. Run again, it changes nothing.
#[test]
fn what_goes_to_wechat_is_in_one_outbox() {
    let path = temp_path("weixin-outbox");
    drop(super::tests::open(&path).unwrap());
    let mut conn = Connection::open(&path).unwrap();
    super::tests::before_steward_names(&conn);
    // As version 66 left them.
    conn.execute_batch(
        "DROP TABLE steward_weixin_outbox;
         CREATE TABLE steward_weixin_replies (said TEXT PRIMARY KEY, reply TEXT, outcome TEXT NOT NULL, at INTEGER NOT NULL);
         CREATE TABLE steward_weixin_briefs (brief TEXT PRIMARY KEY, outcome TEXT NOT NULL, at INTEGER NOT NULL);
         ALTER TABLE steward_team_notes ADD COLUMN weixin TEXT; ALTER TABLE steward_team_notes ADD COLUMN weixin_at INTEGER;
         INSERT INTO steward_messages (id, kind, text, at, via, images, looked) VALUES ('t2', 'team', 'x', 7, 'app', '[]', '[]');
         INSERT INTO steward_weixin_replies VALUES ('u1', 'r1', 'sent', 5), ('u2', NULL, 'pending', 6);
         INSERT INTO steward_weixin_briefs VALUES ('b1', 'expired', 3);
         INSERT INTO steward_team_notes (message, run, seq, kind, n, key, weixin, weixin_at)
           VALUES ('t1', 'r', 1, 'asked', 1, NULL, 'pending', 4), ('t2', 'r', 2, 'asked', 2, NULL, 'sent', NULL),
                  ('t3', 'r', 3, 'asked', 3, NULL, NULL, NULL);",
    )
    .unwrap();
    let tx = conn.transaction().unwrap();
    let step = Step::Custom(steps::steward::weixin_outbox_in_one_table);
    assert_eq!(apply(&tx, &step, None).unwrap(), 5);
    assert_eq!(apply(&tx, &step, None).unwrap(), 0, "run again, nothing to move");
    tx.commit().unwrap();
    let rows: Vec<(String, String, Option<String>, String, i64)> = conn
        .prepare("SELECT message, kind, reply, outcome, at FROM steward_weixin_outbox ORDER BY message")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let row = |m: &str, k: &str, reply: Option<&str>, o: &str, at: i64| {
        (m.to_string(), k.to_string(), reply.map(str::to_string), o.to_string(), at)
    };
    assert_eq!(
        rows,
        [
            row("b1", "brief", None, "expired", 3),
            row("t1", "team", None, "pending", 4),
            row("t2", "team", None, "sent", 7),
            row("u1", "answer", Some("r1"), "sent", 5),
            row("u2", "answer", None, "pending", 6),
        ]
    );
    let gone: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE name IN ('steward_weixin_replies', 'steward_weixin_briefs')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(gone, 0);
    assert!(!columns(&conn, "steward_team_notes").contains(&"weixin".to_string()));
}

#[test]
fn log_rows_fit_their_kind_or_go() {
    let path = temp_path("log-shapes");
    drop(super::tests::open(&path).unwrap());
    let mut conn = Connection::open(&path).unwrap();
    // As version 92 named them; opening the database again takes them to the latest names.
    super::tests::rewind(&conn, 92);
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
    let step = Step::Custom(steps::steward::log_rows_fit_their_kind);
    assert_eq!(apply(&tx, &step, None).unwrap(), 7, "one repaired, six gone");
    assert_eq!(apply(&tx, &step, None).unwrap(), 0, "run again, nothing to change");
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
    let (db, _) = super::tests::open(&path).unwrap();
    assert_eq!(db.activity(100).unwrap().len(), 9, "every row but the look over what came in");
}

#[test]
fn answers_kept_but_not_sent_back_are_sending() {
    let path = temp_path("weixin-sending");
    drop(super::tests::open(&path).unwrap());
    let mut conn = Connection::open(&path).unwrap();
    super::tests::before_steward_names(&conn);
    conn.execute_batch(
        "INSERT INTO steward_weixin_outbox (message, kind, reply, outcome, at) VALUES
           ('u1', 'answer', 'r1', 'pending', 1), ('u2', 'answer', NULL, 'pending', 2),
           ('u3', 'answer', 'r3', 'sent', 3), ('b1', 'brief', NULL, 'pending', 4);",
    )
    .unwrap();
    let tx = conn.transaction().unwrap();
    let step = Step::Custom(steps::steward::weixin_answers_kept_are_sending);
    assert_eq!(apply(&tx, &step, None).unwrap(), 1);
    assert_eq!(apply(&tx, &step, None).unwrap(), 0, "run again, nothing to change");
    tx.commit().unwrap();
    let outcomes: Vec<(String, String)> = conn
        .prepare("SELECT message, outcome FROM steward_weixin_outbox ORDER BY message")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let row = |m: &str, o: &str| (m.to_string(), o.to_string());
    assert_eq!(outcomes, [row("b1", "pending"), row("u1", "sending"), row("u2", "pending"), row("u3", "sent")]);
}

#[test]
fn what_never_read_left_aside_goes() {
    let path = temp_path("skipped-never");
    drop(super::tests::open(&path).unwrap());
    let mut conn = Connection::open(&path).unwrap();
    super::tests::tables_before_judging_went(&conn, "steward_");
    conn.execute_batch(
        r#"INSERT INTO steward_skipped (source, key, title, who, why, at, seen_at) VALUES
           ('s', 'a', '验证码', 'x', '{"why":"never","never":{"rule":"builtin","builtin":"codes"}}', 1, 1),
           ('s', 'b', '双十二', 'x', '{"why":"off","read":"promotions"}', 2, 2);"#,
    )
    .unwrap();
    let tx = conn.transaction().unwrap();
    let step = Step::Custom(steps::steward::skipped_never_read_go);
    assert_eq!(apply(&tx, &step, None).unwrap(), 1);
    assert_eq!(apply(&tx, &step, None).unwrap(), 0, "run again, nothing to change");
    tx.commit().unwrap();
    let keys: Vec<String> = conn
        .prepare("SELECT key FROM steward_skipped")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(keys, ["b"]);
}

/// Version 93: the steward's tables, the values it keeps and its settings take the names its
/// screens use, and the WeChat token's file follows; what reads them reads what was there. Run
/// again, it changes nothing.
#[test]
fn steward_names_follow_the_screens() {
    let path = temp_path("steward-names");
    let home = super::tests::home_of(&path).to_path_buf();
    drop(super::tests::open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    super::tests::rewind(&conn, 92);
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
    let mut s = serde_json::to_value(crate::steward::Settings::default()).unwrap();
    let o = s.as_object_mut().unwrap();
    o.remove("briefWechat");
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
    crate::base::util::write_private(&home.join("data/secrets/steward/weixin.json"), b"{}").unwrap();
    drop(conn);

    let (db, _) = super::tests::open(&path).unwrap();
    assert_eq!(db.messages(0).unwrap()[0].via, crate::steward::store::Via::Wechat);
    let d = db.dispatch("d1").unwrap().unwrap();
    assert_eq!((d.asked.via(), d.run.as_deref()), (crate::steward::store::Via::Wechat, Some("r1")));
    assert_eq!(db.follow_up("f1").unwrap().unwrap().sent.map(|t| t.run).as_deref(), Some("r1"));
    let kinds: Vec<(String, crate::steward::store::activity::ActivityKind)> = db
        .activity(10)
        .unwrap()
        .into_iter()
        .filter(|a| a.id.starts_with('l'))
        .map(|a| (a.id.clone(), a.kind()))
        .collect();
    use crate::steward::store::activity::ActivityKind::{Dispatched, Drafted, Revisited};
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
    let s = super::tests::config(&conn, "steward", "app");
    assert_eq!((s.get("briefWeixin"), &s["briefWechat"]), (None, &json!(true)));
    assert_eq!(super::tests::config(&conn, "steward_source", "s1")["janus"], json!(["chats", "runs"]));
    let old: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE name LIKE '%weixin%' OR name LIKE '%delegation%'
               OR name IN ('steward_log', 'steward_log_at', 'steward_team_notes', 'steward_context')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(old, 0, "no table or index keeps an old name");
    let tx = conn.transaction().unwrap();
    let step = Step::Custom(steps::steward::names_follow_the_screens);
    assert_eq!(apply(&tx, &step, None).unwrap(), 0, "run again, nothing to change");
    let step = Step::Home(steps::steward::wechat_token_file);
    assert_eq!(apply(&tx, &step, Some(&home)).unwrap(), 0, "run again, nothing to move");
}

/// Version 106: an answer keeps the wiki pages its run was given by name; the answers before
/// were given none. Run again, it changes nothing.
#[test]
fn answers_keep_the_pages_given() {
    let path = temp_path("steward-pages-given");
    drop(super::tests::open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    super::tests::rewind(&conn, 105);
    conn.execute_batch(
        "INSERT INTO steward_messages (id, kind, text, at, via, images, looked) VALUES ('a1', 'reply', '好', 1, 'app', '[]', '[]');",
    )
    .unwrap();
    drop(conn);
    let (db, report) = super::tests::open(&path).unwrap();
    assert_eq!(
        report.applied.iter().map(|a| (a.0, a.2)).collect::<Vec<_>>(),
        [
            (106, 1),
            (107, 0),
            (108, 0),
            (109, 0),
            (110, 0),
            (111, 0),
            (112, 2),
            (113, 0),
            (114, 0),
            (115, 0),
            (116, 0),
            (117, 0),
            (118, 0),
            (119, 0),
            (120, 0),
            (121, 0),
            (122, 0),
            (123, 4),
            (124, 2),
            (125, 0)
        ]
    );
    assert!(db.message("a1").unwrap().unwrap().pages.is_empty());
    drop(db);
    let conn = Connection::open(&path).unwrap();
    conn.pragma_update(None, "user_version", 105).unwrap();
    drop(conn);
    let (_, report) = super::tests::open(&path).unwrap();
    assert_eq!(
        report.applied.iter().map(|a| (a.0, a.2)).collect::<Vec<_>>(),
        [
            (106, 0),
            (107, 0),
            (108, 0),
            (109, 0),
            (110, 0),
            (111, 0),
            (112, 0),
            (113, 0),
            (114, 0),
            (115, 0),
            (116, 0),
            (117, 0),
            (118, 0),
            (119, 0),
            (120, 0),
            (121, 0),
            (122, 0),
            (123, 0),
            (124, 0),
            (125, 0)
        ]
    );
}
