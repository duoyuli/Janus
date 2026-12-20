//! Setup: what the app reads about the service (`meta`), what `janus status` prints (it names the
//! steward's settings), and deleting an agent, which asks whether a run or a Solo still holds it.
//! Saving agents, employees and teams, deleting employees and teams, an employee's versions,
//! checking and signing in an agent, the setup pages, and the language and the time zone are their
//! packages' routes (`janus_agents::api`, `janus_library::api`, `janus_session::api`,
//! `janus_setup::api`, `janus_kernel::api`).

use crate::app::App;
use axum::extract::{Path as UrlPath, State};
use janus_kernel::http::Wording;
use janus_kernel::http::{ApiResult, ok, reply};
use serde_json::json;
use std::sync::Arc;

pub(super) async fn meta(State(app): State<Arc<App>>) -> ApiResult {
    reply(json!({
        "kinds": janus_agents::catalog::kinds(),
        "version": janus_base::config::VERSION,
        "dataVersion": app.k.db.data_version().unwrap_or_default(),
        "home": app.k.cfg.layout.home(),
        // Where an agent's own folder goes, home-relative: the agent editor names `<agentsDir>/<id>`.
        "agentsDir": janus_view::docs::tilde(&app.k.cfg.layout.agents().to_string_lossy()),
        // An app update waits until this is empty: restarting the server would cut these runs off.
        "atWork": app.holding.at_work(),
        // The audit log's filter each event kind shows under (`EventKind::audit_category`).
        "auditCategories": janus_model::record::events::EventKind::ALL
            .iter()
            .map(|k| (k.as_str(), k.audit_category()))
            .collect::<std::collections::BTreeMap<_, _>>(),
    }))
}

/// What the `janus` command shows of the setup: the person's own agent reads it in a terminal. It
/// names the steward's settings, so it is the app's and the command's on this Mac only.
// @project-doc docs/interfaces/20261205-cli.md#status
pub(super) async fn status(State(app): State<Arc<App>>, Wording(lang): Wording) -> ApiResult {
    let steward = app.steward_view(lang, None)?;
    let teams = app.library.teams()?.len();
    reply(janus_setup::view::status::status(
        app.agents.agents()?,
        app.library.employees()?,
        &steward["setup"],
        teams,
        lang,
    ))
}

/// Delete agent `id`, unless a run or a Solo still holds it.
pub(super) async fn delete_agent(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    app.holding.delete_agent(&id)?;
    ok()
}
