//! What the app and the `janus` command read about the service as a whole: its meta (`meta`),
//! which counts the runs at work, and what `janus status` prints, which names the steward's
//! settings. The setup pages themselves are their packages' routes (`janus_agents::api`,
//! `janus_library::api`, `janus_session::api`, `janus_setup::api`, `janus_kernel::api`).

use crate::app::App;
use axum::extract::State;
use janus_base::paths::Written;
use janus_kernel::http::Wording;
use janus_kernel::http::{ApiResult, reply};
use janus_model::record::status::CutOff;
use serde_json::json;
use std::sync::Arc;

pub(super) async fn meta(State(app): State<Arc<App>>, Wording(lang): Wording) -> ApiResult {
    reply(json!({
        "kinds": janus_agents::catalog::offered(&app.k.cfg.host_home, lang),
        "version": janus_base::config::version(),
        "dataVersion": app.k.db.data_version().unwrap_or_default(),
        // The system this Mac or PC runs and what it has for Janus: a client shows only what is there.
        "system": { "os": janus_base::sys::Os::HERE, "features": app.k.cfg.features },
        "home": app.k.cfg.layout.home(),
        // Where an agent's own folder goes, as people write it here: the agent editor names `<agentsDir>/<id>`.
        "agentsDir": janus_view::docs::tilde(&app.k.cfg.layout.agents().written()),
        // Restarting the server would cut these off, the runs and the projects being cloned: an app
        // update waits until there are none.
        "atWork": (app.holding.at_work().into_iter().chain(app.library.cloning()).collect::<Vec<_>>()),
        // What of these quitting asks the person about first (`CutOff`); null: it just quits.
        "quitCutsOff": (!app.library.cloning().is_empty()).then_some(CutOff::Work).max(app.holding.quit_cuts_off()),
        // An app update waits for the steward too; quitting does not ask about it.
        "stewardAtWork": app.steward.at_work(),
        // The audit log's filter each event kind shows under (`EventKind::audit_category`).
        "auditCategories": janus_model::record::events::EventKind::ALL
            .iter()
            .map(|k| (k.as_str(), k.audit_category()))
            .collect::<std::collections::BTreeMap<_, _>>(),
    }))
}

/// What the `janus` command shows of the setup: the person's own agent reads it in a terminal. It
/// names the steward's settings, so it is the app's and the command's on this Mac only.
pub(super) async fn status(State(app): State<Arc<App>>, Wording(lang): Wording) -> ApiResult {
    let steward = app.steward.steward_view(lang, None)?;
    let projects = app.library.projects()?.len();
    reply(janus_setup::view::status::status(
        app.agents.agents()?,
        app.library.employees(lang)?,
        &steward["setup"],
        projects,
        lang,
    ))
}
