//! Upgrades of runs and Loops: worktrees, budgets, who a run is for, schedules, chats and notes.

use super::*;
use crate::store::db::ConfigKind;

/// Version 30: a Loop's own session no longer names its Loop in `runs.loop_id`; a run the Loop
/// dispatched still does.
#[test]
fn loop_id_names_only_the_loop_that_dispatched_a_run() {
    let path = temp_path("loop-id");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    for (id, kind) in [("r-session", "loop"), ("r-dispatched", "goal")] {
        super::before_solos(&conn);
        conn.execute(
            "INSERT INTO runs (id, kind, goal, workdir, snapshot, status, created_at, origin, loop_id)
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
    let session: i64 = conn.query_row("SELECT COUNT(*) FROM solos WHERE id = 'r-session'", [], |r| r.get(0)).unwrap();
    assert_eq!(session, 1, "a Loop's own session is a Solo, which names no Loop (version 97)");
    assert_eq!(loop_of("r-dispatched").as_deref(), Some("l1"));
}

/// Runs in a worktree from before data version 10 record the branch accepting merges back into:
/// the one checked out now when it has the run's start in its history, otherwise none.
#[test]
fn worktree_runs_record_where_accepting_merges_back() {
    let path = old_database("source-branch");
    let repo = home_of(&path).join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let git = |args: &[&str]| crate::base::testkit::git(&repo, args);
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
        let c: String = conn.query_row("SELECT snapshot FROM runs WHERE id = ?1", [id], |r| r.get(0)).unwrap();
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
            .query_row("SELECT status, snapshot FROM runs WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap();
        (status, serde_json::from_str::<Value>(&config).unwrap())
    };
    let (status, config) = row("waiting");
    assert_eq!(status, "interrupted");
    // Its log says so too, so the run's own page shows it interrupted, with 「从中断处继续」.
    let (seq, kind): (i64, String) = conn
        .query_row("SELECT seq, type FROM events WHERE record_id = 'waiting' ORDER BY seq DESC LIMIT 1", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!((seq, kind.as_str()), (2, "run.interrupted"));
    // Named `tokenReference` and `language` since version 95.
    assert_eq!(
        config,
        json!({ "members": [], "tokenReference": 1000, "language": "zh" }),
        "only the cost ceiling goes"
    );
    assert_eq!(row("done"), ("delivered".to_string(), json!({ "members": [], "language": "zh" })));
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
            "INSERT INTO runs (id, goal, workdir, snapshot, status, created_at, origin, loop_id, dispatch_key)
             VALUES (?1, 'g', '/x', ?2, 'queued', 0, 'loop', 'l1', 'k1')",
            params![id, json!({ "team": { "id": ws } }).to_string()],
        )
    };
    dispatch("a", "w").unwrap();
    assert!(dispatch("b", "w").is_err(), "one run per key in a team");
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
            crate::app::data_shape::check(ConfigKind::Loop, &def).is_empty(),
            "{id}: {:?}",
            crate::app::data_shape::check(ConfigKind::Loop, &def)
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
        super::before_solos(&conn);
        conn.execute(
            "INSERT INTO runs (id, kind, goal, workdir, snapshot, status, created_at) VALUES (?1, ?2, '', '/tmp', ?3, 'interrupted', 0)",
            params![id, kind, config.to_string()],
        )
        .unwrap();
    }
    rewind(&conn, 49);
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let chat = |id: &str| -> Value {
        let c: String = conn
            .query_row(
                "SELECT snapshot FROM runs WHERE id = ?1 UNION ALL SELECT snapshot FROM solos WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .unwrap();
        serde_json::from_str::<Value>(&c).unwrap()["chat"].clone()
    };
    assert_eq!(chat("c1"), json!({ "with": "employee", "dir": "own" }), "a role until version 86");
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
    rewind(&conn, 33);
    conn.execute(
        "INSERT INTO memories (id, workspace, kind, title, hook, body, run_id, who, author, created_at, updated_at)
         VALUES ('m1', 'ws', 'fact', 't', 'h', 'b', NULL, 'lead', 'lead', 0, 0)",
        [],
    )
    .unwrap();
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
    super::before_solos(&conn);
    conn.execute(
        "INSERT INTO runs (id, kind, goal, workdir, snapshot, status, created_at) VALUES ('r', 'chat', 'g', '/w', '{}', 'failed', 0)",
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
            .query_row("SELECT data FROM events WHERE record_id = 'r' AND seq = ?1", params![seq], |r| r.get(0))
            .unwrap();
        serde_json::from_str(&d).unwrap()
    };
    assert_eq!(data(1), json!({ "error": "进程退出", "reason": "session_ended" }));
    assert_eq!(data(2), json!({ "error": "没有空位", "reason": "not_started" }));
    assert_eq!(data(3), json!({ "error": "模型出错", "reason": "failed" }));
    assert_eq!(data(4), json!({ "error": "x", "reason": "session_ended" }));
}

/// Version 77: what attempts left is their outputs. The table, the events that announced each one
/// and each run's folder take the new name, and the paths recorded under the folder follow it; a
/// path of another run, or another folder of the run, is left alone.
#[test]
fn artifacts_of_attempts_become_outputs() {
    let path = temp_path("outputs");
    drop(open(&path).unwrap());
    let home = home_of(&path).to_path_buf();
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 76);
    let goal = home.join("data/runs/rg");
    let report = goal.join("artifacts/T1/T1-a1-report.md");
    std::fs::create_dir_all(report.parent().unwrap()).unwrap();
    std::fs::write(&report, "done").unwrap();
    let other = home.join("data/runs/rx/artifacts/T1/r.md").to_string_lossy().into_owned();
    let image = goal.join("attachments/1.png").to_string_lossy().into_owned();
    let report = report.to_string_lossy().into_owned();
    for (id, kind) in [("rg", "goal"), ("rc", "chat")] {
        conn.execute(
            "INSERT INTO runs (id, kind, goal, cwd, config, status, created_at) VALUES (?1, ?2, 'g', '/w', '{}', 'delivered', 0)",
            params![id, kind],
        )
        .unwrap();
    }
    conn.execute(
        "INSERT INTO artifacts (run_id, task, attempt, name, kind, path, sha256, bytes, created_at) VALUES ('rg', 'T1', 1, 'r', 'report', ?1, '', 0, 0)",
        params![report],
    )
    .unwrap();
    let event = |seq: i64, kind: &str, text: &str, data: Value| {
        conn.execute(
            "INSERT INTO events (run_id, seq, ts, type, actor, text, data) VALUES ('rg', ?1, 0, ?2, 'janus', ?3, ?4)",
            params![seq, kind, text, data.to_string()],
        )
        .unwrap();
    };
    event(1, "artifact.created", &format!("产物：{report}"), json!({ "path": report, "kind": "report" }));
    event(2, "user.message", "看看", json!({ "images": [image], "other": other }));
    drop(conn);

    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    // Version 95 moves a goal run's folder from `runs/` to `goals/`, and its paths along.
    let goals = |p: &str| p.replace("/data/runs/", "/data/goals/");
    let new_report = goals(&goal.join("outputs/T1/T1-a1-report.md").to_string_lossy());
    let one = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, String>(0)).unwrap();
    assert_eq!(one("SELECT path FROM outputs"), new_report);
    assert_eq!(one("SELECT type FROM events WHERE seq = 1"), "output.created");
    assert_eq!(one("SELECT text FROM events WHERE seq = 1"), format!("产物：{new_report}"), "what happened stays");
    let data: Value = serde_json::from_str(&one("SELECT data FROM events WHERE seq = 1")).unwrap();
    assert_eq!(data["path"], json!(new_report));
    let data: Value = serde_json::from_str(&one("SELECT data FROM events WHERE seq = 2")).unwrap();
    assert_eq!(data, json!({ "images": [goals(&image)], "other": goals(&other) }), "other folders and runs stay");
    assert_eq!(std::fs::read_to_string(&new_report).unwrap(), "done", "the folder moved");
    assert!(!goal.join("artifacts").exists());
    let tables: i64 = conn
        .query_row("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'artifacts'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(tables, 0);

    // Again: nothing left to rename or move.
    super::before_solos(&conn);
    before_run_records(&conn);
    before_subtasks(&conn);
    conn.pragma_update(None, "user_version", 76).unwrap();
    drop(conn);
    let (_, report) = open(&path).unwrap();
    assert_eq!(
        report.applied.iter().map(|a| (a.0, a.2)).collect::<Vec<_>>(),
        [
            (77, 0),
            (78, 0),
            (79, 0),
            (80, 0),
            (81, 0),
            (82, 0),
            (83, 0),
            (84, 0),
            (85, 0),
            (86, 0),
            (87, 0),
            (88, 0),
            (89, 0),
            (90, 0),
            // Set back to version 76, the columns are named as they were then (`task`, `cwd` and
            // `config`).
            (91, 4),
            (92, 0),
            (93, 0),
            (94, 0),
            (95, 2),
            (96, 0),
            (97, 1),
            (98, 4),
            (99, 0),
            (100, 0),
            (101, 0),
            (102, 0),
            (103, 0),
            (104, 0),
            (105, 1),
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
            (125, 0),
        ]
    );
    assert_eq!(std::fs::read_to_string(&new_report).unwrap(), "done");
}

/// Version 78: a collaborator's blocker from before reads as a note; its progress and notes stay.
#[test]
fn board_blockers_become_notes() {
    let path = temp_path("board-blockers");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    super::before_solos(&conn);
    conn.execute(
        "INSERT INTO runs (id, kind, goal, workdir, snapshot, status, created_at) VALUES ('r', 'goal', 'g', '/w', '{}', 'delivered', 0)",
        [],
    )
    .unwrap();
    for (seq, kind) in [(1, "blocker"), (2, "progress"), (3, "note")] {
        let data = json!({ "kind": kind, "text": "缺少测试账号" }).to_string();
        conn.execute(
            "INSERT INTO events (run_id, seq, ts, type, actor, subtask, text, data) VALUES ('r', ?1, 0, 'board.posted', 'm1', 'T1', 't', ?2)",
            params![seq, data],
        )
        .unwrap();
    }
    rewind(&conn, 77);
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let kind = |seq: i64| -> String {
        conn.query_row("SELECT json_extract(data, '$.kind') FROM events WHERE seq = ?1", params![seq], |r| r.get(0))
            .unwrap()
    };
    assert_eq!((kind(1), kind(2), kind(3)), ("note".into(), "progress".into(), "note".into()));
}

/// Version 79: a delivery's evidence written with its task in front gets the task in its field; a
/// piece without one stays as it was.
#[test]
fn delivery_evidence_names_its_task_apart() {
    let path = temp_path("delivery-evidence");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    super::before_solos(&conn);
    conn.execute(
        "INSERT INTO runs (id, kind, goal, workdir, snapshot, status, created_at) VALUES ('r', 'goal', 'g', '/w', '{}', 'delivered', 0)",
        [],
    )
    .unwrap();
    let data = json!({ "summary": "完成", "evidence": [
        { "text": "T1：cargo test 通过：12 个", "seq": 3 },
        { "text": "整体：没有子任务", "seq": 4 },
    ] })
    .to_string();
    conn.execute(
        "INSERT INTO events (run_id, seq, ts, type, actor, text, data) VALUES ('r', 1, 0, 'run.delivered', 'lead', 't', ?1)",
        params![data],
    )
    .unwrap();
    rewind(&conn, 78);
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let data: String = conn.query_row("SELECT data FROM events WHERE seq = 1", [], |r| r.get(0)).unwrap();
    let e = serde_json::from_str::<serde_json::Value>(&data).unwrap()["evidence"].clone();
    assert_eq!(e[0], json!({ "subtask": "T1", "text": "cargo test 通过：12 个", "seq": 3 }));
    assert_eq!(e[1], json!({ "text": "整体：没有子任务", "seq": 4 }));
}

/// Version 80: a finished verification that kept no verdict takes the one judged from its checks
/// against its criteria (as a rework revised them); a recorded verdict and other tasks stay.
#[test]
fn verifications_from_before_get_their_verdict() {
    let path = temp_path("verification-verdicts");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    super::before_solos(&conn);
    conn.execute(
        "INSERT INTO runs (id, kind, goal, workdir, snapshot, status, created_at) VALUES ('r', 'goal', 'g', '/w', '{}', 'delivered', 0)",
        [],
    )
    .unwrap();
    let tasks = json!({ "tasks": [
        { "id": "T1", "accept": ["a"] },
        { "id": "V1", "verifies": "T1", "accept": ["a"] },
        { "id": "V2", "verifies": "T1", "accept": ["a"] },
        { "id": "V3", "verifies": "T1", "accept": ["a"] },
    ] });
    let ok = json!([{ "criterion": "a", "passed": true }]);
    let events = [
        (1, "orchestration.accepted", None, tasks),
        (2, "task.succeeded", Some("T1"), json!({ "checks": [] })),
        (3, "task.succeeded", Some("V1"), json!({ "checks": ok })),
        (4, "task.succeeded", Some("V2"), json!({ "checks": [{ "criterion": "a", "passed": false }] })),
        // Reworked with a second criterion, then checked only against the first.
        (5, "task.reopened", Some("V3"), json!({ "accept": ["a", "b"] })),
        (6, "task.succeeded", Some("V3"), json!({ "checks": ok })),
        (7, "task.succeeded", Some("V1"), json!({ "checks": [], "verdict": "inconclusive" })),
    ];
    for (seq, kind, task, data) in events {
        conn.execute(
            "INSERT INTO events (run_id, seq, ts, type, actor, subtask, text, data) VALUES ('r', ?1, 0, ?2, 'janus', ?3, 't', ?4)",
            params![seq, kind, task, data.to_string()],
        )
        .unwrap();
    }
    rewind(&conn, 79);
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let verdict = |seq: i64| -> Option<String> {
        conn.query_row("SELECT json_extract(data, '$.verdict') FROM events WHERE seq = ?1", params![seq], |r| r.get(0))
            .unwrap()
    };
    assert_eq!(verdict(2), None, "not a verification");
    assert_eq!(verdict(3).as_deref(), Some("approved"));
    assert_eq!(verdict(4).as_deref(), Some("rejected"));
    assert_eq!(verdict(6).as_deref(), Some("rejected"), "fewer checks than the revised criteria");
    assert_eq!(verdict(7).as_deref(), Some("inconclusive"), "a recorded verdict stays");
}

/// Version 81: a run's snapshot keeps its members under `members`, as the code calls them; a
/// config that has them there already stays.
#[test]
fn a_snapshots_team_becomes_its_members() {
    let path = temp_path("snapshot-members");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    for (id, config) in [("old", r#"{"team":[{"id":"lead"}],"git":false}"#), ("new", r#"{"members":[{"id":"m"}]}"#)] {
        super::before_solos(&conn);
        conn.execute(
            "INSERT INTO runs (id, kind, goal, workdir, snapshot, status, created_at) VALUES (?1, 'goal', 'g', '/w', ?2, 'running', 0)",
            params![id, config],
        )
        .unwrap();
    }
    rewind(&conn, 80);
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let config = |id: &str| -> serde_json::Value {
        let c: String = conn.query_row("SELECT snapshot FROM runs WHERE id = ?1", [id], |r| r.get(0)).unwrap();
        serde_json::from_str(&c).unwrap()
    };
    // Version 120 then gives each member the version of its employee: none, from before.
    assert_eq!(config("old"), json!({ "members": [{ "id": "lead", "employeeVersion": null }], "git": false }));
    assert_eq!(config("new"), json!({ "members": [{ "id": "m", "employeeVersion": null }] }));
}

/// Version 84: a consolidation is a run of kind `consolidation`. Its kind, its `run.created`, the
/// inbox entries the person put off or ignored, its folders, its session's log and the paths it
/// recorded take the new name; another run's paths and entries stay, and it can run again.
#[test]
fn dreams_become_consolidations() {
    let path = temp_path("consolidations");
    drop(open(&path).unwrap());
    let home = home_of(&path).to_path_buf();
    let conn = Connection::open(&path).unwrap();
    let work = home.join("work/dreams/rd").to_string_lossy().into_owned();
    let log = home.join("logs/dreams/rd/dream.log");
    std::fs::create_dir_all(log.parent().unwrap()).unwrap();
    std::fs::write(&log, "stderr").unwrap();
    std::fs::create_dir_all(&work).unwrap();
    std::fs::create_dir_all(home.join("data/dreams/rd/bundle/lead")).unwrap();
    // A folder of the new name already there: the old one's entries join it.
    std::fs::create_dir_all(home.join("data/consolidations/rn")).unwrap();
    for (id, kind, cwd) in [("rd", "dream", work.as_str()), ("rg", "goal", "/w/dreams/rd")] {
        super::before_solos(&conn);
        conn.execute(
            "INSERT INTO runs (id, kind, goal, workdir, snapshot, status, created_at) VALUES (?1, ?2, 'g', ?3, '{}', 'delivered', 0)",
            params![id, kind, cwd],
        )
        .unwrap();
    }
    let created = json!({ "kind": "dream", "cwd": work, "git": false });
    for (run, data) in [("rd", &created), ("rg", &json!({ "kind": "goal", "cwd": "/w/dreams/rd" }))] {
        conn.execute(
            "INSERT INTO events (run_id, seq, ts, type, actor, text, data) VALUES (?1, 1, 0, 'run.created', 'janus', '开始', ?2)",
            params![run, data.to_string()],
        )
        .unwrap();
    }
    super::before_inbox_runs(&conn);
    for key in ["rd/dream", "rd2/dream_failed", "rg/delivered-1"] {
        conn.execute("INSERT INTO inbox_marks (key, snoozed_until, ignored) VALUES (?1, NULL, 1)", [key]).unwrap();
    }
    rewind(&conn, 83);
    drop(conn);

    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let one = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, String>(0)).unwrap();
    let new_work = home.join("work/consolidations/rd").to_string_lossy().into_owned();
    assert_eq!(one("SELECT kind FROM solos WHERE id = 'rd'"), "consolidation");
    assert_eq!(one("SELECT workdir FROM solos WHERE id = 'rd'"), new_work);
    assert_eq!(one("SELECT workdir FROM runs WHERE id = 'rg'"), "/w/dreams/rd", "another run's paths stay");
    let data = |run: &str| -> Value {
        serde_json::from_str(&one(&format!("SELECT data FROM events WHERE record_id = '{run}'"))).unwrap()
    };
    // Version 95 names the working directory `workdir`.
    assert_eq!(data("rd"), json!({ "kind": "consolidation", "workdir": new_work, "git": false }));
    assert_eq!(data("rg"), json!({ "kind": "goal", "workdir": "/w/dreams/rd" }));
    let keys: Vec<String> = conn
        .prepare("SELECT key FROM inbox_marks ORDER BY key")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .flatten()
        .collect();
    assert_eq!(keys, ["rd/consolidated", "rd2/consolidation_failed", "rg/delivered-1"]);
    for category in ["data", "work", "logs"] {
        assert!(!home.join(category).join("dreams").exists(), "{category}/dreams is gone");
    }
    assert!(home.join("data/consolidations/rd/bundle/lead").is_dir() && home.join("data/consolidations/rn").is_dir());
    assert!(Path::new(&new_work).is_dir());
    let new_log = home.join("logs/consolidations/rd/consolidation.log");
    assert_eq!(std::fs::read_to_string(&new_log).unwrap(), "stderr");

    // Again: nothing left to rename or move but the columns of `runs`, named as they were then.
    super::before_solos(&conn);
    before_run_records(&conn);
    conn.pragma_update(None, "user_version", 83).unwrap();
    drop(conn);
    let (_, report) = open(&path).unwrap();
    assert_eq!(
        report.applied.iter().map(|a| (a.0, a.2)).collect::<Vec<_>>(),
        [
            (84, 0),
            (85, 0),
            (86, 0),
            (87, 0),
            (88, 0),
            (89, 0),
            (90, 0),
            (91, 0),
            (92, 0),
            (93, 0),
            (94, 0),
            (95, 2),
            (96, 0),
            (97, 1),
            (98, 4),
            (99, 0),
            (100, 0),
            (101, 0),
            (102, 0),
            (103, 0),
            (104, 0),
            (105, 1),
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
            (125, 0),
        ]
    );
    assert_eq!(std::fs::read_to_string(&new_log).unwrap(), "stderr");
}

/// Version 87: the working directory an attempt ran in is its `workdir`, the column of
/// `attempts`; the Chinese lines `attempt.started` and a goal run's `run.created` wrote about it go,
/// the path and the worktree they repeat stay. The team a queued run names (`run.queued`) and an
/// event without such a line stay.
#[test]
fn working_directories_become_workdirs() {
    let path = temp_path("workdirs");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 86);
    conn.execute_batch(
        "INSERT INTO runs (id, kind, goal, cwd, config, status, created_at) VALUES ('r', 'goal', 'g', '/w', '{}', 'delivered', 0);
         INSERT INTO attempts (run_id, task, n, agent, runtime, workspace, status, started_at)
           VALUES ('r', 'T1', 1, 'm1', 'claude', '/w', 'succeeded', 0);",
    )
    .unwrap();
    let events = [
        ("run.queued", json!({ "goal": "g", "workspace": { "id": "w", "name": "W" } })),
        (
            "run.created",
            json!({ "goal": "g", "baseRef": "abc", "workspace": "Git 仓库 /code 的独立副本", "worktree": { "repo": "/code" } }),
        ),
        ("attempt.started", json!({ "session": "s", "workspace": "工作目录 /w", "path": "/w" })),
        ("attempt.started", json!({ "session": "s2", "path": "/w" })),
    ];
    for (seq, (kind, data)) in events.iter().enumerate() {
        conn.execute(
            "INSERT INTO events (run_id, seq, ts, type, actor, text, data) VALUES ('r', ?1, 0, ?2, 'janus', '', ?3)",
            params![seq as i64 + 1, kind, data.to_string()],
        )
        .unwrap();
    }
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let workdir: String = conn.query_row("SELECT workdir FROM attempts WHERE run_id = 'r'", [], |r| r.get(0)).unwrap();
    assert_eq!(workdir, "/w");
    let data = |seq: i64| -> serde_json::Value {
        let d: String =
            conn.query_row("SELECT data FROM events WHERE record_id = 'r' AND seq = ?1", [seq], |r| r.get(0)).unwrap();
        serde_json::from_str(&d).unwrap()
    };
    assert_eq!(
        data(1),
        json!({ "goal": "g", "team": { "id": "w", "name": "W" } }),
        "a queued run's team is version 88's"
    );
    assert_eq!(data(2), json!({ "goal": "g", "baseRef": "abc", "worktree": { "repo": "/code" } }));
    assert_eq!(data(3), json!({ "session": "s", "workdir": "/w" }), "version 92 names the working directory `workdir`");
    assert_eq!(data(4), json!({ "session": "s2", "workdir": "/w" }));
}

/// Version 89: a run's member is `member` where it was `agent`: the columns of the member an
/// attempt ran as and an event is for, a session's `agent.status`, the member of each task an
/// orchestration accepted, of a task assigned, of an approval or a form asked for, and the member a
/// handoff came from. A key already renamed and another event's `agent` (a chat's Agent) stay.
#[test]
fn agents_of_a_run_become_members() {
    let path = temp_path("members");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 88);
    conn.execute_batch(
        "INSERT INTO runs (id, kind, goal, cwd, config, status, created_at) VALUES ('r', 'goal', 'g', '/w', '{}', 'delivered', 0);
         INSERT INTO attempts (run_id, task, n, agent, runtime, workdir, status, started_at)
           VALUES ('r', 'T1', 1, 'm1', 'claude', '/w', 'succeeded', 0);",
    )
    .unwrap();
    let events = [
        ("agent.status", json!({ "phase": "thinking" })),
        (
            "orchestration.accepted",
            json!({ "tasks": [{ "id": "T1", "agent": "m1" }, { "id": "T2", "member": "m2" }, { "id": "T3" }] }),
        ),
        ("task.assigned", json!({ "agent": "m1" })),
        ("approval.requested", json!({ "key": "k1", "agent": "m1", "title": "rm" })),
        ("input.requested", json!({ "key": "k2", "agent": "lead", "mode": "form" })),
        ("context.handoff", json!({ "from": "T1", "fromAgent": "m1" })),
        ("task.assigned", json!({ "member": "m2" })),
        ("run.created", json!({ "kind": "chat", "agent": { "id": "cx", "name": "Codex" } })),
    ];
    for (seq, (kind, data)) in events.iter().enumerate() {
        conn.execute(
            "INSERT INTO events (run_id, seq, ts, type, actor, to_agent, text, data) VALUES ('r', ?1, 0, ?2, 'janus', 'm1', '', ?3)",
            params![seq as i64 + 1, kind, data.to_string()],
        )
        .unwrap();
    }
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let member: String = conn.query_row("SELECT member FROM attempts WHERE run_id = 'r'", [], |r| r.get(0)).unwrap();
    assert_eq!(member, "m1");
    let event = |seq: i64| -> (String, Option<String>, serde_json::Value) {
        let (kind, to, d): (String, Option<String>, String) = conn
            .query_row("SELECT type, to_member, data FROM events WHERE record_id = 'r' AND seq = ?1", [seq], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .unwrap();
        (kind, to, serde_json::from_str(&d).unwrap())
    };
    // Version 94 names the member's status `status`.
    assert_eq!(event(1), ("member.status".into(), Some("m1".into()), json!({ "status": "thinking" })));
    assert_eq!(
        event(2).2,
        json!({ "subtasks": [{ "id": "T1", "member": "m1" }, { "id": "T2", "member": "m2" }, { "id": "T3" }] })
    );
    assert_eq!(event(3).2, json!({ "member": "m1" }));
    assert_eq!(event(4).2, json!({ "key": "k1", "member": "m1", "title": "rm" }));
    assert_eq!(event(5).2, json!({ "key": "k2", "member": "lead", "mode": "form" }));
    assert_eq!(event(6).2, json!({ "from": "T1", "fromMember": "m1" }));
    assert_eq!(event(7).2, events[6].1, "already a member");
    assert_eq!(event(8).2, events[7].1, "a chat's Agent is not a member");
}

/// Version 91: a subtask is `subtask` where it was `task`: the columns of the subtask of an attempt,
/// an event, an output and a verification, the subtask events, the subtasks an orchestration
/// accepted, a subtask made ready and a resumed run restored, the subtask of a delivery's risks,
/// evidence, acceptance records and their verifications, and the board tools' arguments as their
/// calls recorded them. A key already renamed, another tool's `task` and a chat's stay.
#[test]
fn tasks_become_subtasks() {
    let path = temp_path("subtasks");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 90);
    conn.execute_batch(
        "INSERT INTO runs (id, kind, goal, cwd, config, status, created_at) VALUES ('r', 'goal', 'g', '/w', '{}', 'delivered', 0);
         INSERT INTO attempts (run_id, task, n, member, runtime, workdir, status, started_at)
           VALUES ('r', 'T1', 1, 'm1', 'claude', '/w', 'succeeded', 0);
         INSERT INTO outputs (run_id, task, attempt, name, kind, path, sha256, bytes, created_at)
           VALUES ('r', 'T1', 1, 'reply', 'reply', '/o', '', 0, 0);
         INSERT INTO verifications (run_id, task, attempt, attempt_id, status, details, created_at)
           VALUES ('r', 'T1', 1, 'a1', 'passed', '{}', 0);",
    )
    .unwrap();
    let orchestrate = json!({ "tool": "janus.orchestrate", "args": { "tasks": [{ "id": "T1", "assignee": "m1" }] } });
    let events = [
        ("orchestration.accepted", Some("T1"), json!({ "tasks": [{ "id": "T1", "member": "m1" }], "total": 1 })),
        ("task.ready", Some("T1"), json!({ "tasks": ["T1"] })),
        ("task.succeeded", Some("T1"), json!({ "verdict": "approved" })),
        ("run.recovered", None, json!({ "phase": "running", "tasks": [{ "id": "T1", "status": "succeeded" }] })),
        (
            "run.delivered",
            None,
            json!({
                "risks": [{ "task": "T1", "text": "r" }, { "text": "整体" }],
                "evidence": [{ "task": "T1", "text": "e", "seq": 3 }],
                "acceptance": [{ "task": "T1", "verifications": [{ "task": "V1", "passed": true }] }],
            }),
        ),
        ("tool.started", None, orchestrate.clone()),
        ("tool.completed", None, json!({ "tool": "janus.reply", "args": { "task": "T1", "text": "好" } })),
        ("tool.completed", None, json!({ "tool": "janus.cancel", "args": { "tasks": ["T1"] } })),
        ("tool.completed", Some("T1"), json!({ "tool": "janus.board", "args": { "task": "T2" } })),
        ("tool.completed", Some("T1"), json!({ "tool": "Task", "args": { "task": "外部工具" } })),
        ("tool.completed", None, json!({ "tool": "janus.amend", "args": { "subtask": "T1", "task": "x" } })),
        ("run.created", None, json!({ "kind": "chat", "task": "对话" })),
    ];
    for (seq, (kind, subtask, data)) in events.iter().enumerate() {
        conn.execute(
            "INSERT INTO events (run_id, seq, ts, type, actor, task, text, data) VALUES ('r', ?1, 0, ?2, 'lead', ?3, '', ?4)",
            params![seq as i64 + 1, kind, subtask, data.to_string()],
        )
        .unwrap();
    }
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    for table in ["attempts", "outputs", "verifications"] {
        let subtask: String =
            conn.query_row(&format!("SELECT subtask FROM {table} WHERE run_id = 'r'"), [], |r| r.get(0)).unwrap();
        assert_eq!(subtask, "T1", "{table}");
    }
    let event = |seq: i64| -> (String, Option<String>, serde_json::Value) {
        let (kind, subtask, d): (String, Option<String>, String) = conn
            .query_row("SELECT type, subtask, data FROM events WHERE record_id = 'r' AND seq = ?1", [seq], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .unwrap();
        (kind, subtask, serde_json::from_str(&d).unwrap())
    };
    assert_eq!(
        event(1),
        (
            "orchestration.accepted".into(),
            Some("T1".into()),
            json!({ "subtasks": [{ "id": "T1", "member": "m1" }], "total": 1 })
        )
    );
    assert_eq!(event(2), ("subtask.ready".into(), Some("T1".into()), json!({ "subtasks": ["T1"] })));
    assert_eq!(event(3), ("subtask.succeeded".into(), Some("T1".into()), json!({ "verdict": "approved" })));
    assert_eq!(
        event(4).2,
        json!({ "status": "running", "subtasks": [{ "id": "T1", "status": "succeeded" }] }),
        "version 94 names the run's status `status`"
    );
    assert_eq!(
        event(5).2,
        json!({
            "risks": [{ "subtask": "T1", "text": "r" }, { "text": "整体" }],
            "evidence": [{ "subtask": "T1", "text": "e", "seq": 3 }],
            "acceptance": [{ "subtask": "T1", "verifications": [{ "subtask": "V1", "passed": true }] }],
        })
    );
    assert_eq!(
        event(6).2,
        json!({ "tool": "janus.orchestrate", "args": { "subtasks": [{ "id": "T1", "member": "m1" }] } })
    );
    assert_eq!(event(7).2, json!({ "tool": "janus.reply", "args": { "subtask": "T1", "text": "好" } }));
    assert_eq!(event(8).2, json!({ "tool": "janus.cancel", "args": { "subtasks": ["T1"] } }));
    assert_eq!(event(9).2, json!({ "tool": "janus.board", "args": { "subtask": "T2" } }));
    assert_eq!(event(10).2, events[9].2, "another tool's arguments are its own");
    assert_eq!(event(11).2, events[10].2, "already a subtask");
    assert_eq!(event(12).2, events[11].2, "not about a subtask");
}

/// Version 94: a run's events, states and values are named as the screens name them: accepting a
/// run, what a member says, thinks and plans, taking a session over and handing it back (the
/// events and the commands recorded for them), a run starting, a session waiting for approval, a
/// delivery in the person's own folder, Janus's collaboration text, and what the lead wrote for
/// each subtask, where it was accepted, reopened, refused or passed to a tool; the key holding a
/// member's or a run's status is `status`. A value already renamed, another channel and another
/// tool's `instructions` stay.
#[test]
fn run_events_follow_the_screens() {
    let path = temp_path("events-follow-the-screens");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 93);
    conn.execute_batch(
        "INSERT INTO runs (id, kind, goal, cwd, config, status, created_at) VALUES ('r', 'goal', 'g', '/w', '{}', 'planning', 0);
         INSERT INTO runs (id, kind, goal, cwd, config, status, created_at) VALUES ('r2', 'goal', 'g', '/w', '{}', 'running', 0);
         INSERT INTO commands (run_id, command_id, result, created_at, state) VALUES ('r', 'c1', '{\"type\":\"takeover\"}', 0, 'done');
         INSERT INTO commands (run_id, command_id, result, created_at, state) VALUES ('r', 'c2', '{\"type\":\"release\"}', 0, 'done');
         INSERT INTO commands (run_id, command_id, result, created_at, state) VALUES ('r', 'c3', '{\"type\":\"accept\"}', 0, 'done');",
    )
    .unwrap();
    let orchestrate =
        |key: &str| json!({ "tool": "janus.orchestrate", "args": { "subtasks": [{ "id": "T1", key: "写" }] } });
    let events = [
        ("risk.accepted", json!({ "branch": "main" })),
        ("agent.message", json!({ "text": "好" })),
        ("agent.thought", json!({ "text": "想" })),
        ("agent.plan", json!({ "entries": [] })),
        ("control.taken", json!({})),
        ("control.released", json!({})),
        ("member.status", json!({ "phase": "waiting_approval" })),
        ("member.status", json!({ "phase": "thinking" })),
        ("run.recovered", json!({ "phase": "planning", "subtasks": [] })),
        ("run.delivered", json!({ "merge": { "state": "inPlace", "note": "n" } })),
        ("run.delivered", json!({ "merge": { "state": "merged" } })),
        ("session.prompt", json!({ "channel": "system", "via": "system" })),
        ("session.prompt", json!({ "channel": "instructions", "via": "system" })),
        (
            "orchestration.accepted",
            json!({ "subtasks": [{ "id": "T1", "desc": "写" }, { "id": "T2", "description": "定" }] }),
        ),
        ("subtask.reopened", json!({ "reason": "lead.retry", "instructions": "再写" })),
        (
            "orchestration.rejected",
            json!({ "errors": [], "submitted": { "subtasks": [{ "id": "T1", "instructions": "写" }] } }),
        ),
        ("tool.started", orchestrate("instructions")),
        ("tool.completed", json!({ "tool": "janus.retry", "args": { "subtask": "T1", "instructions": "再写" } })),
        ("tool.completed", json!({ "tool": "janus.amend", "args": { "subtask": "T1", "instructions": "x" } })),
        ("member.status", json!({ "status": "thinking", "phase": "x" })),
    ];
    for (seq, (kind, data)) in events.iter().enumerate() {
        conn.execute(
            "INSERT INTO events (run_id, seq, ts, type, actor, text, data) VALUES ('r', ?1, 0, ?2, 'lead', '', ?3)",
            params![seq as i64 + 1, kind, data.to_string()],
        )
        .unwrap();
    }
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let status =
        |id: &str| -> String { conn.query_row("SELECT status FROM runs WHERE id = ?1", [id], |r| r.get(0)).unwrap() };
    assert_eq!((status("r"), status("r2")), ("starting".into(), "running".into()));
    let command = |id: &str| -> serde_json::Value {
        let result: String =
            conn.query_row("SELECT result FROM commands WHERE command_id = ?1", [id], |r| r.get(0)).unwrap();
        serde_json::from_str(&result).unwrap()
    };
    assert_eq!(command("c1"), json!({ "type": "takeOver" }));
    assert_eq!(command("c2"), json!({ "type": "handBack" }));
    assert_eq!(command("c3"), json!({ "type": "accept" }), "another action");
    let event = |seq: i64| -> (String, serde_json::Value) {
        let (kind, d): (String, String) = conn
            .query_row("SELECT type, data FROM events WHERE record_id = 'r' AND seq = ?1", [seq], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        (kind, serde_json::from_str(&d).unwrap())
    };
    let kinds: Vec<String> = (1..=6).map(|seq| event(seq).0).collect();
    assert_eq!(
        kinds,
        [
            "run.accepted",
            "member.message",
            "member.thought",
            "member.plan",
            "session.taken_over",
            "session.handed_back"
        ]
    );
    assert_eq!(event(7).1, json!({ "status": "waiting_for_approval" }), "the value, then the key");
    assert_eq!(event(8).1, json!({ "status": "thinking" }), "another status");
    assert_eq!(event(9).1, json!({ "status": "starting", "subtasks": [] }));
    assert_eq!(event(10).1, json!({ "merge": { "state": "in_place", "note": "n" } }));
    assert_eq!(event(11).1, events[10].1, "another merge state");
    assert_eq!(event(12).1, json!({ "channel": "collaboration", "via": "system" }), "how it went in stays");
    assert_eq!(event(13).1, events[12].1, "another channel");
    assert_eq!(
        event(14).1,
        json!({ "subtasks": [{ "id": "T1", "description": "写" }, { "id": "T2", "description": "定" }] })
    );
    assert_eq!(event(15).1, json!({ "reason": "lead.retry", "description": "再写" }));
    assert_eq!(
        event(16).1,
        json!({ "errors": [], "submitted": { "subtasks": [{ "id": "T1", "description": "写" }] } })
    );
    assert_eq!(event(17).1, orchestrate("description"));
    assert_eq!(event(18).1, json!({ "tool": "janus.retry", "args": { "subtask": "T1", "description": "再写" } }));
    assert_eq!(event(19).1, events[18].1, "another tool's arguments are its own");
    assert_eq!(event(20).1, events[19].1, "a status already named so");
}

/// Version 97: chats, Loops' sessions and consolidations move to `solos` with their title, status
/// and snapshot; `runs` keeps the goals and no kind; every event says whose log it is in; a Loop
/// names its session's Solo; and a second run changes nothing.
#[test]
fn solos_leave_runs() {
    let path = temp_path("solos");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 96);
    for (id, kind, goal) in [("g1", "goal", "上线支付页"), ("c1", "chat", "看看日志"), ("l1", "loop", "早报")]
    {
        conn.execute(
            "INSERT INTO runs (id, kind, goal, workdir, snapshot, status, created_at) VALUES (?1, ?2, ?3, '/w', '{\"x\":1}', 'running', 5)",
            params![id, kind, goal],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO events (run_id, seq, ts, type, actor, text) VALUES (?1, 1, 0, 'run.created', 'user', '')",
            [id],
        )
        .unwrap();
        conn.execute("INSERT INTO commands (run_id, command_id, result, created_at) VALUES (?1, 'k', '{}', 0)", [id])
            .unwrap();
    }
    let l =
        json!({ "id": "l", "team": "w", "name": "", "prompt": "p", "schedule": null, "state": "active", "run": "l1" });
    conn.execute("INSERT INTO configs (kind, id, data, updated_at) VALUES ('loop', 'l', ?1, 0)", [l.to_string()])
        .unwrap();
    drop(conn);
    let (_, report) = open(&path).unwrap();
    assert_eq!(
        report.applied.iter().map(|a| (a.0, a.2)).collect::<Vec<_>>(),
        [
            (97, 3),
            (98, 4),
            (99, 0),
            (100, 0),
            (101, 0),
            (102, 0),
            (103, 2),
            (104, 0),
            (105, 1),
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
            (125, 0),
        ],
        "a Loop and two rows, then four columns"
    );
    let conn = Connection::open(&path).unwrap();

    let ids = |sql: &str| -> Vec<String> {
        conn.prepare(sql).unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
    };
    assert_eq!(ids("SELECT id FROM runs"), ["g1"]);
    assert_eq!(
        ids("SELECT id || ' ' || kind || ' ' || title || ' ' || status FROM solos ORDER BY id"),
        ["c1 chat 看看日志 running", "l1 loop 早报 running"]
    );
    assert_eq!(ids("SELECT snapshot FROM solos WHERE id = 'c1'"), ["{\"x\":1}"]);
    assert_eq!(
        ids("SELECT record_id || ' ' || owner FROM events ORDER BY record_id"),
        ["c1 solo", "g1 run", "l1 solo"]
    );
    assert_eq!(ids("SELECT record_id FROM commands ORDER BY record_id"), ["c1", "g1", "l1"]);
    let kind: i64 =
        conn.query_row("SELECT COUNT(*) FROM pragma_table_info('runs') WHERE name = 'kind'", [], |r| r.get(0)).unwrap();
    assert_eq!(kind, 0, "runs keeps no kind");
    assert_eq!(config(&conn, "loop", "l")["solo"], "l1");
    assert!(config(&conn, "loop", "l").get("run").is_none());

    // Again: nothing left to move.
    conn.pragma_update(None, "user_version", 96).unwrap();
    drop(conn);
    let (_, report) = open(&path).unwrap();
    assert_eq!(
        report.applied.iter().map(|a| (a.0, a.2)).collect::<Vec<_>>(),
        [
            (97, 0),
            (98, 0),
            (99, 0),
            (100, 0),
            (101, 0),
            (102, 0),
            (103, 0),
            (104, 0),
            (105, 0),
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
            (125, 0),
        ]
    );
}

/// Version 98: what a run's or a Solo's log, commands and memories hold stays, under `record_id`;
/// the columns that only ever name a goal run keep `run_id`.
#[test]
fn records_name_their_record() {
    let path = temp_path("record-ids");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 97);
    conn.execute_batch(
        "INSERT INTO events (run_id, seq, ts, type, actor, text, owner) VALUES ('c1', 1, 0, 'run.created', 'user', '', 'solo');
         INSERT INTO commands (run_id, command_id, result, created_at) VALUES ('c1', 'k', '{}', 0);
         INSERT INTO memories (id, team, kind, title, hook, body, run_id, who, author, created_at, updated_at)
           VALUES ('m1', 'w', 'fact', 't', 'h', 'b', 'k1', 'm', 'a', 0, 0);
         INSERT INTO memory_revisions (memory_id, team, kind, title, hook, body, refs, external, run_id, who, author,
                                       created_at, written_at, change, changed_at, reason)
           VALUES ('m1', 'w', 'fact', 't', 'h', 'b', '[]', 0, 'k1', 'm', 'a', 0, 0, 'rewritten', 0, '');",
    )
    .unwrap();
    drop(conn);
    let (_, report) = open(&path).unwrap();
    assert_eq!(
        report.applied.iter().map(|a| (a.0, a.2)).collect::<Vec<_>>(),
        [
            (98, 4),
            (99, 0),
            (100, 0),
            (101, 0),
            (102, 0),
            (103, 2),
            (104, 0),
            (105, 0),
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
            (125, 0),
        ]
    );
    let conn = Connection::open(&path).unwrap();
    let one = |sql: &str| -> String { conn.query_row(sql, [], |r| r.get(0)).unwrap() };
    assert_eq!(one("SELECT record_id || ' ' || owner FROM events"), "c1 solo");
    assert_eq!(one("SELECT record_id FROM commands"), "c1");
    assert_eq!(one("SELECT record_id FROM memories"), "k1");
    assert_eq!(one("SELECT record_id FROM memory_revisions"), "k1");
    let run_ids: i64 = conn
        .query_row("SELECT COUNT(*) FROM pragma_table_info('attempts') WHERE name = 'run_id'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(run_ids, 1, "attempts name their goal run as before");

    // Again: nothing left to rename.
    conn.pragma_update(None, "user_version", 97).unwrap();
    drop(conn);
    let (_, report) = open(&path).unwrap();
    assert_eq!(
        report.applied.iter().map(|a| (a.0, a.2)).collect::<Vec<_>>(),
        [
            (98, 0),
            (99, 0),
            (100, 0),
            (101, 0),
            (102, 0),
            (103, 0),
            (104, 0),
            (105, 0),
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
            (125, 0),
        ]
    );
}

/// Version 103: memories and their earlier versions say what they rest on; what is there was
/// never asked, so it is inferred.
#[test]
fn memories_say_what_they_rest_on() {
    let path = temp_path("memory-basis");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 102);
    conn.execute_batch(
        "INSERT INTO memories (id, team, kind, title, hook, body, who, author, created_at, updated_at)
           VALUES ('m1', 'w', 'fact', 't', 'h', 'b', 'm', 'a', 0, 0);
         INSERT INTO memory_revisions (memory_id, team, kind, title, hook, body, refs, external, who, author,
                                       created_at, written_at, change, changed_at, reason)
           VALUES ('m1', 'w', 'fact', 't', 'h', 'b', '[]', 0, 'm', 'a', 0, 0, 'rewritten', 0, '');",
    )
    .unwrap();
    drop(conn);
    let (_, report) = open(&path).unwrap();
    assert_eq!(
        report.applied.iter().map(|a| (a.0, a.2)).collect::<Vec<_>>(),
        [
            (103, 2),
            (104, 0),
            (105, 0),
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
            (125, 0),
        ]
    );
    let conn = Connection::open(&path).unwrap();
    let one = |sql: &str| -> String { conn.query_row(sql, [], |r| r.get(0)).unwrap() };
    assert_eq!(one("SELECT basis FROM memories"), "inferred");
    assert_eq!(one("SELECT basis FROM memory_revisions"), "inferred");

    // Again: the columns are there.
    conn.pragma_update(None, "user_version", 102).unwrap();
    drop(conn);
    let (_, report) = open(&path).unwrap();
    assert_eq!(
        report.applied.iter().map(|a| (a.0, a.2)).collect::<Vec<_>>(),
        [
            (103, 0),
            (104, 0),
            (105, 0),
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
            (125, 0),
        ]
    );
}

/// Version 107: an inbox mark is put off or ignored, and names its run. One that was both is
/// ignored, one that was neither is gone, and each takes the run its key starts with.
#[test]
fn inbox_marks_name_their_run() {
    let path = temp_path("inbox-marks-run");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    super::before_inbox_runs(&conn);
    for (key, until, ignored) in
        [("r1/q-1", Some(5), 0), ("r1/interrupted", None, 1), ("r2/delivered-1", Some(7), 1), ("r3/failed", None, 0)]
    {
        conn.execute(
            "INSERT INTO inbox_marks (key, snoozed_until, ignored) VALUES (?1, ?2, ?3)",
            params![key, until, ignored],
        )
        .unwrap();
    }
    rewind(&conn, 106);
    drop(conn);

    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let rows: Vec<(String, String, String, Option<i64>)> = conn
        .prepare("SELECT key, run, state, snoozed_until FROM inbox_marks ORDER BY key")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .unwrap()
        .flatten()
        .collect();
    let row = |k: &str, run: &str, state: &str, until: Option<i64>| (k.into(), run.into(), state.into(), until);
    assert_eq!(
        rows,
        [
            row("r1/interrupted", "r1", "ignored", None),
            row("r1/q-1", "r1", "snoozed", Some(5)),
            row("r2/delivered-1", "r2", "ignored", None),
        ]
    );
}

/// Version 108: a source's failed update is kept apart from its failed check. A check error that
/// was an update's moves to `updateError`; any other stays, with no update error.
#[test]
fn sources_keep_update_errors_apart() {
    let path = temp_path("source-update-errors");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    for (id, error) in [("s1", "自动更新失败：git clone：无法连接"), ("s2", "git ls-remote：超时"), ("s3", "")]
    {
        let data = json!({ "id": id, "url": "u", "cloneUrl": "c", "repo": "o/n", "commit": "c", "fetchedAt": 1,
            "checkError": error, "offers": [] });
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('library_source', ?1, ?2, 0)",
            params![id, data.to_string()],
        )
        .unwrap();
    }
    rewind(&conn, 107);
    drop(conn);

    let (_, report) = open(&path).unwrap();
    assert_eq!(
        report.applied.iter().map(|a| (a.0, a.2)).collect::<Vec<_>>(),
        [
            (108, 3),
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
    let conn = Connection::open(&path).unwrap();
    let errors = |id: &str| {
        let v = config(&conn, "library_source", id);
        (v["checkError"].as_str().unwrap().to_string(), v["updateError"].as_str().unwrap().to_string())
    };
    assert_eq!(errors("s1"), ("".into(), "git clone：无法连接".into()));
    assert_eq!(errors("s2"), ("git ls-remote：超时".into(), "".into()));
    assert_eq!(errors("s3"), ("".into(), "".into()));
}

/// Version 110: a Loop and the steward may dispatch the same key to one team; the same origin
/// still may not.
#[test]
fn dispatch_keys_are_unique_by_origin() {
    let path = temp_path("dispatch-keys-by-origin");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 109);
    drop(conn);

    let (_, report) = open(&path).unwrap();
    assert_eq!(
        report.applied.iter().map(|a| a.0).collect::<Vec<_>>(),
        [110, 111, 112, 113, 114, 115, 116, 117, 118, 119, 120, 121, 122, 123, 124, 125]
    );
    let conn = Connection::open(&path).unwrap();
    let insert = |id: &str, origin: &str| {
        conn.execute(
            "INSERT INTO runs (id, goal, workdir, snapshot, status, created_at, origin, loop_id, dispatch_key)
             VALUES (?1, 'g', '/w', '{\"team\":{\"id\":\"t\"}}', 'queued', 0, ?2, 'l', 'steward:u1')",
            params![id, origin],
        )
    };
    insert("a", "loop").unwrap();
    insert("b", "steward").unwrap();
    assert!(insert("c", "steward").is_err(), "one key once for the steward");
}

/// Version 111: code mode and the library's settings move to the id every one-row setting has.
#[test]
fn app_settings_share_one_id() {
    let path = temp_path("app-settings-one-id");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    for (kind, data) in
        [("code_mode", json!({ "enabled": false })), ("library_settings", json!({ "autoUpdate": false }))]
    {
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES (?1, 'app', ?2, 0)",
            params![kind, data.to_string()],
        )
        .unwrap();
    }
    rewind(&conn, 110);
    drop(conn);

    let (_, report) = open(&path).unwrap();
    assert_eq!(
        report.applied.iter().map(|a| (a.0, a.2)).collect::<Vec<_>>(),
        [
            (111, 2),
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
    let conn = Connection::open(&path).unwrap();
    assert_eq!(config(&conn, "code_mode", "app")["enabled"], false);
    assert_eq!(config(&conn, "library_settings", "app")["autoUpdate"], false);
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// Version 118: each merge-back with a result says where the run's commits on the branch start:
/// where that merge-back started, the run's last result on the same branch or its start.
#[test]
fn merges_say_where_the_runs_commits_start() {
    let path = temp_path("merge-onto");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 117);
    conn.execute(
        "INSERT INTO runs (id, goal, workdir, snapshot, status, created_at) VALUES ('r', 'g', '/w', ?1, 'accepted', 0)",
        [json!({ "baseRef": "base" }).to_string()],
    )
    .unwrap();
    let merges = [
        ("run.merged", json!({ "repo": "/w", "branch": "main", "commit": "c1", "result": "c1" })),
        ("run.merged", json!({ "repo": "/w", "branch": "janus/r", "commit": "c2", "result": "c2" })),
        ("run.accepted", json!({ "repo": "/w", "branch": "main", "commit": "c3", "result": "c3" })),
        ("run.accepted", json!({})),
        ("run.merged", json!({ "repo": "/w", "branch": "main", "result": "c4", "onto": "kept" })),
    ];
    for (seq, (kind, data)) in merges.iter().enumerate() {
        conn.execute(
            "INSERT INTO events (record_id, seq, ts, type, actor, text, data, owner) VALUES ('r', ?1, 0, ?2, 'janus', '', ?3, 'run')",
            rusqlite::params![seq as i64 + 1, kind, data.to_string()],
        )
        .unwrap();
    }
    drop(conn);
    let (_, report) = open(&path).unwrap();
    assert_eq!(
        report.applied.iter().map(|a| (a.0, a.2)).collect::<Vec<_>>(),
        [(118, 3), (119, 0), (120, 0), (121, 0), (122, 0), (123, 4), (124, 2), (125, 0)]
    );
    let conn = Connection::open(&path).unwrap();
    let onto: Vec<Option<String>> = conn
        .prepare("SELECT json_extract(data, '$.onto') FROM events ORDER BY seq")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let want = [Some("base"), Some("base"), Some("c1"), None, Some("kept")];
    assert_eq!(onto, want.map(|o| o.map(str::to_owned)));
}

/// Version 119: the person's messages no longer say which of the lead's questions they withdrew;
/// the rest of each message, and other events, stay.
#[test]
fn messages_withdraw_no_questions() {
    let path = temp_path("messages-withdrew");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 118);
    conn.execute(
        "INSERT INTO runs (id, goal, workdir, snapshot, status, created_at) VALUES ('r', 'g', '/w', '{}', 'delivered', 0)",
        [],
    )
    .unwrap();
    let events = [
        ("user.message", json!({ "id": "m1", "text": "都按 A", "withdrew": ["Q1？"] })),
        ("user.message", json!({ "id": "m2", "text": "好" })),
        ("decision.withdrawn", json!({ "key": "q1", "reason": "replied", "withdrew": "kept" })),
    ];
    for (seq, (kind, data)) in events.iter().enumerate() {
        conn.execute(
            "INSERT INTO events (record_id, seq, ts, type, actor, text, data, owner) VALUES ('r', ?1, 0, ?2, 'user', '', ?3, 'run')",
            rusqlite::params![seq as i64 + 1, kind, data.to_string()],
        )
        .unwrap();
    }
    drop(conn);
    let (_, report) = open(&path).unwrap();
    assert_eq!(
        report.applied.iter().map(|a| (a.0, a.2)).collect::<Vec<_>>(),
        [(119, 0), (120, 0), (121, 0), (122, 0), (123, 4), (124, 2), (125, 0)]
    );
    let conn = Connection::open(&path).unwrap();
    let data: Vec<Value> = conn
        .prepare("SELECT data FROM events ORDER BY seq")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .map(|d| serde_json::from_str(&d.unwrap()).unwrap())
        .collect();
    assert_eq!(data[0], json!({ "id": "m1", "text": "都按 A" }));
    assert_eq!(data[1], json!({ "id": "m2", "text": "好" }));
    assert_eq!(data[2]["withdrew"], "kept");
}

/// Version 125: the line about files changed outside the working directory leaves `traceGaps`
/// for `traceNotes`, in a conclusion and in a delivery's acceptance records; real mismatches stay.
#[test]
fn trace_notes_leave_trace_gaps() {
    let path = temp_path("trace-notes");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 124);
    conn.execute(
        "INSERT INTO runs (id, goal, workdir, snapshot, status, created_at) VALUES ('r', 'g', '/w', '{}', 'delivered', 0)",
        [],
    )
    .unwrap();
    let outside = "改了工作目录之外的文件：/tmp/x.py（不会随交付合并）";
    let mismatch = "改了负责范围（src）以外的文件：README.md";
    let en = "Changed files outside the working directory: /tmp/y (not merged with the delivery)";
    let events = [
        ("subtask.succeeded", json!({ "summary": "s", "traceGaps": [mismatch, outside] })),
        ("subtask.succeeded", json!({ "summary": "s", "traceGaps": [en] })),
        ("subtask.succeeded", json!({ "summary": "s" })),
        (
            "run.delivered",
            json!({ "acceptance": [{ "subtask": "T1", "traceGaps": [outside] }, { "subtask": "T2", "traceGaps": [] }] }),
        ),
    ];
    for (seq, (kind, data)) in events.iter().enumerate() {
        conn.execute(
            "INSERT INTO events (record_id, seq, ts, type, actor, text, data, owner) VALUES ('r', ?1, 0, ?2, 'janus', '', ?3, 'run')",
            rusqlite::params![seq as i64 + 1, kind, data.to_string()],
        )
        .unwrap();
    }
    drop(conn);
    let (_, report) = open(&path).unwrap();
    assert_eq!(report.applied.iter().map(|a| (a.0, a.2)).collect::<Vec<_>>(), [(125, 3)]);
    let conn = Connection::open(&path).unwrap();
    let data: Vec<serde_json::Value> = conn
        .prepare("SELECT data FROM events ORDER BY seq")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .map(|d| serde_json::from_str(&d.unwrap()).unwrap())
        .collect();
    assert_eq!((&data[0]["traceGaps"], &data[0]["traceNotes"]), (&json!([mismatch]), &json!([outside])));
    assert_eq!((&data[1]["traceGaps"], &data[1]["traceNotes"]), (&json!([]), &json!([en])));
    assert!(data[2].get("traceNotes").is_none(), "{}", data[2]);
    let a = &data[3]["acceptance"];
    assert_eq!((&a[0]["traceGaps"], &a[0]["traceNotes"]), (&json!([]), &json!([outside])));
    assert_eq!(a[1]["traceNotes"], json!([]));
}
