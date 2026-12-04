//! The personal assistant, for the app on this Mac only: what it holds is the person's most
//! private material, so no paired browser or phone reaches any of these routes.
// @project-doc docs/interfaces/20261031-http_api.md#assistant

use super::Wording;
use super::{ApiError, ApiResult, Body, Params, app_only, reply};
use crate::orchestrator::App;
use axum::Router;
use axum::extract::{Path as UrlPath, State};
use axum::middleware::from_fn_with_state;
use axum::routing::{delete, get, post, put};
use serde::Deserialize;
use serde_json::Value;
use std::sync::Arc;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/assistant", get(view).delete(forget))
        .route("/api/assistant/settings", put(settings))
        .route("/api/assistant/consent", post(consent))
        .route("/api/assistant/test", post(test))
        .route("/api/assistant/collect", post(collect))
        .route("/api/assistant/brief", post(brief))
        .route("/api/assistant/briefs/{id}", delete(drop_brief))
        .route("/api/assistant/messages", post(message).delete(clear_messages))
        .route("/api/assistant/images/{message}/{n}", get(image))
        .route("/api/assistant/typing", post(typing))
        .route("/api/assistant/sources", post(add_source))
        .route("/api/assistant/sources/{id}", put(update_source).delete(remove_source))
        .route("/api/assistant/sources/{id}/apps", get(apps))
        .route("/api/assistant/proposals/{id}/approve", post(approve))
        .route("/api/assistant/proposals/{id}/dismiss", post(dismiss))
        .route("/api/assistant/log/{id}/undo", post(undo))
        .route("/api/assistant/drafts/{id}/send", post(send_draft))
        .route("/api/assistant/drafts/{id}/decline", post(decline_draft))
        .route("/api/assistant/memory", post(add_memory))
        .route("/api/assistant/memory/{id}", put(edit_memory).delete(drop_memory))
        .route("/api/assistant/todos/{id}", put(edit_todo).delete(drop_todo))
        .route("/api/assistant/weixin", delete(weixin_disconnect))
        .route("/api/assistant/weixin/connect", post(weixin_connect))
        .route("/api/assistant/weixin/pin", post(weixin_pin))
        .route("/api/assistant/weixin/cancel", post(weixin_cancel))
        .route_layer(from_fn_with_state("个人助理", app_only))
}

#[derive(Deserialize)]
pub(super) struct ViewQuery {
    /// The brief the page shows; the latest when none.
    brief: Option<String>,
}

async fn view(State(app): State<Arc<App>>, Params(q): Params<ViewQuery>, Wording(lang): Wording) -> ApiResult {
    reply(app.assistant_view(lang, q.brief.as_deref())?)
}

async fn forget(State(app): State<Arc<App>>) -> ApiResult {
    reply(app.forget_assistant()?)
}

async fn settings(State(app): State<Arc<App>>, Body(body): Body<Value>) -> ApiResult {
    reply(app.save_assistant_settings(&body)?)
}

async fn consent(State(app): State<Arc<App>>, Body(body): Body<Value>) -> ApiResult {
    reply(app.assistant_consent(&body)?)
}

async fn test(State(app): State<Arc<App>>) -> ApiResult {
    reply(app.test_assistant().await?)
}

async fn collect(State(app): State<Arc<App>>) -> ApiResult {
    reply(app.collect_assistant(crate::assistant::SourceKind::ALL).await?)
}

async fn brief(State(app): State<Arc<App>>) -> ApiResult {
    reply(app.assistant_brief().await?)
}

async fn message(State(app): State<Arc<App>>, Body(body): Body<Value>) -> ApiResult {
    reply(app.assistant_message(&body).await?)
}

/// The `n`th picture (from 1) of a message of the conversation, as it was sent.
async fn image(State(app): State<Arc<App>>, UrlPath((message, n)): UrlPath<(String, usize)>) -> ApiResult {
    use axum::response::IntoResponse;
    match app.assistant_image(&message, n)? {
        Some((mime, bytes)) => Ok(([(axum::http::header::CONTENT_TYPE, mime)], bytes).into_response()),
        None => Err(ApiError::not_found("没有这张图片")),
    }
}

async fn typing(State(app): State<Arc<App>>) -> ApiResult {
    reply(app.assistant_typing())
}

async fn clear_messages(State(app): State<Arc<App>>) -> ApiResult {
    reply(app.clear_assistant_messages()?)
}

async fn drop_brief(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    match app.drop_assistant_brief(&id)? {
        true => reply(serde_json::json!({ "ok": true })),
        false => Err(ApiError::not_found(format!("简报 {id} 不存在"))),
    }
}

async fn add_source(State(app): State<Arc<App>>, Body(body): Body<Value>) -> ApiResult {
    reply(app.add_assistant_source(&body)?)
}

async fn update_source(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Body(body): Body<Value>,
) -> ApiResult {
    match app.update_assistant_source(&id, &body)? {
        Some(s) => reply(s),
        None => Err(ApiError::not_found(format!("信息源 {id} 不存在"))),
    }
}

async fn remove_source(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    match app.remove_assistant_source(&id)? {
        true => reply(serde_json::json!({ "ok": true })),
        false => Err(ApiError::not_found(format!("信息源 {id} 不存在"))),
    }
}

async fn apps(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    reply(app.notification_apps(&id)?)
}

async fn approve(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>, Body(body): Body<Value>) -> ApiResult {
    reply(app.approve_proposal(&id, &body)?)
}

async fn dismiss(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    reply(app.dismiss_proposal(&id)?)
}

async fn undo(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    reply(app.undo_assistant(&id).await?)
}

async fn send_draft(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>, Body(body): Body<Value>) -> ApiResult {
    reply(app.send_assistant_draft(&id, &body)?)
}

async fn decline_draft(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    reply(app.decline_assistant_draft(&id)?)
}

async fn add_memory(State(app): State<Arc<App>>, Body(body): Body<Value>) -> ApiResult {
    reply(app.add_assistant_memory(&body)?)
}

async fn edit_memory(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>, Body(body): Body<Value>) -> ApiResult {
    reply(app.edit_assistant_memory(&id, Some(&body))?)
}

async fn drop_memory(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    reply(app.edit_assistant_memory(&id, None)?)
}

async fn edit_todo(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>, Body(body): Body<Value>) -> ApiResult {
    reply(app.edit_assistant_todo(&id, Some(&body))?)
}

async fn drop_todo(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    reply(app.edit_assistant_todo(&id, None)?)
}

async fn weixin_connect(State(app): State<Arc<App>>) -> ApiResult {
    reply(app.weixin_connect()?)
}

/// The number the person's phone shows while binding WeChat.
#[derive(Deserialize)]
pub(super) struct Pin {
    code: String,
}

async fn weixin_pin(State(app): State<Arc<App>>, Body(body): Body<Pin>) -> ApiResult {
    reply(app.weixin_pin(&body.code)?)
}

async fn weixin_cancel(State(app): State<Arc<App>>) -> ApiResult {
    reply(app.weixin_cancel()?)
}

async fn weixin_disconnect(State(app): State<Arc<App>>) -> ApiResult {
    reply(app.weixin_disconnect()?)
}
