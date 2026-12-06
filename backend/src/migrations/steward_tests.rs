//! Data upgrade tests of the steward's data from version 62 on (`steps::steward`).

use super::tests::temp_path;
use super::*;

/// The rows of `steward_items`, by id, with their keys.
fn keys(conn: &Connection) -> Vec<(String, String)> {
    conn.prepare("SELECT id, key FROM steward_items ORDER BY id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

#[test]
fn notifications_kept_by_row_take_their_key_once() {
    use std::os::unix::fs::MetadataExt;
    const SLACK: &str = "com.tinyspeck.slackmacgap";
    let path = temp_path("notices-by-row");
    drop(super::tests::open(&path).unwrap());
    // Notification Center's database: rows 1 (with an id) and 2 (without) of Slack, 3 of WeChat.
    let nc = path.parent().unwrap().join("usernoted-db");
    let n = Connection::open(&nc).unwrap();
    n.execute_batch(
        "CREATE TABLE app (app_id INTEGER PRIMARY KEY, identifier TEXT);
         CREATE TABLE record (rec_id INTEGER PRIMARY KEY, app_id INTEGER, uuid BLOB, data BLOB, delivered_date REAL);
         INSERT INTO app VALUES (1, 'com.tinyspeck.slackmacgap'), (2, 'com.tencent.xinWeChat');
         INSERT INTO record VALUES (1, 1, x'0c', x'', 100.0), (2, 1, NULL, x'', 200.0), (3, 2, x'0d', x'', 300.0),
           (4, 1, x'0e', x'', 400.0), (5, 1, x'0f', x'', 500.0);",
    )
    .unwrap();
    drop(n);
    let ino = std::fs::metadata(&nc).unwrap().ino();
    let ms = |s: f64| ((s + 978_307_200.0) * 1000.0) as i64;
    let mut conn = Connection::open(&path).unwrap();
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('steward_source', 'n', json_object('id', 'n',
           'kind', 'notifications', 'path', ?1), 0), ('steward_source', 'gone', json_object('id', 'gone',
           'kind', 'notifications', 'path', '/nowhere/db'), 0)",
        params![nc.to_string_lossy()],
    )
    .unwrap();
    let item = |id: &str, source: &str, key: &str, app: &str, at: i64| {
        conn.execute(
            "INSERT INTO steward_items (id, source, key, title, body, at, seen_at, link) VALUES (?1, ?2, ?3, ?4, '', ?5, 0, '')",
            params![id, source, key, format!("{app} · 消息"), at],
        )
        .unwrap();
    };
    item("i1", "n", "1", SLACK, ms(100.0));
    item("i2", "n", "2", SLACK, ms(200.0));
    // Row 3 is WeChat's, not Slack's: another notification, under a replaced database.
    item("i3", "n", "3", SLACK, ms(300.0));
    // Delivered at another time: another notification.
    item("i4", "n", "4", SLACK, ms(401.0));
    // Kept again since under the new key: the old one stays as it is.
    item("i5", "n", "5", SLACK, ms(500.0));
    item("i5-new", "n", "uuid:0f", SLACK, ms(500.0));
    // A database that cannot be opened leaves its items alone.
    item("i6", "gone", "1", SLACK, ms(100.0));
    // Keys from version 43 on are left alone.
    item("i7", "n", "uuid:0c0c", SLACK, ms(100.0));

    let tx = conn.transaction().unwrap();
    let step = Step::Custom(steps::steward::notices_kept_by_row_take_their_key);
    assert_eq!(apply(&tx, &step, None).unwrap(), 2);
    tx.commit().unwrap();
    let want: Vec<(String, String)> = [
        ("i1", "uuid:0c".to_string()),
        ("i2", format!("row:{ino}:2@{}", ms(200.0))),
        ("i3", "3".into()),
        ("i4", "4".into()),
        ("i5", "5".into()),
        ("i5-new", "uuid:0f".into()),
        ("i6", "1".into()),
        ("i7", "uuid:0c0c".into()),
    ]
    .into_iter()
    .map(|(a, b)| (a.to_string(), b))
    .collect();
    assert_eq!(keys(&conn), want);
    // Run again, nothing changes.
    let tx = conn.transaction().unwrap();
    assert_eq!(apply(&tx, &step, None).unwrap(), 0);
}
