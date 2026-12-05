//! Setup: agents (connections), roles, workspaces, the ACP adapters, and what the setup screens
//! read about this machine.

use super::Wording;
use super::{ApiError, ApiResult, Body, Params, ok, reply};
use crate::agents;
use crate::orchestrator::App;
use crate::util::expand_home;
use crate::wire::wire_enum;
use axum::extract::{Path as UrlPath, State};
use axum::http::header;
use axum::response::IntoResponse;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

wire_enum! {
    /// The kinds of setup object `/api/setup/{kind}` saves and deletes.
    enum SetupKind {
        Connections = "connections",
        Roles = "roles",
        Workspaces = "workspaces",
    }
}

impl SetupKind {
    fn of(kind: &str) -> Result<SetupKind, ApiError> {
        SetupKind::parse(kind).ok_or_else(|| ApiError::not_found(format!("没有这类设置：{kind}")))
    }
}

wire_enum! {
    /// What `/api/adapters/{id}/{action}` does with an adapter.
    enum AdapterAction {
        /// Install a version (the body's, else the newest). On a pinned adapter, this resumes
        /// automatic updates: the pin goes, and the newest version installed is switched to
        /// without downloading it again.
        Install = "install",
        /// Switch to an installed version and pin it: automatic updates leave it alone.
        Use = "use",
    }
}

pub(super) async fn meta(State(app): State<Arc<App>>) -> ApiResult {
    reply(json!({
        "kinds": agents::kinds(),
        "local": {
            "codex": agents::which("codex"), "claude": agents::which("claude"),
        },
        "version": crate::VERSION,
        "dataVersion": app.db.data_version().unwrap_or_default(),
        "home": app.cfg.layout.home(),
        // Where an agent's own folder goes, home-relative: the agent editor names `<agentsDir>/<id>`.
        "agentsDir": crate::run_view::docs::tilde(&app.cfg.layout.agents().to_string_lossy()),
        "db": app.cfg.layout.db(),
        // An app update waits until this is empty: restarting the server would cut these runs off.
        "atWork": app.at_work(),
        // The audit log's filter each event kind shows under (`EventKind::audit_category`).
        "auditCategories": crate::events::EventKind::ALL
            .iter()
            .map(|k| (k.as_str(), k.audit_category()))
            .collect::<std::collections::BTreeMap<_, _>>(),
    }))
}

/// Take or decline the newer default text of an edited default role: `{field, adopt}`.
#[derive(Deserialize)]
pub(super) struct SeedChoice {
    #[serde(default)]
    field: String,
    #[serde(default)]
    adopt: bool,
}

pub(super) async fn seed_choice(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Body(c): Body<SeedChoice>,
) -> ApiResult {
    reply(app.seed_choice(&id, &c.field, c.adopt)?)
}

/// Everything the setup screens need in one request (`setup_view::setup`).
pub(super) async fn setup(State(app): State<Arc<App>>, Wording(lang): Wording) -> ApiResult {
    let workspaces = app.workspaces()?.into_iter().map(|w| json!(w)).collect();
    let mut view = crate::setup_view::setup(app.connections()?, app.roles()?, workspaces, lang);
    view["byAgent"] = crate::setup_view::status::by_agent(lang);
    reply(view)
}

/// What the `janus` command shows of the setup: the person's own agent reads it in a terminal. It
/// names the assistant's settings, so it is the app's and the command's on this Mac only.
// @project-doc docs/interfaces/20261205-cli.md#status
pub(super) async fn status(State(app): State<Arc<App>>, Wording(lang): Wording) -> ApiResult {
    let assistant = app.assistant_view(lang, None)?;
    let workspaces = app.workspaces()?.len();
    reply(crate::setup_view::status::status(app.connections()?, app.roles()?, &assistant["setup"], workspaces, lang))
}

/// What of the person's home agents do not see. It names what is in the home folder and decides
/// what agents can reach, so only the app on this Mac may use it.
// @project-doc docs/operations/20261031-security.md#host_env
pub(super) async fn host_env(State(app): State<Arc<App>>) -> ApiResult {
    reply(app.host_env()?)
}

// @project-doc docs/domains/20261031-goal_mode.md#prompt_language
pub(super) async fn language(State(app): State<Arc<App>>) -> ApiResult {
    reply(json!({ "language": app.language() }))
}

pub(super) async fn save_language(State(app): State<Arc<App>>, Body(body): Body<Value>) -> ApiResult {
    reply(app.save_language(&body)?)
}

/// The time zone Janus keeps time in, and the zones to choose from.
// @project-doc docs/domains/20261202-time_zone.md#rules
pub(super) async fn time_zone(State(app): State<Arc<App>>, Wording(lang): Wording) -> ApiResult {
    reply(app.time_zone_view(lang)?)
}

pub(super) async fn save_time_zone(State(app): State<Arc<App>>, Body(body): Body<Value>) -> ApiResult {
    reply(app.save_time_zone(&body)?)
}

pub(super) async fn save_host_env(State(app): State<Arc<App>>, Body(body): Body<Value>) -> ApiResult {
    reply(app.save_host_env(&body)?)
}

#[derive(Deserialize)]
pub(super) struct HostCommand {
    #[serde(default)]
    command: String,
}

/// Run a command as the person and as an agent would, to compare: the app on this Mac only, as it
/// runs what it is given.
pub(super) async fn try_host_command(State(app): State<Arc<App>>, Body(c): Body<HostCommand>) -> ApiResult {
    reply(app.try_host_command(&c.command).await?)
}

pub(super) async fn save(
    State(app): State<Arc<App>>,
    UrlPath(kind): UrlPath<String>,
    Body(body): Body<Value>,
) -> ApiResult {
    reply(match SetupKind::of(&kind)? {
        SetupKind::Connections => json!(app.save_connection(&input(body)?)?),
        SetupKind::Roles => json!(app.save_role(&input(body)?)?),
        SetupKind::Workspaces => json!(app.save_workspace(&input(body)?)?),
    })
}

/// A setting as the editor sends it, or a 400 that says what does not fit.
fn input<T: serde::de::DeserializeOwned>(body: Value) -> Result<T, ApiError> {
    serde_json::from_value(body).map_err(|e| ApiError::bad_request(format!("设置的内容不对：{e}")))
}

pub(super) async fn remove(State(app): State<Arc<App>>, UrlPath((kind, id)): UrlPath<(String, String)>) -> ApiResult {
    match SetupKind::of(&kind)? {
        SetupKind::Connections => app.delete_connection(&id),
        SetupKind::Roles => app.delete_role(&id),
        SetupKind::Workspaces => app.delete_workspace(&id).await,
    }?;
    ok()
}

pub(super) async fn test_connection(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    reply(app.start_check(&id)?)
}

pub(super) async fn login_connection(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    app.start_login(&id)?;
    ok()
}

/// An agent's environment with every value, private ones included, for the editor. Like MCP
/// values, it goes to the app on this Mac and to paired devices only (`devices::guard`).
// @project-doc docs/operations/20261031-security.md#secrets
pub(super) async fn connection_env(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    let mut env = app.connection_env(&id)?;
    env["envText"] = json!(crate::setup_view::env_text(&env["env"]));
    reply(env)
}

/// A digital employee's picture, PNG; 404 when it shows its initials.
pub(super) async fn role_avatar(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    match app.role_avatar(&id)? {
        Some(png) => Ok(([(header::CONTENT_TYPE, "image/png")], png).into_response()),
        None => Err(ApiError::not_found("这个数字员工没有头像")),
    }
}

/// A digital employee's picture: `{"data": "<the image file, base64>"}`.
#[derive(Deserialize)]
pub(super) struct Avatar {
    data: String,
}

/// Set a digital employee's picture, cropped square here. Returns the role.
pub(super) async fn set_role_avatar(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Body(a): Body<Avatar>,
) -> ApiResult {
    reply(app.set_role_avatar(&id, Some(&a.data))?)
}

/// Take a digital employee back to its initials. Returns the role.
pub(super) async fn remove_role_avatar(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    reply(app.set_role_avatar(&id, None)?)
}

/// A digital employee as a role file, `text/markdown`, for export.
pub(super) async fn role_file(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    Ok(([(header::CONTENT_TYPE, "text/markdown; charset=utf-8")], app.role_file(&id)?).into_response())
}

/// Rename a group of digital employees: `{from, to}`.
#[derive(Deserialize)]
pub(super) struct GroupRename {
    #[serde(default)]
    from: String,
    #[serde(default)]
    to: String,
}

pub(super) async fn rename_role_group(State(app): State<Arc<App>>, Body(r): Body<GroupRename>) -> ApiResult {
    reply(json!({ "moved": app.rename_role_group(&r.from, &r.to)? }))
}

/// What workspace `id`'s shared material editor opens with when the person takes up `{lines}`
/// (a lead's suggestions, a note): the saved text with them added, unsaved. `{text, limit}`.
pub(super) async fn brief_draft(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Body(taken): Body<TakenLines>,
) -> ApiResult {
    reply(json!({ "text": app.brief_draft(&id, &taken.lines)?, "limit": crate::agents::BRIEF_LIMIT }))
}

#[derive(Deserialize)]
pub(super) struct TakenLines {
    #[serde(default)]
    lines: Vec<String>,
}

/// Put a whole group on one agent: `{group, connection}` (`group` empty: those in no group).
#[derive(Deserialize)]
pub(super) struct GroupBinding {
    #[serde(default)]
    group: String,
    #[serde(default)]
    connection: String,
}

pub(super) async fn bind_role_group(State(app): State<Arc<App>>, Body(b): Body<GroupBinding>) -> ApiResult {
    reply(app.bind_role_group(&b.group, &b.connection)?)
}

#[derive(Deserialize)]
pub(super) struct PreviewQuery {
    kind: String,
    source: Option<String>,
}

pub(super) async fn local_preview(State(app): State<Arc<App>>, Params(q): Params<PreviewQuery>) -> ApiResult {
    reply(agents::local_preview(&q.kind, q.source.as_deref().unwrap_or(""), &app.cfg.host_home)?)
}

/// The ACP adapters: installed versions, the newest known one, and any install in progress.
/// The adapters, each with its runtime line in `lang` (`setup_view::adapters`).
fn adapters_in(app: &App, lang: crate::lang::Lang) -> Value {
    let mut a = app.adapters();
    crate::setup_view::adapters::dress(&mut a, crate::util::now_ms() as f64, lang);
    a
}

pub(super) async fn adapters(State(app): State<Arc<App>>, Wording(lang): Wording) -> ApiResult {
    reply(adapters_in(&app, lang))
}

/// `install` (body: optional `version`) or `use` an installed `version`. Installs run in the
/// background; the app follows `GET /api/adapters`. `use` pins the version; `install` on a pinned
/// adapter resumes automatic updates.
pub(super) async fn adapter_action(
    State(app): State<Arc<App>>,
    UrlPath((id, action)): UrlPath<(String, String)>,
    Wording(lang): Wording,
    body: Option<Body<AdapterVersion>>,
) -> ApiResult {
    let action = AdapterAction::parse(&action).ok_or_else(|| ApiError::not_found(format!("没有这个操作：{action}")))?;
    let version = body.and_then(|Body(b)| b.version).filter(|v| !v.is_empty());
    match action {
        AdapterAction::Install => app.start_adapter_install(&id, version),
        AdapterAction::Use => app.use_adapter_version(&id, version.as_deref().unwrap_or("")),
    }?;
    reply(adapters_in(&app, lang))
}

/// The adapter version to install or use: `{version?}`; none installs the pinned one.
#[derive(Deserialize)]
pub(super) struct AdapterVersion {
    version: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct SuggestQuery {
    kind: String,
    name: Option<String>,
}

pub(super) async fn suggest_id(State(app): State<Arc<App>>, Params(q): Params<SuggestQuery>) -> ApiResult {
    reply(json!({ "id": app.suggest_agent_id(&q.kind, q.name.as_deref().unwrap_or(""))? }))
}

#[derive(Deserialize)]
pub(super) struct PathQuery {
    pub(super) path: String,
}

#[derive(Deserialize)]
pub(super) struct InspectQuery {
    path: String,
}

/// What the workspace editor shows about a folder (`setup_view::folder`).
pub(super) async fn inspect(
    State(app): State<Arc<App>>,
    Params(q): Params<InspectQuery>,
    Wording(lang): Wording,
) -> ApiResult {
    reply(crate::setup_view::folder(&expand_home(q.path.trim(), &app.cfg.host_home), lang).await)
}

/// How each role's subtasks went in recent runs, with the line its editor shows (`line`).
pub(super) async fn role_stats(State(app): State<Arc<App>>, Wording(lang): Wording) -> ApiResult {
    let mut stats = app.role_stats()?;
    let runs = stats["runs"].as_i64().unwrap_or(0);
    for x in stats["roles"].as_object_mut().into_iter().flatten().map(|(_, x)| x) {
        x["line"] = json!(crate::setup_view::stat_line(x, runs, lang));
    }
    reply(stats)
}

/// What the digital employee editor shows of the draft it edits: whether it may lead, and its
/// Agent's controls with the draft's values (`setup_view::role_draft`).
pub(super) async fn role_draft(
    State(app): State<Arc<App>>,
    Wording(lang): Wording,
    Body(draft): Body<Value>,
) -> ApiResult {
    reply(crate::setup_view::role_draft(&draft, &app.connections()?, lang))
}

/// An agent's environment text and the auth whose template to bring in: `{text, kind, auth}`.
#[derive(Deserialize)]
pub(super) struct EnvText {
    #[serde(default)]
    text: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    auth: String,
}

/// The environment text with its auth's template brought in: the template's lines for variables
/// the text does not set yet, after what is there.
pub(super) async fn env_template(Body(e): Body<EnvText>) -> ApiResult {
    let kinds = agents::kinds();
    let template = kinds
        .as_array()
        .and_then(|k| k.iter().find(|k| k["id"] == e.kind.as_str()))
        .and_then(|k| k["auths"].as_array()?.iter().find(|a| a["id"] == e.auth.as_str()))
        .and_then(|a| a["template"].as_str())
        .ok_or_else(|| ApiError::bad_request("这种认证方式没有模板"))?;
    reply(json!({ "text": crate::setup_view::with_template(&e.text, template) }))
}
