//! The agents' HTTP routes (docs/interfaces/20261213-http_api_routes.md#routes): the runtimes and
//! what installing them printed, what of the home folder agents see, an agent's environment and the
//! editor's help with it, copying this Mac's configuration, and usage across every run with the
//! prices its estimate uses, and saving an agent. Checking and signing one in are the session
//! layer's (`janus_session::api`); deleting one asks whether a run holds it, so the service serves
//! that.

use crate::Agents;
use crate::kinds::AgentKind;
use crate::usage::period_usage;
use crate::usage::prices;
use crate::usage::view as summary;
use axum::Router;
use axum::extract::{Path as UrlPath, State};
use axum::http::header;
use axum::response::IntoResponse;
use axum::routing::{get, post};
use janus_base::wire_enum;
use janus_kernel::Kernel;
use janus_kernel::http::{ApiError, ApiResult, Body, HasKernel, Params, Wording, reply};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

impl HasKernel for Agents {
    fn kernel(&self) -> &Kernel {
        &self.k
    }
}

/// The agents' routes, over the service object; the service merges them with the others.
// @project-doc docs/interfaces/20261213-http_api_routes.md#routes
pub fn routes() -> Router<Arc<Agents>> {
    Router::new()
        .route("/api/setup/agents", post(save_agent))
        .route("/api/agents/local-config", get(local_config))
        .route("/api/agents/new-id", get(suggest_id))
        .route("/api/agents/env-template", post(env_template))
        .route("/api/agents/{id}/env", get(agent_env))
        .route("/api/agents/{id}/quota/clear", post(quota_back))
        .route("/api/runtimes", get(runtimes))
        .route("/api/runtimes/{id}/{action}", post(runtime_action))
        .route("/api/runtimes/{id}/log", get(runtime_log))
        .route("/api/computer-use/prepare", post(prepare_computer_use))
        .route("/api/host-env", get(host_env).put(save_host_env))
        .route("/api/host-env/try", post(try_host_command))
        .route("/api/feedback/logs", post(feedback_logs))
        .route("/api/usage", get(usage))
        .route("/api/prices/sync", post(sync_prices))
}

async fn save_agent(State(agents): State<Arc<Agents>>, Body(input): Body<crate::AgentInput>) -> ApiResult {
    let saved = agents.save_agent(&input)?;
    // A new one's copy of the program that operates this Mac, if its kind has one.
    agents.prepare_computer_use();
    reply(saved)
}

/// Get the program that operates this Mac again, now: 「重试」 on an Agent's line about it. It goes
/// on in the background; the line follows the agents on the global stream.
async fn prepare_computer_use(State(agents): State<Arc<Agents>>) -> ApiResult {
    agents.prepare_computer_use();
    reply(json!({ "ok": true }))
}

/// 「已经好了」 beside an Agent found out of quota: it has some again.
// @project-doc docs/domains/20261031-run_lifecycle.md#quota
async fn quota_back(State(agents): State<Arc<Agents>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    if agents.k.db.get::<crate::Agent>(&id)?.is_none() {
        return Err(ApiError::not_found(format!("Agent {id} 不存在")));
    }
    agents.quota_back(&id)?;
    reply(agents.agent(&id)?)
}

wire_enum! {
    /// What `/api/runtimes/{id}/{action}` does with a runtime.
    enum RuntimeAction {
        /// Install a version (the body's, else the newest). On a pinned runtime, this resumes
        /// automatic updates: the pin goes, and the newest version installed is switched to
        /// without downloading it again.
        Install = "install",
        /// Switch to an installed version and pin it: automatic updates leave it alone.
        Use = "use",
    }
}

/// What of the person's home agents do not see. It names what is in the home folder and decides
/// what agents can reach, so only the app on this Mac may use it.
// @project-doc docs/operations/20261031-security.md#host_env
async fn host_env(State(agents): State<Arc<Agents>>) -> ApiResult {
    reply(agents.host_env()?)
}

async fn save_host_env(State(agents): State<Arc<Agents>>, Body(body): Body<Value>) -> ApiResult {
    reply(agents.save_host_env(&body)?)
}

#[derive(Deserialize)]
struct HostCommand {
    #[serde(default)]
    command: String,
}

/// Run a command as the person and as an agent would, to compare: the app on this Mac only, as it
/// runs what it is given.
async fn try_host_command(State(agents): State<Arc<Agents>>, Body(c): Body<HostCommand>) -> ApiResult {
    reply(agents.try_host_command(&c.command).await?)
}

/// An agent's environment with every value, private ones included, for the editor. Like MCP
/// values, it goes to this Mac's own programs only (`janus_access::guard`).
// @project-doc docs/operations/20261031-security.md#secrets
async fn agent_env(State(agents): State<Arc<Agents>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    let mut env = agents.agent_env(&id)?;
    env["envText"] = json!(crate::env_text::env_text(&env["env"]));
    reply(env)
}

#[derive(Deserialize)]
struct LocalConfigQuery {
    kind: String,
    source: Option<String>,
}

/// What 「复制本机配置」 would bring into an Agent of `kind`: the files and variable names, never
/// their values.
async fn local_config(State(agents): State<Arc<Agents>>, Params(q): Params<LocalConfigQuery>) -> ApiResult {
    reply(crate::local_config::local_preview(&q.kind, q.source.as_deref().unwrap_or(""), &agents.k.cfg.host_home)?)
}

/// The ACP runtimes: installed versions, the newest known one, and any install in progress, each
/// with its runtime line in `lang` (`runtimes::view`).
fn runtimes_in(agents: &Agents, lang: janus_base::lang::Lang) -> Value {
    let list = crate::runtimes::view::dress(agents.runtimes(), janus_base::util::now_ms(), lang);
    json!({ "runtimes": list, "dir": agents.k.cfg.layout.runtimes() })
}

async fn runtimes(State(agents): State<Arc<Agents>>, Wording(lang): Wording) -> ApiResult {
    reply(runtimes_in(&agents, lang))
}

/// `install` (body: optional `version`) or `use` an installed `version`. Installs run in the
/// background; the app follows `GET /api/runtimes`. `use` pins the version; `install` on a pinned
/// runtime resumes automatic updates.
async fn runtime_action(
    State(agents): State<Arc<Agents>>,
    UrlPath((id, action)): UrlPath<(String, String)>,
    Wording(lang): Wording,
    body: Option<Body<RuntimeVersion>>,
) -> ApiResult {
    let action = RuntimeAction::parse(&action).ok_or_else(|| ApiError::not_found(format!("没有这个操作：{action}")))?;
    let kind = AgentKind::parse(&id).ok_or_else(|| ApiError::not_found(format!("没有这个运行组件：{id}")))?;
    let version = body.and_then(|Body(b)| b.version).filter(|v| !v.is_empty());
    match action {
        RuntimeAction::Install => agents.start_runtime_install(kind, version),
        RuntimeAction::Use => agents.use_runtime_version(kind, version.as_deref().unwrap_or("")),
    }?;
    reply(runtimes_in(&agents, lang))
}

/// The runtime version to install or use: `{version?}`; none installs the pinned one.
#[derive(Deserialize)]
struct RuntimeVersion {
    version: Option<String>,
}

/// What installing and updating one runtime printed (`logs/runtimes/<id>.log`).
async fn runtime_log(State(agents): State<Arc<Agents>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    if !crate::runtimes::has_log(&id) {
        return Err(ApiError::not_found(format!("没有这个运行组件：{id}")));
    }
    let path = agents.k.cfg.layout.runtime_log(&id);
    if !path.is_file() {
        return Err(ApiError::not_found("还没有安装记录"));
    }
    let text = std::fs::read_to_string(&path).map_err(|_| ApiError::bad_request("这个文件不是文本"))?;
    Ok(([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], text).into_response())
}

#[derive(Deserialize)]
struct SuggestQuery {
    kind: String,
    name: Option<String>,
}

async fn suggest_id(State(agents): State<Arc<Agents>>, Params(q): Params<SuggestQuery>) -> ApiResult {
    reply(json!({ "id": agents.suggest_agent_id(&q.kind, q.name.as_deref().unwrap_or(""))? }))
}

/// An agent's environment text and the auth whose template to bring in: `{text, kind, auth}`.
#[derive(Deserialize)]
struct EnvText {
    #[serde(default)]
    text: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    auth: String,
}

/// The environment text with its auth's template brought in: the template's lines for variables
/// the text does not set yet, after what is there.
async fn env_template(Body(e): Body<EnvText>) -> ApiResult {
    let template = AgentKind::parse(&e.kind)
        .and_then(|kind| kind.profile().catalog.auths.iter().find(|a| a.id.as_str() == e.auth))
        .and_then(|a| a.template)
        .ok_or_else(|| ApiError::bad_request("这种认证方式没有模板"))?;
    reply(json!({ "text": crate::env_text::with_template(&e.text, template) }))
}

#[derive(Deserialize)]
struct PeriodQuery {
    /// `week`, `days30`, `thisMonth` or `lastMonth`, in Janus's time zone.
    period: String,
}

/// A period's usage as the settings page shows it: its lines worded in `lang` (`usage::view`), and
/// the usage itself (`usage`).
// @project-doc docs/architecture/20261206-macos_run_page.md#usage_summary
async fn usage(State(agents): State<Arc<Agents>>, Params(q): Params<PeriodQuery>, Wording(lang): Wording) -> ApiResult {
    let zone = agents.k.time_zone();
    let now = janus_base::util::now_ms();
    let period = summary::Period::parse(&q.period)
        .ok_or_else(|| ApiError::bad_request(format!("没有这个区间：{}", q.period)))?;
    let (from, to) = summary::range(period, now, &zone).ok_or_else(|| ApiError::bad_request("算不出这个区间"))?;
    let prices = agents.prices();
    let usage = period_usage::of(&agents.k.db, from, to, &zone, prices.as_deref())?;
    reply(json!({ "summary": summary::summary(&usage, now, &zone, lang), "usage": usage }))
}

/// Download the models.dev list now instead of waiting for the daily sync: where it came from,
/// when, and how many models it priced.
// @project-doc docs/interfaces/20261213-usage.md#prices
async fn sync_prices(State(agents): State<Arc<Agents>>) -> ApiResult {
    let table = agents.sync_prices(true).await?;
    reply(json!({ "source": prices::SOURCE, "fetchedAt": table.fetched_at, "count": table.models.len() }))
}

#[cfg(test)]
mod tests {
    use crate::testkit::agents;
    use janus_kernel::testkit::serve;

    /// The routes answer over the service object alone.
    #[tokio::test]
    async fn the_routes_answer_over_the_agents_alone() {
        let agents = agents(&janus_base::testkit::scratch::dir("agents-api"));
        let base = serve(super::routes().with_state(agents.clone()), agents.k.clone()).await;
        let http = reqwest::Client::builder().no_proxy().build().unwrap();
        assert_eq!(http.get(format!("{base}/api/host-env")).send().await.unwrap().status(), 200);
        assert_eq!(http.get(format!("{base}/api/runtimes?lang=en")).send().await.unwrap().status(), 200);
        let unknown = http.get(format!("{base}/api/runtimes/nope/log")).send().await.unwrap();
        assert_eq!(unknown.status(), 404);

        let codex = crate::testkit::test_agent("codex", "codex", serde_json::json!({ "outOfQuotaAt": 5 }));
        agents.k.db.put_config(janus_store::ConfigKind::Agent, "codex", &codex, 1).unwrap();
        let back = http.post(format!("{base}/api/agents/codex/quota/clear")).send().await.unwrap();
        assert_eq!(back.status(), 200);
        assert_eq!(agents.agent("codex").unwrap().out_of_quota_at, None);
        let unknown = http.post(format!("{base}/api/agents/nope/quota/clear")).send().await.unwrap();
        assert_eq!(unknown.status(), 404);
    }
}

#[derive(Deserialize)]
struct LogsBody {
    /// The problem's `logs`; none for one of no object.
    #[serde(default)]
    of: Option<janus_base::problem::Logs>,
}

/// The logs that go with a problem the person reports (`Agents::feedback_logs`): for the app,
/// which opens GitHub's new-issue page with them for the person to read and submit.
// @project-doc docs/interfaces/20261031-http_api.md#feedback_logs
async fn feedback_logs(State(agents): State<Arc<Agents>>, Wording(l): Wording, Body(b): Body<LogsBody>) -> ApiResult {
    let text = janus_kernel::http::blocking(move || Ok(agents.feedback_logs(b.of.as_ref(), l)?)).await?;
    reply(json!({ "text": text }))
}
