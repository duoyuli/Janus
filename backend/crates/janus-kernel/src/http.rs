//! What every part's HTTP routes share (docs/interfaces/20261031-http_api.md#errors): the refusal
//! (`ApiError`) and how it is worded in the request's language (`word`), the extractors a handler
//! reads a request through (`Wording`, `Body`, `Params`), the replies (`reply`, `ok`), who a
//! request is from (`Client`) and the guard for what only the app on this Mac may do (`app_only`).
//! Each part serves its own routes over its own service object; the service merges them and adds
//! the guards that know the devices.

use crate::Kernel;
use axum::Json;
use axum::extract::{Extension, Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use janus_base::lang::Lang;
use janus_base::problem::Problem;
use serde_json::json;
use std::sync::Arc;

/// What a route's state reads the kernel from: the language a request is worded in when it asks
/// for none is the app's (`Wording`).
pub trait HasKernel {
    fn kernel(&self) -> &Kernel;
}

impl HasKernel for Kernel {
    fn kernel(&self) -> &Kernel {
        self
    }
}

impl<T: HasKernel> HasKernel for Arc<T> {
    fn kernel(&self) -> &Kernel {
        (**self).kernel()
    }
}

/// A refused request: its status and what went wrong, worded for the person
/// (`docs/interfaces/20261031-http_api.md#errors`). It is worded in the request's language once
/// the handler is done (`word`): a handler that fails before it read the language, or an extractor
/// that refused the request, is worded the same. Any `anyhow::Error` becomes a 400 read by
/// `Problem::of_error`, so a handler can use `?` on what its part returns.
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
    /// A refusal with `status`, worded by `word` in the request's language.
    pub fn worded(status: StatusCode, word: impl Fn(Lang) -> Problem + Send + Sync + 'static) -> ApiError {
        ApiError { status, problem: Wordable(Arc::new(word)) }
    }

    /// A refusal Janus wrote itself, the same in every language.
    pub fn new(status: StatusCode, message: impl Into<String>) -> ApiError {
        let message = message.into();
        ApiError::worded(status, move |_| Problem::refusal(message.clone()))
    }

    pub fn bad_request(message: impl Into<String>) -> ApiError {
        ApiError::new(StatusCode::BAD_REQUEST, message)
    }

    pub fn not_found(message: impl Into<String>) -> ApiError {
        ApiError::new(StatusCode::NOT_FOUND, message)
    }

    pub fn forbidden(message: impl Into<String>) -> ApiError {
        ApiError::new(StatusCode::FORBIDDEN, message)
    }

    /// `err` with `status`: a refusal of the run-action rule in the request's language, a problem
    /// the error was made as kept, anything else read by `Problem::of_error`.
    pub fn of(status: StatusCode, err: anyhow::Error) -> ApiError {
        let err = Arc::new(err);
        ApiError::worded(status, move |l| match err.downcast_ref::<janus_model::record::ops::Why>() {
            Some(why) => Problem::refusal(why.text(l)),
            None => Problem::of_error(&err, l),
        })
    }

    pub fn status(&self) -> StatusCode {
        self.status
    }

    /// What it says in `l`, with a fix the status gives where it was written without one.
    pub fn problem(&self, l: Lang) -> Problem {
        let p = (self.problem.0)(l);
        if !p.fix.is_empty() || p.owner != janus_base::problem::Owner::User {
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
pub async fn word(State(k): State<Arc<Kernel>>, req: Request, next: Next) -> Response {
    let asked = axum::extract::Query::<std::collections::HashMap<String, String>>::try_from_uri(req.uri())
        .ok()
        .and_then(|q| q.0.get("lang").and_then(|l| Lang::parse(l)));
    let l = asked.unwrap_or_else(|| k.language());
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

pub type ApiResult = Result<Response, ApiError>;

/// `work` on a thread meant for blocking work: reading SQLite and working out a run's view or its
/// ledger take milliseconds to tens of them, and done on the async workers they held up every other
/// request (the event streams, the app's other reads) meanwhile.
pub async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(work).await.map_err(|e| ApiError::from(anyhow::Error::from(e)))?
}

/// `v` as the JSON body of a 200 response.
pub fn reply(v: impl serde::Serialize) -> ApiResult {
    Ok(Json(v).into_response())
}

/// The body of a request that changed something and has nothing else to say.
pub fn ok() -> ApiResult {
    reply(json!({ "ok": true }))
}

/// The language a request asks the service to write in: `?lang=zh|en`, the app's language
/// (`PUT /api/language`) without it. An unknown one is refused with 400, at every route alike.
pub struct Wording(pub Lang);

impl<S: HasKernel + Send + Sync> axum::extract::FromRequestParts<S> for Wording {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut axum::http::request::Parts, state: &S) -> Result<Self, ApiError> {
        #[derive(serde::Deserialize)]
        struct Asked {
            lang: Option<String>,
        }
        let Params(asked) = Params::<Asked>::from_request_parts(parts, state).await?;
        match asked.lang {
            None => Ok(Wording(state.kernel().language())),
            Some(l) => Lang::parse(&l).map(Wording).ok_or_else(|| ApiError::bad_request(format!("未知的语言：{l}"))),
        }
    }
}

/// A request's JSON body. One that is not JSON, or not the shape the route reads, is refused with
/// 400 and a message like every other refusal, not axum's English 415 or 422. `Option<Body<T>>`
/// is `None` when the request has no body type at all.
pub struct Body<T>(pub T);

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
pub struct Params<T>(pub T);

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

/// Who a request is from, as the service's device guard found: the app on this Mac (with the local
/// token, over the loopback listener from a loopback address), or a paired device.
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
pub async fn app_only(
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

/// The content type a file is served with, by its name: an Artifact's page and the Web client.
pub fn content_type(path: &std::path::Path) -> &'static str {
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
mod tests {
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
}
