//! What tests of the steward, and of the service above it, share: `Steward` over a fresh home with
//! the stand-in runtimes, the ports to the parts beside it answering nothing; the settings a test
//! runs it with (WeChat, the connectors and the Trash nowhere real); a test database that checks
//! the steward's setup objects as well as the library's; the stand-in sidecar; and the steward set
//! up as the app's setup sheet leaves it. Always compiled, used only by tests
//! (`testkit_is_used_only_by_tests`).

pub mod telegram;

use crate::store::channels::{ChannelKind, ChannelLink, ChannelsDb};
use crate::store::projects::{TEAM_MESSAGE, TeamMessage, team_message_of};
use crate::wiki::about_you::WikiAboutYou;
use crate::{Settings, Source, Steward, StewardConfig, StewardPorts};
use anyhow::{Result, bail};
use janus_agents::usage::Ledger;
use janus_base::lang::Lang;
use janus_base::layout::Layout;
use janus_base::paths::Written;
use janus_base::pill::{Pill, Tone};
use janus_base::problem::Problem;
use janus_kernel::Config;
use janus_kernel::records::RecordRow;
use janus_model::chat::NewChat;
use janus_model::dispatch::{HandedBack, HandedTo, Stopper};
use janus_model::inbox::{InboxLists, RecordEntries};
use janus_model::loops::LoopGlance;
use janus_model::memory::Corrections;
use janus_model::pending::{LoggedPause, PendingFact, PendingKind, RecordAsks};
use janus_model::record::facts::OpFacts;
use janus_model::record::glance::RecordGlance;
use janus_model::record::status::RunOrigin;
use janus_model::run::glance::GoalGlance;
use janus_model::run::merge::MergeBack;
use janus_model::run::origin::NewGoal;
use janus_model::session::SessionKey;
use janus_model::session::message::{LastSaid, WaitingSaid};
use janus_model::tools::Tools;
use janus_ports::Boxed;
use janus_session::SessionsConfig;
use janus_session::action::{ActionReply, ActionRequest, Refused};
use janus_session::serve::Caller;
use janus_store::shape::round_trip;
use janus_store::{ConfigKind, Db};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

/// A field of a form, or a file of it under the name it was given.
pub(crate) struct Field {
    pub name: String,
    pub file: Option<String>,
    pub content: Vec<u8>,
}

impl Field {
    pub fn text(&self) -> String {
        String::from_utf8(self.content.clone()).unwrap()
    }
}

/// The fields of a `multipart/form-data` body, read by the letter: one a service would not take is a failed test.
pub(crate) fn form_of(h: &axum::http::HeaderMap, body: &[u8]) -> Vec<Field> {
    let kind = h.get("content-type").and_then(|v| v.to_str().ok()).unwrap_or_default();
    let Some(edge) = kind.strip_prefix("multipart/form-data; boundary=") else { return vec![] };
    let said: usize = h["content-length"].to_str().unwrap().parse().unwrap();
    assert_eq!(said, body.len());
    let at = |of: &[u8], what: &[u8]| of.windows(what.len()).position(|w| w == what);
    let (start, between) = (format!("--{edge}\r\n"), format!("\r\n--{edge}"));
    let mut rest = body.strip_prefix(start.as_bytes()).expect("the first boundary");
    let mut out = vec![];
    loop {
        let (head, end) = (at(rest, b"\r\n\r\n").unwrap(), at(rest, between.as_bytes()).unwrap());
        let words = std::str::from_utf8(&rest[..head]).unwrap();
        let of = |key: &str| Some(words.split_once(&format!("{key}=\""))?.1.split_once('"')?.0.to_string());
        out.push(Field { name: of(" name").unwrap(), file: of("filename"), content: rest[head + 4..end].to_vec() });
        rest = &rest[end + between.len()..];
        match rest.strip_prefix(b"\r\n") {
            Some(more) => rest = more,
            None => {
                assert_eq!(rest, b"--\r\n");
                return out;
            }
        }
    }
}

/// Everything the person can give it is there.
pub(crate) const ALL_GIVEN: crate::agent::tools::Given =
    crate::agent::tools::Given { looks: true, folders: true, channels: true };

/// The tools the steward has as it answers the person, as its model reads them in `l`.
pub fn tools(l: Lang) -> Vec<Value> {
    let all = crate::agent::tools::definitions(l, crate::agent::work::Job::Reply, ALL_GIVEN);
    all.as_array().cloned().unwrap_or_default()
}

/// What is wrong with a stored object of `kind`, as far as the steward and the parts below know its
/// shape: the steward's settings and sources read back as their structs, the rest as the library
/// checks them.
pub fn check(kind: ConfigKind, data: &Value) -> Vec<String> {
    match kind {
        ConfigKind::Steward => round_trip::<Settings>(data),
        ConfigKind::StewardSource => round_trip::<Source>(data),
        _ => janus_library::shape::check(kind, data),
    }
}

/// The database of `layout` for a test (`janus_store::testkit::db`), checking every setup object
/// written (`check`).
pub fn db(layout: &Layout) -> janus_store::Db {
    janus_store::testkit::db(layout, check)
}

/// The steward's settings in a test over `dir`: its own clock, the chat channels at an address nothing listens
/// on (a test that binds one starts a stand-in and sets its address), the connectors' makers
/// and the Mac's helper nowhere, and a Trash of its own.
pub fn config(dir: &Path) -> StewardConfig {
    StewardConfig {
        tick: crate::agent::work::TICK,
        fold_after: crate::agent::work::FOLD_AFTER,
        wechat_url: "http://127.0.0.1:9".into(),
        telegram_url: "http://127.0.0.1:9".into(),
        feishu_url: "http://127.0.0.1:9".into(),
        connectors_url: String::new(),
        mail_url: String::new(),
        apple_helper: String::new(),
        file_text: janus_file_text::testkit::helper(),
        github_secret: "",
        // Never the person's Trash.
        trash_dir: dir.join("trash").written(),
    }
}

/// What the steward is built with in a test: what every part reads, the session layer's waits and
/// limits, and its own settings (the service's `Configs` has the same names).
pub struct Setup {
    pub shared: Config,
    pub sessions: SessionsConfig,
    pub steward: StewardConfig,
}

/// `Steward` over the database in `dir` (a copy of the test template when there is none yet), with
/// the stand-in runtimes installed; no goal run, Solo or record view is beside it.
pub fn steward(dir: &Path) -> Arc<Steward> {
    steward_with(dir, |_| {})
}

/// `steward` with some of its settings changed by `set`.
pub fn steward_with(dir: &Path, set: impl FnOnce(&mut Setup)) -> Arc<Steward> {
    let mut setup = Setup {
        shared: janus_agents::testkit::config(dir),
        sessions: janus_session::testkit::config(),
        steward: config(dir),
    };
    set(&mut setup);
    let Setup { shared, sessions, steward } = setup;
    let k = janus_agents::testkit::kernel_with(dir, check, janus_library::testkit::assets(), |c| *c = shared);
    let agents = janus_agents::Agents::new(k.clone(), janus_agents::testkit::agents_config());
    let library = janus_library::Library::new(k.clone(), agents.clone());
    let sessions = janus_session::Sessions::new(
        k.clone(),
        agents.clone(),
        library.clone(),
        sessions,
        WikiAboutYou::new(k.clone()),
        Arc::new(Nothing),
    );
    let nothing = Arc::new(Nothing);
    let ports = StewardPorts {
        runs: nothing.clone(),
        solos: nothing.clone(),
        records: nothing.clone(),
        views: nothing.clone(),
        memory: nothing.clone(),
        shown: nothing,
    };
    let steward = Steward::new(sessions, agents, library.clone(), steward, ports);
    k.listen(vec![janus_kernel::told::weakly(&library), janus_kernel::told::weakly(&steward)]);
    steward
}

/// The stand-in steward sidecar (`testdata/fake_pi.py`) in place of the pi SDK, for `steward`:
/// put where its version would be installed, run by the test's `node` (which is Python).
pub fn stand_in_sidecar(steward: &Steward) {
    let dir = steward.k.cfg.layout.steward_sidecar().join(crate::sidecar::version(&steward.k.assets.sidecar));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(janus_base::testkit::testdata("fake_pi.py"), dir.join("sidecar.mjs")).unwrap();
    std::fs::write(dir.join(crate::sidecar::MARKER), "{}").unwrap();
}

/// `ms` go by since connector `id` was last collected, for what is told of it and what is on record.
#[cfg(test)]
pub(crate) fn collection_ages(steward: &Steward, id: &str, ms: i64) {
    if let Some(c) = steward.state.collected.lock().unwrap().get_mut(id) {
        c.at -= ms;
    }
    let sql = "UPDATE steward_activity SET at = at - ?1,
                 data = json_set(data, '$.slot', json_extract(data, '$.slot') - ?1, '$.went', json_extract(data, '$.went') - ?1)
               WHERE kind = 'checked' AND json_extract(data, '$.source') = ?2";
    steward.k.db.conn().execute(sql, params![ms, id]).unwrap();
    janus_kernel::testkit::time_passes(&steward.k, ms);
}

/// `steward` set up as the app's setup sheet leaves it: a model and its key, and consent; the
/// settings in `more` are saved with them.
pub fn set_up(steward: &Steward, more: Value) {
    let mut settings =
        json!({ "api": "openai", "baseUrl": "https://example.test/v1", "model": "m-1", "key": "sk-secret-key-123" });
    for (k, v) in more.as_object().unwrap() {
        settings[k] = v.clone();
    }
    steward.save_steward_settings(typed(settings)).unwrap();
    steward.steward_consent(typed(json!({ "agree": true }))).unwrap();
}

/// `steward` connected to WeChat, as a scan would leave it, with nothing listening at its address.
pub fn link_wechat(steward: &Steward) {
    let link = ChannelLink {
        channel: ChannelKind::Wechat,
        id: "link".into(),
        bot_id: "bot".into(),
        bot_name: String::new(),
        user_id: "me".into(),
        user_name: String::new(),
        base_url: "http://127.0.0.1:9".into(),
        protocol: crate::channels::wechat::ilink::PROTOCOL.into(),
        consented_at: 1,
        connected_at: 1,
        cursor: String::new(),
        last_in: None,
        lapse: None,
    };
    steward.k.db.put_channel_link(&link).unwrap();
}

/// What only tests read of the steward's records.
pub trait TestStewardDb {
    /// The team message of message `message`, the first when it tells of several (the
    /// conversation's view reads them all at once).
    fn team_message(&self, message: &str) -> Result<Option<TeamMessage>>;
}

impl TestStewardDb for Db {
    fn team_message(&self, message: &str) -> Result<Option<TeamMessage>> {
        let conn = self.conn();
        Ok(conn
            .query_row(
                &format!("{TEAM_MESSAGE} WHERE t.message = ?1 ORDER BY t.n LIMIT 1"),
                params![message],
                team_message_of,
            )
            .optional()?)
    }
}

/// A request body as the route reads it: `v` as the typed body it stands for.
pub fn typed<T: serde::de::DeserializeOwned>(v: Value) -> T {
    serde_json::from_value(v).expect("a body the route reads")
}

/// What the person writes to `steward` in the app, and its answer once there: the reply's id, or why
/// there is none.
pub async fn answered(steward: &Arc<Steward>, ask: crate::MessageAsk) -> Result<Value> {
    let said = steward.keep_said(ask)?;
    let answer = steward.answer_in_app(said).await??;
    Ok(json!({ "id": answer.ok_or_else(|| anyhow::anyhow!("cleared: not answered"))?.reply.id }))
}

/// Wait until `steward` is at nothing, in either lane.
pub async fn idle(steward: &Steward) {
    for _ in 0..500 {
        if *steward.state.doing.lock().unwrap() == crate::agent::work::Doing::default() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("the steward is at {:?}", steward.state.doing.lock().unwrap());
}

/// What the parts beside the steward answer, when nothing does: no goal run, no chat or Loop, no
/// record to ask about or act on, no view, no project memory; and to the session layer, no record a
/// retraction reads.
struct Nothing;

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

    fn take_chat(&self, _: &RecordRow, _: &janus_model::who::Team) -> Result<()> {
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

    fn run_in_folder(&self, _: &std::path::Path) -> Option<String> {
        None
    }
}

impl janus_ports::SoloStarts for Nothing {
    fn start_chat(&self, _: NewChat, _: RunOrigin) -> Result<String> {
        bail!("no chats in this test")
    }

    fn folder_taken(&self, _: &str, _: &str) -> Result<Option<String>> {
        Ok(None)
    }

    fn still_out(&self, _: &str) -> Result<Vec<String>> {
        Ok(vec![])
    }

    fn loops(&self) -> Result<Vec<LoopGlance>> {
        Ok(vec![])
    }

    fn lists_read(&self) {}

    fn wake_loop_now(&self, _: &str) -> Result<()> {
        bail!("no Loops in this test")
    }

    fn hand_back<'a>(
        &'a self,
        _: &'a str,
        _: &'a HandedBack,
        _: &'a (dyn Fn(Lang) -> String + Sync),
    ) -> Boxed<'a, Result<HandedTo>> {
        Box::pin(async { bail!("no chats in this test") })
    }

    fn loop_of(&self, _: &str) -> Option<LoopGlance> {
        None
    }

    fn loops_stopped(&self, _: Lang) -> Option<Problem> {
        None
    }
}

impl janus_ports::Records for Nothing {
    fn live(&self, _: &str) -> bool {
        false
    }

    fn now(&self, _: &str) -> Vec<janus_model::session::now::Now> {
        vec![]
    }

    fn facts(&self, row: &RecordRow) -> OpFacts {
        panic!("no action rule for {} in this test", row.id)
    }

    /// What a test's record waits for and delivered, as its snapshot has them (`waits`, `delivered`).
    fn asks(&self, row: &RecordRow, _: Lang) -> Result<RecordAsks> {
        let waits = row.snapshot["waits"].as_str();
        let pending = waits.map(|w| PendingFact::new("q1".into(), PendingKind::Question, None, true).says(w));
        let delivered = Some(row.snapshot["delivered"].clone()).filter(|d| d.is_object());
        Ok(RecordAsks { pending: pending.into_iter().collect(), delivered })
    }

    fn row_label(&self, row: &RecordRow, _: Lang) -> Pill {
        Pill { text: row.status.as_str().into(), tone: Tone::Gray }
    }

    fn listed(&self, _: Vec<RecordRow>, _: Lang) -> Result<Vec<RecordGlance>> {
        Ok(vec![])
    }

    fn inbox(&self, _: Lang, _: i64) -> Result<InboxLists> {
        Ok(Default::default())
    }

    fn request_action<'a>(
        &'a self,
        _: &'a str,
        _: &'a ActionRequest,
    ) -> Boxed<'a, std::result::Result<ActionReply, Refused>> {
        Box::pin(async { Err(Refused::NotFound) })
    }
}

impl janus_ports::WorkShown for Nothing {
    fn work(&self, _: &[(RecordRow, String)], _: Lang) -> Result<Vec<Value>> {
        Ok(vec![])
    }

    fn states(&self, rows: &[&RecordRow], l: Lang) -> Result<Vec<Pill>> {
        Ok(rows.iter().map(|row| janus_ports::Records::row_label(self, row, l)).collect())
    }

    fn left_going(&self, _: &RecordRow, _: i64, _: Lang) -> Result<Vec<janus_model::shown::LeftWork>> {
        Ok(vec![])
    }

    fn asked(&self, _: &[janus_ports::AskNumber], _: Lang) -> Result<janus_ports::AsksShown> {
        Ok(Default::default())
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

    fn asks(&self, _: &RecordRow, _: bool, _: Lang) -> Result<RecordAsks> {
        Ok(Default::default())
    }

    fn inbox_entries(&self, _: &RecordRow, _: String, _: bool, _: Lang) -> Result<RecordEntries> {
        Ok(Default::default())
    }

    fn keep_only(&self, _: &HashSet<String>) {}
}

impl janus_ports::ProjectMemory for Nothing {
    fn note(&self, _: &str, _: Lang) -> String {
        String::new()
    }

    fn tool_definitions(&self, _: Tools, _: Lang) -> Vec<Value> {
        vec![]
    }

    fn tool(&self, _: &dyn Caller, _: &SessionKey, _: Tools, _: &str, _: &Value) -> Option<Result<String, String>> {
        None
    }

    fn corrections(&self, _: &str) -> Result<Option<Corrections>> {
        Ok(None)
    }
}

impl janus_session::SaidSource for Nothing {
    fn last_said(&self, _: &str, _: Option<&str>, _: Option<&str>) -> Result<Option<LastSaid>> {
        Ok(None)
    }
    fn waiting(&self, _: &str, _: &str, _: Option<&str>, _: Option<&str>) -> Result<Option<WaitingSaid>> {
        Ok(None)
    }
}
