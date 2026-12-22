//! The session an attempt works in: back in the one a restart or a failure broke off, in the one
//! a follow-up continues, or a new one, with how a continuation that was asked for went.

use crate::Runs;
use crate::orchestrator::*;
use anyhow::Result;
use janus_agents::usage::Context;
use janus_base::lang::Lang;
use janus_base::wire_enum;
use janus_kernel::records::RecordsDb;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_session::Member;
use janus_session::acp::client::AcpConn;
use janus_session::acp::client::Incoming;
use janus_session::open::*;
use janus_session::quota::Brought;
use serde::Serialize;
use serde_json::Value;
use tokio::sync::mpsc;

/// A session whose context is fuller than this is not continued: a follow-up subtask, a retry into
/// the subtask's own session or a re-verification opens a new one instead.
pub const CONTINUE_CONTEXT_LIMIT: f64 = 0.75;

wire_enum! {
    /// Why an attempt asked to continue an earlier session opened a new one
    /// (`attempt.started` `data.continuation.fallback`).
    pub enum Fallback {
        /// The session's context is over `CONTINUE_CONTEXT_LIMIT`.
        ContextOverLimit = "context_over_75pct",
        /// The agent does not declare `loadSession`.
        Unsupported = "unsupported",
        /// `session/load` returned an error.
        LoadFailed = "load_failed",
        /// The subtask to continue never opened a session (for example cancelled before it started).
        NoSession = "no_session",
        /// Its member changed to an Agent the session does not go on on, or left the team and came
        /// back (`Sessions::bring_session`).
        OtherAgent = "other_agent",
    }
}

/// How an attempt asked to continue an earlier session started (`attempt.started`
/// `data.continuation`): which subtask's session, whether it was loaded, and if not why.
#[derive(Serialize)]
pub struct Continuation {
    from: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    session: Option<String>,
    loaded: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    fallback: Option<Fallback>,
}

impl Continuation {
    fn loaded(from: &str, session: &str) -> Continuation {
        Continuation { from: from.into(), session: Some(session.into()), loaded: true, fallback: None }
    }

    fn new_session(from: &str, session: Option<&str>, why: Fallback) -> Continuation {
        Continuation { from: from.into(), session: session.map(str::to_owned), loaded: false, fallback: Some(why) }
    }
}

impl Fallback {
    /// The reason in the lead's words, on the board.
    pub fn reason(self, lang: Lang) -> &'static str {
        match self {
            Fallback::ContextOverLimit => lang.pick("上下文已经超过 75%", "its context is over 75%"),
            Fallback::Unsupported => lang.pick("这个 Agent 不支持加载会话", "this agent cannot load sessions"),
            Fallback::LoadFailed => lang.pick("加载失败", "loading failed"),
            Fallback::OtherAgent => lang.pick(
                "成员换过 Agent 或离开过队伍，原来的会话接不上",
                "its member changed agents or left the team since, so the session cannot go on",
            ),
            Fallback::NoSession => lang.pick("它从来没开过会话", "it never opened a session"),
        }
    }
}

/// Why an attempt tries `session/load` instead of opening a fresh ACP session.
pub enum SessionResume {
    /// Going back into the session a restart or a failure broke off.
    BrokeOff(Reload),
    /// Continuing a finished upstream subtask's session (`continues`), the subtask's own last session
    /// (a retry with `session: "continue"`, or a verification checking reworked work).
    Followup { from: String, session: String },
    /// A continuation was asked for, but the subtask it names never opened a session (for example
    /// one cancelled before it started): a new session, with the reason on record.
    Missing { from: String },
}

/// The session an attempt opened (`Runs::attempt_session`).
pub struct Opened {
    pub session: Value,
    /// What broke off the session it went back into, when it did.
    pub resumed: Option<BrokeOff>,
    /// The session that broke off could not come along to the Agent its member is on now: this new
    /// one goes on from what it left in the working directory.
    pub handed_over: bool,
    /// The subtask whose session it continues, when that session loaded.
    pub followup_from: Option<String>,
    /// How a continuation asked for went: loaded, or a new session and why.
    pub continuation: Option<Continuation>,
    /// Where the earlier session it asked for was, when its member changed Agents since.
    pub brought: Brought,
}

impl Runs {
    /// The earlier session attempt `n` of `id` asks to go back into: the one a restart or a failure
    /// broke off; else, for a retry the lead sent back into the subtask's own session (`session:
    /// "continue"`) or a verification checking reworked work, the subtask's last one; else, for the
    /// first attempt of a follow-up subtask (`continues`), the session of the subtask it continues.
    pub fn session_resume(
        &self,
        run: &Run,
        id: &str,
        n: i64,
        reopen: Option<&Reopen>,
        continues: Option<&str>,
    ) -> Option<SessionResume> {
        let reload = Run::subtask_mut(&mut run.hub.st.lock().unwrap(), id).and_then(|t| t.reload.take());
        if let Some(reload) = reload {
            return Some(SessionResume::BrokeOff(reload));
        }
        let follow = |from: &str| match self.last_subtask_session(&run.hub.id, from, &self.assignee(run, from)) {
            Some(session) => SessionResume::Followup { from: from.to_string(), session },
            None => SessionResume::Missing { from: from.to_string() },
        };
        if reopen.is_some_and(Reopen::continues_own_session) {
            Some(follow(id))
        } else if n == 1 {
            continues.map(follow)
        } else {
            None
        }
    }

    /// Where the session `resume` goes back into is for `member`, who may have changed Agents since:
    /// brought along when it can be.
    pub fn bring_resumed(&self, run: &Run, member: &Member, resume: Option<&SessionResume>) -> Result<Brought> {
        match resume {
            Some(SessionResume::BrokeOff(Reload { session, .. }) | SessionResume::Followup { session, .. }) => {
                Ok(self.sessions.bring_session(&self.k.db.events(&run.hub.id, 0)?, member, session))
            }
            Some(SessionResume::Missing { .. }) | None => Ok(Brought::Stayed),
        }
    }

    /// The session attempt `id` works in: back in the one a restart or a failure broke off, or in
    /// the one a follow-up continues, when the agent can load it and it has room left; else a new
    /// one, with the reason a continuation fell back on record.
    pub async fn attempt_session(
        &self,
        run: &Run,
        id: &str,
        conn: &AcpConn,
        rx: &mut mpsc::UnboundedReceiver<Incoming>,
        opening: &Opening,
        (resume, brought): (Option<SessionResume>, Brought),
    ) -> Result<Opened> {
        let workdir = run.hub.workdir.as_path();
        let broke_off = matches!(resume, Some(SessionResume::BrokeOff(_)));
        let mut resumed: Option<BrokeOff> = None;
        let mut followup_from: Option<String> = None;
        let mut continuation: Option<Continuation> = None;
        let session = match resume {
            Some(SessionResume::BrokeOff(_)) if brought == Brought::Left => {
                new_session(conn, rx, workdir, opening).await?
            }
            // A session a failure broke off is only worth going back to with room left in it;
            // one a restart broke off was working fine and goes on whatever its size.
            Some(SessionResume::BrokeOff(Reload { session: old, broke, .. }))
                if matches!(broke, BrokeOff::Failure(_)) && self.session_too_full(run, &old).is_some() =>
            {
                continuation = Some(Continuation::new_session(id, Some(&old), Fallback::ContextOverLimit));
                new_session(conn, rx, workdir, opening).await?
            }
            Some(SessionResume::BrokeOff(Reload { session: old, broke, .. }))
                if conn.capabilities["loadSession"] == true =>
            {
                // The reload replays history as updates; it is already in the event log.
                match load_session(conn, rx, opening.load_params(&old, workdir), &old).await {
                    Ok(r) => {
                        resumed = Some(broke);
                        r
                    }
                    Err(_) => new_session(conn, rx, workdir, opening).await?,
                }
            }
            Some(SessionResume::Followup { from, session: old }) => {
                let unloaded = if brought == Brought::Left {
                    Some(Fallback::OtherAgent)
                } else if self.session_too_full(run, &old).is_some() {
                    Some(Fallback::ContextOverLimit)
                } else if conn.capabilities["loadSession"] != true {
                    Some(Fallback::Unsupported)
                } else {
                    None
                };
                match unloaded {
                    Some(why) => {
                        continuation = Some(Continuation::new_session(&from, Some(&old), why));
                        new_session(conn, rx, workdir, opening).await?
                    }
                    None => match load_session(conn, rx, opening.load_params(&old, workdir), &old).await {
                        Ok(r) => {
                            followup_from = Some(from.clone());
                            continuation = Some(Continuation::loaded(&from, &old));
                            r
                        }
                        Err(_) => {
                            continuation = Some(Continuation::new_session(&from, Some(&old), Fallback::LoadFailed));
                            new_session(conn, rx, workdir, opening).await?
                        }
                    },
                }
            }
            Some(SessionResume::Missing { from }) => {
                continuation = Some(Continuation::new_session(&from, None, Fallback::NoSession));
                new_session(conn, rx, workdir, opening).await?
            }
            _ => new_session(conn, rx, workdir, opening).await?,
        };
        let handed_over = broke_off && resumed.is_none() && brought != Brought::Stayed;
        Ok(Opened { session, resumed, handed_over, followup_from, continuation, brought })
    }

    /// Last non-empty ACP `sessionId` that `member`, who does `subtask` now, opened for it in this
    /// run; the sessions of someone who had it before are not theirs to go back into.
    pub fn last_subtask_session(&self, run_id: &str, subtask: &str, member: &str) -> Option<String> {
        let member = Actor::of(member);
        janus_base::config::logged(
            self.k.db.events_of(run_id, EventKind::AttemptStarted, 0),
            "reading a subtask's last session",
        )?
        .into_iter()
        .rev()
        .filter(|e| e.subtask.as_deref() == Some(subtask) && e.to().as_ref() == Some(&member))
        .find_map(|e| e.data?["session"].as_str().filter(|s| !s.is_empty()).map(str::to_owned))
    }

    /// The latest context snapshot of ACP session `sid` in the run that gives both the used tokens
    /// and the window, if any.
    pub fn session_context(&self, run: &Run, sid: &str) -> Option<Context> {
        self.usage(run).sessions_of(sid).rev().map(|s| s.context).find(|c| c.ratio().is_some())
    }

    /// The context ratio of session `sid` when it is too full to continue in (over
    /// `CONTINUE_CONTEXT_LIMIT`): a follow-up there would start with little room left.
    pub fn session_too_full(&self, run: &Run, sid: &str) -> Option<f64> {
        self.session_context(run, sid).and_then(|c| c.ratio()).filter(|r| *r > CONTINUE_CONTEXT_LIMIT)
    }
}
