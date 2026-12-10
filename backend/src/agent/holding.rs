//! What holds sessions in memory: a goal run or a Solo. The session layer serves both through
//! `Holder`; the HTTP API and the MCP servers reach one by its id, which names either, and act on
//! it with a `match` over the two (`on_holding!` for what both do the same way).

use crate::agent::record::LogOwner;
use crate::agent::run::orchestrator::Run;
use crate::agent::run::orchestrator::board::Tools;
use crate::agent::session::{Ev, Holder, SessionKey};
use crate::agent::solo::Solo;
use crate::app::App;
use std::path::PathBuf;
use std::sync::Arc;

/// A live holder of sessions.
#[derive(Clone)]
pub(crate) enum Holding {
    Run(Arc<Run>),
    Solo(Arc<Solo>),
}

/// `$body` with `$h` bound to the holder inside `$holding`, whichever it is: for what a run and a
/// Solo do the same way, through code generic over `Holder`.
macro_rules! on_holding {
    ($holding:expr, $h:ident => $body:expr) => {
        match $holding {
            $crate::agent::holding::Holding::Run($h) => $body,
            $crate::agent::holding::Holding::Solo($h) => $body,
        }
    };
}
pub(crate) use on_holding;

impl Holding {
    pub(crate) fn id(&self) -> &str {
        on_holding!(self, h => &h.hub.id)
    }

    /// Whose log its events are in: a run's or a Solo's.
    pub(crate) fn owner(&self) -> LogOwner {
        match self {
            Holding::Run(_) => LogOwner::Run,
            Holding::Solo(_) => LogOwner::Solo,
        }
    }

    pub(crate) fn lang(&self) -> crate::base::lang::Lang {
        on_holding!(self, h => h.hub.lang)
    }

    pub(crate) fn workdir(&self) -> PathBuf {
        on_holding!(self, h => h.hub.workdir.clone())
    }

    /// What the person calls member `id`.
    pub(crate) fn member_name(&self, id: &str) -> String {
        on_holding!(self, h => h.hub.member_name(id).to_string())
    }

    /// The member whose session `seat` is (`Holder::seat_member`).
    pub(crate) fn seat_member(&self, seat: &SessionKey) -> Option<String> {
        on_holding!(self, h => h.seat_member(seat))
    }

    /// The `janus` tools of the session in `seat`: a goal's board for its lead or a collaborator,
    /// or what a Solo's kind gives its one session.
    pub(crate) fn tools(&self, seat: &SessionKey) -> Tools {
        match self {
            Holding::Run(_) => crate::team::goal::tools(seat),
            Holding::Solo(solo) => solo.kind.tools(&solo.hub.members[0]),
        }
    }
}

impl App {
    pub(crate) fn solo(&self, id: &str) -> Option<Arc<Solo>> {
        self.solos.get(id)
    }

    /// Write `e` to the log of whichever holds the session.
    pub(crate) fn emit_in(&self, holding: &Holding, e: Ev) -> i64 {
        on_holding!(holding, h => self.emit(&**h, e))
    }

    /// The live run or Solo `id` names.
    pub(crate) fn holding(&self, id: &str) -> Option<Holding> {
        match self.run(id) {
            Some(run) => Some(Holding::Run(run)),
            None => self.solo(id).map(Holding::Solo),
        }
    }
}
