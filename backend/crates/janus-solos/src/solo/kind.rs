//! What only a kind of Solo's own module knows (`KindHooks`); the rules each kind follows, each a
//! `match` over the three, are `SoloKind`'s in `janus_model::record`. A kind's hooks say what its
//! session is told of working with Janus, and what follows a turn's end, a broken session or an
//! answer. A Loop's hooks are in `loops`, a consolidation's in `memory::consolidation`, a chat's
//! in `chat`; `Solos::kinds` hands each kind its hooks, so a Solo names none of those modules.

use super::Solo;
use crate::Solos;
use anyhow::Result;
use janus_kernel::records::RecordRow;
use janus_model::record::SoloKind;
use janus_model::session::AboutYou;
use janus_session::converse::Next;
use std::sync::Arc;

/// What a kind of Solo does that only its own module knows. Each hook has the plain Solo's
/// behaviour by default.
pub trait KindHooks: Send + Sync {
    /// How its session works with Janus: the collaboration part of the system layer of a session
    /// that opens anew.
    fn collaboration(&self, _solos: &Solos, _solo: &Solo) -> String {
        String::new()
    }

    /// 「关于你」 for its session that opens anew, unless the person turned it off for its project or
    /// for every session.
    fn about_you(&self, solos: &Solos, solo: &Solo) -> Option<AboutYou> {
        solos.sessions.about_you(solos.sessions.run_project(&solo.hub.id).as_deref(), solo.hub.lang)
    }

    /// A turn of its session ended with `text`: whether the session goes on.
    fn turn_ended(&self, _solos: &Solos, _solo: &Solo, _text: &str) -> Result<Next> {
        Ok(Next::GoOn)
    }

    /// Its session broke off on `error`.
    fn broke_off(&self, _solos: &Solos, _solo: &Solo, _error: &str) {}

    /// Its session broke off for its Agent's quota, and it goes on in `solo`, on the stand-in or as
    /// the person settled it.
    fn went_on(&self, _solos: &Solos, _solo: &Arc<Solo>) {}

    /// Whether its open session is no longer as the person set it up, so it opens again before what
    /// comes next (`Solos::close_outdated`).
    fn outdated(&self, _solos: &Solos, _id: &str) -> Result<bool> {
        Ok(false)
    }

    /// Its session, `row`'s, is about to open again: what the person changed about it since goes
    /// into its record, and into `row`. Nothing else opens it meanwhile.
    fn reopening(&self, _solos: &Solos, _row: &mut RecordRow) -> Result<()> {
        Ok(())
    }

    /// The person answered a question its session asked.
    fn answered(&self, _solos: &Solos, _solo: &Solo) {}
}

/// Each kind's hooks, given once when the service starts (`Sessions::new`), by the modules that know
/// them.
pub struct SoloKinds {
    pub chats: &'static dyn KindHooks,
    pub loops: &'static dyn KindHooks,
    pub consolidation: &'static dyn KindHooks,
}

impl SoloKinds {
    pub fn of(&self, kind: SoloKind) -> &'static dyn KindHooks {
        match kind {
            SoloKind::Chat => self.chats,
            SoloKind::Loop => self.loops,
            SoloKind::Consolidation => self.consolidation,
        }
    }
}
