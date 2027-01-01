//! The agents an agent hands work to by itself (subagents; `janus_agents::kinds::subagents` has how each
//! kind tells of them). They belong to the session that started them: no members of the team, no session
//! of Janus's own. On record are two events each, that it was handed the work (`subagent.spawned`) and how
//! it ended (`subagent.ended`), however much it did; what it does in between is kept in memory
//! (`transcript`) while the service runs, and read back from the agent after that (`replay`).

mod replay;
mod transcript;

pub use replay::{OnRecord, end_of, handed_by};
pub use transcript::{Doing, Transcript};

use crate::acp::client::{AcpConn, Exchange};
use crate::{Ctx, Holder, Sessions};
use janus_agents::kinds::AgentKind;
use janus_agents::kinds::subagents::{Began, Ended, News};
use janus_base::paths::Written;
use janus_base::text::clip;
use janus_base::util::now_ms;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::{Event, ev};
use janus_model::session::Live;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

/// How often at most the line of one tells the app that it moved, however fast it works.
const TELL_EVERY: Duration = Duration::from_millis(500);

/// How many subagents' transcripts stay in memory once they ended, over all records: the newest. One let
/// go is read back from its agent when it is opened.
const KEPT: usize = 64;

/// How much of its task and its answer goes on record.
const ON_RECORD: usize = 4_000;

/// The subagents of every record, while the service runs. Part of `Sessions`.
#[derive(Default)]
pub struct Subagents {
    of: Mutex<HashMap<String, Vec<Arc<Mutex<Child>>>>>,
    /// Held while one is read back from its agent: a process each, one at a time.
    replaying: tokio::sync::Mutex<()>,
}

/// One subagent.
struct Child {
    id: String,
    parent: Option<String>,
    name: String,
    /// The process it runs in: once that is gone, so is it.
    conn: Weak<AcpConn>,
    /// Where it works and what its session calls Janus's server.
    cwd: PathBuf,
    own_server: String,
    began: i64,
    /// When it began or was last read back: past `KEPT`, the ones with the oldest go.
    used: i64,
    ended: Option<Ended>,
    /// How many of its requests wait for an answer.
    asks: usize,
    transcript: Transcript,
    /// Its own calls that hand work on or wait for it: the line of the one it handed it to says that.
    handing: InTurn,
    /// Counts what it did: a page that shows it reads it again once this moved.
    moved: u64,
    /// When the app was told last, and whether it is about to be.
    told: i64,
    telling: bool,
    /// Whose session it is of, for the frames it sends, and the newest event of the record.
    frame: Value,
}

impl Child {
    fn running(&self) -> bool {
        self.ended.is_none() && self.conn.upgrade().is_some_and(|c| !c.gone())
    }

    fn now(&self) -> Now {
        Now { doing: self.transcript.doing().clone(), asks: self.asks > 0, moved: self.moved }
    }
}

/// What a subagent at work is doing now.
#[derive(Clone, Debug, PartialEq)]
pub struct Now {
    pub doing: Doing,
    /// It waits for someone to answer its request.
    pub asks: bool,
    pub moved: u64,
}

/// All one did, as a conversation's events.
pub struct Whole {
    pub events: Vec<Event>,
    /// How many before them are no longer kept.
    pub cut: usize,
    /// It is still at it.
    pub running: bool,
}

/// What a turn knows of its session's subagents.
#[derive(Default)]
pub struct InTurn {
    /// The calls that only hand work to one or wait for it, as they stand: none shows, unless it failed.
    calls: HashMap<String, Value>,
    /// How many are at work.
    pub out: usize,
}

/// Whose a message of the agent is (`InTurn::hear`).
pub enum Heard {
    /// The session's own.
    Own,
    /// A subagent's.
    Of(News),
    /// Nothing to show: a call a subagent's line stands for.
    Nothing,
    /// A call that was to hand work to one and failed, whole: the session's own after all.
    Failed(Value),
}

/// What an update of a session is as far as its calls go (`InTurn::hear_call`).
enum Call {
    /// A call of the session's, or none.
    Own,
    /// A call a subagent's line stands for.
    StoodFor,
    /// One that was to hand work on and failed, whole.
    Failed(Value),
}

impl InTurn {
    /// Whose message `method` with `params` of session `root` is.
    pub fn hear(&mut self, kind: AgentKind, root: &str, method: &str, params: &Value) -> Heard {
        let Some(how) = kind.profile().subagents else { return Heard::Own };
        let news = (how.read)(root, method, params);
        if method != "session/update" || matches!(news, Some(News::Did { .. })) {
            return news.map_or(Heard::Own, Heard::Of);
        }
        match self.hear_call(kind, &params["update"]) {
            Call::Own => news.map_or(Heard::Own, Heard::Of),
            Call::StoodFor => news.map_or(Heard::Nothing, Heard::Of),
            Call::Failed(whole) => Heard::Failed(json!({ "sessionId": root, "update": whole })),
        }
    }

    /// Whether update `u` is of a call that only hands work to a subagent or waits for one.
    fn hear_call(&mut self, kind: AgentKind, u: &Value) -> Call {
        let Some(how) = kind.profile().subagents else { return Call::Own };
        if !matches!(u["sessionUpdate"].as_str(), Some("tool_call" | "tool_call_update")) {
            return Call::Own;
        }
        let id = u["toolCallId"].as_str().unwrap_or_default();
        if !self.calls.contains_key(id) {
            if !(how.stands_for)(u) {
                return Call::Own;
            }
            self.calls.insert(id.to_string(), json!({}));
        }
        let Some(so_far) = self.calls.get_mut(id) else { return Call::Own };
        crate::acp::updates::merge_call(so_far, u);
        match crate::calls::ended(so_far) {
            Some(janus_model::tools::CallEnd::Failed) => {
                let mut whole = self.calls.remove(id).unwrap_or_default();
                whole["sessionUpdate"] = json!("tool_call");
                whole["toolCallId"] = json!(id);
                Call::Failed(whole)
            }
            _ => Call::StoodFor,
        }
    }
}

impl Subagents {
    fn find(&self, record: &str, id: &str) -> Option<Arc<Mutex<Child>>> {
        self.of.lock().unwrap().get(record)?.iter().rev().find(|c| c.lock().unwrap().id == id).cloned()
    }

    fn all(&self, record: &str) -> Vec<Arc<Mutex<Child>>> {
        self.of.lock().unwrap().get(record).cloned().unwrap_or_default()
    }

    /// The ones of `record` at work, by id.
    pub fn at_work(&self, record: &str) -> HashMap<String, Now> {
        let all = self.all(record);
        let children = all.iter().map(|c| c.lock().unwrap());
        children.filter(|c| c.running()).map(|c| (c.id.clone(), c.now())).collect()
    }

    /// Whether any of `record` is at work.
    pub fn any_at_work(&self, record: &str) -> bool {
        self.all(record).iter().any(|c| c.lock().unwrap().running())
    }

    /// All subagent `id` of `record` did, while it is in memory.
    pub fn kept(&self, record: &str, id: &str) -> Option<Whole> {
        let c = self.find(record, id)?;
        let c = c.lock().unwrap();
        let (events, cut) = c.transcript.read();
        Some(Whole { events, cut, running: c.running() })
    }

    /// Drop what is kept of `record`'s (it is deleted).
    pub fn forget(&self, record: &str) {
        self.of.lock().unwrap().remove(record);
    }

    fn add(&self, record: &str, child: Child) -> Arc<Mutex<Child>> {
        let child = Arc::new(Mutex::new(child));
        let mut of = self.of.lock().unwrap();
        of.entry(record.to_string()).or_default().push(child.clone());
        let over = |c: &Arc<Mutex<Child>>| {
            let c = c.lock().unwrap();
            (!c.running()).then_some(c.used)
        };
        let mut ended: Vec<i64> = of.values().flatten().filter_map(over).collect();
        if ended.len() > KEPT {
            ended.sort_unstable();
            let oldest = ended[ended.len() - KEPT];
            of.retain(|_, all| {
                all.retain(|c| over(c).is_none_or(|used| used >= oldest));
                !all.is_empty()
            });
        }
        child
    }
}

/// A request of a subagent that waits for an answer, until dropped.
pub struct Asks {
    child: Option<Arc<Mutex<Child>>>,
    live: tokio::sync::broadcast::Sender<Live>,
    record: String,
}

impl Drop for Asks {
    fn drop(&mut self) {
        if let Some(c) = &self.child {
            c.lock().unwrap().asks -= 1;
            tell(c, &self.live, &self.record);
        }
    }
}

/// Have the app told that `child` moved: now, or once `TELL_EVERY` went by since it was told last.
fn tell(child: &Arc<Mutex<Child>>, live: &tokio::sync::broadcast::Sender<Live>, record: &str) {
    let wait = {
        let mut c = child.lock().unwrap();
        c.moved += 1;
        if c.telling || live.receiver_count() == 0 {
            return;
        }
        c.telling = true;
        (c.told + TELL_EVERY.as_millis() as i64 - now_ms()).max(0) as u64
    };
    let (child, live, run) = (child.clone(), live.clone(), record.to_string());
    let send = move || {
        let mut c = child.lock().unwrap();
        c.telling = false;
        c.told = now_ms();
        let mut data = c.frame.clone();
        data["kind"] = json!("subagent");
        data["id"] = json!(c.id);
        data["moved"] = json!(c.moved);
        data["over"] = json!(!c.running());
        data["asks"] = json!(c.asks > 0);
        data["doing"] = said(c.transcript.doing());
        let _ = live.send(Live { run, data });
    };
    if wait == 0 {
        return send();
    }
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(wait)).await;
        send();
    });
}

/// `doing` as a live frame carries it (`Doing::of`).
fn said(doing: &Doing) -> Value {
    match doing {
        Doing::Starting => json!({ "at": "starting" }),
        Doing::Thinking => json!({ "at": "thinking" }),
        Doing::Writing => json!({ "at": "writing" }),
        Doing::Call { tool, title, input, over } => {
            json!({ "at": "call", "tool": tool, "title": clip(title, 80), "input": clip(input, 200), "over": over })
        }
    }
}

impl Doing {
    /// What a live frame says one is doing.
    pub fn of(frame: &Value) -> Doing {
        let d = &frame["doing"];
        let text = |k: &str| d[k].as_str().unwrap_or_default().to_string();
        match d["at"].as_str() {
            Some("thinking") => Doing::Thinking,
            Some("writing") => Doing::Writing,
            Some("call") => {
                Doing::Call { tool: text("tool"), title: text("title"), input: text("input"), over: d["over"] == true }
            }
            _ => Doing::Starting,
        }
    }
}

impl Sessions {
    /// What session `root` of `ctx` says of a subagent: on record as it begins and as it ends, and into its
    /// transcript meanwhile. How many of the session's are at work after that.
    pub(crate) fn subagent_news<H: Holder + ?Sized>(
        &self,
        h: &H,
        ctx: &Ctx<'_>,
        conn: &Arc<AcpConn>,
        root: &str,
        news: News,
    ) -> usize {
        let record = &h.hub().id;
        let now = now_ms();
        // At work in one of its own is at work.
        h.hub().with_watch(&ctx.session(), ctx.attempt.unwrap_or(0), |w| w.last_ms = now);
        match news {
            News::Began(b) => self.subagent_began(h, ctx, conn, root, b, now),
            News::Did { id, update } => {
                // Also what a command it left in the background writes.
                self.of_background_call(h, ctx, &update, None);
                if let Some(child) = self.subagents.find(record, &id) {
                    {
                        let mut guard = child.lock().unwrap();
                        let c = &mut *guard;
                        match c.handing.hear_call(conn.kind, &update) {
                            Call::Own => c.transcript.take(&update, now, &c.cwd, &c.own_server),
                            Call::Failed(whole) => c.transcript.take(&whole, now, &c.cwd, &c.own_server),
                            Call::StoodFor => {}
                        }
                        c.frame["seq"] = json!(h.hub().log.last_seq());
                    }
                    tell(&child, &self.k.live, record);
                    // The one it works for shows what it does.
                    let parent = child.lock().unwrap().parent.clone();
                    if let Some(parent) = parent.and_then(|id| self.subagents.find(record, &id)) {
                        tell(&parent, &self.k.live, record);
                    }
                }
            }
            News::Ended { id, how, said } => {
                if let Some(child) = self.subagents.find(record, &id) {
                    self.subagent_ended(h, ctx, &child, how, said, now);
                }
            }
            News::Nothing => {}
        }
        self.subagents_out(record, conn)
    }

    /// As `subagent_news`, for what arrives while the main session is between turns: whether the message was
    /// of one, or a call its line stands for.
    pub fn subagent_between_turns<H: Holder + ?Sized>(
        &self,
        h: &H,
        ctx: &Ctx<'_>,
        conn: &Arc<AcpConn>,
        method: &str,
        params: &Value,
    ) -> bool {
        let Some(root) = h.hub().st.lock().unwrap().main.sid().map(str::to_owned) else { return false };
        match InTurn::default().hear(conn.kind, &root, method, params) {
            Heard::Of(news) => {
                self.subagent_news(h, ctx, conn, &root, news);
                true
            }
            Heard::Nothing | Heard::Own | Heard::Failed(_) => false,
        }
    }

    /// Stop those the agent on `conn` has at work, where they do not stop with its turn. It says itself that they
    /// ended.
    pub(crate) async fn stop_subagents<H: Holder + ?Sized>(&self, h: &H, conn: &AcpConn) {
        let Some(method) = conn.kind.profile().subagents.and_then(|s| s.stop) else { return };
        let at_work = |c: &Arc<Mutex<Child>>| {
            let c = c.lock().unwrap();
            let here = c.conn.upgrade().is_some_and(|of| std::ptr::eq(&*of, conn));
            (here && c.running()).then(|| c.id.clone())
        };
        let ids: Vec<String> = self.subagents.all(&h.hub().id).iter().filter_map(at_work).collect();
        for id in ids {
            let params = json!({ "sessionId": id });
            if let Exchange::Failed(err) | Exchange::Unknown(err) =
                conn.exchange(method, params, Some(self.cfg.steer_timeout)).await
            {
                janus_base::config::log(format!("stopping subagent {id}: {err:#}"));
            }
        }
    }

    fn subagents_out(&self, record: &str, conn: &Arc<AcpConn>) -> usize {
        let of = Arc::downgrade(conn);
        let mine = |c: &Arc<Mutex<Child>>| {
            let c = c.lock().unwrap();
            c.conn.ptr_eq(&of) && c.running()
        };
        self.subagents.all(record).iter().filter(|c| mine(c)).count()
    }

    fn subagent_began<H: Holder + ?Sized>(
        &self,
        h: &H,
        ctx: &Ctx<'_>,
        conn: &Arc<AcpConn>,
        root: &str,
        b: Began,
        now: i64,
    ) {
        let hub = h.hub();
        let known = self.subagents.find(&hub.id, &b.id);
        if let Some(child) = &known {
            let mut c = child.lock().unwrap();
            if c.running() {
                return;
            }
            // It was sent more work.
            c.conn = Arc::downgrade(conn);
            (c.ended, c.began, c.used) = (None, now, now);
        }
        let opens = conn.kind.profile().subagents.is_some_and(|s| s.replay.is_some());
        let name = clip(b.name.trim(), 200);
        let said = match (name.is_empty(), b.prompt.trim().lines().next()) {
            (true, Some(first)) => clip(first, 80),
            _ => clip(&name, 80),
        };
        let data = json!({
            "id": b.id, "parent": b.parent, "name": if name.is_empty() { &said } else { &name },
            "prompt": clip(&b.prompt, ON_RECORD), "session": root, "cwd": hub.workdir.written(),
            "opens": opens, "untold": b.untold,
        });
        let e = ev(EventKind::SubagentSpawned, Actor::of(ctx.member), format!("派出子 Agent：{said}"))
            .data(data)
            .scope(ctx.subtask, ctx.attempt);
        self.under_parent(&hub.id, b.parent.as_deref(), &e, now);
        self.emit(h, e);
        // Nothing more comes of one its agent says nothing of.
        if b.untold || known.is_some() {
            return;
        }
        let own_server = hub.member(ctx.member).map_or_else(|| "janus".into(), |m| m.kind.own_server(&hub.id));
        let child = Child {
            id: b.id,
            parent: b.parent,
            name: said,
            conn: Arc::downgrade(conn),
            cwd: hub.workdir.clone(),
            own_server,
            began: now,
            used: now,
            ended: None,
            asks: 0,
            transcript: Transcript::new(&b.prompt, now),
            handing: InTurn::default(),
            moved: 0,
            told: 0,
            telling: false,
            frame: json!({ "actor": ctx.member, "subtask": ctx.subtask, "attempt": ctx.attempt, "seq": hub.log.last_seq() }),
        };
        self.subagents.add(&hub.id, child);
    }

    fn subagent_ended<H: Holder + ?Sized>(
        &self,
        h: &H,
        ctx: &Ctx<'_>,
        child: &Arc<Mutex<Child>>,
        how: Ended,
        said: String,
        now: i64,
    ) {
        let (data, name, parent) = {
            let mut guard = child.lock().unwrap();
            let c = &mut *guard;
            if c.ended.is_some() {
                return;
            }
            c.ended = Some(how);
            c.transcript.over(now, &c.cwd, &c.own_server);
            let said = if said.trim().is_empty() { c.transcript.answer() } else { said };
            let data = json!({
                "id": c.id, "parent": c.parent, "name": c.name, "state": how, "ms": now - c.began, "calls": c.transcript.calls,
                "said": clip(said.trim(), ON_RECORD),
            });
            (data, c.name.clone(), c.parent.clone())
        };
        let text = match how {
            Ended::Completed => "做完了",
            Ended::Failed => "失败了",
            Ended::Cancelled => "被停止了",
            Ended::Disconnected => "断开了",
        };
        let e = ev(EventKind::SubagentEnded, Actor::of(ctx.member), format!("子 Agent「{name}」{text}"))
            .data(data)
            .scope(ctx.subtask, ctx.attempt);
        self.under_parent(&h.hub().id, parent.as_deref(), &e, now);
        self.emit(h, e);
        tell(child, &self.k.live, &h.hub().id);
    }

    /// What one of `record`'s handed on shows among what it did itself.
    fn under_parent(&self, record: &str, parent: Option<&str>, e: &janus_model::record::log::Ev, now: i64) {
        let Some(parent) = parent.and_then(|id| self.subagents.find(record, id)) else { return };
        let data = e.data.clone();
        let e = Event {
            ts: now,
            ..ev(e.kind, Actor::Lead, e.text.clone()).into_event("", janus_model::record::LogOwner::Solo)
        };
        parent.lock().unwrap().transcript.hand_on(Event { data, ..e });
        tell(&parent, &self.k.live, record);
    }

    /// Whose request `params` of session `root` is, when it is a subagent's: for its card (`data.subagent`),
    /// and the subagent waiting on it until the returned guard is dropped.
    pub(crate) fn subagent_asks<H: Holder + ?Sized>(
        &self,
        h: &H,
        conn: &AcpConn,
        root: &str,
        params: &Value,
    ) -> Option<(Value, Asks)> {
        let id = (conn.kind.profile().subagents?.asking)(root, params)?;
        let record = h.hub().id.clone();
        let child = self.subagents.find(&record, &id);
        let name = child.as_ref().map(|c| {
            let mut c = c.lock().unwrap();
            c.asks += 1;
            c.name.clone()
        });
        if let Some(c) = &child {
            tell(c, &self.k.live, &record);
        }
        Some((json!({ "id": id, "name": name.unwrap_or_default() }), Asks { child, live: self.k.live.clone(), record }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A call that only hands work on or waits for it shows nowhere, the session's and a subagent's own alike, until it
    /// fails: then it is there whole.
    #[test]
    fn a_call_that_hands_work_on_is_the_line_of_who_got_it() {
        let call = |id: &str, name: &str, status: &str| json!({ "sessionUpdate": "tool_call", "toolCallId": id, "name": name, "title": name, "status": status });
        let back =
            |id: &str, status: &str| json!({ "sessionUpdate": "tool_call_update", "toolCallId": id, "status": status });
        let mut t = InTurn::default();
        let mut hear = |u: &Value| t.hear_call(AgentKind::Opencode, u);
        assert!(matches!(hear(&call("a", "shell", "in_progress")), Call::Own));
        assert!(matches!(hear(&call("b", "subagent", "in_progress")), Call::StoodFor));
        assert!(matches!(hear(&back("b", "completed")), Call::StoodFor));
        assert!(matches!(hear(&call("c", "subagent", "in_progress")), Call::StoodFor));
        let Call::Failed(whole) = hear(&back("c", "failed")) else { panic!("it is not told") };
        assert_eq!((&whole["sessionUpdate"], &whole["title"]), (&json!("tool_call"), &json!("subagent")));
        let wait = json!({ "sessionUpdate": "tool_call", "toolCallId": "w", "title": "wait", "rawInput": { "receiverThreadIds": [] } });
        assert!(matches!(InTurn::default().hear_call(AgentKind::Codex, &wait), Call::StoodFor));
        assert!(matches!(InTurn::default().hear_call(AgentKind::Pi, &wait), Call::Own));
    }
}
