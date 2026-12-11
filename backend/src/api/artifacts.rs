//! Artifacts in the person's browser on this Mac. The app asks for a version's address
//! (`app_only`); whoever holds it gets, on this Mac's loopback listener only (`devices::guard`):
//! Janus's frame around the page (`shell`), the page's files in a sandbox (`page`), with a small
//! script put into each HTML file that lets the page talk to the frame (`assets/artifact_frame/bridge.js`),
//! and the way to send the person's comments on the page to the agent (`comments`).
// @project-doc docs/operations/20261206-security_network.md#artifacts

use super::records::stored_record;
use super::{ApiError, ApiResult, Body, ok, same_secret};
use crate::agent::record::LogOwner;
use crate::app::App;
use crate::base::lang::{Lang, tr};
use crate::library::artifacts::tool::PageComment;
use crate::library::artifacts::{self as store, ENTRY};
use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, header};
use axum::response::IntoResponse;
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::sync::Arc;

/// What a page is served with: a sandbox without `allow-same-origin` gives it an origin of its
/// own, so it reaches neither Janus's address as Janus nor what the browser keeps for it.
const SANDBOX: &str = "sandbox allow-scripts allow-forms allow-popups allow-modals allow-downloads";
/// The frame's parts, served inline under this response's nonce.
const SHELL_JS: &str = include_str!("../assets/artifact_frame/shell.js");
const SHELL_CSS: &str = include_str!("../assets/artifact_frame/shell.css");
const BRIDGE_JS: &str = include_str!("../assets/artifact_frame/bridge.js");

/// The secret in a version's address: derived from the local token, so it holds across restarts
/// without being kept anywhere, opens that one version and nothing else, and gives nothing of
/// the token away.
fn page_token(local: &str, run: &str, artifact: &str, version: u32) -> String {
    let said = format!("artifact\0{local}\0{run}\0{artifact}\0{version}");
    crate::base::util::hex(&Sha256::digest(said.as_bytes())[..16])
}

/// The run or Solo of a version's address, when the address is right (its owner too); a wrong
/// one is a 404 like a missing file, so it tells nothing of what exists.
fn opened(
    app: &App,
    owner: LogOwner,
    run: &str,
    artifact: &str,
    version: u32,
    token: &str,
) -> Result<crate::store::db::RecordRow, ApiError> {
    let missing = || ApiError::not_found("没有这个页面");
    let row = stored_record(app, run).ok().filter(|r| r.kind.owner() == owner).ok_or_else(missing)?;
    if !same_secret(token, &page_token(&app.local_token()?, &row.id, artifact, version)) {
        return Err(missing());
    }
    Ok(row)
}

/// The address of a version's frame (`/artifact/<owner>/<id>/<artifact>/<version>/<token>/`), for
/// the app to open in the browser.
// @project-doc docs/interfaces/20261031-http_api.md#artifacts
pub(super) async fn link(
    State(app): State<Arc<App>>,
    UrlPath((id, artifact, version)): UrlPath<(String, String, u32)>,
) -> ApiResult {
    let row = stored_record(&app, &id)?;
    let root = app.cfg.layout.record(row.kind, &row.id).artifacts();
    store::file(&root, &artifact, version, ENTRY).ok_or_else(|| ApiError::not_found("没有这个版本的 Artifact"))?;
    let token = page_token(&app.local_token()?, &row.id, &artifact, version);
    let path = format!("/artifact/{}/{}/{artifact}/{version}/{token}/", row.kind.owner(), row.id);
    Ok(axum::Json(json!({ "path": path })).into_response())
}

/// The frame around a version's page: its title and version, the page in a sandboxed iframe, and
/// the panel of what is to be sent, in the run's language. Its own scripts and styles run under a
/// nonce and nothing else; it loads nothing from elsewhere and may not be framed.
// @project-doc docs/domains/20261209-artifacts.md#page_frame
pub(super) async fn shell(
    State(app): State<Arc<App>>,
    UrlPath((owner, id, artifact, version, token)): UrlPath<(LogOwner, String, String, u32, String)>,
) -> ApiResult {
    let row = opened(&app, owner, &id, &artifact, version, &token)?;
    let root = app.cfg.layout.record(row.kind, &row.id).artifacts();
    let versions = store::versions(&root, &artifact);
    let v = versions.iter().find(|v| v.version == version).ok_or_else(|| ApiError::not_found("没有这个页面"))?;
    let lang = Lang::of_snapshot(&row.snapshot);
    let newest = versions.last().map_or(version, |v| v.version);
    let newer = if newest > version {
        tr!(
            lang,
            "已有新版本 v{newest}，在对话的卡片上打开",
            "v{newest} is out: open it from its card in the conversation"
        )
    } else {
        String::new()
    };
    let t = |zh, en| lang.pick(zh, en);
    let data = json!({
        "title": v.title, "version": version, "newer": newer, "page": ENTRY, "key": format!("{}/{artifact}", row.id),
        "text": {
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
            "sent": t("已发给 Agent。它改好后会发布新版本，在浏览器里打开。", "Sent to the agent. When it has made the changes it publishes a new version, which opens in your browser."),
            "failed": t("没发出去：", "Not sent: "),
            "notice": t("页面里的脚本会运行，也可能访问网络。", "The page's scripts run, and may reach the network."),
        }
    });
    let nonce = crate::base::util::hex(&crate::base::util::random_bytes::<16>()?);
    // Inside a <script>, `<` is written as an escape so no text of the page's ends the element.
    let data = data.to_string().replace('<', "\\u003c");
    let html = format!(
        "<!DOCTYPE html>\n<html lang=\"{lang}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <title>{title} · v{version}</title><style nonce=\"{nonce}\">{SHELL_CSS}</style></head>\
         <body><script id=\"janus-page\" type=\"application/json\" nonce=\"{nonce}\">{data}</script>\
         <script nonce=\"{nonce}\">{SHELL_JS}</script></body></html>",
        lang = lang.pick("zh-CN", "en"),
        title = escape(&v.title),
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

/// `s` as text in HTML.
fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// `html` with the frame's script put in ahead of the page's own: right after `<head>`, else after
/// `<html>`, else after the doctype, else first.
fn with_bridge(html: &[u8]) -> Vec<u8> {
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
    let mut out = String::with_capacity(text.len() + BRIDGE_JS.len() + 20);
    out.push_str(&text[..at]);
    out.push_str("<script>");
    out.push_str(BRIDGE_JS);
    out.push_str("</script>");
    out.push_str(&text[at..]);
    out.into_bytes()
}

/// One file of a version's page, to whoever holds its address; an HTML file with the frame's
/// script put in.
pub(super) async fn page(
    State(app): State<Arc<App>>,
    UrlPath((owner, id, artifact, version, token, path)): UrlPath<(LogOwner, String, String, u32, String, String)>,
) -> ApiResult {
    let row = opened(&app, owner, &id, &artifact, version, &token)?;
    let root = app.cfg.layout.record(row.kind, &row.id).artifacts();
    let real = store::file(&root, &artifact, version, &path).ok_or_else(|| ApiError::not_found("没有这个页面"))?;
    let mut bytes = std::fs::read(&real).map_err(anyhow::Error::from)?;
    let kind = super::content_type(&real);
    if kind.starts_with("text/html") {
        bytes = with_bridge(&bytes);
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

/// Whether a request comes from a page of Janus's own origin, the frame: the page inside it has an
/// opaque origin (`Origin: null`), and another site has its own.
fn from_the_frame(headers: &HeaderMap) -> bool {
    let read = |name| headers.get(name).and_then(|v: &header::HeaderValue| v.to_str().ok());
    matches!((read(header::HOST), read(header::ORIGIN)), (Some(host), Some(origin)) if origin == format!("http://{host}"))
}

/// What the person left on a version's page, sent from its frame: to the session that published
/// it, as one message.
// @project-doc docs/interfaces/20261031-http_api.md#artifacts
pub(super) async fn comments(
    State(app): State<Arc<App>>,
    UrlPath((owner, id, artifact, version, token)): UrlPath<(LogOwner, String, String, u32, String)>,
    headers: HeaderMap,
    Body(c): Body<Comments>,
) -> ApiResult {
    let row = opened(&app, owner, &id, &artifact, version, &token)?;
    if !from_the_frame(&headers) {
        return Err(ApiError::forbidden("只能从 Janus 打开的页面发送"));
    }
    let message = app.artifact_comments(&row.id, &artifact, version, &c.comments)?;
    app.request_action(&row.id, &message).await?;
    ok()
}

#[cfg(test)]
mod tests {
    use super::with_bridge;

    /// The script goes in after `<head>` (not `<header>`), else after `<html>` or the doctype,
    /// else first; the page is otherwise as stored.
    #[test]
    fn the_bridge_goes_ahead_of_the_page() {
        let put = |html: &str| String::from_utf8(with_bridge(html.as_bytes())).unwrap();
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
