//! What tests of the library, the employees and the projects, and of the parts above, share: an
//! employee as stored, and a `Library` over a fresh home with the stand-in runtimes and today's
//! default employees.

use crate::Library;
use crate::employee::text_hash;
use janus_base::util::now_ms;
use janus_kernel::Config;
use janus_kernel::assets::Assets;
use janus_model::employee::faces::DefaultFace;
use janus_store::ConfigKind;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::{Arc, LazyLock};

/// An employee with every field a saved one has, plus `extra`, for tests that write one directly.
pub fn test_employee(id: &str, extra: Value) -> Value {
    let mut r = json!({
        "id": id, "name": id, "duty": "", "group": "", "prompt": "", "agent": "", "model": "", "effort": "",
        "session": {}, "lead": false, "avatar": "",
    });
    for (k, v) in extra.as_object().cloned().unwrap_or_default() {
        r[k] = v;
    }
    r
}

/// The `seed` of an employee made from the default `id` of today, for a test that writes one directly:
/// with `friend`, `recruiter` or `project-hub` it is that one of those that always stay.
pub fn seed(id: &str) -> Value {
    let default = assets().employees.iter().find(|d| d.id == id).expect("a default employee");
    json!({ "id": id, "duty": text_hash(&default.file.duty), "prompt": text_hash(&default.file.prompt) })
}

/// An Agent that may lead, `codex-1`, and digital employees on it, each by id and whether it may lead.
pub fn people(library: &Library, employees: &[(&str, bool)]) {
    let agent = janus_agents::testkit::test_agent(
        "codex-1",
        "codex",
        json!({ "name": "Codex", "options": { "controls": [] } }),
    );
    library.k.db.put_config(ConfigKind::Agent, "codex-1", &agent, now_ms()).unwrap();
    for (id, lead) in employees {
        library
            .save_employee(&janus_base::testkit::input(
                json!({ "id": id, "name": id, "agent": "codex-1", "lead": lead }),
            ))
            .unwrap();
    }
}

/// The files built into Janus as these tests need them: today's default employees, read from their
/// files (`janus_model::testkit::default_employees`), three default faces, and the page of what a
/// delivery leaves unresolved.
pub fn assets() -> &'static Assets {
    static ASSETS: LazyLock<Assets> = LazyLock::new(|| Assets {
        employees: janus_model::testkit::default_employees().to_vec(),
        faces: DefaultFace::all(&[b"face 1", b"face 2", b"face 3"]),
        issues_page: include_str!("../../janus-assets/issues_page/index.html"),
        ..Default::default()
    });
    &ASSETS
}

/// A `Library` over the database in `dir` (a copy of the test template when there is none yet),
/// with the stand-in runtimes installed, listening to what happens.
pub fn library(dir: &Path) -> Arc<Library> {
    library_with(dir, |_| {})
}

/// `library` with what every part reads changed by `set`.
pub fn library_with(dir: &Path, set: impl FnOnce(&mut Config)) -> Arc<Library> {
    let library = unheard(dir, set);
    library.k.listen(vec![janus_kernel::told::weakly(&library)]);
    library
}

/// `library_with`, its kernel's listeners not registered yet: for the tests of a part above, which
/// registers the library with its own (`Kernel::listen` takes them once).
pub fn unheard(dir: &Path, set: impl FnOnce(&mut Config)) -> Arc<Library> {
    let k = janus_agents::testkit::kernel_with(dir, crate::shape::check, assets(), set);
    let agents = janus_agents::Agents::new(k.clone(), janus_agents::testkit::agents_config());
    Library::new(k, agents)
}

/// A server's refusal with `status` and nothing else, as `mcp::web` reads it.
pub fn refused(status: u16) -> crate::mcp::web::Refused {
    crate::mcp::web::Refused { status, challenge: None, error: None, body: String::new(), lang: Default::default() }
}
