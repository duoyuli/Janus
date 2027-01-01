//! The older part of a long turn's work stays out of a chat's view: every view is read whole at each change, and
//! with a row for each command a turn of thousands was megabytes of it, several times a second, while the page
//! draws its newest few dozen. A row says how many were left out; the client asks for more with the id it is
//! given (`Layout::from`).

use super::turns::{Gap, Row, older_id};
use std::collections::{HashMap, HashSet};

/// As much of a turn's work as is sent unasked: twice what the page draws of a conversation.
pub(super) const KEPT: usize = 120;
/// How many more each time.
pub(super) const MORE: usize = 60;

/// Leaves out of `rows` what is older in each turn than its newest `KEPT`, unless the client reads from a row
/// further up (`from`). What does not fold with its turn stays.
pub(super) fn leave_out(rows: &mut Vec<Row>, from: &[i64]) {
    let mut work: HashMap<i64, Vec<usize>> = HashMap::new();
    for (k, r) in rows.iter().enumerate() {
        if let Some(turn) = r.folds_with() {
            work.entry(turn).or_default().push(k);
        }
    }
    let mut gone: HashSet<usize> = HashSet::new();
    let mut older: HashMap<usize, Row> = HashMap::new();
    // Of the turns that are long, or may become so.
    let mut kept: HashMap<i64, i64> = HashMap::new();
    let going = |r: &Row| if let Row::Head { turn, running: true, .. } = r { Some(*turn) } else { None };
    let going: HashSet<i64> = rows.iter().filter_map(going).collect();
    for (&turn, all) in &work {
        let asked = all.iter().position(|&k| from.contains(&rows[k].id()));
        let first = all.len().saturating_sub(KEPT).min(asked.unwrap_or(usize::MAX));
        if all.len() > KEPT || going.contains(&turn) {
            kept.insert(turn, rows[all[first]].id());
        }
        if first > 0 {
            gone.extend(&all[..first]);
            let from = rows[all[first.saturating_sub(MORE)]].id();
            older.insert(
                all[first],
                Row::Older { id: older_id(turn), turn, count: first, from, fold: true, gap: Gap::Line },
            );
        }
    }
    for r in rows.iter_mut() {
        if let Row::Head { turn, kept: first, .. } = r {
            *first = kept.get(turn).copied();
        }
    }
    if gone.is_empty() {
        return;
    }
    let all = std::mem::take(rows);
    for (k, r) in all.into_iter().enumerate() {
        rows.extend(older.remove(&k));
        if !gone.contains(&k) {
            rows.push(r);
        }
    }
}
