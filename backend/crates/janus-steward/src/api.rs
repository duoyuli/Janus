//! The steward's routes.

use crate::Steward;
use crate::store::channels::ChannelKind;
use axum::Router;
use axum::extract::{Path as UrlPath, State};
use axum::routing::{delete, get, post, put};
use janus_kernel::Kernel;
use janus_kernel::http::{ApiError, ApiResult, Body, Params, ok, reply};
use janus_kernel::http::{HasKernel, Wording};
use serde::Deserialize;
use std::sync::Arc;

impl HasKernel for Steward {
    fn kernel(&self) -> &Kernel {
        &self.k
    }
}

pub fn routes() -> Router<Arc<Steward>> {
    Router::new()
        .route("/api/steward", get(view).delete(forget))
        .route("/api/steward/settings", put(settings))
        .route("/api/steward/consent", post(consent))
        .route("/api/steward/test", post(test))
        .route("/api/steward/collect", post(collect))
        .route("/api/steward/brief", post(brief))
        .route("/api/steward/organize", post(organize))
        .route("/api/steward/briefs/{id}", delete(drop_brief))
        .route("/api/steward/briefs/{id}/seen", post(brief_seen))
        .route("/api/steward/messages", post(message).delete(clear_messages))
        .route("/api/steward/images/{message}/{n}", get(image))
        .route("/api/steward/sources", post(add_source))
        .route("/api/steward/sources/{id}", put(update_source).delete(remove_source))
        .route("/api/steward/sources/{id}/apps", get(apps))
        .route("/api/steward/sources/{id}/collect-kind", post(collect_kind))
        .route("/api/steward/sources/{id}/sign-out", post(sign_out))
        .route("/api/steward/sources/{id}/tidy", post(tidy_now))
        .route("/api/steward/sessions", get(sessions))
        .route("/api/steward/sessions/{n}", delete(drop_session))
        .route("/api/steward/tidy-plans/{id}/run", post(run_tidy_plan))
        .route("/api/steward/tidy-plans/{id}/dismiss", post(dismiss_tidy_plan))
        .route("/api/steward/privacy", put(privacy))
        .route("/api/steward/connect", post(connect_begin))
        .route("/api/steward/connect/{flow}", get(connect_view).put(connect_update).delete(connect_cancel))
        .route("/api/steward/connect/{flow}/login", post(connect_login))
        .route("/api/steward/connect/{flow}/preview", post(connect_preview))
        .route("/api/steward/connect/{flow}/finish", post(connect_finish))
        .route("/api/steward/activity/{id}/undo", post(undo))
        .route("/api/steward/dispatches/{id}/send", post(send_dispatch))
        .route("/api/steward/dispatches/{id}/decline", post(decline_dispatch))
        .route("/api/steward/dispatches/{id}/reopen", post(reopen_dispatch))
        .route("/api/steward/wiki/page", get(wiki_page).put(save_page).delete(delete_page))
        .route("/api/steward/wiki/page/restore", post(restore_page))
        .route("/api/steward/wiki/remote", post(connect_remote).delete(disconnect_remote))
        .route("/api/steward/wiki/remote/sync", post(sync_remote))
        .route("/api/steward/wiki/remote/answer", post(answer_remote))
        .route("/api/steward/suggestions/{id}/adopt", post(adopt_suggestion))
        .route("/api/steward/suggestions/{id}/dismiss", post(dismiss_suggestion))
        .route("/api/steward/follow-ups/{id}", put(edit_follow_up))
        .route("/api/steward/follow-ups/settle", post(settle_follow_ups))
        .route("/api/steward/follow-ups/settle/{id}/undo", post(undo_settled_follow_ups))
        .route("/api/steward/follow-ups/{id}/send", post(send_follow_up))
        .route("/api/steward/routines/{n}", put(save_routine))
        .route("/api/steward/routines/{n}/drafts", get(routine_drafts))
        .route("/api/steward/routines/{n}/{act}", post(act_on_routine))
        .route("/api/steward/channels/{channel}", delete(channel_disconnect))
        .route("/api/steward/channels/{channel}/connect", post(channel_connect))
        .route("/api/steward/channels/{channel}/pin", post(channel_pin))
        .route("/api/steward/channels/{channel}/confirm", post(channel_confirm))
        .route("/api/steward/channels/{channel}/cancel", post(channel_cancel))
        // Where the person's browser comes back from signing a connector in: no token (the
        // browser has none), and only to this Mac (`janus_access::guard`). The
        // `state` it carries is what lets it in, once.
        .route("/oauth/steward/callback", get(oauth_callback))
}

#[derive(Deserialize)]
pub(super) struct ViewQuery {
    /// The brief the page shows; the latest when none.
    brief: Option<String>,
}

#[derive(Deserialize)]
struct DraftsQuery {
    /// The draft shown whole; the latest when none, or when it is gone.
    draft: Option<String>,
}

async fn view(State(app): State<Arc<Steward>>, Params(q): Params<ViewQuery>, Wording(lang): Wording) -> ApiResult {
    reply(app.steward_view(lang, q.brief.as_deref())?)
}

async fn forget(State(app): State<Arc<Steward>>) -> ApiResult {
    reply(app.forget_steward()?)
}

async fn settings(State(app): State<Arc<Steward>>, Body(ask): Body<crate::SettingsAsk>) -> ApiResult {
    reply(app.save_steward_settings(ask)?)
}

async fn consent(State(app): State<Arc<Steward>>, Body(ask): Body<crate::ConsentAsk>) -> ApiResult {
    reply(app.steward_consent(ask)?)
}

async fn test(State(app): State<Arc<Steward>>) -> ApiResult {
    reply(app.test_steward().await?)
}

async fn collect(State(app): State<Arc<Steward>>) -> ApiResult {
    reply(app.collect_steward_now().await?)
}

async fn brief(State(app): State<Arc<Steward>>) -> ApiResult {
    reply(app.steward_brief().await?)
}

async fn organize(State(app): State<Arc<Steward>>) -> ApiResult {
    reply(app.steward_organize_now()?)
}

async fn message(State(app): State<Arc<Steward>>, Body(ask): Body<crate::MessageAsk>) -> ApiResult {
    reply(app.steward_message(ask).await?)
}

/// The `n`th picture (from 1) of a message of the conversation, as it was sent.
async fn image(State(app): State<Arc<Steward>>, UrlPath((message, n)): UrlPath<(String, usize)>) -> ApiResult {
    use axum::response::IntoResponse;
    match app.steward_image(&message, n)? {
        Some((mime, bytes)) => Ok(([(axum::http::header::CONTENT_TYPE, mime)], bytes).into_response()),
        None => Err(ApiError::not_found("没有这张图片")),
    }
}

async fn clear_messages(State(app): State<Arc<Steward>>) -> ApiResult {
    reply(app.clear_steward_messages()?)
}

/// The person looked at brief or draft `id`: it and those before it are not new any more.
async fn brief_seen(State(app): State<Arc<Steward>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    app.see_brief(&id)?;
    ok()
}

async fn drop_brief(State(app): State<Arc<Steward>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    match app.drop_steward_brief(&id)? {
        true => ok(),
        false => Err(ApiError::not_found(format!("简报 {id} 不存在"))),
    }
}

async fn add_source(State(app): State<Arc<Steward>>, Body(ask): Body<crate::NewSource>) -> ApiResult {
    reply(app.add_steward_source(ask)?)
}

/// Which of the sessions kept the app lists: the first `most` of those that match `words`.
#[derive(Deserialize)]
struct SessionsQuery {
    #[serde(default)]
    words: String,
    #[serde(default)]
    most: usize,
}

async fn sessions(
    State(app): State<Arc<Steward>>,
    Params(q): Params<SessionsQuery>,
    Wording(lang): Wording,
) -> ApiResult {
    reply(
        tokio::task::spawn_blocking(move || app.sessions_page(&q.words, q.most, lang))
            .await
            .map_err(anyhow::Error::from)??,
    )
}

async fn drop_session(State(app): State<Arc<Steward>>, UrlPath(n): UrlPath<i64>) -> ApiResult {
    match tokio::task::spawn_blocking(move || app.drop_session(n)).await.map_err(anyhow::Error::from)?? {
        true => ok(),
        false => Err(ApiError::not_found("没有这个会话，可能已经删掉了")),
    }
}

async fn update_source(
    State(app): State<Arc<Steward>>,
    UrlPath(id): UrlPath<String>,
    Body(ask): Body<crate::SourceEdit>,
) -> ApiResult {
    match app.update_steward_source(&id, ask)? {
        Some(s) => reply(s),
        None => Err(ApiError::not_found(format!("信息源 {id} 不存在"))),
    }
}

async fn remove_source(State(app): State<Arc<Steward>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    match app.remove_steward_source(&id)? {
        true => ok(),
        false => Err(ApiError::not_found(format!("信息源 {id} 不存在"))),
    }
}

async fn apps(State(app): State<Arc<Steward>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    reply(app.notification_apps(&id)?)
}

async fn tidy_now(State(app): State<Arc<Steward>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    reply(app.steward_tidy_now(&id)?)
}

async fn run_tidy_plan(
    State(app): State<Arc<Steward>>,
    UrlPath(id): UrlPath<String>,
    Body(ask): Body<crate::RunTidyPlan>,
) -> ApiResult {
    reply(app.run_tidy_plan(&id, ask)?)
}

async fn dismiss_tidy_plan(State(app): State<Arc<Steward>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    reply(app.dismiss_tidy_plan(&id)?)
}

async fn undo(State(app): State<Arc<Steward>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    reply(app.undo_steward(&id).await?)
}

async fn send_dispatch(
    State(app): State<Arc<Steward>>,
    UrlPath(id): UrlPath<String>,
    Body(ask): Body<crate::DraftSend>,
) -> ApiResult {
    reply(app.send_steward_draft(&id, ask, crate::store::Via::App)?)
}

async fn decline_dispatch(State(app): State<Arc<Steward>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    reply(app.decline_steward_draft(&id)?)
}

async fn reopen_dispatch(State(app): State<Arc<Steward>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    reply(app.reopen_steward_draft(&id)?)
}

/// A page of the wiki, by its path; to open one, any of its names does (a follow-up has its title).
#[derive(Deserialize)]
pub(super) struct PageQuery {
    name: String,
}

async fn wiki_page(State(app): State<Arc<Steward>>, Params(q): Params<PageQuery>, Wording(lang): Wording) -> ApiResult {
    match app.wiki().resolve(&q.name) {
        Some(path) => reply(app.wiki_page_view(&path, lang)?),
        None => Err(ApiError::not_found(format!("没有「{}」这一页", q.name))),
    }
}

async fn save_page(State(app): State<Arc<Steward>>, Body(ask): Body<crate::PageSave>) -> ApiResult {
    reply(app.save_wiki_page(ask)?)
}

async fn delete_page(State(app): State<Arc<Steward>>, Params(q): Params<PageQuery>) -> ApiResult {
    reply(app.delete_wiki_page(&q.name)?)
}

async fn restore_page(State(app): State<Arc<Steward>>, Body(ask): Body<crate::PageRestore>) -> ApiResult {
    reply(app.restore_wiki_page(ask)?)
}

async fn adopt_suggestion(State(app): State<Arc<Steward>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    reply(app.adopt_suggestion(&id)?)
}

async fn dismiss_suggestion(State(app): State<Arc<Steward>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    reply(app.dismiss_suggestion(&id)?)
}

async fn edit_follow_up(
    State(app): State<Arc<Steward>>,
    UrlPath(id): UrlPath<String>,
    Body(ask): Body<crate::FollowUpMark>,
) -> ApiResult {
    reply(app.mark_follow_up(&id, ask.state)?)
}

async fn settle_follow_ups(State(app): State<Arc<Steward>>, Body(ask): Body<crate::SettleAsk>) -> ApiResult {
    reply(app.settle_follow_ups(ask)?)
}

async fn undo_settled_follow_ups(State(app): State<Arc<Steward>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    reply(app.undo_settled_follow_ups(&id)?)
}

async fn send_follow_up(
    State(app): State<Arc<Steward>>,
    UrlPath(id): UrlPath<String>,
    Body(ask): Body<crate::FollowUpSend>,
) -> ApiResult {
    reply(app.send_follow_up(&id, ask)?)
}

/// Change a routine: its terms whole (`RoutineTerms`), as the person wrote them.
async fn save_routine(
    State(app): State<Arc<Steward>>,
    UrlPath(n): UrlPath<i64>,
    Body(terms): Body<crate::store::routines::RoutineTerms>,
) -> ApiResult {
    reply(app.save_routine(n, terms)?)
}

/// What routine `n` wrote: the days there are, and one of them whole.
async fn routine_drafts(
    State(app): State<Arc<Steward>>,
    UrlPath(n): UrlPath<i64>,
    Params(q): Params<DraftsQuery>,
    Wording(lang): Wording,
) -> ApiResult {
    match app.routine_drafts_view(n, q.draft.as_deref(), lang)? {
        Some(view) => reply(view),
        None => Err(ApiError::not_found(crate::routines::gone(n))),
    }
}

/// `act` on a routine or a proposal (`RoutineAct`).
async fn act_on_routine(State(app): State<Arc<Steward>>, UrlPath((n, act)): UrlPath<(i64, String)>) -> ApiResult {
    match crate::routines::RoutineAct::parse(&act) {
        Some(act) => reply(app.act_on_routine(n, act)?),
        None => Err(ApiError::not_found(format!("没有这个操作：{act}"))),
    }
}

/// The chat channel a path names.
fn channel_of(name: &str) -> Result<ChannelKind, ApiError> {
    ChannelKind::parse(name).ok_or_else(|| ApiError::not_found(format!("没有这个聊天渠道：{name}")))
}

async fn channel_connect(
    State(app): State<Arc<Steward>>,
    UrlPath(channel): UrlPath<String>,
    Body(ask): Body<crate::channels::ConnectAsk>,
) -> ApiResult {
    reply(app.channel_connect(channel_of(&channel)?, ask)?)
}

async fn channel_confirm(State(app): State<Arc<Steward>>, UrlPath(channel): UrlPath<String>) -> ApiResult {
    reply(app.channel_confirm(channel_of(&channel)?)?)
}

/// The number the person's phone shows while binding a channel.
#[derive(Deserialize)]
pub(super) struct Pin {
    code: String,
}

async fn channel_pin(
    State(app): State<Arc<Steward>>,
    UrlPath(channel): UrlPath<String>,
    Body(body): Body<Pin>,
) -> ApiResult {
    reply(app.channel_pin(channel_of(&channel)?, &body.code)?)
}

async fn channel_cancel(State(app): State<Arc<Steward>>, UrlPath(channel): UrlPath<String>) -> ApiResult {
    reply(app.channel_cancel(channel_of(&channel)?)?)
}

async fn channel_disconnect(State(app): State<Arc<Steward>>, UrlPath(channel): UrlPath<String>) -> ApiResult {
    reply(app.channel_disconnect(channel_of(&channel)?)?)
}

async fn collect_kind(
    State(app): State<Arc<Steward>>,
    UrlPath(id): UrlPath<String>,
    Body(ask): Body<crate::connectors::CollectKindAsk>,
) -> ApiResult {
    reply(app.collect_kind(&id, ask)?)
}

async fn sign_out(State(app): State<Arc<Steward>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    reply(app.sign_out_connector(&id)?)
}

async fn privacy(State(app): State<Arc<Steward>>, Body(ask): Body<crate::connectors::PrivacyAsk>) -> ApiResult {
    reply(app.save_steward_privacy(ask)?)
}

async fn connect_begin(State(app): State<Arc<Steward>>, Body(ask): Body<crate::connectors::ConnectAsk>) -> ApiResult {
    reply(app.connect_begin(ask).await?)
}

async fn connect_view(State(app): State<Arc<Steward>>, UrlPath(flow): UrlPath<String>) -> ApiResult {
    reply(app.connect_view(&flow)?)
}

async fn connect_update(
    State(app): State<Arc<Steward>>,
    UrlPath(flow): UrlPath<String>,
    Body(ask): Body<crate::connectors::ConnectAsk>,
) -> ApiResult {
    reply(app.connect_update(&flow, ask).await?)
}

async fn connect_cancel(State(app): State<Arc<Steward>>, UrlPath(flow): UrlPath<String>) -> ApiResult {
    reply(app.connect_cancel(&flow))
}

async fn connect_login(State(app): State<Arc<Steward>>, UrlPath(flow): UrlPath<String>) -> ApiResult {
    reply(app.connect_login(&flow).await?)
}

async fn connect_preview(
    State(app): State<Arc<Steward>>,
    UrlPath(flow): UrlPath<String>,
    Body(choice): Body<crate::connectors::ConnectChoice>,
) -> ApiResult {
    reply(app.connect_preview(&flow, choice).await?)
}

async fn connect_finish(
    State(app): State<Arc<Steward>>,
    UrlPath(flow): UrlPath<String>,
    Body(choice): Body<crate::connectors::ConnectChoice>,
) -> ApiResult {
    reply(app.connect_finish(&flow, choice)?)
}

#[derive(Deserialize)]
pub(super) struct CallbackQuery {
    #[serde(default)]
    code: String,
    #[serde(default)]
    state: String,
    iss: Option<String>,
}

async fn oauth_callback(
    State(app): State<Arc<Steward>>,
    Params(q): Params<CallbackQuery>,
) -> axum::response::Html<String> {
    let ok = !q.code.is_empty() && app.oauth_callback(&q.code, &q.state, q.iss.as_deref()).await;
    axum::response::Html(crate::connectors::callback_page(ok, app.k.language()))
}

async fn connect_remote(State(app): State<Arc<Steward>>, Body(ask): Body<crate::RemoteAsk>) -> ApiResult {
    reply(app.connect_wiki_remote(ask).await?)
}

async fn disconnect_remote(State(app): State<Arc<Steward>>) -> ApiResult {
    reply(app.disconnect_wiki_remote().await?)
}

async fn sync_remote(State(app): State<Arc<Steward>>) -> ApiResult {
    reply(app.sync_wiki_now().await?)
}

async fn answer_remote(State(app): State<Arc<Steward>>, Body(ask): Body<crate::AnswerAsk>) -> ApiResult {
    reply(app.answer_wiki_remote(ask).await?)
}
