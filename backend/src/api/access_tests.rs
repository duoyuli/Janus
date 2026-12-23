//! Who the service answers, over HTTP as they make their requests: the programs on this Mac with
//! the local token read from Janus home, a program without it, and a page in the browser.

use crate::api::router;
use crate::app::{App, test_app};
use axum::Extension;
use axum::extract::ConnectInfo;
use reqwest::{Client as Http, Method, StatusCode};
use std::net::SocketAddr;
use std::sync::Arc;

/// A fresh app, its routes served on a loopback port, and that port's base URL. `peer` is where
/// every request seems to come from; where it does come from without one.
async fn served(name: &str, peer: Option<SocketAddr>) -> (Arc<App>, String) {
    let app = test_app(&janus_base::testkit::scratch::dir(&format!("access-{name}")));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let routes = router(app.clone());
    tokio::spawn(async move {
        let _ = match peer {
            Some(peer) => axum::serve(listener, routes.layer(Extension(ConnectInfo(peer)))).await,
            None => axum::serve(listener, routes.into_make_service_with_connect_info::<SocketAddr>()).await,
        };
    });
    (app, base)
}

fn http() -> Http {
    Http::builder().no_proxy().build().unwrap()
}

/// What the app on this Mac sends: the local token, read from Janus home as the app reads it.
fn mac(app: &App) -> Http {
    crate::api::as_this_mac(&app.k.cfg.layout)
}

async fn status(req: reqwest::RequestBuilder) -> StatusCode {
    req.send().await.unwrap().status()
}

/// What reads or changes the person's most private things: the steward, what agents reach, the
/// credentials an editor shows, their folders, a published page's address, a reported problem's
/// logs.
const PRIVATE: &[(Method, &str)] = &[
    (Method::GET, "/api/inbox"),
    (Method::GET, "/api/setup"),
    (Method::POST, "/api/setup/agents"),
    (Method::GET, "/api/setup-status"),
    // Makes folders in the person's own, and fetches into them.
    (Method::POST, "/api/setup/projects"),
    (Method::DELETE, "/api/setup/clones/w1"),
    (Method::GET, "/api/steward"),
    (Method::PUT, "/api/steward/settings"),
    (Method::POST, "/api/steward/connect"),
    (Method::GET, "/api/host-env"),
    (Method::POST, "/api/host-env/try"),
    (Method::GET, "/api/agents/c1/env"),
    (Method::POST, "/api/library/mcp/draft"),
    (Method::POST, "/api/feedback/logs"),
    (Method::POST, "/api/employees/pm/history/1/restore"),
    (Method::GET, "/api/runs/r1/artifacts/a0000000000000000/link"),
    (Method::GET, "/api/runs/r1/artifacts/a0000000000000000/devices"),
    (Method::PUT, "/api/other-devices"),
    (Method::GET, "/api/stream"),
];

/// A program on this Mac is answered only with the local token: without it (an agent's `curl`), or
/// with another, it reads and changes nothing. The token is made once, owner-only, and kept
/// across restarts.
#[tokio::test]
async fn only_the_local_token_lets_a_program_in() {
    let (app, base) = served("local-token", None).await;
    let file = app.k.cfg.layout.local_token();
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    for (method, path) in PRIVATE {
        let ask = || http().request(method.clone(), format!("{base}{path}"));
        assert_eq!(status(ask()).await, StatusCode::UNAUTHORIZED, "{method} {path} without the token");
        let other = ask().header("authorization", format!("Bearer {}", "0".repeat(64)));
        assert_eq!(status(other).await, StatusCode::UNAUTHORIZED, "{method} {path} with another token");
    }
    assert_eq!(status(mac(&app).get(format!("{base}/api/steward"))).await, StatusCode::OK);
    let token = std::fs::read_to_string(&file).unwrap();
    let again = test_app(app.k.cfg.layout.home());
    assert_eq!(again.access.local_token().unwrap(), token.trim(), "kept across restarts");
}

/// A page in the browser is refused, Janus's own origin and a domain rebound to this Mac alike,
/// even one that got hold of the local token.
#[tokio::test]
async fn a_page_is_never_let_in() {
    let (app, base) = served("page", None).await;
    for (method, path) in PRIVATE {
        let ask = || mac(&app).request(method.clone(), format!("{base}{path}"));
        for (what, req) in [
            ("a page of Janus's own", ask().header("origin", &base).header("sec-fetch-site", "same-origin")),
            ("a sandboxed Artifact", ask().header("origin", "null").header("sec-fetch-site", "cross-site")),
            ("another site", ask().header("origin", "https://evil.example")),
            ("a rebound domain", ask().header("host", "evil.example")),
        ] {
            assert_eq!(status(req).await, StatusCode::UNAUTHORIZED, "{method} {path} from {what}");
        }
    }
}

/// Another machine gets nothing, with the local token too, should Janus listen on an address it
/// can reach.
#[tokio::test]
async fn another_machine_is_never_let_in() {
    let (app, base) = served("elsewhere", Some("192.168.1.5:50000".parse().unwrap())).await;
    for (method, path) in PRIVATE {
        let r = status(mac(&app).request(method.clone(), format!("{base}{path}"))).await;
        assert_eq!(r, StatusCode::UNAUTHORIZED, "{method} {path}");
    }
    for path in [
        "/oauth/steward/callback?code=c&state=s",
        "/artifact/run/r1/a0/1/t/",
        "/artifact/run/r1/a0/1/t/.versions",
        "/artifact/run/r1/a0/1/t/.devices",
    ] {
        assert_eq!(status(http().get(format!("{base}{path}"))).await, StatusCode::NOT_FOUND, "{path}");
    }
}

/// The browser comes back from signing a steward's connector in with no token; a state never given
/// says only that it did not go. No other path outside the API is anything.
#[tokio::test(flavor = "multi_thread")]
async fn the_browser_comes_back_from_a_sign_in() {
    let (_app, base) = served("callback", None).await;
    let r = http().get(format!("{base}/oauth/steward/callback?code=c&state=never-given")).send().await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    assert!(r.text().await.unwrap().contains("没有登录成功"));
    for path in ["/", "/runs/r1", "/pair/abc", "/assets/index.js"] {
        assert_eq!(status(http().get(format!("{base}{path}"))).await, StatusCode::NOT_FOUND, "{path}");
    }
}
