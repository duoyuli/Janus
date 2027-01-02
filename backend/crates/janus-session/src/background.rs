//! What an agent of a chat left running in the background, and the turns it begins by itself: followed
//! from what it says (`janus_agents::kinds::background`) in a turn and between turns, shown while it runs,
//! recorded when it begins and once it is over. Only a session that may (`Conversant::keeps_background`)
//! has any.

use crate::Sessions;
use crate::acp::client::{AcpConn, AgentSpec, Exchange, Incoming};
use crate::acp::updates::Turn;
use crate::calls::FULL;
use crate::turn::summarize_input;
use crate::{Ctx, Holder};
use anyhow::Result;
use janus_agents::kinds::background::{HowEnded, News, OwnTurn, Started};
use janus_base::terminal;
use janus_base::text::{clip, tail};
use janus_base::util::now_ms;
use janus_base::{tr, zh};
use janus_kernel::records::RecordsDb;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::{Ev, Event, ev};
use janus_model::tools::CallEnd;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom};
use std::time::Duration;
use tokio::time::Instant;

/// How often the files the commands write to are looked at, and what they wrote goes out.
const LOOK_EVERY: Duration = Duration::from_secs(1);
/// How much of a command's output is kept, in bytes: enough for the `FULL` characters of its record.
const KEPT: usize = 4 * FULL;
/// What a frame carries of a command's output: its last lines, as its own terminal ends.
const TAIL_LINES: usize = 16;
const TAIL_CHARS: usize = 4000;
/// An agent that does not say when a turn of its own is over (`OwnTurn::Quiet`) is done once it said
/// something and then nothing for this long, or once it did something and then nothing for the longer one:
/// its model may be at it.
const SAID_QUIET: Duration = Duration::from_secs(5);
const WORK_QUIET: Duration = Duration::from_secs(30);
/// How many calls of commands that are over are remembered: what comes late of them is no call of a turn's.
const REMEMBERED: usize = 32;

/// Let the agent `spec` starts run commands in the background: it is told that Janus follows them.
pub(crate) fn allow(spec: &mut AgentSpec) {
    let Some(how) = &spec.kind.profile().background else { return };
    spec.background = true;
    // The last one is Janus's own; one the person set on the agent stays.
    if let Some(at) = how.off.and_then(|off| spec.env.iter().rposition(|(k, _)| k == off)) {
        spec.env.remove(at);
    }
}

/// What the main session's agent has in the background.
// @project-doc docs/interfaces/20261031-acp_integration.md#background
#[derive(Default)]
pub struct Background {
    tasks: Vec<Task>,
    /// The calls of the last ones that are over.
    over: Vec<String>,
    /// The turn the agent is in by itself, by the agent's name for it, and the last one that is over.
    own_turn: Option<String>,
    last_turn: String,
    look: Option<Instant>,
}

/// A command that runs in the background.
struct Task {
    on: Started,
    since: i64,
    /// On record as in the background: not while its call is still one of the turn's.
    shown: bool,
    /// The end of its output, and how long its file was when last read.
    out: String,
    read: u64,
    /// Its output moved since the last frame, which went to this many readers.
    moved: bool,
    readers: usize,
    /// Its exit code, where its call says it.
    exit: Option<i64>,
    /// Its call is still out: the whole output and the exit code come with its end, which may follow `over`.
    call_out: bool,
    /// The agent said it is over: on record once its call came back, or at the next look.
    over: Option<HowEnded>,
}

impl Background {
    /// Whether anything runs: its session is at work, whatever its turns do.
    pub fn any(&self) -> bool {
        !self.tasks.is_empty()
    }

    fn task(&mut self, id: &str) -> Option<&mut Task> {
        self.tasks.iter_mut().find(|t| t.on.id == id)
    }

    fn of_call(&mut self, call: &str) -> Option<&mut Task> {
        self.tasks.iter_mut().find(|t| !call.is_empty() && t.on.call == call)
    }

    fn remember(&mut self, call: String) {
        if self.over.len() == REMEMBERED {
            self.over.remove(0);
        }
        self.over.push(call);
    }
}

/// What is left of an output whose start was cut off, from its first whole line; all of it when that is the last.
fn from_a_line(cut: &str) -> &str {
    match cut.split_once('\n') {
        Some((_, rest)) if !rest.trim().is_empty() => rest,
        _ => cut,
    }
}

/// Keep the end of `out`, from a line's start.
fn bound(out: &mut String) {
    if out.len() > 2 * KEPT {
        let mut from = out.len() - KEPT;
        while !out.is_char_boundary(from) {
            from += 1;
        }
        from = out.len() - from_a_line(&out[from..]).len();
        out.drain(..from);
    }
}

/// The end of `file` and how long it is, when it is longer than `read`; none for one that is not there or is no plain file.
fn end_of(file: &str, read: u64) -> Option<(String, u64)> {
    let path = janus_base::paths::read(file);
    let len = std::fs::metadata(&path).ok().filter(|m| m.is_file())?.len();
    if len == read {
        return None;
    }
    let mut f = std::fs::File::open(&path).ok()?;
    f.seek(SeekFrom::Start(len.saturating_sub(KEPT as u64))).ok()?;
    let mut bytes = vec![];
    f.take(KEPT as u64).read_to_end(&mut bytes).ok()?;
    let end = String::from_utf8_lossy(&bytes);
    let end = if len > KEPT as u64 { from_a_line(end.trim_start_matches('\u{fffd}')) } else { &end };
    Some((end.to_string(), len))
}

/// What an update from the agent is to its background work.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Heard {
    /// Nothing of it, or not that alone: the update goes on as any other.
    Pass,
    /// It was of it alone.
    Taken,
    /// The agent's own turn is over, `done` or broken off; `answer` as in `News::TurnOver`.
    TurnOver { done: bool, answer: Value },
}

impl Sessions {
    /// What the agent said of its background work; `sid` is the session it is in now and `turn` the turn that
    /// runs, none between turns.
    pub(crate) fn heard_of_background<H: Holder + ?Sized>(
        &self,
        h: &H,
        (conn, sid): (&AcpConn, &str),
        (method, params): (&str, &Value),
        ctx: &Ctx<'_>,
        turn: Option<&Turn>,
    ) -> Heard {
        let Some(how) = conn.background else { return Heard::Pass };
        let own = |id: &str| h.hub().st.lock().unwrap().background.own_turn.as_deref() == Some(id);
        match (how.read)(method, params) {
            Some(News::Started(on)) => {
                self.background_started(h, on, turn);
                Heard::Pass
            }
            Some(News::Writes { id, file }) => {
                if let Some(t) = h.hub().st.lock().unwrap().background.task(&id) {
                    t.on.file = Some(file);
                }
                Heard::Taken
            }
            Some(News::Ended { id, how, .. }) if own(&id) => {
                self.own_turn_over(h);
                Heard::TurnOver { done: how != HowEnded::Failed, answer: Value::Null }
            }
            Some(News::Ended { id, how, output, exit }) => {
                if let Some(t) = h.hub().st.lock().unwrap().background.task(&id).filter(|t| t.call_out) {
                    t.over = Some(how);
                    return Heard::Taken;
                }
                self.background_ended(h, ctx, &id, how, output, exit);
                Heard::Taken
            }
            // Of a session that was left (the first message in it taken back): closed in the middle of that turn,
            // Claude Code never says it is over (0.120.1).
            Some(News::TurnBegan { .. }) if params["sessionId"].as_str() != Some(sid) => Heard::Taken,
            Some(News::TurnBegan { id }) => {
                let b = &mut h.hub().st.lock().unwrap().background;
                // What comes late of a turn that is over begins none.
                if b.own_turn.is_none() && b.last_turn == id {
                    return Heard::Taken;
                }
                b.own_turn = Some(id);
                Heard::Pass
            }
            Some(News::TurnOver { id, answer }) => {
                if !own(&id) {
                    return Heard::Taken;
                }
                self.own_turn_over(h);
                Heard::TurnOver { done: true, answer }
            }
            None if method == "session/update" => self.of_background_call(h, ctx, &params["update"], turn),
            None => Heard::Pass,
        }
    }

    /// The agent's own turn is over: the next update begins another.
    pub(crate) fn own_turn_over<H: Holder + ?Sized>(&self, h: &H) {
        let b = &mut h.hub().st.lock().unwrap().background;
        if let Some(id) = b.own_turn.take() {
            b.last_turn = id;
        }
    }

    /// An update of a call whose command went on in the background: its output, not a call of the turn's.
    pub(crate) fn of_background_call<H: Holder + ?Sized>(
        &self,
        h: &H,
        ctx: &Ctx<'_>,
        u: &Value,
        turn: Option<&Turn>,
    ) -> Heard {
        let Some(call) = u["toolCallId"].as_str() else { return Heard::Pass };
        if !matches!(u["sessionUpdate"].as_str(), Some("tool_call" | "tool_call_update"))
            || turn.is_some_and(|t| t.tools.contains_key(call))
        {
            return Heard::Pass;
        }
        let mut st = h.hub().st.lock().unwrap();
        let b = &mut st.background;
        let Some(t) = b.of_call(call) else {
            return if b.over.iter().any(|c| c == call) { Heard::Taken } else { Heard::Pass };
        };
        let mut entry = json!({});
        crate::acp::updates::merge_call(&mut entry, u);
        let said = crate::calls::output_text(&entry);
        if !said.is_empty() && t.on.file.is_none() {
            if u["_meta"]["terminal_output_delta"].is_null() {
                t.out.clear();
            }
            t.out.push_str(&said);
            bound(&mut t.out);
            t.moved = true;
        }
        t.exit = crate::calls::exit_code(&entry).or(t.exit);
        if u["status"].as_str().and_then(CallEnd::parse).is_some() {
            t.call_out = false;
            if let Some(how) = t.over {
                let id = t.on.id.clone();
                drop(st);
                self.background_ended(h, ctx, &id, how, None, None);
            }
        }
        Heard::Taken
    }

    fn background_started<H: Holder + ?Sized>(&self, h: &H, mut on: Started, turn: Option<&Turn>) {
        // The command itself, where the turn has its call: the agent may only say what it is for.
        if let Some(call) = turn.and_then(|t| t.tools.get(&on.call)) {
            on.command = summarize_input(&call["rawInput"], &on.command);
        }
        let b = &mut h.hub().st.lock().unwrap().background;
        if b.task(&on.id).is_some() {
            return;
        }
        let since = turn.and_then(|t| t.started.get(&on.call).copied()).unwrap_or_else(now_ms);
        b.look.get_or_insert_with(|| Instant::now() + LOOK_EVERY);
        b.tasks.push(Task {
            on,
            since,
            shown: false,
            out: String::new(),
            read: 0,
            moved: false,
            readers: 0,
            exit: None,
            call_out: false,
            over: None,
        });
    }

    /// Record the commands whose calls are no longer the turn's as running in the background.
    pub(crate) fn show_background<H: Holder + ?Sized>(&self, h: &H, ctx: &Ctx<'_>, turn: &Turn) {
        let begun: Vec<Ev> = {
            let b = &mut h.hub().st.lock().unwrap().background;
            let waits = |t: &&mut Task| !t.shown && !turn.tools.contains_key(&t.on.call);
            b.tasks
                .iter_mut()
                .filter(waits)
                .map(|t| {
                    t.shown = true;
                    started_event(ctx.member, &t.on, t.since)
                })
                .collect()
        };
        for e in begun {
            self.emit(h, e);
        }
    }

    /// How a call that came back as `end`, or was still out as its turn ended, is recorded: a command that
    /// went on in the background did neither complete nor end with the turn. What one still out (`entry`) wrote
    /// in the turn is the start of its output.
    pub(crate) fn call_end<H: Holder + ?Sized>(&self, h: &H, call: &str, entry: &Value, end: CallEnd) -> CallEnd {
        let b = &mut h.hub().st.lock().unwrap().background;
        let Some(t) = b.of_call(call).filter(|_| end != CallEnd::Failed) else { return end };
        t.call_out = end == CallEnd::Cancelled;
        if t.call_out && t.on.file.is_none() {
            t.out = crate::calls::output_text(entry);
            bound(&mut t.out);
            t.moved = true;
        }
        CallEnd::Background
    }

    fn background_ended<H: Holder + ?Sized>(
        &self,
        h: &H,
        ctx: &Ctx<'_>,
        id: &str,
        how: HowEnded,
        output: Option<String>,
        exit: Option<i64>,
    ) {
        let task = {
            let b = &mut h.hub().st.lock().unwrap().background;
            let Some(at) = b.tasks.iter().position(|t| t.on.id == id) else { return };
            let t = b.tasks.remove(at);
            b.remember(t.on.call.clone());
            if b.tasks.is_empty() {
                b.look = None;
            }
            t
        };
        self.record_background_end(h, ctx, task, how, output, exit);
    }

    fn record_background_end<H: Holder + ?Sized>(
        &self,
        h: &H,
        ctx: &Ctx<'_>,
        t: Task,
        how: HowEnded,
        output: Option<String>,
        exit: Option<i64>,
    ) {
        // One that was over before its call was is on record as that call.
        if !t.shown {
            return;
        }
        let output = output.or_else(|| Some(end_of(t.on.file.as_deref()?, 0)?.0)).unwrap_or(t.out);
        self.emit(h, ended_event(ctx.member, &t.on, how, &output, exit.or(t.exit), Some(now_ms() - t.since)));
    }

    /// The session is over, and what its agent had in the background with it.
    pub(crate) fn background_closed<H: Holder + ?Sized>(&self, h: &H, ctx: &Ctx<'_>) {
        let was = std::mem::take(&mut h.hub().st.lock().unwrap().background);
        for t in was.tasks {
            let how = t.over.unwrap_or(HowEnded::Closed);
            self.record_background_end(h, ctx, t, how, None, None);
        }
    }

    /// After a restart: what record `id` had in the background when Janus stopped is gone.
    pub fn background_lost(&self, id: &str) -> anyhow::Result<()> {
        let of = |kind| self.k.db.events_of(id, kind, 0);
        for (member, on) in still_on(&of(EventKind::BackgroundStarted)?, &of(EventKind::BackgroundEnded)?) {
            self.record(id, ended_event(&member, &on, HowEnded::Lost, "", None, None))?;
        }
        Ok(())
    }

    /// When to look at what runs in the background next, if anything does.
    pub(crate) fn background_due<H: Holder + ?Sized>(&self, h: &H) -> Option<Instant> {
        h.hub().st.lock().unwrap().background.look
    }

    /// Look at what runs in the background: what it wrote goes out to whoever watches, and one whose process
    /// is gone, and whose agent does not say so, is over.
    pub(crate) fn look_at_background<H: Holder + ?Sized>(&self, h: &H, ctx: &Ctx<'_>) {
        let readers = self.k.live.receiver_count();
        let over: Vec<(String, HowEnded)> = {
            let b = &mut h.hub().st.lock().unwrap().background;
            b.look = Some(Instant::now() + LOOK_EVERY);
            let gone =
                |t: &Task| t.on.pid.is_some_and(|p| !janus_base::process::is_running(p)).then_some(HowEnded::Over);
            b.tasks.iter().filter_map(|t| Some((t.on.id.clone(), t.over.or_else(|| gone(t))?))).collect()
        };
        for (id, how) in over {
            self.background_ended(h, ctx, &id, how, None, None);
        }
        let on: Vec<(String, Option<String>, u64)> = {
            let b = &h.hub().st.lock().unwrap().background;
            b.tasks.iter().map(|t| (t.on.id.clone(), t.on.file.clone(), t.read)).collect()
        };
        for (id, file, read) in on {
            let wrote = file.filter(|_| readers > 0).and_then(|f| end_of(&f, read));
            let frame = {
                let b = &mut h.hub().st.lock().unwrap().background;
                let Some(t) = b.task(&id) else { continue };
                if let Some((out, len)) = wrote {
                    (t.out, t.read, t.moved) = (out, len, true);
                }
                // Whoever came since the last frame has none of it yet.
                let due = t.shown && readers > 0 && (t.moved || readers != t.readers) && !t.out.is_empty();
                due.then(|| {
                    (t.moved, t.readers) = (false, readers);
                    json!({ "kind": "background", "id": id, "output": last_lines(&t.out) })
                })
            };
            if let Some(frame) = frame {
                self.live(h, ctx, frame);
            }
        }
    }

    /// Stop all that goes on between turns while a subagent is at work: the commands in the background, then the
    /// subagents, with `session/cancel` where that is what stops them. Commands alone are not what the person meant:
    /// they stopped a turn that was over by the time this came.
    pub(crate) async fn stop_what_goes_on<H: Holder + ?Sized>(
        &self,
        h: &H,
        conn: &AcpConn,
        sid: &str,
        ctx: &Ctx<'_>,
    ) -> Result<()> {
        if !self.subagents.any_at_work(&h.hub().id) {
            return Ok(());
        }
        let ids: Vec<String> = h.hub().st.lock().unwrap().background.tasks.iter().map(|t| t.on.id.clone()).collect();
        for id in ids {
            self.stop_background(h, conn, sid, &id, ctx).await;
        }
        if conn.kind.profile().subagents.is_some_and(|s| s.stop.is_none()) {
            conn.notify("session/cancel", json!({ "sessionId": sid })).await?;
        }
        self.stop_subagents(h, conn).await;
        Ok(())
    }

    /// Stop background command `id`, the rest going on. The agent says itself when it is over.
    pub(crate) async fn stop_background<H: Holder + ?Sized>(
        &self,
        h: &H,
        conn: &AcpConn,
        sid: &str,
        id: &str,
        ctx: &Ctx<'_>,
    ) {
        let command = h.hub().st.lock().unwrap().background.task(id).map(|t| t.on.command.clone());
        let (Some(command), Some(stop)) = (command, conn.background.and_then(|b| b.stop.as_ref())) else { return };
        let why = match conn.exchange(stop.method, (stop.params)(sid, id), Some(self.cfg.steer_timeout)).await {
            Exchange::Answered(a) if (stop.stopped)(&a) => return,
            Exchange::Answered(_) => String::new(),
            Exchange::Failed(err) | Exchange::Unknown(err) => clip(&format!("{err:#}"), 120),
        };
        let l = h.hub().lang;
        let command = clip(&command, 60);
        let title = tr!(l, "没有停下后台命令：{command}", "Couldn't stop the background command: {command}");
        let data = json!({ "severity": "warning", "title": title, "description": why });
        self.show(h, (EventKind::SessionNotice, clip(&title, 80), data), ctx);
    }

    /// Something the agent sent between turns, which is the news of no turn: whether it began one by itself
    /// with it. Then `msg` is the first of that turn.
    pub(crate) fn between_turns<H: Holder + ?Sized>(
        &self,
        h: &H,
        (conn, sid): (&AcpConn, &str),
        msg: &Incoming,
        ctx: &Ctx<'_>,
    ) -> bool {
        let Some(how) = conn.background else { return false };
        let begins = match msg {
            Incoming::Notification { method, params } => {
                let heard = self.heard_of_background(h, (conn, sid), (method, params), ctx, None);
                self.show_background(h, ctx, &Turn::default());
                let its_own = params["sessionId"].as_str() == Some(sid);
                heard == Heard::Pass && its_own && method == "session/update" && at_work(&params["update"])
            }
            Incoming::Request { method, .. } => crate::requests::is_user_request(method),
            Incoming::Closed => false,
        };
        let asks = matches!(msg, Incoming::Request { .. });
        if begins && (how.own_turn == OwnTurn::Quiet || asks) && !self.in_own_turn(h) {
            // What is over stands before the turn that is about it.
            self.look_at_background(h, ctx);
            h.hub().st.lock().unwrap().background.own_turn = Some(String::new());
        }
        self.in_own_turn(h)
    }

    /// Whether the agent is in a turn it began by itself.
    pub(crate) fn in_own_turn<H: Holder + ?Sized>(&self, h: &H) -> bool {
        h.hub().st.lock().unwrap().background.own_turn.is_some()
    }

    /// Whether that turn has no name: OpenCode's, and one that an approval asked for between turns began.
    pub(crate) fn own_turn_unnamed<H: Holder + ?Sized>(&self, h: &H) -> bool {
        h.hub().st.lock().unwrap().background.own_turn.as_deref() == Some("")
    }

    /// The agent's own turn starts: the next one of the conversation, which nobody's words opened.
    pub(crate) fn own_turn_begins<H: Holder + ?Sized>(&self, h: &H, ctx: &Ctx<'_>) {
        let text = zh!("{} 自己接着往下做", ctx.member);
        self.emit(h, ev(EventKind::TurnBegan, Actor::of(ctx.member), text).scope(ctx.subtask, ctx.attempt));
    }

    /// The agent's own turn broke off, and nobody stopped it: its session goes on.
    pub(crate) fn own_turn_failed<H: Holder + ?Sized>(&self, h: &H, ctx: &Ctx<'_>) {
        let title = h.hub().lang.pick(
            "Agent 自己开始的这一轮没有做完，可以让它接着做",
            "The Agent did not finish the turn it began by itself; you can ask it to go on",
        );
        let data = json!({ "severity": "warning", "title": title });
        self.show(h, (EventKind::SessionNotice, title.into(), data), ctx);
    }
}

/// When a turn of its own that the agent does not name, and so will not say is over, is over, last heard from at
/// `heard`: `said` when its words were the last thing. Not while a call is out.
pub(crate) fn quiet_end(heard: Instant, said: bool, calls_out: bool) -> Option<Instant> {
    (!calls_out).then(|| heard + if said { SAID_QUIET } else { WORK_QUIET })
}

/// Whether update `u` is an agent's work, which only a turn has.
fn at_work(u: &Value) -> bool {
    matches!(u["sessionUpdate"].as_str(), Some("agent_message_chunk" | "agent_thought_chunk" | "tool_call" | "plan"))
}

fn started_event(member: &str, on: &Started, since: i64) -> Ev {
    ev(EventKind::BackgroundStarted, Actor::of(member), zh!("在后台运行：{}", clip(&on.command, 80))).data(json!({
        "id": on.id, "callId": on.call, "command": on.command, "since": since, "canStop": on.can_stop,
    }))
}

/// `background.ended`: kept as a command's `tool.call` is (`calls::record`), so it reads and opens the same.
fn ended_event(member: &str, on: &Started, how: HowEnded, output: &str, exit: Option<i64>, ms: Option<i64>) -> Ev {
    let output = terminal::shown(output);
    let output = output.trim_end();
    let short = clip(output.trim(), 300);
    let mut data = json!({
        "id": on.id, "callId": on.call, "tool": "execute", "input": on.command, "output": short, "how": how,
    });
    if !output.is_empty() && output.trim() != short {
        let end = tail(output, FULL);
        data["full"] = json!({ "output": if end.len() < output.len() { from_a_line(&end) } else { &end } });
    }
    for (key, n) in [("exit", exit), ("ms", ms)] {
        if let Some(n) = n {
            data[key] = json!(n);
        }
    }
    ev(EventKind::BackgroundEnded, Actor::of(member), zh!("后台命令结束：{}", clip(&on.command, 80))).data(data)
}

/// The commands `started` tells of that none of `ended` does, with whose they were.
fn still_on(started: &[Event], ended: &[Event]) -> Vec<(String, Started)> {
    // An id names one command at a time: the newest of each kind tells.
    let mut on: BTreeMap<&str, &Event> = BTreeMap::new();
    let id = |e: &Event| e.data.as_ref().and_then(|d| d["id"].as_str().map(str::to_owned));
    let over = |e: &Event| ended.iter().any(|x| x.seq > e.seq && id(x) == id(e));
    for e in started.iter().filter(|e| !over(e)) {
        if let Some(id) = e.data.as_ref().and_then(|d| d["id"].as_str()) {
            on.insert(id, e);
        }
    }
    let mut left: Vec<&Event> = on.into_values().collect();
    left.sort_by_key(|e| e.seq);
    left.into_iter()
        .map(|e| {
            let d = e.data.as_ref().unwrap_or(&Value::Null);
            let text = |k: &str| d[k].as_str().unwrap_or_default().to_string();
            (
                e.actor.clone(),
                Started { id: text("id"), call: text("callId"), command: text("command"), ..Started::default() },
            )
        })
        .collect()
}

/// The last lines of a command's output, as a frame carries it.
fn last_lines(written: &str) -> String {
    let text = terminal::shown(written);
    let lines: Vec<&str> = text.trim_end().lines().collect();
    let start = lines.len().saturating_sub(TAIL_LINES);
    tail(&lines[start..].join("\n"), TAIL_CHARS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_base::paths::Written;

    #[test]
    fn the_end_of_a_long_output_is_read_and_kept() {
        let dir = janus_base::testkit::scratch::dir("background-output");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("out");
        let all: String = (1..=50_000).map(|n| format!("第 {n} 行\n")).collect();
        std::fs::write(&file, &all).unwrap();
        let path = file.written();
        let (end, len) = end_of(&path, 0).unwrap();
        assert!(end.len() <= KEPT && end.ends_with("第 50000 行\n"), "{}", end.len());
        assert!(end.starts_with("第 "), "from a whole line");
        assert_eq!(len as usize, all.len());
        assert_eq!(end_of(&path, len), None, "nothing new in it");
        assert_eq!(end_of(&dir.written(), 0), None, "a folder is no output");
        assert_eq!(end_of(&dir.join("gone").written(), 0), None);
        let mut kept = all;
        bound(&mut kept);
        assert!(kept.len() <= KEPT && kept.ends_with("第 50000 行\n"));
        assert!(kept.starts_with("第 "), "from a whole line");
        let mut kept = "x".repeat(3 * KEPT) + "\n";
        bound(&mut kept);
        assert!(kept.len() > KEPT / 2, "a line longer than what is kept stays, without its start");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_frame_carries_the_last_lines() {
        let out: String = (1..=40).map(|i| format!("line {i}\n")).collect();
        let t = last_lines(&out);
        assert!(t.starts_with("line 25\n") && t.ends_with("line 40"), "{t}");
        assert_eq!((last_lines("ok\n").as_str(), last_lines("").as_str()), ("ok", ""));
    }

    /// As a command of the turn reads (`calls::output_text`): without its colors, a progress bar as last drawn.
    #[test]
    fn what_it_wrote_reads_as_its_terminal_shows_it() {
        let wrote = format!("\u{1b}[32mPASSED\u{1b}[0m a\r\n{}100%\n", "50%\r".repeat(2000));
        assert_eq!(last_lines(&wrote), "PASSED a\n100%");
        let on = Started { id: "a".into(), command: "run a".into(), ..Started::default() };
        let ended = ended_event("m1", &on, HowEnded::Completed, &wrote, None, None).data.unwrap();
        assert_eq!((&ended["output"], &ended["full"]), (&json!("PASSED a\n100%"), &Value::Null));
    }

    #[test]
    fn one_that_ended_is_not_lost_with_a_restart() {
        let event = |seq: i64, kind: EventKind, id: &str| {
            let data = json!({ "id": id, "command": format!("run {id}") });
            let mut e = ev(kind, Actor::Lead, "").data(data).into_event("r1", janus_model::record::LogOwner::Solo);
            e.seq = seq;
            e
        };
        let started: Vec<Event> =
            [(1, "a"), (2, "b"), (5, "a")].map(|(n, id)| event(n, EventKind::BackgroundStarted, id)).into();
        let ended = [event(3, EventKind::BackgroundEnded, "a")];
        let left: Vec<String> = still_on(&started, &ended).into_iter().map(|(_, on)| on.command).collect();
        assert_eq!(left, ["run b", "run a"], "the one started again under its name still ran");
    }
}
