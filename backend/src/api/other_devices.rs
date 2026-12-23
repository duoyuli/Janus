//! What other devices reach: the routes of the listener for them (`pages`), its switch in the
//! settings, and an artifact's links for them, as the app and the frame list them.

use super::artifacts;
use crate::app::App;
use axum::extract::{Path as UrlPath, State};
use axum::middleware::from_fn_with_state;
use axum::response::IntoResponse;
use axum::{Extension, Router};
use janus_access::other_devices::{CameFrom, Switch};
use janus_base::lang::Lang;
use janus_kernel::http::{ApiError, ApiResult, Body, Wording, reply, word};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

/// All that the listener for other devices serves: the Artifact pages, each to whoever holds its
/// address. The rest of Janus has no route here, so it is not found, like a wrong address.
// @project-doc docs/operations/20261206-security_network.md#other_devices
fn pages(app: Arc<App>) -> Router {
    artifacts::pages()
        .fallback(async || ApiError::not_found("没有这个页面"))
        .layer(Extension(CameFrom::OtherDevices))
        .layer(from_fn_with_state(app.k.clone(), word))
        .with_state(app)
}

/// Has the listener do as the switch says; one that could not start is tried again.
pub(crate) async fn follow(app: &Arc<App>) {
    app.other_devices.follow(|| pages(app.clone())).await;
}

/// The switch in Settings › General: whether it is on, and what it does or why no device gets
/// through.
// @project-doc docs/interfaces/20261031-http_api.md#other_devices
pub(super) async fn setting(State(app): State<Arc<App>>, Wording(l): Wording) -> ApiResult {
    follow(&app).await;
    let reach = app.other_devices.reach(l).await;
    let detail = if reach.switch != Switch::Off && !reach.problem.is_empty() {
        reach.problem
    } else {
        l.pick(
            "同一网络或 Tailscale 里的手机和电脑，打开链接就能看，不用登录，不能评论",
            "Phones and computers on the same network or your Tailscale can view it with a link. No sign-in, no comments",
        )
        .to_string()
    };
    reply(json!({ "enabled": reach.switch == Switch::On, "detail": detail }))
}

#[derive(Deserialize)]
pub(super) struct Choice {
    enabled: bool,
}

/// Turn it on or off; off, no device connects any more once this answers.
pub(super) async fn choose(State(app): State<Arc<App>>, lang: Wording, Body(c): Body<Choice>) -> ApiResult {
    app.other_devices.choose(c.enabled)?;
    setting(State(app), lang).await
}

/// The links that open the frame at `path` on other devices, each named by its network, and what
/// they give or why there are none.
// @project-doc docs/domains/20261209-artifacts.md#other_devices
pub(super) async fn links(app: &Arc<App>, path: &str, l: Lang) -> Value {
    follow(app).await;
    let reach = app.other_devices.reach(l).await;
    let list: Vec<Value> = reach
        .addresses
        .iter()
        .map(|a| {
            json!({ "network": a.network.name(l), "host": a.host, "url": format!("http://{}:{}{path}", a.host, reach.port) })
        })
        .collect();
    let about = if list.is_empty() {
        reach.problem
    } else {
        l.pick(
            "手机或别的电脑连着其中一个网络时，用浏览器打开对应的链接就能看，不用登录。拿到链接的人能看每一版，不能评论。",
            "On a phone or another computer that is on one of these networks, open its link in a browser. No sign-in. Anyone with the link can view every version, but not comment.",
        )
        .to_string()
    };
    json!({ "about": about, "list": list })
}

/// An artifact's links for other devices, at its newest version, for the app to copy.
// @project-doc docs/interfaces/20261031-http_api.md#artifacts
pub(super) async fn artifact_links(
    State(app): State<Arc<App>>,
    UrlPath((id, artifact)): UrlPath<(String, String)>,
    Wording(l): Wording,
) -> ApiResult {
    let path = artifacts::newest(&app, &id, &artifact)?;
    Ok(axum::Json(links(&app, &path, l).await).into_response())
}
