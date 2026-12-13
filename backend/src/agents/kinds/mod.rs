//! The kinds of agent (Agent 类型): what an agent runs on, and everything Janus does differently
//! for each kind (docs/decisions/20261211-agent_profiles.md).
//!
//! Each kind is a module here with its `Profile`: the facts, which every kind must give, and its
//! `Driver`, the little code of its own. `AgentKind::profile` is the one place that names every
//! kind. The rest of Janus asks `kind.profile()` (or `kind.driver()` for that code) instead of
//! matching on the kind, and what follows from the facts is derived once, on `Profile`.

mod antigravity;
mod claude;
mod codex;
mod grok;
mod opencode;
mod pi;
mod profile;

use crate::base::lang::Lang;
use crate::base::wire::wire_enum;
use anyhow::{Result, anyhow};
use serde_json::Value;
use std::path::Path;

#[cfg(test)]
pub(crate) use pi::PI_PROVIDER_VAR;
pub use profile::{
    AccountLogin, ApiCheck, ConfigDir, Fit, Goal, GoalClear, GoalReport, HttpMcp, InstructionChannel, Profile,
    RecordLayout, RecordLine, Records,
};

wire_enum! {
    /// What an agent runs on (its kind): Codex or Claude Code, each started through its official runtime;
    /// Pi, started through `pi-acp` and Janus's launcher (docs/decisions/20261202-pi_runtime.md);
    /// or OpenCode, Antigravity and Grok, whose own programs serve ACP
    /// (docs/decisions/20261211-opencode_and_antigravity.md, docs/decisions/20261211-grok.md).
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
    // @project-doc docs/domains/20261031-agents_and_employees.md#lead_capable
    pub fn leads() -> impl Iterator<Item = AgentKind> {
        AgentKind::ALL.iter().copied().filter(|k| k.profile().can_lead())
    }

    /// The names of the kinds that can lead, as one choice in `lang`: 「Codex、Claude Code、OpenCode
    /// 或 Grok」.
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

/// The code a kind of agent needs of its own, where its facts (`Profile`) are not enough. No
/// method has a default: a new kind writes each of them.
pub trait Driver: Sync {
    /// What its sessions' variables add for the agent's sign-in method, beyond its custom API's
    /// key (`Profile::api_key_var`): `secret` reads one of its saved secrets.
    fn sign_in_env(&self, agent: &super::Agent, secret: &dyn Fn(&str) -> String) -> Vec<(&'static str, String)>;

    /// Bring the agent's isolated config directory `config` and its sandbox HOME `home` in line
    /// with how it signs in, before its process starts: settings Janus owns there, never
    /// resources or instructions. `person` is the person's own home folder, only ever read.
    // @project-doc docs/operations/20261031-security.md#agent_isolation
    fn prepare_config(&self, agent: &super::Agent, config: &Path, home: &Path, person: &Path) -> Result<()>;

    /// What a session is opened with on top of its resources (`_meta` of `session/new`), given
    /// `system`: Janus's instructions for the session, when its channel is the system prompt.
    fn open_meta(&self, meta: &mut Value, system: Option<&str>);

    /// The `_meta` of `session/new` that has it load a bundle of skills at `path`.
    fn bundle_meta(&self, path: &str) -> Value;

    /// What 「复制本机配置」 copies from folder `src` (`~` is the `person`'s home): each file and
    /// what it holds, never a secret.
    // @project-doc docs/operations/20261031-security.md#local_config_import
    fn import_plan(&self, src: &Path, person: &Path) -> Vec<(String, String)>;

    /// What to write for planned file `file` instead of a plain copy; `None` copies it as it is.
    fn import_file(&self, src: &Path, file: &str) -> Result<Option<Vec<u8>>>;

    /// Cut the copied files in the agent's `home` down to how to reach a model.
    fn tidy_import(&self, home: &Path, person: &Path) -> Result<()>;

    /// The environment variables that carry its credentials or endpoint when it is not signed in
    /// through its own store, read from the person's shell on import (`src` is the folder copied).
    fn credential_vars(&self, src: &Path) -> Vec<String>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A runtime is installed, found and shown by its id, which is the kind of agent it starts.
    #[test]
    fn each_kind_runs_its_own_runtime() {
        for kind in AgentKind::ALL {
            assert_eq!(kind.profile().runtime.id, kind.as_str());
        }
    }

    /// What each kind gives agrees with itself: the folder its own setup is in is hidden from
    /// every agent by default; a custom API whose key Janus checks has a key field, and one Janus
    /// cannot check is filled in as environment lines; only a kind Janus logs in has a login; and
    /// a kind that cannot lead says so in its note, one that can does not.
    #[test]
    fn each_profile_agrees_with_itself() {
        use crate::agents::AuthMethod;
        use crate::agents::catalog::FieldKey;
        for kind in AgentKind::ALL {
            let p = kind.profile();
            let home = p.home.trim_start_matches("~/");
            let hidden = crate::agents::host_env::DEFAULT_HIDDEN;
            assert!(
                hidden.iter().any(|(h, _)| home == *h || home.starts_with(&format!("{h}/"))),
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
        assert_eq!(AgentKind::lead_names(Lang::Zh), "Codex、Claude Code、OpenCode 或 Grok");
        assert_eq!(AgentKind::lead_names(Lang::En), "Codex, Claude Code, OpenCode or Grok");
    }

    /// A goal is read where its kind reports it, and only there; Grok's notification carries a
    /// session update, which another kind's notifications do not.
    #[test]
    fn a_goal_is_read_where_its_kind_reports_it() {
        let air =
            json!({ "sessionUpdate": "session_info_update", "_meta": { "jetbrains": { "air": { "goal": null } } } });
        let codex = AgentKind::Codex.profile().goal.as_ref().unwrap();
        assert_eq!(codex.report(&air), Some(&Value::Null), "a cleared goal");
        assert_eq!(AgentKind::Opencode.profile().goal.as_ref().unwrap().report(&air), None);
        let grok = AgentKind::Grok.profile();
        let params = json!({ "update": { "sessionUpdate": "goal_updated", "status": "active" } });
        let u = grok.session_update("_x.ai/session_notification", &params).unwrap();
        assert_eq!(grok.goal.as_ref().unwrap().report(u).unwrap()["status"], "active");
        assert!(AgentKind::Codex.profile().session_update("_x.ai/session_notification", &params).is_none());
    }
}
