//! The setup screens' HTTP routes (docs/interfaces/20261213-http_api_routes.md#routes): the setup
//! page, what the project editor shows of a folder, and what the employee editor shows of its draft.
//! What `janus status` prints names the steward's settings, so the service serves it.

use crate::view::ProjectWho;
use axum::Router;
use axum::extract::State;
use axum::routing::{get, post};
use janus_base::util::expand_home;
use janus_kernel::http::{ApiResult, Body, Params, Wording, reply};
use janus_library::Library;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

/// The setup screens' routes, over the library (and its agents); the service merges them with the
/// others.
// @project-doc docs/interfaces/20261213-http_api_routes.md#routes
pub fn routes() -> Router<Arc<Library>> {
    Router::new()
        .route("/api/setup", get(setup))
        .route("/api/projects/inspect", get(inspect))
        .route("/api/employees/draft", post(employee_draft))
}

/// Everything the setup screens need in one request (`view::setup`).
async fn setup(State(library): State<Arc<Library>>, Wording(lang): Wording) -> ApiResult {
    let projects = library
        .projects()?
        .into_iter()
        .map(|project| {
            let people = library.crew(&project.who).map(|c| c.people()).unwrap_or_default();
            Ok(ProjectWho { name: library.who_name(&project.who, lang)?, people, project })
        })
        .collect::<anyhow::Result<_>>()?;
    let (usages, in_use) = (library.employee_usages(lang)?, library.employees_in_use(lang)?);
    let mut view = crate::view::setup(
        library.agents.agents()?,
        library.employees(lang)?,
        |e| (usages.of(&e.id), in_use(&e.id, &e.name)),
        projects,
        library.presets()?,
        library.preset_delete_notes(lang)?,
        lang,
    );
    view["defaultWho"] = json!({ "temporary": library.temporary_who()?, "project": library.new_project_who()? });
    view["byAgent"] = crate::view::status::by_agent(lang);
    reply(view)
}

#[derive(Deserialize)]
struct InspectQuery {
    path: String,
}

/// What the project editor shows about a folder (`view::folder`).
async fn inspect(
    State(library): State<Arc<Library>>,
    Params(q): Params<InspectQuery>,
    Wording(lang): Wording,
) -> ApiResult {
    reply(crate::view::folder(&expand_home(q.path.trim(), &library.k.cfg.host_home), lang).await)
}

/// What the digital employee editor shows of the draft it edits: whether it may lead, its Agent's
/// controls with the draft's values, and who already does much the same (`view::employee_draft`).
async fn employee_draft(
    State(library): State<Arc<Library>>,
    Wording(lang): Wording,
    Body(draft): Body<Value>,
) -> ApiResult {
    reply(crate::view::employee_draft(&draft, &library.agents.agents()?, &library.employees(lang)?, lang))
}
