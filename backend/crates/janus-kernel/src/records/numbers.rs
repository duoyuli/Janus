//! What a question, an approval or a form is called where it is put to someone: `#4`
//! (`janus_model::session::number`). It has a number in the record it is of, and one in the chat that
//! hears it first (`FirstAsked`), each counted from 1 in that place. It is given as the event that asks
//! is written (`insert_event_in`), kept over restarts and never given again, also when the record that
//! asked is gone.

use anyhow::Result;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_store::Db;
use rusqlite::{Connection, OptionalExtension, params};

/// The request a number stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NumberedRequest {
    /// The record that asks.
    pub record_id: String,
    /// The request in that record's log.
    pub key: String,
}

pub trait NumbersDb {
    /// The number request `key` of record `record_id` has in `place` (the record itself, or the chat
    /// that heard it first); `None` where it was never put.
    fn number_of(&self, place: &str, record_id: &str, key: &str) -> Result<Option<i64>>;

    /// The request that is number `n` in `place`; `None` when there is no such number there.
    fn numbered(&self, place: &str, n: i64) -> Result<Option<NumberedRequest>>;

    /// Every number given in `place`, with the request it stands for.
    fn numbers_in(&self, place: &str) -> Result<Vec<(i64, NumberedRequest)>>;
}

impl NumbersDb for Db {
    fn number_of(&self, place: &str, record_id: &str, key: &str) -> Result<Option<i64>> {
        let sql = "SELECT n FROM request_numbers WHERE place = ?1 AND record_id = ?2 AND key = ?3";
        Ok(self.conn().query_row(sql, params![place, record_id, key], |r| r.get(0)).optional()?)
    }

    fn numbered(&self, place: &str, n: i64) -> Result<Option<NumberedRequest>> {
        let sql = "SELECT record_id, key FROM request_numbers WHERE place = ?1 AND n = ?2";
        let read = |r: &rusqlite::Row<'_>| Ok(NumberedRequest { record_id: r.get(0)?, key: r.get(1)? });
        Ok(self.conn().query_row(sql, params![place, n], read).optional()?)
    }

    fn numbers_in(&self, place: &str) -> Result<Vec<(i64, NumberedRequest)>> {
        let conn = self.conn();
        let mut st = conn.prepare("SELECT n, record_id, key FROM request_numbers WHERE place = ?1 ORDER BY n")?;
        let read = |r: &rusqlite::Row<'_>| Ok((r.get(0)?, NumberedRequest { record_id: r.get(1)?, key: r.get(2)? }));
        Ok(st.query_map(params![place], read)?.collect::<rusqlite::Result<_>>()?)
    }
}

/// Where the request `e` asks takes a number, and its key; nothing for an event that asks nothing.
pub(super) fn asked_in(e: &Event) -> Vec<(&str, &str)> {
    use EventKind as K;
    if !matches!(e.kind(), K::QuestionAsked | K::QuestionEscalated | K::ApprovalRequested | K::InputRequested) {
        return vec![];
    }
    let Some(d) = &e.data else { return vec![] };
    let Some(key) = d["key"].as_str().filter(|k| !k.is_empty()) else { return vec![] };
    let chat = d["firstAsked"]["chat"].as_str();
    std::iter::once(e.record_id.as_str()).chain(chat).map(|place| (place, key)).collect()
}

/// Give the request its number in `place`, unless it has one.
pub(super) fn give_number(conn: &Connection, place: &str, record_id: &str, key: &str) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO request_numbers (place, n, record_id, key)
         VALUES (?1, (SELECT COALESCE(MAX(n), 0) + 1 FROM request_numbers WHERE place = ?1), ?2, ?3)",
        params![place, record_id, key],
    )?;
    Ok(())
}

/// Forget the numbers of `place`, which is deleted. Those its own requests have elsewhere stay, so
/// none of them is given to another request.
pub(super) fn forget_place(conn: &Connection, place: &str) -> Result<()> {
    conn.execute("DELETE FROM request_numbers WHERE place = ?1", params![place])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::records::RecordsDb;
    use crate::testkit::{TestRecords, temp_db};
    use janus_model::record::{Actor, LogOwner, RecordKind, SoloKind};
    use serde_json::{Value, json};

    fn asks(db: &Db, record: &str, kind: EventKind, data: Value) {
        let e = janus_model::record::log::ev(kind, Actor::Lead, "asks").data(data);
        db.insert_event(&e.into_event(record, LogOwner::Run)).unwrap();
    }

    fn request(record: &str, key: &str) -> Option<NumberedRequest> {
        Some(NumberedRequest { record_id: record.into(), key: key.into() })
    }

    /// Each place counts its own, one request keeps its number however often it is put on record, and
    /// the numbers are there when the database is opened again.
    #[test]
    fn each_place_numbers_what_it_is_asked() {
        let (db, home) = temp_db("numbers");
        for id in ["r1", "r2"] {
            db.insert_record(id, RecordKind::Goal, "g", "/tmp", &json!({}), 0).unwrap();
        }
        db.insert_record("c1", RecordKind::Solo(SoloKind::Chat), "", "/tmp", &json!({}), 0).unwrap();
        let first = |key: &str| json!({ "key": key, "firstAsked": { "chat": "c1", "name": "项目主控" } });
        asks(&db, "r1", EventKind::QuestionAsked, json!({ "key": "T1#1" }));
        asks(&db, "r2", EventKind::ApprovalRequested, first("req-1"));
        asks(&db, "r1", EventKind::QuestionEscalated, first("T1#1"));
        asks(&db, "r1", EventKind::InputRequested, json!({ "key": "req-1" }));
        // What asks nothing takes no number.
        asks(&db, "r1", EventKind::ApprovalGranted, json!({ "key": "req-1" }));
        drop(db);
        let db = janus_store::testkit::db(&janus_base::layout::Layout::new(&home), |_, _| Vec::new());
        assert_eq!(db.numbered("r1", 1).unwrap(), request("r1", "T1#1"));
        assert_eq!(db.numbered("r1", 2).unwrap(), request("r1", "req-1"));
        assert_eq!(db.numbered("r2", 1).unwrap(), request("r2", "req-1"));
        assert_eq!(db.numbered("c1", 1).unwrap(), request("r2", "req-1"));
        assert_eq!(db.numbered("c1", 2).unwrap(), request("r1", "T1#1"));
        assert_eq!(db.number_of("c1", "r1", "T1#1").unwrap(), Some(2));
        let all: Vec<_> = db.numbers_in("c1").unwrap().into_iter().map(|(n, r)| (n, r.record_id)).collect();
        assert_eq!(all, [(1, "r2".to_string()), (2, "r1".to_string())]);
        // A number nobody has there, and a request that was never put there.
        assert_eq!(db.numbered("r1", 3).unwrap(), None);
        assert_eq!(db.numbered("elsewhere", 1).unwrap(), None);
        assert_eq!(db.number_of("c1", "r1", "req-1").unwrap(), None);
    }

    /// A record that is deleted takes its own numbers along; what it had asked a chat keeps the number
    /// there, so the chat's next question gets a new one.
    #[test]
    fn a_number_is_never_given_again() {
        let (db, _) = temp_db("numbers-kept");
        for id in ["r1", "r2"] {
            db.insert_record(id, RecordKind::Goal, "g", "/tmp", &json!({}), 0).unwrap();
        }
        let first = |key: &str| json!({ "key": key, "firstAsked": { "chat": "c1", "name": "项目主控" } });
        asks(&db, "r1", EventKind::QuestionEscalated, first("q1"));
        db.delete_record("r1", LogOwner::Run).unwrap();
        assert_eq!(db.numbered("r1", 1).unwrap(), None);
        asks(&db, "r2", EventKind::QuestionEscalated, first("q2"));
        assert_eq!(db.numbered("c1", 2).unwrap(), request("r2", "q2"));
    }
}
