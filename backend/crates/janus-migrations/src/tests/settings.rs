//! Upgrades of the settings of the app as a whole.

use super::*;
use rusqlite::OptionalExtension;

/// Version 131: phone access goes with its switch and the paired devices' files; the local token
/// beside them stays.
#[test]
fn phone_access_leaves_nothing_behind() {
    let path = temp_path("phone-access-gone");
    let home = home_of(&path).to_path_buf();
    drop(open_db(&path).unwrap());
    let mut conn = Connection::open(&path).unwrap();
    conn.execute(
        r#"INSERT INTO configs (kind, id, data, updated_at) VALUES ('phone_access', 'app', '{"enabled":true}', 0)"#,
        [],
    )
    .unwrap();
    let token = Layout::new(&home).local_token();
    let devices = token.with_file_name("devices");
    std::fs::create_dir_all(&devices).unwrap();
    std::fs::write(devices.join("d1.json"), "{}").unwrap();
    std::fs::write(&token, "t").unwrap();

    let step = Step::Home(steps::settings::phone_access_is_gone);
    for changed in [2, 0] {
        let tx = conn.transaction().unwrap();
        assert_eq!(apply(&tx, &step, &given(Some(&home))).unwrap(), changed);
        tx.commit().unwrap();
    }
    let left: i64 =
        conn.query_row("SELECT count(*) FROM configs WHERE kind = 'phone_access'", [], |r| r.get(0)).unwrap();
    assert_eq!((left, devices.exists(), token.exists()), (0, false, true));
}

/// Version 137: a GitHub source no longer updates itself by default. Data from before that never
/// set it keeps updating them, what was set stays, and a new database takes the new default.
#[test]
fn sources_keep_updating_themselves_where_it_was_never_set() {
    let stored = |conn: &Connection| -> Option<String> {
        conn.query_row("SELECT data FROM configs WHERE kind = 'library_settings'", [], |r| r.get(0)).optional().unwrap()
    };
    let path = temp_path("sources-auto-update");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    assert_eq!(stored(&conn), None, "a new database: off, the default");

    for (set, after) in [(None, r#"{"autoUpdate":true}"#), (Some(false), r#"{"autoUpdate":false}"#)] {
        conn.execute("DELETE FROM configs WHERE kind = 'library_settings'", []).unwrap();
        if let Some(on) = set {
            let data = json!({ "autoUpdate": on }).to_string();
            conn.execute(
                "INSERT INTO configs (kind, id, data, updated_at) VALUES ('library_settings', 'app', ?1, 0)",
                [data],
            )
            .unwrap();
        }
        rewind(&conn, 136);
        open_db(&path).unwrap();
        assert_eq!(stored(&conn).as_deref(), Some(after), "set to {set:?} before");
    }
}

/// Version 139: a stored list of hidden paths becomes what was added to the defaults and taken out
/// of them. The agents' own paths all come back, `~/.claude.json` among them; another default the
/// list lacks was taken out, unless something on the list covers it; a list that only lacked
/// agents' paths is the defaults again.
#[test]
fn hidden_paths_become_changes() {
    const OTHERS: &[&str] = &[
        ".codeium",
        ".config/github-copilot",
        ".copilot",
        ".cursor",
        ".kiro",
        ".qwen",
        ".windsurf",
        "Library/Application Support/Cursor",
        ".aws",
        ".azure",
        ".config/gcloud",
        ".gnupg",
        ".kube",
        ".password-store",
        "Library/Application Support/1Password",
        "Library/Application Support/Google/Chrome",
        "Library/Application Support/Firefox",
        "Library/Cookies",
        "Library/Mail",
        "Library/Messages",
    ];
    let but = |out: &[&str], more: &[&str]| -> Vec<String> {
        OTHERS.iter().filter(|p| !out.contains(p)).chain(more).map(|p| p.to_string()).collect()
    };
    let path = temp_path("hidden-paths");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    assert_eq!(hidden_changes(&conn), None, "a new database: the defaults");

    let changes = |added: &[&str], removed: &[&str]| Some(json!({ "added": added, "removed": removed }));
    for (what, paths, after) in [
        // As the list was on 2026-11-22, before OpenCode's data and Grok were on it.
        (
            "only a default taken out",
            but(&[".gnupg", ".kube"], &[".codex", ".claude"]),
            changes(&[], &[".gnupg", ".kube"]),
        ),
        // A real one: from before Grok and OpenCode's data were defaults, with Grok added by hand.
        (
            "a list from before two of the agents' own",
            but(
                &[
                    ".gnupg",
                    ".kube",
                    "Library/Application Support/Google/Chrome",
                    "Library/Cookies",
                    "Library/Mail",
                    "Library/Messages",
                ],
                &[
                    ".agents",
                    ".claude",
                    ".claude.json",
                    ".codex",
                    ".config/claude",
                    ".config/codex",
                    ".config/opencode",
                    ".gemini",
                    ".opencode",
                    ".pi",
                    "Library/Application Support/Claude",
                    ".claude-third",
                    ".grok",
                ],
            ),
            changes(
                &[".claude-third"],
                &[
                    ".gnupg",
                    ".kube",
                    "Library/Application Support/Google/Chrome",
                    "Library/Cookies",
                    "Library/Mail",
                    "Library/Messages",
                ],
            ),
        ),
        ("one added", but(&[], &[".codex", ".claude.json", "notes"]), changes(&["notes"], &[])),
        ("agents' own missing, seen or not", but(&[], &[".codex"]), None),
        (
            "the defaults of its day",
            but(&[], &[".agents", ".claude", ".claude.json", ".codex", ".gemini", ".pi"]),
            None,
        ),
        (
            "a folder over defaults",
            but(&["Library/Cookies", "Library/Mail", "Library/Messages"], &["Library/Mail/V10", "Library/Messages"]),
            changes(&["Library/Mail/V10"], &["Library/Cookies", "Library/Mail"]),
        ),
        (
            "a whole folder added",
            but(&[".config/gcloud", ".config/github-copilot"], &[".config"]),
            changes(&[".config"], &[]),
        ),
        ("Janus's own", but(&[], &[".janus", ".janus/data"]), None),
        ("nothing hidden", vec![], changes(&[], OTHERS)),
    ] {
        conn.execute("DELETE FROM configs WHERE kind = 'host_env'", []).unwrap();
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('host_env', 'hidden', ?1, 0)",
            [json!({ "paths": paths }).to_string()],
        )
        .unwrap();
        // The step alone: version 141 forgets most of what it says was taken out.
        for again in ["", ": a second run changes nothing"] {
            let tx = conn.unchecked_transaction().unwrap();
            steps::settings::hidden_paths_are_changes(&tx).unwrap();
            tx.commit().unwrap();
            assert_eq!(hidden_changes(&conn), after, "{what}{again}");
        }
    }
}

/// Version 141: of what a person took out of the default list, only what is still a default is
/// kept; what they added stays as it is; someone left with no change has no row. A list from before
/// version 139 ends up the same way.
#[test]
fn defaults_that_went_leave_the_hidden_changes() {
    let path = temp_path("eight-hidden-paths");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    let changes = |added: &[&str], removed: &[&str]| json!({ "added": added, "removed": removed });
    // Everything but the eight taken out by hand, as a list cut down to them in v2026.12.22.1-rc.8.
    let cut = [
        ".cache/opencode",
        ".claude.json.backup",
        ".config/claude",
        ".config/codex",
        ".config/grove",
        ".local/share/grove",
        ".local/share/opencode",
        ".local/state/opencode",
        ".opencode",
        "Library/Application Support/Claude",
        "Library/Caches/claude-cli-nodejs",
        ".cursor",
        ".aws",
        ".gnupg",
        ".kube",
        "Library/Messages",
    ];
    for (what, from, before, after) in [
        ("cut down to the eight", 140, changes(&[], &cut), None),
        ("cut down, one added", 140, changes(&[".claude-third"], &cut), Some(changes(&[".claude-third"], &[]))),
        ("only added", 140, changes(&["notes", ".ssh"], &[]), Some(changes(&["notes", ".ssh"], &[]))),
        (
            "a default of now taken out",
            140,
            changes(&["notes"], &[".aws", ".gemini", ".local/share/opencode"]),
            Some(changes(&["notes"], &[".gemini"])),
        ),
        ("a whole list", 138, json!({ "paths": [".aws", ".codex", "notes"] }), Some(changes(&["notes"], &[]))),
        ("a whole list of defaults only", 138, json!({ "paths": [".aws", ".codex"] }), None),
    ] {
        conn.execute("DELETE FROM configs WHERE kind = 'host_env'", []).unwrap();
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('host_env', 'hidden', ?1, 0)",
            [before.to_string()],
        )
        .unwrap();
        rewind(&conn, from);
        open_db(&path).unwrap();
        assert_eq!(hidden_changes(&conn), after, "{what}");
        rewind(&conn, 140);
        open_db(&path).unwrap();
        assert_eq!(hidden_changes(&conn), after, "{what}: a second run changes nothing");
    }
}

/// The stored changes to the hidden paths; none when there is no row.
fn hidden_changes(conn: &Connection) -> Option<Value> {
    let row = conn.query_row("SELECT data FROM configs WHERE kind = 'host_env'", [], |r| r.get::<_, String>(0));
    row.optional().unwrap().map(|t| serde_json::from_str(&t).unwrap())
}

/// Version 151: a project whose deletion was going on when Janus was updated goes on being deleted,
/// with nothing said of what it kept so far.
#[test]
fn a_deletion_going_on_takes_the_lists_of_what_it_deletes() {
    let path = temp_path("deletion-lists");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    let before = json!({ "id": "w", "name": "官网", "startedAt": 1 });
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('project_deletion', 'w', ?1, 0)",
        [before.to_string()],
    )
    .unwrap();
    rewind(&conn, 150);
    open_db(&path).unwrap();
    let read = |conn: &Connection| -> Value {
        let text: String =
            conn.query_row("SELECT data FROM configs WHERE kind = 'project_deletion'", [], |r| r.get(0)).unwrap();
        serde_json::from_str(&text).unwrap()
    };
    assert_eq!(read(&conn), json!({ "id": "w", "name": "官网", "startedAt": 1, "records": [], "said": [] }));
}

/// Version 159: whoever has an Agent or a project is not shown the first steps; a Janus nothing was
/// set up in is, and what the person chose since stays.
#[test]
fn whoever_has_started_is_not_shown_the_first_steps() {
    let path = temp_path("first-steps");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    let shown = || -> Option<Value> {
        let row = conn.query_row("SELECT data FROM configs WHERE kind = 'get_started'", [], |r| r.get::<_, String>(0));
        row.optional().unwrap().map(|t| serde_json::from_str(&t).unwrap())
    };
    let upgrade = || {
        crate::testkit::before_files(&conn);
        conn.pragma_update(None, "user_version", 158).unwrap();
        open_db(&path).unwrap();
    };
    upgrade();
    assert_eq!(shown(), None, "nothing set up yet");
    conn.execute("INSERT INTO configs (kind, id, data, updated_at) VALUES ('project', 'w', '{}', 0)", []).unwrap();
    upgrade();
    assert_eq!(shown(), Some(json!({ "shown": "closed" })));
    conn.execute("UPDATE configs SET data = '{\"shown\":\"kept\"}' WHERE kind = 'get_started'", []).unwrap();
    upgrade();
    assert_eq!(shown(), Some(json!({ "shown": "kept" })), "run again, it changes nothing");
}

/// Version 175: the projects keep the order the sidebar had them in, the newest first; one whose data
/// does not read has its place too. Without a project, and in a new database, nothing is kept.
#[test]
fn projects_keep_the_order_they_showed_in() {
    let stored = |conn: &Connection| -> Option<String> {
        conn.query_row("SELECT data FROM configs WHERE kind = 'project_order'", [], |r| r.get(0)).optional().unwrap()
    };
    let path = temp_path("project-order");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    assert_eq!(stored(&conn), None, "a new database");
    rewind(&conn, 174);
    open_db(&path).unwrap();
    assert_eq!(stored(&conn), None, "no project");

    // In the order they were made, which is neither that of their ids nor of their names.
    for (id, data) in [("w2", r#"{"id":"w2","name":"b"}"#), ("w3", "not json"), ("w1", r#"{"id":"w1","name":"a"}"#)] {
        conn.execute("INSERT INTO configs (kind, id, data, updated_at) VALUES ('project', ?1, ?2, 0)", [id, data])
            .unwrap();
    }
    rewind(&conn, 174);
    open_db(&path).unwrap();
    assert_eq!(stored(&conn).as_deref(), Some(r#"{"ids":["w1","w3","w2"]}"#));
}

/// Version 180: whether other devices may open the Artifact pages is no longer a setting. What was
/// kept goes, for those who turned it off too, and a new database keeps nothing of it.
#[test]
fn other_devices_are_no_longer_a_setting() {
    let path = temp_path("other-devices-gone");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    let kept = || -> i64 {
        conn.query_row("SELECT count(*) FROM configs WHERE kind = 'other_devices'", [], |r| r.get(0)).unwrap()
    };
    assert_eq!(kept(), 0, "a new database");
    for enabled in [false, true] {
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('other_devices', 'app', ?1, 0)",
            [json!({ "enabled": enabled }).to_string()],
        )
        .unwrap();
        rewind(&conn, 179);
        open_db(&path).unwrap();
        assert_eq!(kept(), 0, "it was {enabled}");
    }
}
