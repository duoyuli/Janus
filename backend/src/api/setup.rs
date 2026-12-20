//! Setup: agents, employees, teams, the ACP runtimes, and what the setup screens
//! read about this machine.

use super::Wording;
use super::{ApiError, ApiResult, Body, Params, ok, reply};
use crate::app::App;
use axum::extract::{Path as UrlPath, State};
use axum::http::header;
use axum::response::IntoResponse;
use janus_agents::kinds::AgentKind;
use janus_base::util::expand_home;
use janus_base::wire_enum;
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

wire_enum! {
    /// What `/api/runtimes/{id}/{action}` does with a runtime.
    enum RuntimeAction {
        /// Install a version (the body's, else the newest). On a pinned runtime, this resumes
        /// automatic updates: the pin goes, and the newest version installed is switched to
        /// without downloading it again.
        Install = "install",
        /// Switch to an installed version and pin it: automatic updates leave it alone.
        Use = "use",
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

/// Take or decline the newer default text of an edited default employee: `{field, adopt}`.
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
    reply(app.library.seed_choice(&id, &c.field, c.adopt)?)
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

/// What of the person's home agents do not see. It names what is in the home folder and decides
/// what agents can reach, so only the app on this Mac may use it.
// @project-doc docs/operations/20261031-security.md#host_env
pub(super) async fn host_env(State(app): State<Arc<App>>) -> ApiResult {
    reply(app.agents.host_env()?)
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

pub(super) async fn save_host_env(State(app): State<Arc<App>>, Body(body): Body<Value>) -> ApiResult {
    reply(app.agents.save_host_env(&body)?)
}

#[derive(Deserialize)]
pub(super) struct HostCommand {
    #[serde(default)]
    command: String,
}

/// Run a command as the person and as an agent would, to compare: the app on this Mac only, as it
/// runs what it is given.
pub(super) async fn try_host_command(State(app): State<Arc<App>>, Body(c): Body<HostCommand>) -> ApiResult {
    reply(app.agents.try_host_command(&c.command).await?)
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
    reply(app.start_check(&id)?)
}

pub(super) async fn login_agent(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    app.start_login(&id)?;
    ok()
}

/// An agent's environment with every value, private ones included, for the editor. Like MCP
/// values, it goes to the app on this Mac and to paired devices only (`devices::guard`).
// @project-doc docs/operations/20261031-security.md#secrets
pub(super) async fn agent_env(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    let mut env = app.agents.agent_env(&id)?;
    env["envText"] = json!(crate::setup::view::env_text(&env["env"]));
    reply(env)
}

/// A digital employee's picture, PNG; 404 when it shows its initials.
pub(super) async fn employee_avatar(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    match app.library.employee_avatar(&id)? {
        Some(png) => Ok(([(header::CONTENT_TYPE, "image/png")], png).into_response()),
        None => Err(ApiError::not_found("这个数字员工没有头像")),
    }
}

/// A digital employee's picture: `{"data": "<the image file, base64>"}`.
#[derive(Deserialize)]
pub(super) struct Avatar {
    data: String,
}

/// Set a digital employee's picture, cropped square here. Returns the employee.
pub(super) async fn set_employee_avatar(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Body(a): Body<Avatar>,
) -> ApiResult {
    reply(app.library.set_employee_avatar(&id, Some(&a.data))?)
}

/// Take a digital employee back to its initials. Returns the employee.
pub(super) async fn remove_employee_avatar(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    reply(app.library.set_employee_avatar(&id, None)?)
}

/// A digital employee as an employee file, `text/markdown`, for export.
pub(super) async fn employee_file(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    Ok(([(header::CONTENT_TYPE, "text/markdown; charset=utf-8")], app.library.employee_file(&id)?).into_response())
}

/// Rename a group of digital employees: `{from, to}`.
#[derive(Deserialize)]
pub(super) struct GroupRename {
    #[serde(default)]
    from: String,
    #[serde(default)]
    to: String,
}

pub(super) async fn rename_employee_group(State(app): State<Arc<App>>, Body(rename): Body<GroupRename>) -> ApiResult {
    reply(json!({ "moved": app.library.rename_employee_group(&rename.from, &rename.to)? }))
}

/// What team `id`'s shared context editor opens with when the person takes up `{lines}`
/// (a lead's suggestions, a note): the saved text with them added, unsaved. `{text, limit}`.
pub(super) async fn shared_context_draft(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Body(taken): Body<TakenLines>,
) -> ApiResult {
    reply(
        json!({ "text": app.library.shared_context_draft(&id, &taken.lines)?, "limit": janus_library::team::SHARED_CONTEXT_LIMIT }),
    )
}

#[derive(Deserialize)]
pub(super) struct TakenLines {
    #[serde(default)]
    lines: Vec<String>,
}

/// Put a whole group on one agent: `{group, agent}` (`group` empty: those in no group).
#[derive(Deserialize)]
pub(super) struct GroupBinding {
    #[serde(default)]
    group: String,
    #[serde(default)]
    agent: String,
}

/// Bind one digital employee as `janus employee bind` asks: its agent, model, effort, controls and
/// whether it may lead, changed in one step on the service.
pub(super) async fn bind_employee(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Body(b): Body<janus_library::employee::employee_files::Binding>,
) -> ApiResult {
    app.library
        .employee(&id)
        .map_err(|_| ApiError::not_found(format!("没有数字员工「{id}」，janus status 列出已有的")))?;
    reply(app.library.bind_employee(&id, &b)?)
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
    app.k.db.record(chat).ok().flatten().map(|row| crate::engine::view::goal_title(&row.goal))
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

/// Put a version of a digital employee back, as a new version; returns the saved employee. The app
/// on this Mac only (`app_only`).
pub(super) async fn restore_employee(
    State(app): State<Arc<App>>,
    UrlPath((id, version)): UrlPath<(String, i64)>,
) -> ApiResult {
    app.library.employee(&id).map_err(|_| ApiError::not_found(format!("没有数字员工「{id}」")))?;
    match app.library.restore_employee(&id, version)? {
        Some(employee) => reply(employee),
        None => Err(ApiError::not_found(format!("数字员工「{id}」没有第 {version} 版"))),
    }
}

pub(super) async fn bind_employee_group(State(app): State<Arc<App>>, Body(b): Body<GroupBinding>) -> ApiResult {
    reply(app.library.bind_employee_group(&b.group, &b.agent)?)
}

#[derive(Deserialize)]
pub(super) struct LocalConfigQuery {
    kind: String,
    source: Option<String>,
}

/// What 「复制本机配置」 would bring into an Agent of `kind`: the files and variable names, never
/// their values.
pub(super) async fn local_config(State(app): State<Arc<App>>, Params(q): Params<LocalConfigQuery>) -> ApiResult {
    reply(janus_agents::local_config::local_preview(&q.kind, q.source.as_deref().unwrap_or(""), &app.k.cfg.host_home)?)
}

/// The ACP runtimes: installed versions, the newest known one, and any install in progress.
/// The runtimes, each with its runtime line in `lang` (`setup_view::runtimes`).
fn runtimes_in(app: &App, lang: janus_base::lang::Lang) -> Value {
    let list = janus_agents::runtimes::view::dress(app.agents.runtimes(), janus_base::util::now_ms(), lang);
    json!({ "runtimes": list, "dir": app.k.cfg.layout.runtimes() })
}

pub(super) async fn runtimes(State(app): State<Arc<App>>, Wording(lang): Wording) -> ApiResult {
    reply(runtimes_in(&app, lang))
}

/// `install` (body: optional `version`) or `use` an installed `version`. Installs run in the
/// background; the app follows `GET /api/runtimes`. `use` pins the version; `install` on a pinned
/// runtime resumes automatic updates.
pub(super) async fn runtime_action(
    State(app): State<Arc<App>>,
    UrlPath((id, action)): UrlPath<(String, String)>,
    Wording(lang): Wording,
    body: Option<Body<RuntimeVersion>>,
) -> ApiResult {
    let action = RuntimeAction::parse(&action).ok_or_else(|| ApiError::not_found(format!("没有这个操作：{action}")))?;
    let kind = AgentKind::parse(&id).ok_or_else(|| ApiError::not_found(format!("没有这个运行组件：{id}")))?;
    let version = body.and_then(|Body(b)| b.version).filter(|v| !v.is_empty());
    match action {
        RuntimeAction::Install => app.agents.start_runtime_install(kind, version),
        RuntimeAction::Use => app.agents.use_runtime_version(kind, version.as_deref().unwrap_or("")),
    }?;
    reply(runtimes_in(&app, lang))
}

/// The runtime version to install or use: `{version?}`; none installs the pinned one.
#[derive(Deserialize)]
pub(super) struct RuntimeVersion {
    version: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct SuggestQuery {
    kind: String,
    name: Option<String>,
}

pub(super) async fn suggest_id(State(app): State<Arc<App>>, Params(q): Params<SuggestQuery>) -> ApiResult {
    reply(json!({ "id": app.agents.suggest_agent_id(&q.kind, q.name.as_deref().unwrap_or(""))? }))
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

/// How each employee's subtasks went in recent runs, with the line its editor shows (`line`).
pub(super) async fn employee_stats(State(app): State<Arc<App>>, Wording(lang): Wording) -> ApiResult {
    let mut stats = app.library.employee_stats()?;
    let runs = stats["runs"].as_i64().unwrap_or(0);
    for x in stats["employees"].as_object_mut().into_iter().flatten().map(|(_, x)| x) {
        x["line"] = json!(crate::setup::view::stat_line(x, runs, lang));
    }
    reply(stats)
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
    let template = janus_agents::kinds::AgentKind::parse(&e.kind)
        .and_then(|kind| kind.profile().catalog.auths.iter().find(|a| a.id.as_str() == e.auth))
        .and_then(|a| a.template)
        .ok_or_else(|| ApiError::bad_request("这种认证方式没有模板"))?;
    reply(json!({ "text": crate::setup::view::with_template(&e.text, template) }))
}
