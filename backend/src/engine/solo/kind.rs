//! What only a kind of Solo's own module knows (`KindHooks`); the rules each kind follows, each a
//! `match` over the three, are `SoloKind`'s in `janus_model::record`. A kind's hooks say what its
//! session is told of working with Janus, and what follows a turn's end, a broken session or an
//! answer. A Loop's hooks are in `team::loops`, a consolidation's in
//! `team::memory::consolidation`, and a chat is a plain Solo with none; `App::solo_kinds` hands
//! each kind its hooks, so a Solo names none of those modules.

use super::Solo;
use crate::app::App;
use anyhow::Result;
use janus_model::record::SoloKind;
use janus_model::session::AboutYou;
use janus_session::converse::Next;

/// What a kind of Solo does that only its own module knows. Each hook has the plain Solo's
/// behaviour, a chat's, by default.
pub(crate) trait KindHooks: Send + Sync {
    /// How its session works with Janus: the collaboration part of the system layer of a session
    /// that opens anew. A chat works by its digital employee's instructions alone.
    fn collaboration(&self, _app: &App, _solo: &Solo) -> String {
        String::new()
    }

    /// 「关于你」 for its session that opens anew. A chat belongs to no team: it gets it unless the
    /// person turned it off for every session.
    fn about_you(&self, app: &App, solo: &Solo) -> Option<AboutYou> {
        app.sessions.about_you(None, solo.hub.lang)
    }

    /// A turn of its session ended with `text`: whether the session goes on.
    fn turn_ended(&self, _app: &App, _solo: &Solo, _text: &str) -> Result<Next> {
        Ok(Next::GoOn)
    }

    /// Its session broke off on `error`.
    fn broke_off(&self, _app: &App, _solo: &Solo, _error: &str) {}

    /// The person answered a question its session asked.
    fn answered(&self, _app: &App, _solo: &Solo) {}
}

/// A Solo with nothing of its own beyond its session: a chat.
struct Plain;

impl KindHooks for Plain {}

/// Each kind's hooks, given once when the service starts (`Sessions::new`), by the modules that know
/// them.
pub(crate) struct SoloKinds {
    pub(crate) loops: &'static dyn KindHooks,
    pub(crate) consolidation: &'static dyn KindHooks,
}

impl SoloKinds {
    pub(crate) fn of(&self, kind: SoloKind) -> &'static dyn KindHooks {
        match kind {
            SoloKind::Chat => &Plain,
            SoloKind::Loop => self.loops,
            SoloKind::Consolidation => self.consolidation,
        }
    }
}
