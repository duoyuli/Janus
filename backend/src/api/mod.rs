//! The HTTP API the app talks to, and the MCP endpoints the agents' sessions reach. Handlers only
//! translate between HTTP and `App`: they read the request, call one `App` method and shape its
//! answer. Every failure is an `ApiError`, a status with a message meant to be shown as it is.
//!
//! The routes are grouped by what they serve: `setup` (agents, employees, teams, runtimes),
//! `library`, `runs` (runs and Solos, their usage; chats), `usage` (usage across runs) and `streams`
//! (event streams and MCP).

use crate::app::App;
use crate::base::lang::Lang;
use crate::base::problem::Problem;
use crate::engine::action::Refused;
use crate::engine::record::LogOwner;
use axum::extract::{Extension, RawPathParams, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use serde_json::json;
use std::sync::Arc;

mod artifacts;
mod devices;
mod feedback;
pub(crate) mod feedback_logs;
mod files;
pub mod lan;
mod library;
mod loops;
mod memory;
mod records;
mod setup;
mod steward;
mod streams;
pub(crate) use streams::{AgentNotice, StreamEvent};
mod usage;
mod views;
mod web;

/// A refused request: its status and what went wrong, worded for the person
/// (`docs/interfaces/20261031-http_api.md#errors`). It is worded in the request's language once
/// the handler is done (`word`): a handler that fails before it read the language, or an extractor
/// that refused the request, is worded the same. Any `anyhow::Error` becomes a 400 read by
/// `Problem::of_error`, so a handler can use `?` on what `App` returns.
pub struct ApiError {
    status: StatusCode,
    problem: Wordable,
}

/// A problem not yet worded: written in the language `word` passes it.
#[derive(Clone)]
struct Wordable(Arc<dyn Fn(Lang) -> Problem + Send + Sync>);

impl std::fmt::Debug for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ApiError({}, {})", self.status, (self.problem.0)(Lang::En).line())
    }
}

impl ApiError {
    fn worded(status: StatusCode, word: impl Fn(Lang) -> Problem + Send + Sync + 'static) -> ApiError {
        ApiError { status, problem: Wordable(Arc::new(word)) }
    }

    /// A refusal Janus wrote itself, the same in every language.
    fn new(status: StatusCode, message: impl Into<String>) -> ApiError {
        let message = message.into();
        ApiError::worded(status, move |_| Problem::refusal(message.clone()))
    }

    fn bad_request(message: impl Into<String>) -> ApiError {
        ApiError::new(StatusCode::BAD_REQUEST, message)
    }

    fn not_found(message: impl Into<String>) -> ApiError {
        ApiError::new(StatusCode::NOT_FOUND, message)
    }

    fn forbidden(message: impl Into<String>) -> ApiError {
        ApiError::new(StatusCode::FORBIDDEN, message)
    }

    /// `err` with `status`: a refusal of the run-action rule in the request's language, a problem
    /// the error was made as kept, anything else read by `Problem::of_error`.
    fn of(status: StatusCode, err: anyhow::Error) -> ApiError {
        let err = Arc::new(err);
        ApiError::worded(status, move |l| match err.downcast_ref::<crate::engine::record::ops::Why>() {
            Some(why) => Problem::refusal(why.text(l)),
            None => Problem::of_error(&err, l),
        })
    }

    /// What it says in `l`, with a fix the status gives where it was written without one.
    fn problem(&self, l: Lang) -> Problem {
        let p = (self.problem.0)(l);
        if !p.fix.is_empty() || p.owner != crate::base::problem::Owner::User {
            return p;
        }
        let fix = match self.status {
            StatusCode::NOT_FOUND => l.pick(
                "它可能刚被删掉或改了名字，刷新一下再看。",
                "It may have just been deleted or renamed; refresh and look again.",
            ),
            StatusCode::CONFLICT => l.pick(
                "它的状态刚变了，看一下最新的状态再试。",
                "Its state just changed; look at where it is now and try again.",
            ),
            _ => return p,
        };
        Problem { fix: fix.into(), ..p }
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(err: anyhow::Error) -> ApiError {
        ApiError::of(StatusCode::BAD_REQUEST, err)
    }
}

impl From<Problem> for ApiError {
    fn from(p: Problem) -> ApiError {
        ApiError::worded(StatusCode::BAD_REQUEST, move |_| p.clone())
    }
}

/// A run that is not there is 404, a state that does not allow the request 409, anything else 400.
impl From<Refused> for ApiError {
    fn from(refused: Refused) -> ApiError {
        match refused {
            Refused::NotFound => ApiError::worded(StatusCode::NOT_FOUND, |l| {
                Problem::refusal(l.pick("任务不存在", "The run does not exist"))
            }),
            Refused::Conflict(err) => ApiError::of(StatusCode::CONFLICT, err),
            Refused::Invalid(err) => err.into(),
        }
    }
}

/// The status alone, the problem left in the response's extensions for `word`.
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let mut r = self.status.into_response();
        r.extensions_mut().insert(self.problem);
        r
    }
}

/// Word a refused request in its language (`?lang=`, else the app's): the body is
/// `{"error": Problem, "message": "<the problem as one line>"}`, for clients that show only text.
async fn word(State(app): State<Arc<App>>, req: Request, next: Next) -> Response {
    let asked = axum::extract::Query::<std::collections::HashMap<String, String>>::try_from_uri(req.uri())
        .ok()
        .and_then(|q| q.0.get("lang").and_then(|l| Lang::parse(l)));
    let l = asked.unwrap_or_else(|| app.language());
    let mut resp = next.run(req).await;
    let Some(wordable) = resp.extensions_mut().remove::<Wordable>() else { return resp };
    let status = resp.status();
    let p = ApiError { status, problem: wordable }.problem(l);
    let (mut parts, _) = resp.into_parts();
    let body = json!({ "message": p.line(), "error": p }).to_string();
    parts.headers.insert(header::CONTENT_TYPE, header::HeaderValue::from_static("application/json"));
    parts.headers.remove(header::CONTENT_LENGTH);
    Response::from_parts(parts, axum::body::Body::from(body))
}

type ApiResult = Result<Response, ApiError>;

/// `work` on a thread meant for blocking work: reading SQLite and working out a run's view or its
/// ledger take milliseconds to tens of them, and done on the async workers they held up every other
/// request (the event streams, the app's other reads) meanwhile.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(work).await.map_err(|e| ApiError::from(anyhow::Error::from(e)))?
}

/// `v` as the JSON body of a 200 response.
fn reply(v: impl serde::Serialize) -> ApiResult {
    Ok(Json(v).into_response())
}

/// The body of a request that changed something and has nothing else to say.
fn ok() -> ApiResult {
    reply(json!({ "ok": true }))
}

/// A request from a program on this machine rather than a web page: the Host is a loopback name
/// (a page that rebinds its own domain to 127.0.0.1 still sends that domain), there is no `Origin`
/// or `Sec-Fetch-Site` (browsers add them to a page's requests; the app sends neither), and it
/// carries the local token (`App::local_token`) in `Authorization: Bearer`, which only programs that
/// read it from Janus home have: the app and the `janus` command, not an agent that runs `curl`.
/// Such a request needs no device cookie (`devices::guard`), and only it may do what decides who
/// gets in or what agents reach (`app_only`).
// @project-doc docs/operations/20261206-security_network.md#local_token
fn from_local_app(headers: &HeaderMap, token: &str) -> bool {
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok()).unwrap_or("");
    let name = if host.starts_with('[') {
        host.split(']').next().map(|h| format!("{h}]")).unwrap_or_default()
    } else {
        host.split(':').next().unwrap_or("").to_string()
    };
    let bearer = headers
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer "))
        .unwrap_or("");
    matches!(name.as_str(), "127.0.0.1" | "localhost" | "[::1]")
        && !headers.contains_key(header::ORIGIN)
        && !headers.contains_key("sec-fetch-site")
        && same_secret(bearer.trim(), token)
}

/// Whether `given` is `secret`, in time that does not depend on where they differ. An empty
/// secret matches nothing.
pub(super) fn same_secret(given: &str, secret: &str) -> bool {
    !secret.is_empty()
        && given.len() == secret.len()
        && given.bytes().zip(secret.bytes()).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0
}

/// The language a request asks the service to write in: `?lang=zh|en`, the app's language
/// (`PUT /api/language`) without it. An unknown one is refused with 400, at every route alike.
pub(crate) struct Wording(pub crate::base::lang::Lang);

impl axum::extract::FromRequestParts<Arc<App>> for Wording {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut axum::http::request::Parts, app: &Arc<App>) -> Result<Self, ApiError> {
        #[derive(serde::Deserialize)]
        struct Asked {
            lang: Option<String>,
        }
        let Params(asked) = Params::<Asked>::from_request_parts(parts, app).await?;
        match asked.lang {
            None => Ok(Wording(app.language())),
            Some(l) => crate::base::lang::Lang::parse(&l)
                .map(Wording)
                .ok_or_else(|| ApiError::bad_request(format!("未知的语言：{l}"))),
        }
    }
}

/// A request's JSON body. One that is not JSON, or not the shape the route reads, is refused with
/// 400 and a message like every other refusal, not axum's English 415 or 422. `Option<Body<T>>`
/// is `None` when the request has no body type at all.
pub(crate) struct Body<T>(pub T);

impl<T: serde::de::DeserializeOwned, S: Send + Sync> axum::extract::FromRequest<S> for Body<T> {
    type Rejection = ApiError;

    async fn from_request(req: Request, state: &S) -> Result<Self, ApiError> {
        Json::<T>::from_request(req, state).await.map(|Json(v)| Body(v)).map_err(body_refused)
    }
}

impl<T: serde::de::DeserializeOwned, S: Send + Sync> axum::extract::OptionalFromRequest<S> for Body<T> {
    type Rejection = ApiError;

    async fn from_request(req: Request, state: &S) -> Result<Option<Self>, ApiError> {
        <Json<T> as axum::extract::OptionalFromRequest<S>>::from_request(req, state)
            .await
            .map(|b| b.map(|Json(v)| Body(v)))
            .map_err(body_refused)
    }
}

/// A body the route cannot read: the client sent what the service does not take, which no
/// person did, so it is said as Janus's fault, with a way to report it.
fn body_refused(r: axum::extract::rejection::JsonRejection) -> ApiError {
    use axum::extract::rejection::JsonRejection as R;
    let said = match r {
        R::MissingJsonContentType(_) => "请求体要是 JSON（Content-Type: application/json）".to_string(),
        R::JsonSyntaxError(_) => format!("请求体不是合法的 JSON：{}", detail(&r.body_text())),
        R::JsonDataError(_) => format!("请求体的内容不对：{}", detail(&r.body_text())),
        _ => format!("读不到请求体：{}", detail(&r.body_text())),
    };
    client_fault(said)
}

/// A request no person could have made wrong (a body or query of the wrong shape): `said` as the
/// title, owned by Janus.
fn client_fault(said: String) -> ApiError {
    ApiError::worded(StatusCode::BAD_REQUEST, move |l| Problem::janus(said.clone(), "", l))
}

/// A route's query parameters. Ones that are missing or not the shape the route reads are refused
/// with 400 and a message like every other refusal.
pub(crate) struct Params<T>(pub T);

impl<T: serde::de::DeserializeOwned, S: Send + Sync> axum::extract::FromRequestParts<S> for Params<T> {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut axum::http::request::Parts, _: &S) -> Result<Self, ApiError> {
        axum::extract::Query::<T>::try_from_uri(&parts.uri)
            .map(|q| Params(q.0))
            .map_err(|r| client_fault(format!("查询参数不对：{}", detail(&r.body_text()))))
    }
}

/// What serde said was wrong, without the English sentence axum puts before it.
fn detail(text: &str) -> &str {
    ["into the target type: ", "query string: ", "JSON body: "]
        .iter()
        .find_map(|p| text.split_once(p).map(|(_, rest)| rest))
        .unwrap_or(text)
}

/// Which listener a request came in on: this Mac's own address, or the local network's while the
/// person lets phones reach Janus (`lan`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Via {
    Local,
    Lan,
}

/// Who a request is from, as `devices::guard` found: the app on this Mac (`from_local_app`, over
/// the loopback listener from a loopback address), or a paired device.
#[derive(Clone, Debug, PartialEq)]
pub enum Client {
    App,
    Device(String),
}

/// Refuse to any other client, paired devices too, what only the app on this Mac may do: make a
/// pairing code, unpair, turn phone access on or off, read or change what of the home folder agents
/// reach, the steward. A route is the app's where the router says so
/// (`route_layer(from_fn_with_state("<what>", app_only))`), never by a check inside its handler.
// @project-doc docs/operations/20261206-security_network.md#paired_devices
async fn app_only(
    State(what): State<&'static str>,
    Extension(client): Extension<Client>,
    req: Request,
    next: Next,
) -> Response {
    match client {
        Client::App => next.run(req).await,
        Client::Device(_) => ApiError::forbidden(format!("{what}只给本机的 Janus 应用")).into_response(),
    }
}

/// A record's routes answer only under its owner's prefix: a Solo's id under `/api/runs/` (and
/// a goal run's under `/api/solos/`) is not found there, as an id that does not exist.
// @project-doc docs/interfaces/20261213-http_api_routes.md#routes
async fn owned_by(
    State((app, owner)): State<(Arc<App>, LogOwner)>,
    params: RawPathParams,
    req: Request,
    next: Next,
) -> Response {
    let id = params.iter().find(|(name, _)| *name == "id").map_or("", |(_, v)| v);
    match app.db.record(id) {
        Ok(Some(r)) if r.kind.owner() == owner => next.run(req).await,
        Ok(_) => ApiError::from(Refused::NotFound).into_response(),
        Err(e) => ApiError::from(e).into_response(),
    }
}

/// The pages of a goal run (`/api/runs/{id}/…`) and of a Solo (`/api/solos/{id}/…`): one
/// implementation, each prefix serving only its own records (`owned_by`). A chat's proposals are
/// a Solo's too. (The MCP servers and the Artifact pages name the owner in their path, `{owner}`,
/// and check it against the session or the record they open.)
fn records(app: &Arc<App>) -> Router<Arc<App>> {
    let owned = |owner| from_fn_with_state((app.clone(), owner), owned_by);
    // Only the app asks for a page's address: refused to anyone else before the owner is checked,
    // so whether the record exists is not told either.
    let link = |owner| {
        get(artifacts::link).route_layer(owned(owner)).route_layer(from_fn_with_state("Artifact 的地址", app_only))
    };
    let runs = Router::new()
        .route("/api/runs/{id}", get(records::get).delete(records::remove))
        .route("/api/runs/{id}/stream", get(streams::record))
        .route("/api/runs/{id}/suggest", get(views::suggest))
        .route("/api/runs/{id}/resources", get(views::resources))
        .route("/api/runs/{id}/doc", get(files::doc))
        .route("/api/runs/{id}/doc/asset", get(files::doc_asset))
        .route("/api/runs/{id}/image", get(files::image))
        .route("/api/runs/{id}/diff", get(files::diff))
        .route("/api/runs/{id}/diff/message", post(files::review_message))
        .route("/api/runs/{id}/actions", post(records::action))
        .route("/api/runs/{id}/export", get(records::export))
        .route("/api/runs/{id}/usage", get(records::usage))
        .route("/api/runs/{id}/view", get(views::view))
        .route("/api/runs/{id}/drawn", get(views::drawn))
        .route_layer(owned(LogOwner::Run));
    let solos = Router::new()
        .route("/api/solos/{id}", get(records::get).delete(records::remove))
        .route("/api/solos/{id}/stream", get(streams::record))
        .route("/api/solos/{id}/suggest", get(views::suggest))
        .route("/api/solos/{id}/resources", get(views::resources))
        .route("/api/solos/{id}/doc", get(files::doc))
        .route("/api/solos/{id}/doc/asset", get(files::doc_asset))
        .route("/api/solos/{id}/image", get(files::image))
        .route("/api/solos/{id}/diff", get(files::diff))
        .route("/api/solos/{id}/diff/message", post(files::review_message))
        .route("/api/solos/{id}/actions", post(records::action))
        .route("/api/solos/{id}/export", get(records::export))
        .route("/api/solos/{id}/usage", get(records::usage))
        .route("/api/solos/{id}/view", get(views::view))
        .route("/api/solos/{id}/drawn", get(views::drawn))
        .route("/api/chats/{id}/proposal", get(records::proposal).post(records::create_proposed))
        .route("/api/chats/{id}/proposal/decline", post(records::decline_proposed))
        .route_layer(owned(LogOwner::Solo));
    runs.merge(solos)
        .route("/api/runs/{id}/artifacts/{artifact}/{version}/link", link(LogOwner::Run))
        .route("/api/solos/{id}/artifacts/{artifact}/{version}/link", link(LogOwner::Solo))
}

/// Every route Janus serves on listener `via`, each request through `devices::guard`.
// @project-doc docs/interfaces/20261213-http_api_routes.md#routes
pub fn router(app: Arc<App>, via: Via) -> Router {
    if via == Via::Local {
        // The app and the `janus` command read it from Janus home before their first request.
        crate::base::config::logged(app.local_token().map(drop), "local token not made");
    }
    Router::new()
        .route("/api/devices", get(devices::list))
        .route("/api/devices/pairing", post(devices::pairing).route_layer(from_fn_with_state("配对码", app_only)))
        .route("/api/devices/claim", post(devices::claim))
        .route("/api/devices/me", get(devices::me))
        .route("/api/devices/{id}", delete(devices::revoke).route_layer(from_fn_with_state("取消配对", app_only)))
        .route(
            "/api/phone-access",
            get(devices::phone_access)
                .merge(put(devices::save_phone_access).route_layer(from_fn_with_state("手机访问的开关", app_only))),
        )
        .route("/api/meta", get(setup::meta))
        .route("/api/teams/inspect", get(setup::inspect))
        .route("/api/agents/local-config", get(setup::local_config))
        .route("/api/runtimes", get(setup::runtimes))
        .route("/api/runtimes/{id}/{action}", post(setup::runtime_action))
        .route("/api/runtimes/{id}/log", get(files::runtime_log))
        .route("/api/library", get(library::library))
        .route("/api/library/resources/{id}", get(library::resource).delete(library::delete_resource))
        .route("/api/library/resources/{id}/refresh", post(library::refresh_resource))
        .route("/api/library/skills", post(library::create_skill))
        .route("/api/library/skills/scan", post(library::scan_skill_folder))
        .route("/api/library/skills/import", post(library::import_skill))
        .route("/api/library/skills/{id}", put(library::edit_skill))
        .route("/api/library/mcp", post(library::create_mcp))
        .route("/api/library/code-mode", put(library::save_code_mode))
        .route("/api/library/settings", put(library::save_settings))
        .route("/api/library/mcp/import", post(library::import_mcp))
        .route("/api/library/mcp/draft", post(library::edit_mcp_draft))
        .route("/api/library/recommended", get(library::recommended))
        .route("/api/library/recommended/add", post(library::add_recommended))
        .route("/api/library/mcp/{id}", put(library::edit_mcp))
        .route("/api/library/mcp/{id}/warm", post(library::warm_mcp))
        .route("/api/library/mcp/{id}/draft", get(library::mcp_draft))
        .route("/api/library/sources", post(library::add_source))
        .route("/api/library/sources/check", post(library::check_sources))
        .route("/api/library/sources/{id}", delete(library::delete_source))
        .route("/api/library/sources/{id}/import", post(library::import_from_source))
        .route("/api/library/sources/{id}/update", post(library::update_source))
        .route("/api/agents/new-id", get(setup::suggest_id))
        .route("/api/agents/env-template", post(setup::env_template))
        .route("/api/employees/draft", post(setup::employee_draft))
        .route(
            "/api/host-env",
            get(setup::host_env).put(setup::save_host_env).route_layer(from_fn_with_state("本机环境", app_only)),
        )
        .route("/api/feedback/logs", post(feedback::logs).route_layer(from_fn_with_state("问题的日志", app_only)))
        .route("/api/language", get(setup::language).put(setup::save_language))
        .route("/api/time-zone", get(setup::time_zone).put(setup::save_time_zone))
        .route("/api/host-env/try", post(setup::try_host_command).route_layer(from_fn_with_state("试命令", app_only)))
        .route("/api/setup", get(setup::setup))
        .route("/api/setup-status", get(setup::status).route_layer(from_fn_with_state("命令行看到的设置", app_only)))
        .route("/api/setup/{kind}", post(setup::save))
        .route("/api/setup/{kind}/{id}", delete(setup::remove))
        .route("/api/employees/{id}/seed", post(setup::seed_choice))
        .route("/api/employees/{id}/file", get(setup::employee_file))
        .route("/api/employee-groups/rename", post(setup::rename_employee_group))
        .route("/api/employee-groups/bind", post(setup::bind_employee_group))
        .route("/api/employees/{id}/bind", post(setup::bind_employee))
        .route("/api/agents/{id}/check", post(setup::check_agent))
        .route("/api/agents/{id}/env", get(setup::agent_env))
        .route(
            "/api/employees/{id}/avatar",
            get(setup::employee_avatar).put(setup::set_employee_avatar).delete(setup::remove_employee_avatar),
        )
        .route("/api/agents/{id}/login", post(setup::login_agent))
        .route("/api/employees/stats", get(setup::employee_stats))
        .route("/api/usage", get(usage::usage))
        .route("/api/prices/sync", post(usage::sync_prices))
        .route("/api/runs", get(records::list).post(records::create))
        .route("/api/solos", get(records::list_solos))
        .route("/api/chats", post(records::create_chat))
        .route("/api/chats/draft", post(records::chat_draft))
        .route("/api/chats/projects", get(records::chat_projects))
        .route("/api/chats/project", get(records::chat_project))
        .route("/api/loops", get(loops::list))
        .route("/api/loops/schedule", get(loops::schedule))
        .route("/api/teams/{id}/shared-context/draft", post(setup::shared_context_draft))
        .route("/api/teams/{id}/loops", post(loops::create))
        .route("/api/loops/{id}", put(loops::update).delete(loops::remove))
        .route("/api/loops/{id}/{action}", post(loops::act))
        .route("/api/teams/{id}/memories", get(memory::list))
        .route("/api/teams/{id}/memories/consolidate", post(memory::consolidate))
        .route("/api/memories/{id}", put(memory::update).delete(memory::remove))
        .route("/api/memories/{id}/history", get(memory::history))
        .route("/api/memories/{id}/restore", post(memory::restore))
        .route("/api/memories/consolidations/{solo}", get(memory::changes))
        .route("/api/memories/consolidations/{solo}/undo", post(memory::undo))
        .route("/api/runs/preflight", get(records::preflight))
        .route("/api/runs/teams", get(records::teams))
        .route("/api/stream", get(streams::all))
        .route("/api/inbox", get(views::inbox))
        .route("/api/inbox/marks", post(views::mark))
        .merge(records(&app))
        .route("/artifact/{owner}/{id}/{artifact}/{version}/{token}/", get(artifacts::shell).post(artifacts::comments))
        .route("/artifact/{owner}/{id}/{artifact}/{version}/{token}/{*path}", get(artifacts::page))
        .route("/mcp/{owner}/{id}/{token}/lead", post(streams::lead_board).get(streams::no_stream))
        .route("/mcp/{owner}/{id}/{token}/subtask/{subtask}", post(streams::subtask_board).get(streams::no_stream))
        .route("/mcp/{owner}/{id}/{token}/lead/tools", post(streams::lead_tools).get(streams::no_stream))
        .route(
            "/mcp/{owner}/{id}/{token}/subtask/{subtask}/tools",
            post(streams::subtask_tools).get(streams::no_stream),
        )
        // Every other path is the web client: its files, or its page.
        .fallback(web::serve)
        // Goals and messages carry pasted images as base64 (10 images of up to 10 MB each).
        .merge(steward::routes())
        .layer(axum::extract::DefaultBodyLimit::max(160 * 1024 * 1024))
        .layer(axum::middleware::from_fn_with_state((app.clone(), via), devices::guard))
        .layer(from_fn_with_state(app.clone(), word))
        .with_state(app)
}

/// A client that asks as the app on this Mac asks: with the local token, read from Janus home.
/// The content type a file is served with, by its name: an Artifact's page and the Web client.
fn content_type(path: &std::path::Path) -> &'static str {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" | "map" => "application/json",
        "txt" | "md" => "text/plain; charset=utf-8",
        "csv" => "text/csv; charset=utf-8",
        "xml" => "application/xml",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "wasm" => "application/wasm",
        "mp3" => "audio/mpeg",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "pdf" => "application/pdf",
        "webmanifest" => "application/manifest+json",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
pub(crate) fn as_this_mac(layout: &crate::base::layout::Layout) -> reqwest::Client {
    let token = std::fs::read_to_string(layout.local_token()).expect("the local token is made when Janus serves");
    let mut headers = HeaderMap::new();
    headers.insert(header::AUTHORIZATION, format!("Bearer {}", token.trim()).parse().unwrap());
    reqwest::Client::builder().no_proxy().default_headers(headers).build().unwrap()
}

#[cfg(test)]
mod tests {
    use axum::http::{HeaderMap, HeaderValue};

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for (k, v) in pairs {
            h.insert(*k, HeaderValue::from_static(v));
        }
        h
    }

    /// A file is served as its extension says, whatever its case; one Janus does not know goes as
    /// bytes, so a browser does not guess.
    #[test]
    fn files_are_served_as_their_extension_says() {
        let served = |name: &str| super::content_type(std::path::Path::new(name));
        let kinds = [
            ("index.html", "text/html; charset=utf-8"),
            ("PAGE.HTM", "text/html; charset=utf-8"),
            ("a.css", "text/css; charset=utf-8"),
            ("a.js", "text/javascript; charset=utf-8"),
            ("a.mjs", "text/javascript; charset=utf-8"),
            ("a.json", "application/json"),
            ("a.js.map", "application/json"),
            ("a.txt", "text/plain; charset=utf-8"),
            ("a.md", "text/plain; charset=utf-8"),
            ("a.csv", "text/csv; charset=utf-8"),
            ("a.xml", "application/xml"),
            ("a.svg", "image/svg+xml"),
            ("a.png", "image/png"),
            ("a.jpg", "image/jpeg"),
            ("a.jpeg", "image/jpeg"),
            ("a.gif", "image/gif"),
            ("a.webp", "image/webp"),
            ("favicon.ico", "image/x-icon"),
            ("a.woff", "font/woff"),
            ("a.woff2", "font/woff2"),
            ("a.ttf", "font/ttf"),
            ("a.otf", "font/otf"),
            ("a.wasm", "application/wasm"),
            ("a.mp3", "audio/mpeg"),
            ("a.mp4", "video/mp4"),
            ("a.webm", "video/webm"),
            ("a.pdf", "application/pdf"),
            ("manifest.webmanifest", "application/manifest+json"),
            ("a.exe", "application/octet-stream"),
            ("README", "application/octet-stream"),
        ];
        for (name, kind) in kinds {
            assert_eq!(served(name), kind, "{name}");
        }
    }

    /// The app on this machine is told apart from a web page, from a page that rebinds its own
    /// domain to the loopback address, and from a program without the local token.
    #[test]
    fn the_local_app_is_told_apart_from_a_page() {
        let token = "ab".repeat(32);
        let bearer: &'static str = Box::leak(format!("Bearer {token}").into_boxed_str());
        let app = |host: &'static str| headers(&[("host", host), ("authorization", bearer)]);
        for host in ["127.0.0.1:7878", "localhost:7878", "[::1]:7878", "127.0.0.1"] {
            assert!(super::from_local_app(&app(host), &token), "{host}");
        }
        assert!(!super::from_local_app(&headers(&[("host", "127.0.0.1:7878")]), &token), "no token");
        let other = headers(&[("host", "127.0.0.1:7878"), ("authorization", "Bearer 0123")]);
        assert!(!super::from_local_app(&other, &token), "another token");
        assert!(!super::from_local_app(&app("127.0.0.1:7878"), ""), "no token made");
        assert!(!super::from_local_app(&app("evil.example:7878"), &token), "a rebound domain");
        assert!(!super::from_local_app(&app("127.0.0.1.evil.example"), &token));
        let mut page = app("127.0.0.1:7878");
        page.insert("origin", HeaderValue::from_static("https://evil.example"));
        assert!(!super::from_local_app(&page, &token));
        let mut page = app("127.0.0.1:7878");
        page.insert("sec-fetch-site", HeaderValue::from_static("same-origin"));
        assert!(!super::from_local_app(&page, &token));
        assert!(!super::from_local_app(&HeaderMap::new(), &token), "no Host");
    }

    /// A missing run is 404, a run whose state does not allow the request 409, anything else 400;
    /// the words stay as `App` wrote them, a refusal of the run-action rule in the asked language.
    #[test]
    fn refusals_keep_their_status_and_message() {
        use super::{ApiError, Lang, Refused};
        use axum::http::StatusCode;
        let answer = |r: Refused, l: Lang| {
            let e = ApiError::from(r);
            (e.status, e.problem(l).title)
        };
        assert_eq!(answer(Refused::NotFound, Lang::Zh), (StatusCode::NOT_FOUND, "任务不存在".into()));
        assert_eq!(answer(Refused::NotFound, Lang::En), (StatusCode::NOT_FOUND, "The run does not exist".into()));
        let busy = Refused::Conflict(anyhow::anyhow!("还在进行"));
        assert_eq!(answer(busy, Lang::Zh), (StatusCode::CONFLICT, "还在进行".into()));
        let queued = crate::team::run::model::ops::GoalWhy::Queued;
        let why = Refused::from(crate::engine::record::ops::Why::from(queued));
        let (status, title) = answer(why, Lang::En);
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(title, crate::engine::record::ops::Reason::text(&queued, Lang::En));
        let invalid = Refused::Invalid(anyhow::anyhow!("没有这个子任务").context("重试失败"));
        let e = ApiError::from(invalid);
        let p = e.problem(Lang::Zh);
        assert_eq!((e.status, p.title.as_str()), (StatusCode::BAD_REQUEST, "重试失败"));
        assert!(p.detail.contains("没有这个子任务"));
        assert!(!ApiError::not_found("记忆 n1 不存在").problem(Lang::Zh).fix.is_empty(), "a 404 says what to do");
    }

    /// What a refused request says, read as the clients read it.
    async fn said(r: reqwest::Response) -> (reqwest::StatusCode, String) {
        let status = r.status();
        let text = r.text().await.unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
        match v["message"].as_str() {
            Some(m) if v["error"]["title"].is_string() => (status, m.to_string()),
            _ => (status, text),
        }
    }

    /// `?lang=` is read the same way at every route: zh and en are written in, anything else is
    /// refused with 400, whether the route reads or takes a body.
    /// A test app served on loopback; its base URL and a client that reaches it as the local app.
    async fn serve_local(name: &str) -> (String, reqwest::Client) {
        let app = crate::app::test_app(&crate::base::scratch::dir(name));
        let layout = app.cfg.layout.clone();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let service =
            super::router(app, super::Via::Local).into_make_service_with_connect_info::<std::net::SocketAddr>();
        tokio::spawn(async move {
            let _ = axum::serve(listener, service).await;
        });
        (base, super::as_this_mac(&layout))
    }

    #[tokio::test]
    async fn every_route_reads_the_language_one_way() {
        let (base, http) = serve_local("http-lang").await;
        let get = |q: &str| http.get(format!("{base}/api/inbox{q}")).send();
        assert_eq!(get("").await.unwrap().status(), reqwest::StatusCode::OK);
        assert_eq!(get("?lang=en").await.unwrap().status(), reqwest::StatusCode::OK);
        let refused = said(get("?lang=fr").await.unwrap()).await;
        assert_eq!(refused, (reqwest::StatusCode::BAD_REQUEST, "未知的语言：fr".into()));
        let post = |q: &str| {
            http.post(format!("{base}/api/library/mcp/draft{q}"))
                .header("content-type", "application/json")
                .body("{}")
                .send()
        };
        assert_eq!(post("?lang=en").await.unwrap().status(), reqwest::StatusCode::OK);
        assert_eq!(post("?lang=fr").await.unwrap().status(), reqwest::StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn a_word_that_names_no_choice_is_refused_by_name() {
        let (base, http) = serve_local("http-words").await;
        let (status, text) = said(http.post(format!("{base}/api/loops/l1/nap")).send().await.unwrap()).await;
        assert_eq!(status, reqwest::StatusCode::NOT_FOUND);
        assert!(text.starts_with("没有这个操作：nap"), "{text}");
        let add = |body: &'static str| {
            http.post(format!("{base}/api/library/recommended/add"))
                .header("content-type", "application/json")
                .body(body)
                .send()
        };
        let (status, text) = said(add(r#"{"kind":"plugin","id":"x"}"#).await.unwrap()).await;
        assert_eq!(status, reqwest::StatusCode::BAD_REQUEST);
        assert!(text.contains("unknown variant `plugin`, expected `skill` or `mcp`"), "{text}");
        // A recommendation without its id is a body the route cannot read, not one that does not
        // exist.
        let (status, text) = said(add(r#"{"kind":"skill"}"#).await.unwrap()).await;
        assert_eq!(status, reqwest::StatusCode::BAD_REQUEST);
        assert!(text.contains("missing field `id`"), "{text}");
        let year = said(http.get(format!("{base}/api/usage?period=year")).send().await.unwrap()).await;
        assert_eq!(year, (reqwest::StatusCode::BAD_REQUEST, "没有这个区间：year".into()));
        let week = http.get(format!("{base}/api/usage?period=week")).send().await.unwrap();
        assert_eq!(week.status(), reqwest::StatusCode::OK);
    }

    #[tokio::test]
    async fn a_body_or_query_the_route_cannot_read_is_refused_in_words() {
        let (base, http) = serve_local("http-body").await;
        let mark = |ty: &'static str, body: &'static str| {
            http.post(format!("{base}/api/inbox/marks")).header("content-type", ty).body(body).send()
        };
        let refused = said;
        let (status, text) = refused(mark("application/json", "{").await.unwrap()).await;
        assert_eq!(status, reqwest::StatusCode::BAD_REQUEST);
        assert!(text.starts_with("请求体不是合法的 JSON："), "{text}");
        let (status, text) = refused(mark("application/json", r#"{"key": 1}"#).await.unwrap()).await;
        assert_eq!(status, reqwest::StatusCode::BAD_REQUEST);
        assert!(text.starts_with("请求体的内容不对：key: invalid type"), "{text}");
        let (status, text) = refused(mark("text/plain", r#"{"key": "k"}"#).await.unwrap()).await;
        assert_eq!(status, reqwest::StatusCode::BAD_REQUEST);
        assert!(text.starts_with("请求体要是 JSON（Content-Type: application/json）：这不是你做错了什么"), "{text}");
        let (status, text) = refused(http.get(format!("{base}/api/usage")).send().await.unwrap()).await;
        assert_eq!(status, reqwest::StatusCode::BAD_REQUEST);
        assert!(text.starts_with("查询参数不对：missing field `period`"), "{text}");
        let ok = mark("application/json", r#"{"key": "k"}"#).await.unwrap();
        assert_eq!(ok.status(), reqwest::StatusCode::OK);
        // A field of the wrong type is refused, not read as if it were left out.
        let env = |body: &'static str| {
            http.post(format!("{base}/api/agents/env-template"))
                .header("content-type", "application/json")
                .body(body)
                .send()
        };
        let (status, text) = refused(env(r#"{"text": 5, "kind": "claude", "auth": "apikey"}"#).await.unwrap()).await;
        assert_eq!(status, reqwest::StatusCode::BAD_REQUEST);
        assert!(text.starts_with("请求体的内容不对：text: invalid type"), "{text}");
        let (status, text) = refused(env(r#"{"kind": "claude", "auth": "apikey"}"#).await.unwrap()).await;
        assert_eq!(status, reqwest::StatusCode::OK, "{text}");
    }
}
