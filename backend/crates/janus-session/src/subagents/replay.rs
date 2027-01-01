//! Reading back what a subagent did from the agent that ran it, once Janus no longer has it in memory: a
//! process of its own replays the subagent's session and goes. Nothing is prompted and nothing changes.

use super::{Child, Heard, InTurn, Transcript, Whole};
use crate::Sessions;
use crate::acp::client::{AcpConn, Incoming};
use anyhow::{Context, Result, anyhow, bail};
use janus_agents::kinds::subagents::{Ended, News, Replay};
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Weak;
use std::time::Duration;
use tokio::sync::mpsc;

/// How long starting the agent and the replay may take together.
const LIMIT: Duration = Duration::from_secs(40);
/// A replay may trail the answer that ends it: it is over once nothing came for this long.
const QUIET: Duration = Duration::from_millis(200);

/// A subagent as its record has it (`subagent.spawned`, `subagent.ended`).
pub struct OnRecord {
    /// The Agent that ran it, and what its session called Janus's server.
    pub agent: String,
    pub own_server: String,
    pub spawned: Event,
    pub ended: Option<Event>,
    /// The ones it handed work to in turn, in order, each with its end.
    pub own: Vec<(Event, Option<Event>)>,
}

impl OnRecord {
    fn of(e: &Event, key: &str) -> String {
        e.data.as_ref().and_then(|d| d[key].as_str()).unwrap_or_default().to_string()
    }

    fn id(&self) -> String {
        Self::of(&self.spawned, "id")
    }
}

impl Sessions {
    /// All subagent `of` of `record` did: as it is in memory, else as its agent replays it, which stays in
    /// memory then.
    pub async fn subagent_whole(&self, record: &str, of: &OnRecord) -> Result<Whole> {
        let id = of.id();
        if let Some(kept) = self.subagents.kept(record, &id) {
            return Ok(kept);
        }
        let _one = self.subagents.replaying.lock().await;
        // Read while this one waited.
        if let Some(kept) = self.subagents.kept(record, &id) {
            return Ok(kept);
        }
        let transcript = tokio::time::timeout(LIMIT, self.replay_subagent(of))
            .await
            .map_err(|_| anyhow!("{} 秒内没有读完", LIMIT.as_secs()))??;
        let child = Child {
            id: id.clone(),
            parent: None,
            name: OnRecord::of(&of.spawned, "name"),
            conn: Weak::new(),
            cwd: PathBuf::from(OnRecord::of(&of.spawned, "cwd")),
            own_server: of.own_server.clone(),
            began: of.spawned.ts,
            used: janus_base::util::now_ms(),
            ended: Some(Ended::Completed),
            asks: 0,
            transcript,
            handing: InTurn::default(),
            moved: 0,
            told: 0,
            telling: false,
            frame: json!({}),
        };
        self.subagents.add(record, child);
        self.subagents.kept(record, &id).context("刚读出来的记录没有留住")
    }

    async fn replay_subagent(&self, of: &OnRecord) -> Result<Transcript> {
        let spec = self.spec_for(&of.agent)?;
        let replay =
            spec.kind.profile().subagents.and_then(|s| s.replay).context("这个 Agent 不提供子 Agent 的记录")?;
        let (root, cwd) = (OnRecord::of(&of.spawned, "session"), OnRecord::of(&of.spawned, "cwd"));
        let (method, params) = replay(&Replay { root: &root, id: &of.id(), cwd: &cwd });
        let logs = self.k.cfg.layout.agent_logs(&of.agent);
        std::fs::create_dir_all(&logs)?;
        // The folder it worked in may be gone; the agent still has its record.
        let at = [Path::new(&cwd), &logs].into_iter().find(|p| p.is_dir()).unwrap_or(&logs).to_path_buf();
        let log = logs.join("subagent.log");
        let (conn, mut rx) = AcpConn::spawn(&spec, &at, || janus_base::util::open_log(&log)).await?;
        let read = collect(&conn, &mut rx, method, params, of, Path::new(&cwd)).await;
        conn.kill().await;
        read
    }
}

/// Send the request and fold what the agent replays for it.
async fn collect(
    conn: &AcpConn,
    rx: &mut mpsc::UnboundedReceiver<Incoming>,
    method: &str,
    params: Value,
    of: &OnRecord,
    cwd: &Path,
) -> Result<Transcript> {
    let mut replayed = Replayed::new(conn.kind, of, cwd);
    let answer = conn.send_request(method, params, None);
    tokio::pin!(answer);
    let mut answered = false;
    loop {
        tokio::select! {
            biased;
            msg = rx.recv() => match msg {
                Some(Incoming::Notification { method, params }) => replayed.take(&method, &params),
                Some(Incoming::Request { id, .. }) => conn.respond_error(id, "janus only reads this session").await?,
                Some(Incoming::Closed) | None => bail!("Agent 进程意外退出"),
            },
            res = &mut answer, if !answered => {
                res?;
                answered = true;
            }
            () = tokio::time::sleep(QUIET), if answered => return Ok(replayed.done()),
        }
    }
}

/// A replay as it comes in.
struct Replayed<'a> {
    kind: janus_agents::kinds::AgentKind,
    of: &'a OnRecord,
    cwd: &'a Path,
    /// What the replay names the subagent: Claude Code gives it another id than the live one.
    id: Option<String>,
    in_turn: InTurn,
    /// Those it handed work to in turn, not met yet.
    own: VecDeque<&'a (Event, Option<Event>)>,
    transcript: Transcript,
}

impl<'a> Replayed<'a> {
    fn new(kind: janus_agents::kinds::AgentKind, of: &'a OnRecord, cwd: &'a Path) -> Replayed<'a> {
        let transcript = Transcript::new(&OnRecord::of(&of.spawned, "prompt"), of.spawned.ts);
        Replayed { kind, of, cwd, id: None, in_turn: InTurn::default(), own: of.own.iter().collect(), transcript }
    }

    fn take(&mut self, method: &str, params: &Value) {
        let Some(session) = params["sessionId"].as_str().filter(|_| method == "session/update") else { return };
        let id = self.id.get_or_insert_with(|| session.to_string()).clone();
        // What one it handed work to did is that one's own.
        if session != id {
            return;
        }
        let noted = self.kind.profile().subagents.and_then(|s| s.noted);
        let u = &params["update"];
        let told = u["content"]["text"].as_str().filter(|_| u["sessionUpdate"] == "user_message_chunk");
        if told.zip(noted).is_some_and(|(text, noted)| text.trim_start().starts_with(noted)) {
            return;
        }
        // Grok says when each happened; the others do not, and then all of it has the time it began.
        let at = params["_meta"]["agentTimestampMs"].as_i64().unwrap_or(self.of.spawned.ts);
        match self.in_turn.hear(self.kind, &id, method, params) {
            Heard::Own => self.transcript.take(&params["update"], at, self.cwd, &self.of.own_server),
            Heard::Failed(p) => self.transcript.take(&p["update"], at, self.cwd, &self.of.own_server),
            // It handed work out here: as the record has it, whose ids are the live ones.
            Heard::Of(News::Began(_)) | Heard::Nothing => {
                if params["update"]["sessionUpdate"] != "tool_call_update"
                    && let Some((spawned, ended)) = self.own.pop_front()
                {
                    self.transcript.hand_on(spawned.clone());
                    self.transcript.calls += 1;
                    if let Some(e) = ended {
                        self.transcript.hand_on(e.clone());
                    }
                }
            }
            Heard::Of(_) => {}
        }
    }

    fn done(mut self) -> Transcript {
        let end = self.of.ended.as_ref().map_or(self.of.spawned.ts, |e| e.ts);
        self.transcript.over(end, self.cwd, &self.of.own_server);
        self.transcript.ended_at(end);
        self.transcript
    }
}

/// The subagents among `events` (`subagent.spawned`, `subagent.ended` of one record) that `parent` handed
/// work to, in order, each with its end.
pub fn handed_by(events: &[Event], parent: &str) -> Vec<(Event, Option<Event>)> {
    let of = |e: &Event, key: &str| OnRecord::of(e, key);
    let spawned = |e: &&Event| e.kind() == EventKind::SubagentSpawned && of(e, "parent") == parent;
    events.iter().filter(spawned).map(|e| (e.clone(), end_of(events, e))).collect()
}

/// How the one that `spawned` began ended: its next end after that.
pub fn end_of(events: &[Event], spawned: &Event) -> Option<Event> {
    let id = OnRecord::of(spawned, "id");
    let mut later = events.iter().filter(|e| e.seq > spawned.seq && OnRecord::of(e, "id") == id);
    later.find(|e| e.kind() == EventKind::SubagentEnded).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_agents::kinds::AgentKind;
    use janus_model::record::log::ev;
    use janus_model::record::{Actor, LogOwner};

    fn stored(seq: i64, kind: EventKind, data: Value) -> Event {
        Event { seq, ts: seq * 1_000, ..ev(kind, Actor::Lead, "").data(data).into_event("r", LogOwner::Solo) }
    }

    /// Claude Code's replay gives other ids than it did live: the ones it handed work to are found by their
    /// order, and open by the ids on record.
    #[test]
    fn a_replay_keeps_the_ids_on_record() {
        let log = [
            stored(1, EventKind::SubagentSpawned, json!({ "id": "k1", "name": "外层", "session": "root" })),
            stored(2, EventKind::SubagentSpawned, json!({ "id": "g1", "name": "内层", "parent": "k1" })),
            stored(3, EventKind::SubagentEnded, json!({ "id": "g1", "state": "completed" })),
            stored(4, EventKind::SubagentEnded, json!({ "id": "k1", "state": "completed" })),
        ];
        let of = OnRecord {
            agent: "claude".into(),
            own_server: "janus".into(),
            spawned: log[0].clone(),
            ended: end_of(&log, &log[0]),
            own: handed_by(&log, "k1"),
        };
        assert_eq!((of.own.len(), of.ended.as_ref().unwrap().seq), (1, 4));
        let mut r = Replayed::new(AgentKind::Claude, &of, Path::new("/w"));
        let (me, kid) = ("root:replay-subagent:t1", "root:replay-subagent:t2");
        let mut say = |session: &str, u: Value| r.take("session/update", &json!({ "sessionId": session, "update": u }));
        let text = |kind: &str, t: &str| json!({ "sessionUpdate": kind, "content": { "type": "text", "text": t } });
        say(me, text("user_message_chunk", "再派一个"));
        say(me, text("agent_message_chunk", "派好了"));
        say(me, json!({ "sessionUpdate": "subagent_spawned", "subagentSessionId": kid, "name": "内层" }));
        say(kid, text("agent_message_chunk", "内层说的话"));
        say(me, json!({ "sessionUpdate": "subagent_state_update", "subagentSessionId": kid, "state": "completed" }));
        say(me, text("agent_message_chunk", "好了"));
        say(me, text("user_message_chunk", "[Request interrupted by user for tool use]"));
        let (events, _) = r.done().read();
        let kinds: Vec<&str> = events.iter().map(|e| e.kind.as_str()).collect();
        assert_eq!(kinds, ["user.message", "member.message", "subagent.spawned", "subagent.ended", "member.message"]);
        assert_eq!(events[2].data.as_ref().unwrap()["id"], "g1");
        assert_eq!(events.last().unwrap().ts, 4_000, "over when the record says");
    }
}
