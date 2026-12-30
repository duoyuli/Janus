//! Telling whoever dispatched a piece of work what it asks, and a chat what came of it.

use crate::Solos;
use crate::solo::CLOSING;
use anyhow::{Context, Result};
use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;
use janus_model::dispatch::{HandedBack, HandedTo};
use janus_model::record::quota::open;
use janus_model::record::status::RecordStatus;
use janus_model::record::{RecordKind, SoloKind};
use janus_model::seats::Asker;
use janus_session::{RecordSnapshot, SendTo, Steer};
use std::sync::Arc;

impl Solos {
    /// `SoloStarts::hand_back`, to a chat or to a Loop's session. The message is on the chat's record before anything can fail, and
    /// reaches the agent from there whenever the chat opens again (`restore_notes`): nothing is lost
    /// to a session that does not open or a Janus that stops halfway.
    pub(crate) async fn tell_dispatcher(
        &self,
        chat: &str,
        back: &HandedBack,
        words: &(dyn Fn(Lang) -> String + Sync),
    ) -> Result<HandedTo> {
        let solos = self.me.upgrade().context("Janus is stopping")?;
        loop {
            self.registry.parked_gone(chat).await?;
            let _turn = self.registry.revival(chat).await;
            if let Some(solo) = self.solo(chat) {
                let (parking, status, waits) = {
                    let st = solo.hub.st.lock().unwrap();
                    (st.main.parking(), st.status, !st.quota.is_empty())
                };
                if status == RecordStatus::Cancelled {
                    return Ok(HandedTo::Stopped);
                }
                // It began to close since: what it is told now it would not read.
                if parking {
                    continue;
                }
                let m = self.sessions.post_handed_back(&*solo, back, &words(solo.hub.lang));
                // Its page opened it again, but a turn would only fail again.
                if waits {
                    self.sessions.leave_note(&*solo, "lead", m);
                    return Ok(HandedTo::Left);
                }
                if self.sessions.send_steer(&*solo, SendTo::LEAD, Steer::Message(m)).is_ok() {
                    return Ok(HandedTo::Told);
                }
                // Its session ended just now; the next one takes the message from the record.
                if tokio::time::timeout(CLOSING, self.registry.gone(chat)).await.is_err() {
                    return Ok(HandedTo::Left);
                }
                return self.open_to_tell(&solos, chat);
            }
            let Some(row) =
                self.k.db.record(chat)?.filter(|r| matches!(r.kind, RecordKind::Solo(SoloKind::Chat | SoloKind::Loop)))
            else {
                return Ok(HandedTo::Gone);
            };
            if row.status == RecordStatus::Cancelled {
                return Ok(HandedTo::Stopped);
            }
            let lang = RecordSnapshot::of(&row.snapshot)?.language;
            self.sessions.record_handed_back(chat, back, &words(lang))?;
            return self.open_to_tell(&solos, chat);
        }
    }

    /// Open chat `chat`, not live, for what is left on its record; the caller holds its revival turn.
    /// Without quota it would only fail again.
    fn open_to_tell(&self, solos: &Arc<Solos>, chat: &str) -> Result<HandedTo> {
        if !open(&self.k.db.events(chat, 0)?).is_empty() {
            return Ok(HandedTo::Left);
        }
        let opened = solos.reopen(chat, Asker::Schedule);
        let opened = janus_base::config::logged(opened, "opening a chat to tell it what came of work it dispatched");
        Ok(if opened.is_some() { HandedTo::Told } else { HandedTo::Left })
    }
}
