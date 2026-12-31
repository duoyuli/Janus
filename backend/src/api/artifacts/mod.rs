//! Artifacts in the person's browser. The app asks for an artifact's address, which is its newest
//! version's; whoever holds a version's address gets, on this Mac or on another device
//! (`pages`, served by both listeners): Janus's frame around the page (`shell`), with the addresses of the
//! artifact's other versions, which the frame asks for again when the person comes back to it
//! (`versions`); the page's files in a sandbox (`page`), with a small script put into each HTML file
//! that lets the page talk to the frame (`Assets::artifact_frame`); and, on this Mac alone, the comments on the page
//! and the looks into its versions (`frame`), and the links that open it on other devices (`devices`).

mod frame;
mod words;

pub(super) use frame::this_mac;

use crate::app::App;
use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Extension, Router};
use janus_access::guard::same_secret;
use janus_access::other_devices::{CameFrom, Switch};
use janus_artifact_kit::libs;
use janus_base::lang::Lang;
use janus_base::tr;
use janus_holding::PageReader;
use janus_kernel::http::{ApiError, ApiResult};
use janus_kernel::records::RecordRow;
use janus_library::artifacts::comments::Reader;
use janus_library::artifacts::{self as store, ENTRY, Version, looks};
use janus_model::record::LogOwner;
use janus_session::action::stored_record;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::sync::Arc;

/// What a page is served with: a sandbox without `allow-same-origin` gives it an origin of its
/// own, so it reaches neither Janus's address as Janus nor what the browser keeps for it.
const SANDBOX: &str = "sandbox allow-scripts allow-forms allow-popups allow-modals allow-downloads";

/// The secret in a version's address: derived from the local token, so it holds across restarts
/// without being kept anywhere, opens that one version and nothing else, and gives nothing of
/// the token away. The page inside the frame knows its own version's, so another version's cannot
/// be made from it; the frame, which the page cannot read, is what knows them all.
fn page_token(local: &str, run: &str, artifact: &str, version: u32) -> String {
    let said = format!("artifact\0{local}\0{run}\0{artifact}\0{version}");
    janus_base::util::hex(&Sha256::digest(said.as_bytes())[..16])
}

/// The key a frame on this Mac shows for what only it may ask (`frame`): derived like a page's, from other words, so
/// no page's address gives it. The frame holds it in its own document, which the page inside cannot read; the frame of
/// another device is given none.
fn frame_key(local: &str, run: &str, artifact: &str) -> String {
    let said = format!("artifact frame\0{local}\0{run}\0{artifact}");
    janus_base::util::hex(&Sha256::digest(said.as_bytes())[..16])
}

/// The run or Solo of a version's address, when the address is right; a wrong one is a 404 like a
/// missing file, so it tells nothing of what exists. Its id and its key say which: whether the
/// address was given out when the record was a chat or a run does not matter (`Runs::take_chat`).
// @project-doc docs/operations/20261206-security_network.md#artifacts
fn opened(app: &App, run: &str, artifact: &str, version: u32, token: &str) -> Result<RecordRow, ApiError> {
    let missing = || ApiError::not_found("没有这个页面");
    let row = stored_record(&app.k, run).map_err(|_| missing())?;
    if !same_secret(token, &page_token(&app.access.local_token()?, &row.id, artifact, version)) {
        return Err(missing());
    }
    Ok(row)
}

/// The address of version `version`'s frame: `/artifact/<owner>/<id>/<artifact>/<version>/<token>/`,
/// `owner` what the record is now.
fn address(app: &App, row: &RecordRow, artifact: &str, version: u32) -> Result<String, ApiError> {
    let token = page_token(&app.access.local_token()?, &row.id, artifact, version);
    Ok(format!("/artifact/{}/{}/{artifact}/{version}/{token}/", row.kind.owner(), row.id))
}

/// Every version of `artifact`, oldest first.
fn stored(app: &App, row: &RecordRow, artifact: &str) -> Vec<Version> {
    store::versions(&row.kind.dirs(&app.k.cfg.layout, &row.id).artifacts(), artifact)
}

/// A version's frame and its files, at its address: all that other devices reach too
/// (`other_devices::pages`), so what each answers goes by `CameFrom`.
pub(super) fn pages() -> Router<Arc<App>> {
    Router::new()
        .route("/artifact/{owner}/{id}/{artifact}/{version}/{token}/", get(shell))
        // A hidden name, which no file of a page can have (`janus_library::artifacts::clean_path`).
        .route("/artifact/{owner}/{id}/{artifact}/{version}/{token}/.versions", get(versions))
        .route("/artifact/{owner}/{id}/{artifact}/{version}/{token}/{*path}", get(page))
}

/// The address of the newest version of record `id`'s artifact.
pub(super) fn newest(app: &App, id: &str, artifact: &str) -> Result<String, ApiError> {
    let row = stored_record(&app.k, id)?;
    let newest = stored(app, &row, artifact).pop().ok_or_else(|| ApiError::not_found("没有这个 Artifact"))?;
    address(app, &row, artifact, newest.version)
}

/// Where an artifact opens, for the app to open in the browser: the address of its newest
/// version's frame, where the person can go to the others; and whether one is in front of them that goes on to a new
/// version by itself, so the app that opens each new version opens no second one.
pub(super) async fn link(State(app): State<Arc<App>>, UrlPath((id, artifact)): UrlPath<(String, String)>) -> ApiResult {
    let shown = app.sessions.comments.is_watched(&artifact);
    Ok(axum::Json(json!({ "path": newest(&app, &id, &artifact)?, "shown": shown })).into_response())
}

/// The versions of `artifact` as the frame of version `here` lists them, newest first: each with
/// its address and what tells it from the others, and what the frame says while `here` is not the
/// newest.
fn listed(app: &App, row: &RecordRow, all: &[Version], here: u32) -> Result<Value, ApiError> {
    let lang = Lang::of_snapshot(&row.snapshot);
    let clock = app.k.clock();
    let newest = all.last().map_or(here, |v| v.version);
    let mut list = vec![];
    for v in all.iter().rev() {
        list.push(json!({
            "version": v.version, "path": address(app, row, &v.artifact, v.version)?, "title": v.title,
            "description": v.description, "at": clock.date_time(v.ts, lang), "file": looks::file_name(v),
            "newest": v.version == newest, "here": v.version == here,
        }));
    }
    let older = if newest > here {
        tr!(lang, "正在看 v{here}，最新的是 v{newest}", "You are viewing v{here}. The latest is v{newest}")
    } else {
        String::new()
    };
    Ok(json!({ "list": list, "older": older }))
}

/// The artifact's versions now, for the frame to ask when the person comes back to its tab
/// (`shell.js`): one published since is there to switch to.
pub(super) async fn versions(
    State(app): State<Arc<App>>,
    UrlPath((_, id, artifact, version, token)): UrlPath<(LogOwner, String, String, u32, String)>,
    headers: HeaderMap,
) -> ApiResult {
    let row = opened(&app, &id, &artifact, version, &token)?;
    not_from_elsewhere(&headers)?;
    Ok(for_the_frame(listed(&app, &row, &stored(&app, &row, &artifact), version)?))
}

/// The links that open this version on other devices, for its frame on this Mac to list.
pub(super) async fn devices(
    State(app): State<Arc<App>>,
    UrlPath((_, id, artifact, version, token)): UrlPath<(LogOwner, String, String, u32, String)>,
    headers: HeaderMap,
) -> ApiResult {
    let row = opened(&app, &id, &artifact, version, &token)?;
    not_from_elsewhere(&headers)?;
    let path = address(&app, &row, &artifact, version)?;
    Ok(for_the_frame(super::other_devices::links(&app, &path, Lang::of_snapshot(&row.snapshot)).await))
}

/// What the frame asks for besides itself.
fn for_the_frame(body: Value) -> Response {
    let headers = [(header::X_CONTENT_TYPE_OPTIONS, "nosniff"), (header::CACHE_CONTROL, "no-store")];
    (headers, axum::Json(body)).into_response()
}

/// The frame around a version's page: the page in a sandboxed iframe that fills the window, with the bar that floats
/// over it, in the run's language. Its own scripts and styles run under a
/// nonce and nothing else; it loads nothing from elsewhere and may not be framed.
// @project-doc docs/domains/20261209-artifacts.md#page_frame
pub(super) async fn shell(
    State(app): State<Arc<App>>,
    Extension(from): Extension<CameFrom>,
    UrlPath((_, id, artifact, version, token)): UrlPath<(LogOwner, String, String, u32, String)>,
    headers: HeaderMap,
) -> ApiResult {
    let row = opened(&app, &id, &artifact, version, &token)?;
    not_from_elsewhere(&headers)?;
    let all = stored(&app, &row, &artifact);
    let v = all.iter().find(|v| v.version == version).ok_or_else(|| ApiError::not_found("没有这个页面"))?;
    let lang = Lang::of_snapshot(&row.snapshot);
    let mac = from == CameFrom::ThisMac;
    let agent = if mac { PageReader { holding: &app.holding, row: &row }.name() } else { "Agent".into() };
    let mut data = json!({
        "title": v.title, "version": version, "versions": listed(&app, &row, &all, version)?, "page": ENTRY,
        // What the browser keeps of the artifact (drafts, forms, the page's own state) goes by this.
        "artifact": format!("{}/{artifact}", row.id),
        "text": words::of(&agent, lang),
    });
    // Another device gets the page and its versions: no key, so no comments and nothing it could change.
    if mac {
        data["key"] = json!(frame_key(&app.access.local_token()?, &row.id, &artifact));
        // The links for other devices are asked for on this Mac, where the person passes them on.
        data["devices"] = json!(app.other_devices.switch() != Switch::Missing);
    }
    let nonce = janus_base::util::hex(&janus_base::util::random_bytes::<16>()?);
    // Inside a <script>, `<` is written as an escape so no text of the page's ends the element.
    let data = data.to_string().replace('<', "\\u003c");
    let html = format!(
        "<!DOCTYPE html>\n<html lang=\"{lang}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <title>{title} · v{version}</title><style nonce=\"{nonce}\">{shell_css}</style></head>\
         <body><script id=\"janus-page\" type=\"application/json\" nonce=\"{nonce}\">{data}</script>\
         <script nonce=\"{nonce}\">{shell_js}</script></body></html>",
        lang = lang.pick("zh-CN", "en"),
        title = janus_base::text::html(&v.title),
        shell_css = app.k.assets.artifact_frame.shell_css,
        shell_js = app.k.assets.artifact_frame.shell_js,
    );
    let csp = format!(
        "default-src 'none'; script-src 'nonce-{nonce}'; style-src 'nonce-{nonce}'; frame-src 'self'; connect-src 'self'; \
         img-src data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
    );
    let headers = [
        (header::CONTENT_TYPE, "text/html; charset=utf-8".to_string()),
        (header::CONTENT_SECURITY_POLICY, csp),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff".into()),
        (header::REFERRER_POLICY, "no-referrer".into()),
        (header::CACHE_CONTROL, "no-store".into()),
    ];
    Ok((headers, html).into_response())
}

/// `html` with the frame's script put in ahead of the page's own: right after `<head>`, else after
/// `<html>`, else after the doctype, else first.
fn with_bridge(html: &[u8], bridge: &str) -> Vec<u8> {
    let text = String::from_utf8_lossy(html);
    let lower = text.to_ascii_lowercase();
    let after = |tag: &str| {
        let mut from = 0;
        while let Some(at) = lower[from..].find(tag).map(|i| i + from) {
            let next = lower[at + tag.len()..].chars().next();
            if next.is_some_and(|c| c == '>' || c.is_ascii_whitespace()) {
                return lower[at..].find('>').map(|end| at + end + 1);
            }
            from = at + tag.len();
        }
        None
    };
    let at = after("<head").or_else(|| after("<html")).or_else(|| after("<!doctype")).unwrap_or(0);
    let mut out = String::with_capacity(text.len() + bridge.len() + 20);
    out.push_str(&text[..at]);
    out.push_str("<script>");
    out.push_str(bridge);
    out.push_str("</script>");
    out.push_str(&text[at..]);
    out.into_bytes()
}

/// A file of the libraries that come with Janus, which every page finds in `_lib/` unless it has its
/// own there: compressed for a browser that takes it so. It is the same for every page, and is kept for an hour.
fn library(lib: &libs::Lib, asked: &HeaderMap) -> Response {
    let takes = asked.get(header::ACCEPT_ENCODING).and_then(|v| v.to_str().ok()).is_some_and(|v| v.contains("gzip"));
    let headers = [
        (header::CONTENT_TYPE, janus_kernel::http::content_type(lib.name.as_ref())),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
        (header::CACHE_CONTROL, "private, max-age=3600"),
        (header::VARY, "accept-encoding"),
    ];
    match lib.gzipped().filter(|_| takes) {
        Some(gz) => (headers, [(header::CONTENT_ENCODING, "gzip")], gz).into_response(),
        None => (headers, lib.bytes()).into_response(),
    }
}

/// One file of a version's page, to whoever holds its address; an HTML file with the frame's
/// script put in.
pub(super) async fn page(
    State(app): State<Arc<App>>,
    UrlPath((_, id, artifact, version, token, path)): UrlPath<(LogOwner, String, String, u32, String, String)>,
    headers: HeaderMap,
) -> ApiResult {
    let row = opened(&app, &id, &artifact, version, &token)?;
    let root = row.kind.dirs(&app.k.cfg.layout, &row.id).artifacts();
    let Some(real) = store::file(&root, &artifact, version, &path) else {
        let lib = path.strip_prefix(libs::DIR).and_then(|p| libs::find(p.strip_prefix('/')?));
        return Ok(library(lib.ok_or_else(|| ApiError::not_found("没有这个页面"))?, &headers));
    };
    let mut bytes = std::fs::read(&real).map_err(anyhow::Error::from)?;
    let kind = janus_kernel::http::content_type(&real);
    if kind.starts_with("text/html") {
        bytes = with_bridge(&bytes, app.k.assets.artifact_frame.bridge_js);
    }
    let headers = [
        (header::CONTENT_TYPE, kind),
        (header::CONTENT_SECURITY_POLICY, SANDBOX),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        // Its address is its key: not sent on to the sites the page loads from.
        (header::REFERRER_POLICY, "no-referrer"),
        // The page's own origin is opaque, so its scripts read its files across origins.
        (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
        (header::CACHE_CONTROL, "no-store"),
    ];
    Ok((headers, bytes).into_response())
}

/// Whether the page a request comes from is Janus's own, the frame: the page inside it has an
/// opaque origin (`Origin: null`), and another site has its own. `None` when the request names none,
/// as the browser's does when the person opens an address and when the frame reads its own.
fn from_the_frame(headers: &HeaderMap) -> Option<bool> {
    let read = |name| headers.get(name).and_then(|v: &header::HeaderValue| v.to_str().ok());
    let origin = read(header::ORIGIN)?;
    Some(read(header::HOST).is_some_and(|host| origin == format!("http://{host}")))
}

/// The frame and its list hold the addresses of every version, which are for the frame alone: a
/// script of the page or of another site that asks for them is refused. The browser would not let it
/// read the answer either, as nothing here allows another origin.
fn not_from_elsewhere(headers: &HeaderMap) -> Result<(), ApiError> {
    match from_the_frame(headers) {
        Some(false) => Err(ApiError::forbidden("只能在 Janus 打开的页面里看")),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::with_bridge;

    /// The script goes in after `<head>` (not `<header>`), else after `<html>` or the doctype,
    /// else first; the page is otherwise as stored.
    #[test]
    fn the_bridge_goes_ahead_of_the_page() {
        let put = |html: &str| String::from_utf8(with_bridge(html.as_bytes(), "bridge()")).unwrap();
        let at = |out: &str| out.find("<script>").unwrap();
        let out =
            put("<!DOCTYPE html><HTML lang=zh><Head><title>x</title></head><body><header>h</header></body></html>");
        assert!(out.starts_with("<!DOCTYPE html><HTML lang=zh><Head><script>"), "{}", &out[..60]);
        assert!(out.ends_with("</script><title>x</title></head><body><header>h</header></body></html>"));
        let out = put("<header>h</header><p>x</p>");
        assert_eq!(at(&out), 0, "a <header> is no <head>");
        let out = put("<!doctype html>\n<h1>x</h1>");
        assert!(out.starts_with("<!doctype html><script>") && out.ends_with("</script>\n<h1>x</h1>"));
        let out = put("<html><body>x</body></html>");
        assert!(out.starts_with("<html><script>"));
    }
}
