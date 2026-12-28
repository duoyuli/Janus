//! The kinds of agent (Agent 类型): what an agent runs on, and everything Janus does differently
//! for each kind (docs/decisions/20261223-code_structure.md#agent_kinds).
//!
//! Each kind is a module here with its `Profile`: the facts, which every kind must give, and its
//! `Driver`, the little code of its own. `AgentKind::profile` is the one place that names every
//! kind. The rest of Janus asks `kind.profile()` (or `kind.driver()` for that code) instead of
//! matching on the kind, and what follows from the facts is derived once, on `Profile`.

mod antigravity;
mod claude;
mod claude_sessions;
pub(crate) mod codex;
mod codex_sessions;
mod grok;
mod opencode;
mod pi;
mod profile;

use anyhow::{Result, anyhow};
use janus_base::lang::Lang;
use janus_base::wire_enum;
use serde_json::Value;
use std::path::Path;

pub use pi::PI_PROVIDER_VAR;
pub use profile::{
    Account, AccountLogin, ApiCheck, BoardWait, ConfigDir, Copied, Fit, Goal, GoalClear, GoalReport, HttpMcp,
    InstructionChannel, Kept, Launch, NativeWait, OpeningMode, PlanCall, Profile, RecordLayout, RecordLine, Records,
    Retrying, SessionFolders,
};

wire_enum! {
    /// What an agent runs on (its kind): Codex or Claude Code, each started through its official runtime;
    /// Pi, started through `pi-acp` and Janus's launcher;
    /// or OpenCode, Antigravity and Grok, whose own programs serve ACP
    /// (docs/decisions/20261223-agent_runtimes.md#kinds).
    pub enum AgentKind {
        Codex = "codex",
        Claude = "claude",
        Pi = "pi",
        Opencode = "opencode",
        Antigravity = "antigravity",
        Grok = "grok",
    }
}

impl AgentKind {
    /// The kind an agent's `kind` names.
    pub fn of(kind: &str) -> Result<AgentKind> {
        AgentKind::parse(kind).ok_or_else(|| anyhow!("不支持的 Agent 类型：{kind}"))
    }

    /// What its sessions of record `id` list Janus's own server as.
    pub fn own_server(self, id: &str) -> String {
        self.profile().own_server.map_or_else(|| "janus".to_string(), |name| name(id))
    }

    /// What an agent of this kind is: the one place that tells the kinds apart.
    pub fn profile(self) -> &'static Profile {
        match self {
            AgentKind::Codex => &codex::PROFILE,
            AgentKind::Claude => &claude::PROFILE,
            AgentKind::Pi => &pi::PROFILE,
            AgentKind::Opencode => &opencode::PROFILE,
            AgentKind::Antigravity => &antigravity::PROFILE,
            AgentKind::Grok => &grok::PROFILE,
        }
    }

    /// The code Janus runs for an agent of this kind.
    pub fn driver(self) -> &'static dyn Driver {
        self.profile().driver
    }

    /// The kinds that can lead a goal, in their order.
    pub fn leads() -> impl Iterator<Item = AgentKind> {
        AgentKind::ALL.iter().copied().filter(|k| k.profile().can_lead())
    }

    /// The names of the kinds that can lead, as one choice in `lang`: 「Codex、Claude Code 或
    /// Grok」.
    pub fn lead_names(lang: Lang) -> String {
        names(AgentKind::leads(), lang, Joined::Or)
    }
}

/// How a list of names is read: all of them, or one of them.
#[derive(Clone, Copy)]
pub enum Joined {
    And,
    Or,
}

/// The names of `kinds` for the person to read in `lang`: 「Codex、Claude Code 和 Pi」,
/// "Codex, Claude Code or Pi".
pub fn names(kinds: impl IntoIterator<Item = AgentKind>, lang: Lang, joined: Joined) -> String {
    let names: Vec<&str> = kinds.into_iter().map(|k| k.profile().name()).collect();
    let (comma, last) = match (lang, joined) {
        (Lang::Zh, Joined::And) => ("、", "和"),
        (Lang::Zh, Joined::Or) => ("、", "或"),
        (Lang::En, Joined::And) => (", ", "and"),
        (Lang::En, Joined::Or) => (", ", "or"),
    };
    match names.split_last() {
        None => String::new(),
        Some((one, [])) => one.to_string(),
        Some((tail, rest)) => format!("{} {last} {tail}", rest.join(comma)),
    }
}

/// Where an agent about to start works, for `Driver::prepare_config`.
pub struct Place<'a> {
    /// Its isolated config directory.
    pub config: &'a Path,
    /// Its sandbox HOME.
    pub home: &'a Path,
    /// Whether the account its kind shares on this Mac is signed in (`Account::Shared`).
    pub mac_signed_in: bool,
    /// The person's own home folder, and what of it is kept from the agent.
    pub person: &'a Path,
    pub rules: &'a crate::host_env::Rules,
}

/// The code a kind of agent needs of its own, where its facts (`Profile`) are not enough. No
/// method has a default: a new kind writes each of them.
pub trait Driver: Sync {
    /// What its sessions' variables add for the agent's sign-in method, beyond its custom API's
    /// key (`Profile::api_key_var`): `secret` reads one of its saved secrets.
    fn sign_in_env(&self, agent: &super::Agent, secret: &dyn Fn(&str) -> String) -> Vec<(&'static str, String)>;

    /// Bring the agent's isolated config directory and its sandbox HOME in line with how it signs in and
    /// with this system, before its process starts: settings Janus owns there, never resources or
    /// instructions.
    fn prepare_config(&self, agent: &super::Agent, place: &Place<'_>) -> Result<()>;

    /// What a session is opened with on top of its resources (`_meta` of `session/new`), given
    /// `system`: Janus's instructions for the session, when its channel is the system prompt.
    fn open_meta(&self, meta: &mut Value, system: Option<&str>);

    /// The `_meta` of `session/new` that has it load a bundle of skills at `path`.
    fn bundle_meta(&self, path: &Path) -> Value;

    /// What 「复制本机配置」 copies from folder `src` (`~` is the `person`'s home): each file and
    /// what it holds, never a secret.
    fn import_plan(&self, src: &Path, person: &Path) -> Vec<(String, String)>;

    /// What to write for planned file `file` instead of a plain copy; `None` copies it as it is.
    fn import_file(&self, src: &Path, file: &str) -> Result<Option<Vec<u8>>>;

    /// Whatever the copied files in the agent's `home` need beyond being cut down to how to reach a model
    /// (`Profile::copied`).
    fn tidy_import(&self, home: &Path, person: &Path) -> Result<()>;

    /// The environment variables that carry its credentials or endpoint when it is not signed in
    /// through its own store, read from the person's shell on import (`src` is the folder copied).
    fn credential_vars(&self, src: &Path) -> Vec<String>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// What each kind gives agrees with itself: the folder its own setup is in is among the paths
    /// hidden by default; a custom API whose key Janus checks has a key field, and one Janus
    /// cannot check is filled in as environment lines; only a kind Janus logs in has a login; and
    /// a kind that cannot lead says so in its note, one that can does not.
    #[test]
    fn each_profile_agrees_with_itself() {
        use crate::AuthMethod;
        use crate::catalog::FieldKey;
        for kind in AgentKind::ALL {
            let p = kind.profile();
            let home = p.home.trim_start_matches("~/");
            assert!(
                p.host_paths.iter().any(|h| home == *h || home.starts_with(&format!("{h}/"))),
                "{kind:?}: {home} is hidden by default"
            );
            if let Some(api) = p.catalog.auths.iter().find(|a| a.id == AuthMethod::Apikey) {
                let key = api.fields.iter().any(|f| f.key == FieldKey::ApiKey);
                assert_eq!(key, p.api_check != ApiCheck::Env, "{kind:?}: the key field and the check");
                assert_eq!(api.env, p.api_check == ApiCheck::Env, "{kind:?}: environment lines and the check");
            }
            let logs_in = p.catalog.auths.iter().filter(|a| a.login).map(|a| a.id).collect::<Vec<_>>();
            assert_eq!(logs_in, p.account_login.iter().map(|l| l.auth).collect::<Vec<_>>(), "{kind:?}: who logs in");
            let says = p.catalog.note.unwrap_or_default().contains("不能担任负责人");
            assert_eq!(says, !p.can_lead(), "{kind:?}: its note says whether it can lead");
        }
    }

    #[test]
    fn the_lead_kinds_are_named_from_the_profiles() {
        assert_eq!(AgentKind::lead_names(Lang::Zh), "Codex、Claude Code 或 Grok");
        assert_eq!(AgentKind::lead_names(Lang::En), "Codex, Claude Code or Grok");
    }

    /// A goal is read where its kind reports it, and only there; Grok's notification carries a
    /// session update, which another kind's notifications do not.
    #[test]
    fn a_goal_is_read_where_its_kind_reports_it() {
        let air =
            json!({ "sessionUpdate": "session_info_update", "_meta": { "jetbrains": { "air": { "goal": null } } } });
        let codex = AgentKind::Codex.profile().goal.as_ref().unwrap();
        assert_eq!(codex.report(&air), Some(&Value::Null), "a cleared goal");
        let grok = AgentKind::Grok.profile();
        assert_eq!(grok.goal.as_ref().unwrap().report(&air), None);
        let params = json!({ "update": { "sessionUpdate": "goal_updated", "status": "active" } });
        let u = grok.session_update("_x.ai/session_notification", &params).unwrap();
        assert_eq!(grok.goal.as_ref().unwrap().report(u).unwrap()["status"], "active");
        assert!(AgentKind::Codex.profile().session_update("_x.ai/session_notification", &params).is_none());
    }
}
