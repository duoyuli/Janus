//! The library's HTTP routes: the resources (skills, MCP servers) and the Git sources they come
//! from, and the digital employees and the projects and team presets: saving and deleting them, an
//! employee's versions, and what needs nothing above this part (pictures, files, groups, binding,
//! restoring a version, how their subtasks went, a project's shared context). The pages that put
//! them together with the runs are the service's.

use crate::employee::EmployeeInput;
use crate::order::{Between, NotPlaced};
use crate::preset::PresetInput;
use crate::project::{ProjectFrom, ProjectInput};
use crate::{Library, Resource};
use axum::Router;
use axum::extract::{Path as UrlPath, State};
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::{get, post, put};
use janus_base::problem::Problem;
use janus_base::wire_enum;
use janus_kernel::Kernel;
use janus_kernel::http::{ApiError, ApiResult, Body, HasKernel, Params, Wording, ok, reply};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

impl HasKernel for Library {
    fn kernel(&self) -> &Kernel {
        &self.k
    }
}

/// The library's routes, over the service object; the service merges them with the others.
pub fn routes() -> Router<Arc<Library>> {
    Router::new()
        .route("/api/library", get(library))
        .route("/api/library/resources/{id}", get(resource).delete(delete_resource))
        .route("/api/library/resources/{id}/refresh", post(refresh_resource))
        .route("/api/library/skills", post(create_skill))
        .route("/api/library/skills/scan", post(scan_skill_folder))
        .route("/api/library/skills/import", post(import_skill))
        .route("/api/library/skills/{id}", put(edit_skill))
        .route("/api/library/mcp", post(create_mcp))
        .route("/api/library/settings", put(save_settings))
        .route("/api/library/mcp/import", post(import_mcp))
        .route("/api/library/mcp/draft", post(edit_mcp_draft))
        .route("/api/library/recommended", get(recommended))
        .route("/api/library/recommended/add", post(add_recommended))
        .route("/api/library/mcp/{id}", put(edit_mcp))
        .route("/api/library/mcp/{id}/warm", post(warm_mcp))
        .route("/api/library/mcp/{id}/draft", get(mcp_draft))
        .route("/api/library/sources", post(add_source))
        .route("/api/library/sources/check", post(check_sources))
        .route("/api/library/sources/{id}", axum::routing::delete(delete_source))
        .route("/api/library/sources/{id}/import", post(import_from_source))
        .route("/api/library/sources/{id}/update", post(update_source))
        .route("/api/setup/employees", post(save_employee))
        .route("/api/setup/employees/{id}", axum::routing::delete(delete_employee))
        .route("/api/setup/projects", post(save_project))
        .route("/api/setup/clones/{id}", axum::routing::delete(drop_clone))
        .route("/api/kept-patches/{id}", axum::routing::delete(seen_kept))
        .route("/api/setup/presets", post(save_preset))
        .route("/api/setup/presets/{id}", axum::routing::delete(delete_preset))
        .route("/api/employees/{id}/archive", post(archive_employee))
        .route("/api/employees/{id}/unarchive", post(unarchive_employee))
        .route("/api/employees/tidy", get(tidy))
        .route("/api/employees/tidy/{n}", post(decide_tidy))
        .route("/api/employees/{id}/history", get(employee_history))
        .route("/api/employees/{id}/history/{version}", get(employee_revision))
        .route("/api/employees/{id}/seed", post(seed_choice))
        .route("/api/employees/{id}/file", get(employee_file))
        .route("/api/employee-groups/rename", post(rename_employee_group))
        .route("/api/employee-groups/bind", post(bind_employee_group))
        .route("/api/employees/{id}/bind", post(bind_employee))
        .route("/api/employees/{id}/history/{version}/restore", post(restore_employee))
        .route("/api/employees/{id}/avatar", get(employee_avatar).put(set_employee_avatar))
        .route("/api/faces", get(faces))
        .route("/api/faces/{hash}", get(face))
        .route("/api/employees/stats", get(employee_stats))
        .route("/api/projects/{id}/place", post(place_project))
        .route("/api/projects/{id}/shared-context/draft", post(shared_context_draft))
}

async fn save_employee(
    State(library): State<Arc<Library>>,
    Wording(lang): Wording,
    Body(input): Body<EmployeeInput>,
) -> ApiResult {
    reply(library.save_employee_in(&input, lang)?)
}

async fn delete_employee(State(library): State<Arc<Library>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    library.delete_employee(&id)?;
    ok()
}

/// Returns the project; for one from a Git repository, the clone it comes from (`cloning`).
async fn save_project(
    State(library): State<Arc<Library>>,
    Wording(lang): Wording,
    Body(input): Body<ProjectInput>,
) -> ApiResult {
    match &input.from {
        Some(ProjectFrom::Git { .. }) => reply(json!({ "cloning": library.clone_project(&input, lang)? })),
        _ => reply(library.save_project(&input)?),
    }
}

/// Move a project between two others, as every list of the projects has them from then on. Returns
/// the order that makes: `{ids}`.
async fn place_project(
    State(library): State<Arc<Library>>,
    UrlPath(id): UrlPath<String>,
    Body(between): Body<Between>,
) -> ApiResult {
    match library.place_project(&id, &between)? {
        Ok(ids) => reply(json!({ "ids": ids })),
        Err(why) => {
            let status = match why {
                NotPlaced::Gone => StatusCode::NOT_FOUND,
                NotPlaced::BothGone => StatusCode::CONFLICT,
                NotPlaced::Nowhere => StatusCode::BAD_REQUEST,
            };
            Err(ApiError::worded(status, move |l| Problem::refusal(why.text(l))))
        }
    }
}

/// Stop a clone, or forget one that failed.
async fn drop_clone(State(library): State<Arc<Library>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    match library.drop_clone(&id)? {
        true => ok(),
        false => Err(ApiError::not_found("没有这个克隆，可能已经克隆完了")),
    }
}

#[derive(Deserialize)]
struct Seen {
    /// When the last of what the person saw was kept (`KeptRow::kept_at`).
    until: i64,
}

/// The person has seen where the changes a project's deletion kept are.
async fn seen_kept(
    State(library): State<Arc<Library>>,
    UrlPath(id): UrlPath<String>,
    Params(seen): Params<Seen>,
) -> ApiResult {
    library.seen_kept(&id, seen.until)?;
    ok()
}

async fn save_preset(State(library): State<Arc<Library>>, Body(input): Body<PresetInput>) -> ApiResult {
    reply(library.save_preset(&input)?)
}

async fn delete_preset(State(library): State<Arc<Library>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    library.delete_preset(&id)?;
    ok()
}

/// Archive a digital employee, refused while a preset or a project has it. Returns the employee.
async fn archive_employee(State(library): State<Arc<Library>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    library.employee(&id).map_err(|_| ApiError::not_found(format!("没有数字员工「{id}」")))?;
    reply(library.archive_employee(&id)?)
}

/// Bring an archived digital employee back. Returns the employee.
async fn unarchive_employee(State(library): State<Arc<Library>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    library.employee(&id).map_err(|_| ApiError::not_found(format!("没有数字员工「{id}」")))?;
    reply(library.unarchive_employee(&id)?)
}

/// What the recruiter suggests to tidy the digital employees up, not decided on yet.
async fn tidy(State(library): State<Arc<Library>>, Wording(lang): Wording) -> ApiResult {
    reply(library.tidy(lang)?)
}

/// The person's decision on one suggestion.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Decision {
    accept: bool,
}

/// Accept a suggestion or turn it down; `text` says what was done, `null` for one turned down.
async fn decide_tidy(
    State(library): State<Arc<Library>>,
    UrlPath(n): UrlPath<i64>,
    Wording(lang): Wording,
    Body(d): Body<Decision>,
) -> ApiResult {
    reply(json!({ "text": library.decide_tidy(n, d.accept, lang)? }))
}

/// A digital employee's versions, the newest first: when, who, why and what changed.
async fn employee_history(
    State(library): State<Arc<Library>>,
    UrlPath(id): UrlPath<String>,
    Wording(lang): Wording,
) -> ApiResult {
    library.employee(&id).map_err(|_| ApiError::not_found(format!("没有数字员工「{id}」")))?;
    reply(library.employee_history(&id, lang)?)
}

/// One version of a digital employee with what it changed from the one before.
async fn employee_revision(
    State(library): State<Arc<Library>>,
    UrlPath((id, version)): UrlPath<(String, i64)>,
    Wording(lang): Wording,
) -> ApiResult {
    library.employee(&id).map_err(|_| ApiError::not_found(format!("没有数字员工「{id}」")))?;
    match library.employee_revision(&id, version, lang)? {
        Some(v) => reply(v),
        None => Err(ApiError::not_found(format!("数字员工「{id}」没有第 {version} 版"))),
    }
}

/// The library, with what the screens say about each item and source in `lang`
/// (`setup_view::library`).
async fn library(State(library): State<Arc<Library>>, Wording(lang): Wording) -> ApiResult {
    reply(library.library_page(lang)?)
}

/// The library's settings: whether a Git source with news is updated on its own.
async fn save_settings(State(library): State<Arc<Library>>, Body(body): Body<Value>) -> ApiResult {
    reply(library.save_library_settings(&body)?)
}

async fn resource(
    State(library): State<Arc<Library>>,
    UrlPath(id): UrlPath<String>,
    Wording(lang): Wording,
) -> ApiResult {
    reply(library.item_page(&id, lang)?)
}

/// A saved server as the MCP editor starts from it, with its values: the draft, written as a
/// command line and as JSON. Only this Mac's own programs get it, the only clients
/// `janus_access::guard` lets reach any route.
// @project-doc docs/operations/20261031-security.md#secrets
async fn mcp_draft(
    State(library): State<Arc<Library>>,
    UrlPath(id): UrlPath<String>,
    Wording(lang): Wording,
) -> ApiResult {
    use crate::mcp::view;
    let values = library.mcp_values_view(&id)?;
    let draft = view::Draft::of_item(&library.item_view(&id)?, &values["values"]);
    reply(view::edit(draft, None, None, lang))
}

/// One edit in the MCP editor: `{draft, line?, text?}`.
#[derive(Deserialize)]
struct DraftEdit {
    #[serde(default)]
    draft: crate::mcp::view::Draft,
    line: Option<String>,
    text: Option<String>,
}

/// The draft with a typed command line or JSON comes back as the editor draws it
/// (`setup_view::mcp_draft::edit`).
async fn edit_mcp_draft(Wording(lang): Wording, Body(e): Body<DraftEdit>) -> ApiResult {
    reply(crate::mcp::view::edit(e.draft, e.line.as_deref(), e.text.as_deref(), lang))
}

/// The community's skills and servers 推荐 lists on each library tab, with what the library has
/// already.
async fn recommended(State(library): State<Arc<Library>>, Wording(lang): Wording) -> ApiResult {
    reply(crate::view::recommended::list(&library.library_view()?, lang))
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
struct AddRecommended {
    kind: RecommendedKind,
    id: String,
}

/// Add a recommended skill or server (`{kind: "skill" | "mcp", id}`). A skill is imported from its GitHub repository,
/// through the library's source for the whole repository when there is one, else by adding that
/// source first. A server that needs nothing is added at once; one that needs a key comes back as
/// `editor`, the draft and what to fill in, for the MCP editor to open on. `message` says what was
/// done.
async fn add_recommended(
    State(library): State<Arc<Library>>,
    Wording(lang): Wording,
    Body(AddRecommended { kind, id }): Body<AddRecommended>,
) -> ApiResult {
    use crate::mcp::view;
    use crate::view::recommended;
    use janus_base::tr;
    let names =
        |items: &[Resource]| items.iter().map(|i| i.name.clone()).collect::<Vec<_>>().join(lang.pick("、", ", "));
    match kind {
        RecommendedKind::Skill => {
            let s =
                recommended::SKILLS.iter().find(|s| s.id() == id).ok_or_else(|| ApiError::not_found("没有这个推荐"))?;
            let source = library.repo_source(s.repo).await?;
            if !source.offers.iter().any(|o| o.path == s.path) {
                let (repo, at) = (s.repo, s.location());
                return Err(ApiError::bad_request(tr!(
                    lang,
                    "{repo} 里没有找到 {at}，可以在来源里「更新」后再试",
                    "{at} isn't in {repo}. Update the source and try again."
                )));
            }
            let imported = library.import_from_source(&source.id, &[s.path.to_string()]).await?;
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
                let mut editor = view::edit(draft, None, None, lang);
                editor["note"] = json!(s.needs(lang));
                return reply(json!({ "editor": editor }));
            }
            let item = library.save_mcp(None, &draft.body()).await?;
            library.warm_mcp(&item.id);
            let what = names(std::slice::from_ref(&item));
            reply(
                json!({ "resources": [item], "message": tr!(lang, "已添加 {what}，全员可用", "Added {what} · available to everyone") }),
            )
        }
    }
}

async fn delete_resource(State(library): State<Arc<Library>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    library.delete_item(&id).await?;
    ok()
}

/// Copy a folder skill again; `text` says whether it changed, in `lang`.
async fn refresh_resource(
    State(library): State<Arc<Library>>,
    UrlPath(id): UrlPath<String>,
    Wording(lang): Wording,
) -> ApiResult {
    let before = library.item(&id)?.revision;
    let item = library.refresh_item(&id).await?;
    let text = crate::view::refreshed_text(&item.name, item.revision != before, lang);
    let mut out = json!(item);
    out["text"] = json!(text);
    reply(out)
}

async fn create_skill(State(library): State<Arc<Library>>, Body(body): Body<Value>) -> ApiResult {
    reply(library.create_skill(&body).await?)
}

async fn edit_skill(
    State(library): State<Arc<Library>>,
    UrlPath(id): UrlPath<String>,
    Body(body): Body<Value>,
) -> ApiResult {
    reply(library.edit_skill(&id, &body).await?)
}

/// A folder of skills on this Mac: `{path}`, and to import some of them `{path, paths}`.
#[derive(Deserialize)]
struct SkillFolder {
    #[serde(default)]
    path: String,
    paths: Option<Vec<String>>,
}

async fn scan_skill_folder(State(library): State<Arc<Library>>, Body(f): Body<SkillFolder>) -> ApiResult {
    reply(library.scan_skill_folder(&f.path)?)
}

async fn import_skill(State(library): State<Arc<Library>>, Body(f): Body<SkillFolder>) -> ApiResult {
    match f.paths {
        Some(paths) => reply(library.import_skill_selection(&f.path, &paths).await?),
        None => reply(library.import_skill_folder(&f.path).await?),
    }
}

/// A server the person just added or changed is prepared right away, in the background.
fn warmed(library: &Arc<Library>, saved: anyhow::Result<Resource>) -> ApiResult {
    let item = saved?;
    library.warm_mcp(&item.id);
    reply(item)
}

async fn create_mcp(State(library): State<Arc<Library>>, Body(body): Body<Value>) -> ApiResult {
    warmed(&library, library.save_mcp(None, &body).await)
}

async fn edit_mcp(
    State(library): State<Arc<Library>>,
    UrlPath(id): UrlPath<String>,
    Body(body): Body<Value>,
) -> ApiResult {
    warmed(&library, library.save_mcp(Some(&id), &body).await)
}

/// Text the person pasted: `{text}`.
#[derive(Deserialize)]
struct Pasted {
    #[serde(default)]
    text: String,
}

async fn import_mcp(State(library): State<Arc<Library>>, Body(p): Body<Pasted>) -> ApiResult {
    let imported = library.import_mcp_config(&p.text).await?;
    for id in imported["resources"].as_array().into_iter().flatten().filter_map(|i| i["id"].as_str()) {
        library.warm_mcp(id);
    }
    reply(imported)
}

async fn warm_mcp(State(library): State<Arc<Library>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    library.item(&id)?;
    library.warm_mcp(&id);
    ok()
}

/// A Git repository to take skills from: `{url}`.
#[derive(Deserialize)]
struct NewSource {
    #[serde(default)]
    url: String,
}

async fn add_source(State(library): State<Arc<Library>>, Body(s): Body<NewSource>) -> ApiResult {
    reply(library.add_source(&s.url).await?)
}

/// Ask every source's remote; `text` says what that found, in `lang`.
async fn check_sources(State(library): State<Arc<Library>>, Wording(lang): Wording) -> ApiResult {
    let mut out = library.check_sources().await?;
    out["text"] = json!(crate::view::checked_text(&out, lang));
    reply(out)
}

async fn import_from_source(
    State(library): State<Arc<Library>>,
    UrlPath(id): UrlPath<String>,
    Body(chosen): Body<Chosen>,
) -> ApiResult {
    reply(library.import_from_source(&id, &chosen.paths).await?)
}

/// The skills of a source to import: `{paths}`.
#[derive(Deserialize)]
struct Chosen {
    #[serde(default)]
    paths: Vec<String>,
}

/// Fetch a source again; `text` says what changed, in `lang`.
async fn update_source(
    State(library): State<Arc<Library>>,
    UrlPath(id): UrlPath<String>,
    Wording(lang): Wording,
) -> ApiResult {
    let mut out = library.update_source(&id).await?;
    out["text"] = json!(crate::view::updated_text(&out, lang));
    reply(out)
}

async fn delete_source(State(library): State<Arc<Library>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    library.delete_source(&id).await?;
    ok()
}

/// Take or decline the newer default text of an edited default employee: `{field, adopt}`.
#[derive(Deserialize)]
struct SeedChoice {
    #[serde(default)]
    field: String,
    #[serde(default)]
    adopt: bool,
}

async fn seed_choice(
    State(library): State<Arc<Library>>,
    UrlPath(id): UrlPath<String>,
    Body(c): Body<SeedChoice>,
) -> ApiResult {
    reply(library.seed_choice(&id, &c.field, c.adopt)?)
}

/// A digital employee's picture, PNG; 404 when it has none.
async fn employee_avatar(State(library): State<Arc<Library>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    match library.employee_avatar(&id)? {
        Some(png) => Ok(([(header::CONTENT_TYPE, "image/png")], png).into_response()),
        None => Err(ApiError::not_found("这个数字员工没有头像")),
    }
}

/// A digital employee's picture: `{"data": "<the image file, base64>"}`.
#[derive(Deserialize)]
struct Avatar {
    data: String,
}

/// Set a digital employee's picture, cropped square here. Returns the employee.
async fn set_employee_avatar(
    State(library): State<Arc<Library>>,
    UrlPath(id): UrlPath<String>,
    Body(a): Body<Avatar>,
) -> ApiResult {
    reply(library.set_employee_avatar(&id, &a.data)?)
}

/// The default faces a digital employee's picture can be chosen from: `{"faces": [hash]}`.
async fn faces(State(library): State<Arc<Library>>) -> ApiResult {
    let hashes: Vec<&str> = library.faces().iter().map(|f| f.hash.as_str()).collect();
    reply(json!({ "faces": hashes }))
}

/// One default face, PNG.
async fn face(State(library): State<Arc<Library>>, UrlPath(hash): UrlPath<String>) -> ApiResult {
    match library.faces().iter().find(|f| f.hash == hash) {
        Some(face) => Ok(([(header::CONTENT_TYPE, "image/png")], face.png).into_response()),
        None => Err(ApiError::not_found("没有这个头像")),
    }
}

/// A digital employee as an employee file, `text/markdown`, for export.
async fn employee_file(State(library): State<Arc<Library>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    Ok(([(header::CONTENT_TYPE, "text/markdown; charset=utf-8")], library.employee_file(&id)?).into_response())
}

/// Rename a group of digital employees: `{from, to}`.
#[derive(Deserialize)]
struct GroupRename {
    #[serde(default)]
    from: String,
    #[serde(default)]
    to: String,
}

async fn rename_employee_group(State(library): State<Arc<Library>>, Body(rename): Body<GroupRename>) -> ApiResult {
    reply(json!({ "moved": library.rename_employee_group(&rename.from, &rename.to)? }))
}

/// What project `id`'s shared context editor opens with when the person takes up `{lines}`
/// (a lead's suggestions, a note): the saved text with them added, unsaved. `{text, limit}`.
async fn shared_context_draft(
    State(library): State<Arc<Library>>,
    UrlPath(id): UrlPath<String>,
    Body(taken): Body<TakenLines>,
) -> ApiResult {
    reply(
        json!({ "text": library.shared_context_draft(&id, &taken.lines)?, "limit": crate::project::SHARED_CONTEXT_LIMIT }),
    )
}

#[derive(Deserialize)]
struct TakenLines {
    #[serde(default)]
    lines: Vec<String>,
}

/// Put a whole group on one agent: `{group, agent}` (`group` empty: those in no group).
#[derive(Deserialize)]
struct GroupBinding {
    #[serde(default)]
    group: String,
    #[serde(default)]
    agent: String,
}

/// Bind one digital employee, by its id or name, as `janus employee bind` asks: its agent, model, effort, controls and
/// whether it may lead, changed in one step on the service.
async fn bind_employee(
    State(library): State<Arc<Library>>,
    UrlPath(id): UrlPath<String>,
    Body(b): Body<crate::employee::employee_files::Binding>,
) -> ApiResult {
    let named =
        library.employee_named(&id).map_err(|e| ApiError::not_found(format!("{e}，janus status 列出已有的")))?;
    reply(library.bind_employee(&named.id, &b)?)
}

/// Put a version of a digital employee back, as a new version; returns the saved employee.
async fn restore_employee(
    State(library): State<Arc<Library>>,
    UrlPath((id, version)): UrlPath<(String, i64)>,
) -> ApiResult {
    library.employee(&id).map_err(|_| ApiError::not_found(format!("没有数字员工「{id}」")))?;
    match library.restore_employee(&id, version)? {
        Some(employee) => reply(employee),
        None => Err(ApiError::not_found(format!("数字员工「{id}」没有第 {version} 版"))),
    }
}

async fn bind_employee_group(State(library): State<Arc<Library>>, Body(b): Body<GroupBinding>) -> ApiResult {
    reply(library.bind_employee_group(&b.group, &b.agent)?)
}

/// How each employee's subtasks went in recent runs, with the line its editor shows (`line`).
async fn employee_stats(State(library): State<Arc<Library>>, Wording(lang): Wording) -> ApiResult {
    let mut stats = library.employee_stats()?;
    let runs = stats["runs"].as_i64().unwrap_or(0);
    for x in stats["employees"].as_object_mut().into_iter().flatten().map(|(_, x)| x) {
        x["line"] = json!(crate::employee::stats::stat_line(x, runs, lang));
    }
    reply(stats)
}

#[cfg(test)]
mod tests {
    use crate::testkit::library;
    use janus_kernel::testkit::serve;

    /// The routes answer over the service object alone, and say what is not there.
    #[tokio::test]
    async fn the_routes_answer_over_the_library_alone() {
        let library = library(&janus_base::testkit::scratch::dir("library-api"));
        let base = serve(super::routes().with_state(library.clone()), library.k.clone()).await;
        let http = reqwest::Client::builder().no_proxy().build().unwrap();
        assert_eq!(http.get(format!("{base}/api/library?lang=en")).send().await.unwrap().status(), 200);
        let missing = http.post(format!("{base}/api/employees/nobody/history/1/restore")).send().await.unwrap();
        assert_eq!(missing.status(), 404);
        let said: serde_json::Value = serde_json::from_str(&missing.text().await.unwrap()).unwrap();
        assert_eq!(said["error"]["title"], "没有数字员工「nobody」");
    }
}
