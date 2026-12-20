//! The person takes back a message they sent to a session: through the open session, or on record
//! for a record the service does not hold.

use super::SessionTarget;
use crate::app::App;
use crate::engine::session::messages::{Taken, retracted_event};
use crate::engine::session::registry::Registry;
use crate::engine::session::{Holder, SendTo, Steer};
use crate::engine::view::{MsgView, Retraction};
use anyhow::{Result, anyhow, bail};
use janus_kernel::records::RecordsDb;
use janus_kernel::records::solos::SolosDb;
use janus_kernel::told::Happened;
use janus_model::record::Actor;

impl App {
    /// The person takes back their newest message to a session (`aside::retractable` says which,
    /// and the app sends its id). An open session handles it (`Steer::Retract`): queued, the
    /// message leaves the queue; the agent has it, its running turn stops. Without an open session
    /// a note left for it is taken back. A chat's title goes with its first message.
    // @project-doc docs/domains/20261031-run_lifecycle.md#retract
    pub(crate) fn retract<H: Holder + ?Sized>(&self, h: &H, id: &str, to: &SessionTarget) -> Result<()> {
        let (m, first) = self.check_retract(&h.hub().id, id, to)?;
        let recipient = m.to.clone();
        let left = {
            let mut st = h.hub().st.lock().unwrap();
            // A session closing to free its seat (`park`) is between turns: nothing to stop, and
            // it may close before it reads the command.
            let closing = st.main.parking() && to.send_to() == SendTo::LEAD;
            match st.session_for(to.send_to()).filter(|_| !closing) {
                Some(tx) => {
                    tx.send(Steer::Retract(id.to_string())).map_err(|_| anyhow!("这个会话已经结束"))?;
                    None
                }
                None => {
                    let notes = st.notes.get_mut(&recipient);
                    let before = notes.as_ref().map_or(0, |n| n.len());
                    let left = notes.map(|n| {
                        n.retain(|x| x.msg.id != id);
                        n.len()
                    });
                    Some(left.is_some_and(|n| n < before))
                }
            }
        };
        if let Some(unread) = left {
            self.retracted(h, &recipient, &to.subtask, 0, Taken { id, read: !unread, stopped: false });
        }
        if first {
            self.k.db.set_solo_title(&h.hub().id, "")?;
            self.k.tell(Happened::Relisted(&h.hub().id));
        }
        Ok(())
    }

    /// `retract` for a record the service does not hold (a chat whose session closed, a run
    /// delivered before a restart): on record only. A note it left waits in the log, and the
    /// holder leaves it out when it comes back; the agent had it otherwise. `held` is the live
    /// holders of the record's kind, in case one brought it back meanwhile.
    pub(crate) async fn retract_stored<H: Holder>(
        &self,
        held: &Registry<H>,
        record_id: &str,
        id: &str,
        to: &SessionTarget,
    ) -> Result<()> {
        let _turn = held.revival().await;
        // Brought back meanwhile: taken back as a live one.
        if let Some(h) = held.get(record_id) {
            return self.retract(&*h, id, to);
        }
        let (m, first) = self.check_retract(record_id, id, to)?;
        let read = m.delivered_seq.is_some() || m.delivery.reached_turn();
        self.record(record_id, retracted_event(&m.to, &m.to, &to.subtask, 0, Taken { id, read, stopped: false }))?;
        if first {
            self.k.db.set_solo_title(record_id, "")?;
            self.k.tell(Happened::Relisted(record_id));
        }
        Ok(())
    }

    /// The message `id` the person takes back from a session, when the rule lets them
    /// (`aside::retractable`), and whether it is the first thing they said in a run titled by it.
    fn check_retract(&self, record_id: &str, id: &str, to: &SessionTarget) -> Result<(MsgView, bool)> {
        let (subtask, member) = to.conversation();
        let found = self.with_fold(record_id, None, |f| {
            let m = crate::engine::view::retractable(&f.state, subtask, member).filter(|m| m.id == id).cloned();
            // What titles a chat is the first message the person did not take back.
            let first = m.as_ref().is_some_and(|m| {
                f.state.msgs.iter().all(|x| x.by != Actor::User || x.seq >= m.seq || x.retracted.is_some())
            });
            m.map(|m| (m, first))
        })?;
        let Some(Some((m, first))) = found else { bail!("只能撤回你在这个会话里最近发的一条消息") };
        let titled = self.k.db.record(record_id)?.is_some_and(|r| r.kind.titled_by_first_message());
        Ok((m, first && titled))
    }

    /// The message the person took back from session `to` after its agent read it, while it is
    /// still the newest they wrote there: its id and text, for their next message
    /// (`post_from_person`).
    pub(crate) fn read_and_taken_back(&self, record_id: &str, to: &SessionTarget) -> Result<Option<(String, String)>> {
        let (subtask, member) = to.conversation();
        let taken = self.with_fold(record_id, None, |f| {
            crate::engine::view::last_from_person(&f.state, subtask, member)
                .filter(|m| m.retracted == Some(Retraction::Read))
                .map(|m| (m.id.clone(), m.text.clone()))
        })?;
        Ok(taken.flatten())
    }
}
