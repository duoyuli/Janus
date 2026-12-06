//! The HTTP API the app talks to, and the MCP endpoints the agents' sessions reach. Handlers only
//! translate between HTTP and `App`: they read the request, call one `App` method and shape its
//! answer. Every failure is an `ApiError`, a status with a message meant to be shown as it is.
//!
//! The routes are grouped by what they serve: `setup` (agents, roles, workspaces, adapters),
//! `library`, `runs` (runs, chats, usage, files) and `streams` (event streams and MCP).

use crate::orchestrator::{App, Refused};
use axum::extract::{Extension, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use serde_json::json;
use std::sync::Arc;

mod devices;
mod files;
pub mod lan;
mod library;
mod loops;
mod memory;
mod runs;
mod setup;
mod steward;
mod streams;
pub(crate) use streams::{ConnectionNotice, StreamEvent};
mod views;
mod web;

/// A refused request: its status and a message in the person's words
/// (`docs/interfaces/20261031-http_api.md#errors`). Any `anyhow::Error` becomes a 400 with its
/// whole chain, so a handler can use `?` on what `App` returns.
#[derive(Debug)]
pub struct ApiError {
    status: StatusCode,
    message: String,
}

impl ApiError {
    fn new(status: StatusCode, message: impl Into<String>) -> ApiError {
        ApiError { status, message: message.into() }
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
}

impl From<anyhow::Error> for ApiError {
    fn from(err: anyhow::Error) -> ApiError {
        ApiError::bad_request(format!("{err:#}"))
    }
}

/// A run that is not there is 404, a state that does not allow the request 409, anything else 400.
impl From<Refused> for ApiError {
    fn from(refused: Refused) -> ApiError {
        match refused {
            Refused::NotFound => ApiError::not_found("任务不存在"),
            Refused::Conflict(why) => ApiError::new(StatusCode::CONFLICT, why),
            Refused::Invalid(err) => err.into(),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, self.message).into_response()
    }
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
fn same_secret(given: &str, secret: &str) -> bool {
    !secret.is_empty()
        && given.len() == secret.len()
        && given.bytes().zip(secret.bytes()).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0
}

/// The language a request asks the service to write in: `?lang=zh|en`, the app's language
/// (`PUT /api/language`) without it. An unknown one is refused with 400, at every route alike.
pub(crate) struct Wording(pub crate::lang::Lang);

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
            Some(l) => crate::lang::Lang::parse(&l)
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

fn body_refused(r: axum::extract::rejection::JsonRejection) -> ApiError {
    use axum::extract::rejection::JsonRejection as R;
    ApiError::bad_request(match r {
        R::MissingJsonContentType(_) => "请求体要是 JSON（Content-Type: application/json）".to_string(),
        R::JsonSyntaxError(_) => format!("请求体不是合法的 JSON：{}", detail(&r.body_text())),
        R::JsonDataError(_) => format!("请求体的内容不对：{}", detail(&r.body_text())),
        _ => format!("读不到请求体：{}", detail(&r.body_text())),
    })
}

/// A route's query parameters. Ones that are missing or not the shape the route reads are refused
/// with 400 and a message like every other refusal.
pub(crate) struct Params<T>(pub T);

impl<T: serde::de::DeserializeOwned, S: Send + Sync> axum::extract::FromRequestParts<S> for Params<T> {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut axum::http::request::Parts, _: &S) -> Result<Self, ApiError> {
        axum::extract::Query::<T>::try_from_uri(&parts.uri)
            .map(|q| Params(q.0))
            .map_err(|r| ApiError::bad_request(format!("查询参数不对：{}", detail(&r.body_text()))))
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

/// Every route Janus serves on listener `via`, each request through `devices::guard`.
// @project-doc docs/interfaces/20261031-http_api.md#routes
pub fn router(app: Arc<App>, via: Via) -> Router {
    if via == Via::Local {
        // The app and the `janus` command read it from Janus home before their first request.
        crate::config::logged(app.local_token().map(drop), "local token not made");
    }
    Router::new()
        .route("/api/devices", get(devices::list))
        .route("/api/devices/pairing", post(devices::pairing).route_layer(from_fn_with_state("配对码", app_only)))
        .route("/api/devices/claim", post(devices::claim))
        .route("/api/devices/me", get(devices::me))
        .route("/api/devices/{id}", delete(devices::revoke).route_layer(from_fn_with_state("取消配对", app_only)))
        .route(
            "/api/lan-access",
            get(devices::lan_access)
                .merge(put(devices::save_lan_access).route_layer(from_fn_with_state("手机访问的开关", app_only))),
        )
        .route("/api/meta", get(setup::meta))
        .route("/api/inspect", get(setup::inspect))
        .route("/api/local-config", get(setup::local_preview))
        .route("/api/adapters", get(setup::adapters))
        .route("/api/adapters/{id}/{action}", post(setup::adapter_action))
        .route("/api/adapters/{id}/log", get(files::adapter_log))
        .route("/api/library", get(library::library))
        .route("/api/library/items/{id}", get(library::item).delete(library::delete_item))
        .route("/api/library/items/{id}/refresh", post(library::refresh_item))
        .route("/api/library/skills", post(library::create_skill))
        .route("/api/library/skills/scan", post(library::scan_skill_folder))
        .route("/api/library/skills/import", post(library::import_skill))
        .route("/api/library/skills/{id}", put(library::edit_skill))
        .route("/api/library/mcp", post(library::create_mcp))
        .route("/api/library/router", put(library::save_router))
        .route("/api/library/settings", put(library::save_settings))
        .route("/api/library/mcp/import", post(library::import_mcp))
        .route("/api/library/mcp/draft", post(library::edit_mcp_draft))
        .route("/api/library/picks", get(library::picks))
        .route("/api/library/picks/add", post(library::add_pick))
        .route("/api/library/mcp/{id}", put(library::edit_mcp))
        .route("/api/library/mcp/{id}/warm", post(library::warm_mcp))
        .route("/api/library/mcp/{id}/values", get(library::mcp_values))
        .route("/api/library/mcp/{id}/draft", get(library::mcp_draft))
        .route("/api/library/sources", post(library::add_source))
        .route("/api/library/sources/check", post(library::check_sources))
        .route("/api/library/sources/{id}", delete(library::delete_source))
        .route("/api/library/sources/{id}/import", post(library::import_from_source))
        .route("/api/library/sources/{id}/update", post(library::update_source))
        .route("/api/agent-id", get(setup::suggest_id))
        .route("/api/agent-env/template", post(setup::env_template))
        .route("/api/roles/draft", post(setup::role_draft))
        .route(
            "/api/host-env",
            get(setup::host_env).put(setup::save_host_env).route_layer(from_fn_with_state("本机环境", app_only)),
        )
        .route("/api/language", get(setup::language).put(setup::save_language))
        .route("/api/time-zone", get(setup::time_zone).put(setup::save_time_zone))
        .route("/api/host-env/try", post(setup::try_host_command).route_layer(from_fn_with_state("试命令", app_only)))
        .route("/api/setup", get(setup::setup))
        .route("/api/setup-status", get(setup::status).route_layer(from_fn_with_state("命令行看到的设置", app_only)))
        .route("/api/setup/{kind}", post(setup::save))
        .route("/api/setup/{kind}/{id}", delete(setup::remove))
        .route("/api/roles/{id}/seed", post(setup::seed_choice))
        .route("/api/roles/{id}/file", get(setup::role_file))
        .route("/api/role-groups/rename", post(setup::rename_role_group))
        .route("/api/role-groups/bind", post(setup::bind_role_group))
        .route("/api/connections/{id}/test", post(setup::test_connection))
        .route("/api/connections/{id}/env", get(setup::connection_env))
        .route(
            "/api/roles/{id}/avatar",
            get(setup::role_avatar).put(setup::set_role_avatar).delete(setup::remove_role_avatar),
        )
        .route("/api/connections/{id}/login", post(setup::login_connection))
        .route("/api/stats/roles", get(setup::role_stats))
        .route("/api/usage/receipt", get(runs::usage_receipt))
        .route("/api/prices/sync", post(runs::sync_prices))
        .route("/api/runs", get(runs::list).post(runs::create))
        .route("/api/chats", post(runs::create_chat))
        .route("/api/chats/draft", post(runs::chat_draft))
        .route("/api/chats/folders", get(runs::chat_folders))
        .route("/api/chats/folder", get(runs::chat_folder))
        .route("/api/loops", get(loops::list))
        .route("/api/loops/schedule", get(loops::schedule))
        .route("/api/workspaces/{id}/brief/draft", post(setup::brief_draft))
        .route("/api/workspaces/{id}/loops", post(loops::create))
        .route("/api/loops/{id}", put(loops::update).delete(loops::remove))
        .route("/api/loops/{id}/{action}", post(loops::act))
        .route("/api/workspaces/{id}/memories", get(memory::list))
        .route("/api/workspaces/{id}/memories/consolidate", post(memory::consolidate))
        .route("/api/memories/{id}", put(memory::update).delete(memory::remove))
        .route("/api/memories/{id}/history", get(memory::history))
        .route("/api/memories/{id}/restore", post(memory::restore))
        .route("/api/memories/consolidations/{run}", get(memory::changes))
        .route("/api/memories/consolidations/{run}/undo", post(memory::undo))
        .route("/api/runs/preflight", get(runs::preflight))
        .route("/api/runs/workspaces", get(runs::workspaces))
        .route("/api/runs/{id}", get(runs::get).delete(runs::remove))
        .route("/api/runs/{id}/stream", get(streams::run))
        .route("/api/runs/{id}/suggest", get(views::suggest))
        .route("/api/runs/{id}/doc", get(files::doc))
        .route("/api/runs/{id}/doc/asset", get(files::doc_asset))
        .route("/api/runs/{id}/image", get(files::image))
        .route("/api/runs/{id}/diff", get(files::diff))
        .route("/api/runs/{id}/diff/message", post(files::review_message))
        .route("/api/stream", get(streams::all))
        .route("/api/runs/{id}/actions", post(runs::action))
        .route("/api/runs/{id}/export", get(runs::export))
        .route("/api/runs/{id}/usage", get(runs::usage))
        .route("/api/runs/{id}/view", get(views::run))
        .route("/api/runs/{id}/drawn", get(views::drawn))
        .route("/api/inbox", get(views::inbox))
        .route("/api/inbox/marks", post(views::mark))
        .route("/api/runs/{id}/proposal", get(runs::proposal).post(runs::create_proposed))
        .route("/api/runs/{id}/proposal/decline", post(runs::decline_proposed))
        .route("/mcp/{run}/{token}/lead", post(streams::lead_board).get(streams::no_stream))
        .route("/mcp/{run}/{token}/task/{task}", post(streams::task_board).get(streams::no_stream))
        .route("/mcp/{run}/{token}/lead/tools", post(streams::lead_tools).get(streams::no_stream))
        .route("/mcp/{run}/{token}/task/{task}/tools", post(streams::task_tools).get(streams::no_stream))
        // Every other path is the web client: its files, or its page.
        .fallback(web::serve)
        // Goals and messages carry pasted images as base64 (10 images of up to 10 MB each).
        .merge(steward::routes())
        .layer(axum::extract::DefaultBodyLimit::max(160 * 1024 * 1024))
        .layer(axum::middleware::from_fn_with_state((app.clone(), via), devices::guard))
        .with_state(app)
}

/// A client that asks as the app on this Mac asks: with the local token, read from Janus home.
#[cfg(test)]
pub(crate) fn as_this_mac(layout: &crate::layout::Layout) -> reqwest::Client {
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
    /// the message stays as `App` wrote it.
    #[test]
    fn refusals_keep_their_status_and_message() {
        use super::{ApiError, Refused};
        use axum::http::StatusCode;
        let answer = |r: Refused| {
            let e = ApiError::from(r);
            (e.status, e.message)
        };
        assert_eq!(answer(Refused::NotFound), (StatusCode::NOT_FOUND, "任务不存在".into()));
        assert_eq!(answer(Refused::Conflict("还在进行".into())), (StatusCode::CONFLICT, "还在进行".into()));
        let invalid = Refused::Invalid(anyhow::anyhow!("没有这个子任务").context("重试失败"));
        assert_eq!(answer(invalid), (StatusCode::BAD_REQUEST, "重试失败: 没有这个子任务".into()));
    }

    /// `?lang=` is read the same way at every route: zh and en are written in, anything else is
    /// refused with 400, whether the route reads or takes a body.
    /// A test app served on loopback; its base URL and a client that reaches it as the local app.
    async fn serve_local(name: &str) -> (String, reqwest::Client) {
        let app = crate::orchestrator::test_app(&crate::scratch::dir(name));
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
        let refused = get("?lang=fr").await.unwrap();
        assert_eq!(refused.status(), reqwest::StatusCode::BAD_REQUEST);
        assert_eq!(refused.text().await.unwrap(), "未知的语言：fr");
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
        let loop_act = http.post(format!("{base}/api/loops/l1/nap")).send().await.unwrap();
        assert_eq!(loop_act.status(), reqwest::StatusCode::NOT_FOUND);
        assert_eq!(loop_act.text().await.unwrap(), "没有这个操作：nap");
        let pick = |body: &'static str| {
            http.post(format!("{base}/api/library/picks/add"))
                .header("content-type", "application/json")
                .body(body)
                .send()
        };
        let plugin = pick(r#"{"kind":"plugin","id":"x"}"#).await.unwrap();
        assert_eq!(plugin.status(), reqwest::StatusCode::BAD_REQUEST);
        let text = plugin.text().await.unwrap();
        assert!(text.contains("unknown variant `plugin`, expected `skill` or `mcp`"), "{text}");
        // A pick without its id is a body the route cannot read, not a pick that does not exist.
        let nameless = pick(r#"{"kind":"skill"}"#).await.unwrap();
        assert_eq!(nameless.status(), reqwest::StatusCode::BAD_REQUEST);
        assert!(nameless.text().await.unwrap().contains("missing field `id`"));
        let year = http.get(format!("{base}/api/usage/receipt?period=year")).send().await.unwrap();
        assert_eq!(year.status(), reqwest::StatusCode::BAD_REQUEST);
        assert_eq!(year.text().await.unwrap(), "没有这个区间：year");
        let week = http.get(format!("{base}/api/usage/receipt?period=week")).send().await.unwrap();
        assert_eq!(week.status(), reqwest::StatusCode::OK);
    }

    #[tokio::test]
    async fn a_body_or_query_the_route_cannot_read_is_refused_in_words() {
        let (base, http) = serve_local("http-body").await;
        let mark = |ty: &'static str, body: &'static str| {
            http.post(format!("{base}/api/inbox/marks")).header("content-type", ty).body(body).send()
        };
        let refused = |r: reqwest::Response| async move { (r.status(), r.text().await.unwrap()) };
        let (status, text) = refused(mark("application/json", "{").await.unwrap()).await;
        assert_eq!(status, reqwest::StatusCode::BAD_REQUEST);
        assert!(text.starts_with("请求体不是合法的 JSON："), "{text}");
        let (status, text) = refused(mark("application/json", r#"{"key": 1}"#).await.unwrap()).await;
        assert_eq!(status, reqwest::StatusCode::BAD_REQUEST);
        assert!(text.starts_with("请求体的内容不对：key: invalid type"), "{text}");
        let (status, text) = refused(mark("text/plain", r#"{"key": "k"}"#).await.unwrap()).await;
        assert_eq!(status, reqwest::StatusCode::BAD_REQUEST);
        assert_eq!(text, "请求体要是 JSON（Content-Type: application/json）");
        let (status, text) = refused(http.get(format!("{base}/api/usage/receipt")).send().await.unwrap()).await;
        assert_eq!(status, reqwest::StatusCode::BAD_REQUEST);
        assert_eq!(text, "查询参数不对：missing field `period`");
        let ok = mark("application/json", r#"{"key": "k"}"#).await.unwrap();
        assert_eq!(ok.status(), reqwest::StatusCode::OK);
        // A field of the wrong type is refused, not read as if it were left out.
        let env = |body: &'static str| {
            http.post(format!("{base}/api/agent-env/template"))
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
