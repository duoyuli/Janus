//! Who may ask Janus anything: the app on this Mac, or a browser or phone paired with it. Every
//! request passes `guard`, which lets the app's through, asks every other client for its device
//! cookie, refuses a browser's request that another site made, and keeps the network listener to
//! the person's API (the agents' MCP endpoints, sign-ins coming back and published pages stay on
//! this Mac).

use crate::{COOKIE, Devices, network_of};
use axum::body::Bytes;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use janus_kernel::http::{ApiError, Client};
use std::future::Future;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

/// Which listener a request came in on: this Mac's own address, or the local network's while the
/// person lets phones reach Janus (`lan`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Via {
    Local,
    Lan,
}

/// A request from a program on this machine rather than a web page: the Host is a loopback name
/// (a page that rebinds its own domain to 127.0.0.1 still sends that domain), there is no `Origin`
/// or `Sec-Fetch-Site` (browsers add them to a page's requests; the app sends neither), and it
/// carries the local token (`Devices::local_token`) in `Authorization: Bearer`, which only programs
/// that read it from Janus home have: the app and the `janus` command, not an agent that runs
/// `curl`. Such a request needs no device cookie (`guard`), and only it may do what decides who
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
pub fn same_secret(given: &str, secret: &str) -> bool {
    !secret.is_empty()
        && given.len() == secret.len()
        && given.bytes().zip(secret.bytes()).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0
}

pub(crate) fn unauthorized(message: &str) -> Response {
    ApiError::new(StatusCode::UNAUTHORIZED, message).into_response()
}

/// The token in the request's device cookie, if it has one.
fn cookie_token(headers: &HeaderMap) -> String {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, _)| *name == COOKIE)
        .map(|(_, value)| value.trim().to_string())
        .unwrap_or_default()
}

/// Whether a request may change something: a browser's must come from a page Janus served itself
/// (its `Origin` names the same host and port the request went to). A client that is not a browser
/// sends neither header, and carries no cookie a page could have lent it.
fn same_origin(method: &Method, headers: &HeaderMap) -> bool {
    if matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS) {
        return true;
    }
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok()).unwrap_or("");
    match headers.get(header::ORIGIN).and_then(|o| o.to_str().ok()) {
        Some(origin) => {
            let authority = origin.split_once("://").map(|(_, rest)| rest).unwrap_or("");
            !host.is_empty() && authority.eq_ignore_ascii_case(host)
        }
        None => headers
            .get("sec-fetch-site")
            .and_then(|s| s.to_str().ok())
            .is_none_or(|s| s == "same-origin" || s == "none"),
    }
}

/// Every request passes here first; see the module's comment for the rules.
// @project-doc docs/operations/20261206-security_network.md#paired_devices
pub async fn guard(State((app, via)): State<(Arc<Devices>, Via)>, mut req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    if path.starts_with("/mcp/") {
        // The agents' endpoints have their own tokens and are reached only on this Mac.
        if via == Via::Lan {
            return StatusCode::NOT_FOUND.into_response();
        }
        return next.run(req).await;
    }
    let peer = req.extensions().get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip());
    if path.starts_with("/oauth/") || path.starts_with("/artifact/") {
        // What the person's browser on this Mac opens: a sign-in coming back, or a published page
        // (to whoever holds its address, `artifacts::page`). The loopback listener only.
        if via == Via::Lan || !peer.is_some_and(|ip| ip.is_loopback()) {
            return StatusCode::NOT_FOUND.into_response();
        }
        return next.run(req).await;
    }
    if via == Via::Lan {
        let why = if !app.lan_listening() {
            Some("手机访问已关闭")
        } else if !peer.is_some_and(|ip| network_of(ip).is_some()) {
            // The tailnet is the way in from outside; a public address is not let in.
            Some("手机访问只接受局域网和 Tailscale 里的设备")
        } else {
            None
        };
        if let Some(why) = why {
            let mut resp = ApiError::forbidden(why).into_response();
            resp.headers_mut().insert(header::CONNECTION, HeaderValue::from_static("close"));
            return resp;
        }
    }
    if !path.starts_with("/api/") {
        // The web client's own files: nothing in them is the person's.
        return next.run(req).await;
    }
    if via == Via::Local
        && peer.is_some_and(|ip| ip.is_loopback())
        && from_local_app(req.headers(), &app.local_token().unwrap_or_default())
    {
        req.extensions_mut().insert(Client::App);
        return next.run(req).await;
    }
    if !same_origin(req.method(), req.headers()) {
        return ApiError::forbidden("拒绝了别的网站发来的请求").into_response();
    }
    if path == "/api/devices/claim" {
        return next.run(req).await;
    }
    let Some(device) = app.device_by_token(&cookie_token(req.headers())) else {
        return unauthorized("这台设备还没有配对：在 Mac 上打开 Janus 的「设置 › 手机访问」，扫码配对");
    };
    req.extensions_mut().insert(Client::Device(device.id.clone()));
    let resp = next.run(req).await;
    let streaming = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("text/event-stream"));
    if !streaming {
        return resp;
    }
    // An open stream ends when its device is unpaired, or when the network switch turns off.
    let (parts, body) = resp.into_parts();
    let stop = Box::pin(until_cut(app, device.id, via));
    Response::from_parts(parts, axum::body::Body::from_stream(Cut { body: body.into_data_stream(), stop, done: false }))
}

/// Resolves once device `id` may no longer follow the stream it opened through `via`.
async fn until_cut(app: Arc<Devices>, id: String, via: Via) {
    let mut epoch = app.epoch.subscribe();
    loop {
        if !app.device_paired(&id) || (via == Via::Lan && !app.lan_listening()) {
            return;
        }
        if epoch.changed().await.is_err() {
            return;
        }
    }
}

/// A response body that breaks off when `stop` resolves, so the connection closes.
struct Cut {
    body: axum::body::BodyDataStream,
    stop: Pin<Box<dyn Future<Output = ()> + Send>>,
    done: bool,
}

impl tokio_stream::Stream for Cut {
    type Item = Result<Bytes, std::io::Error>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        if self.done {
            return Poll::Ready(None);
        }
        if self.stop.as_mut().poll(cx).is_ready() {
            self.done = true;
            return Poll::Ready(Some(Err(std::io::Error::other("这台设备的访问已结束"))));
        }
        Pin::new(&mut self.body).poll_next(cx).map(|item| item.map(|r| r.map_err(std::io::Error::other)))
    }
}

#[cfg(test)]
mod tests {
    use axum::http::{HeaderMap, HeaderValue, Method};

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for (k, v) in pairs {
            h.insert(*k, HeaderValue::from_static(v));
        }
        h
    }

    /// A change goes through from a page Janus served, through the Vite proxy (which keeps the
    /// browser's `Host`) and from a client that is not a browser; not from another site's page.
    #[test]
    fn only_janus_pages_make_changes() {
        let ok = |pairs: &[(&'static str, &'static str)]| super::same_origin(&Method::POST, &headers(pairs));
        assert!(ok(&[("host", "192.168.1.5:7878"), ("origin", "http://192.168.1.5:7878")]));
        assert!(ok(&[("host", "localhost:5173"), ("origin", "http://localhost:5173")]), "the Vite proxy");
        assert!(ok(&[("host", "127.0.0.1:7878")]), "not a browser");
        assert!(!ok(&[("host", "127.0.0.1:7878"), ("origin", "http://evil.example")]));
        assert!(!ok(&[("host", "127.0.0.1:7878"), ("origin", "http://127.0.0.1:9999")]), "another port");
        assert!(!ok(&[("host", "127.0.0.1:7878"), ("origin", "null")]));
        assert!(!ok(&[("host", "127.0.0.1:7878"), ("sec-fetch-site", "cross-site")]));
        assert!(!ok(&[("origin", "http://127.0.0.1:7878")]), "no Host");
        assert!(
            super::same_origin(&Method::GET, &headers(&[("origin", "http://evil.example")])),
            "reads still need the cookie"
        );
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

    #[test]
    fn the_cookie_is_found_among_others() {
        assert_eq!(super::cookie_token(&headers(&[("cookie", "a=1; janus_device=abc ; b=2")])), "abc");
        assert_eq!(super::cookie_token(&headers(&[("cookie", "janus_devicex=1")])), "");
    }
}
