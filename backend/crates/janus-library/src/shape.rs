//! Checking the setup objects of the library, the projects and the team presets: those kept as typed
//! structs by reading them back (`round_trip`), the plain JSON kinds as the agents check them (`janus_agents::shape`). The kinds of the parts
//! above are checked by the service (`app::data_shape`).

use crate::clone::ProjectClone;
use crate::deletion::{KeptPatches, ProjectDeletion};
use crate::loops::LoopDef;
use crate::preset::Preset;
use crate::project::Project;
use crate::{Resource, Source};
use janus_store::ConfigKind;
use janus_store::shape::round_trip;
use serde_json::Value;

/// What is wrong with a stored object of `kind`, in words, as far as this part and the ones below
/// know its shape; empty when it has the latest shape.
pub fn check(kind: ConfigKind, data: &Value) -> Vec<String> {
    match kind {
        ConfigKind::Resource => round_trip::<Resource>(data),
        ConfigKind::LibrarySource => round_trip::<Source>(data),
        ConfigKind::Project => {
            let mut problems = janus_agents::shape::check(kind, data);
            problems.extend(round_trip::<Project>(data));
            problems
        }
        ConfigKind::ProjectClone => round_trip::<ProjectClone>(data),
        ConfigKind::ProjectDeletion => round_trip::<ProjectDeletion>(data),
        ConfigKind::KeptPatches => round_trip::<KeptPatches>(data),
        ConfigKind::Preset => {
            let mut problems = janus_agents::shape::check(kind, data);
            problems.extend(round_trip::<Preset>(data));
            problems
        }
        ConfigKind::Loop => round_trip::<LoopDef>(data),
        ConfigKind::Employee
        | ConfigKind::ProjectOrder
        | ConfigKind::HostEnv
        | ConfigKind::Language
        | ConfigKind::TimeZone
        | ConfigKind::OtherDevices
        | ConfigKind::GetStarted
        | ConfigKind::LibrarySettings
        | ConfigKind::Agent
        | ConfigKind::AgentQuota
        | ConfigKind::PinnedRuntime => janus_agents::shape::check(kind, data),
        // Typed structs of the parts above, which read them back themselves.
        ConfigKind::Meta | ConfigKind::Steward | ConfigKind::StewardSource => vec![],
    }
}
