//! What an artifact's frame on this Mac asks for beside the page: what is said on it now and as it changes
//! (`live`), what the person does there (`act`), a version's source, what changed between two and a version to keep.
//! These routes are this Mac's alone: another device's listener has none of them. Each asks for the frame's key, which
//! the page inside the frame, another site and another device never get (`from_the_frame_alone`).

use super::{for_the_frame, frame_key, from_the_frame, listed, opened, stored};
use crate::app::App;
use axum::Router;
use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, header};
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use janus_access::guard::same_secret;
use janus_base::lang::Lang;
use janus_base::wire_enum;
use janus_holding::PageReader;
use janus_kernel::http::{ApiError, ApiResult, Body, Params};
use janus_kernel::records::RecordRow;
use janus_library::artifacts::comments::Watched;
use janus_library::artifacts::page::{Act, Page};
use janus_library::artifacts::{Version, looks};
use janus_model::record::LogOwner;
use janus_model::record::events::EventKind;
use janus_session::artifact_tool::moves_comments;
use serde::Deserialize;
use serde_json::{Value, json};
use std::convert::Infallible;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::broadcast::error::RecvError;
use tokio_stream::wrappers::ReceiverStream;

/// The header the frame gives its key in.
const KEY: &str = "x-janus-frame";

/// What only this Mac's listener serves of a version. The names are hidden ones, which no file of a page can have.
pub(crate) fn this_mac() -> Router<Arc<App>> {
    let at = |name: &str| format!("/artifact/{{owner}}/{{id}}/{{artifact}}/{{version}}/{{token}}/{name}");
    Router::new()
        .route(&at(".devices"), get(super::devices))
        .route(&at(".live"), get(live))
        .route(&at(".comments"), post(act))
        .route(&at(".source"), get(source))
        .route(&at(".changes"), get(changes))
        .route(&at(".export"), get(export))
}

type At = UrlPath<(LogOwner, String, String, u32, String)>;

/// A version as its frame opened it.
struct Open {
    app: Arc<App>,
    row: RecordRow,
    artifact: String,
    here: u32,
}

/// The version at `at`, when the request is its frame's: it gives the frame's key, and comes from no other page
/// (`Origin`). One that changes something (`writes`) must say it comes from the frame, as a browser always does.
// @project-doc docs/operations/20261206-security_network.md#artifacts
fn from_the_frame_alone(app: Arc<App>, UrlPath(at): At, headers: &HeaderMap, writes: bool) -> Result<Open, ApiError> {
    let (_, id, artifact, here, token) = at;
    let row = opened(&app, &id, &artifact, here, &token)?;
    let given = headers.get(KEY).and_then(|v| v.to_str().ok()).unwrap_or_default();
    let ours = same_secret(given, &frame_key(&app.access.local_token()?, &row.id, &artifact));
    let from = from_the_frame(headers);
    if !ours || from == Some(false) || (writes && from != Some(true)) {
        return Err(ApiError::forbidden("只能在 Janus 打开的页面里用"));
    }
    Ok(Open { app, row, artifact, here })
}

impl Open {
    fn root(&self) -> PathBuf {
        self.row.kind.dirs(&self.app.k.cfg.layout, &self.row.id).artifacts()
    }

    fn lang(&self) -> Lang {
        Lang::of_snapshot(&self.row.snapshot)
    }

    fn versions(&self) -> Vec<Version> {
        stored(&self.app, &self.row, &self.artifact)
    }

    fn version(&self, all: &[Version], n: u32) -> Result<Version, ApiError> {
        all.iter().find(|v| v.version == n).cloned().ok_or_else(|| ApiError::not_found("没有这个版本"))
    }

    fn reader(&self) -> PageReader<'_> {
        PageReader { holding: &self.app.holding, row: &self.row }
    }

    fn page<'a>(
        &'a self,
        root: &'a Path,
        versions: &'a [Version],
        reader: &'a PageReader<'a>,
        clock: &'a (dyn Fn(i64) -> String + Sync),
    ) -> Page<'a, PageReader<'a>> {
        let (desk, artifact) = (&*self.app.sessions.comments, self.artifact.as_str());
        Page { desk, root, artifact, here: self.here, versions, reader, lang: self.lang(), clock }
    }

    /// The comments and the versions as the frame draws them now.
    fn now(&self) -> Result<Value, ApiError> {
        let (all, clock, lang) = (self.versions(), self.app.k.clock(), self.lang());
        let at = |ts| clock.date_time(ts, lang);
        let shown = self.page(&self.root(), &all, &self.reader(), &at).shown()?;
        Ok(json!({ "comments": shown, "versions": listed(&self.app, &self.row, &all, self.here)? }))
    }
}

#[derive(Deserialize)]
struct Follows {
    /// The frame goes on to a new version by itself: it shows the newest.
    #[serde(default)]
    follows: bool,
}

/// What is said on the page and which versions there are, now and each time either changes, or its reader gets on
/// with what was sent: the frame asks nothing again while it is open. It is told all of it each time.
async fn live(State(app): State<Arc<App>>, at: At, Params(q): Params<Follows>, headers: HeaderMap) -> ApiResult {
    let open = from_the_frame_alone(app, at, &headers, false)?;
    let watched = q.follows.then(|| open.app.sessions.comments.watch(&open.artifact));
    // Subscribed before the first look, so nothing falls between the two.
    let (events, changes) = (open.app.k.events.subscribe(), open.app.sessions.comments.changes());
    let first = open.now()?;
    let (out, rx) = tokio::sync::mpsc::channel::<Result<SseEvent, Infallible>>(8);
    tokio::spawn(follow(open, watched, first, events, changes, out));
    let headers = [(header::X_CONTENT_TYPE_OPTIONS, "nosniff"), (header::CACHE_CONTROL, "no-store")];
    Ok((headers, Sse::new(ReceiverStream::new(rx)).keep_alive(KeepAlive::default())).into_response())
}

/// `live` until the frame goes.
async fn follow(
    open: Open,
    _watched: Option<Watched>,
    first: Value,
    mut events: tokio::sync::broadcast::Receiver<janus_model::record::log::Event>,
    mut changes: tokio::sync::broadcast::Receiver<String>,
    out: tokio::sync::mpsc::Sender<Result<SseEvent, Infallible>>,
) {
    let mut last = Value::Null;
    let mut now = first;
    loop {
        if now != last {
            last = now;
            if out.send(Ok(SseEvent::default().data(last.to_string()))).await.is_err() {
                return;
            }
        }
        // Until something that may show happened; what came at the same time is one look.
        loop {
            let shows = tokio::select! {
                () = out.closed() => return,
                e = events.recv() => match e {
                    Ok(e) => {
                        e.record_id == open.row.id && (e.kind() == EventKind::ArtifactPublished || moves_comments(e.kind()))
                    }
                    Err(RecvError::Lagged(_)) => true,
                    Err(RecvError::Closed) => return,
                },
                c = changes.recv() => match c {
                    Ok(artifact) => artifact == open.artifact,
                    Err(RecvError::Lagged(_)) => true,
                    Err(RecvError::Closed) => return,
                },
            };
            if shows {
                break;
            }
        }
        // A look that fails (the record was deleted) leaves what the frame shows.
        now = tokio::task::block_in_place(|| open.now()).unwrap_or_else(|_| last.clone());
    }
}

/// What the person did in the frame, and the comments after it.
async fn act(State(app): State<Arc<App>>, at: At, headers: HeaderMap, Body(act): Body<Act>) -> ApiResult {
    let open = from_the_frame_alone(app, at, &headers, true)?;
    let (all, clock, lang) = (open.versions(), open.app.k.clock(), open.lang());
    let at = |ts| clock.date_time(ts, lang);
    let (root, reader) = (open.root(), open.reader());
    let done =
        open.page(&root, &all, &reader, &at).act(act).await?.map_err(|why| ApiError::from(anyhow::anyhow!(why)))?;
    let mut answer = open.now()?;
    answer["done"] = json!(done);
    Ok(for_the_frame(answer))
}

/// The source of the version's files.
async fn source(State(app): State<Arc<App>>, at: At, headers: HeaderMap) -> ApiResult {
    let open = from_the_frame_alone(app, at, &headers, false)?;
    let v = open.version(&open.versions(), open.here)?;
    Ok(for_the_frame(json!({ "files": looks::source(&open.root(), &v, open.lang())? })))
}

#[derive(Deserialize)]
struct Between {
    from: u32,
    to: u32,
}

/// What changed from one version to another.
async fn changes(State(app): State<Arc<App>>, at: At, Params(q): Params<Between>, headers: HeaderMap) -> ApiResult {
    let open = from_the_frame_alone(app, at, &headers, false)?;
    let all = open.versions();
    let (from, to) = (open.version(&all, q.from)?, open.version(&all, q.to)?);
    let (root, lang) = (open.root(), open.lang());
    let files = tokio::task::block_in_place(|| looks::compare(&root, &from, &to, lang))?;
    let none = lang.pick("这两个版本没有不同", "These versions are the same");
    Ok(for_the_frame(json!({ "files": files, "none": none })))
}

wire_enum! {
    /// How a version is kept as a file.
    enum Kept {
        Html = "html",
        Zip = "zip",
    }
}

#[derive(Deserialize)]
struct Export {
    r#as: Kept,
}

/// The version as a file to keep. It is never shown at this address: an HTML file of the page's would run as Janus's
/// own there.
async fn export(State(app): State<Arc<App>>, at: At, Params(q): Params<Export>, headers: HeaderMap) -> ApiResult {
    let open = from_the_frame_alone(app, at, &headers, false)?;
    let (v, root) = (open.version(&open.versions(), open.here)?, open.root());
    let bytes = tokio::task::block_in_place(|| match q.r#as {
        Kept::Html => looks::one_html(&root, &v),
        Kept::Zip => looks::zip(&root, &v),
    })?;
    Ok(download(bytes))
}

fn download(bytes: Vec<u8>) -> Response {
    let headers = [
        (header::CONTENT_TYPE, "application/octet-stream"),
        (header::CONTENT_DISPOSITION, "attachment"),
        (header::CONTENT_SECURITY_POLICY, "sandbox"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::CACHE_CONTROL, "no-store"),
    ];
    (headers, bytes).into_response()
}
