//! Artifacts in the person's browser. The app asks for an artifact's address, which is its newest
//! version's; whoever holds a version's address gets, on this Mac or on another device
//! (`pages`, served by both listeners): Janus's frame around the page (`shell`), with the addresses of the
//! artifact's other versions, which the frame asks for again when the person comes back to it
//! (`versions`); the page's files in a sandbox (`page`), with a small script put into each HTML file
//! that lets the page talk to the frame (`Assets::artifact_frame`); and, on this Mac, the way to
//! send the person's comments on the page to the agent (`comments`) and the links that open it on
//! other devices (`devices`).

use crate::app::App;
use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Extension, Router};
use janus_access::guard::same_secret;
use janus_access::other_devices::{CameFrom, Switch};
use janus_artifact_kit::libs;
use janus_base::here;
use janus_base::lang::Lang;
use janus_base::tr;
use janus_kernel::http::{ApiError, ApiResult, Body, ok};
use janus_kernel::records::RecordRow;
use janus_library::artifacts::{self as store, ENTRY, Version};
use janus_model::record::LogOwner;
use janus_session::action::stored_record;
use janus_session::artifact_tool::PageComment;
use serde::Deserialize;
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
        .route("/artifact/{owner}/{id}/{artifact}/{version}/{token}/", get(shell).post(comments))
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
/// version's frame, where the person can go to the others.
pub(super) async fn link(State(app): State<Arc<App>>, UrlPath((id, artifact)): UrlPath<(String, String)>) -> ApiResult {
    Ok(axum::Json(json!({ "path": newest(&app, &id, &artifact)? })).into_response())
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
            "description": v.description, "at": clock.date_time(v.ts, lang),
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

/// The frame around a version's page: its title, the versions to switch between, the page in a
/// sandboxed iframe, and the panel of what is to be sent (or, where nothing may be sent from, where
/// to go to comment), in the run's language. Its own scripts and styles run under a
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
    let t = |zh, en| lang.pick(zh, en);
    let data = json!({
        "title": v.title, "version": version, "versions": listed(&app, &row, &all, version)?, "page": ENTRY, "key": format!("{}/{artifact}", row.id),
        // The links for other devices are asked for on this Mac, where the person passes them on.
        "mayComment": from.may_comment(), "devices": from == CameFrom::ThisMac && app.other_devices.switch() != Switch::Missing,
        "text": {
            "versions": t("切换版本", "Switch version"),
            "newest": t("最新", "Latest"),
            "here": t("正在看", "Viewing"),
            "toNewest": t("看最新版", "View latest"),
            "comment": t("评论", "Comment"),
            "commenting": t("点页面上的元素，或选中一段文字，在那里写评论。按 Esc 退出。", "Click an element of the page, or select some words, to comment there. Esc to stop."),
            "pending": t("待发送", "To send"),
            "empty": t("还没有评论。点「评论」在页面上选位置，或在下面写整体意见；页面里的表单提交后也会出现在这里。", "No comments yet. Press Comment to pick a spot on the page, or write on the whole page below; forms the page hands in show here too."),
            "whole": t("整体意见", "On the whole page"),
            "wholePlaceholder": t("对整个页面的意见（可以不写）", "Anything on the page as a whole (optional)"),
            "commentPlaceholder": t("写评论：这里要怎么改", "Your comment: what to change here"),
            "remove": t("删除", "Remove"),
            "form": t("表单", "Form"),
            "formAdded": t("表单已加入待发送，点「发给 Agent」一起发出。", "The form is kept with the rest: press Send to Agent to send it all."),
            "send": t("发给 Agent", "Send to Agent"),
            "sending": t("正在发送…", "Sending…"),
            "sent": t("已发给 Agent。页面改了会有新的版本。", "Sent to the agent. A page it changes gets a new version."),
            "failed": t("没发出去：", "Not sent: "),
            "viewOnly": here!(lang, "这里只能看。要评论，在装着 Janus 的 Mac 上打开这一页。", "View only here. To comment, open this page on the Mac that runs Janus."),
            "formNotSent": here!(lang, "表单没有发出去。要填写，在装着 Janus 的 Mac 上打开这一页。", "The form was not sent. To fill it in, open this page on the Mac that runs Janus."),
            "devices": t("在别的设备上打开", "Open on another device"),
            "copy": t("复制链接", "Copy link"),
            "copied": t("已复制", "Copied"),
            "devicesFailed": t("没能拿到链接，确认 Janus 开着，再试一次。", "Couldn't get the links. Make sure Janus is running and try again."),
            "notice": t("页面里的脚本会运行，也可能访问网络。", "The page's scripts run, and may reach the network."),
        }
    });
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
         img-src 'self' data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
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

#[derive(Deserialize)]
pub(super) struct Comments {
    comments: Vec<PageComment>,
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

/// What the person left on a version's page, sent from its frame: to the session that publishes
/// here (a goal run's lead, a Solo's one session), as one message.
pub(super) async fn comments(
    State(app): State<Arc<App>>,
    Extension(from): Extension<CameFrom>,
    UrlPath((_, id, artifact, version, token)): UrlPath<(LogOwner, String, String, u32, String)>,
    headers: HeaderMap,
    Body(c): Body<Comments>,
) -> ApiResult {
    let row = opened(&app, &id, &artifact, version, &token)?;
    if !from.may_comment() {
        return Err(ApiError::forbidden(here!("在别的设备上只能看，要评论请在装着 Janus 的 Mac 上打开这一页")));
    }
    if from_the_frame(&headers) != Some(true) {
        return Err(ApiError::forbidden("只能从 Janus 打开的页面发送"));
    }
    let message = app.sessions.artifact_comments(&row.id, &artifact, version, &c.comments)?;
    app.holding.request_action(&row.id, &message).await?;
    ok()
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
