//! The registered shape of every setup object Janus keeps as plain JSON in `configs`, at the
//! latest data version: the fields it always has and the ones it may have. A change to a shape is
//! a change of data: it comes with a migration and a new `testdata/data_shape.json`. The kinds kept
//! as typed structs, and the fields an agent's kind adds, are checked by the service
//! (`app::data_shape`), which knows those types.

use crate::ConfigKind;
use serde_json::Value;

/// A setup object stored as plain JSON: the fields it always has and the ones it may have.
pub struct Shape {
    pub kind: ConfigKind,
    pub required: &'static [&'static str],
    pub optional: &'static [&'static str],
}

// @project-doc docs/architecture/20261213-data_migrations.md#migrations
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
            "color",
            "initials",
            // The hash of its picture (`data/employees/<id>/avatar.png`); empty shows the initials.
            "avatar",
        ],
        // Default employees remember which default they came from (see `agents::sync_seeds`).
        optional: &["seed"],
    },
    Shape {
        kind: ConfigKind::Team,
        required: &["id", "name", "path", "lead", "members", "sharedContext", "aboutYou", "readCommits"],
        optional: &[],
    },
    // The paths of the person's home hidden from agents (`host_env`), one row; none means the defaults.
    Shape { kind: ConfigKind::HostEnv, required: &["paths"], optional: &[] },
    // The language the app is used in (`lang`), one row; none means Chinese.
    Shape { kind: ConfigKind::Language, required: &["language"], optional: &[] },
    // The time zone Janus keeps time in (`zone`, empty for the system's), one row; none follows the system.
    Shape { kind: ConfigKind::TimeZone, required: &["zone"], optional: &[] },
    // Code mode: whether the MCP router gives `run_code` (`enabled`), one row; none means on.
    Shape { kind: ConfigKind::CodeMode, required: &["enabled"], optional: &[] },
    // Whether a Git source with news is updated on its own, one row; none means on.
    Shape { kind: ConfigKind::LibrarySettings, required: &["autoUpdate"], optional: &[] },
    // Phone access: whether phones on the local network may reach Janus (`devices`), one row; none
    // means off.
    Shape { kind: ConfigKind::PhoneAccess, required: &["enabled"], optional: &[] },
    Shape {
        kind: ConfigKind::Agent,
        required: &["id", "kind", "name", "auth", "commandPath", "prompt", "env", "status", "createdAt"],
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
