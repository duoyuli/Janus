//! Upgrades of the steward (the assistant before it): its settings, briefs, messages, wiki, follow-ups and sources.

use super::*;
use crate::steward::store::StewardDb;
use crate::steward::store::teams::StewardTeamsDb;
use crate::steward::store::wechat::WechatDb;
use crate::steward::store::wiki::WikiDb;

/// Version 37: the assistant's settings get a name, empty (Janus) for the ones saved before it.
#[test]
fn the_assistant_gets_a_name() {
    let path = temp_path("assistant-name");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    before_steward(&conn);
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('assistant', 'assistant', ?1, 0)",
        params![
            json!({ "api": "openai", "baseUrl": "", "model": "m", "consentedAt": null, "briefAt": "08:30" })
                .to_string()
        ],
    )
    .unwrap();
    rewind(&conn, 36);
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let s = config(&conn, "steward", "app");
    assert_eq!((s["name"].as_str(), s["model"].as_str()), (Some(""), Some("m")));
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// Version 39: every brief written before has its row in the assistant's log, which says today's
/// brief was written even once the person deletes it; the conversation gets none.
#[test]
fn briefs_get_their_log_rows() {
    let path = temp_path("brief-log");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    before_steward(&conn);
    conn.execute_batch(
        "INSERT INTO assistant_messages (id, kind, text, at) VALUES ('b1', 'brief', '今日简报', 100);
         INSERT INTO assistant_messages (id, kind, text, at) VALUES ('a1', 'reply', '好的', 200);",
    )
    .unwrap();
    rewind(&conn, 38);
    drop(conn);
    open(&path).unwrap();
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
    drop(open(&path).unwrap());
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
    open(&path).unwrap();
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
    drop(open(&path).unwrap());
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
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    for (id, minutes) in
        [("m5", 15), ("m10", 15), ("m30", 30), ("m60", 60), ("m120", 120), ("m480", 240), ("m1440", 240)]
    {
        assert_eq!(config(&conn, "steward", id)["organizeMinutes"], minutes, "{id}");
    }
}

/// Version 42: sessions sources read Janus's own chats and team runs too; other sources none.
#[test]
fn sessions_sources_read_janus_chats_and_teams() {
    let path = temp_path("janus-records");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    before_steward(&conn);
    for (id, kind) in [("s1", "sessions"), ("s2", "folder")] {
        let s = json!({ "id": id, "kind": kind, "name": "x", "enabled": true, "path": "", "records": [], "apps": [], "organize": false, "createdAt": 0 });
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('assistant_source', ?1, ?2, 0)",
            params![id, s.to_string()],
        )
        .unwrap();
    }
    rewind(&conn, 41);
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    assert_eq!(config(&conn, "steward_source", "s1")["janus"], json!(["chats", "runs"]), "Janus runs since version 93");
    assert_eq!(config(&conn, "steward_source", "s2")["janus"], json!([]));
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// Version 43: the apps a notifications source read become apps it only collects, never ones it
/// judges; their notifications get a cursor of their own. (Version 75 keeps the apps by name.)
#[test]
fn picked_notification_apps_become_collected_only() {
    let path = temp_path("app-tiers");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    before_steward(&conn);
    for (id, kind, apps) in [("n1", "notifications", json!(["com.a", "com.b"])), ("f1", "folder", json!([]))] {
        let s = json!({ "id": id, "kind": kind, "name": "x", "enabled": true, "path": "", "records": [], "janus": [], "apps": apps, "organize": false, "createdAt": 0 });
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('assistant_source', ?1, ?2, 0)",
            params![id, s.to_string()],
        )
        .unwrap();
    }
    // What version 42 collected: items keyed by row id, Janus's own notifications among them.
    for (id, source, title) in [
        ("i1", "n1", "com.a · 王总"),
        ("i2", "n1", "io.github.duoyuli.janus · Janus"),
        ("i3", "f1", "io.github.duoyuli.janus · x"),
    ] {
        conn.execute(
            "INSERT INTO assistant_items (id, source, key, title, body, at, seen_at) VALUES (?1, ?2, ?1, ?3, '', 0, 0)",
            params![id, source, title],
        )
        .unwrap();
    }
    undo_45(&conn);
    conn.execute_batch(
        "DROP TABLE assistant_evidence; DROP TABLE assistant_notification_cursors; DROP TABLE assistant_gaps;",
    )
    .unwrap();
    rewind(&conn, 42);
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let mut items = conn.prepare("SELECT id FROM steward_items ORDER BY id").unwrap();
    let items: Vec<String> = items.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
    assert_eq!(
        items,
        ["i1", "i3"],
        "Janus's own notifications go, the others' stay (a folder's file named so stays too)"
    );
    assert_eq!(config(&conn, "steward_source", "n1")["apps"], json!(["com.a", "com.b"]));
    assert_eq!(config(&conn, "steward_source", "f1")["apps"], json!([]));
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM steward_notification_cursors", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 0);
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// Version 44: the conversation's messages say where they were said, the ones before it all in
/// the app; WeChat's connection, the messages seen and what went back get their tables, empty.
#[test]
fn messages_say_they_were_said_in_the_app() {
    let path = temp_path("message-via");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    before_steward(&conn);
    conn.execute_batch(
        "DROP TABLE assistant_weixin; DROP TABLE assistant_weixin_seen; DROP TABLE assistant_weixin_outbox;
         DROP TABLE assistant_messages;
         CREATE TABLE assistant_messages (id TEXT PRIMARY KEY, kind TEXT NOT NULL, text TEXT NOT NULL, at INTEGER NOT NULL);
         INSERT INTO assistant_messages (id, kind, text, at) VALUES ('u1', 'user', '你好', 100);
         INSERT INTO assistant_messages (id, kind, text, at) VALUES ('a1', 'reply', '收到', 200);",
    )
    .unwrap();
    rewind(&conn, 43);
    drop(conn);
    let (db, _) = open(&path).unwrap();
    let via: Vec<crate::steward::store::Via> = db.messages(0).unwrap().into_iter().map(|m| m.via).collect();
    assert_eq!(via, [crate::steward::store::Via::App, crate::steward::store::Via::App]);
    assert!(db.wechat_link().unwrap().is_none());
    drop(db);
    let conn = Connection::open(&path).unwrap();
    // What went back is in the outbox since version 67.
    for (table, n) in [("steward_wechat_seen", 0), ("steward_wechat_outbox", 0)] {
        let got: i64 = conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0)).unwrap();
        assert_eq!(got, n, "{table}");
    }
}

/// What version 45 added, taken out again: a database as version 44 left it.
fn undo_45(conn: &Connection) {
    conn.execute_batch(
        "DROP TABLE assistant_grant; DROP TABLE assistant_events; DROP TABLE assistant_batches;
         DROP TABLE assistant_batch_members; DROP TABLE assistant_attempts; DROP TABLE assistant_decisions;
         DROP TABLE assistant_digests; DROP TABLE assistant_digest_members; DROP TABLE assistant_tells;",
    )
    .unwrap();
}

/// Version 45: the assistant's settings got proactive judging and the quiet hours, and the judging
/// tables; version 75 takes them all out again, and settings from before either reach the latest
/// shape.
#[test]
fn settings_from_before_judging_reach_the_shape_after_it() {
    let path = temp_path("proactive");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    before_steward(&conn);
    let s = json!({ "name": "", "api": "openai", "baseUrl": "", "model": "m", "consentedAt": null, "briefAt": "08:30", "organizeMinutes": 1440 });
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('assistant', 'assistant', ?1, 0)",
        params![s.to_string()],
    )
    .unwrap();
    undo_45(&conn);
    rewind(&conn, 44);
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let s = config(&conn, "steward", "app");
    assert!(["proactive", "quietFrom", "quietTo"].iter().all(|k| s.get(k).is_none()), "{s}");
    let grant: i64 =
        conn.query_row("SELECT COUNT(*) FROM sqlite_master WHERE name = 'steward_grant'", [], |r| r.get(0)).unwrap();
    assert_eq!(grant, 0);
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// Version 46: an app judged in the quiet hours too is judged as the others are; the other apps
/// and sources stay as they were. Version 75 keeps every app that was not off by its name.
#[test]
fn apps_judged_in_the_quiet_hours_too_are_judged_as_the_others() {
    let path = temp_path("judge-always");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    before_steward(&conn);
    let apps = json!([
        { "app": "com.a", "tier": "judge_always", "since": 5 },
        { "app": "com.b", "tier": "collect", "since": 6 },
        { "app": "com.c", "tier": "judge", "since": 7 },
    ]);
    for (id, apps) in [("n1", apps.clone()), ("n2", json!([{ "app": "com.d", "tier": "collect", "since": 8 }]))] {
        let s = json!({ "id": id, "kind": "notifications", "name": "x", "enabled": true, "path": "", "records": [], "janus": [], "apps": apps, "organize": false, "createdAt": 0 });
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('assistant_source', ?1, ?2, 0)",
            params![id, s.to_string()],
        )
        .unwrap();
    }
    rewind(&conn, 45);
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    assert_eq!(config(&conn, "steward_source", "n1")["apps"], json!(["com.a", "com.b", "com.c"]));
    assert_eq!(config(&conn, "steward_source", "n2")["apps"], json!(["com.d"]));
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// Version 47: the conversation's messages say which pictures came with them; the ones before
/// had none.
#[test]
fn messages_from_before_pictures_have_none() {
    let path = temp_path("message-images");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    before_steward(&conn);
    conn.execute_batch(
        "ALTER TABLE assistant_messages DROP COLUMN images;
         INSERT INTO assistant_messages (id, kind, text, at, via) VALUES ('u1', 'user', '你好', 100, 'weixin');",
    )
    .unwrap();
    rewind(&conn, 46);
    drop(conn);
    let (db, _) = open(&path).unwrap();
    let m = db.messages(0).unwrap();
    assert_eq!((m[0].text.as_str(), m[0].via, m[0].images.len()), ("你好", crate::steward::store::Via::Wechat, 0));
}

/// Version 48: the assistant's settings say briefs do not go to WeChat until the person chooses
/// it, and what became of each brief in WeChat has its table, empty.
#[test]
fn briefs_do_not_go_to_wechat_until_chosen() {
    let path = temp_path("brief-weixin");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    before_steward(&conn);
    let s = json!({ "name": "", "api": "openai", "baseUrl": "", "model": "m", "consentedAt": null, "briefAt": "08:30",
                    "organizeMinutes": 1440, "proactive": true, "quietFrom": "22:00", "quietTo": "08:00", "keyVersion": "" });
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('assistant', 'assistant', ?1, 0)",
        params![s.to_string()],
    )
    .unwrap();
    conn.execute_batch("DROP TABLE assistant_weixin_outbox;").unwrap();
    rewind(&conn, 47);
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    assert_eq!(config(&conn, "steward", "app")["briefWechat"], json!(false), "briefWechat since version 93");
    // What became of the briefs in WeChat is in the outbox since version 67.
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM steward_wechat_outbox", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 0);
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// Version 52: the memory of 「关于我」 and its log rows are gone (the wiki starts empty); each
/// todo becomes a follow-up, with no team, page or run, and its log row says so.
#[test]
fn todos_become_follow_ups_and_the_memory_goes() {
    let path = temp_path("follow-ups");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    before_steward(&conn);
    conn.execute_batch(
        "DROP TABLE assistant_follow_ups; DROP TABLE assistant_citations; DROP TABLE assistant_suggestions;
         CREATE TABLE assistant_memory (
             id TEXT PRIMARY KEY, topic TEXT NOT NULL, text TEXT NOT NULL, basis TEXT NOT NULL,
             created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
         CREATE TABLE assistant_todos (
             id TEXT PRIMARY KEY, text TEXT NOT NULL, due INTEGER, done_at INTEGER, created_at INTEGER NOT NULL);
         INSERT INTO assistant_memory VALUES ('m1', '工作', '写 Rust', '[]', 1, 1);
         INSERT INTO assistant_todos VALUES ('t1', '回复王总', 500, NULL, 100);
         INSERT INTO assistant_log (id, kind, data, at) VALUES ('l1', 'memory', '{\"after\":{\"text\":\"写 Rust\"}}', 1);
         INSERT INTO assistant_log (id, kind, data, at) VALUES ('l2', 'todo', '{\"todo\":\"t1\",\"text\":\"回复王总\",\"by\":\"a1\"}', 2);",
    )
    .unwrap();
    rewind(&conn, 51);
    drop(conn);
    let (db, _) = open(&path).unwrap();
    let f = db.follow_up("t1").unwrap().unwrap();
    assert_eq!((f.text.as_str(), f.due, f.created_at), ("回复王总", Some(500), 100));
    assert!(f.team.is_none() && f.page.is_none() && f.sent.is_none());
    let activity = db.activity(10).unwrap();
    assert_eq!(activity.len(), 1, "the memory's row is gone");
    assert_eq!(activity[0].by.as_deref(), Some("a1"));
    let noted = crate::steward::store::activity::FollowUpLog { follow_up: "t1".into(), text: "回复王总".into() };
    assert_eq!(activity[0].data, crate::steward::store::activity::ActivityData::FollowUp(noted));
    drop(db);
    let conn = Connection::open(&path).unwrap();
    let tables: i64 = conn
        .query_row("SELECT COUNT(*) FROM sqlite_master WHERE name IN ('steward_memory', 'steward_todos')", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(tables, 0);
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// Version 53: the assistant is the steward. Its tables (and indexes), settings and sources, the
/// runs it passed on and their events, and its folders in the Janus home take the new name.
#[test]
fn the_assistant_becomes_the_steward() {
    let path = temp_path("steward");
    let home = home_of(&path).to_path_buf();
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    before_steward(&conn);
    super::before_solos(&conn);
    conn.execute_batch(
        "INSERT INTO assistant_follow_ups (id, text, created_at) VALUES ('t1', '周五前回复', 0);
         INSERT INTO runs (id, kind, goal, workdir, snapshot, status, created_at, origin, dispatch_key)
           VALUES ('r1', 'goal', 'g', '/w', '{}', 'running', 0, 'assistant', 'assistant:u1'),
                  ('r2', 'goal', 'g', '/w', '{}', 'running', 0, 'assistant', 'follow-up:t1');
         INSERT INTO events (run_id, seq, ts, type, actor, text, data)
           VALUES ('r1', 1, 0, 'run.queued', 'assistant', '', '{\"origin\": {\"kind\": \"assistant\", \"key\": \"assistant:u1\"}}');",
    )
    .unwrap();
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('assistant', 'assistant', ?1, 0)",
        params![serde_json::to_string(&crate::steward::Settings::default()).unwrap()],
    )
    .unwrap();
    let source = json!({ "id": "s1", "kind": "folder", "name": "下载", "enabled": true, "path": "/d", "records": [], "janus": [],
                         "apps": [], "organize": false, "createdAt": 0 });
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('assistant_source', 's1', ?1, 0)",
        params![source.to_string()],
    )
    .unwrap();
    rewind(&conn, 52);
    drop(conn);
    for (file, text) in [
        ("data/assistant/wiki/我.md", "# 我\n"),
        ("data/secrets/assistant/key.json", "{}"),
        ("logs/assistant.log", "log"),
    ] {
        std::fs::create_dir_all(home.join(file).parent().unwrap()).unwrap();
        std::fs::write(home.join(file), text).unwrap();
    }
    std::fs::create_dir_all(home.join("cache/assistant/v1/node_modules")).unwrap();
    open(&path).unwrap();

    let conn = Connection::open(&path).unwrap();
    let old: i64 =
        conn.query_row("SELECT COUNT(*) FROM sqlite_master WHERE name LIKE '%assistant%'", [], |r| r.get(0)).unwrap();
    assert_eq!(old, 0, "no table or index keeps the old name");
    let text: String = conn.query_row("SELECT text FROM steward_follow_ups WHERE id = 't1'", [], |r| r.get(0)).unwrap();
    assert_eq!(text, "周五前回复");
    assert_eq!(config(&conn, "steward", "app")["briefAt"], json!(8 * 60 + 30), "a minute since version 64");
    assert_eq!(config(&conn, "steward_source", "s1")["name"], json!("下载"));
    let runs: Vec<(String, String)> = conn
        .prepare("SELECT origin, dispatch_key FROM runs ORDER BY id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(runs, [("steward".into(), "steward:u1".into()), ("steward".into(), "follow-up:t1".into())]);
    let (actor, kind): (String, String) = conn
        .query_row("SELECT actor, json_extract(data, '$.origin.kind') FROM events WHERE record_id = 'r1'", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!((actor.as_str(), kind.as_str()), ("steward", "steward"));
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());

    let layout = Layout::new(&home);
    assert_eq!(std::fs::read_to_string(layout.steward_wiki().join("我.md")).unwrap(), "# 我\n");
    assert!(layout.steward_key().exists() && layout.steward_log().exists());
    for gone in ["data/assistant", "data/secrets/assistant", "logs/assistant.log", "cache/assistant"] {
        assert!(!home.join(gone).exists(), "{gone}");
    }
}

/// Version 54: the wiki's pages go into a folder for their kind, without their `kind:` line; the
/// person's own page and a page of no kind stay at the top; what the person had not committed is
/// committed as theirs first, so the lines stay theirs; the index is written. Running it again
/// changes nothing.
#[test]
fn wiki_pages_go_into_folders_for_their_kind() {
    use crate::steward::wiki::store::{Author, Store};
    use janus_base::lang::Lang;
    let path = temp_path("wiki-folders");
    let home = home_of(&path).to_path_buf();
    drop(open(&path).unwrap());
    let wiki = Layout::new(&home).steward_wiki();
    let store = Store::new(wiki.clone(), Lang::Zh);
    store.ensure(Lang::Zh).unwrap();
    for (file, text) in [
        ("我.md", "---\nkind: me\n---\n# 我\n"),
        ("张三.md", "---\nkind: person\naliases: [老张]\n---\n# 张三\n\n## 工作\n- 管评审 ^i1\n"),
        ("Janus.md", "---\nkind: project\n---\n# Janus\n"),
        ("随笔.md", "---\nkind: note\n---\n# 随笔\n"),
    ] {
        std::fs::write(wiki.join(file), text).unwrap();
    }
    store.commit(&[], Author::Steward, "old").unwrap();
    std::fs::write(wiki.join("Janus.md"), "---\nkind: project\n---\n# Janus\n\n本地优先。\n").unwrap();

    let mut conn = Connection::open(&path).unwrap();
    let tx = conn.transaction().unwrap();
    let step = Step::Home(steps::steward::wiki_into_folders);
    assert_eq!(apply(&tx, &step, Some(&home)).unwrap(), 4);
    tx.commit().unwrap();
    assert_eq!(store.names(), ["人/张三", "我", "随笔", "项目/Janus"]);
    let read = |n: &str| store.read(n).unwrap().unwrap().text;
    assert_eq!(read("人/张三"), "---\naliases: [老张]\n---\n# 张三\n\n## 工作\n- 管评审 ^i1\n");
    assert_eq!((read("我"), read("随笔")), ("# 我\n".into(), "# 随笔\n".into()));
    assert!(store.pending().unwrap().is_empty());
    let blame = store.blame("项目/Janus");
    let line = read("项目/Janus").lines().position(|l| l == "本地优先。").unwrap();
    assert_eq!(blame[line], Some(Author::Person), "what the person wrote stays theirs: {blame:?}");
    // The index is the live wiki's: written again at its next commit.
    store.commit(&[], Author::Steward, "next").unwrap();
    let index = std::fs::read_to_string(wiki.join("index.md")).unwrap();
    assert!(index.contains("## 人\n\n- [[张三]]") && index.contains("## 项目\n\n- [[Janus]]：本地优先。"), "{index}");

    let tx = conn.transaction().unwrap();
    assert_eq!(apply(&tx, &step, Some(&home)).unwrap(), 0, "a second run changes nothing");
}

/// Version 56: a suggestion names its page by its path; one whose page is gone keeps the title.
/// Running it again changes nothing.
#[test]
fn suggestions_name_their_page_by_its_path() {
    use crate::steward::wiki::store::{Author, Store};
    use janus_base::lang::Lang;
    let path = temp_path("suggestion-paths");
    let home = home_of(&path).to_path_buf();
    drop(open(&path).unwrap());
    let store = Store::new(Layout::new(&home).steward_wiki(), Lang::Zh);
    store.ensure(Lang::Zh).unwrap();
    store.write("人/张三", "# 张三\n").unwrap();
    store.commit(&[], Author::Person, "old").unwrap();
    let mut conn = Connection::open(&path).unwrap();
    for (id, page) in [("g1", "张三"), ("g2", "李四")] {
        conn.execute(
            "INSERT INTO steward_suggestions (id, page, item, action, was, text, why, refs, state, created_at)
             VALUES (?1, ?2, 'i1', 'update', 'a', 'b', 'c', '[]', 'open', 0)",
            params![id, page],
        )
        .unwrap();
    }
    let tx = conn.transaction().unwrap();
    let step = Step::Home(steps::steward::suggestions_name_pages_by_path);
    assert_eq!(apply(&tx, &step, Some(&home)).unwrap(), 1);
    tx.commit().unwrap();
    let pages: Vec<String> = conn
        .prepare("SELECT page FROM steward_suggestions ORDER BY id")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(pages, ["人/张三", "李四"]);
    let tx = conn.transaction().unwrap();
    assert_eq!(apply(&tx, &step, Some(&home)).unwrap(), 0, "a second run changes nothing");
}

/// Version 56: each brief keeps how many items came in before it, from the collection rows it
/// replaces; once the wiki has been written, the next look reads on from the upgrade, not a
/// month back; and folder changes made keep the folder they were made in.
#[test]
fn briefs_keep_what_came_in_and_looks_read_on() {
    let path = temp_path("brief-collected");
    drop(open(&path).unwrap());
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
    open(&path).unwrap();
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
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        "ALTER TABLE steward_follow_ups DROP COLUMN closed_why;
         ALTER TABLE steward_follow_ups RENAME COLUMN closed_at TO done_at;
         INSERT INTO steward_follow_ups (id, text, created_at, done_at) VALUES ('t1', '回复', 0, 5);",
    )
    .unwrap();
    rewind(&conn, 57);
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let (done, why): (Option<i64>, Option<String>) = conn
        .query_row("SELECT closed_at, closed_why FROM steward_follow_ups WHERE id = 't1'", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!((done, why), (Some(5), None), "ticked off by the person");
}

/// Version 104: a follow-up has a state; `done_at` is `closed_at`. One open stays open, one with
/// the steward's grounds is closed by it, the rest were ticked off by the person.
#[test]
fn follow_ups_have_a_state() {
    let path = temp_path("follow-up-state");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        "ALTER TABLE steward_follow_ups DROP COLUMN state;
         ALTER TABLE steward_follow_ups RENAME COLUMN closed_at TO done_at;
         INSERT INTO steward_follow_ups (id, text, created_at, done_at, closed_why) VALUES
           ('open', '回复', 0, NULL, NULL), ('done', '报价', 0, 5, NULL), ('closed', '周报', 0, 6, '已经发了');",
    )
    .unwrap();
    rewind(&conn, 103);
    drop(conn);
    let (db, _) = open(&path).unwrap();
    let state = |id: &str| {
        let f = db.follow_up(id).unwrap().unwrap();
        (f.state(), f.standing.closed_at())
    };
    use crate::steward::store::wiki::FollowUpState;
    assert_eq!(state("open"), (FollowUpState::Open, None));
    assert_eq!(state("done"), (FollowUpState::Done, Some(5)));
    assert_eq!(state("closed"), (FollowUpState::Closed, Some(6)));
}

/// Version 57: the steward no longer tidies folders: proposals and their log rows go, and a folder
/// source loses `organize`.
#[test]
fn folder_tidying_goes() {
    let path = temp_path("no-folder-changes");
    drop(open(&path).unwrap());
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
    open(&path).unwrap();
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
    drop(open(&path).unwrap());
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
    assert_eq!(apply(&tx, &step, Some(&home)).unwrap(), 2);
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
    drop(open(&path).unwrap());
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
    assert_eq!(apply(&tx, &step, None).unwrap(), 2);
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
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        r#"DROP TABLE steward_tidy_plans;
           INSERT INTO configs (kind, id, data, updated_at) VALUES ('steward_source', 's1',
             '{"id":"s1","kind":"folder","name":"","enabled":true,"path":"/x","records":[],"janus":[],"apps":[],"connector":null,"createdAt":0}', 0);"#,
    )
    .unwrap();
    rewind(&conn, 71);
    drop(conn);
    open(&path).unwrap();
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
        drop(open(&path).unwrap());
        let conn = Connection::open(&path).unwrap();
        before_steward_names(&conn);
        conn.execute_batch(&format!("DROP TABLE steward_context; {rows}")).unwrap();
        rewind(&conn, 73);
        drop(conn);
        let before = janus_base::util::now_ms();
        open(&path).unwrap();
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

/// Version 83: where reading each notifications source got to moves from `steward_notice_cursors`
/// to `steward_notification_cursors`, rows and all; a second run changes nothing.
#[test]
fn notice_cursors_become_notification_cursors() {
    let path = temp_path("notification-cursors");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        "ALTER TABLE steward_notification_cursors RENAME TO steward_notice_cursors;
         INSERT INTO steward_notice_cursors (source, delivered, rec_id, file, at) VALUES ('n', 812.5, 42, 7, 100);",
    )
    .unwrap();
    rewind(&conn, 82);
    drop(conn);
    open(&path).unwrap();
    let mut conn = Connection::open(&path).unwrap();
    let row: (String, f64, i64, i64, i64) = conn
        .query_row("SELECT source, delivered, rec_id, file, at FROM steward_notification_cursors", [], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })
        .unwrap();
    assert_eq!(row, ("n".to_string(), 812.5, 42, 7, 100));
    let old: i64 = conn
        .query_row("SELECT COUNT(*) FROM sqlite_master WHERE name = 'steward_notice_cursors'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(old, 0, "the old table is gone");
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
    let tx = conn.transaction().unwrap();
    let step = Step::Custom(steps::steward::notification_cursors_are_named_so);
    assert_eq!(apply(&tx, &step, None).unwrap(), 0, "a second run changes nothing");
}

/// Version 99: the steward's settings saved before it may use the library, as new ones do.
#[test]
fn the_steward_may_use_the_library() {
    let path = temp_path("steward-library");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    let s = json!({ "name": "", "api": "openai", "baseUrl": "", "model": "m", "consentedAt": 1, "briefAt": 510,
                    "briefWechat": false, "organizeMinutes": 30, "keyVersion": "", "teams": {}, "me": [], "wikiRemote": null });
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('steward', 'steward', ?1, 0)",
        params![s.to_string()],
    )
    .unwrap();
    rewind(&conn, 98);
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    assert_eq!(config(&conn, "steward", "app")["library"], json!(true));
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// Version 115: the steward's model thinks before it answers, high for a steward set up before.
#[test]
fn the_steward_thinks_high_unless_lowered() {
    let path = temp_path("steward-thinking");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    let s = json!({ "name": "", "api": "anthropic", "baseUrl": "", "model": "m", "consentedAt": 1, "briefAt": 510,
                    "briefWechat": false, "organizeMinutes": 30, "keyVersion": "", "teams": {}, "me": [], "wikiRemote": null,
                    "library": true, "shell": true, "aboutYou": true });
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('steward', 'app', ?1, 0)",
        params![s.to_string()],
    )
    .unwrap();
    rewind(&conn, 114);
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    assert_eq!(config(&conn, "steward", "app")["thinking"], json!("high"));
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// Version 116: the steward tells of the runs it did not dispatch too, on for a steward set up
/// before.
#[test]
fn the_steward_tells_of_other_runs_unless_turned_off() {
    let path = temp_path("steward-other-runs");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    let s = json!({ "name": "", "api": "anthropic", "baseUrl": "", "model": "m", "thinking": "high", "consentedAt": 1,
                    "briefAt": 510, "briefWechat": false, "organizeMinutes": 30, "keyVersion": "", "teams": {}, "me": [],
                    "wikiRemote": null, "library": true, "shell": true, "aboutYou": true });
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('steward', 'app', ?1, 0)",
        params![s.to_string()],
    )
    .unwrap();
    rewind(&conn, 115);
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    assert_eq!(config(&conn, "steward", "app")["otherRuns"], json!(true));
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// Version 100: the steward may run commands, on for a steward set up before.
#[test]
fn the_steward_may_run_commands() {
    let path = temp_path("steward-shell");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    let s = json!({ "name": "", "api": "openai", "baseUrl": "", "model": "m", "consentedAt": 1, "briefAt": 510,
                    "briefWechat": false, "organizeMinutes": 30, "keyVersion": "", "teams": {}, "me": [], "wikiRemote": null,
                    "library": false });
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('steward', 'steward', ?1, 0)",
        params![s.to_string()],
    )
    .unwrap();
    rewind(&conn, 99);
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let after = config(&conn, "steward", "app");
    assert_eq!((after["shell"].clone(), after["library"].clone()), (json!(true), json!(false)));
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// Version 105: what the steward handed off went to a team, and every chat was the person's: the
/// drafts and their activity rows say so, and read as before; a second run changes nothing.
#[test]
fn what_was_handed_off_went_to_teams() {
    let path = temp_path("handoffs");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 104);
    conn.execute_batch(
        "ALTER TABLE steward_dispatches DROP COLUMN target; ALTER TABLE steward_dispatches DROP COLUMN project;
         ALTER TABLE steward_dispatches DROP COLUMN employee; ALTER TABLE steward_dispatches DROP COLUMN agent;
         ALTER TABLE steward_dispatches DROP COLUMN chat_sends; ALTER TABLE solos DROP COLUMN origin;",
    )
    .unwrap();
    conn.execute_batch(
        r#"INSERT INTO steward_dispatches (id, said, via, said_at, words, team, goal, context, state, code, run_id, created_at, decided_at)
             VALUES ('d1', 'u1', 'app', 1, '修白屏', 'ws', '修好白屏', '', 'dispatched', 1, 'r1', 1, 2);
           INSERT INTO steward_activity (id, kind, data, at) VALUES
             ('a1', 'dispatched', '{"dispatch":"d1","run":"r1","team":"ws","goal":"修好白屏"}', 2),
             ('a2', 'brief', '{"id":"m1"}', 3);"#,
    )
    .unwrap();
    drop(conn);
    let (db, _) = open(&path).unwrap();
    let d = db.dispatch_of_run("r1").unwrap().unwrap();
    assert_eq!(d.to, crate::steward::store::teams::DispatchTo::Team("ws".into()));
    assert_eq!(d.chat_sends, 0);
    drop(db);
    let mut conn = Connection::open(&path).unwrap();
    let sent: String = conn.query_row("SELECT data FROM steward_activity WHERE id = 'a1'", [], |r| r.get(0)).unwrap();
    let log: crate::steward::store::activity::DispatchedLog = serde_json::from_str(&sent).unwrap();
    assert_eq!(log.to, crate::steward::store::activity::PassedTo::Team { team: "ws".into() });
    let brief: String = conn.query_row("SELECT data FROM steward_activity WHERE id = 'a2'", [], |r| r.get(0)).unwrap();
    assert_eq!(brief, r#"{"id":"m1"}"#, "other rows are left as they were");
    let origin: i64 = conn
        .query_row("SELECT COUNT(*) FROM pragma_table_info('solos') WHERE name = 'origin'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(origin, 1);
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
    let tx = conn.transaction().unwrap();
    let step = Step::Custom(steps::steward::dispatches_go_to_chats);
    assert_eq!(apply(&tx, &step, None).unwrap(), 0, "a second run changes nothing");
}

/// Version 112: each item says which of its source's places it came from, read once from its
/// key: a sessions source's Janus conversations and record directories (the longest that holds
/// it), the rest of its sources' whole.
#[test]
fn items_say_where_they_came_from() {
    let path = temp_path("item-places");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 111);
    let sessions = json!({ "id": "s1", "kind": "sessions", "name": "", "enabled": true, "path": "",
        "records": [{ "of": "claude", "path": "/h/.claude/projects" }, { "of": "claude", "path": "/h/.claude/projects/deep" }],
        "janus": ["chats", "runs"], "apps": [], "connector": null, "tidy": "off", "createdAt": 1 });
    let folder = json!({ "id": "s2", "kind": "folder", "name": "", "enabled": true, "path": "/notes",
        "records": [], "janus": [], "apps": [], "connector": null, "tidy": "off", "createdAt": 1 });
    for (id, v) in [("s1", sessions), ("s2", folder)] {
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('steward_source', ?1, ?2, 0)",
            params![id, v.to_string()],
        )
        .unwrap();
    }
    conn.execute_batch(
        "INSERT INTO steward_items (id, source, key, title, body, at, seen_at, link, summary) VALUES
           ('i1', 's1', 'janus:chats:r1', 't', '', 1, 1, '', ''),
           ('i2', 's1', 'janus:runs:r2', 't', '', 1, 1, '', ''),
           ('i3', 's1', '/h/.claude/projects/a/x.jsonl', 't', '', 1, 1, '', ''),
           ('i4', 's1', '/h/.claude/projects/deep/y.jsonl', 't', '', 1, 1, '', ''),
           ('i5', 's1', '/gone/z.jsonl', 't', '', 1, 1, '', ''),
           ('i6', 's2', 'janus:chats:looks-like-one.md', 't', '', 1, 1, '', '');",
    )
    .unwrap();
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let places: Vec<(String, String, String)> = conn
        .prepare("SELECT id, place_kind, place FROM steward_items ORDER BY id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let want = [
        ("i1", "janus", "chats"),
        ("i2", "janus", "runs"),
        ("i3", "records", "/h/.claude/projects"),
        ("i4", "records", "/h/.claude/projects/deep"),
        ("i5", "records", ""),
        ("i6", "whole", ""),
    ];
    let got: Vec<(&str, &str, &str)> = places.iter().map(|(a, b, c)| (a.as_str(), b.as_str(), c.as_str())).collect();
    assert_eq!(got, want);
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// Version 113: a connector keeps of its way only what its preset does not say, and is read
/// back the same way it was before; a second run changes nothing.
#[test]
fn connectors_keep_only_their_own_way() {
    use crate::steward::connectors::{McpLogin, Transport, Way};
    let path = temp_path("connector-ways");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 112);
    let connector = |preset: &str, transport: &str, login: &str, header: &str| {
        json!({ "preset": preset, "url": "https://x.example.com/mcp", "transport": transport, "login": login,
            "header": header, "uses": "collect", "tools": [], "known": [], "readOnly": [], "account": "",
            "me": [], "want": "", "signedAt": 0 })
    };
    let rows = [
        ("c1", connector("github", "http", "oauth", "Authorization")),
        ("c2", connector("github", "http", "token", "X-Token")),
        ("c3", connector("gmail", "imap", "password", "Authorization")),
        ("c4", connector("calendar", "apple", "system", "")),
        ("c5", connector("custom", "sse", "token", "Authorization")),
        ("c6", connector("custom", "http", "none", "Authorization")),
    ];
    for (id, c) in &rows {
        let v = json!({ "id": id, "kind": "connector", "name": "", "enabled": true, "path": "", "records": [],
            "janus": [], "apps": [], "connector": c, "tidy": "off", "createdAt": 1 });
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('steward_source', ?1, ?2, 0)",
            params![id, v.to_string()],
        )
        .unwrap();
    }
    drop(conn);
    let (db, _) = open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let kept = |id: &str| {
        let c = &config(&conn, "steward_source", id)["connector"];
        (c.get("transport").cloned(), c.get("login").cloned(), c.get("header").cloned())
    };
    assert_eq!(kept("c1"), (None, Some(json!("oauth")), None));
    assert_eq!(kept("c2"), (None, Some(json!("token")), Some(json!("X-Token"))));
    assert_eq!(kept("c3"), (None, None, None));
    assert_eq!(kept("c4"), (None, None, None));
    assert_eq!(kept("c5"), (Some(json!("sse")), Some(json!("token")), Some(json!("Authorization"))));
    assert_eq!(kept("c6"), (Some(json!("http")), Some(json!("none")), None));
    let way = |id: &str| db.get::<crate::steward::Source>(id).unwrap().unwrap().connector().unwrap().way.clone();
    assert_eq!(way("c1"), Way::Mcp { transport: Transport::Http, login: McpLogin::Oauth });
    assert_eq!(way("c2"), Way::Mcp { transport: Transport::Http, login: McpLogin::Token { header: "X-Token".into() } });
    assert_eq!(way("c3"), Way::Mail);
    assert_eq!(way("c4"), Way::Apple);
    assert_eq!(
        way("c5"),
        Way::Mcp { transport: Transport::Sse, login: McpLogin::Token { header: "Authorization".into() } }
    );
    assert_eq!(way("c6"), Way::Mcp { transport: Transport::Http, login: McpLogin::None });
    drop(conn);
    let mut conn = Connection::open(&path).unwrap();
    let tx = conn.transaction().unwrap();
    let step = Step::Custom(steps::steward::connectors_keep_only_their_own_way);
    assert_eq!(apply(&tx, &step, None).unwrap(), 0, "a second run changes nothing");
}

/// Version 114: the steward's settings move to the id every one-row setting has, and read back as
/// they were; a second run changes nothing.
#[test]
fn steward_settings_share_the_app_id() {
    let path = temp_path("steward-settings-app-id");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    let mut s = serde_json::to_value(crate::steward::Settings::default()).unwrap();
    s["name"] = json!("小管");
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('steward', 'app', ?1, 0)",
        params![s.to_string()],
    )
    .unwrap();
    rewind(&conn, 113);
    assert!(conn.query_row("SELECT 1 FROM configs WHERE kind = 'steward' AND id = 'steward'", [], |_| Ok(())).is_ok());
    drop(conn);

    let (db, report) = open(&path).unwrap();
    assert_eq!(changed(&report), [(114, 1), (123, 4), (124, 2)]);
    assert_eq!(db.app_setting::<crate::steward::Settings>().unwrap().name, "小管");
    let mut conn = Connection::open(&path).unwrap();
    assert_eq!(config(&conn, "steward", "app")["name"], "小管");
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
    let tx = conn.transaction().unwrap();
    let step = Step::Custom(steps::settings::steward_settings_share_the_app_id);
    assert_eq!(apply(&tx, &step, None).unwrap(), 0, "a second run changes nothing");
}

/// Version 121: each connected account is collected as often as its preset was until now, and an
/// app on this Mac stores none of its own; a second run changes nothing. Version 122: the nightly
/// revisit is at 03:00, as it was.
#[test]
fn accounts_and_the_revisit_keep_the_times_they_had() {
    use crate::steward::connectors::CollectEvery;
    let path = temp_path("steward-intervals");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    let mut s = serde_json::to_value(crate::steward::Settings::default()).unwrap();
    s.as_object_mut().unwrap().remove("revisitAt");
    conn.execute("UPDATE configs SET data = ?1 WHERE kind = 'steward' AND id = 'app'", params![s.to_string()]).unwrap();
    conn.execute(
        "INSERT OR IGNORE INTO configs (kind, id, data, updated_at) VALUES ('steward', 'app', ?1, 0)",
        params![s.to_string()],
    )
    .unwrap();
    let connector = |preset: &str, way: Value| {
        let mut c = json!({ "preset": preset, "url": "", "uses": "collect", "tools": [], "known": [], "readOnly": [],
            "account": "", "me": [], "want": "", "signedAt": 0 });
        c.as_object_mut().unwrap().extend(way.as_object().unwrap().clone());
        c
    };
    let rows = [
        ("c1", connector("github", json!({ "login": "oauth" }))),
        ("c2", connector("gmail", json!({}))),
        ("c3", connector("notion", json!({ "login": "oauth" }))),
        ("c4", connector("custom", json!({ "transport": "http", "login": "none" }))),
        ("c5", connector("notes", json!({}))),
    ];
    for (id, c) in &rows {
        let v = json!({ "id": id, "kind": "connector", "name": "", "enabled": true, "path": "", "records": [],
            "janus": [], "apps": [], "connector": c, "tidy": "off", "createdAt": 1 });
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('steward_source', ?1, ?2, 0)",
            params![id, v.to_string()],
        )
        .unwrap();
    }
    rewind(&conn, 120);
    drop(conn);
    let (db, _) = open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let stored = |id: &str| config(&conn, "steward_source", id)["connector"].get("every").cloned();
    assert_eq!(
        ["c1", "c2", "c3", "c4", "c5"].map(stored),
        [Some(json!("5m")), Some(json!("5m")), Some(json!("15m")), Some(json!("15m")), None]
    );
    let every = |id: &str| db.get::<crate::steward::Source>(id).unwrap().unwrap().connector().unwrap().every;
    assert_eq!(every("c3"), CollectEvery::Minutes15);
    assert_eq!(every("c5"), CollectEvery::Minutes15, "Notes at its preset's");
    assert_eq!(config(&conn, "steward", "app")["revisitAt"], 180);
    assert_eq!(db.app_setting::<crate::steward::Settings>().unwrap().revisit_at.text(), "03:00");
    drop(conn);
    let mut conn = Connection::open(&path).unwrap();
    let tx = conn.transaction().unwrap();
    let step = Step::Custom(steps::steward::accounts_pick_how_often);
    assert_eq!(apply(&tx, &step, None).unwrap(), 0, "a second run changes nothing");
}

/// Version 123: every follow-up there was the steward's, one sent went to a team's goal run, and
/// every dispatch was for a message of the person's; they read as before, and a second run
/// changes nothing.
#[test]
fn follow_ups_there_were_the_stewards_and_went_to_teams() {
    use crate::steward::store::teams::{Asked, DispatchTarget};
    use crate::steward::store::wiki::NotedBy;
    let path = temp_path("follow-up-sources");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 122);
    conn.execute_batch(
        r#"INSERT INTO steward_follow_ups (id, text, due, closed_at, created_at, team, page, run_id, closed_why, state)
             VALUES ('f1', '回复王总', NULL, NULL, 1, 'ws', NULL, 'r1', NULL, 'open'),
                    ('f2', '回复小李', NULL, NULL, 1, NULL, NULL, NULL, NULL, 'open');
           INSERT INTO steward_dispatches (id, said, via, said_at, words, team, goal, context, state, code, run_id,
               created_at, decided_at, target, project, employee, agent, chat_sends)
             VALUES ('d1', 'u1', 'wechat', 1, '修白屏', '', '修好白屏', '', 'dispatched', 1, 'r2', 1, 2, 'chat', '', 'm1', '', 1);"#,
    )
    .unwrap();
    drop(conn);
    let (db, _) = open(&path).unwrap();
    let sent = db.follow_up("f1").unwrap().unwrap();
    assert_eq!(sent.by, NotedBy::Steward);
    let to = sent.sent.unwrap();
    assert_eq!((to.to, to.run.as_str()), (DispatchTarget::Team, "r1"));
    let never = db.follow_up("f2").unwrap().unwrap();
    assert_eq!((never.by, never.sent), (NotedBy::Steward, None));
    let d = db.dispatch("d1").unwrap().unwrap();
    let Asked::Message(said) = &d.asked else { panic!("a message's: {:?}", d.asked) };
    assert_eq!((said.id.as_str(), said.via, said.words.as_str()), ("u1", crate::steward::store::Via::Wechat, "修白屏"));
    drop(db);
    let mut conn = Connection::open(&path).unwrap();
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
    let tx = conn.transaction().unwrap();
    let step = Step::Custom(steps::steward::follow_ups_go_to_chats);
    assert_eq!(apply(&tx, &step, None).unwrap(), 0, "a second run changes nothing");
}

/// Version 124: every follow-up there was the steward's, from no consolidation; one of a
/// consolidation's is kept once, and a second run changes nothing.
#[test]
fn follow_ups_keep_the_consolidation_they_came_from() {
    use crate::steward::store::wiki::{FollowUp, NotedBy, Standing};
    let path = temp_path("follow-up-consolidations");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 123);
    conn.execute_batch(
        "INSERT INTO steward_follow_ups (id, text, created_at, state, source) VALUES ('f1', '回复王总', 1, 'open', 'steward');",
    )
    .unwrap();
    drop(conn);
    let (db, _) = open(&path).unwrap();
    assert_eq!(db.follow_up("f1").unwrap().unwrap().by, NotedBy::Steward);
    let f = |id: &str| FollowUp {
        id: id.into(),
        text: id.into(),
        due: None,
        standing: Standing::Open,
        created_at: 1,
        by: NotedBy::Consolidation { consolidation: "r-c".into(), detail: "记忆".into() },
        team: None,
        page: None,
        sent: None,
    };
    assert!(db.add_follow_up(&f("f2")).unwrap());
    assert!(!db.add_follow_up(&f("f3")).unwrap(), "one a consolidation");
    assert_eq!(db.follow_up_of_consolidation("r-c").unwrap().unwrap().by, f("f2").by);
    drop(db);
    let mut conn = Connection::open(&path).unwrap();
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
    let tx = conn.transaction().unwrap();
    let step = Step::Custom(steps::steward::follow_ups_keep_their_consolidation);
    assert_eq!(apply(&tx, &step, None).unwrap(), 0, "a second run changes nothing");
}

/// Version 126: a team message is keyed by its run's event, so one message may tell of several;
/// the ones kept before stay one message each. Where the runs' events were read to starts at the
/// upgrade. A second run changes nothing.
#[test]
fn team_messages_are_keyed_by_their_event() {
    let path = temp_path("team-messages-by-event");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        "DROP TABLE steward_team_messages;
         DROP TABLE steward_team_watch;
         CREATE TABLE steward_team_messages (
             message TEXT PRIMARY KEY, run_id TEXT NOT NULL, seq INTEGER NOT NULL, kind TEXT NOT NULL,
             n INTEGER NOT NULL, key TEXT, UNIQUE (run_id, seq));
         INSERT INTO steward_team_messages (message, run_id, seq, kind, n, key)
           VALUES ('m1', 'r', 3, 'question', 1, 'q-1'), ('m2', 'r', 7, 'failed', 2, NULL);",
    )
    .unwrap();
    rewind(&conn, 125);
    drop(conn);
    let before = janus_base::util::now_ms();
    open(&path).unwrap();
    let mut conn = Connection::open(&path).unwrap();
    let rows: Vec<(String, String, i64, i64)> = conn
        .prepare("SELECT message, run_id, seq, n FROM steward_team_messages ORDER BY n")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(rows, [("m1".into(), "r".into(), 3, 1), ("m2".into(), "r".into(), 7, 2)]);
    // One message may now hold another event; the same event still cannot be kept twice.
    conn.execute(
        "INSERT INTO steward_team_messages (message, run_id, seq, kind, n) VALUES ('m2', 'r', 8, 'failed', 3)",
        [],
    )
    .unwrap();
    assert!(
        conn.execute(
            "INSERT INTO steward_team_messages (message, run_id, seq, kind, n) VALUES ('m3', 'r', 3, 'failed', 4)",
            []
        )
        .is_err()
    );
    let read_to: i64 = conn.query_row("SELECT read_to FROM steward_team_watch WHERE id = 1", [], |r| r.get(0)).unwrap();
    assert!(read_to >= before, "read from the upgrade on");
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
    let tx = conn.transaction().unwrap();
    let step = Step::Custom(steps::steward::team_messages_catch_up_as_one);
    assert_eq!(apply(&tx, &step, None).unwrap(), 0, "a second run changes nothing");
}
