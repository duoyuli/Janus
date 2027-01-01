//! The person takes back a message they sent to a session: through the open session, or on record
//! for a record the service does not hold.

use super::SessionTarget;
use crate::Sessions;
use crate::messages::{Taken, retracted_event};
use crate::registry::Registry;
use crate::{Holder, SendTo, Steer};
use anyhow::{Result, anyhow, bail};
use janus_kernel::records::RecordsDb;
use janus_kernel::records::solos::SolosDb;
use janus_kernel::told::Happened;
use janus_model::record::events::EventKind;
use janus_model::session::message::MsgView;

impl Sessions {
    /// The person takes back their newest message to a session (`aside::retractable` says which,
    /// and the app sends its id). An open session handles it (`Steer::Retract`): queued, the
    /// message leaves the queue; the agent has it, its running turn stops. Without an open session
    /// a note left for it is taken back. A chat's title goes with its first message, unless the
    /// person gave it one.
    pub fn retract<H: Holder + ?Sized>(&self, h: &H, id: &str, to: &SessionTarget) -> Result<()> {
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
        if first && self.k.db.clear_solo_title_unless_renamed(&h.hub().id)? {
            self.k.tell(Happened::Relisted(&h.hub().id));
        }
        Ok(())
    }

    /// `retract` for a record the service does not hold (a chat whose session closed, a run
    /// delivered before a restart): on record only. A note it left waits in the log, and the
    /// holder leaves it out when it comes back; the agent had it otherwise. `held` is the live
    /// holders of the record's kind, in case one brought it back meanwhile.
    pub async fn retract_stored<H: Holder>(
        &self,
        held: &Registry<H>,
        record_id: &str,
        id: &str,
        to: &SessionTarget,
    ) -> Result<()> {
        let _turn = held.revival(record_id).await;
        // Brought back meanwhile: taken back as a live one.
        if let Some(h) = held.get(record_id) {
            return self.retract(&*h, id, to);
        }
        let (m, first) = self.check_retract(record_id, id, to)?;
        let read = m.delivered_seq.is_some() || m.delivery.reached_turn();
        self.record(record_id, retracted_event(&m.to, &m.to, &to.subtask, 0, Taken { id, read, stopped: false }))?;
        if first && self.k.db.clear_solo_title_unless_renamed(record_id)? {
            self.k.tell(Happened::Relisted(record_id));
        }
        Ok(())
    }

    /// The message `id` the person takes back from a session, when the rule lets them
    /// (`aside::retractable`, through the record view), and whether it is the first thing they said
    /// in a run titled by it: one the person gave a title of their own (`run.renamed`) is not.
    fn check_retract(&self, record_id: &str, id: &str, to: &SessionTarget) -> Result<(MsgView, bool)> {
        let (subtask, member) = to.conversation();
        let said = self.said.last_said(record_id, subtask, member)?;
        let Some(said) = said.filter(|s| s.retractable && s.msg.id == id) else {
            bail!("只能撤回你在这个会话里最近发的一条消息")
        };
        let titled = self.k.db.record(record_id)?.is_some_and(|r| r.kind.titled_by_first_message())
            && self.k.db.latest_event(record_id, EventKind::RunRenamed)?.is_none();
        Ok((said.msg, said.first && titled))
    }

    /// The message the person took back from session `to` that its agent still has, while the newest they
    /// wrote there is one they took back: its id and text, for their next message (`post_from_person`). None
    /// when the agent never read it, or forgot it (`rewind`), and it replaced none the agent still has.
    pub(crate) fn read_and_taken_back(&self, record_id: &str, to: &SessionTarget) -> Result<Option<(String, String)>> {
        let (subtask, member) = to.conversation();
        let said = self.said.last_said(record_id, subtask, member)?;
        match said.map(|s| s.msg).filter(|m| m.retracted.is_some()) {
            Some(m) => self.taken_back_and_had(record_id, &m.id),
            None => Ok(None),
        }
    }
}
