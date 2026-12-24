//! Checking the setup objects Janus keeps as plain JSON against their registered shapes
//! (`janus_store::shape::SHAPES`), with the fields an agent's kind adds. The kinds kept as typed
//! structs are the parts' above, which check them by reading them back (`janus_library::shape`, the
//! service's `app::data_shape`).

use crate::catalog::FieldType;
use crate::kinds::{AgentKind, Joined, names};
use janus_store::ConfigKind;
use janus_store::shape::{SHAPES, fields, round_trip};
use serde_json::Value;

/// The plain fields the agent catalog lets an agent store (e.g. `source`, `baseUrl`).
pub fn agent_fields() -> Vec<String> {
    let mut out: Vec<String> = AgentKind::ALL
        .iter()
        .flat_map(|kind| kind.profile().catalog.auths)
        .flat_map(|a| a.fields)
        .filter(|f| f.ty != FieldType::Secret)
        .map(|f| f.key.to_string())
        .collect();
    out.sort();
    out.dedup();
    out
}

/// What is wrong with a stored object of `kind`, in words, as far as this part knows its shape;
/// empty when it has the latest shape.
pub fn check(kind: ConfigKind, data: &Value) -> Vec<String> {
    match kind {
        ConfigKind::Employee
        | ConfigKind::Project
        | ConfigKind::Preset
        | ConfigKind::HostEnv
        | ConfigKind::Language
        | ConfigKind::TimeZone
        | ConfigKind::OtherDevices
        | ConfigKind::LibrarySettings
        | ConfigKind::Agent => plain(kind, data),
        ConfigKind::AgentQuota => round_trip::<crate::quota::account::AgentQuota>(data),
        // Typed structs of the parts above, which read them back themselves.
        ConfigKind::Resource
        | ConfigKind::LibrarySource
        | ConfigKind::ProjectClone
        | ConfigKind::ProjectDeletion
        | ConfigKind::KeptPatches
        | ConfigKind::Loop
        | ConfigKind::Meta
        | ConfigKind::Steward
        | ConfigKind::StewardSource => vec![],
    }
}

/// A plain JSON object of `kind` against its registered fields, an agent's with what its kind adds
/// and its environment's values.
fn plain(kind: ConfigKind, data: &Value) -> Vec<String> {
    let shape = SHAPES.iter().find(|s| s.kind == kind).expect("every plain JSON kind has a shape");
    let extra = if kind == ConfigKind::Agent { agent_fields() } else { vec![] };
    let extra: Vec<&str> = extra.iter().map(String::as_str).collect();
    let mut problems = fields(data, shape.required, &[shape.optional, &extra].concat());
    // A private variable is kept as its name with a null value, by the kinds whose environment
    // holds secrets (`Profile::env_holds_secrets`).
    let private_ok =
        data["kind"].as_str().and_then(|b| AgentKind::of(b).ok()).is_some_and(|k| k.profile().env_holds_secrets);
    if kind == ConfigKind::Agent
        && !data["env"]
            .as_object()
            .is_some_and(|env| env.values().all(|v| v.is_string() || (private_ok && v.is_null())))
    {
        let holding = AgentKind::ALL.iter().copied().filter(|k| k.profile().env_holds_secrets);
        let holding = names(holding, janus_base::lang::Lang::Zh, Joined::And);
        problems.push(format!("env 的值必须是字符串，{holding} 的私有变量用 null 记录变量名"));
    }
    problems
}
