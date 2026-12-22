//! The check every request passes: the API answers only this Mac's own programs, which carry the
//! local token; a sign-in coming back and a published page open in the browser on this Mac; the
//! agents' MCP endpoints have their own tokens.

use crate::Access;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use janus_kernel::http::ApiError;
use std::net::SocketAddr;
use std::sync::Arc;

/// A request from a program on this machine rather than a web page: the Host is a loopback name
/// (a page that rebinds its own domain to 127.0.0.1 still sends that domain), there is no `Origin`
/// or `Sec-Fetch-Site` (browsers add them to a page's requests; the app sends neither), and it
/// carries the local token (`Access::local_token`) in `Authorization: Bearer`, which only programs
/// that read it from Janus home have: the app and the `janus` command, not an agent that runs
/// `curl`.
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

/// Every request passes here first; see the module's comment for the rules.
// @project-doc docs/operations/20261206-security_network.md#network_exposure
pub async fn guard(State(access): State<Arc<Access>>, req: Request, next: Next) -> Response {
    let path = req.uri().path();
    if path.starts_with("/mcp/") {
        // The agents' endpoints have their own tokens.
        return next.run(req).await;
    }
    let here = req.extensions().get::<ConnectInfo<SocketAddr>>().is_some_and(|c| c.0.ip().is_loopback());
    if !path.starts_with("/api/") {
        // What the person's browser on this Mac opens: a sign-in coming back, or a published page
        // (to whoever holds its address, `artifacts::page`).
        return if here { next.run(req).await } else { StatusCode::NOT_FOUND.into_response() };
    }
    if here && from_local_app(req.headers(), &access.local_token().unwrap_or_default()) {
        return next.run(req).await;
    }
    ApiError::new(StatusCode::UNAUTHORIZED, "只有这台 Mac 上的 Janus 应用和 janus 命令能用这个接口").into_response()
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
}
