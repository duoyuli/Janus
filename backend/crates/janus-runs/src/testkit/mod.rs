//! What tests of goal runs, and of the service above them, share: `Runs` over a fresh home with
//! the stand-in runtimes, the ports to the parts beside it answering nothing, and a run in memory
//! with no service behind it; what goal runs' flow tests add to the session layer's
//! (`janus_session::testkit::flow`) is in `flow`. Always compiled, used only by
//! tests (`testkit_is_used_only_by_tests`).

pub mod flow;

use crate::orchestrator::{Run, RunRecord};
use crate::{Runs, RunsConfig};
use janus_agents::kinds::AgentKind;
use janus_agents::usage::Ledger;
use janus_base::lang::Lang;
use janus_kernel::Config;
use janus_kernel::told::{Happened, Listener};
use janus_model::pending::LoggedPause;
use janus_model::record::status::RecordStatus;
use janus_model::run::glance::GoalGlance;
use janus_model::run::tree::Tree;
use janus_model::seats::Asker;
use janus_model::session::status::Parked;
use janus_session::{Member, SessionsConfig};
use janus_session::{SendTo, Steer};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use std::time::Duration;

/// What goal runs are built with in a test: what every part reads, the session layer's waits and
/// limits, and goal runs' own (the service's `Configs` has the same names, so one test's settings
/// read the same either way).
pub struct Setup {
    pub shared: Config,
    pub sessions: SessionsConfig,
    pub runs: RunsConfig,
}

/// Goal runs' waits and limits in tests: a failed attempt is retried at once (the test about the
/// pause sets the wait).
pub fn config() -> RunsConfig {
    RunsConfig {
        retry_after: Duration::ZERO,
        max_concurrent_attempts: janus_base::config::DEFAULT_MAX_CONCURRENT_ATTEMPTS,
        max_running_runs: janus_base::config::DEFAULT_MAX_RUNNING_RUNS,
        run_token_reference: None,
    }
}

/// `Runs` over the database in `dir` (a copy of the test template when there is none yet), with
/// the stand-in runtimes installed.
pub fn runs(dir: &Path) -> Arc<Runs> {
    runs_with(dir, |_| {})
}

/// `runs` with some of its settings changed by `set`.
pub fn runs_with(dir: &Path, set: impl FnOnce(&mut Setup)) -> Arc<Runs> {
    std::fs::create_dir_all(dir).unwrap();
    let mut setup = Setup {
        shared: janus_agents::testkit::config(dir),
        sessions: janus_session::testkit::config(),
        runs: config(),
    };
    set(&mut setup);
    let Setup { shared, mut sessions, runs } = setup;
    let library = janus_library::testkit::unheard(dir, |c| *c = shared);
    // As the service does: working leads hold their seats while their collaborators need some.
    sessions.max_agent_sessions = sessions.max_agent_sessions.max(runs.max_running_runs + 1);
    let sessions = janus_session::testkit::over(library.clone(), sessions);
    let runs = Runs::new(sessions, library.clone(), runs, Arc::new(Nothing), Arc::new(Nothing), Default::default());
    let parker = Arc::new(Parker(Arc::downgrade(&runs)));
    runs.k.listen(vec![janus_kernel::told::weakly(&library), janus_kernel::told::weakly(&runs), parker]);
    runs
}

/// What the service's junction does for goal runs and Solos alike when a session waits for a
/// seat, for goal runs alone: the lead of the idlest parkable run closes.
struct Parker(Weak<Runs>);

impl Listener for Parker {
    fn heard(&self, what: Happened<'_>) {
        if let Happened::SeatWanted = what
            && let Some(runs) = self.0.upgrade()
            && let Some((_, run)) = runs.idlest()
        {
            let _ = runs.sessions.send_steer(&*run, SendTo::LEAD, Steer::Park(Parked::Full));
        }
    }
}

/// What the parts beside goal runs answer, when nothing does: no view of a record, no memories.
struct Nothing;

impl janus_ports::RecordViews for Nothing {
    fn goal_glance(&self, _: &str, _: Lang) -> anyhow::Result<Option<GoalGlance>> {
        Ok(None)
    }

    fn pause(&self, _: &str) -> anyhow::Result<Option<LoggedPause>> {
        Ok(None)
    }

    fn usage_ledger(&self, _: &str, _: Option<i64>) -> anyhow::Result<Option<Ledger>> {
        Ok(None)
    }

    fn asks(
        &self,
        _: &janus_kernel::records::RecordRow,
        _: bool,
        _: Lang,
    ) -> anyhow::Result<janus_model::pending::RecordAsks> {
        Ok(Default::default())
    }

    fn inbox_entries(
        &self,
        _: &janus_kernel::records::RecordRow,
        _: String,
        _: bool,
        _: Lang,
    ) -> anyhow::Result<janus_model::inbox::RecordEntries> {
        Ok(Default::default())
    }

    fn keep_only(&self, _: &std::collections::HashSet<String>) {}
}

impl janus_ports::ProjectMemory for Nothing {
    fn note(&self, _: &str, _: Lang) -> String {
        String::new()
    }

    fn tool_definitions(&self, _: janus_model::tools::Tools, _: Lang) -> Vec<serde_json::Value> {
        vec![]
    }

    fn tool(
        &self,
        _: &dyn janus_session::serve::Caller,
        _: &janus_model::session::SessionKey,
        _: janus_model::tools::Tools,
        _: &str,
        _: &serde_json::Value,
    ) -> Option<std::result::Result<String, String>> {
        None
    }

    fn corrections(&self, _: &str) -> anyhow::Result<Option<janus_model::memory::Corrections>> {
        Ok(None)
    }
}

/// A run of `project_size` members (the first leads) in memory, with no service behind it.
pub fn test_run(project_size: usize) -> Run {
    Run::new(RunRecord {
        id: "r-test".into(),
        goal: "测试目标".into(),
        workdir: PathBuf::from("/tmp"),
        worktree: None,
        direct: None,
        placed: None,
        tree: Tree::of(std::path::Path::new("/tmp"), None),
        members: (0..project_size)
            .map(|i| Member {
                id: format!("m{i}"),
                name: format!("成员{i}"),
                duty: String::new(),
                agent: String::new(),
                agent_name: String::new(),
                lead: i == 0,
                model: String::new(),
                effort: String::new(),
                session: json!({}),
                permission: String::new(),
                kind: AgentKind::Claude,
                prompt: String::new(),
                employee_prompt: String::new(),
                resources: vec![],
                employee: String::new(),
                employee_version: None,
                propose_employees: false,
                can_dispatch: false,
                own_agent: None,
                left: false,
            })
            .collect(),
        git: false,
        base_ref: String::new(),
        shared_context: String::new(),
        goal_images: vec![],
        lang: Lang::Zh,
        last_seq: 0,
        status: RecordStatus::Starting,
        asker: Asker::Person,
        runs: std::sync::Weak::new(),
    })
}

/// A collaborator of `kind` named Reviewer on Codex, with its agent's and its employee's
/// instructions.
pub fn member_with(kind: AgentKind, provider: &str, employee: &str) -> Member {
    let mut m = (*test_run(1).hub.members()[0]).clone();
    m.name = "Reviewer".into();
    m.kind = kind;
    m.agent_name = "Codex".into();
    m.prompt = provider.into();
    m.employee_prompt = employee.into();
    m
}
