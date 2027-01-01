//! Going back into a session the agent has: the way it does that itself (`session/resume`, or
//! `session/load` for one without it), what it says when it cannot, and what the person is told when a new
//! session goes on in its place.

use crate::acp::client::{AcpConn, Exchange, Incoming};
use crate::open::Opening;
use crate::{Ctx, Holder, Member, Sessions};
use anyhow::{Result, anyhow};
use janus_agents::kinds::refusal::{NotReopened, Refusal};
use janus_base::zh;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::replaced::{Lost, Replaced};
use janus_model::session::delivery::PromptChannel;
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;
use tokio::sync::mpsc;

/// How long a process that just stopped may take to let go of its session.
const WRITER_GONE: Duration = Duration::from_secs(15);
/// The first and the longest wait before asking again for a session that is still in use.
const IN_USE_RETRY: (Duration, Duration) = (Duration::from_millis(50), Duration::from_millis(500));

const RESUME: &str = "session/resume";
const LOAD: &str = "session/load";

/// What came of going back into a session. Anything else is an error, after which the session is as it was.
pub enum Reopened {
    /// The agent is back in it: its answer, naming the session.
    Back(Value),
    /// There is nothing to go back into: a new session goes on.
    Lost(Lost),
}

/// The session to go back into.
pub struct Earlier<'a> {
    pub sid: &'a str,
    /// Its record is not where its agent keeps them (`agent_records::missing`): an agent that says it went
    /// back all the same is believed only if it has something to replay.
    pub unrecorded: bool,
}

/// An error with the earlier session still there (`Sessions::open_conversation`): the next message tries to
/// go back into it again. Reads as what went wrong.
#[derive(Debug)]
pub struct StillThere(anyhow::Error);

impl StillThere {
    /// `err` as the reason the session was not gone back into. A cancelled one stays that.
    pub(crate) fn because(err: anyhow::Error) -> anyhow::Error {
        if err.is::<crate::Cancelled>() { err } else { StillThere(err).into() }
    }
}

impl std::fmt::Display for StillThere {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:#}", self.0)
    }
}

impl std::error::Error for StillThere {}

/// What the agent sent before it answered that it is back: the session's history, which Janus has on record,
/// and how the session stands now, which whoever reads the session next has to hear.
#[derive(Default)]
struct Before {
    /// Something of the conversation was among it.
    replayed: bool,
    commands: Option<Incoming>,
    usage: Option<Incoming>,
}

impl Before {
    /// `msg` of session `sid`. What the agent replays of its subagents' sessions is theirs.
    fn take(&mut self, sid: &str, msg: Incoming) {
        let Incoming::Notification { params, .. } = &msg else { return };
        if params["sessionId"].as_str().is_some_and(|of| of != sid) {
            return;
        }
        match params["update"]["sessionUpdate"].as_str() {
            Some("available_commands_update") => self.commands = Some(msg),
            Some("usage_update") => self.usage = Some(msg),
            Some(
                "user_message_chunk" | "agent_message_chunk" | "agent_thought_chunk" | "tool_call" | "tool_call_update",
            ) => self.replayed = true,
            _ => {}
        }
    }
}

/// Go back into session `earlier` in `cwd`, opened with what it had (`opening`), the way the agent declares:
/// `session/resume`, which replays nothing, before `session/load`.
// @project-doc docs/interfaces/20261031-acp_integration.md#reopening
pub async fn reopen(
    conn: &AcpConn,
    rx: &mut mpsc::UnboundedReceiver<Incoming>,
    opening: &Opening,
    cwd: &Path,
    earlier: Earlier<'_>,
) -> Result<Reopened> {
    let resumes = conn.capabilities["sessionCapabilities"]["resume"].is_object();
    let loads = conn.capabilities["loadSession"] == true;
    let ask = match (resumes, loads) {
        (true, true) if earlier.unrecorded => LOAD,
        (true, _) => RESUME,
        (false, true) => LOAD,
        (false, false) => return Ok(Reopened::Lost(Lost::Unsupported)),
    };
    go_back(conn, rx, opening.load_params(earlier.sid, cwd), earlier, ask).await
}

/// Load session `sid`, which the agent is in, once more: it says again what it says only of a session it
/// loads (`rewind`), and the session stays as it is.
pub(crate) async fn load_again(
    conn: &AcpConn,
    rx: &mut mpsc::UnboundedReceiver<Incoming>,
    opening: &Opening,
    cwd: &Path,
    sid: &str,
) -> Result<()> {
    match go_back(conn, rx, opening.load_params(sid, cwd), Earlier { sid, unrecorded: false }, LOAD).await? {
        Reopened::Back(_) => Ok(()),
        Reopened::Lost(_) => Err(anyhow!("{LOAD}: the agent no longer has the session")),
    }
}

/// Ask for session `earlier` with `ask`, until the agent is back in it or says why not.
async fn go_back(
    conn: &AcpConn,
    rx: &mut mpsc::UnboundedReceiver<Incoming>,
    params: Value,
    earlier: Earlier<'_>,
    mut ask: &str,
) -> Result<Reopened> {
    let loads = conn.capabilities["loadSession"] == true;
    let give_up = tokio::time::Instant::now() + WRITER_GONE;
    let (mut pause, longest) = IN_USE_RETRY;
    let (answer, before, not_yet) = loop {
        let mut before = Before::default();
        let (exchange, not_yet) =
            conn.exchange_apart(ask, params.clone(), rx, |msg| before.take(earlier.sid, msg)).await;
        let err = match exchange {
            Exchange::Answered(answer) => break (answer, before, not_yet),
            Exchange::Failed(err) | Exchange::Unknown(err) => err,
        };
        drop(not_yet);
        let why = err.downcast_ref::<Refusal>().map_or(NotReopened::Other, conn.kind.profile().refuses);
        match why {
            NotReopened::Gone => return Ok(Reopened::Lost(Lost::Gone)),
            NotReopened::AskLoad if ask == RESUME && loads => ask = LOAD,
            NotReopened::InUse if tokio::time::Instant::now() < give_up => {
                tokio::time::sleep(pause).await;
                pause = (pause * 2).min(longest);
            }
            NotReopened::InUse => return Err(anyhow!(zh!("会话正被另一个进程使用（{err}）"))),
            NotReopened::AskLoad | NotReopened::Other => return Err(err),
        }
    };
    if earlier.unrecorded && ask == LOAD && !before.replayed {
        return Ok(Reopened::Lost(Lost::Gone));
    }
    [before.commands, before.usage].into_iter().flatten().for_each(|msg| conn.put_back(msg));
    drop(not_yet);
    conn.read_quota();
    let mut session = if answer.is_object() { answer } else { json!({}) };
    session["sessionId"] = json!(earlier.sid);
    Ok(Reopened::Back(session))
}

/// Whether the agent was given anything to do in session `sid`, as record `events` say: one that never was
/// has nothing to lose, and some agents keep no record of it.
fn worked_in(events: &[Event], sid: &str) -> bool {
    events
        .iter()
        .filter(|e| e.kind() == EventKind::SessionPrompt)
        .filter_map(|e| e.data.as_ref())
        .any(|d| d["session"].as_str() == Some(sid) && PromptChannel::of(d).is_some_and(PromptChannel::opens_turn))
}

impl Sessions {
    /// Session `sid` of `m`, to go back into.
    pub fn earlier<'a>(&self, m: &Member, sid: &'a str) -> Earlier<'a> {
        let config = self.agents.agent_config(&m.agent);
        Earlier { sid, unrecorded: janus_agents::agent_records::missing(m.kind, &config, sid) }
    }

    /// A new session goes on in place of `sid` of `m`, `why` being the reason: on record for the person, who
    /// else would meet an agent that forgot what they said. Nothing when no word of theirs was in it.
    pub fn record_replaced<H: Holder + ?Sized>(
        &self,
        h: &H,
        ctx: &Ctx<'_>,
        m: &Member,
        events: &[Event],
        (sid, why, history): (&str, Lost, bool),
    ) {
        if !worked_in(events, sid) {
            return;
        }
        let replaced =
            Replaced { member: m.id.clone(), agent_name: m.agent_name.clone(), why, earlier: sid.to_string(), history };
        self.emit(h, replaced.event().scope(ctx.subtask, ctx.attempt));
    }
}
