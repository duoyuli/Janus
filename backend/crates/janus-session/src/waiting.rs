//! What the person does to a message of theirs that waits to go in (queued behind the turn, or left
//! for the next session): take it out, to change or to drop it, or send it now.
//!
//! A queue belongs to its session's loop, which also is what sends from it, so the loop does both, one
//! at a time: a message is either still there and the person has it, or it went in and they are told so.

use crate::Sessions;
use crate::acp::client::AcpConn;
use crate::action::SessionTarget;
use crate::messages::{Taken, retracted_event};
use crate::registry::Registry;
use crate::{Control, Ctx, Holder, Msg, Sender, Steer};
use anyhow::Result;
use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;
use janus_kernel::records::solos::SolosDb;
use janus_kernel::told::Happened;
use janus_model::record::ops::{Reason, Why};
use janus_model::session::delivery::Delivery;
use janus_model::session::message::WaitingSaid;
use serde_json::json;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::sync::oneshot;

/// How much longer than the session may be held up by one exchange with its agent
/// (`Config::steer_timeout`) the person waits for it to get to their request.
const GRACE: Duration = Duration::from_secs(5);

/// What the person does to a message that waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnWaiting {
    /// It leaves the queue and never reaches the agent.
    Unsend,
    /// It goes in now: into the running turn where the agent takes it, else in place of that turn.
    SendNow,
}

/// A request about waiting message `id` for its session's loop, and the way its answer goes back:
/// whether the message still waited.
pub struct Waiting {
    pub id: String,
    what: OnWaiting,
    /// Set by whichever comes first, the loop that answers it or the person who no longer waits for that, so
    /// what the person is told is what happened.
    settled: Arc<AtomicBool>,
    reply: oneshot::Sender<bool>,
}

impl Waiting {
    /// The message is to leave the queue, and not to go in.
    pub(crate) fn takes_out(&self) -> bool {
        self.what == OnWaiting::Unsend
    }
}

/// Why a message that waited can no longer be changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TooLate {
    /// The agent has it, or is getting it.
    Sent,
    /// It waits for the next session, which begins with it: there is no turn to put it into now.
    NoTurn,
    /// Its session just ended.
    Ending,
    /// Its session did not get to it.
    Busy,
}

impl Reason for TooLate {
    fn conflict(&self) -> bool {
        true
    }

    fn text(&self, l: Lang) -> String {
        match self {
            TooLate::Sent => {
                l.pick("这条消息已经送出去了，改不了", "This message has already been sent and can’t be changed")
            }
            TooLate::NoTurn => l.pick("现在没有正在进行的一轮", "No turn is running now"),
            TooLate::Ending => {
                l.pick("这个会话刚刚结束，消息还没送出", "This session ended before the message went in")
            }
            TooLate::Busy => {
                l.pick("会话没有回应，消息还在排队", "The session didn’t respond; the message is still queued")
            }
        }
        .into()
    }

    fn fix(&self, l: Lang) -> &'static str {
        match self {
            TooLate::Sent => l.pick("要改说法，再发一条。", "To correct it, send another message."),
            TooLate::NoTurn => l.pick(
                "它会在下次会话开始时送到；现在发一条新消息，会话就会开始。",
                "It goes in when the next session starts; sending a new message starts one.",
            ),
            TooLate::Ending => l.pick("再试一次。", "Try again."),
            TooLate::Busy => l.pick("过一会儿再试。", "Try again in a moment."),
        }
    }
}

fn too_late(why: TooLate) -> anyhow::Error {
    anyhow::Error::new(Why::from(why))
}

impl Control {
    /// Take message `id` out of those waiting for the turn to end.
    fn take_waiting(&mut self, id: &str) -> Option<Msg> {
        [&mut self.queued, &mut self.word].into_iter().find_map(|q| {
            let at = q.iter().position(|m| m.id == id)?;
            Some(q.remove(at))
        })
    }
}

impl Sessions {
    /// What the person does to their waiting message `id` in record `record_id`, live (among `held`) or not.
    pub async fn on_waiting<H: Holder>(
        &self,
        held: &Registry<H>,
        record_id: &str,
        what: OnWaiting,
        id: &str,
        to: &SessionTarget,
    ) -> Result<()> {
        let (subtask, member) = to.conversation();
        let said = self.said.waiting(record_id, id, subtask, member)?.ok_or_else(|| too_late(TooLate::Sent))?;
        match held.get(record_id) {
            Some(h) => self.on_waiting_live(&*h, what, &said, to).await?,
            None => {
                let _turn = held.revival(record_id).await;
                match held.get(record_id) {
                    // Brought back meanwhile.
                    Some(h) => self.on_waiting_live(&*h, what, &said, to).await?,
                    None if what == OnWaiting::SendNow => return Err(too_late(TooLate::NoTurn)),
                    // Nothing has it but the log, which the next session reads what to begin with from.
                    None => {
                        let m = &said.msg;
                        let taken = retracted_event(&m.to, &m.to, &to.subtask, 0, Taken::unread(id));
                        self.record(record_id, taken)?;
                    }
                }
            }
        }
        // It titled the chat: the next one the person sends does, as when they take it back.
        let titles = || {
            let row = self.k.db.record(record_id)?;
            anyhow::Ok(row.is_some_and(|r| r.kind.titled_by_first_message()))
        };
        if what == OnWaiting::Unsend
            && said.first
            && titles()?
            && self.k.db.clear_solo_title_unless_renamed(record_id)?
        {
            self.k.tell(Happened::Relisted(record_id));
        }
        Ok(())
    }

    async fn on_waiting_live<H: Holder + ?Sized>(
        &self,
        h: &H,
        what: OnWaiting,
        said: &WaitingSaid,
        to: &SessionTarget,
    ) -> Result<()> {
        let (id, recipient) = (said.msg.id.as_str(), said.msg.to.as_str());
        let settled = Arc::new(AtomicBool::new(false));
        let asked = {
            let mut st = h.hub().st.lock().unwrap();
            let left = st.notes.get_mut(recipient).and_then(|n| Some((n.iter().position(|x| x.msg.id == id)?, n)));
            match (left, what) {
                // A session starting has read it already, to begin with it.
                (Some((at, notes)), _) if notes[at].peeked => return Err(too_late(TooLate::Sent)),
                (Some(_), OnWaiting::SendNow) => return Err(too_late(TooLate::NoTurn)),
                (Some((at, notes)), OnWaiting::Unsend) => {
                    notes.remove(at);
                    None
                }
                (None, _) => match st.session_for(to.send_to()) {
                    Some(tx) => {
                        let (reply, answer) = oneshot::channel();
                        let asks = Waiting { id: id.into(), what, settled: settled.clone(), reply };
                        tx.send(Steer::Waiting(asks)).map_err(|_| too_late(TooLate::Ending))?;
                        Some(answer)
                    }
                    None if what == OnWaiting::SendNow => return Err(too_late(TooLate::NoTurn)),
                    // The session it was queued in is over: it waits on record only.
                    None => None,
                },
            }
        };
        let Some(mut answer) = asked else {
            self.retracted(h, recipient, &to.subtask, 0, Taken::unread(id));
            return Ok(());
        };
        let answer = match tokio::time::timeout(self.cfg.steer_timeout + GRACE, &mut answer).await {
            Ok(answer) => answer,
            // The loop never gets to it from here on, unless it just did.
            Err(_) if !settled.swap(true, Ordering::SeqCst) => return Err(too_late(TooLate::Busy)),
            Err(_) => answer.await,
        };
        match answer {
            Ok(true) => Ok(()),
            Ok(false) => Err(too_late(TooLate::Sent)),
            Err(_) => Err(too_late(TooLate::Ending)),
        }
    }

    /// The session's loop answers request `w`: a message to be dropped is out of the queue and on record as taken
    /// back; one to go in now is the caller's to send. `None` also when it no longer waits.
    pub fn take_waiting<H: Holder + ?Sized>(&self, h: &H, c: &mut Control, ctx: &Ctx<'_>, w: Waiting) -> Option<Msg> {
        if w.settled.swap(true, Ordering::SeqCst) {
            return None;
        }
        let (found, sends) = match w.what {
            OnWaiting::SendNow => {
                let m = c.take_waiting(&w.id);
                (m.is_some(), m)
            }
            OnWaiting::Unsend => (self.unqueue(h, c, ctx, &w.id), None),
        };
        // Nobody listens only when the person's request itself was dropped (the app quit).
        let _ = w.reply.send(found);
        sends
    }

    /// Message `m`, out of the queue, goes in now: steered into the running turn when that may take it
    /// (`offered`), else the turn stops and it is the next prompt, ahead of what else waits. The person's own
    /// turn in a session they hold stops for it too: it is their word.
    pub(crate) async fn send_now<H: Holder + ?Sized>(
        &self,
        h: &H,
        (conn, sid): (&AcpConn, &str),
        c: &mut Control,
        offered: bool,
        m: Msg,
        ctx: &Ctx<'_>,
    ) -> Result<()> {
        let offered =
            offered && c.steering && !c.interrupted && !c.taken_back && !janus_base::text::is_command(&m.text);
        if self.steer_in(h, conn, sid, offered, &m, ctx).await {
            return Ok(());
        }
        if !c.interrupted {
            conn.notify("session/cancel", json!({ "sessionId": sid })).await?;
            self.stop_subagents(h, conn).await;
            c.interrupted = true;
        }
        let (subtask, n) = (ctx.subtask.unwrap_or_default(), ctx.attempt.unwrap_or(0));
        self.route_message(h, ctx.member, subtask, n, &m.id, Delivery::Interrupt);
        let held = c.held_by_person() && m.from == Sender::User;
        if held { &mut c.word } else { &mut c.queued }.insert(0, m);
        Ok(())
    }
}
