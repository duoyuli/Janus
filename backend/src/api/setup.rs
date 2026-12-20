//! Setup: saving and deleting agents, employees and teams, checking and signing in an agent, an
//! employee's versions, and what the setup screens read about this machine and the app. The routes
//! of the agents and the library themselves are in their packages (`janus_agents::api`,
//! `janus_library::api`).

use crate::app::App;
use axum::extract::{Path as UrlPath, State};
use janus_base::util::expand_home;
use janus_base::wire_enum;
use janus_kernel::http::Wording;
use janus_kernel::http::{ApiError, ApiResult, Body, Params, ok, reply};
use janus_kernel::records::RecordsDb;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

wire_enum! {
    /// The kinds of setup object `/api/setup/{kind}` saves and deletes.
    enum SetupKind {
        Agents = "agents",
        Employees = "employees",
        Teams = "teams",
    }
}

impl SetupKind {
    fn of(kind: &str) -> Result<SetupKind, ApiError> {
        SetupKind::parse(kind).ok_or_else(|| ApiError::not_found(format!("没有这类设置：{kind}")))
    }
}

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

// @project-doc docs/domains/20261031-goal_mode.md#prompt_language
pub(super) async fn language(State(app): State<Arc<App>>) -> ApiResult {
    reply(json!({ "language": app.k.language() }))
}

pub(super) async fn save_language(State(app): State<Arc<App>>, Body(body): Body<Value>) -> ApiResult {
    reply(app.k.save_language(&body)?)
}

/// The time zone Janus keeps time in, and the zones to choose from.
// @project-doc docs/domains/20261202-time_zone.md#rules
pub(super) async fn time_zone(State(app): State<Arc<App>>, Wording(lang): Wording) -> ApiResult {
    reply(app.k.time_zone_view(lang)?)
}

pub(super) async fn save_time_zone(State(app): State<Arc<App>>, Body(body): Body<Value>) -> ApiResult {
    reply(app.k.save_time_zone(&body)?)
}

pub(super) async fn save(
    State(app): State<Arc<App>>,
    UrlPath(kind): UrlPath<String>,
    Body(body): Body<Value>,
) -> ApiResult {
    reply(match SetupKind::of(&kind)? {
        SetupKind::Agents => json!(app.agents.save_agent(&input(body)?)?),
        SetupKind::Employees => json!(app.library.save_employee(&input(body)?)?),
        SetupKind::Teams => json!(app.library.save_team(&input(body)?)?),
    })
}

/// A setting as the editor sends it, or a 400 that says what does not fit.
fn input<T: serde::de::DeserializeOwned>(body: Value) -> Result<T, ApiError> {
    serde_json::from_value(body).map_err(|e| ApiError::bad_request(format!("设置的内容不对：{e}")))
}

pub(super) async fn remove(State(app): State<Arc<App>>, UrlPath((kind, id)): UrlPath<(String, String)>) -> ApiResult {
    match SetupKind::of(&kind)? {
        SetupKind::Agents => app.delete_agent(&id),
        SetupKind::Employees => app.library.delete_employee(&id),
        SetupKind::Teams => app.library.delete_team(&id),
    }?;
    ok()
}

pub(super) async fn check_agent(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    reply(app.sessions.start_check(&id)?)
}

pub(super) async fn login_agent(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    app.sessions.start_login(&id)?;
    ok()
}

/// A digital employee's versions, the newest first: when, who, why and what changed.
// @project-doc docs/domains/20261031-agents_and_employees.md#employee_history
pub(super) async fn employee_history(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Wording(lang): Wording,
) -> ApiResult {
    app.library.employee(&id).map_err(|_| ApiError::not_found(format!("没有数字员工「{id}」")))?;
    reply(app.library.employee_history(&id, lang, &|chat| chat_title(&app, chat))?)
}

/// A chat's title as its list shows it, for the history naming where a proposal came from.
fn chat_title(app: &App, chat: &str) -> Option<String> {
    app.k.db.record(chat).ok().flatten().map(|row| janus_model::record::goal_title(&row.goal))
}

/// One version of a digital employee with what it changed from the one before.
pub(super) async fn employee_revision(
    State(app): State<Arc<App>>,
    UrlPath((id, version)): UrlPath<(String, i64)>,
    Wording(lang): Wording,
) -> ApiResult {
    app.library.employee(&id).map_err(|_| ApiError::not_found(format!("没有数字员工「{id}」")))?;
    match app.library.employee_revision(&id, version, lang, &|chat| chat_title(&app, chat))? {
        Some(v) => reply(v),
        None => Err(ApiError::not_found(format!("数字员工「{id}」没有第 {version} 版"))),
    }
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
