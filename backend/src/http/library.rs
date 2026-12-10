//! The resource library: skills, MCP servers and the Git sources they come from.
// @project-doc docs/interfaces/20261031-http_api.md#library

use super::Wording;
use super::{ApiError, ApiResult, Body, ok, reply};
use crate::library::Resource;
use crate::orchestrator::App;
use crate::wire::wire_enum;
use axum::extract::{Path as UrlPath, State};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

/// The library, with what the screens say about each item and source in `lang`
/// (`setup_view::library`).
pub(super) async fn library(State(app): State<Arc<App>>, Wording(lang): Wording) -> ApiResult {
    let mut lib = app.library_view()?;
    crate::setup_view::library::dress_library(&mut lib, lang);
    reply(lib)
}

/// Code mode: whether the MCP router gives `run_code`.
// @project-doc docs/interfaces/20261031-http_api.md#library
pub(super) async fn save_code_mode(State(app): State<Arc<App>>, Body(body): Body<Value>) -> ApiResult {
    reply(app.save_code_mode(&body)?)
}

/// The library's settings: whether a Git source with news is updated on its own.
// @project-doc docs/domains/20261116-resource_library.md#sources
pub(super) async fn save_settings(State(app): State<Arc<App>>, Body(body): Body<Value>) -> ApiResult {
    reply(app.save_library_settings(&body)?)
}

pub(super) async fn resource(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Wording(lang): Wording,
) -> ApiResult {
    let mut item = app.item_view(&id)?;
    crate::setup_view::library::dress_item(&mut item, lang);
    reply(item)
}

/// A saved server as the MCP editor starts from it, with its values: the draft, written as a
/// command line and as JSON. Only the app on this Mac and paired devices get it, the only clients
/// `devices::guard` lets reach any route.
// @project-doc docs/domains/20261116-resource_library.md#mcp
// @project-doc docs/operations/20261031-security.md#secrets
pub(super) async fn mcp_draft(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Wording(lang): Wording,
) -> ApiResult {
    use crate::setup_view::mcp_draft;
    let values = app.mcp_values_view(&id)?;
    let draft = mcp_draft::Draft::of_item(&app.item_view(&id)?, &values["values"]);
    reply(mcp_draft::edit(draft, None, None, lang))
}

/// One edit in the MCP editor: `{draft, line?, text?}`.
#[derive(Deserialize)]
pub(super) struct DraftEdit {
    #[serde(default)]
    draft: crate::setup_view::mcp_draft::Draft,
    line: Option<String>,
    text: Option<String>,
}

/// The draft with a typed command line or JSON comes back as the editor draws it
/// (`setup_view::mcp_draft::edit`).
pub(super) async fn edit_mcp_draft(Wording(lang): Wording, Body(e): Body<DraftEdit>) -> ApiResult {
    reply(crate::setup_view::mcp_draft::edit(e.draft, e.line.as_deref(), e.text.as_deref(), lang))
}

/// The community's skills and servers 推荐 lists on each library tab, with what the library has
/// already.
// @project-doc docs/domains/20261116-resource_library.md#recommended
pub(super) async fn recommended(State(app): State<Arc<App>>, Wording(lang): Wording) -> ApiResult {
    reply(crate::setup_view::recommended::list(&app.library_view()?, lang))
}

wire_enum! {
    /// What kind of recommendation `POST /api/library/recommended/add` adds.
    enum RecommendedKind {
        Skill = "skill",
        Mcp = "mcp",
    }
}

/// The body of `POST /api/library/recommended/add`: which recommendation to add.
#[derive(Deserialize)]
pub(super) struct AddRecommended {
    kind: RecommendedKind,
    id: String,
}

/// Add a recommended skill or server (`{kind: "skill" | "mcp", id}`). A skill is imported from its GitHub repository,
/// through the library's source for the whole repository when there is one, else by adding that
/// source first. A server that needs nothing is added at once; one that needs a key comes back as
/// `editor`, the draft and what to fill in, for the MCP editor to open on. `message` says what was
/// done.
// @project-doc docs/domains/20261116-resource_library.md#recommended
pub(super) async fn add_recommended(
    State(app): State<Arc<App>>,
    Wording(lang): Wording,
    Body(AddRecommended { kind, id }): Body<AddRecommended>,
) -> ApiResult {
    use crate::lang::tr;
    use crate::setup_view::{mcp_draft, recommended};
    let names =
        |items: &[Resource]| items.iter().map(|i| i.name.clone()).collect::<Vec<_>>().join(lang.pick("、", ", "));
    match kind {
        RecommendedKind::Skill => {
            let s =
                recommended::SKILLS.iter().find(|s| s.id() == id).ok_or_else(|| ApiError::not_found("没有这个推荐"))?;
            let source = app.repo_source(s.repo).await?;
            if !source.offers.iter().any(|o| o.path == s.path) {
                let (repo, at) = (s.repo, s.location());
                return Err(ApiError::bad_request(tr!(
                    lang,
                    "{repo} 里没有找到 {at}，可以在来源里「更新」后再试",
                    "{at} isn't in {repo}. Update the source and try again."
                )));
            }
            let imported = app.import_from_source(&source.id, &[s.path.to_string()]).await?;
            let what = names(&imported);
            reply(
                json!({ "resources": imported, "message": tr!(lang, "已导入 {what}，全员可用", "Imported {what} · available to everyone") }),
            )
        }
        RecommendedKind::Mcp => {
            let s = recommended::SERVERS
                .iter()
                .find(|s| s.name == id)
                .ok_or_else(|| ApiError::not_found("没有这个推荐"))?;
            let draft = s.draft(lang);
            if !s.one_click() {
                let mut editor = mcp_draft::edit(draft, None, None, lang);
                editor["note"] = json!(s.needs(lang));
                return reply(json!({ "editor": editor }));
            }
            let item = app.save_mcp(None, &draft.body()).await?;
            app.warm_mcp(&item.id);
            let what = names(std::slice::from_ref(&item));
            reply(
                json!({ "resources": [item], "message": tr!(lang, "已添加 {what}，全员可用", "Added {what} · available to everyone") }),
            )
        }
    }
}

pub(super) async fn delete_resource(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    app.delete_item(&id).await?;
    ok()
}

/// Copy a folder skill again; `text` says whether it changed, in `lang`.
pub(super) async fn refresh_resource(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Wording(lang): Wording,
) -> ApiResult {
    let before = app.item(&id)?.revision;
    let item = app.refresh_item(&id).await?;
    let text = crate::setup_view::library::refreshed_text(&item.name, item.revision != before, lang);
    let mut out = json!(item);
    out["text"] = json!(text);
    reply(out)
}

pub(super) async fn create_skill(State(app): State<Arc<App>>, Body(body): Body<Value>) -> ApiResult {
    reply(app.create_skill(&body).await?)
}

pub(super) async fn edit_skill(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Body(body): Body<Value>,
) -> ApiResult {
    reply(app.edit_skill(&id, &body).await?)
}

// @project-doc docs/interfaces/20261031-http_api.md#folder_skills
/// A folder of skills on this Mac: `{path}`, and to import some of them `{path, paths}`.
#[derive(Deserialize)]
pub(super) struct SkillFolder {
    #[serde(default)]
    path: String,
    paths: Option<Vec<String>>,
}

pub(super) async fn scan_skill_folder(State(app): State<Arc<App>>, Body(f): Body<SkillFolder>) -> ApiResult {
    reply(app.scan_skill_folder(&f.path)?)
}

pub(super) async fn import_skill(State(app): State<Arc<App>>, Body(f): Body<SkillFolder>) -> ApiResult {
    match f.paths {
        Some(paths) => reply(app.import_skill_selection(&f.path, &paths).await?),
        None => reply(app.import_skill_folder(&f.path).await?),
    }
}

/// A server the person just added or changed is prepared right away, in the background.
// @project-doc docs/domains/20261116-resource_library.md#mcp_router
fn warmed(app: &Arc<App>, saved: anyhow::Result<Resource>) -> ApiResult {
    let item = saved?;
    app.warm_mcp(&item.id);
    reply(item)
}

pub(super) async fn create_mcp(State(app): State<Arc<App>>, Body(body): Body<Value>) -> ApiResult {
    warmed(&app, app.save_mcp(None, &body).await)
}

pub(super) async fn edit_mcp(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Body(body): Body<Value>,
) -> ApiResult {
    warmed(&app, app.save_mcp(Some(&id), &body).await)
}

/// Text the person pasted: `{text}`.
#[derive(Deserialize)]
pub(super) struct Pasted {
    #[serde(default)]
    text: String,
}

pub(super) async fn import_mcp(State(app): State<Arc<App>>, Body(p): Body<Pasted>) -> ApiResult {
    let imported = app.import_mcp_config(&p.text).await?;
    for id in imported["resources"].as_array().into_iter().flatten().filter_map(|i| i["id"].as_str()) {
        app.warm_mcp(id);
    }
    reply(imported)
}

pub(super) async fn warm_mcp(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    app.item(&id)?;
    app.warm_mcp(&id);
    ok()
}

/// A Git repository to take skills from: `{url}`.
#[derive(Deserialize)]
pub(super) struct NewSource {
    #[serde(default)]
    url: String,
}

pub(super) async fn add_source(State(app): State<Arc<App>>, Body(s): Body<NewSource>) -> ApiResult {
    reply(app.add_source(&s.url).await?)
}

/// Ask every source's remote; `text` says what that found, in `lang`.
pub(super) async fn check_sources(State(app): State<Arc<App>>, Wording(lang): Wording) -> ApiResult {
    let mut out = app.check_sources().await?;
    out["text"] = json!(crate::setup_view::library::checked_text(&out, lang));
    reply(out)
}

pub(super) async fn import_from_source(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Body(chosen): Body<Chosen>,
) -> ApiResult {
    reply(app.import_from_source(&id, &chosen.paths).await?)
}

/// The skills of a source to import: `{paths}`.
#[derive(Deserialize)]
pub(super) struct Chosen {
    #[serde(default)]
    paths: Vec<String>,
}

/// Fetch a source again; `text` says what changed, in `lang`.
pub(super) async fn update_source(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Wording(lang): Wording,
) -> ApiResult {
    let mut out = app.update_source(&id).await?;
    out["text"] = json!(crate::setup_view::library::updated_text(&out, lang));
    reply(out)
}

pub(super) async fn delete_source(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    app.delete_source(&id).await?;
    ok()
}
