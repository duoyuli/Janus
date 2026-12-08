//! Upgrades of runs and Loops: worktrees, budgets, who a run is for, schedules, chats and notes.

use super::*;

/// Version 30: a Loop's own session no longer names its Loop in `runs.loop_id`; a run the Loop
/// dispatched still does.
#[test]
fn loop_id_names_only_the_loop_that_dispatched_a_run() {
    let path = temp_path("loop-id");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    for (id, kind) in [("r-session", "loop"), ("r-dispatched", "goal")] {
        conn.execute(
            "INSERT INTO runs (id, kind, goal, cwd, config, status, created_at, origin, loop_id)
             VALUES (?1, ?2, 'g', '/w', '{}', 'running', 0, 'loop', 'l1')",
            params![id, kind],
        )
        .unwrap();
    }
    rewind(&conn, 29);
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let loop_of = |id: &str| -> Option<String> {
        conn.query_row("SELECT loop_id FROM runs WHERE id = ?1", params![id], |r| r.get(0)).unwrap()
    };
    assert_eq!(loop_of("r-session"), None);
    assert_eq!(loop_of("r-dispatched").as_deref(), Some("l1"));
}

/// Runs in a worktree from before data version 10 record the branch accepting merges back into:
/// the one checked out now when it has the run's start in its history, otherwise none.
#[test]
fn worktree_runs_record_where_accepting_merges_back() {
    let path = old_database("source-branch");
    let repo = home_of(&path).join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let git = |args: &[&str]| crate::testkit::git(&repo, args);
    git(&["init", "-q", "-b", "main"]);
    git(&["commit", "-q", "--allow-empty", "-m", "one"]);
    let base = git(&["rev-parse", "HEAD"]);
    git(&["checkout", "-q", "--orphan", "other"]);
    git(&["commit", "-q", "--allow-empty", "-m", "unrelated"]);
    let other = git(&["rev-parse", "HEAD"]);
    git(&["checkout", "-q", "main"]);
    let conn = Connection::open(&path).unwrap();
    let run = |id: &str, base: &str, worktree: bool| {
        let mut c = json!({ "team": [], "git": true, "baseRef": base });
        if worktree {
            c["worktree"] = json!({ "repo": repo });
        }
        conn.execute(
            "INSERT INTO runs (id, goal, cwd, config, status, created_at) VALUES (?1, 'g', '/x', ?2, 'delivered', 0)",
            params![id, c.to_string()],
        )
        .unwrap();
    };
    run("on-main", &base, true);
    run("elsewhere", &other, true);
    run("in-place", &base, false);
    drop(conn);

    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let worktree = |id: &str| {
        let c: String = conn.query_row("SELECT config FROM runs WHERE id = ?1", [id], |r| r.get(0)).unwrap();
        serde_json::from_str::<Value>(&c).unwrap()["worktree"].clone()
    };
    assert_eq!(worktree("on-main")["branch"], json!("main"));
    assert_eq!(worktree("elsewhere"), json!({ "repo": repo, "branch": null }), "main lacks its start");
    assert_eq!(worktree("in-place"), Value::Null, "a run without a worktree is left alone");
}

/// Runs no longer have a time or cost ceiling: one that waited for more budget is interrupted (the
/// person continues it), and no snapshot keeps the ceiling it was created with.
#[test]
fn runs_lose_their_budget_ceilings() {
    let path = old_database("no-budgets");
    let conn = Connection::open(&path).unwrap();
    let run = |id: &str, status: &str, config: Value| {
        conn.execute(
            "INSERT INTO runs (id, goal, cwd, config, status, created_at) VALUES (?1, 'g', '/x', ?2, ?3, 0)",
            params![id, config.to_string(), status],
        )
        .unwrap();
    };
    run("waiting", "waiting_input", json!({ "team": [], "costLimitUsd": 2.5, "tokenLimit": 1000 }));
    conn.execute(
        "INSERT INTO events (run_id, seq, ts, type, actor, text) VALUES ('waiting', 1, 0, 'run.budget_exhausted', 'janus', '预算用完')",
        [],
    )
    .unwrap();
    run("done", "delivered", json!({ "team": [] }));
    drop(conn);

    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let row = |id: &str| {
        let (status, config): (String, String) = conn
            .query_row("SELECT status, config FROM runs WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap();
        (status, serde_json::from_str::<Value>(&config).unwrap())
    };
    let (status, config) = row("waiting");
    assert_eq!(status, "interrupted");
    // Its log says so too, so the run's own page shows it interrupted, with 「从中断处继续」.
    let (seq, kind): (i64, String) = conn
        .query_row("SELECT seq, type FROM events WHERE run_id = 'waiting' ORDER BY seq DESC LIMIT 1", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!((seq, kind.as_str()), (2, "run.interrupted"));
    assert_eq!(config, json!({ "team": [], "tokenLimit": 1000, "lang": "zh" }), "only the cost ceiling goes");
    assert_eq!(row("done"), ("delivered".to_string(), json!({ "team": [], "lang": "zh" })));
}

/// Runs made before Loops were the person's own; a Loop's dispatch key is unique in its workspace.
#[test]
fn runs_record_who_they_are_for() {
    let path = old_database("origin");
    let conn = Connection::open(&path).unwrap();
    conn.execute(
        "INSERT INTO runs (id, goal, cwd, config, status, created_at) VALUES ('old', 'g', '/x', '{\"workspace\":{\"id\":\"w\"}}', 'delivered', 0)",
        [],
    )
    .unwrap();
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let (origin, loop_id): (String, Option<String>) = conn
        .query_row("SELECT origin, loop_id FROM runs WHERE id = 'old'", [], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap();
    assert_eq!((origin.as_str(), loop_id), ("user", None));
    let dispatch = |id: &str, ws: &str| {
        conn.execute(
            "INSERT INTO runs (id, goal, cwd, config, status, created_at, origin, loop_id, dispatch_key)
             VALUES (?1, 'g', '/x', ?2, 'queued', 0, 'loop', 'l1', 'k1')",
            params![id, json!({ "workspace": { "id": ws } }).to_string()],
        )
    };
    dispatch("a", "w").unwrap();
    assert!(dispatch("b", "w").is_err(), "one run per key in a workspace");
    dispatch("c", "other").unwrap();
}

/// A Loop's rhythm becomes a schedule: an interval comes round on the clock, a self-paced Loop
/// every 30 minutes, a manual one never by itself.
#[test]
fn loop_rhythms_become_schedules() {
    let path = old_database("schedule");
    let conn = Connection::open(&path).unwrap();
    let rhythm = |id: &str, rhythm: Value| {
        let data = json!({ "id": id, "workspace": "w", "name": "", "prompt": "p", "rhythm": rhythm, "state": "active", "run": "r" });
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('loop', ?1, ?2, 0)",
            params![id, data.to_string()],
        )
        .unwrap();
    };
    rhythm("half", json!({ "kind": "interval", "minutes": 30 }));
    rhythm("hours", json!({ "kind": "interval", "minutes": 120 }));
    rhythm("day", json!({ "kind": "interval", "minutes": 1440 }));
    rhythm("self", json!({ "kind": "self_paced" }));
    rhythm("manual", json!({ "kind": "manual" }));
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    for (id, cron) in
        [("half", "*/30 * * * *"), ("hours", "0 */2 * * *"), ("day", "0 0 * * *"), ("self", "*/30 * * * *")]
    {
        let def = config(&conn, "loop", id);
        // Version 20 wrote the service's zone with it; version 38 drops it for Janus's.
        assert_eq!(def["schedule"], json!({ "cron": cron }), "{id}");
        assert!(def.get("rhythm").is_none());
        assert!(
            crate::data_shape::check(ConfigKind::Loop, &def).is_empty(),
            "{id}: {:?}",
            crate::data_shape::check(ConfigKind::Loop, &def)
        );
    }
    assert_eq!(config(&conn, "loop", "manual")["schedule"], Value::Null);
}

/// Version 50: every chat so far was with a digital employee, in a directory of its own; a goal
/// run gets nothing, and a chat that already says where it is keeps it.
#[test]
fn earlier_chats_were_with_an_employee_in_their_own_directory() {
    let path = temp_path("chat-place");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    before_steward(&conn);
    let project = json!({ "team": [], "chat": { "with": "agent", "dir": "project" } });
    for (id, kind, config) in
        [("c1", "chat", json!({ "team": [] })), ("c2", "chat", project.clone()), ("g1", "goal", json!({}))]
    {
        conn.execute(
            "INSERT INTO runs (id, kind, goal, cwd, config, status, created_at) VALUES (?1, ?2, '', '/tmp', ?3, 'interrupted', 0)",
            params![id, kind, config.to_string()],
        )
        .unwrap();
    }
    rewind(&conn, 49);
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let chat = |id: &str| -> Value {
        let c: String = conn.query_row("SELECT config FROM runs WHERE id = ?1", params![id], |r| r.get(0)).unwrap();
        serde_json::from_str::<Value>(&c).unwrap()["chat"].clone()
    };
    assert_eq!(chat("c1"), json!({ "with": "role", "dir": "own" }));
    assert_eq!(chat("c2"), project["chat"]);
    assert_eq!(chat("g1"), Value::Null);
}

/// Version 34: notes rest on no file and are not marked as written after outside content; their
/// earlier versions get a table of their own. Run again, it changes nothing.
#[test]
fn notes_keep_their_sources_and_versions() {
    let path = temp_path("note-history");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    conn.execute(
        "INSERT INTO memories (id, workspace, kind, title, hook, body, run_id, who, author, created_at, updated_at)
         VALUES ('m1', 'ws', 'fact', 't', 'h', 'b', NULL, 'lead', 'lead', 0, 0)",
        [],
    )
    .unwrap();
    rewind(&conn, 33);
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let (refs, external): (String, bool) = conn
        .query_row("SELECT refs, external FROM memories WHERE id = 'm1'", [], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap();
    assert_eq!((refs.as_str(), external), ("[]", false));
    let versions: i64 = conn.query_row("SELECT COUNT(*) FROM memory_revisions", [], |r| r.get(0)).unwrap();
    assert_eq!(versions, 0);
}

/// Version 76: a run's failure from before keeps the reason its text was written with, and an
/// error taken from that text when it kept none; one that already names a reason is left alone.
#[test]
fn run_failures_take_the_reason_their_text_says() {
    let path = temp_path("run-failure-reason");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    conn.execute(
        "INSERT INTO runs (id, kind, goal, cwd, config, status, created_at) VALUES ('r', 'chat', 'g', '/w', '{}', 'failed', 0)",
        [],
    )
    .unwrap();
    let failed = |seq: i64, text: &str, data: Option<&str>| {
        conn.execute(
            "INSERT INTO events (run_id, seq, ts, type, actor, text, data) VALUES ('r', ?1, 0, 'run.failed', 'janus', ?2, ?3)",
            params![seq, text, data],
        )
        .unwrap();
    };
    failed(1, "对话的会话结束了：进程退出。再发一条消息会重新打开会话", Some(r#"{"error":"进程退出"}"#));
    failed(2, "任务没能开始：没有空位", None);
    failed(3, "任务失败：模型出错", Some(r#"{"error":"模型出错"}"#));
    failed(4, "The run failed: x", Some(r#"{"error":"x","reason":"session_ended"}"#));
    rewind(&conn, 75);
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let data = |seq: i64| -> Value {
        let d: String = conn
            .query_row("SELECT data FROM events WHERE run_id = 'r' AND seq = ?1", params![seq], |r| r.get(0))
            .unwrap();
        serde_json::from_str(&d).unwrap()
    };
    assert_eq!(data(1), json!({ "error": "进程退出", "reason": "session_ended" }));
    assert_eq!(data(2), json!({ "error": "没有空位", "reason": "not_started" }));
    assert_eq!(data(3), json!({ "error": "模型出错", "reason": "failed" }));
    assert_eq!(data(4), json!({ "error": "x", "reason": "session_ended" }));
}
