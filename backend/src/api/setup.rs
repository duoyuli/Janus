//! Setup: deleting an agent, which asks whether a run or a Solo still holds it, and what the setup
//! screens read about this machine and the app. Saving agents, employees and teams, deleting
//! employees and teams, an employee's versions, checking and signing in an agent, and the language
//! and the time zone are their packages' routes (`janus_agents::api`, `janus_library::api`,
//! `janus_session::api`, `janus_kernel::api`).

use crate::app::App;
use axum::extract::{Path as UrlPath, State};
use janus_base::util::expand_home;
use janus_kernel::http::Wording;
use janus_kernel::http::{ApiResult, Body, Params, ok, reply};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

pub(super) async fn meta(State(app): State<Arc<App>>) -> ApiResult {
    reply(json!({
        "kinds": janus_agents::catalog::kinds(),
        "version": janus_base::config::VERSION,
        "dataVersion": app.k.db.data_version().unwrap_or_default(),
        "home": app.k.cfg.layout.home(),
        // Where an agent's own folder goes, home-relative: the agent editor names `<agentsDir>/<id>`.
        "agentsDir": crate::engine::view::docs::tilde(&app.k.cfg.layout.agents().to_string_lossy()),
        // An app update waits until this is empty: restarting the server would cut these runs off.
        "atWork": app.at_work(),
        // The audit log's filter each event kind shows under (`EventKind::audit_category`).
        "auditCategories": janus_model::record::events::EventKind::ALL
            .iter()
            .map(|k| (k.as_str(), k.audit_category()))
            .collect::<std::collections::BTreeMap<_, _>>(),
    }))
}

/// Everything the setup screens need in one request (`setup_view::setup`).
pub(super) async fn setup(State(app): State<Arc<App>>, Wording(lang): Wording) -> ApiResult {
    let mut view =
        crate::setup::view::setup(app.agents.agents()?, app.library.employees()?, app.library.teams()?, lang);
    view["byAgent"] = crate::setup::view::status::by_agent(lang);
    reply(view)
}

/// What the `janus` command shows of the setup: the person's own agent reads it in a terminal. It
/// names the steward's settings, so it is the app's and the command's on this Mac only.
// @project-doc docs/interfaces/20261205-cli.md#status
pub(super) async fn status(State(app): State<Arc<App>>, Wording(lang): Wording) -> ApiResult {
    let steward = app.steward_view(lang, None)?;
    let teams = app.library.teams()?.len();
    reply(crate::setup::view::status::status(
        app.agents.agents()?,
        app.library.employees()?,
        &steward["setup"],
        teams,
        lang,
    ))
}

/// Delete agent `id`, unless a run or a Solo still holds it.
pub(super) async fn delete_agent(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    app.delete_agent(&id)?;
    ok()
}

#[derive(Deserialize)]
pub(super) struct PathQuery {
    pub(super) path: String,
}

#[derive(Deserialize)]
pub(super) struct InspectQuery {
    path: String,
}

/// What the team editor shows about a folder (`setup_view::folder`).
pub(super) async fn inspect(
    State(app): State<Arc<App>>,
    Params(q): Params<InspectQuery>,
    Wording(lang): Wording,
) -> ApiResult {
    reply(crate::setup::view::folder(&expand_home(q.path.trim(), &app.k.cfg.host_home), lang).await)
}

/// What the digital employee editor shows of the draft it edits: whether it may lead, and its
/// Agent's controls with the draft's values (`setup_view::employee_draft`).
pub(super) async fn employee_draft(
    State(app): State<Arc<App>>,
    Wording(lang): Wording,
    Body(draft): Body<Value>,
) -> ApiResult {
    reply(crate::setup::view::employee_draft(&draft, &app.agents.agents()?, lang))
}
