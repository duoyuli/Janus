//! What tests of the session layer, and of the parts above, share: a `Sessions` over a fresh home
//! with the stand-in runtimes and today's default employees, its ports answering nothing; what
//! flow tests share is in `flow`, reaching the library's router as a session does in `router`.
//! Always compiled, used only by tests (`testkit_is_used_only_by_tests`).

pub mod flow;
pub mod router;

use crate::Sessions;
use crate::config::{IDLE_AFTER, STALL_AFTER, SessionsConfig};
use crate::registry::Registry;
use janus_model::session::message::{LastSaid, WaitingSaid};
use std::path::Path;
use std::sync::Arc;

/// The session layer's waits and limits as the service has them by default.
pub fn config() -> SessionsConfig {
    SessionsConfig {
        stall_after: STALL_AFTER,
        wait_notice_after: crate::watch::WAIT_NOTICE_AFTER,
        goal_settle: janus_model::session::goal_settle::SETTLE,
        steer_timeout: crate::STEER_TIMEOUT,
        startup_timeout: crate::config::STARTUP_TIMEOUT,
        idle_after: IDLE_AFTER,
        max_agent_sessions: janus_base::config::DEFAULT_MAX_AGENT_SESSIONS,
        max_open_chats: janus_base::config::DEFAULT_MAX_OPEN_CHATS,
        code_mode: janus_code_mode::testkit::helper(),
    }
}

/// A `Sessions` over the database in `dir` (a copy of the test template when there is none yet),
/// with the stand-in runtimes installed; 「关于你」 and the record view answer nothing.
pub fn sessions(dir: &Path) -> Arc<Sessions> {
    over(janus_library::testkit::library(dir), config())
}

/// A `Sessions` over `library` with `cfg`; 「关于你」 and the record view answer nothing.
pub fn over(library: Arc<janus_library::Library>, cfg: SessionsConfig) -> Arc<Sessions> {
    Sessions::new(library.k.clone(), library.agents.clone(), library, cfg, Arc::new(Nothing), Arc::new(Nothing))
}

/// What the parts above answer, when nothing does: no 「关于你」, no record.
struct Nothing;

impl crate::AboutYouSource for Nothing {
    fn about_you(&self, _l: janus_base::lang::Lang) -> Option<janus_model::session::AboutYou> {
        None
    }
}

impl crate::SaidSource for Nothing {
    fn last_said(&self, _: &str, _: Option<&str>, _: Option<&str>) -> anyhow::Result<Option<LastSaid>> {
        Ok(None)
    }
    fn waiting(&self, _: &str, _: &str, _: Option<&str>, _: Option<&str>) -> anyhow::Result<Option<WaitingSaid>> {
        Ok(None)
    }
}

/// Take every holder out of `registry`, as a service that stops leaves them.
pub fn drain<T>(registry: &Registry<T>) -> Vec<Arc<T>> {
    registry.live.lock().unwrap().drain().map(|(_, r)| r).collect()
}
