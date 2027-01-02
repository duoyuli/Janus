//! What tests of the Solos, and of the service above them, share: `Solos` over a fresh home with
//! the stand-in runtimes, the ports to the parts beside it answering nothing; a test database that
//! checks the Loops it stores as well as the library's setup objects; a look at a Loop's clock;
//! a memory written straight into the database; and starting a chat or a Loop, losing a chat's
//! session as a restart does, and reading the stand-in agent's wake prompts, as flow tests do. Always compiled, used only by tests (`testkit_is_used_only_by_tests`).

use crate::Solos;
use crate::loops::LoopInput;
use crate::memory::Memories;
use crate::memory::store::{MemoryDb, MemoryWrite};
use anyhow::{Result, bail};
use janus_agents::usage::Ledger;
use janus_base::lang::Lang;
use janus_base::layout::Layout;
use janus_base::util::now_ms;
use janus_kernel::Config;
use janus_kernel::records::RecordsDb;
use janus_library::Library;
use janus_model::chat::NewChat;
use janus_model::dispatch::Stopper;
use janus_model::memory::MemoryKind;
use janus_model::pending::LoggedPause;
use janus_model::record::Actor;
use janus_model::record::status::RecordStatus;
use janus_model::run::glance::GoalGlance;
use janus_model::run::merge::MergeBack;
use janus_model::run::origin::NewGoal;
use janus_ports::Boxed;
use janus_session::SessionsConfig;
use janus_session::testkit::flow::{WS_TEAM, action_of, stop_hub};
use janus_store::{ConfigKind, Db};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

/// What is wrong with a stored object of `kind`, as far as the Solos and the parts below know its
/// shape.
pub fn check(kind: ConfigKind, data: &Value) -> Vec<String> {
    janus_library::shape::check(kind, data)
}

/// The database of `layout` for a test (`janus_store::testkit::db`), checking every setup object
/// written (`check`).
pub fn db(layout: &Layout) -> janus_store::Db {
    janus_store::testkit::db(layout, check)
}

/// What the Solos are built with in a test: what every part reads and the session layer's waits
/// and limits (the service's `Configs` has the same names).
pub struct Setup {
    pub shared: Config,
    pub sessions: SessionsConfig,
}

/// `Solos` over the database in `dir` (a copy of the test template when there is none yet), with
/// the stand-in runtimes installed; no goal run is behind them.
pub fn solos(dir: &Path) -> Arc<Solos> {
    solos_with(dir, |_| {})
}

/// `solos` with some of its settings changed by `set`.
pub fn solos_with(dir: &Path, set: impl FnOnce(&mut Setup)) -> Arc<Solos> {
    let mut setup = Setup { shared: janus_agents::testkit::config(dir), sessions: janus_session::testkit::config() };
    set(&mut setup);
    let Setup { shared, sessions } = setup;
    let k = janus_agents::testkit::kernel_with(dir, check, janus_library::testkit::assets(), |c| *c = shared);
    let agents = janus_agents::Agents::new(k.clone(), janus_agents::testkit::agents_config());
    let library = janus_library::Library::new(k.clone(), agents.clone());
    let sessions = janus_session::testkit::over(library.clone(), sessions);
    let memories = Memories::new(sessions, library.clone());
    let nothing = Arc::new(Nothing);
    let solos = Solos::new(memories, agents, nothing.clone(), nothing.clone(), nothing, Default::default());
    k.listen(vec![janus_kernel::told::weakly(&library), janus_kernel::told::weakly(&solos)]);
    solos
}

/// What the parts beside the Solos answer, when nothing does: no goal run to queue or read, no
/// view of a record.
struct Nothing;

impl janus_ports::Conversations for Nothing {
    fn said(&self, row: &janus_kernel::records::RecordRow, entry: Option<i64>, _: Lang) -> Result<String> {
        Ok(format!("what was said in {}, entry {entry:?}", row.id))
    }
}

impl janus_ports::GoalRuns for Nothing {
    fn question_returned(
        &self,
        _: &str,
        _: &str,
        _: janus_model::session::first_asked::Returned,
    ) -> anyhow::Result<bool> {
        Ok(false)
    }

    fn answer_from_chat<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
        _: &'a str,
        _: &'a str,
    ) -> janus_ports::Boxed<'a, anyhow::Result<janus_session::first_asked::Stands>> {
        Box::pin(async { anyhow::bail!("no goal runs here") })
    }

    fn enqueue(&self, _: NewGoal) -> Boxed<'_, Result<String>> {
        Box::pin(async { bail!("no goal runs in this test") })
    }

    fn enqueue_now(&self, _: &str, _: NewGoal) -> Result<()> {
        bail!("no goal runs in this test")
    }

    fn take_chat(&self, _: &janus_kernel::records::RecordRow, _: &janus_model::who::Team) -> Result<()> {
        bail!("no goal runs in this test")
    }

    fn last_delivery_text(&self, _: &str) -> Option<String> {
        None
    }

    fn paused(&self, _: &str) -> bool {
        false
    }

    fn merge_backs_since(&self, _: i64) -> Result<Vec<MergeBack>> {
        Ok(vec![])
    }

    fn tell_from_dispatcher<'a>(
        &'a self,
        _: &'a str,
        _: janus_session::messages::HandedBy<'a>,
        _: &'a str,
    ) -> Boxed<'a, Result<()>> {
        Box::pin(async { bail!("no goal runs in this test") })
    }

    fn stop<'a>(&'a self, _: &'a str, _: Option<&'a Stopper>) -> Boxed<'a, Result<()>> {
        Box::pin(async { bail!("no goal runs in this test") })
    }

    fn run_in_folder(&self, _: &Path) -> Option<String> {
        None
    }
}

impl janus_ports::RecordViews for Nothing {
    fn goal_glance(&self, _: &str, _: Lang) -> Result<Option<GoalGlance>> {
        Ok(None)
    }

    fn pause(&self, _: &str) -> Result<Option<LoggedPause>> {
        Ok(None)
    }

    fn usage_ledger(&self, _: &str, _: Option<i64>) -> Result<Option<Ledger>> {
        Ok(None)
    }

    fn asks(&self, _: &janus_kernel::records::RecordRow, _: bool, _: Lang) -> Result<janus_model::pending::RecordAsks> {
        Ok(Default::default())
    }

    fn inbox_entries(
        &self,
        _: &janus_kernel::records::RecordRow,
        _: String,
        _: bool,
        _: Lang,
    ) -> Result<janus_model::inbox::RecordEntries> {
        Ok(Default::default())
    }

    fn keep_only(&self, _: &std::collections::HashSet<String>) {}
}

/// `f` of whether Loop `id` is awake, run while its clock is held: what changes with a wake's end
/// cannot change meanwhile.
pub fn with_loop_clock<T>(solos: &Solos, id: &str, f: impl FnOnce(bool) -> T) -> T {
    let timers = solos.loops.timers.lock().unwrap();
    f(timers.get(id).is_some_and(|t| t.wake.is_some()))
}

/// Whether a chat's copy can be looked at now: nobody holds `Copies`.
pub fn copies_free(solos: &Solos) -> bool {
    solos.copies.free()
}

/// A memory of `project` the lead of no run in particular wrote, put straight into `db`.
pub fn write_memory(db: &Db, project: &str, id: &str, title: &str) {
    let write = MemoryWrite {
        kind: MemoryKind::Fact,
        title,
        hook: "一句话",
        body: "正文",
        refs: &[],
        external: false,
        basis: Default::default(),
        record_id: None,
        who: Actor::Lead,
        author: "负责人",
    };
    db.insert_memory(id, project, &write, now_ms()).unwrap();
}

/// What a session passes `remember` to keep a how-to titled `title`.
pub fn remember(title: &str) -> Value {
    json!({ "kind": "howto", "title": title, "hook": "跑测试之前先装依赖", "body": "先运行 just setup，再运行 just test。" })
}

impl Solos {
    /// Start chat `c` for the person.
    pub async fn create_chat(self: &Arc<Self>, c: NewChat) -> anyhow::Result<String> {
        self.start_chat(c, janus_kernel::records::RecordOrigin::User)
    }
}

/// Start a chat with `employee` and send it `text` once its session is open, as the app does.
pub async fn chat(solos: &Arc<Solos>, employee: &str, text: &str) -> String {
    let id = solos
        .create_chat(NewChat { who: janus_model::who::One::Employee(employee.into()), ..NewChat::default() })
        .await
        .unwrap();
    let message = json!({ "type": "message", "member": "lead", "text": text });
    solos.solo_action(&solos.solo(&id).unwrap(), &action_of(message)).unwrap();
    id
}

/// A command server in the library, so sessions get the library router (`janus-mcp-router`).
pub async fn with_library_server(library: &Library) {
    let script = janus_base::testkit::testdata("fake_mcp.py");
    let config = json!({ "mcpServers": { "probe": { "command": "python3", "args": [script] } } });
    library.import_mcp_config(&config.to_string()).await.unwrap();
}

/// A schedule, read in Janus's time zone.
pub fn cron(expr: &str) -> Value {
    json!({ "cron": expr })
}

/// Employee `id` is the project hub from now on, and nobody else.
pub fn make_project_hub(solos: &Solos, id: &str) {
    let db = &solos.k.db;
    let seed = janus_library::testkit::seed("project-hub");
    for mut e in db.list_config(janus_store::ConfigKind::Employee).unwrap() {
        let is = e["id"] == id;
        if is == (e["seed"] == seed) {
            continue;
        }
        e["seed"] = if is { seed.clone() } else { Value::Null };
        let of = e["id"].as_str().unwrap().to_string();
        db.put_config(janus_store::ConfigKind::Employee, &of, &e, janus_base::util::now_ms()).unwrap();
    }
}

/// `fields` of a Loop of project `ws` as the app sends them; the lead of its team (`flow::ws_team`) is the
/// project hub, who does it, unless someone is already.
pub fn loop_input(solos: &Solos, fields: Value) -> LoopInput {
    if solos.library.project_hub(Lang::Zh).unwrap().is_none() {
        make_project_hub(solos, solos.library.preset(WS_TEAM).unwrap().lead.id());
    }
    janus_base::testkit::input(fields)
}

/// A Loop of project `ws` with `prompt` on `schedule` (`loop_input`), waking right away if
/// `wake_now`: its id and its session's.
pub async fn new_loop(solos: &Arc<Solos>, prompt: &str, schedule: Value, wake_now: bool) -> (String, String) {
    let input = loop_input(solos, json!({ "prompt": prompt, "schedule": schedule, "wakeNow": wake_now }));
    let view = solos.create_loop("ws", input).await.unwrap();
    (view["id"].as_str().unwrap().to_string(), view["solo"].as_str().unwrap().to_string())
}

/// The stand-in agent's wake prompts so far, from its log under the test's `dir`.
pub fn wake_prompts(dir: &Path) -> Vec<String> {
    std::fs::read_to_string(dir.join("fake/calls.log"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.strip_prefix("loop prompt "))
        .map(|j| serde_json::from_str(j).unwrap())
        .collect()
}

/// Lose chat `id`'s live session the way a restart does: only the event log survives, and nothing follows
/// its session's end, which the process that held it did not live to see.
pub async fn restart(solos: &Solos, id: &str) {
    let old = solos.registry.remove(id).unwrap();
    // In memory alone: what drives it takes it for stopped.
    old.hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    stop_hub(&old.hub).await;
    solos.k.db.set_run_status(id, RecordStatus::Interrupted).unwrap();
}
