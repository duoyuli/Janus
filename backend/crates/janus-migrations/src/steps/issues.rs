//! Data version 146: the list of a run's issues tells what is wrong from what whoever did the work says is
//! missing from it (`kind`: `fault`, `gap`).

use anyhow::Result;
use rusqlite::Transaction;

/// What an assignee said of its own work since its run's last delivery is a gap: a round under way goes on
/// by today's rules, which send none of these back unless a critique wants it closed. All else is a fault, and so is
/// what a run was delivered with, those among it too: the delivery reads as it did, and holds what it held.
pub fn issues_have_a_kind(tx: &Transaction) -> Result<usize> {
    let raised = tx.execute(
        "UPDATE events SET data = json_set(data, '$.kind', CASE
             WHEN json_extract(data, '$.critique') IS NULL AND actor NOT IN ('lead', 'janus')
                  AND seq > COALESCE((SELECT MAX(d.seq) FROM events d
                                      WHERE d.record_id = events.record_id AND d.type = 'run.delivered'), 0)
             THEN 'gap' ELSE 'fault' END)
         WHERE type = 'issue.raised' AND json_valid(data) AND json_extract(data, '$.kind') IS NULL",
        [],
    )?;
    let delivered = tx.execute(
        "UPDATE events SET data = json_set(data, '$.issues', json((
             SELECT json_group_array(json_set(i.value, '$.kind', 'fault')) FROM json_each(events.data, '$.issues') i)))
         WHERE type = 'run.delivered' AND json_valid(data) AND json_type(data, '$.issues') = 'array'
               AND EXISTS (SELECT 1 FROM json_each(events.data, '$.issues') i
                           WHERE json_extract(i.value, '$.kind') IS NULL)",
        [],
    )?;
    Ok(raised + delivered)
}
