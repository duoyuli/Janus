//! One prompt turn in an ACP session: streaming its updates into events. What the person does to
//! the turn is in `steering`, the agent's requests in `requests`, the files it edited in `edits`.

use crate::Sessions;
use crate::acp::client::{AcpConn, Incoming};
use crate::subagents::Heard;
use crate::watch::CallsOut;
use crate::*;
use crate::{background, open::*, requests::*, steering::Steered};
use anyhow::{Result, bail};
use janus_agents::kinds::background::OwnTurn;
use janus_agents::kinds::subagents::News;
use janus_base::lang::Lang;
use janus_base::paths::Written;
use janus_base::text::clip;
use janus_base::util::now_ms;
use janus_base::zh;
use janus_model::pending::command_text;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::ev;
use janus_model::session::delivery::PromptChannel;
use janus_model::session::goal_settle::GoalState;
use janus_model::session::now::InCall;
use janus_model::session::status::*;
use janus_model::tools::CallEnd;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// How long a request Janus answers in the session loop may hold it up: a steered message (after
/// which Janus stops waiting and the message stands as possibly read, `Config::steer_timeout`),
/// clearing a goal.
pub const STEER_TIMEOUT: Duration = Duration::from_secs(15);

/// How long an agent's text may sit unshown after its last chunk.
pub(crate) const MESSAGE_QUIET: Duration = Duration::from_secs(1);

/// What a turn has streamed so far, and where following an active goal stands.
struct Streaming<'t> {
    turn: &'t mut crate::acp::updates::Turn,
    /// What the agent has said in the turn, and how much of it is already shown.
    out: String,
    flushed: usize,
    /// Goal mode: the prompt has returned but the agent's goal is still active, so the agent
    /// keeps working in further turns of its own; the session is followed until it settles.
    following: bool,
    /// A goal that does not settle by itself: when the session last moved, how many times Janus has
    /// asked the lead since it last got anywhere (`moved_on`), and the last ask not answered yet.
    heard: tokio::time::Instant,
    asks: u8,
    asked: Option<Asked>,
    /// Where what the agent has said since its last tool call, or since it was last spoken to,
    /// starts in `out`.
    said_from: usize,
    /// Work on the holder's board was open when last looked at (`Holder::work_open`).
    work_open: bool,
    /// Why the turn failed, for an agent that says so before it ends the turn as any other
    /// (`Profile::turn_failed`).
    failed: Option<String>,
    /// The turn is the agent's own, with no prompt to wait for, and once it is over, whether it was done.
    own: bool,
    own_over: Option<bool>,
    /// Its words were the last of it: no call since.
    spoke: bool,
    sid: &'t str,
    /// What its agent asked and waits for.
    requests: Requests<'t>,
}

/// Janus asked the lead whether its goal is done.
struct Asked {
    /// Where its reply starts in `Streaming::out`.
    from: usize,
    at: tokio::time::Instant,
}

/// The mode the member's session opened in is not among the options its agent reports anew.
pub(crate) fn add_members_mode<H: Holder + ?Sized>(h: &H, ctx: &Ctx<'_>, options: &mut Value) {
    if let Some(m) = h.hub().member(ctx.member) {
        janus_agents::session_options::add_opening_mode(options, m.kind, &m.session);
    }
}

impl Streaming<'_> {
    /// All it has said in the turn is so far the notice that its account has to be verified: held back,
    /// since that is how the turn fails if nothing follows (`Profile::account_notice`).
    fn notice(&self, conn: &AcpConn) -> bool {
        self.flushed == 0 && conn.kind.profile().answered(&self.out).is_err()
    }

    /// When its own turn, which has no name, is over (`background::quiet_end`). Stopped, it waits for no call, which
    /// may never come back. An agent that names its turns (`named`) is in none once its request is answered: what
    /// the person wants next does not wait for quiet.
    fn own_end(&self, named: bool, c: Option<&Control>) -> Option<tokio::time::Instant> {
        if !self.own || !self.requests.is_empty() {
            return None;
        }
        let stopped = c.is_some_and(|c| c.interrupted);
        if named && (stopped || c.is_some_and(|c| c.has_queued() || c.goal.is_some())) {
            return Some(tokio::time::Instant::now());
        }
        crate::background::quiet_end(self.heard, self.spoke || stopped, !stopped && !self.turn.tools.is_empty())
    }

    /// The lead got somewhere since Janus last asked: quiet again, it is asked anew.
    fn moved_on(&mut self) {
        self.asks = 0;
        self.heard = tokio::time::Instant::now();
    }

    /// The lead confirms its goal in what it last said: the report it gives with it.
    fn confirmed(&self) -> Option<&str> {
        janus_model::session::goal_settle::confirmed(&self.out[self.said_from..])
    }
}

/// What opens a turn: words sent to the agent, or the agent itself, with what it sent of it so far.
enum Opens<'a> {
    Prompt(&'a str),
    Agent(Option<Incoming>),
}

/// The agent's answer to a prompt, which ends its turn.
type Answer = std::pin::Pin<Box<dyn Future<Output = Result<Value>> + Send>>;

/// What the person has for a running turn.
enum Told<'h> {
    Answer(Result<Box<(Requested<'h>, Decision)>>),
    Command(Option<Steer>),
}

/// What one wake-up of a streaming turn leads to.
enum Next {
    /// Go on waiting.
    Wait,
    /// Send this as a new prompt, and wait for it.
    Send(String),
    /// Wait on no prompt: the agent's goal is active, so its own further turns are followed.
    Follow,
    /// The turn is over, with this reply.
    Done(String),
}

impl Sessions {
    /// Stream one prompt turn: bridge ACP updates into events, route permission requests to the user,
    /// and apply what the person does in the session (steer, interrupt, take over) while the turn runs.
    pub async fn stream_prompt<H: Holder + ?Sized>(
        &self,
        h: &H,
        session: &mut PromptSession<'_>,
        text: &str,
        ctx: &Ctx<'_>,
        ctl: Option<&mut Control>,
    ) -> Result<String> {
        self.stream(h, session, Opens::Prompt(text), ctx, ctl).await
    }

    /// Stream a turn the agent began by itself, `first` being what it sent of it so far.
    pub(crate) async fn stream_own_turn<H: Holder + ?Sized>(
        &self,
        h: &H,
        session: &mut PromptSession<'_>,
        first: Option<Incoming>,
        ctx: &Ctx<'_>,
        ctl: &mut Control,
    ) -> Result<String> {
        let out = self.stream(h, session, Opens::Agent(first), ctx, Some(ctl)).await;
        self.own_turn_over(h);
        out
    }

    async fn stream<H: Holder + ?Sized>(
        &self,
        h: &H,
        session: &mut PromptSession<'_>,
        opens: Opens<'_>,
        ctx: &Ctx<'_>,
        ctl: Option<&mut Control>,
    ) -> Result<String> {
        let mut turn = crate::acp::updates::Turn::default();
        let started = now_ms();
        let out = self.stream_turn(h, session, opens, ctx, ctl, &mut turn).await;
        self.retry_over(h, &mut turn, ctx);
        self.end_compactions(h, &mut turn.compactions, ctx);
        self.end_calls(h, &mut turn, ctx);
        self.record_context(h, &mut turn, ctx);
        if let Ok(text) = &out {
            self.turn_answered(h, ctx, started, text);
        }
        out
    }

    async fn stream_turn<H: Holder + ?Sized>(
        &self,
        h: &H,
        session: &mut PromptSession<'_>,
        opens: Opens<'_>,
        ctx: &Ctx<'_>,
        mut ctl: Option<&mut Control>,
        turn: &mut crate::acp::updates::Turn,
    ) -> Result<String> {
        let (conn, sid) = (session.conn, session.sid);
        // A turn takes as long as the work does: no ACP request timeout. A session that stops
        // showing signs of work is reported by the watchdog, and the lead or the person decides.
        // The prompt goes out here, before the loop first waits on it: a message the person sent
        // while the session opened is steered right away, and must reach the agent after the
        // prompt it joins, not as a steer into an idle session that the agent turns down.
        let send = |text: &str| -> Answer {
            let params = json!({ "sessionId": sid, "prompt": self.prompt_blocks(h, conn, text) });
            Box::pin(conn.send_request("session/prompt", params, None))
        };
        h.before_prompt(ctx).await;
        let (mut prompt, own, first) = match opens {
            Opens::Prompt(text) => (send(text), false, None),
            Opens::Agent(first) => (Box::pin(std::future::pending()) as Answer, true, first),
        };
        let mut s = Streaming {
            turn,
            out: String::new(),
            flushed: 0,
            following: false,
            heard: tokio::time::Instant::now(),
            asks: 0,
            asked: None,
            said_from: 0,
            work_open: false,
            failed: None,
            own,
            own_over: None,
            spoke: false,
            sid,
            requests: Requests::default(),
        };
        // However the turn ends, the app drops what it previewed of it.
        let _live_end = LiveEnd { sessions: self, h, ctx };
        let _tokens_end = self.tokens_turn(h, ctx, conn.kind, sid);
        let out: Result<String> = async {
        if let Some(first) = first {
            self.incoming(h, session, Some(first), ctx, &mut s).await?;
        }
        loop {
            if s.own && s.own_over.is_some() {
                return Ok(self.own_turn_done(h, conn, ctx, &mut ctl, &mut s));
            }
            let held = ctl.as_deref().is_some_and(Control::held_by_person) || !s.requests.is_empty();
            let (look, quiet_goal) = self.look_at_goal(h, conn, ctx, held, &mut s);
            let look = until(look);
            let named = conn.background.is_some_and(|b| b.own_turn == OwnTurn::Told);
            let own_end = until(s.own_end(named, ctl.as_deref()).filter(|_| self.own_turn_unnamed(h)));
            // Text the agent has said is shown once it stops talking for a moment, not only at its
            // next tool call: an agent may say what it is about to do, then write a long file for minutes.
            let notice = s.notice(conn);
            let unshown = (s.out.len() > s.flushed && !notice) || !s.turn.thought.is_empty();
            let quiet = until(unshown.then(|| tokio::time::Instant::now() + MESSAGE_QUIET));
            let live_tick = until(crate::live::live_due(s.turn));
            let background_tick = until(self.background_due(h));
            // An answer goes ahead of what was said with it, which is to join the turn that goes on.
            let told = async {
                tokio::select! {
                    biased;
                    answer = s.requests.answered() => Told::Answer(answer.map(Box::new)),
                    cmd = next_steer(&mut ctl) => Told::Command(cmd),
                }
            };
            let next = tokio::select! {
                _ = live_tick => {
                    let said = if notice { "" } else { &s.out[s.flushed..] };
                    self.live_frame(h, ctx, said, s.turn);
                    Next::Wait
                }
                _ = background_tick => {
                    self.look_at_background(h, ctx);
                    Next::Wait
                }
                _ = own_end => Next::Done(self.own_turn_done(h, conn, ctx, &mut ctl, &mut s)),
                // Looked at anew: its board may have gone to work since the wait began, which nothing here tells.
                _ = look => match quiet_goal && self.look_at_goal(h, conn, ctx, held, &mut s).1 {
                    true => self.settle_goal(h, conn, ctx, sid, &mut s).await?,
                    false => Next::Wait,
                },
                _ = quiet => {
                    self.flush_said(h, conn, &mut s, ctx);
                    Next::Wait
                }
                res = &mut prompt, if !s.following && !s.own => self.prompt_returned(h, session, ctx, &mut ctl, &mut s, res?).await?,
                told = told => match told {
                    Told::Answer(answer) => {
                        let (request, decision) = *answer?;
                        let (id, reply) = self.reply_to(h, ctl.as_deref_mut(), ctx, request, decision);
                        conn.respond(id, reply).await?;
                        // The quiet was the wait's.
                        s.heard = tokio::time::Instant::now();
                        match ctl.as_deref_mut().filter(|_| s.requests.is_empty()) {
                            // What waited for the answer.
                            Some(c) => self.steered_while_following(h, c, ctx, &mut s),
                            None => Next::Wait,
                        }
                    }
                    Told::Command(cmd) => {
                        let Some(c) = ctl.as_deref_mut() else { continue };
                        // The attempt's sender only goes away when the run is cancelled.
                        let Some(cmd) = cmd else { return Err(Cancelled.into()) };
                        // What it said before is ahead of what the person does now.
                        self.flush_said(h, conn, &mut s, ctx);
                        if !s.requests.is_empty() {
                            self.steer_while_asking(h, (conn, sid), &mut s.requests, c, cmd, ctx).await?;
                            if !s.requests.is_empty() {
                                continue;
                            }
                        } else {
                            self.steer_turn(h, conn, sid, c, cmd, ctx).await?;
                        }
                        // What it says from here on answers this.
                        s.said_from = s.out.len();
                        s.moved_on();
                        self.steered_while_following(h, c, ctx, &mut s)
                    }
                },
                msg = session.rx.recv() => self.incoming(h, session, msg, ctx, &mut s).await?,
            };
            match next {
                Next::Wait => {}
                Next::Send(text) => {
                    h.before_prompt(ctx).await;
                    prompt = send(&text);
                    s.following = false;
                    s.said_from = s.out.len();
                }
                Next::Follow => s.following = true,
                Next::Done(out) => return Ok(out),
            }
        }
        }
        .await;
        // A turn that broke off still records what the agent had said and done by then: a retry
        // that got somewhere is not taken for one that did nothing.
        if out.is_err() {
            while let Ok(msg) = session.rx.try_recv() {
                if let Incoming::Notification { method, params } = msg {
                    self.arrived(h, conn, &method, &params, ctx, &mut s);
                }
            }
            self.flush_said(h, conn, &mut s, ctx);
        }
        self.requests_over(h, conn, &mut s.requests, ctl, ctx, &out).await;
        out
    }

    /// An update the agent sent, into the turn.
    fn arrived<H: Holder + ?Sized>(
        &self,
        h: &H,
        conn: &Arc<AcpConn>,
        method: &str,
        params: &Value,
        ctx: &Ctx<'_>,
        s: &mut Streaming<'_>,
    ) {
        self.tokens_said(h, conn.kind, s.sid, (method, params), ctx);
        let whole;
        let params = match s.turn.subagents.hear(conn.kind, s.sid, method, params) {
            Heard::Own => params,
            Heard::Nothing => return,
            Heard::Failed(call) => {
                whole = call;
                &whole
            }
            Heard::Of(news) => {
                // What it said before it handed out the work is a piece of its own, as before any call.
                if matches!(news, News::Began(_)) {
                    self.flush_said(h, conn, s, ctx);
                }
                s.turn.subagents.out = self.subagent_news(h, ctx, conn, s.sid, news);
                return;
            }
        };
        match self.heard_of_background(h, conn, (method, params), ctx, Some(&*s.turn)) {
            background::Heard::Pass => {}
            background::Heard::Taken => return,
            background::Heard::TurnOver { done, answer } => {
                // In a turn of the person's, what it said in its own is a piece apart.
                self.flush_said(h, conn, s, ctx);
                // What it used is on record call by call; its sum has what it did not say so, and its cost.
                if s.own {
                    self.prompt_tokens(h, conn.kind, s.sid, &answer, ctx);
                }
                s.own_over = Some(done);
                return;
            }
        }
        if let Some(said) = crate::compaction::said(conn.kind, s.sid, (method, params)) {
            // What it said before stands above it.
            self.flush_said(h, conn, s, ctx);
            return self.compacting(h, said, &mut s.turn.compactions, ctx);
        }
        if method != "session/update" {
            return;
        }
        let u = &params["update"];
        if let Some(retrying) = conn.kind.profile().retrying.and_then(|read| read(u)) {
            return self.retrying(h, retrying, s.turn, ctx);
        }
        if let Some(why) = conn.kind.profile().turn_failed.and_then(|read| read(u)) {
            s.failed = Some(self.redacted(h, &why, ctx));
            return;
        }
        let plan = conn.kind.profile().plan_call.and_then(|read| read(u));
        if plan.is_some() && u["sessionUpdate"] == "tool_call" {
            // What it said before the call is a piece of its own, as before any other call.
            self.flush_said(h, conn, s, ctx);
        }
        self.on_update(h, plan.as_ref().unwrap_or(u), &mut s.out, &mut s.flushed, s.turn, ctx);
        match u["sessionUpdate"].as_str() {
            Some("agent_message_chunk") => s.spoke = true,
            Some("agent_thought_chunk" | "tool_call") => s.spoke = false,
            _ => {}
        }
        if u["sessionUpdate"] == "tool_call" {
            s.said_from = s.out.len();
            // At work in a turn of its own. What it does in answer to an ask counts once it took a
            // while (`prompt_returned`), or a lead that only looks around would be asked forever.
            if s.following && !crate::calls::janus_own(u) {
                s.moved_on();
            }
        }
        self.show_background(h, ctx, s.turn);
    }

    /// The agent's own turn is over: what it said goes on record, and the conversation goes on.
    fn own_turn_done<H: Holder + ?Sized>(
        &self,
        h: &H,
        conn: &AcpConn,
        ctx: &Ctx<'_>,
        ctl: &mut Option<&mut Control>,
        s: &mut Streaming<'_>,
    ) -> String {
        self.flush_said(h, conn, s, ctx);
        let interrupted = ctl.as_mut().is_some_and(|c| std::mem::take(&mut c.interrupted));
        if s.own_over == Some(false) && !interrupted {
            self.own_turn_failed(h, ctx);
        }
        std::mem::take(&mut s.out)
    }

    /// The prompt came back: answer what arrived with it, then end the turn, or, in goal mode,
    /// follow the agent's own further turns.
    async fn prompt_returned<H: Holder + ?Sized>(
        &self,
        h: &H,
        session: &mut PromptSession<'_>,
        ctx: &Ctx<'_>,
        ctl: &mut Option<&mut Control>,
        s: &mut Streaming<'_>,
        res: Value,
    ) -> Result<Next> {
        let (conn, sid) = (session.conn, session.sid);
        // Updates that arrived with the response; a request among them still gets an answer.
        while let Ok(msg) = session.rx.try_recv() {
            match msg {
                Incoming::Notification { method, params } => self.arrived(h, conn, &method, &params, ctx, s),
                Incoming::Request { id, method, .. } => {
                    if is_user_request(&method) {
                        conn.respond(id, cancelled_reply(&method)).await?;
                    } else {
                        conn.respond_error(id, "janus does not implement this client method").await?;
                    }
                }
                Incoming::Closed => break,
            }
        }
        self.flush_said(h, conn, s, ctx);
        self.prompt_tokens(h, conn.kind, sid, &res, ctx);
        if let Some(why) = crate::acp::updates::stopped_short(&res) {
            self.show(h, why, ctx);
        }
        if h.hub().st.lock().unwrap().stopped() {
            return Err(Cancelled.into());
        }
        let interrupted = ctl.as_mut().is_some_and(|c| std::mem::take(&mut c.interrupted));
        if s.flushed == 0 {
            conn.kind.profile().answered(&s.out)?;
        }
        if let Some(why) = s.failed.take().filter(|_| !interrupted) {
            bail!(why);
        }
        s.heard = tokio::time::Instant::now();
        // The lead answered Janus's ask: a confirmation ends the goal here, unless it went on to do more
        // and said something else of it.
        if let Some(asked) = s.asked.take() {
            let last = &s.out[s.said_from.max(asked.from)..];
            let reply = if last.trim().is_empty() { &s.out[asked.from..] } else { last };
            let confirmed = janus_model::session::goal_settle::confirmed(reply).map(str::to_string);
            if let Some(report) = confirmed {
                return Ok(self.end_goal(h, conn, sid, report, s.out[..asked.from].to_string()).await);
            }
            if asked.at.elapsed() >= self.cfg.stall_after {
                s.moved_on();
            }
        }
        if res["stopReason"] == "cancelled" && !interrupted && !s.requests.refused {
            // Nobody asked for this: the agent stopped on its own. Retry it like any failure.
            bail!("Agent 自行以 cancelled 结束了这一轮");
        }
        if goal_active(h, ctx) && !interrupted {
            // What is still queued (the messages after a slash command that just ran as a turn of
            // its own) goes in now, not when the goal settles.
            if let Some(c) =
                ctl.as_deref_mut().filter(|c| !c.held_by_person() && c.has_queued() && s.requests.is_empty())
            {
                return Ok(Next::Send(self.queued_while_following(h, c, ctx)));
            }
            return Ok(Next::Follow);
        }
        Ok(Next::Done(std::mem::take(&mut s.out)))
    }

    /// When to look at the lead's goal next, and whether it has been quiet for long enough by then
    /// to settle it (`settle_goal`); otherwise the look only sees whether its board came to rest,
    /// which nothing in the session tells. A lead waiting for its board in its own way is quiet on
    /// purpose, and so is one held by the person or at work in a call; one whose turn has not
    /// returned may still be thinking, or sleep, so it is left alone for longer, and while its
    /// board is at work altogether.
    fn look_at_goal<H: Holder + ?Sized>(
        &self,
        h: &H,
        conn: &AcpConn,
        ctx: &Ctx<'_>,
        held: bool,
        s: &mut Streaming<'_>,
    ) -> (Option<tokio::time::Instant>, bool) {
        if ctx.subtask.is_some() || s.own || !(s.following || goal_active(h, ctx)) {
            return (None, false);
        }
        let calls = s.turn.calls_out(|c| h.sleeps_in(ctx, c));
        let asleep = calls == CallsOut::Sleep;
        let open = if asleep { h.wakes_sleeper() } else { h.work_open() };
        if std::mem::replace(&mut s.work_open, open) && !open {
            match asleep {
                // Its board is no further for it: the quiet starts now, the asks go on counting.
                true => s.heard = tokio::time::Instant::now(),
                false => s.moved_on(),
            }
        }
        let waits = held || calls == CallsOut::Work || if s.following && !asleep { h.waits_for_board() } else { open };
        // Without steering nobody can tell whether a turn still runs, and it is not asked in it.
        let asks = s.asks < janus_model::session::goal_settle::ASKS && (s.following || conn.steering);
        let settles = !waits && (asks || s.confirmed().is_some());
        let quiet = if s.following { self.cfg.goal_settle } else { self.cfg.goal_settle * 2 };
        match settles {
            true => (Some(s.heard + quiet), true),
            false => (Some(tokio::time::Instant::now() + self.cfg.goal_settle), false),
        }
    }

    /// The lead's session is quiet with its goal still active. One that said it is done, in whichever
    /// turn, gets its goal ended; any other is asked. A lead whose turn never returned is asked in
    /// that turn; when the agent says there is none, the ask is a prompt of its own.
    async fn settle_goal<H: Holder + ?Sized>(
        &self,
        h: &H,
        conn: &AcpConn,
        ctx: &Ctx<'_>,
        sid: &str,
        s: &mut Streaming<'_>,
    ) -> Result<Next> {
        use janus_model::session::goal_settle::{ask, nudge};
        if let Some(report) = s.confirmed().map(str::to_string) {
            self.flush_said(h, conn, s, ctx);
            if !s.following {
                conn.notify("session/cancel", json!({ "sessionId": sid })).await?;
            }
            return Ok(self.end_goal(h, conn, sid, report, s.out[..s.said_from].to_string()).await);
        }
        s.asks += 1;
        let lang = h.hub().lang;
        let (text, steered) = match s.following {
            true => (ask(lang), Steered::Idle),
            false => (nudge(lang), self.steer_into_turn(h, conn, sid, &nudge(lang)).await),
        };
        // What it said before is a message of its own, ahead of the ask.
        self.flush_said(h, conn, s, ctx);
        self.record_session_prompt(h, ctx, sid, PromptChannel::GoalCheck, &text);
        s.heard = tokio::time::Instant::now();
        s.said_from = s.out.len();
        s.asked = Some(Asked { from: s.out.len(), at: s.heard });
        Ok(match steered {
            Steered::Idle => Next::Send(text),
            Steered::Injected | Steered::Refused | Steered::Unsure => Next::Wait,
        })
    }

    /// End the goal the lead confirmed with `report`; confirmed with nothing more, what it said
    /// `before` is the turn's text.
    async fn end_goal<H: Holder + ?Sized>(
        &self,
        h: &H,
        conn: &AcpConn,
        sid: &str,
        report: String,
        before: String,
    ) -> Next {
        let clear = json!({ "sessionId": sid, "action": "clear" });
        let _ = conn.send_request("_session/goal", clear, Some(STEER_TIMEOUT)).await;
        h.hub().st.lock().unwrap().main.set_goal_active(false);
        self.emit(
            h,
            ev(EventKind::GoalStatus, Actor::Janus, "负责人确认目标已完成，Janus 结束了目标")
                .data(json!({ "status": null, "by": "janus" })),
        );
        Next::Done(if report.is_empty() { before } else { report })
    }

    /// After the person's command, while following an active goal there is no prompt in flight to
    /// wait for: a new goal goes in now, as the prompt it is (and the turn follows it as before),
    /// and so does what could not join the agent's own turn, instead of waiting until the goal
    /// settles.
    fn steered_while_following<H: Holder + ?Sized>(
        &self,
        h: &H,
        c: &mut Control,
        ctx: &Ctx<'_>,
        s: &mut Streaming<'_>,
    ) -> Next {
        if !s.following || c.held_by_person() {
            return Next::Wait;
        }
        if let Some(g) = c.goal.take() {
            c.interrupted = false;
            let next = self.take_goal(h, ctx, g);
            self.flush_message(h, &s.out, &mut s.flushed, ctx);
            return Next::Send(next);
        }
        if c.has_queued() {
            let next = self.queued_while_following(h, c, ctx);
            self.flush_message(h, &s.out, &mut s.flushed, ctx);
            return Next::Send(next);
        }
        Next::Wait
    }

    /// The queued messages, taken to go in now while the agent's goal is still active.
    fn queued_while_following<H: Holder + ?Sized>(&self, h: &H, c: &mut Control, ctx: &Ctx<'_>) -> String {
        self.take_queued(h, c, ctx, |n| zh!("目标仍在进行，把 {n} 条消息立即发给 {}", ctx.member)).into_text()
    }

    /// What the agent sent while the turn runs: an update (which, once a followed goal has
    /// settled, ends the turn), or a request, put in front of the person when it is theirs.
    async fn incoming<'h, H: Holder + ?Sized>(
        &self,
        h: &'h H,
        session: &mut PromptSession<'_>,
        msg: Option<Incoming>,
        ctx: &Ctx<'_>,
        s: &mut Streaming<'h>,
    ) -> Result<Next> {
        let conn = session.conn;
        match msg {
            None | Some(Incoming::Closed) => bail!("Agent 进程意外退出"),
            Some(Incoming::Notification { method, params }) => {
                s.heard = tokio::time::Instant::now();
                self.arrived(h, conn, &method, &params, ctx, s);
                if s.following && !goal_active(h, ctx) {
                    self.flush_said(h, conn, s, ctx);
                    return Ok(Next::Done(std::mem::take(&mut s.out)));
                }
            }
            Some(Incoming::Request { id, method, params }) => {
                let plan = conn.kind.profile().plan_review.and_then(|read| read(&method, &params));
                if plan.is_some() || is_user_request(&method) {
                    // What it said before asking is ahead of the request.
                    self.flush_said(h, conn, s, ctx);
                    let request = AgentRequest { id, method, params, plan };
                    self.user_request(h, (conn, s.sid), request, ctx, &mut s.requests).await?;
                } else {
                    conn.respond_error(id, "janus does not implement this client method").await?;
                }
            }
        }
        Ok(Next::Wait)
    }

    /// Show what the agent thought and said since it was last shown.
    fn flush_said<H: Holder + ?Sized>(&self, h: &H, conn: &AcpConn, s: &mut Streaming<'_>, ctx: &Ctx<'_>) {
        self.flush_thought(h, &mut s.turn.thought, ctx);
        if !s.notice(conn) {
            self.flush_message(h, &s.out, &mut s.flushed, ctx);
        }
    }

    /// Update `u` may write at another piece than the one not shown yet: that one goes on record first, so the
    /// record has thoughts and messages as they came. A message right after another stands apart from it, as
    /// in the agent's own interface.
    fn piece<H: Holder + ?Sized>(
        &self,
        h: &H,
        u: &Value,
        out: &mut String,
        flushed: &mut usize,
        turn: &mut crate::acp::updates::Turn,
        ctx: &Ctx<'_>,
    ) {
        let Some(piece) = crate::acp::updates::Piece::of(u) else { return };
        let Some(before) = turn.piece.replace(piece.clone()).filter(|before| *before != piece) else { return };
        self.flush_thought(h, &mut turn.thought, ctx);
        self.flush_message(h, out, flushed, ctx);
        if !before.thought && !piece.thought && !out.ends_with("\n\n") {
            out.push_str("\n\n");
        }
    }

    /// Agent text since the last tool call becomes one `member.message` event, so the session reads like a chat.
    /// Text streams in pieces; each piece keeps its own whitespace, so pieces joined back
    /// together (the app's bubble, the lead's summary) are the text the agent wrote, code blocks
    /// and line breaks included. Kept whole: only the event's one-line text is cut.
    pub(crate) fn flush_message<H: Holder + ?Sized>(&self, h: &H, out: &str, flushed: &mut usize, ctx: &Ctx<'_>) {
        let raw = &out[*flushed..];
        *flushed = out.len();
        if raw.trim().is_empty() {
            return;
        }
        let e = ev(EventKind::MemberMessage, Actor::of(ctx.member), clip(raw.trim(), 80))
            .data(json!({ "text": raw }))
            .scope(ctx.subtask, ctx.attempt);
        self.emit(h, e);
    }

    pub fn on_update<H: Holder + ?Sized>(
        &self,
        h: &H,
        u: &Value,
        out: &mut String,
        flushed: &mut usize,
        turn: &mut crate::acp::updates::Turn,
        ctx: &Ctx<'_>,
    ) {
        // Any update from the session (a chunk of text or thought, a tool's progress) is a sign of work.
        let key = ctx.session();
        let n = ctx.attempt.unwrap_or(0);
        let quiet = h.hub().with_watch(&key, n, |w| {
            w.last_ms = now_ms();
            std::mem::take(&mut w.idle_noticed)
        });
        // The board (or, for the lead, the person) stops seeing the stall once the agent moves again.
        if quiet == Some(true) {
            match ctx.subtask {
                Some(subtask) => self.emit(
                    h,
                    ev(EventKind::SubtaskStalled, Actor::Janus, format!("{subtask} 又有动静了"))
                        .subtask(subtask)
                        .attempt(n)
                        .to(Actor::Lead)
                        .data(json!({ "reason": "idle", "resolved": true })),
                ),
                None => self.emit(
                    h,
                    ev(EventKind::LeadStalled, Actor::Janus, "负责人又有动静了")
                        .to(Actor::User)
                        .data(json!({ "reason": "idle", "resolved": true })),
                ),
            };
        }
        // Its model answered.
        if matches!(
            u["sessionUpdate"].as_str(),
            Some("agent_message_chunk" | "agent_thought_chunk" | "tool_call" | "tool_call_update" | "plan")
        ) {
            self.retry_over(h, turn, ctx);
        }
        // The /goal state, { objective, status } or null once cleared, where the lead's kind
        // reports it.
        let goal_meta = ctx.goal.and_then(|g| g.report(u));
        if matches!(u["sessionUpdate"].as_str(), Some("agent_message_chunk" | "agent_thought_chunk")) {
            turn.live_said = true;
        }
        match u["sessionUpdate"].as_str().unwrap_or("") {
            _ if goal_meta.is_some() => {
                let goal = goal_meta.unwrap();
                let status = goal["status"].as_str();
                let state = GoalState::of(status);
                h.hub().st.lock().unwrap().main.set_goal_active(state == GoalState::Active);
                self.emit(
                    h,
                    ev(EventKind::GoalStatus, Actor::of(ctx.member), state.text(Lang::Zh))
                        .data(json!({ "status": status, "objective": goal["objective"] })),
                );
            }
            "agent_message_chunk" => {
                self.piece(h, u, out, flushed, turn, ctx);
                if let Some(t) = u["content"]["text"].as_str() {
                    out.push_str(t);
                }
                h.hub().with_watch(&key, n, |w| {
                    w.phase = MemberStatus::Thinking;
                    w.last_tool.clear();
                });
            }
            "tool_call" | "tool_call_update" => {
                let first = u["sessionUpdate"] == "tool_call";
                if first {
                    self.flush_thought(h, &mut turn.thought, ctx);
                    self.flush_message(h, out, flushed, ctx);
                    turn.piece = None;
                }
                let id = u["toolCallId"].as_str().unwrap_or("").to_string();
                turn.started.entry(id.clone()).or_insert_with(now_ms);
                let entry = turn.tools.entry(id.clone()).or_insert_with(|| json!({}));
                crate::acp::updates::merge_call(entry, u);
                let ended = crate::calls::ended(entry);
                let title = entry["title"].as_str().unwrap_or("工具调用").to_string();
                let phase = MemberStatus::of_call(entry["kind"].as_str().unwrap_or(""), &title);
                // A call still running is shown at once, like in the agent's own interface; its
                // finished record (`tool.call`, same `callId`) replaces it.
                if first && ended.is_none() {
                    let input = summarize_input(&entry["rawInput"], &title);
                    let data = crate::acp::updates::tool_started(&id, entry, &input, &own_server(h, ctx));
                    let e = ev(EventKind::ToolStarted, Actor::of(ctx.member), clip(&title, 80))
                        .data(data)
                        .scope(ctx.subtask, ctx.attempt);
                    self.emit(h, e);
                }
                if let Some(status) = ended.map(|end| self.call_end(h, &id, entry, end)) {
                    turn.live_tools.remove(&id);
                    self.out_of_call(h, Some(&id), ctx);
                    let entry = turn.tools.remove(&id).unwrap();
                    if turn.tools.is_empty() {
                        h.hub().with_watch(&key, n, |w| {
                            w.phase = MemberStatus::Thinking;
                            w.last_tool = clip(&title, 60);
                        });
                    }
                    self.note_calls_out(h, turn, ctx);
                    let ms = turn.started.remove(&id).map(|at| now_ms() - at);
                    let (seq, edited) = self.record_call(h, &id, &entry, status, ms, ctx);
                    if status == CallEnd::Completed {
                        self.record_skill_reads(h, &entry, &mut turn.skills_read, ctx);
                    }
                    self.heed_computer_use(h, &entry, status, ctx);
                    h.call_ended(ctx, &entry, &edited, seq);
                } else {
                    let own = crate::calls::echoes(entry, &own_server(h, ctx));
                    turn.live_tools.insert(id.clone());
                    h.hub().with_watch(&key, n, |w| {
                        w.phase = phase;
                        w.last_tool = clip(&title, 60);
                    });
                    self.note_calls_out(h, turn, ctx);
                    // Where the agent is in a call to Janus's own tools, Janus's record of it says.
                    if !own {
                        self.in_call(h, InCall { id, phase, title: clip(&title, 80) }, turn, ctx);
                    }
                }
            }
            "available_commands_update" => self.record_commands(h, u, ctx),
            "usage_update" => self.context_said(h, u, turn, ctx),
            _ => {
                self.piece(h, u, out, flushed, turn, ctx);
                if let Some(mut shown) = crate::acp::updates::event_for(u, turn) {
                    // A line of the conversation: what was said before it is ahead of it.
                    if matches!(shown.0, EventKind::SessionNotice | EventKind::SessionControl) {
                        self.flush_thought(h, &mut turn.thought, ctx);
                        self.flush_message(h, out, flushed, ctx);
                    }
                    if shown.0 == EventKind::SessionControls {
                        add_members_mode(h, ctx, &mut shown.2);
                    }
                    self.show(h, shown, ctx);
                }
            }
        }
    }

    /// The agent tries a failed model request again: on record once per try. No sign of work: it got no
    /// answer from its model, so a session that does nothing else for long is stalled.
    fn retrying<H: Holder + ?Sized>(
        &self,
        h: &H,
        mut now: janus_agents::kinds::Retrying,
        turn: &mut crate::acp::updates::Turn,
        ctx: &Ctx<'_>,
    ) {
        if turn.retrying.as_ref() == Some(&now) {
            return;
        }
        turn.retrying = Some(now.clone());
        now.reason = self.redacted(h, &now.reason, ctx);
        let agent = h.hub().member(ctx.member).map(|m| m.agent_name.clone()).unwrap_or_default();
        h.hub().with_watch(&ctx.session(), ctx.attempt.unwrap_or(0), |w| w.retrying = Some(now.reason.clone()));
        let data = json!({ "step": now.step, "reason": now.reason, "agentName": agent });
        self.show(h, (EventKind::SessionRetrying, clip(&format!("正在重试：{}", now.reason), 200), data), ctx);
    }

    /// `said`, an error of the member's agent, without the key a provider may repeat in it.
    pub(crate) fn redacted<H: Holder + ?Sized>(&self, h: &H, said: &str, ctx: &Ctx<'_>) -> String {
        match h.hub().member(ctx.member) {
            Some(m) => self.agents.redact(&m.agent, said),
            None => said.to_string(),
        }
    }

    /// The agent got on with its work, or its turn is over: it tries nothing again any more.
    fn retry_over<H: Holder + ?Sized>(&self, h: &H, turn: &mut crate::acp::updates::Turn, ctx: &Ctx<'_>) {
        if turn.retrying.take().is_none() {
            return;
        }
        h.hub().with_watch(&ctx.session(), ctx.attempt.unwrap_or(0), |w| w.retrying = None);
        self.show(h, (EventKind::SessionRetrying, "不再重试".into(), json!({ "over": true })), ctx);
    }

    /// Record a call that ended as `status` (`tool.call`), which ran for `ms`: its seq, and the
    /// files it changed.
    fn record_call<H: Holder + ?Sized>(
        &self,
        h: &H,
        id: &str,
        call: &Value,
        status: CallEnd,
        ms: Option<i64>,
        ctx: &Ctx<'_>,
    ) -> (i64, Vec<String>) {
        let edited = if status == CallEnd::Completed { edited_paths(call, &h.hub().workdir) } else { vec![] };
        let mut data = crate::calls::record(id, call, status, &h.hub().workdir, ms, &own_server(h, ctx));
        if !edited.is_empty() {
            data["paths"] = json!(edited);
        }
        let diffs = crate::edits::edits(call, &h.hub().workdir);
        if !diffs.is_empty() {
            data["diffs"] = json!(diffs);
        }
        let title = call["title"].as_str().unwrap_or("工具调用");
        self.k.running.over(&h.hub().id, ctx.member, ctx.subtask, id);
        (
            self.emit(
                h,
                ev(EventKind::ToolCall, Actor::of(ctx.member), clip(title, 80))
                    .data(data)
                    .scope(ctx.subtask, ctx.attempt),
            ),
            edited,
        )
    }

    /// The turn is over, however it ended: a call still not back never will be, and is recorded
    /// cancelled, as ACP asks a client to when it cancels a turn.
    pub fn end_calls<H: Holder + ?Sized>(&self, h: &H, turn: &mut crate::acp::updates::Turn, ctx: &Ctx<'_>) {
        let mut open: Vec<(String, Value)> = turn.tools.drain().collect();
        open.sort_by(|a, b| a.0.cmp(&b.0));
        self.out_of_call(h, None, ctx);
        for (id, call) in open {
            let ms = turn.started.remove(&id).map(|at| now_ms() - at);
            self.record_call(h, &id, &call, self.call_end(h, &id, &call, CallEnd::Cancelled), ms, ctx);
        }
        self.show_background(h, ctx, turn);
        self.note_calls_out(h, turn, ctx);
    }

    /// The turn's calls changed: the watchdog and the board see what the ones still out come to.
    fn note_calls_out<H: Holder + ?Sized>(&self, h: &H, turn: &crate::acp::updates::Turn, ctx: &Ctx<'_>) {
        let out = turn.calls_out(|c| h.sleeps_in(ctx, c));
        let before =
            h.hub().with_watch(&ctx.session(), ctx.attempt.unwrap_or(0), |w| std::mem::replace(&mut w.calls_out, out));
        if out == CallsOut::Sleep && before.is_some_and(|before| before != out) {
            h.fell_asleep();
        }
    }

    /// Record the commands a session offers (`acp::updates::commands`) when they changed since it last
    /// said. They come when the agent likes: in a turn, between turns (a skill it found), and right
    /// after a `session/load`, so the session's other readers call this too.
    pub(crate) fn record_commands<H: Holder + ?Sized>(&self, h: &H, u: &Value, ctx: &Ctx<'_>) {
        let Some(shown) = crate::acp::updates::commands(u) else { return };
        let said = shown.2.to_string();
        let before =
            h.hub().st.lock().unwrap().sessions.get_mut(&ctx.session()).and_then(|s| s.commands.replace(said.clone()));
        if before.is_some_and(|before| before == said) {
            return;
        }
        self.show(h, shown, ctx);
    }

    /// The library skills a finished tool call read (`skill.used`), once per skill per turn: the
    /// count the library shows and the catalog's order come from these.
    fn record_skill_reads<H: Holder + ?Sized>(
        &self,
        h: &H,
        call: &Value,
        seen: &mut std::collections::HashSet<String>,
        ctx: &Ctx<'_>,
    ) {
        let text = [&call["rawInput"], &call["locations"], &call["title"]].map(Value::to_string).join("\n");
        let names = janus_library::skill::router::skills_read(&text);
        if names.is_empty() {
            return;
        }
        let Some(member) = h.hub().member(ctx.member) else { return };
        for name in names {
            let Some(item) = member.resources.iter().find(|i| i.name == name && i.body == janus_library::Body::Skill)
            else {
                continue;
            };
            if seen.insert(name.clone()) {
                let e = ev(EventKind::SkillUsed, Actor::of(ctx.member), format!("读了资源库的 Skill {name}"))
                    .data(json!({ "skill": name, "item": item.id, "revision": item.revision }))
                    .scope(ctx.subtask, ctx.attempt);
                self.emit(h, e);
            }
        }
    }

    /// Record what the session said or had done (an update, its options, a switch), in the session
    /// it came from. The agent reporting the mode the session already runs in is not recorded.
    pub fn show<H: Holder + ?Sized>(&self, h: &H, (kind, text, data): crate::acp::updates::Shown, ctx: &Ctx<'_>) {
        self.keep_mode(h, kind, &data, ctx);
        if !self.follow_mode(h, kind, &data, ctx) {
            return;
        }
        let e = ev(kind, Actor::of(ctx.member), text).data(data).scope(ctx.subtask, ctx.attempt);
        self.emit(h, e);
    }

    /// Follow the open session's mode through its options and switches as they are recorded
    /// (`ModeTrack`): false for the agent reporting the mode it already runs in.
    fn follow_mode<H: Holder + ?Sized>(&self, h: &H, kind: EventKind, data: &Value, ctx: &Ctx<'_>) -> bool {
        if !matches!(kind, EventKind::SessionControls | EventKind::SessionControl) {
            return true;
        }
        let mut st = h.hub().st.lock().unwrap();
        let Some(s) = st.sessions.get_mut(&ctx.session()) else { return true };
        if kind == EventKind::SessionControls {
            s.mode.options(data);
            return true;
        }
        s.mode.follow(data)
    }

    /// A loaded session that returned no options keeps the ones on record, and runs in the mode
    /// they and the switches after them leave it in.
    pub fn mode_on_record<H: Holder + ?Sized>(&self, h: &H, ctx: &Ctx<'_>, events: &[janus_model::record::log::Event]) {
        let mode = janus_agents::session_options::ModeTrack::on_record(events, ctx.member, ctx.subtask);
        if let Some(s) = h.hub().st.lock().unwrap().sessions.get_mut(&ctx.session()) {
            s.mode = mode;
        }
    }

    /// The agent's thinking since it last spoke or acted, as one `member.thought`, with how long it
    /// thought (`ms`, from its first piece until now).
    pub(crate) fn flush_thought<H: Holder + ?Sized>(
        &self,
        h: &H,
        thought: &mut crate::acp::updates::Thought,
        ctx: &Ctx<'_>,
    ) {
        let (text, ms) = thought.take(now_ms());
        let text = text.trim();
        if !text.is_empty() {
            let data = json!({ "text": clip(text, 8000), "ms": ms });
            self.show(h, (EventKind::MemberThought, clip(text, 80), data), ctx);
        }
    }

    /// A message's ACP prompt: its text, the images pasted with it, and the working-directory files it
    /// mentions as `@path` (`acp::updates::resource_links`).
    pub fn prompt_blocks<H: Holder + ?Sized>(&self, h: &H, conn: &AcpConn, text: &str) -> Vec<Value> {
        let mut blocks = janus_model::attachments::prompt_blocks(&self.k.cfg.layout, text, takes_images(conn));
        blocks.extend(crate::acp::updates::resource_links(text, &h.hub().workdir));
        blocks
    }
}

/// The name the session's agent has Janus's own server by (`AgentKind::own_server`).
fn own_server<H: Holder + ?Sized>(h: &H, ctx: &Ctx<'_>) -> String {
    h.hub().member(ctx.member).map_or_else(|| "janus".into(), |m| m.kind.own_server(&h.hub().id))
}

/// The files a finished tool call changed, relative to the working directory: its ACP `locations`, or the
/// path in its input. Only edits count (`edit`, `delete`, `move`), not reads.
pub fn edited_paths(entry: &Value, cwd: &Path) -> Vec<String> {
    if !matches!(entry["kind"].as_str(), Some("edit" | "delete" | "move")) {
        return vec![];
    }
    let mut raw: Vec<String> = entry["locations"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|l| l["path"].as_str().map(str::to_owned))
        .collect();
    if raw.is_empty() {
        let input = &entry["rawInput"];
        raw.extend(
            ["file_path", "filePath", "path", "notebook_path"]
                .iter()
                .filter_map(|k| input[*k].as_str().map(str::to_owned)),
        );
        if let Some(changes) = input["changes"].as_object() {
            raw.extend(changes.keys().cloned());
        }
    }
    let mut out: Vec<String> = vec![];
    for p in raw {
        let p = janus_base::paths::read(&p);
        let path = Path::new(&p);
        let rel = path.name_from(cwd).or_else(|| janus_base::files::resolved_within(path, cwd)).unwrap_or(p.clone());
        if !rel.is_empty() && !out.contains(&rel) {
            out.push(rel);
        }
    }
    out
}

pub fn summarize_input(raw: &Value, title: &str) -> String {
    let s = match raw {
        Value::Null => title.to_string(),
        Value::String(s) => s.clone(),
        v => command_text(v).unwrap_or_else(|| {
            v.get("path")
                .or(v.get("file_path"))
                .and_then(Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(|| v.to_string())
        }),
    };
    clip(&s, 240)
}

/// Tells the app a turn's preview is over when the turn ends, however it ends.
struct LiveEnd<'a, H: Holder + ?Sized> {
    sessions: &'a Sessions,
    h: &'a H,
    ctx: &'a Ctx<'a>,
}

impl<H: Holder + ?Sized> Drop for LiveEnd<'_, H> {
    fn drop(&mut self) {
        self.sessions.live_end(self.h, self.ctx);
    }
}

/// What a call gave back in one line: its output's text and the files it changed.
pub(crate) fn summarize_output(entry: &Value) -> String {
    let text = crate::calls::output_text(entry);
    let mut parts: Vec<String> = vec![];
    if !text.trim().is_empty() {
        parts.push(text.trim().to_string());
    }
    for c in entry["content"].as_array().into_iter().flatten().filter(|c| c["type"] == "diff") {
        parts.push(format!("修改 {}", c["path"].as_str().unwrap_or("文件")));
    }
    // No output: nothing to show (the call's status is recorded on its own).
    clip(&parts.join(" · "), 300)
}

/// Sleeps until `at`; with no `at` it never wakes: a `select!` branch that is not due.
pub(crate) async fn until(at: Option<tokio::time::Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

/// The person's next command for the session; with no control over it, none ever comes.
pub(crate) async fn next_steer(ctl: &mut Option<&mut Control>) -> Option<Steer> {
    match ctl {
        Some(c) => c.rx.recv().await,
        None => std::future::pending().await,
    }
}

/// The lead's goal session with its `/goal` still active.
fn goal_active<H: Holder + ?Sized>(h: &H, ctx: &Ctx<'_>) -> bool {
    ctx.goal.is_some() && h.hub().st.lock().unwrap().main.goal_active()
}
