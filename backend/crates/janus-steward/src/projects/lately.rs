//! What the brief is told of the person's work in Janus since the last one: which runs, chats and Loops
//! came to something, and what began to wait on the person.

use super::messages::turn_ended;
use super::overview::loop_line;
use super::*;
use janus_model::inbox::InboxKind;
use janus_model::record::SoloKind;
use janus_model::record::events::EventKind;
use std::collections::HashMap;

/// The events that say a record came to something: a goal run's delivery or failure, a chat's turn over, a
/// Loop's wake over.
const RESULTS: &[EventKind] = &[
    EventKind::RunDelivered,
    EventKind::RunFailed,
    EventKind::MemberStatus,
    EventKind::LoopSlept,
    EventKind::LoopFailed,
];

impl Steward {
    /// The goal runs, chats and Loops that came to something from `since` on, a line each, the latest first.
    /// A Loop that only looked counts: whether what it said is a report or that there was nothing is not
    /// on record.
    pub(crate) fn came_to_since(&self, since: i64, l: Lang) -> Result<Vec<String>> {
        let mut seen: HashMap<String, Option<RecordRow>> = HashMap::new();
        let mut lines = vec![];
        for e in self.k.db.all_events_of_kinds_since(RESULTS, since)?.iter().rev() {
            if e.kind() == EventKind::MemberStatus && !turn_ended(e) {
                continue;
            }
            let row = match seen.get_mut(&e.record_id) {
                Some(row) => row,
                None => seen.entry(e.record_id.clone()).or_insert(self.k.db.record(&e.record_id)?),
            };
            let came = row.as_ref().is_some_and(|row| match row.kind {
                RecordKind::Goal => matches!(e.kind(), EventKind::RunDelivered | EventKind::RunFailed),
                RecordKind::Solo(SoloKind::Chat) => matches!(e.kind(), EventKind::MemberStatus | EventKind::RunFailed),
                RecordKind::Solo(SoloKind::Loop) => matches!(e.kind(), EventKind::LoopSlept | EventKind::LoopFailed),
                RecordKind::Solo(SoloKind::Consolidation) => false,
            });
            // Told once each: what comes after for the same record adds nothing.
            if let Some(row) = row.take_if(|_| came) {
                lines.push(match self.loop_called(&row.id)? {
                    Some(def) => loop_line(&def, l),
                    None => format!("- {}", self.record_line(&row, l)?),
                });
            }
        }
        Ok(lines)
    }

    /// What the inbox has that began to wait on the person from `since` on, a line each, but deliveries:
    /// `came_to_since` tells of those.
    pub(crate) fn waits_since(&self, since: i64, l: Lang) -> Result<Vec<String>> {
        let inbox = self.ports.records.inbox(l, now_ms())?;
        let new = inbox.pending.iter().filter(|e| e.ts >= since && !matches!(e.kind, InboxKind::Delivered { .. }));
        Ok(new.map(|e| format!("- {} · {} · {} · {}", e.run, e.run_title, e.label, e.title)).collect())
    }
}
