//! Upgrades of the steward's data up to version 61, read with today's code.

use super::*;
use janus_steward::store::StewardDb;
use janus_steward::store::channels::{ChannelKind, ChannelsDb};
use janus_steward::store::projects::StewardProjectsDb;
use janus_steward::store::wiki::WikiDb;

/// Version 37: the assistant's settings get a name, empty (Janus) for the ones saved before it.
#[test]
fn the_assistant_gets_a_name() {
    let path = temp_path("assistant-name");
    drop(open_db(&path).unwrap());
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
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let s = config(&conn, "steward", "app");
    assert_eq!((s["name"].as_str(), s["model"].as_str()), (Some(""), Some("m")));
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// Version 42: sessions sources read Janus's own chats and team runs too; other sources none.
#[test]
fn sessions_sources_read_janus_chats_and_teams() {
    let path = temp_path("janus-records");
    drop(open_db(&path).unwrap());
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
    open_db(&path).unwrap();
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
    drop(open_db(&path).unwrap());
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
    open_db(&path).unwrap();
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
    drop(open_db(&path).unwrap());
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
    let (db, _) = open_db(&path).unwrap();
    let via: Vec<janus_steward::store::Via> = db.messages(0).unwrap().into_iter().map(|m| m.via).collect();
    assert_eq!(via, [janus_steward::store::Via::App, janus_steward::store::Via::App]);
    assert!(db.channel_link(ChannelKind::Wechat).unwrap().is_none());
    drop(db);
    let conn = Connection::open(&path).unwrap();
    // What went back is in the outbox since version 67.
    for (table, n) in [("steward_channel_seen", 0), ("steward_outbox", 0)] {
        let got: i64 = conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0)).unwrap();
        assert_eq!(got, n, "{table}");
    }
}

/// Version 45: the assistant's settings got proactive judging and the quiet hours, and the judging
/// tables; version 75 takes them all out again, and settings from before either reach the latest
/// shape.
#[test]
fn settings_from_before_judging_reach_the_shape_after_it() {
    let path = temp_path("proactive");
    drop(open_db(&path).unwrap());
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
    open_db(&path).unwrap();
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
    drop(open_db(&path).unwrap());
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
    open_db(&path).unwrap();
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
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    before_steward(&conn);
    conn.execute_batch(
        "ALTER TABLE assistant_messages DROP COLUMN images;
         INSERT INTO assistant_messages (id, kind, text, at, via) VALUES ('u1', 'user', '你好', 100, 'weixin');",
    )
    .unwrap();
    rewind(&conn, 46);
    drop(conn);
    let (db, _) = open_db(&path).unwrap();
    let m = db.messages(0).unwrap();
    assert_eq!(
        (m[0].text.as_str(), m[0].via, m[0].images.len()),
        ("你好", janus_steward::store::Via::Channel(ChannelKind::Wechat), 0)
    );
}

/// Version 48: the assistant's settings say briefs do not go to WeChat until the person chooses
/// it, and what became of each brief in WeChat has its table, empty.
#[test]
fn briefs_do_not_go_to_wechat_until_chosen() {
    let path = temp_path("brief-weixin");
    drop(open_db(&path).unwrap());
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
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    assert_eq!(config(&conn, "steward", "app")["briefPush"], json!(false), "briefPush since version 178");
    // What became of the briefs in WeChat is in the outbox since version 67.
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM steward_outbox", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 0);
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// Version 52: the memory of 「关于我」 and its log rows are gone (the wiki starts empty); each
/// todo becomes a follow-up, with no team, page or run, and its log row says so.
#[test]
fn todos_become_follow_ups_and_the_memory_goes() {
    let path = temp_path("follow-ups");
    drop(open_db(&path).unwrap());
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
    let (db, _) = open_db(&path).unwrap();
    let f = db.follow_up("t1").unwrap().unwrap();
    assert_eq!((f.text.as_str(), f.due, f.created_at), ("回复王总", Some(500), 100));
    assert!(f.project.is_none() && f.page.is_none() && f.sent.is_none());
    let activity = db.activity(10).unwrap();
    assert_eq!(activity.len(), 1, "the memory's row is gone");
    assert_eq!(activity[0].by.as_deref(), Some("a1"));
    let noted = janus_steward::store::activity::FollowUpLog { follow_up: "t1".into(), text: "回复王总".into() };
    assert_eq!(activity[0].data, janus_steward::store::activity::ActivityData::FollowUp(noted));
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
    drop(open_db(&path).unwrap());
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
        params![serde_json::to_string(&janus_steward::Settings::default()).unwrap()],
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
    open_db(&path).unwrap();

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
    use janus_base::lang::Lang;
    use janus_steward::wiki::store::{Author, Store};
    let path = temp_path("wiki-folders");
    let home = home_of(&path).to_path_buf();
    drop(open_db(&path).unwrap());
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
    let step = Step::Home(janus_migrations::steps::steward::wiki_into_folders);
    assert_eq!(apply(&tx, &step, &given(Some(&home))).unwrap(), 4);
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
    assert_eq!(apply(&tx, &step, &given(Some(&home))).unwrap(), 0, "a second run changes nothing");
}

/// Version 56: a suggestion names its page by its path; one whose page is gone keeps the title.
/// Running it again changes nothing.
#[test]
fn suggestions_name_their_page_by_its_path() {
    use janus_base::lang::Lang;
    use janus_steward::wiki::store::{Author, Store};
    let path = temp_path("suggestion-paths");
    let home = home_of(&path).to_path_buf();
    drop(open_db(&path).unwrap());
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
    let step = Step::Home(janus_migrations::steps::steward::suggestions_name_pages_by_path);
    assert_eq!(apply(&tx, &step, &given(Some(&home))).unwrap(), 1);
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
    assert_eq!(apply(&tx, &step, &given(Some(&home))).unwrap(), 0, "a second run changes nothing");
}

/// Version 104: a follow-up has a state; `done_at` is `closed_at`. One open stays open, one with
/// the steward's grounds is closed by it, the rest were ticked off by the person.
#[test]
fn follow_ups_have_a_state() {
    let path = temp_path("follow-up-state");
    drop(open_db(&path).unwrap());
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
    let (db, _) = open_db(&path).unwrap();
    let state = |id: &str| {
        let f = db.follow_up(id).unwrap().unwrap();
        (f.state(), f.standing.closed_at())
    };
    use janus_steward::store::wiki::FollowUpState;
    assert_eq!(state("open"), (FollowUpState::Open, None));
    assert_eq!(state("done"), (FollowUpState::Done, Some(5)));
    assert_eq!(state("closed"), (FollowUpState::Closed, Some(6)));
}

/// Version 83: where reading each notifications source got to moves from `steward_notice_cursors`
/// to `steward_notification_cursors`, rows and all; a second run changes nothing.
#[test]
fn notice_cursors_become_notification_cursors() {
    let path = temp_path("notification-cursors");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        "ALTER TABLE steward_notification_cursors RENAME TO steward_notice_cursors;
         INSERT INTO steward_notice_cursors (source, delivered, rec_id, file, at) VALUES ('n', 812.5, 42, 7, 100);",
    )
    .unwrap();
    rewind(&conn, 82);
    drop(conn);
    open_db(&path).unwrap();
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
    let step = Step::Custom(janus_migrations::steps::steward::notification_cursors_are_named_so);
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 0, "a second run changes nothing");
}

/// Version 115: the steward's model thinks before it answers, high for a steward set up before.
#[test]
fn the_steward_thinks_high_unless_lowered() {
    let path = temp_path("steward-thinking");
    drop(open_db(&path).unwrap());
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
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    assert_eq!(config(&conn, "steward", "app")["thinking"], json!("high"));
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// Version 137: the steward always has the library and the shell, and always tells of the runs it
/// did not dispatch; a person who had turned any of them off, or never had the switches, is left
/// without them.
#[test]
fn the_steward_has_no_switches_for_what_it_always_does() {
    for (from, off) in [
        (136, json!({ "library": false, "shell": false, "otherRuns": false })),
        (99, json!({ "library": false })),
        (98, json!({})),
    ] {
        let path = temp_path(&format!("steward-no-switches-{from}"));
        drop(open_db(&path).unwrap());
        let conn = Connection::open(&path).unwrap();
        let mut s = json!({ "name": "", "api": "openai", "baseUrl": "", "model": "m", "consentedAt": 1, "briefAt": 510,
                            "briefWechat": false, "organizeMinutes": 30, "keyVersion": "", "me": [], "wikiRemote": null });
        let has = s.as_object_mut().unwrap();
        has.extend(off.as_object().unwrap().clone());
        let id = if from >= 114 { "app" } else { "steward" };
        if from >= 132 {
            let later = json!({ "thinking": "low", "revisitAt": 180, "aboutYou": false, "projects": [] });
            has.extend(later.as_object().unwrap().clone());
        } else {
            has.insert("teams".into(), json!({}));
        }
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('steward', ?1, ?2, 0)",
            params![id, s.to_string()],
        )
        .unwrap();
        rewind(&conn, from);
        drop(conn);
        open_db(&path).unwrap();
        let conn = Connection::open(&path).unwrap();
        let after = config(&conn, "steward", "app");
        assert!(["library", "shell", "otherRuns"].iter().all(|k| after.get(k).is_none()), "from {from}: {after}");
        assert_eq!(after["aboutYou"], json!(from < 132), "the other switches stay as they were: {after}");
        assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
    }
}

/// Version 138: the steward may start work in every project, whether it was turned on or off there
/// or nothing was ever said of it, and no project's work goes without the person's go.
#[test]
fn every_project_is_open_to_the_steward_and_waits_for_the_person() {
    for (case, fields, projects) in
        [("on", 2, Some(json!(["p1", "p2"]))), ("off", 2, Some(json!([]))), ("none", 1, None)]
    {
        let path = temp_path(&format!("steward-every-project-{case}"));
        drop(open_db(&path).unwrap());
        let conn = Connection::open(&path).unwrap();
        let mut s = json!({ "name": "", "api": "openai", "baseUrl": "", "model": "m", "consentedAt": 1, "briefAt": 510,
                            "briefWechat": false, "organizeMinutes": 30, "keyVersion": "", "me": [], "wikiRemote": null,
                            "thinking": "low", "revisitAt": 180, "aboutYou": true });
        if let Some(on) = projects {
            s["projects"] = on;
        }
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('steward', 'app', ?1, 0)",
            [s.to_string()],
        )
        .unwrap();
        rewind(&conn, 137);
        drop(conn);
        let (_, report) = open_db(&path).unwrap();
        // 157 and 166: what the person was told of sessions and of chats is on record too. 174: whether the
        // brief is written is apart from its time. 178: the brief goes to a channel, WeChat or another.
        // 182: and of files.
        assert_eq!(changed(&report), [(138, fields), (157, 1), (166, 1), (174, 1), (178, 1), (182, 1)], "{case}");
        let conn = Connection::open(&path).unwrap();
        let after = config(&conn, "steward", "app");
        assert!(after.get("projects").is_none(), "{case}: {after}");
        assert_eq!(after["autoDispatch"], json!([]), "{case}");
        assert_eq!(after["model"], "m");
        assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
    }
}

/// Version 105: what the steward handed off went to a team, and every chat was the person's: the
/// drafts and their activity rows say so, and read as before; a second run changes nothing.
#[test]
fn what_was_handed_off_went_to_teams() {
    let path = temp_path("handoffs");
    drop(open_db(&path).unwrap());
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
    let (db, _) = open_db(&path).unwrap();
    let d = db.dispatch_of_run("r1").unwrap().unwrap();
    assert_eq!(
        d.to,
        janus_steward::store::projects::DispatchTo {
            project: "ws".into(),
            who: janus_model::who::Who::Preset("ws".into())
        },
        "to the project the team became, a deleted one's preset keeping its id"
    );
    assert_eq!(d.chat_sends, 0);
    drop(db);
    let mut conn = Connection::open(&path).unwrap();
    let sent: String = conn.query_row("SELECT data FROM steward_activity WHERE id = 'a1'", [], |r| r.get(0)).unwrap();
    let log: janus_steward::store::activity::DispatchedLog = serde_json::from_str(&sent).unwrap();
    assert_eq!(log.to, janus_steward::store::activity::PassedTo::Team { project: "ws".into(), team: String::new() });
    let brief: String = conn.query_row("SELECT data FROM steward_activity WHERE id = 'a2'", [], |r| r.get(0)).unwrap();
    assert_eq!(brief, r#"{"id":"m1"}"#, "other rows are left as they were");
    let origin: i64 = conn
        .query_row("SELECT COUNT(*) FROM pragma_table_info('solos') WHERE name = 'origin'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(origin, 1);
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
    before_projects(&conn);
    let tx = conn.transaction().unwrap();
    let step = Step::Custom(janus_migrations::steps::steward::dispatches_go_to_chats);
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 0, "a second run changes nothing");
}

/// Version 112: each item says which of its source's places it came from, read once from its
/// key: a sessions source's Janus conversations and record directories (the longest that holds
/// it), the rest of its sources' whole.
#[test]
fn items_say_where_they_came_from() {
    let path = temp_path("item-places");
    drop(open_db(&path).unwrap());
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
    open_db(&path).unwrap();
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
    use janus_steward::connectors::{McpLogin, Transport, Way};
    let path = temp_path("connector-ways");
    drop(open_db(&path).unwrap());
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
    let (db, _) = open_db(&path).unwrap();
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
    let way = |id: &str| db.get::<janus_steward::Source>(id).unwrap().unwrap().connector().unwrap().way.clone();
    assert_eq!(way("c1"), Way::Mcp { transport: Transport::Http, login: McpLogin::Oauth, era: None });
    assert_eq!(
        way("c2"),
        Way::Mcp { transport: Transport::Http, login: McpLogin::Token { header: "X-Token".into() }, era: None }
    );
    assert_eq!(way("c3"), Way::Mail);
    assert_eq!(way("c4"), Way::Apple);
    assert_eq!(
        way("c5"),
        Way::Mcp { transport: Transport::Sse, login: McpLogin::Token { header: "Authorization".into() }, era: None }
    );
    assert_eq!(way("c6"), Way::Mcp { transport: Transport::Http, login: McpLogin::None, era: None });
    drop(conn);
    let mut conn = Connection::open(&path).unwrap();
    let tx = conn.transaction().unwrap();
    let step = Step::Custom(janus_migrations::steps::steward::connectors_keep_only_their_own_way);
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 0, "a second run changes nothing");
}

/// Version 114: the steward's settings move to the id every one-row setting has, and read back as
/// they were; a second run changes nothing.
#[test]
fn steward_settings_share_the_app_id() {
    let path = temp_path("steward-settings-app-id");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    let mut s = serde_json::to_value(janus_steward::Settings::default()).unwrap();
    s["name"] = json!("小管");
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('steward', 'app', ?1, 0)",
        params![s.to_string()],
    )
    .unwrap();
    rewind(&conn, 113);
    assert!(conn.query_row("SELECT 1 FROM configs WHERE kind = 'steward' AND id = 'steward'", [], |_| Ok(())).is_ok());
    drop(conn);

    let (db, report) = open_db(&path).unwrap();
    assert_eq!(changed(&report), [(114, 1), (123, 4), (124, 2), (132, 2), (137, 1), (138, 1), (178, 1)]);
    assert_eq!(db.app_setting::<janus_steward::Settings>().unwrap().name, "小管");
    let mut conn = Connection::open(&path).unwrap();
    assert_eq!(config(&conn, "steward", "app")["name"], "小管");
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
    let tx = conn.transaction().unwrap();
    let step = Step::Custom(janus_migrations::steps::settings::steward_settings_share_the_app_id);
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 0, "a second run changes nothing");
}

/// Version 121: each connected account is collected as often as its preset was until now, and an
/// app on this Mac stores none of its own; a second run changes nothing. Version 122: the nightly
/// revisit is at 03:00, as it was.
#[test]
fn accounts_and_the_revisit_keep_the_times_they_had() {
    use janus_steward::connectors::CollectEvery;
    let path = temp_path("steward-intervals");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    let mut s = serde_json::to_value(janus_steward::Settings::default()).unwrap();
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
    let (db, _) = open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let stored = |id: &str| config(&conn, "steward_source", id)["connector"].get("every").cloned();
    assert_eq!(
        ["c1", "c2", "c3", "c4", "c5"].map(stored),
        [Some(json!("5m")), Some(json!("5m")), Some(json!("15m")), Some(json!("15m")), None]
    );
    let every = |id: &str| db.get::<janus_steward::Source>(id).unwrap().unwrap().connector().unwrap().every;
    assert_eq!(every("c3"), CollectEvery::Minutes15);
    assert_eq!(every("c5"), CollectEvery::Minutes15, "Notes at its preset's");
    assert_eq!(config(&conn, "steward", "app")["revisitAt"], 180);
    assert_eq!(db.app_setting::<janus_steward::Settings>().unwrap().revisit_at.text(), "03:00");
    drop(conn);
    let mut conn = Connection::open(&path).unwrap();
    let tx = conn.transaction().unwrap();
    let step = Step::Custom(janus_migrations::steps::steward::accounts_pick_how_often);
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 0, "a second run changes nothing");
}

/// Version 123: every follow-up there was the steward's, one sent went to a team's goal run, and
/// every dispatch was for a message of the person's; they read as before, and a second run
/// changes nothing.
#[test]
fn follow_ups_there_were_the_stewards_and_went_to_teams() {
    use janus_steward::store::projects::{Asked, DispatchTarget};
    use janus_steward::store::wiki::NotedBy;
    let path = temp_path("follow-up-sources");
    drop(open_db(&path).unwrap());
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
    let (db, _) = open_db(&path).unwrap();
    let sent = db.follow_up("f1").unwrap().unwrap();
    assert_eq!(sent.by, NotedBy::Steward);
    let to = sent.sent.unwrap();
    assert_eq!((to.to, to.run.as_str()), (DispatchTarget::Team, "r1"));
    let never = db.follow_up("f2").unwrap().unwrap();
    assert_eq!((never.by, never.sent), (NotedBy::Steward, None));
    let d = db.dispatch("d1").unwrap().unwrap();
    let Asked::Message(said) = &d.asked else { panic!("a message's: {:?}", d.asked) };
    assert_eq!(
        (said.id.as_str(), said.via, said.words.as_str()),
        ("u1", janus_steward::store::Via::Channel(ChannelKind::Wechat), "修白屏")
    );
    drop(db);
    let mut conn = Connection::open(&path).unwrap();
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
    before_projects(&conn);
    let tx = conn.transaction().unwrap();
    let step = Step::Custom(janus_migrations::steps::steward::follow_ups_go_to_chats);
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 0, "a second run changes nothing");
}

/// Version 124: every follow-up there was the steward's, from no consolidation; one of a
/// consolidation's is kept once, and a second run changes nothing.
#[test]
fn follow_ups_keep_the_consolidation_they_came_from() {
    use janus_steward::store::wiki::{FollowUp, NotedBy, Standing};
    let path = temp_path("follow-up-consolidations");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 123);
    conn.execute_batch(
        "INSERT INTO steward_follow_ups (id, text, created_at, state, source) VALUES ('f1', '回复王总', 1, 'open', 'steward');",
    )
    .unwrap();
    drop(conn);
    let (db, _) = open_db(&path).unwrap();
    assert_eq!(db.follow_up("f1").unwrap().unwrap().by, NotedBy::Steward);
    let f = |id: &str| FollowUp {
        id: id.into(),
        text: id.into(),
        due: None,
        standing: Standing::Open,
        created_at: 1,
        by: NotedBy::Consolidation { consolidation: "r-c".into(), detail: "记忆".into() },
        project: None,
        page: None,
        sent: None,
    };
    assert!(db.add_follow_up(&f("f2")).unwrap());
    assert!(!db.add_follow_up(&f("f3")).unwrap(), "one a consolidation");
    assert_eq!(db.follow_up_of_consolidation("r-c").unwrap().unwrap().by, f("f2").by);
    drop(db);
    let mut conn = Connection::open(&path).unwrap();
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
    before_projects(&conn);
    let tx = conn.transaction().unwrap();
    let step = Step::Custom(janus_migrations::steps::steward::follow_ups_keep_their_consolidation);
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 0, "a second run changes nothing");
}

/// Version 126: a team message is keyed by its run's event, so one message may tell of several;
/// the ones kept before stay one message each. Where the runs' events were read to starts at the
/// upgrade. A second run changes nothing.
#[test]
fn team_messages_are_keyed_by_their_event() {
    let path = temp_path("team-messages-by-event");
    drop(open_db(&path).unwrap());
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
    open_db(&path).unwrap();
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
    let step = Step::Custom(janus_migrations::steps::steward::team_messages_catch_up_as_one);
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 0, "a second run changes nothing");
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
