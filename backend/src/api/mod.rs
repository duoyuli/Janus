//! The HTTP API the app talks to, and the MCP endpoints the agents' sessions reach. Handlers only
//! translate between HTTP and `App`: they read the request, call one `App` method and shape its
//! answer. Every failure is an `ApiError` (`janus_kernel::http`), a status with a message meant to
//! be shown as it is.
//!
//! Every part serves its own routes over its service object (`janus_kernel::api` with the global
//! event stream, `janus_agents::api`, `janus_library::api`,
//! `janus_session::api`, `janus_setup::api`, `janus_runs::api`, `janus_solos::api`,
//! `janus_holding::api`, `janus_steward::api`, and the view's record pages with a record's stream
//! and files, `janus_view::api`). `router` merges them, nests the record pages under each owner's
//! prefix (`records`), and puts the check of who asks (`janus_access::guard`) and the wording
//! of refusals around them all. What it serves itself meets several parts: the service's meta and
//! `janus status` (`setup`), starting a chat or a team's work (`start`), the Artifact pages
//! (`artifacts`) and their way to other devices (`other_devices`), which have a listener of their own, and
//! the page the apps draw a reply's diagrams with (`janus_artifact_kit::diagram`).

use crate::app::App;
use axum::Router;
use axum::extract::{RawPathParams, Request, State};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use janus_kernel::Kernel;
use janus_kernel::http::{ApiError, HasKernel, word};
use janus_model::record::LogOwner;
use janus_session::action::Refused;
use std::sync::Arc;

mod artifacts;
pub(crate) mod other_devices;
mod setup;
mod start;
use janus_kernel::records::RecordsDb;
#[cfg(test)]
mod access_tests;

impl HasKernel for App {
    fn kernel(&self) -> &Kernel {
        &self.k
    }
}

/// A record's routes answer only under its owner's prefix: a Solo's id under `/api/runs/` (and
/// a goal run's under `/api/solos/`) is not found there, as an id that does not exist.
async fn owned_by(
    State((app, owner)): State<(Arc<App>, LogOwner)>,
    params: RawPathParams,
    req: Request,
    next: Next,
) -> Response {
    let id = params.iter().find(|(name, _)| *name == "id").map_or("", |(_, v)| v);
    match app.k.db.record(id) {
        Ok(Some(r)) if r.kind.owner() == owner => next.run(req).await,
        Ok(_) => ApiError::from(Refused::NotFound).into_response(),
        Err(e) => ApiError::from(e).into_response(),
    }
}

/// The pages of a goal run (`/api/runs/{id}/…`) and of a Solo (`/api/solos/{id}/…`): one
/// implementation, each prefix serving only its own records (`owned_by`); a chat's proposals check
/// the same in `janus_solos::api`. (The MCP servers and the Artifact pages name the owner in their
/// path, `{owner}`, and check it against the session or the record they open.)
fn records(app: &Arc<App>) -> Router<Arc<App>> {
    let owned = |owner| from_fn_with_state((app.clone(), owner), owned_by);
    let link = |owner| get(artifacts::link).route_layer(owned(owner));
    let devices = |owner| get(other_devices::artifact_links).route_layer(owned(owner));
    let runs = Router::new().nest("/api/runs", record_pages(app)).route_layer(owned(LogOwner::Run));
    let solos = Router::new().nest("/api/solos", record_pages(app)).route_layer(owned(LogOwner::Solo));
    runs.merge(solos)
        .route("/api/runs/{id}/artifacts/{artifact}/link", link(LogOwner::Run))
        .route("/api/solos/{id}/artifacts/{artifact}/link", link(LogOwner::Solo))
        .route("/api/runs/{id}/artifacts/{artifact}/devices", devices(LogOwner::Run))
        .route("/api/solos/{id}/artifacts/{artifact}/devices", devices(LogOwner::Solo))
}

/// The pages every record has, under its id: written once, nested under the goal runs' prefix
/// and the Solos' (`records`), the view's own among them (`janus_view::api`).
fn record_pages(app: &Arc<App>) -> Router<Arc<App>> {
    Router::new()
        .merge(janus_view::api::record_pages().with_state(app.pages.clone()))
        .merge(janus_holding::api::record_pages().with_state(app.holding.clone()))
}

/// Every route Janus serves, the packages' own merged in, each request through
/// `janus_access::guard` and every refusal worded in the request's language (`janus_kernel::http::word`).
// @project-doc docs/interfaces/20261031-http_api.md#routes
pub fn router(app: Arc<App>) -> Router {
    let work = Router::new()
        .route("/api/start", post(start::start))
        .route("/api/start/draft", post(start::draft))
        .route("/api/start/suggest", post(start::suggest))
        .merge(records(&app))
        .route("/api/diagram-page", get(async || axum::response::Html(janus_artifact_kit::diagram::page())))
        .route("/api/other-devices", get(other_devices::setting).put(other_devices::choose))
        .merge(artifacts::pages())
        .merge(artifacts::this_mac())
        .fallback(async || ApiError::not_found("没有这个接口"))
        .merge(janus_runs::api::routes().with_state(app.runs.clone()))
        .merge(janus_solos::api::routes().with_state(app.solos.clone()))
        .merge(janus_holding::api::routes().with_state(app.holding.clone()));
    guarded(app.clone(), setup(&app).merge(work))
}

/// The routes that set Janus up, all the `janus` command reaches: the service's meta and what
/// `janus status` prints, the language and the global stream (the kernel's), agents, their
/// checks and sign-ins, the library, the setup pages and the steward.
fn setup(app: &Arc<App>) -> Router<Arc<App>> {
    Router::new()
        .route("/api/meta", get(setup::meta))
        .route("/api/setup-status", get(setup::status))
        .merge(janus_kernel::api::routes().with_state(app.k.clone()))
        .merge(janus_agents::api::routes().with_state(app.agents.clone()))
        .merge(janus_library::api::routes().with_state(app.library.clone()))
        .merge(janus_session::api::routes().with_state(app.sessions.clone()))
        .merge(janus_setup::api::routes().with_state(app.library.clone()))
        .merge(janus_steward::api::routes().with_state(app.steward.clone()))
}

/// `routes` as served: each request through `janus_access::guard` and every refusal
/// worded in the request's language (`janus_kernel::http::word`).
fn guarded(app: Arc<App>, routes: Router<Arc<App>>) -> Router {
    // The app and the `janus` command read it from Janus home before their first request.
    janus_base::config::logged(app.access.local_token().map(drop), "local token not made");
    routes
        // Goals and messages carry pasted images as base64 (10 images of up to 10 MB each).
        .layer(axum::extract::DefaultBodyLimit::max(160 * 1024 * 1024))
        .layer(axum::Extension(janus_access::other_devices::CameFrom::ThisMac))
        .layer(axum::middleware::from_fn_with_state(app.access.clone(), janus_access::guard::guard))
        .layer(from_fn_with_state(app.k.clone(), word))
        .with_state(app)
}

/// What the `janus` command's tests serve: the routes that set Janus up (`setup`), nothing of the
/// runs, the Solos or their views.
#[cfg(test)]
pub(crate) fn setup_router(app: Arc<App>) -> Router {
    guarded(app.clone(), setup(&app))
}

/// A client that asks as the app on this Mac asks: with the local token, read from Janus home.
#[cfg(test)]
pub(crate) fn as_this_mac(layout: &janus_base::layout::Layout) -> reqwest::Client {
    let token = std::fs::read_to_string(layout.local_token()).expect("the local token is made when Janus serves");
    use axum::http::{HeaderMap, header};
    let mut headers = HeaderMap::new();
    headers.insert(header::AUTHORIZATION, format!("Bearer {}", token.trim()).parse().unwrap());
    reqwest::Client::builder().no_proxy().default_headers(headers).build().unwrap()
}

#[cfg(test)]
mod tests {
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
        let app = crate::app::test_app(&janus_base::testkit::scratch::dir(name));
        let layout = app.k.cfg.layout.clone();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let service = super::router(app).into_make_service_with_connect_info::<std::net::SocketAddr>();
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
