//! Version 68: an agent's kind is its base runtime, so the record keeps `base` alone.

use super::*;
use crate::store::db::ConfigKind;

/// A connection saved with `kind` beside `base` loses `kind` and nothing else, reads as the
/// latest shape, and a second run changes nothing.
#[test]
fn a_connection_keeps_its_base_and_drops_its_kind() {
    let mut conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(BASELINE).unwrap();
    let old = serde_json::json!({ "id": "cc", "kind": "claude", "base": "claude", "name": "Claude", "auth": "apikey",
        "bin": "", "prompt": "", "env": {}, "status": "ok", "createdAt": 1 });
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('connection', 'cc', ?1, 0)",
        params![old.to_string()],
    )
    .unwrap();
    let drop_kind = &MIGRATIONS.iter().find(|m| m.version == 68).unwrap().steps[0];
    let tx = conn.transaction().unwrap();
    assert_eq!(apply(&tx, drop_kind, None).unwrap(), 1);
    assert_eq!(apply(&tx, drop_kind, None).unwrap(), 0, "a second run changes nothing");
    let data: String = tx.query_row("SELECT data FROM configs WHERE id = 'cc'", [], |r| r.get(0)).unwrap();
    let mut expected = old;
    expected.as_object_mut().unwrap().remove("kind");
    let now: Value = serde_json::from_str(&data).unwrap();
    assert_eq!(now, expected);
    // Data versions 90 and 92 name it and its fields as the screens do; then it reads as the latest
    // shape.
    for version in [90, 92] {
        let named = &MIGRATIONS.iter().find(|m| m.version == version).unwrap().steps[0];
        assert_eq!(apply(&tx, named, None).unwrap(), 1, "version {version}");
    }
    let data: String = tx.query_row("SELECT data FROM configs WHERE id = 'cc'", [], |r| r.get(0)).unwrap();
    assert!(crate::app::data_shape::check(ConfigKind::Agent, &serde_json::from_str(&data).unwrap()).is_empty());
}
