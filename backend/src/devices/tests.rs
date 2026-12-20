//! Pairing, the device cookie and the local token, over HTTP as the clients make their requests:
//! the app on this Mac (no `Origin`, a loopback `Host`, the local token read from Janus home), a
//! browser page (its `Origin` and `Sec-Fetch-Site`) and a phone on the network listener.

use crate::api::{Via, router};
use crate::app::{App, test_app};
use janus_library::employee::history::store::EmployeeHistoryDb;
use reqwest::{Client as Http, StatusCode};
use serde_json::{Value, json};
use std::sync::Arc;

/// A fresh app, its routes served on a loopback port as `via`; and that port's base URL.
async fn served(name: &str, via: Via) -> (Arc<App>, String) {
    let dir = janus_base::testkit::scratch::dir(&format!("devices-{name}"));
    let app = test_app(&dir);
    let base = serve(&app, via).await;
    (app, base)
}

async fn serve(app: &Arc<App>, via: Via) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let service = router(app.clone(), via).into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move {
        let _ = axum::serve(listener, service).await;
    });
    base
}

/// JSON in and out, as `reqwest` here is built without its `json` feature.
trait JsonBody {
    fn json_body(self, v: &Value) -> Self;
}

impl JsonBody for reqwest::RequestBuilder {
    fn json_body(self, v: &Value) -> Self {
        self.header("content-type", "application/json").body(v.to_string())
    }
}

trait ReadJson {
    async fn read(self) -> Value;
}

impl ReadJson for reqwest::Response {
    async fn read(self) -> Value {
        serde_json::from_str(&self.text().await.unwrap()).unwrap()
    }
}

fn http() -> Http {
    Http::builder().no_proxy().build().unwrap()
}

/// What the app on this Mac sends: the local token, read from Janus home as the app reads it.
fn mac(app: &App) -> Http {
    crate::api::as_this_mac(&app.k.cfg.layout)
}

/// A page Janus served at `base` asks: with the `Origin` and `Sec-Fetch-Site` a browser adds.
fn page(req: reqwest::RequestBuilder, base: &str, cookie: Option<&str>) -> reqwest::RequestBuilder {
    let req = req.header("origin", base).header("sec-fetch-site", "same-origin");
    match cookie {
        Some(c) => req.header("cookie", format!("other=1; janus_device={c}")),
        None => req,
    }
}

/// A code the app asks for, as the app does.
async fn code(app: &App, base: &str) -> String {
    let r: Value = mac(app).post(format!("{base}/api/devices/pairing")).send().await.unwrap().read().await;
    r["code"].as_str().unwrap().to_string()
}

/// Claim `code` from a page; the status and the token its cookie carries.
async fn claim(base: &str, code: &str) -> (StatusCode, String) {
    let r = page(http().post(format!("{base}/api/devices/claim")), base, None)
        .json_body(&json!({ "code": code, "name": "iPhone" }))
        .send()
        .await
        .unwrap();
    let status = r.status();
    let cookie = r.headers().get("set-cookie").map(|v| v.to_str().unwrap().to_string()).unwrap_or_default();
    if status == StatusCode::OK {
        for part in ["HttpOnly", "SameSite=Strict", "Path=/", "Max-Age="] {
            assert!(cookie.contains(part), "{cookie}");
        }
    }
    let token = cookie.strip_prefix("janus_device=").and_then(|c| c.split(';').next()).unwrap_or("").to_string();
    (status, token)
}

async fn status(req: reqwest::RequestBuilder) -> StatusCode {
    req.send().await.unwrap().status()
}

/// A program on this Mac is the app only with the local token: without it, or with another, it
/// reads nothing and changes nothing, what only the app may do included; with it, everything.
/// The token is made once, owner-only, and kept across restarts.
#[tokio::test]
async fn only_the_local_token_makes_a_program_the_app() {
    let (app, base) = served("local-token", Via::Local).await;
    let file = app.k.cfg.layout.local_token();
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    let wrong = |req: reqwest::RequestBuilder| req.header("authorization", format!("Bearer {}", "0".repeat(64)));
    for (method, path) in
        [("GET", "/api/setup"), ("POST", "/api/setup/agents"), ("GET", "/api/steward"), ("GET", "/api/host-env")]
    {
        let m = reqwest::Method::from_bytes(method.as_bytes()).unwrap();
        let url = format!("{base}{path}");
        let r = http().request(m.clone(), &url).json_body(&json!({})).send().await.unwrap();
        assert_eq!(r.status(), StatusCode::UNAUTHORIZED, "{method} {path} without the token (an agent's curl)");
        let r = wrong(http().request(m, &url)).json_body(&json!({})).send().await.unwrap();
        assert_eq!(r.status(), StatusCode::UNAUTHORIZED, "{method} {path} with another token");
    }
    assert_eq!(status(mac(&app).get(format!("{base}/api/steward"))).await, StatusCode::OK);
    let token = std::fs::read_to_string(&file).unwrap();
    let again = test_app(app.k.cfg.layout.home());
    assert_eq!(again.local_token().unwrap(), token.trim(), "kept across restarts");
}

/// Without its cookie a page reads nothing, the app on this Mac everything; a claimed code gives
/// the page a cookie that works, a made-up one does not.
#[tokio::test]
async fn a_browser_needs_its_device_cookie() {
    let (app, base) = served("cookie", Via::Local).await;
    let inbox = format!("{base}/api/inbox");
    assert_eq!(status(mac(&app).get(&inbox)).await, StatusCode::OK, "the app");
    assert_eq!(status(page(http().get(&inbox), &base, None)).await, StatusCode::UNAUTHORIZED);
    assert_eq!(
        status(mac(&app).get(&inbox).header("sec-fetch-site", "none")).await,
        StatusCode::UNAUTHORIZED,
        "a page opened by hand"
    );
    let r = page(http().get(&inbox), &base, Some("0123")).send().await.unwrap();
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED, "a made-up token");
    assert!(r.text().await.unwrap().contains("配对"), "it says how to pair");

    // A page cannot make a code for itself, even once paired.
    assert_eq!(
        status(page(http().post(format!("{base}/api/devices/pairing")), &base, None)).await,
        StatusCode::UNAUTHORIZED
    );
    let (s, token) = claim(&base, &code(&app, &base).await).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(
        status(page(http().post(format!("{base}/api/devices/pairing")), &base, Some(&token))).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(status(page(http().get(&inbox), &base, Some(&token))).await, StatusCode::OK);
    let me: Value =
        page(http().get(format!("{base}/api/devices/me")), &base, Some(&token)).send().await.unwrap().read().await;
    assert_eq!(me["name"], "iPhone");
    let listed: Value = mac(&app).get(format!("{base}/api/devices")).send().await.unwrap().read().await;
    assert_eq!(listed[0]["id"], me["id"]);
    assert!(listed[0]["lastSeenAt"].as_i64().unwrap() > 0);
    // Only its hash is kept, in an owner-only file.
    let file = app.k.cfg.layout.device(me["id"].as_str().unwrap());
    let kept = std::fs::read_to_string(&file).unwrap();
    assert!(!kept.contains(&token), "{kept}");
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    assert!(!std::fs::read(app.k.cfg.layout.db()).unwrap().windows(token.len()).any(|w| w == token.as_bytes()));
}

/// A code works once and not after it expires; wrong guesses void every open code.
#[tokio::test]
async fn codes_are_one_time_short_lived_and_not_guessable() {
    let (app, base) = served("codes", Via::Local).await;
    let c = code(&app, &base).await;
    assert_eq!(c.len(), 10);
    assert_eq!(claim(&base, &c).await.0, StatusCode::OK);
    assert_eq!(claim(&base, &c).await.0, StatusCode::UNAUTHORIZED, "used");

    let old = code(&app, &base).await;
    app.age_codes(crate::devices::CODE_TTL_MS + 1);
    assert_eq!(claim(&base, &old).await.0, StatusCode::UNAUTHORIZED, "expired");

    let good = code(&app, &base).await;
    for _ in 0..crate::devices::MAX_FAILURES {
        assert_eq!(claim(&base, "aaaaaaaaaa").await.0, StatusCode::UNAUTHORIZED);
    }
    assert_eq!(claim(&base, &good).await.0, StatusCode::UNAUTHORIZED, "voided by the guesses");
    assert_eq!(claim(&base, &code(&app, &base).await).await.0, StatusCode::OK, "a new code works");

    let r =
        page(http().post(format!("{base}/api/devices/claim")), &base, None).json_body(&json!({})).send().await.unwrap();
    assert_eq!(r.status(), StatusCode::BAD_REQUEST);
}

/// Another site's page is refused a change even with the cookie the browser would add, and so is
/// a page whose domain was pointed at this Mac (its `Origin` is its own domain, the cookie's is not).
#[tokio::test]
async fn another_site_cannot_make_changes() {
    let (app, base) = served("csrf", Via::Local).await;
    let (_, token) = claim(&base, &code(&app, &base).await).await;
    let marks = format!("{base}/api/inbox/marks");
    let from = |origin: &str| {
        http()
            .post(&marks)
            .header("origin", origin)
            .header("sec-fetch-site", "cross-site")
            .header("cookie", format!("janus_device={token}"))
            .json_body(&json!({ "key": "r1/x", "ignored": true }))
    };
    assert_eq!(status(from("https://evil.example")).await, StatusCode::FORBIDDEN);
    let r = http()
        .post(format!("{base}/api/devices/claim"))
        .header("origin", "https://evil.example")
        .json_body(&json!({ "code": code(&app, &base).await, "name": "x" }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN, "nor pair a device");
    // No Origin, but a browser's cross-site marker.
    let r = http()
        .post(&marks)
        .header("sec-fetch-site", "cross-site")
        .header("cookie", format!("janus_device={token}"))
        .json_body(&json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
}

/// Unpairing a device stops its cookie and ends its open stream; only the app unpairs, a device
/// cannot, not even itself.
#[tokio::test]
async fn an_unpaired_device_is_out_at_once() {
    let (app, base) = served("revoke", Via::Local).await;
    let (_, a) = claim(&base, &code(&app, &base).await).await;
    let (_, b) = claim(&base, &code(&app, &base).await).await;
    let id_of = |t: String| {
        let base = base.clone();
        async move {
            let me: Value =
                page(http().get(format!("{base}/api/devices/me")), &base, Some(&t)).send().await.unwrap().read().await;
            me["id"].as_str().unwrap().to_string()
        }
    };
    let (id_a, id_b) = (id_of(a.clone()).await, id_of(b.clone()).await);
    for target in [&id_b, &id_a] {
        assert_eq!(
            status(page(http().delete(format!("{base}/api/devices/{target}")), &base, Some(&a))).await,
            StatusCode::FORBIDDEN,
            "a device unpairs no device"
        );
    }

    let mut stream = page(http().get(format!("{base}/api/stream")), &base, Some(&a)).send().await.unwrap();
    assert_eq!(stream.status(), StatusCode::OK);
    assert!(stream.chunk().await.unwrap().is_some(), "ready");
    assert_eq!(
        status(mac(&app).delete(format!("{base}/api/devices/{id_a}"))).await,
        StatusCode::OK,
        "the app unpairs it"
    );
    let ended = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while let Ok(Some(_)) = stream.chunk().await {}
    })
    .await;
    assert!(ended.is_ok(), "the open stream ends");
    assert_eq!(status(page(http().get(format!("{base}/api/inbox")), &base, Some(&a))).await, StatusCode::UNAUTHORIZED);

    assert_eq!(status(mac(&app).delete(format!("{base}/api/devices/{id_b}"))).await, StatusCode::OK);
    assert_eq!(status(page(http().get(format!("{base}/api/inbox")), &base, Some(&b))).await, StatusCode::UNAUTHORIZED);
    let listed: Value = mac(&app).get(format!("{base}/api/devices")).send().await.unwrap().read().await;
    assert_eq!(listed, json!([]));
}

/// On the network listener nothing passes as the app, not even a request that says it is from
/// this Mac; the agents' MCP endpoints are not there; what only the app may read stays with it.
#[tokio::test]
async fn the_network_listener_asks_everyone_for_a_cookie() {
    let (app, local) = served("lan", Via::Local).await;
    app.pretend_lan_listening();
    let lan = serve(&app, Via::Lan).await;
    let inbox = format!("{lan}/api/inbox");
    assert_eq!(status(mac(&app).get(&inbox).header("host", "127.0.0.1")).await, StatusCode::UNAUTHORIZED);
    assert_eq!(status(mac(&app).post(format!("{lan}/api/devices/pairing"))).await, StatusCode::UNAUTHORIZED);
    assert_eq!(
        status(http().post(format!("{lan}/mcp/run/r1/t/lead")).json_body(&json!({}))).await,
        StatusCode::NOT_FOUND
    );
    // A published page's address opens in a browser on this Mac only.
    let published = format!("{lan}/artifact/run/r1/a0000000000000000/1/{}/", "0".repeat(32));
    assert_eq!(status(http().get(format!("{published}index.html"))).await, StatusCode::NOT_FOUND);
    assert_eq!(status(http().get(&published)).await, StatusCode::NOT_FOUND);
    assert_eq!(status(http().post(&published).json_body(&json!({ "comments": [] }))).await, StatusCode::NOT_FOUND);

    let (_, token) = claim(&lan, &code(&app, &local).await).await;
    assert!(!token.is_empty(), "a phone pairs over the network");
    let phone = |req: reqwest::RequestBuilder| req.header("cookie", format!("janus_device={token}"));
    assert_eq!(status(phone(http().get(&inbox))).await, StatusCode::OK);
    // What decides who gets in or what agents reach stays with the app.
    assert_eq!(status(phone(http().get(format!("{lan}/api/host-env")))).await, StatusCode::FORBIDDEN);
    assert_eq!(
        status(page(http().get(format!("{local}/api/host-env")), &local, Some(&token))).await,
        StatusCode::FORBIDDEN,
        "on this Mac too"
    );
    let r = phone(http().put(format!("{lan}/api/phone-access")))
        .json_body(&json!({ "enabled": false }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN, "a phone cannot turn the switch");

    // Off: the listener refuses what still reaches it, and its streams end.
    let mut stream = phone(http().get(format!("{lan}/api/stream"))).send().await.unwrap();
    assert!(stream.chunk().await.unwrap().is_some());
    *app.devices.lan.lock().unwrap() = super::LanListener::Off;
    app.devices.epoch.send_modify(|e| *e += 1);
    let ended = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while let Ok(Some(_)) = stream.chunk().await {}
    })
    .await;
    assert!(ended.is_ok(), "the stream ends");
    assert_eq!(status(phone(http().get(&inbox))).await, StatusCode::FORBIDDEN);
}

/// The switch starts the network listener beside the loopback one, on the same port, and stops it
/// again. Tests put it on `[::1]` (`Config::lan_host`): on every interface a new test binary would
/// wait on the macOS firewall's question at each build; there it takes connections, which go
/// through the network's rules like a phone's.
#[tokio::test]
async fn the_switch_opens_and_closes_the_network_listener() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let dir = janus_base::testkit::scratch::dir("devices-switch");
    let app = crate::app::test_app_with(&dir, |cfg| cfg.shared.addr = addr.to_string());
    let service = router(app.clone(), Via::Local).into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move {
        let _ = axum::serve(listener, service).await;
    });
    let base = format!("http://{addr}");
    let off: Value = mac(&app).get(format!("{base}/api/phone-access")).send().await.unwrap().read().await;
    assert_eq!(off["enabled"], false);
    let on: Value = mac(&app)
        .put(format!("{base}/api/phone-access"))
        .json_body(&json!({ "enabled": true }))
        .send()
        .await
        .unwrap()
        .read()
        .await;
    assert_eq!(on["listening"], true, "{on}");
    assert_eq!(on["urls"].as_array().unwrap().last().unwrap(), &json!(base));
    let links = on["links"].as_array().unwrap();
    assert_eq!(links.last().unwrap(), &json!({ "url": base, "network": "local" }));
    assert!(links[..links.len() - 1].iter().all(|l| l["network"] == "tailscale" || l["network"] == "lan"), "{links:?}");
    assert!(
        links.windows(2).all(|w| (w[0]["network"] == "tailscale") >= (w[1]["network"] == "tailscale")),
        "the tailnet's first: {links:?}"
    );
    // The app on this Mac still reaches the loopback listener as before.
    assert_eq!(status(mac(&app).get(format!("{base}/api/inbox"))).await, StatusCode::OK);
    // The network listener answers on the same port, and asks for a device: a request that says
    // it is this Mac's is not taken at its word there.
    let network = format!("http://[::1]:{}", addr.port());
    let asked = mac(&app).get(format!("{network}/api/inbox")).header("Host", addr.to_string());
    assert_eq!(status(asked).await, StatusCode::UNAUTHORIZED);
    mac(&app).put(format!("{base}/api/phone-access")).json_body(&json!({ "enabled": false })).send().await.unwrap();
    let freed = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while std::net::TcpStream::connect(("::1", addr.port())).is_ok() {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    })
    .await;
    assert!(freed.is_ok(), "the network listener is gone");
    let off: Value = mac(&app).get(format!("{base}/api/phone-access")).send().await.unwrap().read().await;
    assert_eq!(off["listening"], false);
}

/// The editors' credentials (MCP values, an agent's environment) go to the app and to paired
/// devices, on this Mac and over the network; never to an unpaired page, a made-up cookie or an
/// unpaired device's.
#[tokio::test]
async fn paired_devices_read_the_editors_credentials() {
    let (app, local) = served("credentials", Via::Local).await;
    app.pretend_lan_listening();
    let lan = serve(&app, Via::Lan).await;
    let agent = janus_agents::testkit::test_agent("c1", "codex", json!({ "env": { "E2E_NAME": "e2e-value" } }));
    app.k.db.put_config(janus_store::ConfigKind::Agent, "c1", &agent, 1).unwrap();
    let env = "/api/agents/c1/env";
    let values = "/api/library/mcp/nope/draft";
    assert_eq!(
        mac(&app).get(format!("{local}{env}")).send().await.unwrap().read().await["env"]["E2E_NAME"],
        "e2e-value"
    );

    let (_, token) = claim(&local, &code(&app, &local).await).await;
    let mine = page(http().get(format!("{local}{env}")), &local, Some(&token)).send().await.unwrap();
    assert_eq!(mine.status(), StatusCode::OK);
    assert_eq!(mine.read().await["env"]["E2E_NAME"], "e2e-value", "a paired browser on this Mac");
    let phone =
        http().get(format!("{lan}{env}")).header("cookie", format!("janus_device={token}")).send().await.unwrap();
    assert_eq!(phone.read().await["env"]["E2E_NAME"], "e2e-value", "a paired phone");
    // The draft with the values lets a paired device through to the library, which knows no such server.
    let r = page(http().get(format!("{local}{values}")), &local, Some(&token)).send().await.unwrap();
    assert_eq!(r.status(), StatusCode::BAD_REQUEST, "{}", r.text().await.unwrap());

    for what in [env, values] {
        assert_eq!(
            status(page(http().get(format!("{local}{what}")), &local, None)).await,
            StatusCode::UNAUTHORIZED,
            "{what}"
        );
        assert_eq!(
            status(page(http().get(format!("{local}{what}")), &local, Some(&"f".repeat(64)))).await,
            StatusCode::UNAUTHORIZED,
            "{what} with a made-up cookie"
        );
        assert_eq!(
            status(http().get(format!("{lan}{what}"))).await,
            StatusCode::UNAUTHORIZED,
            "{what} unpaired on the network"
        );
        let rebound =
            http().get(format!("{local}{what}")).header("host", "evil.example").header("origin", "http://evil.example");
        assert_eq!(status(rebound).await, StatusCode::UNAUTHORIZED, "{what} from a rebound domain");
    }
    let id = page(http().get(format!("{local}/api/devices/me")), &local, Some(&token))
        .send()
        .await
        .unwrap()
        .read()
        .await["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(app.revoke_device(&id).unwrap());
    assert_eq!(
        status(page(http().get(format!("{local}{env}")), &local, Some(&token))).await,
        StatusCode::UNAUTHORIZED,
        "an unpaired device"
    );
}

/// Phone access answers the tailnet and private networks; a public address is neither listed nor
/// let in.
#[test]
fn networks_are_told_apart() {
    use crate::devices::{Network, network_of};
    let of = |s: &str| network_of(s.parse().unwrap());
    for ip in ["100.83.160.125", "100.64.0.1", "100.127.255.254", "fd7a:115c:a1e0::e801:a089"] {
        assert_eq!(of(ip), Some(Network::Tailscale), "{ip}");
    }
    for ip in [
        "192.168.1.5",
        "10.0.0.2",
        "172.20.1.1",
        "169.254.1.1",
        "fe80::1",
        "fd00::1",
        "fd7b::1:2",
        "::ffff:192.168.1.5",
    ] {
        assert_eq!(of(ip), Some(Network::Lan), "{ip}");
    }
    for ip in ["127.0.0.1", "::1"] {
        assert_eq!(of(ip), Some(Network::Local), "{ip}");
    }
    for ip in ["8.8.8.8", "100.63.255.255", "100.128.0.1", "2001:4860::8888", "::ffff:8.8.8.8"] {
        assert_eq!(of(ip), None, "{ip}");
    }
}

/// A listener that ends on its own is written back as failed: the app stops offering its links
/// and says why. One the switch stopped, or an older one, changes nothing.
#[test]
fn a_listener_that_ends_on_its_own_stops_offering_its_links() {
    let dir = janus_base::testkit::scratch::dir("lan-ended");
    let app = test_app(&dir);
    let (stop, stopped) = tokio::sync::watch::channel(false);
    let (_, older) = tokio::sync::watch::channel(false);
    *app.devices.lan.lock().unwrap() = super::LanListener::Listening { stop };
    let mut heard = app.k.changes.subscribe();
    app.lan_ended(&older, std::io::Error::other("old"));
    assert!(app.lan_listening(), "an older listener's end changes nothing");
    app.lan_ended(&stopped, std::io::Error::other("网络断了"));
    assert!(!app.lan_listening());
    assert_eq!(app.links().len(), 1, "only this Mac's own");
    let view = app.phone_access(janus_base::lang::Lang::Zh);
    assert_eq!((view["listening"].as_bool(), view["urls"].as_array().map(Vec::len)), (Some(false), Some(1)));
    assert!(view["problem"].to_string().contains("网络断了"), "{view}");
    assert!(matches!(heard.try_recv(), Ok(janus_kernel::Change::Devices)));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Without an address set, phone access listens on every interface, dual-stack first.
#[test]
fn phone_access_listens_on_every_interface_by_default() {
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
    let every: [IpAddr; 2] = [Ipv6Addr::UNSPECIFIED.into(), Ipv4Addr::UNSPECIFIED.into()];
    assert_eq!(crate::api::lan::addrs(None), every);
    assert_eq!(crate::api::lan::addrs(Some(Ipv6Addr::LOCALHOST.into())), [IpAddr::from(Ipv6Addr::LOCALHOST)]);
}

/// The steward holds the person's most private material: a paired phone or browser
/// gets none of it, on the network or on this Mac, and cannot approve its folder changes; the app
/// on this Mac can.
#[tokio::test]
async fn the_steward_answers_the_app_on_this_mac_only() {
    let (app, local) = served("steward", Via::Local).await;
    app.pretend_lan_listening();
    let lan = serve(&app, Via::Lan).await;
    let (_, token) = claim(&lan, &code(&app, &local).await).await;
    let phone = |req: reqwest::RequestBuilder| req.header("cookie", format!("janus_device={token}"));
    assert_eq!(status(phone(http().get(format!("{lan}/api/inbox")))).await, StatusCode::OK, "the phone is paired");
    for (method, path) in [
        ("GET", "/api/steward"),
        ("PUT", "/api/steward/settings"),
        ("POST", "/api/steward/messages"),
        ("POST", "/api/steward/activity/l1/undo"),
        ("POST", "/api/steward/sources/s1/tidy"),
        ("POST", "/api/steward/tidy-plans/p1/run"),
        ("POST", "/api/steward/tidy-plans/p1/dismiss"),
        ("DELETE", "/api/steward"),
        ("POST", "/api/steward/wechat/connect"),
        ("POST", "/api/steward/wechat/pin"),
        ("POST", "/api/steward/wechat/cancel"),
        ("DELETE", "/api/steward/wechat"),
        ("GET", "/api/steward/images/u1/1"),
        ("POST", "/api/steward/wiki/remote"),
        ("DELETE", "/api/steward/wiki/remote"),
        ("POST", "/api/steward/wiki/remote/sync"),
        ("POST", "/api/steward/wiki/remote/answer"),
    ] {
        let m = reqwest::Method::from_bytes(method.as_bytes()).unwrap();
        let r = phone(http().request(m.clone(), format!("{lan}{path}"))).json_body(&json!({})).send().await.unwrap();
        assert_eq!(r.status(), StatusCode::FORBIDDEN, "{method} {path} from the phone");
        let r = page(http().request(m, format!("{local}{path}")), &local, Some(&token))
            .json_body(&json!({}))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::FORBIDDEN, "{method} {path} from a paired page on this Mac");
    }
    let view: Value = mac(&app).get(format!("{local}/api/steward")).send().await.unwrap().read().await;
    assert_eq!(view["setup"]["step"], "model", "the app reads it");
}

/// What decides who gets in or what agents reach is the app's, refused to a paired phone and to a
/// paired page on this Mac alike, at every route that does it, and so are the pages agents publish
/// and the logs a reported problem takes along, and putting back an earlier version of a digital
/// employee; reading whether phone access is on, or an employee's history, is not.
#[tokio::test]
async fn who_gets_in_and_what_agents_reach_answer_the_app_only() {
    let (app, local) = served("app-only", Via::Local).await;
    app.pretend_lan_listening();
    let lan = serve(&app, Via::Lan).await;
    let (_, token) = claim(&lan, &code(&app, &local).await).await;
    let phone = |req: reqwest::RequestBuilder| req.header("cookie", format!("janus_device={token}"));
    for (method, path, body) in [
        ("POST", "/api/devices/pairing", json!({})),
        ("DELETE", "/api/devices/d1", json!({})),
        ("PUT", "/api/phone-access", json!({ "enabled": false })),
        ("GET", "/api/host-env", json!({})),
        ("PUT", "/api/host-env", json!({ "hidden": [] })),
        ("POST", "/api/host-env/try", json!({ "command": "true" })),
        ("GET", "/api/runs/r1/artifacts/a0000000000000000/1/link", json!({})),
        ("GET", "/api/solos/c1/artifacts/a0000000000000000/1/link", json!({})),
        ("POST", "/api/feedback/logs", json!({ "of": { "kind": "steward" } })),
        ("POST", "/api/employees/pm/history/1/restore", json!({})),
    ] {
        let m = reqwest::Method::from_bytes(method.as_bytes()).unwrap();
        let r = phone(http().request(m.clone(), format!("{lan}{path}"))).json_body(&body).send().await.unwrap();
        assert_eq!(r.status(), StatusCode::FORBIDDEN, "{method} {path} from the phone");
        let r = page(http().request(m, format!("{local}{path}")), &local, Some(&token))
            .json_body(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::FORBIDDEN, "{method} {path} from a paired page on this Mac");
    }
    assert_eq!(
        status(phone(http().get(format!("{lan}/api/phone-access")))).await,
        StatusCode::OK,
        "reading the switch is not"
    );
    assert_eq!(status(mac(&app).get(format!("{local}/api/host-env"))).await, StatusCode::OK, "the app reads it");
    let logs: Value = mac(&app)
        .post(format!("{local}/api/feedback/logs"))
        .json_body(&json!({ "of": { "kind": "steward" } }))
        .send()
        .await
        .unwrap()
        .read()
        .await;
    assert!(logs["text"].is_string(), "the app reads a problem's logs: {logs}");

    // A digital employee's history: a paired phone reads it but cannot put a version back; the app
    // with the local token can, and nothing changed meanwhile.
    for prompt in ["一", "二"] {
        app.library
            .save_employee(&janus_base::testkit::input(json!({ "id": "pm", "name": "PM", "prompt": prompt })))
            .unwrap();
    }
    let read = phone(http().get(format!("{lan}/api/employees/pm/history"))).send().await.unwrap();
    assert_eq!(read.status(), StatusCode::OK);
    assert_eq!(read.read().await["versions"][0]["version"], 2);
    let restore = "/api/employees/pm/history/1/restore";
    assert_eq!(status(phone(http().post(format!("{lan}{restore}")))).await, StatusCode::FORBIDDEN);
    assert_eq!(app.library.employee("pm").unwrap().prompt, "二", "the phone put nothing back");
    let back: Value = mac(&app).post(format!("{local}{restore}")).send().await.unwrap().read().await;
    assert_eq!(back["prompt"], "一", "the app puts it back: {back}");
    assert_eq!(app.k.db.employee_version("pm").unwrap(), Some(3), "as a new version");
    let missing = mac(&app).post(format!("{local}/api/employees/pm/history/9/restore")).send().await.unwrap();
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
}

/// Unpairing a device that is not there is 404; one whose file cannot be removed stays paired and
/// says why (400), rather than being let go in memory and paired again at the next start.
#[tokio::test]
async fn unpairing_is_all_or_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let (app, base) = served("revoke-fails", Via::Local).await;
    assert_eq!(status(mac(&app).delete(format!("{base}/api/devices/nobody"))).await, StatusCode::NOT_FOUND);
    let (_, token) = claim(&base, &code(&app, &base).await).await;
    let id = app.devices()[0].id.clone();
    let dir = app.k.cfg.layout.device(&id).parent().unwrap().to_path_buf();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o500)).unwrap();
    let refused = status(mac(&app).delete(format!("{base}/api/devices/{id}"))).await;
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(refused, StatusCode::BAD_REQUEST);
    assert_eq!(app.devices().len(), 1, "still paired");
    assert_eq!(status(page(http().get(format!("{base}/api/inbox")), &base, Some(&token))).await, StatusCode::OK);
    assert_eq!(status(mac(&app).delete(format!("{base}/api/devices/{id}"))).await, StatusCode::OK);
    assert!(app.devices().is_empty());
}
