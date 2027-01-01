//! Upgrades of the steward (the assistant before it): its settings, briefs, messages, wiki, follow-ups and sources.

use super::*;

/// Version 39: every brief written before has its row in the assistant's log, which says today's
/// brief was written even once the person deletes it; the conversation gets none.
#[test]
fn briefs_get_their_log_rows() {
    let path = temp_path("brief-log");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    before_steward(&conn);
    conn.execute_batch(
        "INSERT INTO assistant_messages (id, kind, text, at) VALUES ('b1', 'brief', '今日简报', 100);
         INSERT INTO assistant_messages (id, kind, text, at) VALUES ('a1', 'reply', '好的', 200);",
    )
    .unwrap();
    rewind(&conn, 38);
    drop(conn);
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let rows: Vec<(String, String, i64)> = conn
        .prepare("SELECT kind, data, at FROM steward_activity")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(rows.len(), 1, "{rows:?}");
    let (kind, data, at) = &rows[0];
    assert_eq!(
        (kind.as_str(), serde_json::from_str::<Value>(data).unwrap(), *at),
        ("brief", json!({ "brief": "b1", "collected": [] }), 100)
    );
}

/// Version 41: the organizing interval is kept in minutes. Only with the brief (0) becomes a day,
/// which a brief resets just the same; hours become minutes, and 12, no longer a choice, 8 hours.
#[test]
fn the_organizing_interval_turns_into_minutes() {
    let path = temp_path("organize-minutes");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    before_steward(&conn);
    for (id, hours) in [("a0", 0), ("a2", 2), ("a12", 12)] {
        let s = json!({ "name": "", "api": "openai", "baseUrl": "", "model": "m", "consentedAt": null, "briefAt": "08:30", "organizeEvery": hours });
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('assistant', ?1, ?2, 0)",
            params![id, s.to_string()],
        )
        .unwrap();
    }
    rewind(&conn, 40);
    drop(conn);
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    // Then version 55 keeps 15 minutes to 4 hours: a day and 8 hours become 4 hours.
    for (id, minutes) in [("a0", 240), ("a2", 120), ("a12", 240)] {
        let s = config(&conn, "steward", id);
        assert_eq!((s["organizeMinutes"].as_u64(), s.get("organizeEvery")), (Some(minutes), None), "{id}: {s}");
    }
}

/// Version 55: the interval keeps 15 minutes to 4 hours; each other one takes the nearest.
#[test]
fn the_organizing_interval_takes_the_nearest_choice_left() {
    let path = temp_path("organize-choices");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    for (id, minutes) in
        [("m5", 5), ("m10", 10), ("m30", 30), ("m60", 60), ("m120", 120), ("m480", 480), ("m1440", 1440)]
    {
        let s = json!({ "name": "", "api": "openai", "baseUrl": "", "model": "m", "organizeMinutes": minutes });
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('steward', ?1, ?2, 0)",
            params![id, s.to_string()],
        )
        .unwrap();
    }
    rewind(&conn, 54);
    drop(conn);
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    for (id, minutes) in
        [("m5", 15), ("m10", 15), ("m30", 30), ("m60", 60), ("m120", 120), ("m480", 240), ("m1440", 240)]
    {
        assert_eq!(config(&conn, "steward", id)["organizeMinutes"], minutes, "{id}");
    }
}

/// Version 56: each brief keeps how many items came in before it, from the collection rows it
/// replaces; once the wiki has been written, the next look reads on from the upgrade, not a
/// month back; and folder changes made keep the folder they were made in.
#[test]
fn briefs_keep_what_came_in_and_looks_read_on() {
    let path = temp_path("brief-collected");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    before_steward_names(&conn);
    conn.execute_batch(
        r#"INSERT INTO steward_log (id, kind, data, at) VALUES
             ('c1', 'collected', '{"source":"s1","name":"收件箱","count":2}', 100),
             ('c2', 'collected', '{"source":"s1","name":"收件箱","count":3}', 150),
             ('b1', 'brief', '{"brief":"m1"}', 200),
             ('c3', 'collected', '{"source":"s2","name":"通知","count":1}', 250),
             ('b2', 'brief', '{"brief":"m2"}', 300),
             ('w1', 'wiki', '{"commit":"abc"}', 310),
             ('a1', 'applied', '{"source":"s1","done":[]}', 320),
             ('a2', 'applied', '{"source":"gone","done":[]}', 330);
           INSERT INTO configs (kind, id, data, updated_at)
             VALUES ('steward_source', 's1', '{"kind":"folder","path":"/Users/me/Downloads"}', 0);"#,
    )
    .unwrap();
    rewind(&conn, 55);
    drop(conn);
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let rows: Vec<(String, String, String)> = conn
        .prepare("SELECT id, kind, data FROM steward_activity ORDER BY at, id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let data = |id: &str| -> Value { serde_json::from_str(&rows.iter().find(|r| r.0 == id).unwrap().2).unwrap() };
    assert!(rows.iter().all(|r| r.1 != "collected"), "{rows:?}");
    assert_eq!(data("b1")["collected"], json!([{ "source": "s1", "name": "收件箱", "count": 5 }]));
    assert_eq!(data("b2")["collected"], json!([{ "source": "s2", "name": "通知", "count": 1 }]));
    let organized = rows.iter().filter(|r| r.1 == "organized").count();
    assert_eq!(organized, 1, "the wiki was written: the next look reads on from now");
    assert!(data("l-organized-56")["until"].as_i64().unwrap() > 1_000_000_000_000);
    // Version 57 then drops what folder changes left: the steward no longer changes folders.
    assert!(rows.iter().all(|r| r.1 != "applied"), "{rows:?}");
}

/// Version 58: a follow-up keeps why the steward closed it; those there were open, or the person's.
#[test]
fn follow_ups_keep_why_the_steward_closed_them() {
    let path = temp_path("follow-up-closed");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        "ALTER TABLE steward_follow_ups DROP COLUMN closed_why;
         ALTER TABLE steward_follow_ups RENAME COLUMN closed_at TO done_at;
         INSERT INTO steward_follow_ups (id, text, created_at, done_at) VALUES ('t1', '回复', 0, 5);",
    )
    .unwrap();
    rewind(&conn, 57);
    drop(conn);
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let (done, why): (Option<i64>, Option<String>) = conn
        .query_row("SELECT closed_at, closed_why FROM steward_follow_ups WHERE id = 't1'", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!((done, why), (Some(5), None), "ticked off by the person");
}

/// Version 57: the steward no longer tidies folders: proposals and their log rows go, and a folder
/// source loses `organize`.
#[test]
fn folder_tidying_goes() {
    let path = temp_path("no-folder-changes");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    before_steward_names(&conn);
    conn.execute_batch(
        r#"INSERT INTO steward_log (id, kind, data, at) VALUES
             ('p1', 'proposed', '{"proposal":"p1","title":"t","count":1}', 100),
             ('a1', 'applied', '{"proposal":"p1","done":[]}', 200),
             ('f1', 'follow_up', '{"followUp":"t1","text":"x"}', 300);
           INSERT INTO configs (kind, id, data, updated_at) VALUES ('steward_source', 's1',
             '{"id":"s1","kind":"folder","name":"x","enabled":true,"path":"/x","records":[],"janus":[],"apps":[],"organize":true,"createdAt":0}', 0);"#,
    )
    .unwrap();
    rewind(&conn, 56);
    drop(conn);
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let kinds: Vec<String> = conn
        .prepare("SELECT kind FROM steward_activity")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(kinds, ["follow_up"]);
    let tables: i64 = conn
        .query_row("SELECT COUNT(*) FROM sqlite_master WHERE name = 'steward_proposals'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(tables, 0);
    let source = config(&conn, "steward_source", "s1");
    assert!(source.get("organize").is_none() && source["path"] == "/x", "{source}");
}

/// Version 60: a Gmail connector reads over IMAP with a password and a GitHub one signs in
/// through the browser; both lose their old sign-in, a Notion one keeps its own.
#[test]
fn gmail_and_github_connectors_sign_in_anew() {
    let path = temp_path("connectors-sign-in-anew");
    let home = home_of(&path).to_path_buf();
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    let source = |id: &str, preset: &str, login: &str| {
        format!(
            r#"INSERT INTO configs (kind, id, data, updated_at) VALUES ('steward_source', '{id}',
                 '{{"id":"{id}","connector":{{"preset":"{preset}","url":"https://x/mcp","transport":"http","login":"{login}"}}}}', 0);"#
        )
    };
    conn.execute_batch(
        &[source("g", "gmail", "oauth"), source("h", "github", "token"), source("n", "notion", "oauth")].concat(),
    )
    .unwrap();
    rewind(&conn, 59);
    drop(conn);
    let secrets = Layout::new(&home).steward_sources_secrets();
    std::fs::create_dir_all(&secrets).unwrap();
    for id in ["g", "h", "n"] {
        std::fs::write(secrets.join(format!("{id}.json")), "{}").unwrap();
    }

    let mut conn = Connection::open(&path).unwrap();
    let tx = conn.transaction().unwrap();
    let step = Step::Home(steps::steward::gmail_over_imap_and_github_in_the_browser);
    assert_eq!(apply(&tx, &step, &given(Some(&home))).unwrap(), 2);
    tx.commit().unwrap();
    let c = |id: &str| config(&conn, "steward_source", id)["connector"].clone();
    assert_eq!(
        (c("g")["url"].as_str(), c("g")["transport"].as_str(), c("g")["login"].as_str()),
        (Some("imaps://imap.gmail.com:993"), Some("imap"), Some("password"))
    );
    assert_eq!(c("h")["login"], "oauth");
    assert_eq!(c("n"), json!({ "preset": "notion", "url": "https://x/mcp", "transport": "http", "login": "oauth" }));
    assert!(!secrets.join("g.json").exists() && !secrets.join("h.json").exists());
    assert!(secrets.join("n.json").exists(), "Notion keeps its sign-in");
}

/// Version 61: what came in from Messages, Contacts and Photos goes; WeChat's stays.
#[test]
fn red_line_notifications_are_forgotten() {
    let path = temp_path("red-line-notifications");
    drop(open_db(&path).unwrap());
    let mut conn = Connection::open(&path).unwrap();
    super::tables_before_judging_went(&conn, "steward_");
    conn.execute_batch(
        r#"INSERT INTO configs (kind, id, data, updated_at) VALUES ('steward_source', 'n',
             '{"id":"n","kind":"notifications","apps":[{"app":"com.apple.MobileSMS","tier":"judge"},
               {"app":"com.tencent.xinWeChat","tier":"collect"},{"app":"com.apple.Photos","tier":"off"}]}', 0);
           INSERT INTO steward_evidence (id, source, app, record, record_by, digest, title, subtitle, body,
             delivered_at) VALUES
             ('v1', 'n', 'com.apple.MobileSMS', 'a', 'uuid', 'd', '妈妈', '', '验证码 1234', 1),
             ('v2', 'n', 'com.tencent.xinWeChat', 'b', 'uuid', 'd', '同事', '', '开会', 1),
             ('v3', 'n', 'com.apple.Photos', '7:9@1.5', 'row', 'd', '回忆', '', '去年今天', 1);
           INSERT INTO steward_items (id, source, key, title, body, at, seen_at) VALUES
             ('i1', 'n', 'uuid:a', 'com.apple.MobileSMS · 妈妈', '验证码 1234', 1, 1),
             ('i2', 'n', 'uuid:b', 'com.tencent.xinWeChat · 同事', '开会', 1, 1),
             ('i3', 'n', 'row:7:9@1.5', 'com.apple.Photos · 回忆', '去年今天', 1, 1);"#,
    )
    .unwrap();

    let tx = conn.transaction().unwrap();
    let step = Step::Custom(steps::steward::red_line_notifications_forgotten);
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 2);
    tx.commit().unwrap();
    let items: Vec<String> = conn
        .prepare("SELECT id FROM steward_items")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(items, ["i2"]);
    let words: Vec<(String, Option<String>)> = conn
        .prepare("SELECT id, body FROM steward_evidence ORDER BY id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(words, [("v1".into(), None), ("v2".into(), Some("开会".into())), ("v3".into(), None)]);
    assert_eq!(
        config(&conn, "steward_source", "n")["apps"],
        json!([{ "app": "com.tencent.xinWeChat", "tier": "collect" }])
    );
}

/// Version 72: the steward may tidy a folder only once the person picks how often; the folders
/// there are only read, and plans have a table of their own.
#[test]
fn folders_there_are_not_tidied_after_the_upgrade() {
    let path = temp_path("tidy");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        r#"DROP TABLE steward_tidy_plans;
           INSERT INTO configs (kind, id, data, updated_at) VALUES ('steward_source', 's1',
             '{"id":"s1","kind":"folder","name":"","enabled":true,"path":"/x","records":[],"janus":[],"apps":[],"connector":null,"createdAt":0}', 0);"#,
    )
    .unwrap();
    rewind(&conn, 71);
    drop(conn);
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    assert_eq!(config(&conn, "steward_source", "s1")["tidy"], "off");
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM steward_tidy_plans", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 0);
}

/// Version 74: the conversation goes on across days. One there begins with its oldest message
/// still there, so the briefs from before a clear stay out; none begins at the upgrade.
#[test]
fn the_conversation_begins_with_its_oldest_message_after_the_upgrade() {
    for (name, rows, since) in [
        (
            "conversation",
            "INSERT INTO steward_messages (id, kind, text, at) VALUES ('b0', 'brief', '旧简报', 100), ('u1', 'user', '你好', 200), ('a1', 'reply', '好', 300);",
            Some(200),
        ),
        (
            "briefs-only",
            "INSERT INTO steward_messages (id, kind, text, at) VALUES ('b0', 'brief', '旧简报', 100);",
            None,
        ),
    ] {
        let path = temp_path(name);
        drop(open_db(&path).unwrap());
        let conn = Connection::open(&path).unwrap();
        before_steward_names(&conn);
        conn.execute_batch(&format!("DROP TABLE steward_context; {rows}")).unwrap();
        rewind(&conn, 73);
        drop(conn);
        let before = janus_base::util::now_ms();
        open_db(&path).unwrap();
        let conn = Connection::open(&path).unwrap();
        let (got, summary): (i64, Option<String>) = conn
            .query_row("SELECT since, summary FROM steward_conversation WHERE id = 1", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        match since {
            Some(at) => assert_eq!(got, at, "{name}"),
            None => assert!(got >= before / 1000 * 1000, "{name}: begins at the upgrade ({got})"),
        }
        assert_eq!(summary, None, "{name}");
    }
}

/// Version 153: every message has a number. Those there are numbered as they came, whatever order
/// they were stored in; a number is never given twice, and writing the database anew keeps them.
#[test]
fn messages_there_are_numbered_as_they_came() {
    let path = temp_path("message-numbers");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 152);
    conn.execute_batch(
        r#"INSERT INTO steward_messages (id, kind, text, at, via, images, looked, pages) VALUES
             ('a1', 'reply', '好', 300, 'app', '[]', '[{"name":"x","times":1}]', '["人/老张.md"]'),
             ('u1', 'user', '你好', 200, 'wechat', '[{"file":"1.png","mimeType":"image/png","size":3}]', '[]', '[]'),
             ('b0', 'brief', '旧简报', 100, 'app', '[]', '[]', '[]');"#,
    )
    .unwrap();
    let rows = |conn: &Connection, columns: &str| -> Vec<Vec<String>> {
        let mut stmt = conn.prepare(&format!("SELECT {columns} FROM steward_messages ORDER BY at")).unwrap();
        let n = stmt.column_count();
        let read = |r: &rusqlite::Row| (0..n).map(|i| r.get(i)).collect();
        stmt.query_map([], read).unwrap().map(Result::unwrap).collect()
    };
    let whole = "id, kind, text, CAST(at AS TEXT), via, images, looked, pages";
    let before = rows(&conn, whole);
    drop(conn);
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    assert_eq!(rows(&conn, whole), before, "nothing of a message changed");
    let numbers = |conn: &Connection| rows(conn, "id || ' ' || n").concat();
    assert_eq!(numbers(&conn), ["b0 1", "u1 2", "a1 3"]);
    conn.execute_batch(
        "DELETE FROM steward_messages WHERE id IN ('u1', 'a1');
         VACUUM;
         INSERT INTO steward_messages (id, kind, text, at) VALUES ('u2', 'user', '在吗', 400);",
    )
    .unwrap();
    assert_eq!(numbers(&conn), ["b0 1", "u2 4"]);
    let twice = "INSERT INTO steward_messages (id, kind, text, at) VALUES ('u2', 'user', '在吗', 500)";
    assert!(conn.execute(twice, []).is_err(), "an id is one message's");
}

/// Version 156: nothing wrong with Janus itself was seen before, and nothing kept since is lost by a
/// second run.
#[test]
fn no_trouble_was_seen_before_the_upgrade() {
    let path = temp_path("steward-troubles");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch("DROP TABLE steward_troubles").unwrap();
    rewind(&conn, 155);
    drop(conn);
    open_db(&path).unwrap();
    let mut conn = Connection::open(&path).unwrap();
    let kept = |conn: &Connection| -> i64 {
        conn.query_row("SELECT COUNT(*) FROM steward_troubles", [], |r| r.get(0)).unwrap()
    };
    assert_eq!(kept(&conn), 0);
    conn.execute_batch("INSERT INTO steward_troubles (kind, subject, part, since) VALUES ('signed_out', 'cx', '', 1)")
        .unwrap();
    let tx = conn.transaction().unwrap();
    for step in MIGRATIONS.iter().find(|m| m.version == 156).unwrap().steps {
        assert_eq!(apply(&tx, step, &given(None)).unwrap(), 0, "a second run changes nothing");
    }
    assert_eq!(kept(&tx), 1);
}

/// Version 158: the tables of the routines come, empty; what the steward had stays as it was.
#[test]
fn routines_begin_empty() {
    let path = temp_path("routines");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        "DROP TABLE steward_routines; DROP TABLE steward_routine_runs;
         INSERT INTO steward_messages (id, kind, text, at) VALUES ('u1', 'user', '你好', 200);",
    )
    .unwrap();
    rewind(&conn, 157);
    drop(conn);
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let count =
        |table: &str| -> i64 { conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0)).unwrap() };
    let had = [count("steward_routines"), count("steward_routine_runs"), count("steward_messages")];
    assert_eq!(had, [0, 0, 1]);
}

/// Version 170: a reply from before has no calls kept, and stays as it was; one kept since is not lost by
/// a second run.
#[test]
fn replies_of_before_have_no_calls() {
    let path = temp_path("steward-calls");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 169);
    conn.execute("INSERT INTO steward_messages (id, kind, text, at) VALUES ('a1', 'reply', '好', 200)", []).unwrap();
    drop(conn);
    open_db(&path).unwrap();
    let mut conn = Connection::open(&path).unwrap();
    let kept = |conn: &Connection| -> (String, String) {
        conn.query_row("SELECT text, calls FROM steward_messages WHERE id = 'a1'", [], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
    };
    assert_eq!(kept(&conn), ("好".into(), "[]".into()));
    let calls = r#"[{"tool":"status","about":"","end":"completed"}]"#;
    conn.execute("UPDATE steward_messages SET calls = ?1", [calls]).unwrap();
    let tx = conn.transaction().unwrap();
    for step in MIGRATIONS.iter().find(|m| m.version == 170).unwrap().steps {
        assert_eq!(apply(&tx, step, &given(None)).unwrap(), 0, "a second run changes nothing");
    }
    assert_eq!(kept(&tx).1, calls);
}

/// Version 172: of what the steward said for the person in old records, whose each part is, is kept apart
/// from what the agent read, which stays; the person's own messages stay theirs.
#[test]
fn what_the_steward_passed_on_is_kept_apart() {
    let path = temp_path("steward-words");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 170);
    let solo = |id: &str, origin: &str| {
        conn.execute(
            "INSERT INTO solos VALUES (?1, 'chat', '', '', '{}', 'running', 1, ?2, NULL, NULL, NULL, NULL)",
            [id, origin],
        )
        .unwrap();
    };
    let event = |id: &str, seq: i64, kind: &str, data: Value| {
        conn.execute(
            "INSERT INTO events (record_id, seq, ts, type, actor, text, data, owner)
             VALUES (?1, ?2, 1, ?3, 'user', '', ?4, 'solo')",
            rusqlite::params![id, seq, kind, data.to_string()],
        )
        .unwrap();
    };
    let dispatch = |id: &str, words: &str, goal: &str, source: &str| {
        conn.execute(
            "INSERT INTO steward_dispatches (id, said, via, said_at, words, goal, state, run_id, created_at, source)
             VALUES ('d-' || ?1, 'm', 'app', 1, ?2, ?3, 'dispatched', ?1, 1, ?4)",
            [id, words, goal, source],
        )
        .unwrap();
    };
    let now = "修白屏\n\n（以上是用户的管家写的，只说要什么；拿不准的问用户。）\n\n用户的原话，经管家转来；和上面写的冲突时以原话为准：\n（微信，12-29 10:00）「帮我修一下白屏」";
    let once = "Fix it\n\nThe person's own words, passed on by their steward; where the background below disagrees, these win:\n(the Janus app, 12-06 10:00) \"please fix it\"\n\nBackground the steward added (from its wiki):\nseen last week";
    let told = "来自用户的管家，转述用户对 #3 的补充：先跑测试\n\n用户的原话：（微信，12-29 11:00）「可以：先跑测试」";
    // One the table still knows, with the background the goal took in since; one it does not; a follow-up's.
    solo("c1", "steward");
    dispatch("c1", "帮我修一下白屏 ", "修白屏\n\n背景（推测）：\n上周改过", "message");
    event("c1", 2, "user.message", json!({ "id": "a", "text": now }));
    event("c1", 3, "user.message", json!({ "id": "b", "text": told, "by": "steward" }));
    event("c1", 4, "user.message", json!({ "id": "c", "text": "我自己说一句" }));
    solo("c2", "steward");
    event("c2", 2, "user.message", json!({ "id": "a", "text": once }));
    solo("c3", "steward");
    dispatch("c3", "", "发周报\n\n截止：周五", "follow_up");
    event("c3", 2, "user.message", json!({ "id": "a", "text": "发周报\n\n截止：周五" }));
    // One whose first message never went: the first there is the person's.
    solo("c4", "steward");
    dispatch("c4", "看看", "看看", "message");
    event("c4", 2, "user.message", json!({ "id": "a", "text": "看看还在吗" }));
    // The person's own chat, where they quote the form.
    solo("c5", "user");
    event("c5", 2, "user.message", json!({ "id": "a", "text": now }));
    event("c5", 3, "user.message", json!({ "id": "b", "text": "来自用户的管家，转述用户的话：什么意思？" }));
    conn.execute("INSERT INTO runs (id, goal, workdir, snapshot, status, created_at, origin) VALUES ('r1', '', '', '{}', 'queued', 1, 'steward')", []).unwrap();
    event("r1", 1, "run.queued", json!({ "goal": now }));
    let long = "长".repeat(1500);
    for (id, text) in [
        ("t1", "接口人 · 答完了\n做好了。\n全文在 Mac 上的对话里。".to_string()),
        ("t2", format!("接口人 · 答完了\n{long}…\n全文在电脑上的对话里。")),
        ("t3", "Team · Failed\nIt broke.\nIt is dealt with on the Mac.".to_string()),
        ("t4", "用完了\n额度恢复后再说一句，它就接着做；要换一个 Agent，在 Mac 上的对话里选。".to_string()),
    ] {
        conn.execute("INSERT INTO steward_messages (id, kind, text, at) VALUES (?1, 'team', ?2, 1)", [id, &text])
            .unwrap();
    }
    drop(conn);
    open_db(&path).unwrap();
    let mut conn = Connection::open(&path).unwrap();
    let data = |id: &str, seq: i64| -> Value {
        let of = "SELECT data FROM events WHERE record_id = ?1 AND seq = ?2";
        let data: String = conn.query_row(of, rusqlite::params![id, seq], |r| r.get(0)).unwrap();
        serde_json::from_str(&data).unwrap()
    };
    let kept = |id, seq| (data(id, seq)["by"].clone(), data(id, seq)["passed"].clone());
    let steward = json!("steward");
    let goal = "修白屏\n\n背景（推测）：\n上周改过";
    assert_eq!(kept("c1", 2), (steward.clone(), json!({ "text": goal, "words": "帮我修一下白屏" })));
    assert_eq!(data("c1", 2)["text"], now, "what the agent read stays");
    assert_eq!(kept("c1", 3), (steward.clone(), json!({ "text": "先跑测试", "words": "可以：先跑测试" })));
    assert_eq!(kept("c2", 2), (steward.clone(), json!({ "text": "Fix it", "words": "please fix it" })));
    assert_eq!(kept("c3", 2), (steward, Value::Null), "a follow-up's is whole");
    for (id, seq) in [("c1", 4), ("c4", 2), ("c5", 2), ("c5", 3)] {
        assert_eq!(kept(id, seq), (Value::Null, Value::Null), "{id} {seq}");
    }
    assert_eq!(data("r1", 1)["passed"], json!({ "text": "修白屏", "words": "帮我修一下白屏" }));
    let told = |id: &str| -> String {
        conn.query_row("SELECT text FROM steward_messages WHERE id = ?1", [id], |r| r.get(0)).unwrap()
    };
    assert_eq!(told("t1"), "接口人 · 答完了\n做好了。");
    assert!(told("t2").ends_with("…\n（没写全）"));
    assert_eq!(told("t3"), "Team · Failed\nIt broke.");
    assert_eq!(told("t4"), "用完了\n额度恢复后再说一句，它就接着做；要换一个 Agent，在它的对话里选。");
    let tx = conn.transaction().unwrap();
    for step in MIGRATIONS.iter().find(|m| m.version == 172).unwrap().steps {
        assert_eq!(apply(&tx, step, &given(None)).unwrap(), 0, "a second run changes nothing");
    }
}

/// Version 174: what the steward wrote before is all looked at, a brief's own title goes, and the daily
/// brief's switch comes apart from its time.
#[test]
fn what_the_steward_wrote_before_is_on_the_briefs_page() {
    let path = temp_path("steward-briefs-page");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 172);
    conn.execute_batch(
        r##"INSERT INTO steward_messages (id, kind, text, at) VALUES
             ('b1', 'brief', '# 简报 · 2026-12-30' || char(10) || char(10) || '- 回复接口文档', 1),
             ('b2', 'brief', '- 没有标题的' || char(10) || '- 第二条', 2),
             ('r1', 'routine', '# 周报 2026-12-30' || char(10) || '做完了登录', 3);
           INSERT INTO steward_routines (n, name, look, deliver, trigger, state, said, via, created_at, since) VALUES
             (1, '周报', '合并的改动', '一份草稿', '{"kind":"schedule","cron":"0 17 * * 5"}', 'active', 'm', 'app', 1, 1),
             (2, '月报', '读过的', '一份草稿', '{"kind":"schedule","cron":"0 9 1 * *"}', 'proposed', 'm', 'app', 1, 1);
           INSERT INTO steward_routine_runs (id, routine, at, made_up, ended_at, outcome, words) VALUES ('r1', 1, 3, 0, 3, 'drafted', '做完了登录');
           DELETE FROM configs WHERE kind = 'steward';
           INSERT INTO configs (kind, id, data, updated_at) VALUES ('steward', 'app', '{"model":"m","briefAt":null}', 0);"##,
    )
    .unwrap();
    drop(conn);
    open_db(&path).unwrap();
    let mut conn = Connection::open(&path).unwrap();
    let text = |conn: &Connection, id: &str| -> (String, i64) {
        conn.query_row("SELECT text, seen FROM steward_messages WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
    };
    assert_eq!(text(&conn, "b1"), ("- 回复接口文档".into(), 1));
    assert_eq!(text(&conn, "b2"), ("- 没有标题的\n- 第二条".into(), 1));
    assert_eq!(text(&conn, "r1").0, "# 周报 2026-12-30\n做完了登录", "a draft is the person's to use as it is");
    let run: (i64, String, String) = conn
        .query_row("SELECT seen, items, words FROM steward_routine_runs", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap();
    assert_eq!(run, (1, "[]".into(), "做完了登录".into()));
    let states: Vec<String> = conn
        .prepare("SELECT state FROM steward_routines ORDER BY n")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(states, ["active", "proposed"], "what it writes and what waits stay as they were");
    let settings = config(&conn, "steward", "app");
    assert_eq!((&settings["briefOn"], &settings["briefAt"]), (&json!(false), &json!(510)));
    let tx = conn.transaction().unwrap();
    for step in MIGRATIONS.iter().find(|m| m.version == 174).unwrap().steps {
        assert_eq!(apply(&tx, step, &given(None)).unwrap(), 0, "a second run changes nothing");
    }
}

/// Version 178: what was kept of WeChat is WeChat's among the channels: still connected where it was, what it
/// saw not taken again, what waited still waiting; briefs still go to it. A second run changes nothing.
#[test]
fn wechat_becomes_one_of_the_channels() {
    let path = temp_path("channels");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 177);
    conn.execute_batch(
        r#"INSERT INTO steward_wechat VALUES ('wx1', 'bot', 'me', 'https://a.qq.com', '2.4.10', 1, 2, 'cur', 3, 'paused', 4);
           INSERT INTO steward_wechat_seen VALUES ('bot/7', 5);
           INSERT INTO steward_wechat_outbox VALUES ('u1', 'answer', 'r1', 'sending', 6), ('b1', 'brief', NULL, 'pending', 7);
           INSERT INTO steward_troubles (kind, subject, part, since) VALUES ('wechat', '', '', 8), ('signed_out', 'cx', '', 9);
           DELETE FROM configs WHERE kind = 'steward';
           INSERT INTO configs (kind, id, data, updated_at) VALUES ('steward', 'app', '{"briefWechat":true}', 0);"#,
    )
    .unwrap();
    drop(conn);
    open_db(&path).unwrap();
    let mut conn = Connection::open(&path).unwrap();
    let rows = |conn: &Connection, sql: &str| -> Vec<String> {
        conn.prepare(sql).unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
    };
    let line =
        |conn: &Connection, what: &str, from: &str| rows(conn, &format!("SELECT concat_ws('|', {what}) FROM {from}"));
    let now = |conn: &Connection| {
        [
            line(
                conn,
                "channel, id, bot_id, bot_name, user_id, user_name, base_url, protocol, consented_at, connected_at, cursor, last_in, lapse, lapsed_at",
                "steward_channels",
            ),
            line(conn, "channel, id, at", "steward_channel_seen"),
            line(conn, "message, channel, kind, reply, outcome, at, sent_as", "steward_outbox ORDER BY at"),
            line(conn, "kind, subject, since", "steward_troubles ORDER BY since"),
        ]
        .concat()
    };
    let want = [
        "wechat|wx1|bot||me||https://a.qq.com|2.4.10|1|2|cur|3|paused|4",
        "wechat|bot/7|5",
        "u1|wechat|answer|r1|sending|6",
        "b1|wechat|brief|pending|7",
        "channel|wechat|8",
        "signed_out|cx|9",
    ];
    assert_eq!(now(&conn), want);
    let settings = config(&conn, "steward", "app");
    assert_eq!((&settings["briefPush"], &settings["pushTo"]), (&json!(true), &json!(null)));
    assert_eq!(settings.get("briefWechat"), None);
    assert!(rows(&conn, "SELECT name FROM sqlite_master WHERE name LIKE 'steward_wechat%'").is_empty());
    let tx = conn.transaction().unwrap();
    for step in MIGRATIONS.iter().find(|m| m.version == 178).unwrap().steps {
        assert_eq!(apply(&tx, step, &given(None)).unwrap(), 0, "a second run changes nothing");
    }
    assert_eq!(now(&tx), want);
}
