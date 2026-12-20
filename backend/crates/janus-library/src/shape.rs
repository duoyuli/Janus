//! Checking the setup objects of the library and the teams: the library's items and sources, kept
//! as typed structs, by reading them back (`round_trip`), a team's member entries by their fields;
//! the plain JSON kinds as the agents check them (`janus_agents::shape`). The kinds of the parts
//! above are checked by the service (`app::data_shape`).

use crate::{Resource, Source};
use janus_store::ConfigKind;
use janus_store::shape::{fields, round_trip};
use serde_json::Value;

/// Fields of a team's member entries.
pub const MEMBER_ENTRY: (&[&str], &[&str]) = (&["employee"], &["clones"]);

/// What is wrong with a stored object of `kind`, in words, as far as this part and the ones below
/// know its shape; empty when it has the latest shape.
pub fn check(kind: ConfigKind, data: &Value) -> Vec<String> {
    match kind {
        ConfigKind::Resource => round_trip::<Resource>(data),
        ConfigKind::LibrarySource => round_trip::<Source>(data),
        ConfigKind::Team => {
            let mut problems = janus_agents::shape::check(kind, data);
            for m in data["members"].as_array().into_iter().flatten() {
                problems.extend(fields(m, MEMBER_ENTRY.0, MEMBER_ENTRY.1).into_iter().map(|p| format!("members: {p}")));
            }
            problems
        }
        ConfigKind::Employee
        | ConfigKind::HostEnv
        | ConfigKind::Language
        | ConfigKind::TimeZone
        | ConfigKind::CodeMode
        | ConfigKind::LibrarySettings
        | ConfigKind::PhoneAccess
        | ConfigKind::Agent => janus_agents::shape::check(kind, data),
        // Typed structs of the parts above, which read them back themselves.
        ConfigKind::Loop | ConfigKind::Meta | ConfigKind::Steward | ConfigKind::StewardSource => vec![],
    }
}
