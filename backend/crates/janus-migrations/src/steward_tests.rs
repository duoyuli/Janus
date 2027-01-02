//! Data upgrade tests of the steward's data from version 62 on (`steps::steward`).

use super::*;
use crate::testkit::{given, temp_path};
use janus_base::paths::Written;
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
    const SLACK: &str = "com.tinyspeck.slackmacgap";
    let path = temp_path("notices-by-row");
    drop(crate::testkit::open_db(&path).unwrap());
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
    let ino = janus_base::sys::file_number(&nc).unwrap();
    let ms = |s: f64| ((s + 978_307_200.0) * 1000.0) as i64;
    let mut conn = Connection::open(&path).unwrap();
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('steward_source', 'n', json_object('id', 'n',
           'kind', 'notifications', 'path', ?1), 0), ('steward_source', 'gone', json_object('id', 'gone',
           'kind', 'notifications', 'path', '/nowhere/db'), 0)",
        params![nc.written()],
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
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 2);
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
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 0);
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
    drop(crate::testkit::open_db(&path).unwrap());
    let mut conn = Connection::open(&path).unwrap();
    crate::testkit::tables_before_judging_went(&conn, "steward_");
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
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 4);
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 0, "run again, nothing to drop");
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

/// Version 66: names stored as their kind's default are cleared, and the view writes them in the
/// language of the day; a name the person gave stays. Run again, it changes nothing.
#[test]
fn default_source_names_follow_the_language() {
    let path = temp_path("source-names");
    drop(crate::testkit::open_db(&path).unwrap());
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
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 4);
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 0, "run again, nothing to change");
    tx.commit().unwrap();
    let name = |id: &str| crate::testkit::config(&conn, "steward_source", id)["name"].clone();
    let names: Vec<serde_json::Value> = ["s1", "s2", "s3", "s4", "s5", "s6"].iter().map(|id| name(id)).collect();
    assert_eq!(names, [json!(""), json!(""), json!(""), json!("我的笔记"), json!(""), json!("Wiki")]);
}

/// Version 67: the answers', briefs' and teams' notes' WeChat outcomes move into one outbox, each
/// row of its kind, and the old tables and columns go. Run again, it changes nothing.
#[test]
fn what_goes_to_wechat_is_in_one_outbox() {
    let path = temp_path("weixin-outbox");
    drop(crate::testkit::open_db(&path).unwrap());
    let mut conn = Connection::open(&path).unwrap();
    crate::testkit::before_steward_names(&conn);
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
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 5);
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 0, "run again, nothing to move");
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
fn answers_kept_but_not_sent_back_are_sending() {
    let path = temp_path("weixin-sending");
    drop(crate::testkit::open_db(&path).unwrap());
    let mut conn = Connection::open(&path).unwrap();
    crate::testkit::before_steward_names(&conn);
    conn.execute_batch(
        "INSERT INTO steward_weixin_outbox (message, kind, reply, outcome, at) VALUES
           ('u1', 'answer', 'r1', 'pending', 1), ('u2', 'answer', NULL, 'pending', 2),
           ('u3', 'answer', 'r3', 'sent', 3), ('b1', 'brief', NULL, 'pending', 4);",
    )
    .unwrap();
    let tx = conn.transaction().unwrap();
    let step = Step::Custom(steps::steward::weixin_answers_kept_are_sending);
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 1);
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 0, "run again, nothing to change");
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
    drop(crate::testkit::open_db(&path).unwrap());
    let mut conn = Connection::open(&path).unwrap();
    crate::testkit::tables_before_judging_went(&conn, "steward_");
    conn.execute_batch(
        r#"INSERT INTO steward_skipped (source, key, title, who, why, at, seen_at) VALUES
           ('s', 'a', '验证码', 'x', '{"why":"never","never":{"rule":"builtin","builtin":"codes"}}', 1, 1),
           ('s', 'b', '双十二', 'x', '{"why":"off","read":"promotions"}', 2, 2);"#,
    )
    .unwrap();
    let tx = conn.transaction().unwrap();
    let step = Step::Custom(steps::steward::skipped_never_read_go);
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 1);
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 0, "run again, nothing to change");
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

/// Version 157: only who agreed and has a sessions source, paused or not, is yet to be told that whole
/// sessions are kept.
#[test]
fn who_agreed_with_a_sessions_source_is_yet_to_be_told() {
    let source = |kind: &str, on: bool| Some(json!({ "id": "s", "kind": kind, "enabled": on }));
    for (case, agreed, source, untold) in [
        ("agreed", json!(5), source("sessions", true), true),
        ("paused", json!(5), source("sessions", false), true),
        ("not agreed", json!(null), source("sessions", true), false),
        ("another source", json!(5), source("folder", true), false),
        ("no source", json!(5), None, false),
    ] {
        let path = temp_path(&format!("sessions-untold-{}", case.replace(' ', "-")));
        drop(crate::testkit::open_db(&path).unwrap());
        let mut conn = Connection::open(&path).unwrap();
        let put = |kind: &str, id: &str, data: &serde_json::Value| {
            conn.execute(
                "INSERT INTO configs (kind, id, data, updated_at) VALUES (?1, ?2, ?3, 0)",
                params![kind, id, data.to_string()],
            )
            .unwrap();
        };
        put("steward", "app", &json!({ "consentedAt": agreed }));
        if let Some(s) = &source {
            put("steward_source", "s", s);
        }
        let step = Step::Custom(steps::steward::who_agreed_is_told_sessions_are_kept);
        let read = |tx: &Transaction| -> bool {
            tx.query_row("SELECT data ->> '$.sessionsUntold' FROM configs WHERE kind = 'steward'", [], |r| r.get(0))
                .unwrap()
        };
        let tx = conn.transaction().unwrap();
        assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 1, "{case}");
        assert_eq!(read(&tx), untold, "{case}");
        // Told since, running it again does not take it back.
        tx.execute(
            "UPDATE configs SET data = json_set(data, '$.sessionsUntold', json('false')) WHERE kind = 'steward'",
            [],
        )
        .unwrap();
        assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 0, "{case}");
        assert!(!read(&tx), "{case}");
    }
}

/// A new Janus has no one to tell.
#[test]
fn a_new_database_has_no_one_to_tell_of_sessions() {
    let path = temp_path("sessions-untold-new");
    drop(crate::testkit::open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM configs WHERE kind = 'steward'", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 0);
}

/// Who agreed before the steward read what is in chats and runs is told, whatever sources they have;
/// told since, running it again does not take it back. Who has not agreed reads it as they do.
#[test]
fn who_agreed_is_told_that_chats_are_read() {
    for (case, agreed) in [("agreed", json!(5)), ("not-agreed", json!(null))] {
        let path = temp_path(&format!("chats-untold-{case}"));
        drop(crate::testkit::open_db(&path).unwrap());
        let mut conn = Connection::open(&path).unwrap();
        let data = json!({ "consentedAt": agreed }).to_string();
        let sql = "INSERT INTO configs (kind, id, data, updated_at) VALUES ('steward', 'app', ?1, 0)";
        conn.execute(sql, [data]).unwrap();
        let step = Step::Custom(steps::steward::who_agreed_is_told_chats_are_read);
        let tx = conn.transaction().unwrap();
        let untold = |tx: &Transaction| -> bool {
            tx.query_row("SELECT data ->> '$.chatsUntold' FROM configs WHERE kind = 'steward'", [], |r| r.get(0))
                .unwrap()
        };
        assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 1, "{case}");
        assert_eq!(untold(&tx), !agreed.is_null(), "{case}");
        tx.execute("UPDATE configs SET data = json_set(data, '$.chatsUntold', json('false'))", []).unwrap();
        assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 0, "{case}");
        assert!(!untold(&tx), "{case}");
    }
}

/// Who connected a chat channel before files went through it is told, and who had none reads it as they
/// connect; told since, running it again does not take it back. The messages from before came with no files.
#[test]
fn who_is_connected_is_told_of_files_and_old_messages_have_none() {
    for (case, connected) in [("connected", true), ("none", false)] {
        let path = temp_path(&format!("files-untold-{case}"));
        drop(crate::testkit::open_db(&path).unwrap());
        let mut conn = Connection::open(&path).unwrap();
        crate::testkit::before_files(&conn);
        conn.execute_batch(
            "INSERT INTO steward_messages (id, kind, text, at, via) VALUES ('m', 'user', '在吗', 1, 'telegram');
             INSERT INTO configs (kind, id, data, updated_at) VALUES ('steward', 'app', '{\"name\":\"管家\"}', 0);",
        )
        .unwrap();
        if connected {
            let sql = "INSERT INTO steward_channels (id, channel, bot_id, bot_name, user_id, base_url, protocol,
                       consented_at, connected_at, cursor) VALUES ('c', 'telegram', 'b', 'b', 'u', '', 'p', 1, 1, '')";
            conn.execute(sql, []).unwrap();
        }
        let steps = MIGRATIONS.iter().find(|m| m.version == 182).unwrap().steps;
        let tx = conn.transaction().unwrap();
        for step in steps {
            apply(&tx, step, &given(None)).unwrap();
        }
        let files: String = tx.query_row("SELECT files FROM steward_messages", [], |r| r.get(0)).unwrap();
        assert_eq!(files, "[]");
        assert_eq!(tx.query_row("SELECT COUNT(*) FROM steward_sent_files", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
        let untold = |tx: &Transaction| -> bool {
            tx.query_row("SELECT data ->> '$.filesUntold' FROM configs WHERE kind = 'steward'", [], |r| r.get(0))
                .unwrap()
        };
        assert_eq!(untold(&tx), connected, "{case}");
        tx.execute("UPDATE configs SET data = json_set(data, '$.filesUntold', json('false'))", []).unwrap();
        assert_eq!(apply(&tx, &steps[2], &given(None)).unwrap(), 0, "{case}");
        assert!(!untold(&tx), "{case}");
    }
}

/// What was passed on and what Janus noted are taken out of the person's words, of their messages from a chat
/// channel alone; again, nothing changes.
#[test]
fn words_passed_on_and_notes_are_apart_from_the_persons_own() {
    let path = temp_path("words-apart");
    drop(crate::testkit::open_db(&path).unwrap());
    let mut conn = Connection::open(&path).unwrap();
    crate::testkit::before_files(&conn);
    let missed = "（一张图片没收下来：下载失败）";
    let missed_en = "(A picture did not come through: too large)";
    let (own, none) = (String::new(), None::<&str>);
    for (id, kind, via, was, text, passed, note) in [
        ("a", "user", "telegram", "在吗".into(), "在吗", none, own.clone()),
        ("b", "user", "telegram", "[转发 / Forwarded]\n好\n的".into(), "", Some("好\n的"), own.clone()),
        ("c", "user", "wechat", format!("看看\n{missed}\n{missed}"), "看看", none, format!("{missed}\n{missed}")),
        ("d", "user", "feishu", missed_en.to_string(), "", none, missed_en.to_string()),
        ("e", "user", "telegram", format!("[转发 / Forwarded]\n图\n{missed}"), "", Some("图"), missed.to_string()),
        ("f", "user", "app", "[转发 / Forwarded]\n好".into(), "[转发 / Forwarded]\n好", none, own.clone()),
        ("g", "reply", "telegram", missed.into(), missed, none, own.clone()),
    ] {
        let sql = "INSERT INTO steward_messages (id, kind, text, at, via) VALUES (?1, ?2, ?3, 1, ?4)";
        conn.execute(sql, [id, kind, &was, via]).unwrap();
        let steps = MIGRATIONS.iter().find(|m| m.version == 182).unwrap().steps;
        let tx = conn.transaction().unwrap();
        for step in steps {
            apply(&tx, step, &given(None)).unwrap();
        }
        let sql = "SELECT text, passed_on, note FROM steward_messages WHERE id = ?1";
        let is: (String, Option<String>, String) =
            tx.query_row(sql, [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
        assert_eq!(is, (text.to_string(), passed.map(str::to_string), note), "{id}");
        assert_eq!(apply(&tx, &steps[1], &given(None)).unwrap(), 0, "{id}");
    }
}

/// What the steward wrote and has not gone: in a project it is for 接口人, whatever it is called and
/// whoever it was for; in none for the Agent whoever it was for runs on, the one the person chatted
/// with last where that is gone. One Janus stopped while sending counts, unless its run or chat is
/// there. What went, or was dropped, stays; again, nothing changes.
#[test]
fn drafts_not_gone_are_for_the_liaison_or_an_agent() {
    let path = temp_path("drafts-to-liaison");
    drop(crate::testkit::open_db(&path).unwrap());
    let mut conn = Connection::open(&path).unwrap();
    crate::testkit::background_apart(&conn);
    let config = |kind: &str, id: &str, data: Value| {
        let sql = "INSERT INTO configs (kind, id, data, updated_at) VALUES (?1, ?2, ?3, 0)";
        conn.execute(sql, [kind, id, &data.to_string()]).unwrap();
    };
    config("agent", "cx", json!({ "status": "failed" }));
    config("agent", "cc", json!({ "status": "ok" }));
    config("employee", "ada", json!({ "name": "Ada", "agent": "cx" }));
    config("employee", "e-9", json!({ "name": "小林", "agent": "cx", "seed": { "id": "liaison" } }));
    let started = "INSERT INTO solos (id, kind, title, workdir, snapshot, status, created_at, origin)
                   VALUES ('r-there', 'chat', 't', '/w', '{}', 'running', 1, 'steward')";
    conn.execute(started, []).unwrap();
    let (agent, ada, team) = (json!({ "agent": "cx" }), json!({ "employee": "ada" }), json!({ "preset": "p" }));
    let desk = json!({ "employee": "e-9" });
    let rows = [
        ("team", "draft", "site", None, &team, &desk),
        ("agent", "draft", "site", None, &agent, &desk),
        ("one", "draft", "site", None, &ada, &desk),
        ("temporary", "draft", "", None, &ada, &agent),
        ("gone", "draft", "", None, &json!({ "employee": "nobody" }), &json!({ "agent": "cc" })),
        ("kept", "draft", "", None, &agent, &agent),
        ("stopped", "sending", "site", Some("r-none"), &ada, &desk),
        ("started", "sending", "site", Some("r-there"), &ada, &ada),
        ("went", "dispatched", "site", Some("r-1"), &team, &team),
        ("dropped", "declined", "site", None, &team, &team),
    ];
    for (id, state, project, run, who, _) in &rows {
        let sql = "INSERT INTO steward_dispatches (id, said, via, said_at, words, goal, context, state, run_id, project, who, created_at)
                   VALUES (?1, 'u', 'app', 1, '', 'g', '', ?2, ?3, ?4, ?5, 1)";
        conn.execute(sql, rusqlite::params![id, state, run, project, who.to_string()]).unwrap();
    }
    let step = Step::Custom(steps::steward::drafts_go_to_the_liaison);
    let tx = conn.transaction().unwrap();
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 6);
    for (id, .., to) in &rows {
        let now: String = tx.query_row("SELECT who FROM steward_dispatches WHERE id = ?1", [id], |r| r.get(0)).unwrap();
        assert_eq!(&serde_json::from_str::<Value>(&now).unwrap(), *to, "{id}");
    }
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 0, "again");
}

/// Version 169: the background the steward found goes into the goal, and what it did names 接口人, the
/// team, or the project a chat is in; again, nothing changes.
#[test]
fn what_the_steward_handed_off_says_who_does_it() {
    let path = temp_path("steward-who-does-it");
    drop(crate::testkit::open_db(&path).unwrap());
    let mut conn = Connection::open(&path).unwrap();
    crate::testkit::background_apart(&conn);
    conn.execute_batch(
        r#"DELETE FROM configs WHERE kind = 'employee';
           INSERT INTO configs (kind, id, data, updated_at) VALUES
             ('employee', 'e-9', '{"name":"小林","seed":{"id":"liaison"}}', 0),
             ('project', 'site', '{"name":"Site"}', 0);
           INSERT INTO steward_dispatches (id, said, via, said_at, words, goal, context, state, run_id, project, who, created_at) VALUES
             ('d1', 'u', 'app', 1, '', '修白屏', ' 上周改过登录 ', 'dispatched', 'r-desk', 'site', '{"employee":"e-9"}', 1),
             ('d2', 'u', 'app', 1, '', '查定价', '', 'dispatched', 'r-temp', '', '{"agent":"cx"}', 1),
             ('d3', 'u', 'app', 1, '', '写文档', '', 'dispatched', 'r-old', 'site', '{"employee":"ada"}', 1),
             ('d4', 'u', 'app', 1, '', '发版', '', 'draft', NULL, 'gone', '{"employee":"e-9"}', 1);
           INSERT INTO solos (id, kind, title, workdir, snapshot, status, created_at, origin, chat_id)
             VALUES ('r-below', 'chat', 't', '/w', '{}', 'running', 1, 'chat', 'r-desk');
           INSERT INTO runs (id, goal, workdir, snapshot, status, created_at)
             VALUES ('r-team', 'g', '/w', '{"team":{"name":"产品研发队"}}', 'running', 1);"#,
    )
    .unwrap();
    let rows = [
        (
            "dispatched",
            r#"{"dispatch":"d1","run":"r-desk","to":"chat","with":"小林"}"#,
            json!({ "to": "liaison", "project": "Site" }),
        ),
        ("relayed", r#"{"run":"r-below","to":"chat","with":"小林"}"#, json!({ "to": "liaison", "project": "Site" })),
        (
            "dispatched",
            r#"{"dispatch":"d2","run":"r-temp","to":"chat","with":"Codex"}"#,
            json!({ "to": "chat", "with": "Codex", "project": null }),
        ),
        (
            "answered",
            r#"{"run":"r-old","to":"chat","with":"Ada"}"#,
            json!({ "to": "chat", "with": "Ada", "project": "Site" }),
        ),
        ("drafted", r#"{"dispatch":"d4","to":"chat","with":"小林"}"#, json!({ "to": "liaison", "project": "gone" })),
        (
            "relayed",
            r#"{"run":"r-lost","to":"chat","with":"Bob"}"#,
            json!({ "to": "chat", "with": "Bob", "project": null }),
        ),
        (
            "stopped",
            r#"{"run":"r-team","to":"team","project":"Site"}"#,
            json!({ "to": "team", "project": "Site", "team": "产品研发队", "reason": null, "rework": false }),
        ),
        (
            "retried",
            r#"{"run":"r-lost","to":"team","project":"Site"}"#,
            json!({ "to": "team", "project": "Site", "team": "" }),
        ),
        ("brief", r#"{"id":"m1"}"#, json!({ "id": "m1" })),
    ];
    for (i, (kind, data, _)) in rows.iter().enumerate() {
        let sql = "INSERT INTO steward_activity (id, kind, data, at) VALUES (?1, ?2, ?3, 1)";
        conn.execute(sql, rusqlite::params![format!("a{i}"), kind, data]).unwrap();
    }
    let (goal, who) = (
        Step::Custom(steps::steward::background_goes_in_the_goal),
        Step::Custom(steps::steward::activity_says_who_does_it),
    );
    let tx = conn.transaction().unwrap();
    assert_eq!(apply(&tx, &goal, &given(None)).unwrap(), 1, "the one with any");
    assert_eq!(apply(&tx, &who, &given(None)).unwrap(), 8);
    let goal_of = |id: &str| -> String {
        tx.query_row("SELECT goal FROM steward_dispatches WHERE id = ?1", [id], |r| r.get(0)).unwrap()
    };
    assert_eq!(goal_of("d1"), "修白屏\n\n背景（推测）：\n上周改过登录");
    assert_eq!(goal_of("d2"), "查定价");
    for (i, (kind, was, to)) in rows.iter().enumerate() {
        let now: String =
            tx.query_row("SELECT data FROM steward_activity WHERE id = ?1", [format!("a{i}")], |r| r.get(0)).unwrap();
        let mut now: Value = serde_json::from_str(&now).unwrap();
        // The rest of the row is as it was.
        for of in ["dispatch", "run"] {
            assert_eq!(now[of], serde_json::from_str::<Value>(was).unwrap()[of]);
            now.as_object_mut().unwrap().remove(of);
        }
        assert_eq!(&now, to, "{kind} {was}");
    }
    for step in [goal, who] {
        assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 0, "again");
    }
}
