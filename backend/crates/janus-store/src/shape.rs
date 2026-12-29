//! The registered shape of every setup object Janus keeps as plain JSON in `configs`, at the
//! latest data version: the fields it always has and the ones it may have. A change to a shape is
//! a change of data: it comes with a migration and a new `testdata/data_shape.json`. The kinds kept
//! as typed structs, and the fields an agent's kind adds, are checked by the parts that know those
//! types, each reading them back (`round_trip`): `janus_agents::shape`, `janus_library::shape` and
//! the service's `app::data_shape`.

use crate::ConfigKind;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

/// A setup object stored as plain JSON: the fields it always has and the ones it may have.
pub struct Shape {
    pub kind: ConfigKind,
    pub required: &'static [&'static str],
    pub optional: &'static [&'static str],
}

// @project-doc docs/architecture/20261031-data_model.md#migrations
pub const SHAPES: &[Shape] = &[
    Shape {
        kind: ConfigKind::Employee,
        required: &[
            "id",
            "name",
            "duty", // The group it is listed under; empty for none.
            "group",
            "prompt",
            "agent",
            "model",
            "effort",
            "session",
            "lead",
            // Whether it proposes digital employees in a chat (`propose_employees`).
            "proposeEmployees",
            // Whether it dispatches work in a chat of a project (`dispatch`).
            "canDispatch",
            // The hash of its picture (`data/employees/<id>/avatar.png`); empty until the start that gives it one.
            "avatar",
        ],
        // Default employees remember which default they came from (see `agents::sync_seeds`); an
        // archived one, since when; and one the person gave no name of its own, that it has its default's.
        optional: &["seed", "archivedAt", "defaultName"],
    },
    Shape {
        kind: ConfigKind::Project,
        required: &["id", "name", "path", "who", "sharedContext", "aboutYou", "readCommits"],
        // Who consolidates its memory; none is whoever its work goes to by default.
        optional: &["keeper"],
    },
    Shape { kind: ConfigKind::Preset, required: &["id", "name", "lead", "seats"], optional: &[] },
    // How the person changed which paths of their home are hidden from agents (`host_env`), one row;
    // none means the defaults.
    Shape { kind: ConfigKind::HostEnv, required: &["added", "removed"], optional: &[] },
    // The language the app is used in (`lang`), one row; none means Chinese.
    Shape { kind: ConfigKind::Language, required: &["language"], optional: &[] },
    // The time zone Janus keeps time in (`zone`, empty for the system's), one row; none follows the system.
    Shape { kind: ConfigKind::TimeZone, required: &["zone"], optional: &[] },
    // Whether other devices may open the Artifact pages, one row; none means they may.
    Shape { kind: ConfigKind::OtherDevices, required: &["enabled"], optional: &[] },
    // Whether the first steps of a new Janus show, one row; none means until they are done.
    Shape { kind: ConfigKind::GetStarted, required: &["shown"], optional: &[] },
    // Whether a Git source with news is updated on its own, one row; none means off.
    Shape { kind: ConfigKind::LibrarySettings, required: &["autoUpdate"], optional: &[] },
    Shape {
        kind: ConfigKind::Agent,
        required: &[
            "id",
            "kind",
            "name",
            "auth",
            "commandPath",
            "prompt",
            "env",
            "status",
            "createdAt",
            "standIn",
            "outOfQuotaAt",
            "signedOutAt",
            "checkedByJanus",
        ],
        // Plus the plain (non-secret) fields of the kind's sign-in methods; see `agent_fields`.
        optional: &[
            "importedEnv",
            "checkStartedAt",
            "check",
            "checkedAt",
            "elapsedMs",
            "error",
            "errorLog",
            "agentInfo",
            "options",
            "reply",
            "login",
        ],
    },
];

/// What is wrong with `data` against the fields it must and may have, in words.
pub fn fields(data: &Value, required: &[&str], optional: &[&str]) -> Vec<String> {
    let Some(o) = data.as_object() else { return vec!["不是 JSON 对象".into()] };
    let mut problems: Vec<String> =
        required.iter().filter(|k| !o.contains_key(**k)).map(|k| format!("缺少字段 {k}")).collect();
    problems.extend(
        o.keys()
            .filter(|k| !required.contains(&k.as_str()) && !optional.contains(&k.as_str()))
            .map(|k| format!("多出字段 {k}")),
    );
    problems
}

/// What is wrong with a struct-backed object `data` of type `T`: it has the latest shape when
/// reading and writing it gives it back unchanged, since a missing field would be filled in and an
/// unknown one dropped.
pub fn round_trip<T: Serialize + DeserializeOwned>(data: &Value) -> Vec<String> {
    let parsed = match serde_json::from_value::<T>(data.clone()) {
        Ok(v) => v,
        Err(e) => return vec![format!("读不出来：{e}")],
    };
    let back = serde_json::to_value(parsed).unwrap_or(Value::Null);
    if &back == data {
        return vec![];
    }
    let (Some(a), Some(b)) = (data.as_object(), back.as_object()) else { return vec!["写回后不同".into()] };
    let mut problems: Vec<String> = b.keys().filter(|k| !a.contains_key(*k)).map(|k| format!("缺少字段 {k}")).collect();
    problems.extend(a.keys().filter(|k| !b.contains_key(*k)).map(|k| format!("多出字段 {k}")));
    problems.extend(
        a.iter().filter(|(k, v)| b.get(*k).is_some_and(|w| w != *v)).map(|(k, _)| format!("字段 {k} 写回后不同")),
    );
    problems
}
