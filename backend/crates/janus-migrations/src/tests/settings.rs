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
