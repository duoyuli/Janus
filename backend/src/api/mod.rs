//! The HTTP API the app talks to, and the MCP endpoints the agents' sessions reach. Handlers only
//! translate between HTTP and `App`: they read the request, call one `App` method and shape its
//! answer. Every failure is an `ApiError` (`janus_kernel::http`), a status with a message meant to
//! be shown as it is.
//!
//! The parts that are packages of their own serve their routes over their service object
//! (`janus_agents::api`, `janus_library::api`); `router` merges them with the routes of the parts
//! still here: `setup` (saving agents, employees and teams, the setup pages), `records` (runs and
//! Solos, their usage; chats), `steward`, `devices` and `streams` (event streams and MCP), and puts
//! the device guard and the wording of refusals around them all.

use crate::app::App;
use crate::engine::action::Refused;
use axum::Router;
use axum::extract::{RawPathParams, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use janus_base::problem::Problem;
use janus_kernel::Kernel;
use janus_kernel::http::{ApiError, HasKernel, app_only, word};
use janus_model::record::LogOwner;
use std::sync::Arc;

mod artifacts;
mod devices;
mod feedback;
pub(crate) mod feedback_logs;
mod files;
pub mod lan;
mod loops;
mod memory;
mod records;
mod setup;
mod steward;
mod streams;
use janus_kernel::records::RecordsDb;
pub(crate) use streams::{AgentNotice, StreamEvent};
mod views;
mod web;

impl HasKernel for App {
    fn kernel(&self) -> &Kernel {
        &self.k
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

/// Which listener a request came in on: this Mac's own address, or the local network's while the
/// person lets phones reach Janus (`lan`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Via {
    Local,
    Lan,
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
    let runs = Router::new().nest("/api/runs", record_pages()).route_layer(owned(LogOwner::Run));
    let solos = Router::new()
        .nest("/api/solos", record_pages())
        .route("/api/chats/{id}/proposal", get(records::proposal).post(records::create_proposed))
        .route("/api/chats/{id}/proposal/decline", post(records::decline_proposed))
        .route_layer(owned(LogOwner::Solo));
    runs.merge(solos)
        .route("/api/runs/{id}/artifacts/{artifact}/{version}/link", link(LogOwner::Run))
        .route("/api/solos/{id}/artifacts/{artifact}/{version}/link", link(LogOwner::Solo))
}

/// The pages every record has, under its id: written once, nested under the goal runs' prefix
/// and the Solos' (`records`).
fn record_pages() -> Router<Arc<App>> {
    Router::new()
        .route("/{id}", get(records::get).delete(records::remove))
        .route("/{id}/stream", get(streams::record))
        .route("/{id}/suggest", get(views::suggest))
        .route("/{id}/resources", get(views::resources))
        .route("/{id}/doc", get(files::doc))
        .route("/{id}/doc/asset", get(files::doc_asset))
        .route("/{id}/image", get(files::image))
        .route("/{id}/diff", get(files::diff))
        .route("/{id}/diff/message", post(files::review_message))
        .route("/{id}/actions", post(records::action))
        .route("/{id}/export", get(records::export))
        .route("/{id}/usage", get(records::usage))
        .route("/{id}/view", get(views::view))
        .route("/{id}/drawn", get(views::drawn))
}

/// Every route Janus serves on listener `via`, the packages' own merged in, each request through
/// `devices::guard` and every refusal worded in the request's language (`janus_kernel::http::word`).
// @project-doc docs/interfaces/20261213-http_api_routes.md#routes
pub fn router(app: Arc<App>, via: Via) -> Router {
    if via == Via::Local {
        // The app and the `janus` command read it from Janus home before their first request.
        janus_base::config::logged(app.local_token().map(drop), "local token not made");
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
        .route("/api/employees/draft", post(setup::employee_draft))
        .route("/api/feedback/logs", post(feedback::logs).route_layer(from_fn_with_state("问题的日志", app_only)))
        .route("/api/language", get(setup::language).put(setup::save_language))
        .route("/api/time-zone", get(setup::time_zone).put(setup::save_time_zone))
        .route("/api/setup", get(setup::setup))
        .route("/api/setup-status", get(setup::status).route_layer(from_fn_with_state("命令行看到的设置", app_only)))
        .route("/api/setup/{kind}", post(setup::save))
        .route("/api/setup/{kind}/{id}", delete(setup::remove))
        .route("/api/employees/{id}/history", get(setup::employee_history))
        .route("/api/employees/{id}/history/{version}", get(setup::employee_revision))
        .route("/api/agents/{id}/check", post(setup::check_agent))
        .route("/api/agents/{id}/login", post(setup::login_agent))
        .route("/api/runs", get(records::list).post(records::create))
        .route("/api/solos", get(records::list_solos))
        .route("/api/chats", post(records::create_chat))
        .route("/api/chats/draft", post(records::chat_draft))
        .route("/api/chats/projects", get(records::chat_projects))
        .route("/api/chats/project", get(records::chat_project))
        .route("/api/loops", get(loops::list))
        .route("/api/loops/schedule", get(loops::schedule))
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
        .merge(janus_agents::api::routes().with_state(app.agents.clone()))
        .merge(janus_library::api::routes().with_state(app.library.clone()))
        .layer(axum::extract::DefaultBodyLimit::max(160 * 1024 * 1024))
        .layer(axum::middleware::from_fn_with_state((app.clone(), via), devices::guard))
        .layer(from_fn_with_state(app.k.clone(), word))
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
pub(crate) fn as_this_mac(layout: &janus_base::layout::Layout) -> reqwest::Client {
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
        use super::{ApiError, Refused};
        use axum::http::StatusCode;
        use janus_base::lang::Lang;
        let answer = |r: Refused, l: Lang| {
            let e = ApiError::from(r);
            (e.status(), e.problem(l).title)
        };
        assert_eq!(answer(Refused::NotFound, Lang::Zh), (StatusCode::NOT_FOUND, "任务不存在".into()));
        assert_eq!(answer(Refused::NotFound, Lang::En), (StatusCode::NOT_FOUND, "The run does not exist".into()));
        let busy = Refused::Conflict(anyhow::anyhow!("还在进行"));
        assert_eq!(answer(busy, Lang::Zh), (StatusCode::CONFLICT, "还在进行".into()));
        let queued = janus_model::run::ops::GoalWhy::Queued;
        let why = Refused::from(janus_model::record::ops::Why::from(queued));
        let (status, title) = answer(why, Lang::En);
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(title, janus_model::record::ops::Reason::text(&queued, Lang::En));
        let invalid = Refused::Invalid(anyhow::anyhow!("没有这个子任务").context("重试失败"));
        let e = ApiError::from(invalid);
        let p = e.problem(Lang::Zh);
        assert_eq!((e.status(), p.title.as_str()), (StatusCode::BAD_REQUEST, "重试失败"));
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
        let app = crate::app::test_app(&janus_base::testkit::scratch::dir(name));
        let layout = app.k.cfg.layout.clone();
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
