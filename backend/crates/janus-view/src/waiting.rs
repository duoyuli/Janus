//! What the person may still do to a message of theirs that waits to go in, and when a reply was said: what the
//! clients put beside each.

use super::RunState;
use super::turns::Row;
use janus_base::lang::Lang;
use janus_base::text::Clock;
use janus_base::wire_enum;
use janus_model::record::Actor;
use janus_model::record::log::Event;
use janus_model::session::delivery::Delivery;
use janus_model::session::message::{MsgView, WaitingSaid};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};

wire_enum! {
    /// What the person does to a waiting message.
    pub enum WaitingAct {
        /// Send it into the running turn, or in its place (`sendNow`).
        SendNow = "sendNow",
        /// Take it back into the composer (`unsend`, then its words and images).
        Edit = "edit",
        /// Drop it (`unsend`).
        Delete = "delete",
    }
}

/// A button beside a waiting message.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct WaitingButton {
    pub act: WaitingAct,
    pub label: &'static str,
    pub help: &'static str,
}

/// Whether `m` is the person's own and still waits: for its turn to end, or for the next session. One on its way
/// in already (being steered in, or what the turn stops for) is not theirs to change any more.
fn waits(m: &MsgView) -> bool {
    m.by == Actor::User
        && !m.of_steward
        && m.delivered_seq.is_none()
        && m.retracted.is_none()
        && matches!(m.delivery, Delivery::Queued | Delivery::Next)
}

/// The conversation a message waits in, as it is now.
#[derive(Clone, Copy)]
pub(super) struct Place {
    /// Its session is open: there is a turn to send it into.
    pub open: bool,
    /// Its composer takes a message: there is where to change it.
    pub writes: bool,
}

/// The buttons beside message `m`; none at a replayed position (no `place`), where nothing can be done.
pub(super) fn buttons(m: &MsgView, place: Option<Place>, l: Lang) -> Vec<WaitingButton> {
    let Some(Place { open, writes }) = place.filter(|_| waits(m)) else { return vec![] };
    let mut out = vec![];
    if open && m.delivery == Delivery::Queued {
        out.push(WaitingButton {
            act: WaitingAct::SendNow,
            label: l.pick("立即发送", "Send now"),
            help: l.pick(
                "插进这一轮；插不进去就打断它，马上发送",
                "Steers it into this turn, or interrupts the turn to send it",
            ),
        });
    }
    // What was left on a page is worded for the agent: it is changed on the page.
    if writes && !m.of_page {
        out.push(WaitingButton {
            act: WaitingAct::Edit,
            label: l.pick("编辑", "Edit"),
            help: l.pick("放回输入框里改，改好再发", "Puts it back in the message box to change and send again"),
        });
    }
    out.push(WaitingButton {
        act: WaitingAct::Delete,
        label: l.pick("删除", "Delete"),
        help: l.pick("不发了", "Never sends it"),
    });
    out
}

/// The person's message `id` in a conversation (`in_session`), while it waits.
pub(super) fn said(st: &RunState, id: &str, subtask: Option<&str>, member: Option<&str>) -> Option<WaitingSaid> {
    let msg = st.msgs.iter().find(|m| m.id == id && waits(m) && super::aside::in_session(st, m, subtask, member))?;
    Some(WaitingSaid { msg: msg.clone(), first: first_said(st, msg) })
}

/// Whether `m` is the first thing the person said in the record that they did not take back: what titles a chat.
pub(super) fn first_said(st: &RunState, m: &MsgView) -> bool {
    st.msgs.iter().all(|x| x.by != Actor::User || x.seq >= m.seq || x.retracted.is_some())
}

/// When each reply that ended a turn was said, by its row's id; none yet for a turn still running.
pub(super) fn reply_times(rows: &[Row], events: &HashMap<i64, Event>, clock: &Clock, l: Lang) -> BTreeMap<i64, String> {
    let running: HashSet<i64> = rows
        .iter()
        .filter_map(|r| match r {
            Row::Head { turn, running: true, .. } => Some(*turn),
            _ => None,
        })
        .collect();
    rows.iter()
        .filter_map(|r| match r {
            Row::Text { id, events: said, reply: true, turn, .. } if !running.contains(turn) => {
                let e = events.get(said.last()?)?;
                Some((*id, clock.date_time(e.ts, l)))
            }
            _ => None,
        })
        .collect()
}
