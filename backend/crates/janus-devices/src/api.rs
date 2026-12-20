//! The pairing routes and the network switch (docs/interfaces/20261213-http_api_routes.md#routes):
//! a code for the app's QR code and a device claiming it, the paired devices and unpairing one,
//! and phone access. What decides who gets in only the app on this Mac may do (`app_only`).

use crate::guard::unauthorized;
use crate::{COOKIE, ClaimRefused, Devices};
use axum::extract::{Extension, Path as UrlPath, State};
use axum::http::{HeaderValue, header};
use axum::middleware::from_fn_with_state;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use janus_kernel::Kernel;
use janus_kernel::http::{ApiError, ApiResult, Body, Client, HasKernel, app_only, ok, reply};
use serde_json::{Value, json};
use std::sync::Arc;

/// How long the device cookie lives: the longest a browser keeps one (400 days).
const COOKIE_MAX_AGE: i64 = 400 * 24 * 3600;

impl HasKernel for Devices {
    fn kernel(&self) -> &Kernel {
        &self.k
    }
}

/// The devices' routes; the service merges them with the rest.
// @project-doc docs/interfaces/20261213-http_api_routes.md#routes
pub fn routes() -> Router<Arc<Devices>> {
    Router::new()
        .route("/api/devices", get(list))
        .route("/api/devices/pairing", post(pairing).route_layer(from_fn_with_state("配对码", app_only)))
        .route("/api/devices/claim", post(claim))
        .route("/api/devices/me", get(me))
        .route("/api/devices/{id}", delete(revoke).route_layer(from_fn_with_state("取消配对", app_only)))
        .route(
            "/api/phone-access",
            get(phone_access).merge(put(save_phone_access).route_layer(from_fn_with_state("手机访问的开关", app_only))),
        )
}

/// A new pairing code and where to open it, for the app's QR code.
async fn pairing(State(app): State<Arc<Devices>>) -> ApiResult {
    reply(app.new_pairing()?)
}

/// Pair the device that opened a code: it gets its cookie.
async fn claim(State(app): State<Arc<Devices>>, Body(body): Body<Value>) -> Response {
    match app.claim_device(&body) {
        Ok((device, token)) => {
            let cookie = format!("{COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={COOKIE_MAX_AGE}");
            let mut resp = Json(json!({ "id": device.id, "name": device.name })).into_response();
            resp.headers_mut().insert(header::SET_COOKIE, HeaderValue::from_str(&cookie).expect("hex token"));
            resp
        }
        Err(ClaimRefused::Invalid(why)) => ApiError::bad_request(why).into_response(),
        Err(ClaimRefused::BadCode) => {
            unauthorized("配对码不对或已经过期：在 Mac 上的「设置 › 手机访问」重新显示二维码，再扫一次")
        }
    }
}

/// The device the request comes from.
async fn me(State(app): State<Arc<Devices>>, Extension(client): Extension<Client>) -> Response {
    match client {
        Client::Device(id) => match app.list().into_iter().find(|d| d.id == id) {
            Some(d) => Json(json!({ "id": d.id, "name": d.name })).into_response(),
            None => unauthorized("这台设备已经取消配对"),
        },
        Client::App => unauthorized("本机的 Janus 应用不是配对的设备"),
    }
}

async fn list(State(app): State<Arc<Devices>>) -> ApiResult {
    reply(app.list())
}

/// Unpair a device: only the app on this Mac may.
async fn revoke(State(app): State<Arc<Devices>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    match app.revoke_device(&id)? {
        true => ok(),
        false => Err(ApiError::not_found("没有这台设备")),
    }
}

async fn phone_access(State(app): State<Arc<Devices>>) -> ApiResult {
    reply(app.phone_access(app.k.language()))
}

/// Turn the network switch: only the app on this Mac may, so a paired device cannot open Janus to
/// the network it is on. The listener starts or stops at once.
async fn save_phone_access(State(app): State<Arc<Devices>>, Body(body): Body<Value>) -> ApiResult {
    app.save_phone_access(&body)?;
    app.apply_lan();
    reply(app.phone_access(app.k.language()))
}
