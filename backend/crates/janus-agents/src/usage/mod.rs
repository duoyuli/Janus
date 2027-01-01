//! The run's usage ledger: a read-only summary derived from the event log, for the run, the lead
//! and collaborator subtotals, each subtask, member, attempt and session. Only the server computes it: the app reads
//! it from `/api/runs/{id}/usage` and only words it (`frontend/macos/Sources/JanusWire/UsageLedger.swift`).
//!
//! - **Tokens** come from the agent's own records of the session when Janus found them
//!   (`source: "records"`, read by `agent_records` while a turn runs and when it ends, however it
//!   ends): running totals by model, of which each reading's increment counts where that reading
//!   was taken, as cost readings do. A session with records counts nothing else for tokens.
//! - Otherwise tokens come from `session/prompt` responses. Each one is the work of that prompt
//!   (ACP's `usage`; the Claude Code and Codex runtimes start it again at every prompt), so the
//!   turns of a session are added up. When the response carries `_meta.quota.model_usage`, its rows
//!   also count subagents and compaction, and they replace `usage` for that turn.
//! - **Context** snapshots (`usage_update`'s `used` / `size`) are the window right now, not
//!   consumption: only the latest value, the peak and the ratio are kept, never added to tokens.
//! - **Cost** is a running total per session (`usage_update`'s `cost`): the latest reading counts.
//!   A reading below the previous one is a reset (`/clear`), so what was reached before it is kept;
//!   a zero after a positive reading is a crashed result and is ignored. Grok gives each turn's
//!   own cost instead (`turnCost`), which is added up. Currencies never mix and nothing is
//!   estimated from tokens.
//! - **Missing stays `None`** and is written 「未上报」 / 「部分上报」, never 0.
//! - **Time** is wall-clock; waiting for an answer is kept apart, by whom it was waited for (`waits`).
//! - The ledger is a pure function of the events, so a full read, a replay prefix, a restart and a
//!   historic run give the same numbers. It never changes scheduling, budgets, states or delivery,
//!   and its reminders change nothing.

use janus_base::lang::Lang;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::run::event_data::ReopenReason;
use janus_model::session::first_asked::FirstAsked;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use words::agent::who;

/// Default reminder thresholds. The run reached this many tokens: below it a run's tokens are no
/// news, however many collaborators share them.
pub const TOKEN_REMINDER: i64 = 100_000_000;
/// One subtask holds at least this share of a run of at least [`SUBTASK_SHARE_FLOOR`] tokens.
pub const SUBTASK_SHARE: f64 = 0.6;
pub const SUBTASK_SHARE_FLOOR: i64 = TOKEN_REMINDER;
/// This many collaborators and no subtask succeeded within [`IDLE_WITHOUT_SUCCESS`].
pub const MANY_COLLABORATORS: usize = 5;
pub const IDLE_WITHOUT_SUCCESS: i64 = 30 * 60 * 1000;
/// The run used this many tokens and no session reported a cost.
pub const COST_BLIND_TOKENS: i64 = 100_000;

/// `session.usage`'s `source` for a reading of the agent's own records (`agent_records`).
pub const RECORDS_SOURCE: &str = "records";

/// Agent ids to display names, given by the caller (the ledger only knows actors).
pub type Names = HashMap<String, String>;

/// Whether a range's token numbers are all there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Completeness {
    /// No session of the range reported tokens.
    #[default]
    Missing,
    /// Every session of the range reported tokens.
    Complete,
    /// Some sessions reported tokens, some did not.
    Partial,
}

impl Completeness {
    pub fn label_in(self, lang: Lang) -> &'static str {
        match self {
            Completeness::Missing => lang.pick("未上报", "not reported"),
            Completeness::Complete => lang.pick("完整", "complete"),
            Completeness::Partial => lang.pick("部分上报", "partly reported"),
        }
    }

    fn of(reported: usize, missing: usize) -> Completeness {
        match (reported, missing) {
            (0, _) => Completeness::Missing,
            (_, 0) => Completeness::Complete,
            _ => Completeness::Partial,
        }
    }
}

/// Token counts under the ACP names. `None` is "not reported", kept apart from 0.
/// `thought` is part of `output`; `cached_read` and `cached_write` are part of `total`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tokens {
    pub total: Option<i64>,
    pub input: Option<i64>,
    pub output: Option<i64>,
    pub cached_read: Option<i64>,
    pub cached_write: Option<i64>,
    pub thought: Option<i64>,
}

impl Tokens {
    /// One count block of a `session.usage` event (or one of its `models` rows). A block without
    /// `totalTokens` but with input or output gets the sum of its parts as total.
    fn read(v: &Value) -> Tokens {
        let n = |k: &str| v[k].as_i64();
        let mut t = Tokens {
            total: n("totalTokens"),
            input: n("inputTokens"),
            output: n("outputTokens"),
            cached_read: n("cachedReadTokens"),
            cached_write: n("cachedWriteTokens"),
            thought: n("thoughtTokens"),
        };
        if t.total.is_none() && (t.input.is_some() || t.output.is_some()) {
            t.total = [t.input, t.output, t.cached_read, t.cached_write].into_iter().flatten().reduce(|a, b| a + b);
        }
        t
    }

    /// The block as `session.usage` writes it, the inverse of `read`; a count not reported is `null`.
    pub fn write(&self) -> Value {
        serde_json::json!({
            "inputTokens": self.input,
            "outputTokens": self.output,
            "totalTokens": self.total,
            "cachedReadTokens": self.cached_read,
            "cachedWriteTokens": self.cached_write,
            "thoughtTokens": self.thought,
        })
    }

    /// The tokens of one turn by model: the quota rows when the agent sent them (they name their
    /// model), else `usage` on the session's current model (`None` as model). Empty when the event
    /// carries no token count (a context snapshot).
    pub(crate) fn of_turn(data: &Value) -> Vec<(Option<String>, Tokens)> {
        let rows: Vec<(Option<String>, Tokens)> = data["models"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|row| (row["model"].as_str().filter(|m| !m.is_empty()).map(str::to_owned), Tokens::read(row)))
            .filter(|(_, t)| t.total.is_some())
            .collect();
        if !rows.is_empty() {
            return rows;
        }
        let usage = Tokens::read(data);
        if usage.total.is_some() { vec![(None, usage)] } else { vec![] }
    }

    /// The share of prompt tokens read from the cache: cache reads over input plus cache reads and
    /// writes. `None` unless the agent reported both input and cache reads.
    pub fn cache_hit_rate(&self) -> Option<f64> {
        let (input, read) = (self.input?, self.cached_read?);
        let prompt = input + read + self.cached_write.unwrap_or(0);
        (prompt > 0).then(|| read as f64 / prompt as f64)
    }

    /// The increment of this running total over `previous`, which becomes this reading; each
    /// count as `rise` takes it. A count this reading lacks stays unreported.
    fn rise(&self, previous: &mut Tokens) -> Tokens {
        let up = |p: &mut Option<i64>, r: Option<i64>| r.map(|r| rise(p.get_or_insert(0), r));
        Tokens {
            total: up(&mut previous.total, self.total),
            input: up(&mut previous.input, self.input),
            output: up(&mut previous.output, self.output),
            cached_read: up(&mut previous.cached_read, self.cached_read),
            cached_write: up(&mut previous.cached_write, self.cached_write),
            thought: up(&mut previous.thought, self.thought),
        }
    }

    /// Add another range's counts; a count neither side reported stays unreported.
    pub fn add(&mut self, other: &Tokens) {
        let plus = |a: Option<i64>, b: Option<i64>| match (a, b) {
            (Some(a), Some(b)) => Some(a + b),
            (a, b) => a.or(b),
        };
        self.total = plus(self.total, other.total);
        self.input = plus(self.input, other.input);
        self.output = plus(self.output, other.output);
        self.cached_read = plus(self.cached_read, other.cached_read);
        self.cached_write = plus(self.cached_write, other.cached_write);
        self.thought = plus(self.thought, other.thought);
    }
}

/// Context window snapshots: the latest, the peak and the window size. Never added to tokens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Context {
    pub used: Option<i64>,
    pub peak: Option<i64>,
    pub size: Option<i64>,
    pub reports: usize,
}

impl Context {
    /// One context reading, with the fullest the context was since the one before (`peak`), when that is not
    /// this one. A `used` of 0 or less says nothing yet, as on the session card.
    fn snapshot(&mut self, used: Option<i64>, peak: Option<i64>, size: Option<i64>) {
        self.reports += 1;
        if let Some(u) = used.filter(|u| *u > 0) {
            self.used = Some(u);
            self.peak = self.peak.max(peak).max(Some(u));
        }
        if let Some(s) = size.filter(|s| *s > 0) {
            self.size = Some(s);
        }
    }

    /// Merge a newer range's snapshots: the peak is the larger one, the latest value the newer one.
    fn merge(&mut self, newer: &Context) {
        self.reports += newer.reports;
        self.peak = self.peak.max(newer.peak);
        self.used = newer.used.or(self.used);
        self.size = newer.size.or(self.size);
    }

    /// The latest snapshot as a share of the window.
    pub fn ratio(&self) -> Option<f64> {
        match (self.used, self.size) {
            (Some(used), Some(size)) if size > 0 => Some(used as f64 / size as f64),
            _ => None,
        }
    }
}

/// A reported cost in one currency, as the agent gave it. An empty currency means none was named.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CostLine {
    pub currency: String,
    pub amount: f64,
    pub sessions: usize,
}

/// A range's cost: one line per currency, added only within the same currency.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cost {
    pub lines: Vec<CostLine>,
    pub reported_sessions: usize,
    pub missing_sessions: usize,
}

impl Cost {
    pub fn reported(&self) -> bool {
        self.reported_sessions > 0
    }

    /// Add one session's cost lines; a session without any is counted as missing.
    pub fn add(&mut self, lines: &[CostLine]) {
        if lines.is_empty() {
            self.missing_sessions += 1;
            return;
        }
        self.reported_sessions += 1;
        for l in lines {
            // Amounts without a currency may be in different units: each stays a line of its own.
            match self.lines.iter_mut().find(|x| !l.currency.is_empty() && x.currency == l.currency) {
                Some(x) => {
                    x.amount += l.amount;
                    x.sessions += l.sessions;
                }
                None => self.lines.push(l.clone()),
            }
        }
        self.lines.sort_by(|a, b| (a.currency.is_empty(), &a.currency).cmp(&(b.currency.is_empty(), &b.currency)));
    }
}

#[derive(Clone, Hash, PartialEq, Eq)]
enum CostSession {
    Native(String),
    Attempt(Option<String>, Option<i64>),
}

/// The increment of a running total over its `previous` reading, which becomes this one. A reading
/// below the previous one means the total started again (`/clear`, a rewritten record), so what
/// was reached before stays and all of this reading is new; a zero after a positive reading is an
/// abnormal result and is ignored.
fn rise<T: Copy + Default + PartialOrd + std::ops::Sub<Output = T>>(previous: &mut T, reading: T) -> T {
    let zero = T::default();
    if reading <= zero && *previous > zero {
        return zero;
    }
    let delta = if reading < *previous { reading } else { reading - *previous };
    *previous = reading;
    delta
}

/// Convert cumulative native-session readings (reported cost, and tokens from the agent's records)
/// into increments before assigning them to subtasks: an increment counts for the subtask, attempt and
/// time of the reading that shows it. The running scheduler and usage over past periods consume the same
/// ordered events.
#[derive(Clone, Default)]
pub(crate) struct SessionReadings {
    current: HashMap<(String, Option<String>, Option<i64>), String>,
    previous: HashMap<(String, CostSession, String), f64>,
    /// Native sessions (actor, session id) with records readings: their prompt responses' tokens
    /// are in the records already.
    recorded: HashSet<(String, String)>,
    /// Each recorded session's last reading by model (actor, session id, model as recorded).
    tokens: HashMap<(String, String, String), Tokens>,
    /// The models that used tokens in each recorded session's turn so far.
    turn_models: HashMap<(String, String), HashSet<String>>,
}

impl SessionReadings {
    fn sid<'a>(&'a self, e: &'a Event, actor: &str) -> Option<&'a str> {
        e.data
            .as_ref()
            .and_then(|d| d["session"].as_str())
            .filter(|s| !s.is_empty())
            .or_else(|| self.current.get(&(actor.to_owned(), e.subtask.clone(), e.attempt)).map(String::as_str))
    }

    pub(crate) fn observe(&mut self, e: &Event) -> Option<(String, f64)> {
        let actor = session_actor(e);
        let d = e.data.as_ref().unwrap_or(&Value::Null);
        let sid = d["session"].as_str().filter(|s| !s.is_empty());
        match e.kind() {
            EventKind::AttemptStarted | EventKind::MemberStatus => {
                let owner = (actor.into(), e.subtask.clone(), e.attempt);
                if let Some(sid) = sid {
                    self.current.insert(owner, sid.into());
                } else if e.kind() == EventKind::AttemptStarted {
                    self.current.remove(&owner);
                }
                None
            }
            EventKind::SessionUsage => {
                let currency = |cost: &Value| {
                    let name = cost["currency"].as_str().unwrap_or("");
                    if name.eq_ignore_ascii_case("USD") { "USD".to_string() } else { name.to_string() }
                };
                // One turn's own cost is an increment already.
                if let Some(amount) = d["turnCost"]["amount"].as_f64() {
                    return Some((currency(&d["turnCost"]), amount));
                }
                let amount = d["cost"]["amount"].as_f64()?;
                let currency = currency(&d["cost"]);
                let session = match self.sid(e, actor) {
                    Some(id) => CostSession::Native(id.into()),
                    None => CostSession::Attempt(e.subtask.clone(), e.attempt),
                };
                let previous = self.previous.entry((actor.into(), session, currency.clone())).or_default();
                Some((currency, rise(previous, amount)))
            }
            _ => None,
        }
    }

    /// Whether the session of `e`, a prompt response, has its tokens in the agent's records.
    fn recorded(&self, e: &Event, actor: &str) -> bool {
        self.sid(e, actor).is_some_and(|sid| self.recorded.contains(&(actor.to_owned(), sid.to_owned())))
    }

    /// A records reading's increments by model, each a row of a usage breakdown (`model` names a row the records
    /// left without one), and whether the reading ends a turn.
    fn records(&mut self, e: &Event, actor: &str, data: &Value, model: &str) -> (Vec<Spend>, bool) {
        let Some(sid) = data["session"].as_str() else { return (vec![], false) };
        let native = (actor.to_owned(), sid.to_owned());
        let seen = self.turn_models.entry(native).or_default();
        let opened = seen.is_empty();
        let mut spend: Vec<Spend> = vec![];
        for (named, reading) in Tokens::of_turn(data) {
            let recorded = named.clone().unwrap_or_default();
            let previous = self.tokens.entry((actor.to_owned(), sid.to_owned(), recorded)).or_default();
            let tokens = reading.rise(previous);
            if tokens.total.unwrap_or(0) == 0 {
                continue;
            }
            let model = named.unwrap_or_else(|| model.to_owned());
            let first = opened && spend.is_empty();
            spend.push(Spend { ts: e.ts, model_first: seen.insert(model.clone()), model, tokens, first });
        }
        let ended = data["turnEnded"] == true;
        if ended {
            seen.clear();
        }
        (spend, ended)
    }
}

/// What one turn spent on one model. A turn the agent reported by model has a row per model.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Spend {
    pub ts: i64,
    pub model: String,
    pub tokens: Tokens,
    /// The first row of its turn, so a usage breakdown counts turns once.
    pub first: bool,
    /// The first row of its model in its turn, so a model line counts each turn once.
    pub model_first: bool,
}

/// What a model is called for the reader; `model` is empty for a turn the agent did not report by model and
/// whose session named none.
pub fn model_name(model: &str, l: Lang) -> &str {
    if model.is_empty() { l.pick("未知模型", "Unknown model") } else { model }
}

/// Tokens and turns on one model, in a usage breakdown.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelLine {
    pub model: String,
    pub tokens: Tokens,
    pub turns: usize,
    /// USD at the model's list price (`prices::Table::price`); `None` when not priced.
    pub estimate: Option<f64>,
}

/// Who used tokens in a usage breakdown: a member, in a subtask's usage, or an Agent, in a
/// period's usage. Its models are sorted by tokens, most first.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageGroup {
    pub id: String,
    pub name: String,
    pub tokens: Tokens,
    pub turns: usize,
    pub cost: Cost,
    pub models: Vec<ModelLine>,
    /// The priced models' estimates added up; `None` when none of them has a price.
    pub estimate: Option<f64>,
}

impl UsageGroup {
    pub fn new(id: &str, name: &str) -> UsageGroup {
        UsageGroup { id: id.to_string(), name: name.to_string(), ..Default::default() }
    }

    pub fn spend(&mut self, s: &Spend) {
        self.tokens.add(&s.tokens);
        self.turns += usize::from(s.first);
        let line = match self.models.iter().position(|m| m.model == s.model) {
            Some(i) => &mut self.models[i],
            None => {
                self.models.push(ModelLine { model: s.model.clone(), ..Default::default() });
                self.models.last_mut().expect("just pushed")
            }
        };
        line.tokens.add(&s.tokens);
        line.turns += usize::from(s.model_first);
    }

    /// Most tokens first, for the groups of a usage breakdown and the models of a group.
    pub fn sort(groups: &mut [UsageGroup]) {
        for g in groups.iter_mut() {
            g.models.sort_by(|a, b| b.tokens.total.cmp(&a.tokens.total).then_with(|| a.model.cmp(&b.model)));
        }
        groups.sort_by(|a, b| b.tokens.total.cmp(&a.tokens.total).then_with(|| a.name.cmp(&b.name)));
    }
}

/// One ACP session (or one lead session): the unit numbers are counted in.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    /// The session's identity in the log: the actor with its ACP session id, or with its subtask and
    /// attempt when no id is known.
    pub key: String,
    /// The ACP session id, when the log names one.
    #[serde(skip)]
    pub sid: Option<String>,
    pub actor: String,
    pub subtask: Option<String>,
    pub attempt: Option<i64>,
    pub tokens: Tokens,
    /// Turns that reported tokens.
    pub turns: usize,
    pub context: Context,
    pub cost: Vec<CostLine>,
    pub first_ms: i64,
    pub last_ms: i64,
    /// Each turn's tokens by model, for usage breakdowns.
    #[serde(skip)]
    pub spend: Vec<Spend>,
    /// Each cost increment (time, currency, delta), for usage over part of the session.
    #[serde(skip)]
    pub readings: Vec<(i64, String, f64)>,
}

impl Session {
    /// Deltas are attributed to the timestamp and subtask of the reading that earned them.
    pub fn cost_between(&self, from: i64, to: i64) -> Vec<CostLine> {
        let mut amounts = BTreeMap::new();
        for (ts, currency, delta) in &self.readings {
            if (from..to).contains(ts) {
                *amounts.entry(currency.clone()).or_insert(0.0) += delta;
            }
        }
        amounts.into_iter().map(|(currency, amount)| CostLine { currency, amount, sessions: 1 }).collect()
    }
}

/// How an attempt ended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AttemptState {
    /// Started, no end yet.
    #[default]
    Unfinished,
    Succeeded,
    Failed,
    /// An expired attempt's result was ignored; its usage still counts.
    Expired,
    Cancelled,
}

impl AttemptState {
    pub fn label_in(self, lang: Lang) -> &'static str {
        match self {
            AttemptState::Unfinished => lang.pick("未完成", "unfinished"),
            AttemptState::Succeeded => lang.pick("成功", "succeeded"),
            AttemptState::Failed => lang.pick("失败", "failed"),
            AttemptState::Expired => lang.pick("已过期但仍计入", "expired, still counted"),
            AttemptState::Cancelled => lang.pick("已取消", "cancelled"),
        }
    }
}

/// What an attempt's time went to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AttemptKind {
    /// The first attempt at a subtask that does the work.
    #[default]
    Work,
    /// Finding fault with the work (`run::critique`).
    Critique,
    /// The work again: a retry after a failure, or the lead sending it back.
    Rework,
}

/// Where the collaborators' time went, from their attempts. Each sum is wall-clock per attempt,
/// so attempts that ran side by side add up to more than `span_ms`.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimeSplit {
    pub work_ms: i64,
    pub critique_ms: i64,
    pub rework_ms: i64,
    /// From the first attempt's start to the last one's end.
    pub span_ms: i64,
}

/// One attempt's usage and outcome.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Attempt {
    pub subtask: String,
    pub n: i64,
    pub kind: AttemptKind,
    pub actor: String,
    pub state: AttemptState,
    /// Why it ended, in one line (a failure, the result check, a cancel).
    pub note: Option<String>,
    pub started_ms: i64,
    pub ended_ms: Option<i64>,
    pub duration_ms: Option<i64>,
    pub tokens: Tokens,
    pub turns: usize,
    pub context: Context,
    pub cost: Cost,
    pub sessions: usize,
    pub completeness: Completeness,
}

/// One range: the run, the lead, the collaborators, a subtask, a member or an attempt.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Scope {
    pub id: String,
    pub tokens: Tokens,
    pub turns: usize,
    pub context: Context,
    pub cost: Cost,
    /// Wall-clock span; `None` when the range has no records, not 0.
    pub duration_ms: Option<i64>,
    /// Time spent waiting for an answer or a decision, by whose it was; nobody that was not waited for.
    pub waits: Vec<Waited>,
    pub sessions: usize,
    pub reported_sessions: usize,
    pub missing_sessions: usize,
    pub completeness: Completeness,
}

impl Scope {
    fn new(id: &str) -> Scope {
        Scope { id: id.to_string(), ..Default::default() }
    }

    /// The range over `sessions` (oldest first, so the latest context snapshot wins).
    fn over<'a>(
        id: &str,
        sessions: impl Iterator<Item = &'a Session>,
        duration_ms: Option<i64>,
        waits: Vec<Waited>,
    ) -> Scope {
        let mut s = Scope::new(id);
        for session in sessions {
            s.sessions += 1;
            // A turn still running already shows its tokens when the agent's records do.
            if session.turns > 0 || session.tokens.total.is_some() {
                s.reported_sessions += 1;
            } else {
                s.missing_sessions += 1;
            }
            s.tokens.add(&session.tokens);
            s.turns += session.turns;
            s.context.merge(&session.context);
            s.cost.add(&session.cost);
        }
        s.completeness = Completeness::of(s.reported_sessions, s.missing_sessions);
        s.duration_ms = duration_ms;
        s.waits = waits;
        s
    }
}

/// Who has a request that holds a session up.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Holder {
    Person,
    /// The run's own lead.
    Lead,
    /// Whoever dispatched the record: a chat's digital employee, or a Loop, by name.
    Dispatcher(String),
}

impl Holder {
    /// Whose a request is that went to `first`, before it comes to the person.
    fn of(first: Option<FirstAsked>) -> Holder {
        match first {
            None => Holder::Person,
            Some(first) if first.chat.is_none() => Holder::Lead,
            Some(first) => Holder::Dispatcher(first.dispatcher().into()),
        }
    }
}

/// How long `by` was waited for.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Waited {
    pub by: Holder,
    pub ms: i64,
}

/// A wait for `by`, with the subtask and member it held up.
#[derive(Clone)]
struct Wait {
    by: Holder,
    since: i64,
    until: i64,
    subtask: Option<String>,
    actor: String,
}

/// A request nobody answered yet: who has it, and since when.
#[derive(Clone)]
struct OpenWait {
    by: Holder,
    since: i64,
    subtask: Option<String>,
    actor: String,
}

impl OpenWait {
    fn until(self, ts: i64) -> Wait {
        Wait { by: self.by, since: self.since, until: ts, subtask: self.subtask, actor: self.actor }
    }
}

/// A run's whole ledger. Every number comes from the same events.
#[derive(Clone, Debug, Serialize)]
pub struct Ledger {
    pub run: Scope,
    pub lead: Scope,
    pub collaborators: Scope,
    pub subtasks: Vec<Scope>,
    pub members: Vec<Scope>,
    pub attempts: Vec<Attempt>,
    /// The collaborators' time by what it went to.
    pub time: TimeSplit,
    pub sessions: Vec<Session>,
    /// Read-only reminders; the app words them in its own language.
    pub reminders: Vec<Reminder>,
}

impl Ledger {
    /// The ledger's sessions with ACP session id `sid`, oldest first: one per subtask that ran in it
    /// (a follow-up subtask that continues a session gets its own).
    pub fn sessions_of<'a>(&'a self, sid: &'a str) -> impl DoubleEndedIterator<Item = &'a Session> + 'a {
        self.sessions.iter().filter(move |s| s.sid.as_deref() == Some(sid))
    }

    pub fn subtask(&self, id: &str) -> Option<&Scope> {
        self.subtasks.iter().find(|t| t.id == id)
    }

    /// The context of subtask `id`'s latest session, when that session reported one: an earlier
    /// session's snapshot never stands in for it.
    pub fn latest_context(&self, id: &str) -> Option<&Context> {
        self.sessions.iter().rfind(|s| s.subtask.as_deref() == Some(id)).map(|s| &s.context).filter(|c| c.reports > 0)
    }

    /// A subtask's usage: each member that worked on it, with its tokens by model and its cost, most
    /// tokens first. A member whose sessions reported nothing is listed with no models.
    pub fn subtask_usage(&self, subtask: &str, names: &Names, lang: Lang) -> Vec<UsageGroup> {
        let mut groups: Vec<UsageGroup> = vec![];
        for s in self.sessions.iter().filter(|s| s.subtask.as_deref() == Some(subtask)) {
            let i = match groups.iter().position(|g| g.id == s.actor) {
                Some(i) => i,
                None => {
                    groups.push(UsageGroup::new(&s.actor, &who(&s.actor, names, lang)));
                    groups.len() - 1
                }
            };
            for spend in &s.spend {
                groups[i].spend(spend);
            }
            groups[i].cost.add(&s.cost);
        }
        UsageGroup::sort(&mut groups);
        groups
    }
}

/// The kinds of event a ledger's sessions are made of: where each session ran, its model, its
/// tokens and its cost readings. The sessions of a log read only for these are those of the whole
/// log, which is all usage over many runs needs (`period_usage::of`); a run's attempts, subtasks and
/// waits need the rest. A kind `Scan::event` starts to read for a session goes here too.
pub const SESSION_KINDS: [EventKind; 5] = [
    EventKind::AttemptStarted,
    EventKind::MemberStatus,
    EventKind::SessionUsage,
    EventKind::SessionControls,
    EventKind::SessionControl,
];

/// The ledger of a slice of the event log. The same events always give the same numbers.
// @project-doc docs/interfaces/20261213-usage.md#usage_accounting
pub fn ledger(events: &[Event]) -> Ledger {
    Running::of(events).scan.finish()
}

/// The native session (actor, session id) whose own records `e` reads, if it is such a reading.
fn recorded_session(e: &Event) -> Option<(String, String)> {
    if e.kind() != EventKind::SessionUsage {
        return None;
    }
    let d = e.data.as_ref().filter(|d| d["source"] == RECORDS_SOURCE)?;
    Some((session_actor(e).to_owned(), d["session"].as_str()?.to_owned()))
}

/// A run's ledger kept up to date as its events come (one per run in the view cache), so a read
/// of the usage does not go over the whole log again. A session with records counts them alone,
/// its prompt responses before them too: the first record of a session the pass did not know
/// leaves it `stale`, to be made again from the whole log (`of`), once per such session.
#[derive(Clone, Default)]
pub struct Running {
    scan: Scan,
    /// The newest event counted.
    seq: i64,
    stale: bool,
}

impl Running {
    /// The ledger of `events`, from the start.
    pub fn of(events: &[Event]) -> Running {
        let mut scan = Scan::default();
        scan.costs.recorded = events.iter().filter_map(recorded_session).collect();
        for e in events {
            scan.event(e);
        }
        Running { scan, seq: events.last().map_or(0, |e| e.seq), stale: false }
    }

    /// Counts `e` when it is newer than what was counted.
    pub fn apply(&mut self, e: &Event) {
        if self.stale || e.seq <= self.seq {
            return;
        }
        if recorded_session(e).is_some_and(|s| !self.scan.costs.recorded.contains(&s)) {
            self.stale = true;
            return;
        }
        self.scan.event(e);
        self.seq = e.seq;
    }

    /// The ledger so far; `None` when it must be made again from the whole log.
    pub fn ledger(&self) -> Option<Ledger> {
        (!self.stale).then(|| self.scan.clone().finish())
    }
}

/// Who owns the session an event speaks about: `attempt.started` is written by Janus for the agent
/// in `to`; every other event's actor owns its session.
fn session_actor(e: &Event) -> &str {
    match e.kind() {
        EventKind::AttemptStarted => e.to.as_deref().unwrap_or(&e.actor),
        _ => &e.actor,
    }
}

/// A session while it is being collected.
#[derive(Clone, Default)]
struct SessionBuild {
    sid: Option<String>,
    actor: String,
    subtask: Option<String>,
    attempt: Option<i64>,
    tokens: Tokens,
    turns: usize,
    context: Context,
    cost: BTreeMap<String, f64>,
    spend: Vec<Spend>,
    readings: Vec<(i64, String, f64)>,
    first_ms: i64,
    last_ms: i64,
}

/// An attempt while it is being collected.
#[derive(Clone)]
struct AttemptBuild {
    subtask: String,
    n: i64,
    actor: String,
    state: AttemptState,
    note: Option<String>,
    started_ms: i64,
    ended_ms: Option<i64>,
    last_ms: i64,
    /// The lead sent the subtask back.
    sent_back: bool,
    /// It went back into a session a restart broke off: the same work as the attempt before it.
    restarted: bool,
}

/// One pass over the events.
#[derive(Clone, Default)]
struct Scan {
    created_ms: Option<i64>,
    last_ms: Option<i64>,
    /// Each actor's current ACP session, for the events that do not name one.
    costs: SessionReadings,
    /// Each actor's current model, from its session's controls.
    current_model: HashMap<String, String>,
    sessions: HashMap<String, SessionBuild>,
    order: Vec<String>,
    attempts: HashMap<(String, i64), AttemptBuild>,
    attempt_order: Vec<(String, i64)>,
    /// The critiques on the board.
    critiques: HashSet<String>,
    subtasks: Vec<String>,
    subtask_span: HashMap<String, (i64, i64)>,
    waits: Vec<Wait>,
    open_waits: HashMap<String, OpenWait>,
    /// Collaborators the orchestration named, including ones that never opened a session.
    collaborators: HashSet<String>,
    run_cancelled: Option<i64>,
    subtask_cancelled: HashMap<String, i64>,
}

impl Scan {
    fn event(&mut self, e: &Event) {
        self.last_ms = Some(self.last_ms.map_or(e.ts, |l| l.max(e.ts)));
        if let Some(subtask) = &e.subtask {
            self.note_subtask(subtask);
            let span = self.subtask_span.entry(subtask.clone()).or_insert((e.ts, e.ts));
            span.0 = span.0.min(e.ts);
            span.1 = span.1.max(e.ts);
        }
        let empty = Value::Null;
        let data = e.data.as_ref().unwrap_or(&empty);
        let cost = self.costs.observe(e);
        match e.kind() {
            EventKind::RunCreated => self.created_ms = Some(e.ts),
            EventKind::AttemptStarted | EventKind::MemberStatus => {
                let actor = session_actor(e).to_string();
                if e.kind() == EventKind::MemberStatus && data["session"].as_str().is_none_or(str::is_empty) {
                    return;
                }
                // An opened session can be one whose usage never arrives: it counts as unreported.
                self.touch(e, &actor);
                if e.kind() == EventKind::AttemptStarted
                    && let (Some(subtask), Some(n)) = (&e.subtask, e.attempt)
                {
                    self.attempt(subtask, n, &actor, e.ts);
                    if let Some(a) = self.attempts.get_mut(&(subtask.clone(), n)) {
                        a.sent_back = data["reopen"]["reason"].as_str().and_then(ReopenReason::parse)
                            == Some(ReopenReason::LeadRetry);
                        a.restarted = data["brokeOff"] == janus_model::run::event_data::BrokeOffKind::Restart.as_str();
                    }
                }
            }
            EventKind::SessionUsage => self.usage(e, data, cost),
            // The model a session runs on: as it opened, and when someone switched it.
            EventKind::SessionControls => {
                if let Some(model) = data["model"]["current"].as_str().filter(|m| !m.is_empty()) {
                    self.current_model.insert(e.actor.clone(), model.to_string());
                }
            }
            EventKind::SessionControl if data["id"] == "model" && data["failed"] != true => {
                if let Some(model) = data["value"].as_str().filter(|m| !m.is_empty()) {
                    self.current_model.insert(e.actor.clone(), model.to_string());
                }
            }
            EventKind::AttemptFailed => {
                self.attempt_ended(e, AttemptState::Failed, data["error"].as_str().map(str::to_owned))
            }
            EventKind::AttemptLateResult => {
                self.attempt_ended(e, AttemptState::Expired, Some("过期尝试的结果被忽略，用量照常计入".into()))
            }
            EventKind::SubtaskSucceeded => self.attempt_ended(e, AttemptState::Succeeded, None),
            EventKind::SubtaskFailed => {
                let note = data["reason"].as_str().and_then(janus_model::run::event_data::FailReason::parse).map(|r| {
                    match r {
                        janus_model::run::event_data::FailReason::NoResult => "没交结果",
                        janus_model::run::event_data::FailReason::Attempts => "用完尝试次数",
                    }
                    .to_string()
                });
                self.attempt_ended(e, AttemptState::Failed, note);
            }
            // The lead cancelled one subtask; Janus writes no attempt event for it (see `finish`).
            EventKind::SubtaskSkippedByDecision => {
                if let Some(subtask) = &e.subtask {
                    let at = self.subtask_cancelled.entry(subtask.clone()).or_insert(e.ts);
                    *at = (*at).min(e.ts);
                }
            }
            EventKind::RunCancelled => self.run_cancelled = Some(self.run_cancelled.map_or(e.ts, |at| at.min(e.ts))),
            EventKind::CritiqueOpened => {
                for id in data["subtasks"].as_array().into_iter().flatten().filter_map(|t| t["id"].as_str()) {
                    self.note_subtask(id);
                    self.critiques.insert(id.to_string());
                }
            }
            EventKind::OrchestrationAccepted => {
                for t in data["subtasks"].as_array().into_iter().flatten() {
                    if let Some(id) = t["id"].as_str() {
                        self.note_subtask(id);
                        if t["critique"].is_object() {
                            self.critiques.insert(id.to_string());
                        }
                    }
                    if let Some(member) = t["member"].as_str() {
                        self.collaborators.insert(member.to_string());
                    }
                }
            }
            // Requests that hold a session until whoever has them answers: a collaborator's question is its lead's.
            EventKind::QuestionAsked | EventKind::ApprovalRequested | EventKind::InputRequested => {
                if let Some(key) = data["key"].as_str().filter(|k| !k.is_empty()) {
                    let asks_lead = e.kind() == EventKind::QuestionAsked;
                    let by = if asks_lead { Holder::Lead } else { Holder::of(FirstAsked::of(data)) };
                    let (subtask, actor) = (e.subtask.clone(), e.actor.clone());
                    self.open_waits.insert(key.to_string(), OpenWait { by, since: e.ts, subtask, actor });
                }
            }
            // It went on to somebody else, or came to the person.
            kind @ (EventKind::QuestionEscalated | EventKind::QuestionReturned) => {
                if let Some(open) = data["key"].as_str().and_then(|k| self.open_waits.get_mut(k)) {
                    let escalated = kind == EventKind::QuestionEscalated;
                    let by = if escalated { Holder::of(FirstAsked::of(data)) } else { Holder::Person };
                    let (subtask, actor) = (open.subtask.clone(), open.actor.clone());
                    let before = std::mem::replace(open, OpenWait { by, since: e.ts, subtask, actor });
                    self.waits.push(before.until(e.ts));
                }
            }
            kind if EventKind::SETTLES_REQUEST.contains(&kind) => {
                if let Some(open) = data["key"].as_str().and_then(|k| self.open_waits.remove(k)) {
                    self.waits.push(open.until(e.ts));
                }
            }
            _ => {}
        }
    }

    fn note_subtask(&mut self, subtask: &str) {
        if !self.subtasks.iter().any(|t| t == subtask) {
            self.subtasks.push(subtask.to_string());
        }
    }

    fn attempt(&mut self, subtask: &str, n: i64, actor: &str, ts: i64) {
        let key = (subtask.to_string(), n);
        let a = self.attempts.entry(key.clone()).or_insert_with(|| {
            self.attempt_order.push(key);
            AttemptBuild {
                subtask: subtask.to_string(),
                n,
                actor: actor.to_string(),
                state: AttemptState::Unfinished,
                note: None,
                started_ms: ts,
                ended_ms: None,
                last_ms: ts,
                sent_back: false,
                restarted: false,
            }
        });
        a.last_ms = a.last_ms.max(ts);
        if actor != Actor::Lead.as_str() {
            self.collaborators.insert(actor.to_string());
        }
    }

    /// An attempt's outcome. Only events with a subtask and an attempt reach one; the lead has none.
    fn attempt_ended(&mut self, e: &Event, state: AttemptState, note: Option<String>) {
        let (Some(subtask), Some(n)) = (&e.subtask, e.attempt) else { return };
        self.attempt(subtask, n, &e.actor, e.ts);
        if let Some(a) = self.attempts.get_mut(&(subtask.clone(), n)) {
            a.state = state;
            a.note = note.or(a.note.take());
            a.ended_ms = Some(a.ended_ms.map_or(e.ts, |t| t.max(e.ts)));
        }
    }

    /// One `session.usage`: a turn's tokens, a records reading, a context snapshot, a cost
    /// reading, or several.
    fn usage(&mut self, e: &Event, data: &Value, cost: Option<(String, f64)>) {
        let actor = session_actor(e).to_string();
        let model = self.current_model.get(&actor).cloned().unwrap_or_default();
        let (spend, turn) = if data["source"] == RECORDS_SOURCE {
            self.costs.records(e, &actor, data, &model)
        } else if self.costs.recorded(e, &actor) {
            (vec![], false)
        } else {
            let spend: Vec<Spend> = Tokens::of_turn(data)
                .into_iter()
                .enumerate()
                .map(|(i, (named, tokens))| Spend {
                    ts: e.ts,
                    model: named.unwrap_or_else(|| model.clone()),
                    tokens,
                    first: i == 0,
                    model_first: true,
                })
                .collect();
            let turn = !spend.is_empty();
            (spend, turn)
        };
        let (used, size) = (data["used"].as_i64(), data["size"].as_i64());
        if spend.is_empty() && !turn && used.is_none() && size.is_none() && cost.is_none() {
            return;
        }
        let key = self.touch(e, &actor);
        let s = self.sessions.get_mut(&key).expect("touched above");
        if turn {
            s.turns += 1;
        }
        for x in spend {
            s.tokens.add(&x.tokens);
            s.spend.push(x);
        }
        if used.is_some() || size.is_some() {
            s.context.snapshot(used, data["peak"].as_i64(), size);
        }
        if let Some((currency, amount)) = cost {
            *s.cost.entry(currency.clone()).or_default() += amount;
            s.readings.push((e.ts, currency, amount));
        }
    }

    /// Note that the actor is in its current session, even if it never reports usage, and return
    /// the session's key. Scoped by subtask as well as session id so a downstream subtask that warms up
    /// from an earlier subtask's ACP session (`continues`) gets its own slice of turns in the ledger,
    /// and each attempt retains its own share.
    fn touch(&mut self, e: &Event, actor: &str) -> String {
        let subtask_part = e.subtask.as_deref().unwrap_or("-");
        let sid = self.costs.sid(e, actor).map(str::to_owned);
        let key = match &sid {
            Some(sid) => format!("{actor}:{subtask_part}/{n}:{sid}", n = e.attempt.unwrap_or_default()),
            None => {
                format!("{actor}:{subtask_part}/{}", e.attempt.map(|n| n.to_string()).unwrap_or_else(|| "-".into()))
            }
        };
        let s = self.sessions.entry(key.clone()).or_insert_with(|| {
            self.order.push(key.clone());
            SessionBuild {
                sid,
                actor: actor.to_string(),
                subtask: e.subtask.clone(),
                attempt: e.attempt,
                first_ms: e.ts,
                last_ms: e.ts,
                ..Default::default()
            }
        });
        s.first_ms = s.first_ms.min(e.ts);
        s.last_ms = s.last_ms.max(e.ts);
        if actor != Actor::Lead.as_str() {
            self.collaborators.insert(actor.to_string());
        }
        key
    }

    fn finish(mut self) -> Ledger {
        let end = self.last_ms.unwrap_or_default();
        // Janus kills the sessions of a cancelled run (or of a subtask the lead cancels) just before
        // it records the cancel, so a failure event can still follow it. An attempt still running
        // when its cancel arrived was cancelled; what it reported stays counted.
        for ((subtask, _), a) in self.attempts.iter_mut() {
            let subtask_at = self.subtask_cancelled.get(subtask).copied();
            let (at, note) = match (self.run_cancelled, subtask_at) {
                (Some(run), Some(subtask)) if subtask <= run => (subtask, "负责人取消了这个子任务"),
                (Some(run), _) => (run, "任务被取消"),
                (None, Some(subtask)) => (subtask, "负责人取消了这个子任务"),
                (None, None) => continue,
            };
            if a.state == AttemptState::Succeeded || a.ended_ms.is_some_and(|end| end < at) {
                continue;
            }
            a.state = AttemptState::Cancelled;
            a.note = Some(note.into());
            a.ended_ms = Some(a.ended_ms.map_or(at, |end| end.max(at)));
        }
        // An attempt with no end of its own (a restart cut it off) ran until the next attempt at
        // its subtask started.
        let mut next_start: HashMap<&str, i64> = HashMap::new();
        for key in self.attempt_order.iter().rev() {
            let Some(a) = self.attempts.get_mut(key) else { continue };
            if a.ended_ms.is_none()
                && let Some(next) = next_start.get(key.0.as_str())
            {
                a.ended_ms = Some(*next);
            }
            next_start.insert(key.0.as_str(), a.started_ms);
        }
        // A request nobody answered yet waits until the last event.
        self.waits.extend(std::mem::take(&mut self.open_waits).into_values().map(|open| open.until(end)));
        // A session may have several requests out at once: the time they share is waited once.
        self.waits.sort_by_key(|w| w.since);
        let mut waits: Vec<Wait> = vec![];
        for w in self.waits {
            let same = |x: &&mut Wait| (&x.by, &x.actor, &x.subtask) == (&w.by, &w.actor, &w.subtask);
            match waits.iter_mut().rev().find(same) {
                Some(x) if w.since <= x.until => x.until = x.until.max(w.until),
                _ => waits.push(w),
            }
        }
        // The person's first, then whoever else had one, the longest first.
        let wait_of = |pred: &dyn Fn(&Wait) -> bool| -> Vec<Waited> {
            let mut by: Vec<Waited> = vec![];
            for w in waits.iter().filter(|w| pred(w)) {
                let ms = w.until.saturating_sub(w.since);
                match by.iter_mut().find(|x| x.by == w.by) {
                    Some(x) => x.ms += ms,
                    None => by.push(Waited { by: w.by.clone(), ms }),
                }
            }
            by.sort_by_key(|w| (w.by != Holder::Person, -w.ms));
            by
        };

        let mut sessions: Vec<Session> = self
            .order
            .iter()
            .filter_map(|key| self.sessions.remove(key).map(|b| (key, b)))
            .map(|(key, b)| Session {
                key: key.clone(),
                sid: b.sid,
                actor: b.actor,
                subtask: b.subtask,
                attempt: b.attempt,
                tokens: b.tokens,
                turns: b.turns,
                context: b.context,
                cost: b.cost.into_iter().map(|(currency, amount)| CostLine { currency, amount, sessions: 1 }).collect(),
                first_ms: b.first_ms,
                last_ms: b.last_ms,
                spend: b.spend,
                readings: b.readings,
            })
            .collect();
        // Oldest first, so a range's latest context snapshot is the one that shows.
        sessions.sort_by_key(|s| s.last_ms);

        let run =
            Scope::over("run", sessions.iter(), self.created_ms.map(|c| end.saturating_sub(c)), wait_of(&|_| true));
        let lead = Scope::over(
            Actor::Lead.as_str(),
            sessions.iter().filter(|s| s.actor == Actor::Lead.as_str()),
            None,
            wait_of(&|w| w.actor == Actor::Lead.as_str()),
        );
        let collaborators = Scope::over(
            "collaborators",
            sessions.iter().filter(|s| s.actor != Actor::Lead.as_str()),
            None,
            wait_of(&|w| w.actor != Actor::Lead.as_str()),
        );
        let subtasks: Vec<Scope> = self
            .subtasks
            .iter()
            .map(|subtask| {
                let span = self.subtask_span.get(subtask).map(|(a, b)| b.saturating_sub(*a));
                Scope::over(
                    subtask,
                    sessions.iter().filter(|s| s.subtask.as_deref() == Some(subtask.as_str())),
                    span,
                    wait_of(&|w| w.subtask.as_deref() == Some(subtask.as_str())),
                )
            })
            .collect();
        let mut actors: Vec<&str> = sessions.iter().map(|s| s.actor.as_str()).collect();
        actors.sort();
        actors.dedup();
        let members: Vec<Scope> = actors
            .iter()
            .map(|actor| {
                Scope::over(actor, sessions.iter().filter(|s| s.actor == *actor), None, wait_of(&|w| w.actor == *actor))
            })
            .collect();
        // What each attempt's time went to, in the order they started: a critique's are all
        // finding fault; the first attempt at a subtask is work, any later one rework, except one that
        // only went on after a restart, which is whatever the attempt before it was.
        let mut kinds: HashMap<(String, i64), AttemptKind> = HashMap::new();
        let mut last: HashMap<&str, AttemptKind> = HashMap::new();
        for key in &self.attempt_order {
            let Some(b) = self.attempts.get(key) else { continue };
            let kind = if self.critiques.contains(&b.subtask) {
                AttemptKind::Critique
            } else if b.restarted {
                last.get(b.subtask.as_str()).copied().unwrap_or_default()
            } else if b.n > 1 || b.sent_back {
                AttemptKind::Rework
            } else {
                AttemptKind::Work
            };
            last.insert(&b.subtask, kind);
            kinds.insert(key.clone(), kind);
        }
        let attempts: Vec<Attempt> = self
            .attempt_order
            .iter()
            .filter_map(|key| self.attempts.get(key))
            .map(|b| {
                let scope = Scope::over(
                    "",
                    sessions
                        .iter()
                        .filter(|s| s.subtask.as_deref() == Some(b.subtask.as_str()) && s.attempt == Some(b.n)),
                    None,
                    vec![],
                );
                Attempt {
                    subtask: b.subtask.clone(),
                    n: b.n,
                    kind: kinds.get(&(b.subtask.clone(), b.n)).copied().unwrap_or_default(),
                    actor: b.actor.clone(),
                    state: b.state,
                    note: b.note.clone(),
                    started_ms: b.started_ms,
                    ended_ms: b.ended_ms,
                    duration_ms: b
                        .ended_ms
                        .unwrap_or(b.last_ms)
                        .checked_sub(b.started_ms)
                        .filter(|ms| b.ended_ms.is_some() || *ms > 0),
                    tokens: scope.tokens,
                    turns: scope.turns,
                    context: scope.context,
                    cost: scope.cost,
                    sessions: scope.sessions,
                    completeness: scope.completeness,
                }
            })
            .collect();

        let time = time_split(&attempts);
        let mut ledger =
            Ledger { run, lead, collaborators, subtasks, members, attempts, time, sessions, reminders: vec![] };
        ledger.reminders = reminders(&ledger, self.collaborators.len());
        ledger
    }
}

/// The collaborators' time by what each attempt went to, and the span they covered.
fn time_split(attempts: &[Attempt]) -> TimeSplit {
    let mut t = TimeSplit::default();
    for a in attempts {
        let ms = a.duration_ms.unwrap_or_default();
        match a.kind {
            AttemptKind::Work => t.work_ms += ms,
            AttemptKind::Critique => t.critique_ms += ms,
            AttemptKind::Rework => t.rework_ms += ms,
        }
    }
    let start = attempts.iter().map(|a| a.started_ms).min();
    let end = attempts.iter().map(|a| a.started_ms + a.duration_ms.unwrap_or_default()).max();
    if let (Some(start), Some(end)) = (start, end) {
        t.span_ms = end - start;
    }
    t
}

/// A read-only reminder about a run's usage, with the numbers behind it. Nothing changes because
/// of one: not the run, its attempts or the inbox.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Reminder {
    /// The run reported `total` tokens, past the default `threshold`.
    Tokens { total: i64, threshold: i64 },
    /// One subtask used `share` of the run's `total`.
    OneSubtask { subtask: String, total: i64, share: f64 },
    /// `collaborators` worked `minutes` without a subtask succeeding.
    IdleTeam { collaborators: usize, minutes: i64 },
    /// Tokens were reported, cost by no session.
    CostUnknown,
}

/// The read-only reminders, with the default thresholds above.
fn reminders(ledger: &Ledger, declared_collaborators: usize) -> Vec<Reminder> {
    let mut out = vec![];
    let total = ledger.run.tokens.total;
    if let Some(n) = total.filter(|n| *n >= TOKEN_REMINDER) {
        out.push(Reminder::Tokens { total: n, threshold: TOKEN_REMINDER });
    }
    if let Some(n) = total.filter(|n| *n >= SUBTASK_SHARE_FLOOR)
        && let Some((subtask, used)) =
            ledger.subtasks.iter().filter_map(|t| t.tokens.total.map(|v| (t, v))).max_by_key(|(_, v)| *v)
        && used as f64 >= n as f64 * SUBTASK_SHARE
    {
        out.push(Reminder::OneSubtask { subtask: subtask.id.clone(), total: n, share: used as f64 / n as f64 });
    }
    let collaborators =
        declared_collaborators.max(ledger.members.iter().filter(|m| m.id != Actor::Lead.as_str()).count());
    if collaborators >= MANY_COLLABORATORS
        && !ledger.attempts.iter().any(|a| a.state == AttemptState::Succeeded)
        && ledger.run.duration_ms.is_some_and(|ms| ms >= IDLE_WITHOUT_SUCCESS)
    {
        out.push(Reminder::IdleTeam { collaborators, minutes: IDLE_WITHOUT_SUCCESS / 60_000 });
    }
    if total.is_some_and(|n| n >= COST_BLIND_TOKENS) && !ledger.run.cost.reported() {
        out.push(Reminder::CostUnknown);
    }
    out
}

pub mod period_usage;
pub mod prices;
pub(crate) mod store;
#[cfg(test)]
mod tests;
pub mod view;
pub mod words;
