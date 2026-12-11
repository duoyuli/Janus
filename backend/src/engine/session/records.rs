//! The tokens of a turn from the agent's own records (`agent_records`): read while the turn runs
//! and once more when it ends, however it ends, and recorded as `session.usage` readings.

use crate::app::App;
use crate::engine::record::events::EventKind;
use crate::engine::session::*;

/// One turn's reading of its session's records. Dropping it takes the last reading and keeps the
/// reader for the session's next turn.
pub(crate) struct RecordsTurn<'a, H: Holder + ?Sized> {
    app: &'a App,
    h: &'a H,
    ctx: &'a Ctx<'a>,
    reader: Option<crate::agents::agent_records::Reader>,
    next: tokio::time::Instant,
}

impl App {
    /// The records of session `sid` for the turn about to start, in the member's agent configuration
    /// directory.
    // @project-doc docs/interfaces/20261031-events.md#usage_records
    pub(crate) fn records_turn<'a, H: Holder + ?Sized>(
        &'a self,
        h: &'a H,
        ctx: &'a Ctx<'a>,
        sid: &str,
    ) -> RecordsTurn<'a, H> {
        let reader = h.hub().records.lock().unwrap().remove(sid).or_else(|| {
            let member = h.hub().member(ctx.member)?;
            crate::agents::agent_records::Reader::new(member.kind, self.cfg.layout.agent_config(&member.agent), sid)
        });
        let next = tokio::time::Instant::now() + crate::agents::agent_records::EVERY;
        RecordsTurn { app: self, h, ctx, reader, next }
    }
}

impl<H: Holder + ?Sized> RecordsTurn<'_, H> {
    /// When the next reading is due while the turn runs.
    pub(crate) fn due(&self) -> Option<tokio::time::Instant> {
        self.reader.as_ref().map(|_| self.next)
    }

    /// Record what changed since the last reading.
    pub(crate) fn poll(&mut self) {
        self.next = tokio::time::Instant::now() + crate::agents::agent_records::EVERY;
        self.read(false);
    }

    fn read(&mut self, ended: bool) {
        if let Some(data) = self.reader.as_mut().and_then(|r| r.reading(ended)) {
            self.app.show(self.h, (EventKind::SessionUsage, String::new(), data), self.ctx);
        }
    }
}

impl<H: Holder + ?Sized> Drop for RecordsTurn<'_, H> {
    fn drop(&mut self) {
        self.read(true);
        if let Some(reader) = self.reader.take() {
            self.h.hub().records.lock().unwrap().insert(reader.sid().to_owned(), reader);
        }
    }
}
