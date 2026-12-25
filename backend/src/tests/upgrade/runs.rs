//! Upgrades of runs, Loops and the app's settings, read with today's code.

use super::*;
use crate::app::test_app_with;
use janus_runs::orchestrator::RETRY_AFTER;
use std::time::Duration;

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
    open_db(&path).unwrap();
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

/// Version 111: code mode and the library's settings move to the id every one-row setting has;
/// 137 takes code mode's row away, turned off or not.
#[test]
fn app_settings_share_one_id() {
    let path = temp_path("app-settings-one-id");
    drop(open_db(&path).unwrap());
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

    let (_, report) = open_db(&path).unwrap();
    assert_eq!(changed(&report), [(111, 2), (112, 2), (123, 4), (124, 2), (132, 2), (137, 1)]);
    let conn = Connection::open(&path).unwrap();
    let code_mode: i64 =
        conn.query_row("SELECT count(*) FROM configs WHERE kind = 'code_mode'", [], |r| r.get(0)).unwrap();
    assert_eq!(code_mode, 0, "it has no switch any more");
    assert_eq!(config(&conn, "library_settings", "app")["autoUpdate"], false);
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// The end-to-end tests run on shortened waits, so what they no longer sit through is held here:
/// the built-in waits, and that settings shorten only the ones they name.
#[test]
fn settings_shorten_only_the_waits_they_name() {
    assert_eq!(RETRY_AFTER, Duration::from_secs(30));
    assert_eq!(janus_agents::runtimes::FIRST_CHECK_AFTER, Duration::from_secs(45));
    assert_eq!(janus_steward::agent::work::TICK, Duration::from_secs(60));
    assert_eq!(janus_steward::agent::work::FOLD_AFTER, Duration::from_secs(30));
    assert_eq!(janus_session::config::STALL_AFTER, Duration::from_secs(600));

    let short = Duration::from_millis(250);
    let timers =
        janus_base::config::Timers { retry_after: Some(short), steward_tick: Some(short), ..Default::default() };
    let dir = janus_base::testkit::scratch::dir("shortened-waits");
    let app = test_app_with(&dir, |c| c.shorten(&timers));
    assert_eq!((app.runs.cfg.retry_after, app.steward.cfg.tick), (short, short));
    assert_eq!(app.agents.cfg.runtime_check_after, janus_agents::runtimes::FIRST_CHECK_AFTER);
    assert_eq!(app.steward.cfg.fold_after, janus_steward::agent::work::FOLD_AFTER);
    assert_eq!(app.sessions.cfg.stall_after, janus_session::config::STALL_AFTER);
}
