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
    let stored = |conn: &Connection| -> Option<Value> {
        let row = conn.query_row("SELECT data FROM configs WHERE kind = 'host_env'", [], |r| r.get::<_, String>(0));
        row.optional().unwrap().map(|t| serde_json::from_str(&t).unwrap())
    };
    let but = |out: &[&str], more: &[&str]| -> Vec<String> {
        OTHERS.iter().filter(|p| !out.contains(p)).chain(more).map(|p| p.to_string()).collect()
    };
    let path = temp_path("hidden-paths");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    assert_eq!(stored(&conn), None, "a new database: the defaults");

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
        rewind(&conn, 138);
        open_db(&path).unwrap();
        assert_eq!(stored(&conn), after, "{what}");
        rewind(&conn, 138);
        open_db(&path).unwrap();
        assert_eq!(stored(&conn), after, "{what}: a second run changes nothing");
    }
}
